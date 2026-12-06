use super::{components, filtered_launcher_games, MatchState, NativeApp};
use crate::launchers::LauncherInfo;
use crate::matching::{ManualLinks, MatchedGame};
use eframe::egui;
use std::collections::{HashMap, HashSet, VecDeque};

const CONCURRENCY: usize = 4;

#[derive(Default)]
pub(super) struct MatchJobs {
    next: u64,
    active: HashMap<u64, String>,
    current: HashMap<String, u64>,
}

impl MatchJobs {
    pub(super) fn available(&self) -> usize {
        CONCURRENCY.saturating_sub(self.active.len())
    }

    pub(super) fn begin(&mut self, key: &str) -> Option<u64> {
        if self.available() == 0 || self.current.contains_key(key) {
            return None;
        }
        self.next += 1;
        self.active.insert(self.next, key.to_string());
        self.current.insert(key.to_string(), self.next);
        Some(self.next)
    }

    pub(super) fn current(&self, key: &str) -> Option<u64> {
        self.current.get(key).copied()
    }

    pub(super) fn invalidate(&mut self, key: &str) {
        self.current.remove(key);
    }

    pub(super) fn invalidate_all(&mut self) {
        self.current.clear();
    }

    pub(super) fn finish(&mut self, key: &str, request: u64) -> bool {
        if self.active.get(&request).is_none_or(|active| active != key) {
            return false;
        }
        self.active.remove(&request);
        if self.current.get(key) != Some(&request) {
            return false;
        }
        self.current.remove(key);
        true
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Scope {
    #[default]
    Library,
    Filtered,
    All,
}

impl Scope {
    fn label(self) -> &'static str {
        match self {
            Self::Library => "Entire selected launcher library",
            Self::Filtered => "Current filters in the selected launcher",
            Self::All => "All detected game libraries",
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Candidate {
    launcher: String,
    id: String,
    title: String,
    nonsteam: bool,
}

impl Candidate {
    fn key(&self) -> String {
        format!("{}:{}", self.launcher, self.id)
    }
}

pub(super) struct Batch {
    queue: VecDeque<Candidate>,
    active: HashMap<u64, Candidate>,
    total: usize,
    finished: usize,
    matched: usize,
    missing: usize,
    skipped: usize,
    cancelled: usize,
    errors: Vec<(String, String)>,
}

impl Batch {
    fn new(candidates: Vec<Candidate>, skipped: usize) -> Self {
        Self {
            total: candidates.len(),
            queue: candidates.into(),
            active: HashMap::new(),
            finished: 0,
            matched: 0,
            missing: 0,
            skipped,
            cancelled: 0,
            errors: Vec::new(),
        }
    }

    fn running(&self) -> bool {
        !self.queue.is_empty() || !self.active.is_empty()
    }

    fn stop(&mut self) {
        self.cancelled += self.queue.len();
        self.queue.clear();
    }

    fn progress(&self, ui: &mut egui::Ui) {
        if self.running() {
            let message = if self.cancelled > 0 {
                format!("Finishing {} running requests…", self.active.len())
            } else {
                format!("Matching games: {} / {}", self.finished, self.total)
            };
            components::loading_message(ui, message);
            ui.add(
                egui::ProgressBar::new(
                    (self.finished + self.cancelled) as f32 / self.total.max(1) as f32,
                )
                .show_percentage(),
            );
        } else {
            ui.label(if self.cancelled > 0 {
                "Matching stopped."
            } else {
                "Matching finished."
            });
        }
        ui.label(format!(
            "{} matched · {} no exact match · {} failed · {} skipped · {} cancelled",
            self.matched,
            self.missing,
            self.errors.len(),
            self.skipped,
            self.cancelled
        ));
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) dialog_open: bool,
    scope: Scope,
    preview: usize,
    skipped: usize,
    batch: Option<Batch>,
}

impl State {
    pub(super) fn finish(
        &mut self,
        request: u64,
        result: &Result<Option<MatchedGame>, String>,
        accepted: bool,
    ) -> bool {
        let Some(batch) = &mut self.batch else {
            return false;
        };
        let Some(candidate) = batch.active.remove(&request) else {
            return false;
        };
        batch.finished += 1;
        if !accepted {
            batch.skipped += 1;
        } else {
            match result {
                Ok(Some(_)) => batch.matched += 1,
                Ok(None) => batch.missing += 1,
                Err(error) => batch.errors.push((candidate.title, error.clone())),
            }
        }
        true
    }
}

fn needs_match(
    candidate: &Candidate,
    links: &ManualLinks,
    matches: &HashMap<String, MatchState>,
) -> bool {
    links.get(&candidate.launcher, &candidate.id).is_none()
        && !matches!(
            matches.get(&candidate.key()),
            Some(MatchState::Loading | MatchState::Ready(Some(_)))
        )
}

impl NativeApp {
    fn bulk_candidates(&self) -> (Vec<Candidate>, usize) {
        let Some(launchers) = self
            .home
            .as_ref()
            .and_then(|home| home.launchers.as_ref().ok())
        else {
            return (Vec::new(), 0);
        };
        collect_candidates(
            launchers,
            self.bulk_match.scope,
            self.selected_launcher.or_else(|| {
                launchers
                    .iter()
                    .position(|launcher| launcher.root.is_some())
            }),
            |launcher| {
                filtered_launcher_games(
                    launcher,
                    self.launcher_installed,
                    self.launcher_source,
                    &self.launcher_query,
                )
            },
            &self.manual_links,
            &self.match_results,
        )
    }

    pub(super) fn refresh_bulk_preview(&mut self) {
        let (candidates, skipped) = self.bulk_candidates();
        self.bulk_match.preview = candidates.len();
        self.bulk_match.skipped = skipped;
    }

    pub(super) fn advance_bulk_matches(&mut self, context: &egui::Context) {
        while self.match_jobs.available() > 0 {
            let Some(candidate) = self
                .bulk_match
                .batch
                .as_mut()
                .and_then(|batch| batch.queue.pop_front())
            else {
                break;
            };
            if !needs_match(&candidate, &self.manual_links, &self.match_results) {
                if let Some(batch) = &mut self.bulk_match.batch {
                    batch.finished += 1;
                    batch.skipped += 1;
                }
                continue;
            }
            let key = candidate.key();
            self.request_match(
                candidate.launcher.clone(),
                candidate.id.clone(),
                candidate.title.clone(),
                candidate.nonsteam,
                context,
                false,
            );
            if let Some(request) = self.match_jobs.current(&key) {
                if let Some(batch) = &mut self.bulk_match.batch {
                    batch.active.insert(request, candidate);
                }
            }
        }
    }

    pub(super) fn bulk_match_status(&mut self, ui: &mut egui::Ui) {
        let Some(batch) = &mut self.bulk_match.batch else {
            return;
        };
        ui.add_space(10.0);
        components::panel().show(ui, |ui| {
            batch.progress(ui);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Matching details").clicked() {
                    self.bulk_match.dialog_open = true;
                }
                if batch.running() && ui.button("Stop after current requests").clicked() {
                    batch.stop();
                }
            });
        });
    }

    pub(super) fn bulk_match_dialog(&mut self, context: &egui::Context) {
        if !self.bulk_match.dialog_open {
            return;
        }
        if !self.bulk_match.batch.as_ref().is_some_and(Batch::running) {
            self.refresh_bulk_preview();
        }
        let library_name = self
            .home
            .as_ref()
            .and_then(|home| home.launchers.as_ref().ok())
            .and_then(|launchers| {
                self.selected_launcher
                    .and_then(|index| launchers.get(index))
            })
            .map(|launcher| launcher.name.clone());
        let mut open = true;
        let mut start = false;
        let mut changed = false;
        let mut close = false;
        components::dialog(context, "Auto-match games")
            .open(&mut open)
            .collapsible(false)
            .default_width(580.0)
            .default_height(480.0)
            .frame(components::panel().fill(super::PANEL).inner_margin(18))
            .vscroll(true)
            .max_height((context.content_rect().height() - 20.0).max(1.0))
            .show(context, |ui| {
                let running = self.bulk_match.batch.as_ref().is_some_and(Batch::running);
                let previous = self.bulk_match.scope;
                start = scope_controls(
                    ui,
                    &mut self.bulk_match.scope,
                    library_name.as_deref(),
                    self.bulk_match.preview,
                    self.bulk_match.skipped,
                    running,
                );
                changed = previous != self.bulk_match.scope;
                if let Some(batch) = &mut self.bulk_match.batch {
                    ui.separator();
                    batch.progress(ui);
                    if batch.running() && ui.button("Stop after current requests").clicked() {
                        batch.stop();
                    }
                    if !batch.errors.is_empty() {
                        ui.colored_label(
                            egui::Color32::LIGHT_RED,
                            "Some requests failed. You can retry them with another matching run.",
                        );
                        egui::ScrollArea::vertical()
                            .id_salt("bulk-match-errors")
                            .max_height(180.0)
                            .show(ui, |ui| {
                                for (title, error) in &batch.errors {
                                    components::status_message(
                                        ui,
                                        &format!("{title}: {error}"),
                                        components::StatusKind::Error,
                                    );
                                }
                            });
                    }
                }
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);
                scope_note(ui);
                ui.add_space(8.0);
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        self.bulk_match.dialog_open = open && !close;
        if !self.bulk_match.dialog_open {
            context.request_repaint();
        }
        if changed {
            self.refresh_bulk_preview();
            context.request_repaint();
        }
        if start {
            let (candidates, skipped) = self.bulk_candidates();
            self.bulk_match.batch = Some(Batch::new(candidates, skipped));
            self.advance_bulk_matches(context);
            context.request_repaint();
        }
    }
}

fn scope_controls(
    ui: &mut egui::Ui,
    selected: &mut Scope,
    library_name: Option<&str>,
    preview: usize,
    skipped: usize,
    running: bool,
) -> bool {
    ui.label(egui::RichText::new(
        "Match Steam IDs first, then exact titles and aliases.\nSimilar titles need manual linking."
    ).line_height(Some(22.0)));
    ui.add_space(12.0);
    components::column_panel(ui, components::panel().inner_margin(16), ui.available_width(), |ui| {
        ui.add_enabled_ui(!running, |ui| {
            ui.label(egui::RichText::new("Matching scope").strong().color(super::PURPLE));
            egui::ComboBox::from_id_salt("bulk-match-scope")
                .width(ui.available_width()).selected_text(selected.label()).truncate()
                .show_ui(ui, |ui| {
                    for scope in [Scope::Library, Scope::Filtered, Scope::All] {
                        ui.selectable_value(selected, scope, scope.label());
                    }
                });
            ui.add_space(4.0);
            if *selected != Scope::All {
                if let Some(name) = library_name {
                    ui.label(egui::RichText::new(format!("Selected launcher: {name}")).strong());
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(format!("{preview} games to try"))
                    .size(18.0).strong().color(super::PURPLE));
                ui.label(egui::RichText::new(format!("{skipped} already linked, matched or busy"))
                    .color(super::MUTED));
            });
            let description = match selected {
                Scope::Library => "Includes uninstalled games. Current filters are ignored.",
                Scope::Filtered => "Uses the current search, installation and Steam/Non-Steam filters.",
                Scope::All => "Includes all game libraries and uninstalled games. Bottles environments are excluded.",
            };
            ui.label(egui::RichText::new(description).line_height(Some(22.0)).color(super::MUTED));
            ui.add_space(8.0);
            ui.add_enabled(preview > 0, components::primary_button("Start matching")).clicked()
        }).inner
    }).inner
}

fn scope_note(ui: &mut egui::Ui) {
    ui.label(egui::RichText::new(
        "Manual links are preserved. Automatic matches are session-only.\nClosing this dialog does not stop matching."
    ).small().line_height(Some(20.0)).color(super::MUTED));
}

fn collect_candidates<'a>(
    launchers: &'a [LauncherInfo],
    scope: Scope,
    selected: Option<usize>,
    filtered: impl Fn(&'a LauncherInfo) -> Vec<&'a crate::launchers::LibraryGame>,
    links: &ManualLinks,
    matches: &HashMap<String, MatchState>,
) -> (Vec<Candidate>, usize) {
    let mut seen = HashSet::new();
    let mut candidates = Vec::new();
    let mut skipped = 0;
    for (index, launcher) in launchers.iter().enumerate() {
        if launcher.root.is_none()
            || launcher.kind == "bottles"
            || (scope != Scope::All && Some(index) != selected)
        {
            continue;
        }
        let games = if scope == Scope::Filtered {
            filtered(launcher)
        } else {
            launcher.games.iter().collect()
        };
        for game in games {
            let candidate = Candidate {
                launcher: launcher.kind.clone(),
                id: game.id.clone(),
                title: if game.title.is_empty() {
                    game.id.clone()
                } else {
                    game.title.clone()
                },
                nonsteam: game.nonsteam,
            };
            if !seen.insert(candidate.key()) {
                continue;
            }
            if needs_match(&candidate, links, matches) {
                candidates.push(candidate);
            } else {
                skipped += 1;
            }
        }
    }
    (candidates, skipped)
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/bulk_match.rs"]
mod tests;

use super::components::{runner_usage, runner_usage_label as usage_label};
use super::{
    components, Color32, CornerRadius, Frame, Margin, NativeApp, RichText, Stroke, BORDER, MUTED,
    PANEL,
};
use crate::runner_usage::UsageResult;
use crate::runners::{InstallResult, Progress, RunnerDir};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

const SOURCES: &[(&str, &str, &str, &str)] = &[
    (
        "ge-proton",
        "GE-Proton",
        "proton",
        "Proton with extra patches and codecs, from GloriousEggroll.",
    ),
    (
        "proton-cachyos",
        "Proton-CachyOS",
        "proton",
        "Performance-tuned Proton build from CachyOS.",
    ),
    (
        "umu-proton",
        "UMU-Proton",
        "proton",
        "Proton build from Open Wine Components, used by umu-launcher.",
    ),
    (
        "proton-sarek",
        "Proton-Sarek",
        "proton",
        "Proton for older GPUs without full Vulkan support.",
    ),
    (
        "wine-ge",
        "Wine-GE",
        "wine",
        "Wine with game patches from GloriousEggroll.",
    ),
    (
        "wine-lutris",
        "Wine-Lutris",
        "wine",
        "Wine builds maintained by Lutris.",
    ),
    (
        "wine-builds-kron4ek",
        "Wine (Kron4ek)",
        "wine",
        "Vanilla and Staging Wine builds by Kron4ek.",
    ),
    (
        "wine-bottles",
        "Wine-Bottles",
        "wine",
        "Soda, the Wine build used by Bottles.",
    ),
    (
        "dxvk",
        "DXVK",
        "dxvk",
        "Direct3D 9/10/11 to Vulkan translation.",
    ),
    (
        "vkd3d-proton",
        "VKD3D-Proton",
        "vkd3d",
        "Direct3D 12 to Vulkan translation.",
    ),
];

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Release {
    tag: String,
    url: String,
    size: u64,
    published: String,
    #[serde(default)]
    notes: Option<String>,
}

#[derive(Deserialize)]
struct ReleaseResponse {
    releases: Vec<Release>,
}

#[derive(Clone)]
struct InspectionConfirmation {
    release: Release,
    source: String,
    target: String,
    name: String,
    reinstall: bool,
}

#[derive(Default)]
struct MigrationState {
    open: bool,
    welcome: bool,
    disable_confirmation: bool,
    separating: bool,
    scanning: bool,
    plan: Option<crate::runner_migration::MigrationPlan>,
    choices: HashMap<(String, String), String>,
    allow_flatpak: bool,
    busy: bool,
    progress: Option<crate::runner_migration::MigrationProgress>,
    log: Vec<String>,
    result: Option<crate::runner_migration::MigrationResult>,
    separation_result: Option<crate::runner_migration::MigrationResult>,
    error: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
struct SharingPreferences {
    decided: bool,
    enabled: bool,
}

enum Task {
    Directories(Result<Vec<RunnerDir>, String>),
    Usage(Result<UsageResult, String>),
    Releases(String, Result<Vec<Release>, String>),
    Progress(Progress),
    Install(Result<InstallResult, String>),
    Latest(Result<crate::runners::LatestUpdate, String>),
    Inspect(Result<crate::runners::InspectionResult, String>),
    Remove(Result<(), String>),
    MigrationPlan(Result<crate::runner_migration::MigrationPlan, String>),
    MigrationLog(String),
    MigrationProgress(crate::runner_migration::MigrationProgress),
    Migration(Result<crate::runner_migration::MigrationResult, String>),
    Separate(Result<crate::runner_migration::MigrationResult, String>),
}

pub(super) struct State {
    source: String,
    selected_release: Option<String>,
    selected_target: String,
    allow_flatpak: bool,
    installed_only: bool,
    release_limit: usize,
    changelog: Option<Release>,
    latest_confirmation: Option<String>,
    latest_result: Option<Result<String, String>>,
    dirs: Option<Result<Vec<RunnerDir>, String>>,
    loading_dirs: bool,
    usage: Option<Result<UsageResult, String>>,
    loading_usage: bool,
    releases: HashMap<String, Result<Vec<Release>, String>>,
    loading_releases: HashSet<String>,
    busy: bool,
    busy_message: String,
    progress: Option<Progress>,
    notice: Option<Result<String, String>>,
    sharing: SharingPreferences,
    pub(super) sharing_error: Option<String>,
    inspection_confirmation: Option<InspectionConfirmation>,
    remove_confirmation: Option<(String, String, bool, String)>,
    migration: MigrationState,
    tx: Sender<Task>,
    rx: Receiver<Task>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        let (sharing, sharing_error) = match load_sharing_preferences() {
            Ok(sharing) => (sharing, None),
            Err(error) => (SharingPreferences::default(), Some(error)),
        };
        let welcome = !sharing.decided;
        let migration = MigrationState {
            open: welcome,
            welcome,
            ..MigrationState::default()
        };
        Self {
            source: SOURCES[0].0.to_string(),
            selected_release: None,
            selected_target: String::new(),
            allow_flatpak: false,
            installed_only: false,
            release_limit: 15,
            changelog: None,
            latest_confirmation: None,
            latest_result: None,
            dirs: None,
            loading_dirs: false,
            usage: None,
            loading_usage: false,
            releases: HashMap::new(),
            loading_releases: HashSet::new(),
            busy: false,
            busy_message: String::new(),
            progress: None,
            notice: None,
            sharing,
            sharing_error,
            inspection_confirmation: None,
            remove_confirmation: None,
            migration,
            tx,
            rx,
        }
    }
}

impl State {
    fn load_directories(&mut self, context: &egui::Context) {
        self.loading_dirs = true;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(crate::runners::list_runners()));
            let _ = sender.send(Task::Directories(result));
            context.request_repaint();
        });
    }

    fn load_usage(&mut self, context: &egui::Context) {
        self.loading_usage = true;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(crate::runner_usage::runner_usage()));
            let _ = sender.send(Task::Usage(result));
            context.request_repaint();
        });
    }

    fn load_releases(&mut self, source: &str, context: &egui::Context) {
        self.loading_releases.insert(source.to_string());
        let sender = self.tx.clone();
        let context = context.clone();
        let source = source.to_string();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(async {
                        let value = crate::api::request(
                            reqwest::Method::GET,
                            super::API_BASE.to_string(),
                            format!("/runners/{source}"),
                            None,
                            None,
                        )
                        .await?;
                        serde_json::from_value::<ReleaseResponse>(value)
                            .map(|response| response.releases)
                            .map_err(|error| format!("Invalid runner release response: {error}"))
                    })
                });
            let _ = sender.send(Task::Releases(source, result));
            context.request_repaint();
        });
    }

    fn install(&mut self, context: &egui::Context) {
        let Some(Ok(releases)) = self.releases.get(&self.source) else {
            return;
        };
        let Some(release) = releases
            .iter()
            .find(|release| Some(release.tag.as_str()) == self.selected_release.as_deref())
            .cloned()
        else {
            self.notice = Some(Err("Select an available runner release.".into()));
            return;
        };
        let Some(Ok(dirs)) = &self.dirs else {
            return;
        };
        let Some(target) = dirs.iter().find(|dir| dir.path == self.selected_target) else {
            self.notice = Some(Err("Select an available runner folder.".into()));
            return;
        };
        let target_path = target.path.clone();
        let share = target.launcher == "shared";
        let allow_flatpak = share && self.allow_flatpak;
        let source = self.source.clone();
        let sender = self.tx.clone();
        let context = context.clone();
        let progress_sender = sender.clone();
        let progress_context = context.clone();
        self.busy = true;
        self.busy_message = "Preparing runner installation…".into();
        self.progress = None;
        self.notice = None;
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::runners::install_runner_with_progress(
                        source,
                        release.tag,
                        release.url,
                        target_path,
                        share,
                        allow_flatpak,
                        move |progress| {
                            let _ = progress_sender.send(Task::Progress(progress));
                            progress_context.request_repaint();
                        },
                    ))
                });
            let _ = sender.send(Task::Install(result));
            context.request_repaint();
        });
    }

    fn update_latest(&mut self, target: String, context: &egui::Context) {
        self.latest_confirmation = None;
        self.latest_result = None;
        self.busy = true;
        self.busy_message = "Preparing and verifying Proton-GE Latest…".into();
        self.progress = None;
        self.notice = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::runners::update_ge_proton_latest(target))
                });
            let _ = sender.send(Task::Latest(result));
            context.request_repaint();
        });
    }

    fn remove(&mut self, path: String, context: &egui::Context) {
        self.busy = true;
        self.busy_message = "Removing runner…".into();
        self.notice = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(crate::runners::remove_runner(path)));
            let _ = sender.send(Task::Remove(result));
            context.request_repaint();
        });
    }

    fn inspect(&mut self, action: InspectionConfirmation, context: &egui::Context) {
        self.busy = true;
        self.busy_message = if action.reinstall {
            "Preparing runner reinstall…".into()
        } else {
            "Preparing runner verification…".into()
        };
        self.progress = None;
        self.notice = None;
        let sender = self.tx.clone();
        let context = context.clone();
        let progress_sender = sender.clone();
        let progress_context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::runners::inspect_runner_with_progress(
                        action.source,
                        action.release.tag,
                        action.release.url,
                        action.target,
                        action.name,
                        action.reinstall,
                        move |progress| {
                            let _ = progress_sender.send(Task::Progress(progress));
                            progress_context.request_repaint();
                        },
                    ))
                });
            let _ = sender.send(Task::Inspect(result));
            context.request_repaint();
        });
    }

    fn scan_migration(&mut self, context: &egui::Context) {
        self.migration.open = true;
        self.migration.welcome = false;
        self.migration.disable_confirmation = false;
        self.migration.scanning = true;
        self.migration.plan = None;
        self.migration.choices.clear();
        self.migration.allow_flatpak = false;
        self.migration.result = None;
        self.migration.error = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::runner_migration::scan_runner_migration())
                });
            let _ = sender.send(Task::MigrationPlan(result));
            context.request_repaint();
        });
    }

    fn save_sharing(&mut self) {
        self.sharing_error = save_sharing_preferences(self.sharing).err();
    }

    fn decide_later(&mut self) {
        self.sharing.decided = true;
        self.save_sharing();
        self.migration.open = false;
        self.migration.welcome = false;
    }

    fn open_sharing_settings(&mut self, context: &egui::Context) {
        if self.sharing.enabled {
            self.migration.open = true;
            self.migration.welcome = false;
            self.migration.disable_confirmation = true;
            self.migration.separation_result = None;
            self.migration.error = None;
        } else {
            self.scan_migration(context);
        }
    }

    fn disable_sharing(&mut self, separate_links: bool, context: &egui::Context) {
        if !separate_links {
            self.sharing.enabled = false;
            self.sharing.decided = true;
            self.save_sharing();
            self.migration.open = false;
            return;
        }

        self.migration.separating = true;
        self.migration.separation_result = None;
        self.migration.error = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::runner_migration::separate_shared_runners())
                });
            let _ = sender.send(Task::Separate(result));
            context.request_repaint();
        });
    }

    fn migrate_selected(&mut self, context: &egui::Context) {
        let Some(plan) = &self.migration.plan else {
            return;
        };
        let mut selections = Vec::new();
        for group in &plan.groups {
            let key = (group.kind.clone(), group.name.clone());
            let Some(choice) = self.migration.choices.get(&key) else {
                self.migration.error = Some(format!("Choose an option for {}.", group.name));
                return;
            };
            if choice.is_empty() {
                self.migration.error = Some(format!("Choose an option for {}.", group.name));
                return;
            }
            if choice == "skip" {
                continue;
            }
            let source = if let Some(index) = choice.strip_prefix("source:") {
                let Some(candidate) = index
                    .parse::<usize>()
                    .ok()
                    .and_then(|index| group.candidates.get(index))
                else {
                    self.migration.error = Some(format!(
                        "The selected source for {} is no longer available.",
                        group.name
                    ));
                    return;
                };
                if candidate.flatpak && !self.migration.allow_flatpak {
                    self.migration.error = Some(format!(
                        "Enable Flatpak access or choose another source for {}.",
                        group.name
                    ));
                    return;
                }
                Some(candidate.path.clone())
            } else if choice == "shared" && group.shared_exists && !group.shared_blocked {
                None
            } else {
                self.migration.error = Some(format!(
                    "The selection for {} is no longer valid.",
                    group.name
                ));
                return;
            };
            selections.push(crate::runner_migration::Selection {
                kind: group.kind.clone(),
                name: group.name.clone(),
                source,
            });
        }

        self.sharing.enabled = true;
        self.sharing.decided = true;
        self.save_sharing();
        self.migration.busy = true;
        self.migration.error = None;
        self.migration.result = None;
        self.migration.log.clear();
        self.migration.progress = None;
        let allow_flatpak = self.migration.allow_flatpak;
        let sender = self.tx.clone();
        let context = context.clone();
        let log_sender = sender.clone();
        let log_context = context.clone();
        let progress_sender = sender.clone();
        let progress_context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::runner_migration::migrate_runners_with_progress(
                        selections,
                        allow_flatpak,
                        move |message| {
                            let _ = log_sender.send(Task::MigrationLog(message));
                            log_context.request_repaint();
                        },
                        move |progress| {
                            let _ = progress_sender.send(Task::MigrationProgress(progress));
                            progress_context.request_repaint();
                        },
                    ))
                });
            let _ = sender.send(Task::Migration(result));
            context.request_repaint();
        });
    }

    pub(super) fn poll(&mut self) -> bool {
        let mut runners_changed = false;
        while let Ok(task) = self.rx.try_recv() {
            match task {
                Task::Directories(result) => {
                    self.dirs = Some(result);
                    self.loading_dirs = false;
                }
                Task::Usage(result) => {
                    self.usage = Some(result);
                    self.loading_usage = false;
                }
                Task::Releases(source, result) => {
                    self.loading_releases.remove(&source);
                    if let Ok(releases) = &result {
                        if self.selected_release.is_none() && source == self.source {
                            self.selected_release =
                                releases.first().map(|release| release.tag.clone());
                        }
                    }
                    self.releases.insert(source, result);
                }
                Task::Progress(progress) => self.progress = Some(progress),
                Task::Install(result) => {
                    runners_changed |= result.is_ok();
                    self.busy = false;
                    self.busy_message.clear();
                    self.dirs = None;
                    self.usage = None;
                    self.notice = Some(match result {
                        Ok(result) => {
                            let mut message = if result.linked > 0 {
                                format!(
                                    "Installed and linked to {} launcher location(s).",
                                    result.linked
                                )
                            } else {
                                "Runner installed.".into()
                            };
                            if !result.warnings.is_empty() {
                                message.push('\n');
                                message.push_str(&result.warnings.join("\n"));
                            }
                            Ok(message)
                        }
                        Err(error) => Err(error),
                    });
                }
                Task::Latest(result) => {
                    runners_changed |= result.is_ok();
                    self.busy = false;
                    self.busy_message.clear();
                    self.dirs = None;
                    self.usage = None;
                    self.notice = None;
                    self.latest_result = Some(result.map(|update| {
                        let mut message = if update.changed {
                            format!("Proton-GE Latest updated to {}.", update.version)
                        } else {
                            format!("Proton-GE Latest already uses {}.", update.version)
                        };
                        if let Some(backup) = update.backup {
                            message.push_str(&format!("\nPrevious Latest copy kept at {backup}."));
                        }
                        if !update.warnings.is_empty() {
                            message.push('\n');
                            message.push_str(&update.warnings.join("\n"));
                        }
                        message
                    }));
                }
                Task::Inspect(result) => {
                    runners_changed |= result.as_ref().is_ok_and(|result| result.backup.is_some());
                    self.busy = false;
                    self.busy_message.clear();
                    self.dirs = None;
                    self.usage = None;
                    self.notice = Some(match result {
                        Ok(result) => {
                            let mut message = result.detail;
                            if let Some(backup) = result.backup {
                                message.push_str(&format!("\nOriginal backup: {backup}"));
                            }
                            if result.matches {
                                Ok(message)
                            } else {
                                Err(message)
                            }
                        }
                        Err(error) => Err(error),
                    });
                }
                Task::Remove(result) => {
                    runners_changed |= result.is_ok();
                    self.busy = false;
                    self.busy_message.clear();
                    self.dirs = None;
                    self.usage = None;
                    self.notice = Some(result.map(|()| "Runner removed.".into()));
                }
                Task::MigrationPlan(result) => {
                    self.migration.scanning = false;
                    match result {
                        Ok(plan) => {
                            for group in &plan.groups {
                                let choice = if group.shared_blocked {
                                    "skip".to_string()
                                } else if group.shared_exists {
                                    "shared".to_string()
                                } else if group.candidates.len() == 1
                                    && !group.candidates[0].flatpak
                                {
                                    "source:0".to_string()
                                } else {
                                    String::new()
                                };
                                self.migration
                                    .choices
                                    .insert((group.kind.clone(), group.name.clone()), choice);
                            }
                            self.migration.plan = Some(plan);
                        }
                        Err(error) => self.migration.error = Some(error),
                    }
                }
                Task::MigrationLog(message) => {
                    self.migration.log.push(message);
                    if self.migration.log.len() > 300 {
                        self.migration.log.remove(0);
                    }
                }
                Task::MigrationProgress(progress) => {
                    self.migration.progress = Some(progress);
                }
                Task::Migration(result) => {
                    self.migration.busy = false;
                    self.dirs = None;
                    self.usage = None;
                    match result {
                        Ok(result) => self.migration.result = Some(result),
                        Err(error) => self.migration.error = Some(error),
                    }
                }
                Task::Separate(result) => {
                    self.migration.separating = false;
                    match result {
                        Ok(result) if result.errors.is_empty() => {
                            self.migration.separation_result = Some(result);
                            self.sharing.enabled = false;
                            self.sharing.decided = true;
                            self.save_sharing();
                            self.migration.open = false;
                            self.dirs = None;
                            self.usage = None;
                            runners_changed = true;
                        }
                        Ok(result) => self.migration.separation_result = Some(result),
                        Err(error) => self.migration.error = Some(error),
                    }
                }
            }
        }
        runners_changed
    }
}

pub(super) fn page(app: &mut NativeApp, ui: &mut egui::Ui) {
    let state = &mut app.runners;
    let context = ui.ctx().clone();
    if state.dirs.is_none() && !state.loading_dirs && !state.busy {
        state.load_directories(&context);
    }
    if state.usage.is_none() && !state.loading_usage && !state.busy {
        state.load_usage(&context);
    }
    if !state.releases.contains_key(&state.source)
        && !state.loading_releases.contains(&state.source)
    {
        let source = state.source.clone();
        state.load_releases(&source, &context);
    }

    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            components::page_heading(
                ui,
                "Runners",
                "Install and manage Proton, Wine, DXVK and VKD3D builds.",
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(
                    !state.busy && !state.loading_dirs,
                    egui::Button::new("Refresh"),
                )
                .clicked()
            {
                state.dirs = None;
                state.usage = None;
                state.releases.remove(&state.source);
                state.selected_release = None;
                state.load_directories(&context);
                state.load_usage(&context);
            }
            ui.add_space(12.0);
            if ui
                .add_enabled(
                    !state.busy && !state.migration.busy && !state.migration.scanning,
                    egui::Button::new(if state.sharing.enabled {
                        "Shared runner settings"
                    } else {
                        "Set up shared runners"
                    }),
                )
                .clicked()
            {
                state.open_sharing_settings(&context);
            }
        });
    });

    if let Some(result) = &state.notice {
        ui.add_space(8.0);
        match result {
            Ok(message) => components::status_message(ui, message, components::StatusKind::Success),
            Err(error) => components::status_message(ui, error, components::StatusKind::Error),
        };
    }

    ui.add_space(14.0);
    Frame::new()
        .fill(Color32::from_rgb(15, 18, 26))
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(15))
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            for (group, label) in [
                ("proton", "PROTON"),
                ("wine", "WINE"),
                ("translation", "TRANSLATION"),
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized(
                        [96.0, 24.0],
                        egui::Label::new(RichText::new(label).size(11.0).strong().color(MUTED)),
                    );
                    components::tab_group(ui, |ui| {
                                for (id, source_label, kind, description) in SOURCES {
                                    let in_group = match group {
                                        "translation" => matches!(*kind, "dxvk" | "vkd3d"),
                                        _ => *kind == group,
                                    };
                                    if !in_group {
                                        continue;
                                    }
                                    let selected = state.source == *id;
                                    let response = ui
                                        .add(components::tab(selected, source_label))
                                        .on_hover_text(*description);
                                    if response.clicked() && state.source != *id {
                                        state.source = (*id).to_string();
                                        state.selected_release = None;
                                        state.release_limit = 15;
                                    }
                                }
                        });
                });
                ui.add_space(4.0);
            }
            ui.add_space(8.0);
            let mut sharing = state.sharing.enabled;
            if ui
                .add_enabled(
                    !state.busy && !state.migration.busy && !state.migration.scanning,
                    egui::Checkbox::new(&mut sharing, "Share with all detected compatible launchers"),
                )
                .clicked()
            {
                state.open_sharing_settings(&context);
            }
            ui.label(RichText::new("Install to the shared folder to link one copy to compatible launchers. Existing files are never replaced.").size(12.0).color(MUTED));
            ui.add_enabled(
                state.sharing.enabled,
                egui::Checkbox::new(&mut state.allow_flatpak, "Allow Flatpak launchers read-only access to the shared folder"),
            );
            ui.label(RichText::new("When installing to the shared folder, this adds persistent per-user Flatpak permissions for detected compatible launchers.").size(12.0).color(MUTED));
            ui.add_space(8.0);
            let dirs = match state.dirs.clone() {
                Some(Ok(dirs)) => Some(dirs),
                Some(Err(error)) => {
                    ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                    None
                }
                None => {
                    ui.label(RichText::new("Scanning runner folders…").color(MUTED));
                    None
                }
            };
            if let Some(dirs) = &dirs {
                let kind = source_info(&state.source).map_or("", |source| source.2);
                let targets: Vec<_> = dirs.iter().filter(|dir| {
                    dir.installable && dir.kind == kind
                        && (state.sharing.enabled || dir.launcher != "shared")
                }).collect();
                if targets.is_empty() {
                    state.selected_target.clear();
                    ui.label(RichText::new("No compatible managed runner folder was detected.").color(Color32::LIGHT_RED));
                } else {
                    let selected = targets.iter().find(|dir| dir.path == state.selected_target)
                        .copied()
                        .unwrap_or_else(|| targets.iter().find(|dir| state.sharing.enabled && dir.launcher == "shared").copied().unwrap_or(targets[0]));
                    state.selected_target = selected.path.clone();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Install to").color(MUTED));
                        egui::ComboBox::from_id_salt("native-runner-target")
                            .selected_text(format!("{}{}", selected.label, if selected.flatpak { " (Flatpak)" } else { "" }))
                            .show_ui(ui, |ui| {
                                for target in &targets {
                                    ui.selectable_value(&mut state.selected_target, target.path.clone(), format!("{}{}", target.label, if target.flatpak { " (Flatpak)" } else { "" }));
                                }
                            });
                    });
                }
            }
            ui.add_space(12.0);
            if let Some(source) = source_info(&state.source) {
                ui.label(RichText::new(source.3).color(MUTED));
            }
            ui.label(RichText::new("Verify and reinstall download the selected release again. Verification compares files and permissions, not signatures. Close games and launchers before reinstalling. Removing a shared runner also removes its launcher links.").size(12.0).color(MUTED));
            ui.add_space(8.0);
            if state.source == "ge-proton" {
                ui.label(RichText::new("GE-Proton installs update Latest to the newest installed version. Close games and launchers first.").size(11.0).color(MUTED));
                if ui.add_enabled(!state.busy && !state.migration.busy && !state.migration.scanning && !state.migration.separating && dirs.is_some() && !state.selected_target.is_empty(), egui::Button::new("Update Latest"))
                    .on_hover_text("Synchronize existing installations without downloading another release.").clicked()
                {
                    state.latest_confirmation = Some(state.selected_target.clone());
                }
                ui.add_space(8.0);
            }
            ui.checkbox(&mut state.installed_only, "Installed versions only");
            if state.busy {
                let message = state.progress.as_ref().map_or_else(
                    || state.busy_message.clone(),
                    |progress| match progress.stage {
                        "download" if progress.total > 0 => format!("Downloading {}: {}%", progress.tag, progress.downloaded.saturating_mul(100) / progress.total),
                        "download" => format!("Downloading {}: {}", progress.tag, format_size(progress.downloaded)),
                        "extract" => format!("Extracting {}…", progress.tag),
                        "latest" => "Updating and verifying Proton-GE Latest…".into(),
                        _ => format!("Working on {}…", progress.tag),
                    },
                );
                components::loading_message(ui, RichText::new(message).color(MUTED));
            }
            if let Some(Ok(usage)) = &state.usage {
                if let Some(default) = &usage.steam_default {
                    ui.add_space(8.0);
                    components::steam_default_summary(ui, default);
                }
            }
            usage_warnings(state, ui);
            release_list(state, ui, dirs.as_deref(), &context);
        });

    ui.add_space(12.0);
    egui::CollapsingHeader::new(RichText::new("Manage all installed runners and folders").strong())
        .default_open(false)
        .show(ui, |ui| {
            ui.label(
                RichText::new(
                    "Usage is a lower bound; native Steam games are not assumed to use Proton.",
                )
                .size(11.0)
                .color(MUTED),
            );
            if let Some(Ok(dirs)) = state.dirs.clone() {
                for dir in dirs.iter().filter(|dir| !dir.runners.is_empty()) {
                    components::panel().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.strong(dir.label);
                            if dir.flatpak {
                                ui.label(RichText::new("FLATPAK").size(9.0).strong().color(MUTED));
                            }
                        });
                        ui.label(RichText::new(&dir.path).monospace().size(10.0).color(MUTED));
                        for runner in &dir.runners {
                            let source_kind =
                                source_info(&state.source).map_or("", |source| source.2);
                            let inspection_release = if dir.installable
                                && dir.path == state.selected_target
                                && dir.kind == source_kind
                                && !runner.shared_link
                            {
                                state
                                    .releases
                                    .get(&state.source)
                                    .and_then(|result| result.as_ref().ok())
                                    .and_then(|releases| matching_release(releases, &runner.name))
                                    .cloned()
                            } else {
                                None
                            };
                            ui.add_space(8.0);
                            Frame::new()
                                .fill(PANEL)
                                .stroke(Stroke::new(1.0, BORDER))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal_wrapped(|ui| {
                                        ui.vertical(|ui| {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(RichText::new(&runner.name).strong());
                                                if runner.shared_link {
                                                    ui.label(
                                                        RichText::new("SHARED LINK")
                                                            .size(9.0)
                                                            .strong()
                                                            .color(MUTED),
                                                    );
                                                }
                                            });
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(
                                                    RichText::new(usage_label(
                                                        &state.usage,
                                                        &runner.path,
                                                    ))
                                                    .size(10.0)
                                                    .color(MUTED),
                                                );
                                                ui.label(
                                                    RichText::new(if runner.shared_link {
                                                        "Managed by shared folder".to_string()
                                                    } else {
                                                        format_size(runner.size)
                                                    })
                                                    .size(10.0)
                                                    .color(MUTED),
                                                );
                                            });
                                        });
                                        ui.add_space(8.0);
                                        if let Some(release) = inspection_release {
                                            if ui
                                                .add_enabled(
                                                    !state.busy,
                                                    egui::Button::new("Verify"),
                                                )
                                                .clicked()
                                            {
                                                state.remove_confirmation = None;
                                                state.inspection_confirmation =
                                                    Some(InspectionConfirmation {
                                                        release: release.clone(),
                                                        source: state.source.clone(),
                                                        target: dir.path.clone(),
                                                        name: runner.name.clone(),
                                                        reinstall: false,
                                                    });
                                            }
                                            if ui
                                                .add_enabled(
                                                    !state.busy,
                                                    egui::Button::new("Reinstall"),
                                                )
                                                .clicked()
                                            {
                                                state.remove_confirmation = None;
                                                state.inspection_confirmation =
                                                    Some(InspectionConfirmation {
                                                        release,
                                                        source: state.source.clone(),
                                                        target: dir.path.clone(),
                                                        name: runner.name.clone(),
                                                        reinstall: true,
                                                    });
                                            }
                                        }
                                        if dir.installable
                                            && ui
                                                .add_enabled(
                                                    !state.busy,
                                                    egui::Button::new("Remove")
                                                        .fill(Color32::from_rgb(153, 27, 27)),
                                                )
                                                .clicked()
                                        {
                                            state.remove_confirmation = Some((
                                                runner.path.clone(),
                                                runner.name.clone(),
                                                dir.launcher == "shared",
                                                usage_label(&state.usage, &runner.path),
                                            ));
                                        }
                                    });
                                });
                        }
                    });
                    ui.add_space(6.0);
                }
                if dirs.iter().all(|dir| dir.runners.is_empty()) {
                    ui.label(RichText::new("No installed runners were found.").color(MUTED));
                }
            }
        });

    latest_dialog(state, &context);
    latest_result_dialog(state, &context);

    if let Some(release) = state.changelog.clone() {
        let mut open = true;
        components::dialog(&context, format!("Changelog · {}", release.tag))
            .open(&mut open)
            .default_width(650.0)
            .default_height(420.0)
            .show(&context, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if let Some(notes) = &release.notes {
                        ui.label(notes);
                    }
                });
            });
        if !open {
            state.changelog = None;
        }
    }

    if let Some((path, name, shared, usage)) = state.remove_confirmation.clone() {
        components::dialog(&context, "Remove runner?")
            .collapsible(false)
            .resizable(false)
            .show(&context, |ui| {
                ui.label(if shared {
                    format!(
                        "Permanently remove {name} from the shared folder and remove its detected launcher links? Usage: {usage}."
                    )
                } else {
                    format!(
                        "Remove {name}? Shared links and their source runner are kept. Usage: {usage}."
                    )
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!state.busy, egui::Button::new("Remove runner"))
                        .clicked()
                    {
                        state.remove_confirmation = None;
                        state.remove(path.clone(), &context);
                    }
                    if ui.button("Cancel").clicked() {
                        state.remove_confirmation = None;
                    }
                });
            });
    }

    if let Some(action) = state.inspection_confirmation.clone() {
        components::dialog(&context, if action.reinstall {
            "Reinstall runner?"
        } else {
            "Verify runner?"
        })
        .collapsible(false)
        .resizable(false)
        .show(&context, |ui| {
            if action.reinstall {
                ui.label(format!(
                    "Reinstall {} from {}? Close games and launchers first. The current folder will be kept as a backup.",
                    action.name, action.release.tag
                ));
            } else {
                ui.label(format!(
                    "Download {} and compare its files and permissions with {}? This is not a signature check.",
                    action.release.tag, action.name
                ));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !state.busy,
                        egui::Button::new(if action.reinstall {
                            "Reinstall runner"
                        } else {
                            "Verify runner"
                        }),
                    )
                    .clicked()
                {
                    state.inspection_confirmation = None;
                    state.inspect(action.clone(), &context);
                }
                if ui.button("Cancel").clicked() {
                    state.inspection_confirmation = None;
                }
            });
        });
    }
}

fn latest_dialog(state: &mut State, context: &egui::Context) {
    if let Some(target) = state.latest_confirmation.clone() {
        components::dialog(context, "Update Proton-GE Latest?")
            .collapsible(false).resizable(false).default_width(540.0)
            .show(context, |ui| {
                ui.label("Close games and launchers first. Latest will use the newest installed GE-Proton build, while keeping its Steam tool identifier unchanged.");
                ui.label(RichText::new(format!("Folder: {target}")).color(MUTED));
                ui.label("An independent copy is verified before replacement. The previous alias is retained as a hidden backup; copies and backups require additional disk space.");
                ui.horizontal(|ui| {
                    if ui.add_enabled(!state.busy && !state.migration.busy && !state.migration.scanning && !state.migration.separating, components::primary_button("Update Latest")).clicked() {
                        state.update_latest(target.clone(), context);
                    }
                    if ui.button("Cancel").clicked() { state.latest_confirmation = None; }
                });
            });
    }
}

fn latest_result_dialog(state: &mut State, context: &egui::Context) {
    let Some(result) = &state.latest_result else {
        return;
    };
    let mut open = true;
    let mut close = false;
    components::dialog(context, "Proton-GE Latest update")
        .open(&mut open)
        .collapsible(false)
        .default_width(640.0)
        .show(context, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            egui::ScrollArea::vertical()
                .id_salt("latest-update-result")
                .max_height((context.content_rect().height() * 0.6).min(400.0))
                .show(ui, |ui| match result {
                    Ok(message) => {
                        components::status_message(ui, message, components::StatusKind::Success);
                    }
                    Err(error) => {
                        components::status_message(ui, error, components::StatusKind::Error);
                    }
                });
            ui.add_space(10.0);
            close = ui.button("Close").clicked();
        });
    if !open || close {
        state.latest_result = None;
    }
}

fn usage_warnings(state: &State, ui: &mut egui::Ui) {
    match &state.usage {
        Some(Ok(usage)) if !usage.warnings.is_empty() => {
            Frame::new()
                .fill(Color32::from_rgb(35, 29, 18))
                .stroke(Stroke::new(1.0, Color32::from_rgb(92, 72, 34)))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    egui::CollapsingHeader::new(
                        RichText::new(format!("Runner scan warnings · {}", usage.warnings.len()))
                            .strong()
                            .color(Color32::from_rgb(252, 211, 77)),
                    )
                    .default_open(false)
                    .show(ui, |ui| {
                        for warning in &usage.warnings {
                            ui.label(
                                RichText::new(warning)
                                    .size(11.0)
                                    .color(Color32::from_rgb(252, 211, 77)),
                            );
                        }
                    });
                });
        }
        Some(Err(error)) => {
            ui.label(
                RichText::new(format!("Usage scan failed: {error}")).color(Color32::LIGHT_RED),
            );
        }
        None if state.loading_usage => {
            ui.label(RichText::new("Scanning detected runner usage…").color(MUTED));
        }
        _ => {}
    }
}

fn release_list(
    state: &mut State,
    ui: &mut egui::Ui,
    dirs: Option<&[RunnerDir]>,
    context: &egui::Context,
) {
    let releases = match state.releases.get(&state.source).cloned() {
        Some(Ok(releases)) if releases.is_empty() => {
            ui.label(RichText::new("No releases are available.").color(MUTED));
            return;
        }
        Some(Ok(releases)) => releases,
        Some(Err(error)) => {
            ui.label(RichText::new(error).color(Color32::LIGHT_RED));
            return;
        }
        None => {
            ui.label(RichText::new("Loading release list…").color(MUTED));
            return;
        }
    };
    let target = dirs.and_then(|dirs| dirs.iter().find(|dir| dir.path == state.selected_target));
    if state.installed_only && dirs.is_none() {
        ui.label(RichText::new("Waiting for installed runners…").color(MUTED));
        return;
    }

    let mut visible = 0;
    let mut remaining = false;
    for (index, release) in releases.iter().enumerate() {
        let installed = target
            .map(|dir| release_runners(&releases, release, dir))
            .unwrap_or_default();
        let aliases = target
            .map(|dir| release_aliases(&state.usage, release, dir))
            .unwrap_or_default();
        if state.installed_only && installed.is_empty() && aliases.is_empty() {
            continue;
        }
        if !state.installed_only && visible >= state.release_limit {
            remaining = true;
            break;
        }
        visible += 1;
        ui.add_space(if index == 0 { 10.0 } else { 0.0 });
        let latest = index == 0;
        if !latest {
            ui.separator();
        }
        Frame::new()
            .fill(if latest {
                Color32::from_rgb(35, 29, 57)
            } else {
                Color32::TRANSPARENT
            })
            .stroke(if latest {
                Stroke::new(1.0, Color32::from_rgb(93, 67, 144))
            } else {
                Stroke::NONE
            })
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin {
                left: 12,
                right: 12,
                top: 12,
                bottom: 12,
            })
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let wide = ui.available_width() >= 760.0;
                if wide {
                    ui.horizontal(|ui| {
                        let info_width = (ui.available_width() * 0.40).clamp(280.0, 480.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(info_width, 44.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| release_information(ui, release, &installed, &aliases, latest),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            release_controls(state, ui, target, &installed, release, context, true);
                        });
                    });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        release_information(ui, release, &installed, &aliases, latest)
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        release_controls(state, ui, target, &installed, release, context, false);
                    });
                }
                if installed.len() > 1 {
                    if let Some(dir) = target {
                        for runner in &installed {
                            ui.horizontal_wrapped(|ui| {
                                release_runner_actions(
                                    state, ui, dir, runner, release, true, false,
                                );
                            });
                        }
                    }
                }
                if installed.is_empty() && aliases.len() > 1 {
                    for alias in &aliases {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&alias.name).size(11.0).color(MUTED));
                            runner_usage(ui, &state.usage, &alias.path);
                        });
                    }
                }
            });
    }
    if visible == 0 {
        ui.label(RichText::new("No installed versions match this source and folder.").color(MUTED));
    }
    if remaining && ui.button("Show more releases").clicked() {
        state.release_limit += 15;
    }
}

fn release_information(
    ui: &mut egui::Ui,
    release: &Release,
    installed: &[&crate::runners::Runner],
    aliases: &[&crate::runners::Runner],
    latest: bool,
) {
    if latest {
        Frame::new()
            .fill(Color32::from_rgb(69, 47, 105))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin {
                left: 10,
                right: 10,
                top: 4,
                bottom: 4,
            })
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Newest release")
                        .size(12.0)
                        .strong()
                        .color(Color32::WHITE),
                );
            });
    }
    ui.vertical(|ui| {
        ui.label(
            RichText::new(&release.tag)
                .size(16.0)
                .strong()
                .color(Color32::WHITE),
        );
        let installed_names = installed
            .iter()
            .map(|runner| runner.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let mut details = if installed_names.is_empty() {
            format!("{} · {}", release.published, format_size(release.size))
        } else {
            format!(
                "{} · {} · Installed: {}",
                release.published,
                format_size(release.size),
                installed_names
            )
        };
        if !aliases.is_empty() {
            let names = aliases
                .iter()
                .map(|runner| runner.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            details.push_str(&format!(" · Alias: {names}"));
        }
        ui.label(RichText::new(details).size(12.0).color(MUTED));
    });
}

fn release_controls(
    state: &mut State,
    ui: &mut egui::Ui,
    target: Option<&RunnerDir>,
    installed: &[&crate::runners::Runner],
    release: &Release,
    context: &egui::Context,
    right_to_left: bool,
) {
    if right_to_left {
        release_primary_actions(state, ui, target, installed, release, context, true);
    }
    if ui
        .add_enabled(
            release
                .notes
                .as_ref()
                .is_some_and(|notes| !notes.trim().is_empty()),
            egui::Button::new("Changelog"),
        )
        .on_disabled_hover_text("Release notes are not available.")
        .clicked()
    {
        state.changelog = Some(release.clone());
    }
    if !right_to_left {
        release_primary_actions(state, ui, target, installed, release, context, false);
    }
}

fn release_primary_actions(
    state: &mut State,
    ui: &mut egui::Ui,
    target: Option<&RunnerDir>,
    installed: &[&crate::runners::Runner],
    release: &Release,
    context: &egui::Context,
    right_to_left: bool,
) {
    if installed.is_empty() {
        let aliases = target
            .map(|dir| release_aliases(&state.usage, release, dir))
            .unwrap_or_default();
        if !right_to_left && aliases.len() == 1 {
            for alias in &aliases {
                runner_usage(ui, &state.usage, &alias.path);
            }
        }
        if ui
            .add_enabled(
                !state.busy && target.is_some(),
                components::primary_button(if aliases.is_empty() { "Install" } else { "Install separate copy" }),
            )
            .on_hover_text(if aliases.is_empty() {
                "Install this release in the selected folder."
            } else {
                "Install a versioned copy. GE-Proton also updates Latest to the newest installed build; Steam's tool identifier is preserved."
            })
            .clicked()
        {
            state.selected_release = Some(release.tag.clone());
            state.install(context);
        }
        if right_to_left && aliases.len() == 1 {
            for alias in &aliases {
                runner_usage(ui, &state.usage, &alias.path);
            }
        }
    } else if installed.len() == 1 {
        if let Some(dir) = target {
            release_runner_actions(state, ui, dir, installed[0], release, false, right_to_left);
        }
    }
}

fn release_runner_actions(
    state: &mut State,
    ui: &mut egui::Ui,
    dir: &RunnerDir,
    runner: &crate::runners::Runner,
    release: &Release,
    show_name: bool,
    right_to_left: bool,
) {
    if show_name {
        ui.label(RichText::new(&runner.name).size(11.0).color(MUTED))
            .on_hover_text(&runner.path);
    }
    if !right_to_left {
        runner_usage(ui, &state.usage, &runner.path);
    }
    if right_to_left {
        uninstall_button(state, ui, dir, runner);
    }
    if !runner.shared_link {
        let actions = if right_to_left {
            [("Reinstall", true), ("Verify", false)]
        } else {
            [("Verify", false), ("Reinstall", true)]
        };
        for (label, reinstall) in actions {
            if ui
                .add_enabled(!state.busy, egui::Button::new(label))
                .clicked()
            {
                state.remove_confirmation = None;
                state.inspection_confirmation = Some(InspectionConfirmation {
                    release: release.clone(),
                    source: state.source.clone(),
                    target: dir.path.clone(),
                    name: runner.name.clone(),
                    reinstall,
                });
            }
        }
    }
    if right_to_left {
        runner_usage(ui, &state.usage, &runner.path);
    } else {
        uninstall_button(state, ui, dir, runner);
    }
}

fn uninstall_button(
    state: &mut State,
    ui: &mut egui::Ui,
    dir: &RunnerDir,
    runner: &crate::runners::Runner,
) {
    if ui
        .add_enabled(!state.busy, components::destructive_button("Uninstall"))
        .clicked()
    {
        state.remove_confirmation = Some((
            runner.path.clone(),
            runner.name.clone(),
            dir.launcher == "shared",
            usage_label(&state.usage, &runner.path),
        ));
    }
}

fn release_runners<'a>(
    releases: &[Release],
    release: &Release,
    dir: &'a RunnerDir,
) -> Vec<&'a crate::runners::Runner> {
    dir.runners
        .iter()
        .filter(|runner| {
            matching_release(releases, &runner.name).is_some_and(|found| found.tag == release.tag)
        })
        .collect()
}

fn release_aliases<'a>(
    usage: &Option<Result<UsageResult, String>>,
    release: &Release,
    dir: &'a RunnerDir,
) -> Vec<&'a crate::runners::Runner> {
    let Some(Ok(usage)) = usage else {
        return Vec::new();
    };
    dir.runners
        .iter()
        .filter(|runner| {
            usage.runners.iter().any(|count| {
                count.path == runner.path
                    && count.alias_version.as_deref() == Some(release.tag.as_str())
            })
        })
        .collect()
}

fn source_info(
    id: &str,
) -> Option<&'static (&'static str, &'static str, &'static str, &'static str)> {
    SOURCES.iter().find(|source| source.0 == id)
}

pub(super) fn migration_dialog(state: &mut State, context: &egui::Context) {
    let can_close =
        !state.migration.scanning && !state.migration.busy && !state.migration.separating;
    let mut is_open = state.migration.open;
    let mut window = components::dialog(context, "Shared runners")
        .collapsible(false)
        .resizable(true)
        .vscroll(true)
        .default_width(620.0)
        .default_height(680.0);
    if can_close {
        window = window.open(&mut is_open);
    }
    window.show(context, |ui| {
        if state.migration.welcome {
            ui.label(
                RichText::new(
                    "Use one shared folder for compatible launchers and import existing runners. Original copies are kept as backups.",
                )
                .color(MUTED),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("Set up shared runners").clicked() {
                    state.scan_migration(context);
                }
                if ui.button("Decide later").clicked() {
                    state.decide_later();
                }
            });
            return;
        }
        if state.migration.disable_confirmation {
            ui.label(
                RichText::new(
                    "Shared runner links can be kept, or replaced with verified independent copies. Shared originals are not deleted.",
                )
                .color(MUTED),
            );
            if state.migration.separating {
                ui.add_space(8.0);
                components::loading_message(ui, "Creating and verifying independent runner copies…");
            }
            if let Some(result) = &state.migration.separation_result {
                ui.add_space(8.0);
                ui.label(format!("Created {} independent copies.", result.copied));
                if !result.errors.is_empty() {
                    ui.label(RichText::new(result.errors.join("\n")).color(Color32::LIGHT_RED));
                }
                if !result.warnings.is_empty() {
                    ui.label(
                        RichText::new(result.warnings.join("\n"))
                            .color(Color32::from_rgb(252, 211, 77)),
                    );
                }
            }
            if let Some(error) = &state.migration.error {
                ui.add_space(8.0);
                ui.label(RichText::new(error).color(Color32::LIGHT_RED));
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!state.migration.separating, egui::Button::new("Keep existing links"))
                    .clicked()
                {
                    state.disable_sharing(false, context);
                }
                if ui
                    .add_enabled(
                        !state.migration.separating,
                        egui::Button::new("Replace links with independent copies"),
                    )
                    .clicked()
                {
                    state.disable_sharing(true, context);
                }
                if can_close && ui.button("Cancel").clicked() {
                    state.migration.open = false;
                }
            });
            return;
        }

        ui.label(
            RichText::new(
                "Choose a source for each runner. Existing shared copies are never overwritten; other original copies are kept.",
            )
            .color(MUTED),
        );
        ui.label(
            RichText::new(
                "Close launchers and games before continuing. Verified originals are replaced by links; hidden backups remain beside the original folders.",
            )
            .size(11.0)
            .color(Color32::from_rgb(252, 211, 77)),
        );

        if state.migration.scanning {
            ui.add_space(12.0);
            components::loading_message(ui, "Scanning installed runners…");
        }

        if let Some(error) = &state.migration.error {
            ui.add_space(8.0);
            ui.label(RichText::new(error).color(Color32::LIGHT_RED));
        }

        if let Some(plan) = &state.migration.plan {
            egui::ScrollArea::vertical()
                .id_salt("migration-candidates")
                .max_height(280.0)
                .show(ui, |ui| {
                    if plan.groups.is_empty() {
                        ui.label(
                            RichText::new(
                                "No existing runners found. You can still install future runners into the shared folder.",
                            )
                            .color(MUTED),
                        );
                    }
                    for group in &plan.groups {
                        Frame::new()
                            .fill(PANEL)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.strong(&group.name);
                                    ui.label(
                                        RichText::new(&group.kind)
                                            .size(10.0)
                                            .color(MUTED),
                                    );
                                });
                                let choice = state
                                    .migration
                                    .choices
                                    .entry((group.kind.clone(), group.name.clone()))
                                    .or_default();
                                let selected_text = migration_choice_label(group, choice);
                                ui.add_enabled_ui(!state.migration.busy, |ui| {
                                    egui::ComboBox::from_id_salt((&group.kind, &group.name))
                                        .selected_text(selected_text)
                                        .show_ui(ui, |ui| {
                                        if group.shared_blocked {
                                            ui.selectable_value(
                                                choice,
                                                "skip".to_string(),
                                                "Skip — shared destination is occupied",
                                            );
                                        } else {
                                            if !group.shared_exists
                                                || !group.candidates.is_empty()
                                            {
                                                ui.selectable_value(
                                                    choice,
                                                    String::new(),
                                                    "Choose an option…",
                                                );
                                            }
                                            if group.shared_exists {
                                                ui.selectable_value(
                                                    choice,
                                                    "shared".to_string(),
                                                    "Use existing shared copy",
                                                );
                                            } else {
                                                for (index, candidate) in
                                                    group.candidates.iter().enumerate()
                                                {
                                                    ui.selectable_value(
                                                        choice,
                                                        format!("source:{index}"),
                                                        format!(
                                                            "{} — {}",
                                                            candidate.label, candidate.path
                                                        ),
                                                    );
                                                }
                                            }
                                            ui.selectable_value(
                                                choice,
                                                "skip".to_string(),
                                                "Skip",
                                            );
                                        }
                                        });
                                });
                            });
                        ui.add_space(5.0);
                    }
                });

            if !plan.warnings.is_empty() {
                ui.add_space(6.0);
                egui::CollapsingHeader::new(
                    RichText::new(format!("Runner scan warnings · {}", plan.warnings.len()))
                        .color(Color32::from_rgb(252, 211, 77)),
                )
                .default_open(false)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("migration-scan-warnings")
                        .max_height(120.0)
                        .show(ui, |ui| {
                            for warning in &plan.warnings {
                                ui.label(
                                    RichText::new(warning)
                                        .size(11.0)
                                        .color(Color32::from_rgb(252, 211, 77)),
                                );
                            }
                        });
                });
            }

            ui.add_enabled(
                !state.migration.busy,
                egui::Checkbox::new(
                    &mut state.migration.allow_flatpak,
                    "Grant detected Flatpak launchers persistent read-only access",
                ),
            );
            ui.label(
                RichText::new(
                    "Required before replacing a Flatpak original with a shared link. This changes per-user Flatpak permissions.",
                )
                .size(10.0)
                .color(MUTED),
            );
        }

        if state.migration.busy {
            ui.add_space(8.0);
            ui.label(RichText::new("Migrating runners… Keep the application open.").strong());
            if let Some(progress) = &state.migration.progress {
                let fraction = if progress.total == 0 {
                    0.0
                } else {
                    (progress.completed as f32 / progress.total as f32).clamp(0.0, 0.99)
                };
                ui.add(egui::ProgressBar::new(fraction).show_percentage());
                ui.label(
                    RichText::new(format!(
                        "{} of {} estimated file operations",
                        progress.completed, progress.total
                    ))
                    .size(10.0)
                    .color(MUTED),
                );
            }
        }
        if !state.migration.log.is_empty() {
            egui::ScrollArea::vertical()
                .id_salt("migration-log")
                .max_height(120.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for line in &state.migration.log {
                        ui.label(RichText::new(line).monospace().size(10.0));
                    }
                });
        }

        if let Some(result) = &state.migration.result {
            ui.add_space(8.0);
            ui.label(format!(
                "Copied {}; created {} links.",
                result.copied, result.linked
            ));
            if !result.errors.is_empty() {
                egui::CollapsingHeader::new(
                    RichText::new(format!("Migration errors · {}", result.errors.len()))
                        .color(Color32::LIGHT_RED),
                )
                .default_open(true)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("migration-result-errors")
                        .max_height(140.0)
                        .show(ui, |ui| {
                            for error in &result.errors {
                                ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                            }
                        });
                });
            }
            if !result.warnings.is_empty() {
                egui::CollapsingHeader::new(
                    RichText::new(format!("Migration warnings · {}", result.warnings.len()))
                        .color(Color32::from_rgb(252, 211, 77)),
                )
                .default_open(false)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("migration-result-warnings")
                        .max_height(140.0)
                        .show(ui, |ui| {
                            for warning in &result.warnings {
                                ui.label(
                                    RichText::new(warning)
                                        .color(Color32::from_rgb(252, 211, 77)),
                                );
                            }
                        });
                });
            }
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if state.migration.plan.is_some()
                && ui
                    .add_enabled(
                        !state.migration.busy && !state.migration.scanning,
                        components::primary_button("Enable and migrate"),
                    )
                    .clicked()
            {
                state.migrate_selected(context);
            }
            if ui
                .add_enabled(
                    !state.migration.busy && !state.migration.scanning,
                    egui::Button::new(if state.migration.plan.is_some() {
                        "Rescan"
                    } else {
                        "Retry scan"
                    }),
                )
                .clicked()
            {
                state.scan_migration(context);
            }
            if can_close && ui.button("Decide later").clicked() {
                state.decide_later();
            }
        });
    });
    if can_close {
        state.migration.open = state.migration.open && is_open;
        if !state.migration.open && !state.sharing.decided {
            state.decide_later();
        }
    }
}

fn sharing_preferences_path() -> PathBuf {
    crate::launchers::config_home().join("penguindb-desktop/runner-sharing.json")
}

fn load_sharing_preferences() -> Result<SharingPreferences, String> {
    load_sharing_preferences_at(&sharing_preferences_path())
}

fn load_sharing_preferences_at(path: &Path) -> Result<SharingPreferences, String> {
    match fs::read_to_string(path) {
        Ok(contents) => serde_json::from_str(&contents)
            .map_err(|error| format!("Cannot read {}: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(SharingPreferences::default())
        }
        Err(error) => Err(format!("Cannot read {}: {error}", path.display())),
    }
}

fn save_sharing_preferences(preferences: SharingPreferences) -> Result<(), String> {
    save_sharing_preferences_at(&sharing_preferences_path(), preferences)
}

fn save_sharing_preferences_at(path: &Path, preferences: SharingPreferences) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or("Invalid runner sharing preferences path")?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Cannot create {}: {error}", parent.display()))?;
    let contents = serde_json::to_vec_pretty(&preferences).map_err(|error| error.to_string())?;
    fs::write(&path, contents).map_err(|error| format!("Cannot write {}: {error}", path.display()))
}

fn migration_choice_label(group: &crate::runner_migration::Group, choice: &str) -> String {
    if choice == "skip" {
        return if group.shared_blocked {
            "Skip — shared destination is occupied".into()
        } else {
            "Skip".into()
        };
    }
    if choice == "shared" && group.shared_exists {
        return "Use existing shared copy".into();
    }
    if let Some(candidate) = choice
        .strip_prefix("source:")
        .and_then(|index| index.parse::<usize>().ok())
        .and_then(|index| group.candidates.get(index))
    {
        return format!("{} — {}", candidate.label, candidate.path);
    }
    "Choose an option…".into()
}

fn matching_release<'a>(releases: &'a [Release], name: &str) -> Option<&'a Release> {
    if let Some(release) = releases.iter().find(|release| release.tag == name) {
        return Some(release);
    }

    let mut matching = releases
        .iter()
        .filter(|release| is_installed_name(name, &release.tag));
    let release = matching.next()?;
    matching.next().is_none().then_some(release)
}

fn is_installed_name(name: &str, tag: &str) -> bool {
    for version in std::iter::once(tag).chain(tag.strip_prefix('v')) {
        if version.is_empty() {
            continue;
        }
        for (start, _) in name.match_indices(version) {
            let end = start + version.len();
            let boundary = |byte: Option<&u8>| {
                byte.map_or(true, |byte| !byte.is_ascii_alphanumeric() && *byte != b'.')
            };
            let before = start
                .checked_sub(1)
                .and_then(|index| name.as_bytes().get(index));
            let after = name.as_bytes().get(end);
            if boundary(before) && boundary(after) {
                return true;
            }
        }
    }
    false
}

fn format_size(bytes: u64) -> String {
    if bytes >= 1 << 30 {
        format!("{:.1} GB", bytes as f64 / (1 << 30) as f64)
    } else {
        format!("{} MB", (bytes / (1 << 20)).max(1))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/runners.rs"]
mod tests;

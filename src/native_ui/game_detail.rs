use super::{Color32, NativeApp, RichText, MUTED, PURPLE};
use eframe::egui;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use super::report;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameDetail {
    title: String,
    cover: Option<String>,
    rating: Option<String>,
    report_count: u32,
    anticheat: Option<String>,
    #[serde(default)]
    launchers: Vec<GameLauncher>,
    summary: Option<String>,
    storyline: Option<String>,
    release_date: Option<String>,
    #[serde(default)]
    genres: Vec<String>,
    #[serde(default)]
    themes: Vec<String>,
    #[serde(default)]
    modes: Vec<String>,
    #[serde(default)]
    platforms: Vec<String>,
    #[serde(default)]
    developers: Vec<String>,
    #[serde(default)]
    publishers: Vec<String>,
    #[serde(default)]
    engines: Vec<String>,
    score: Option<f64>,
    website: Option<String>,
    proton_tier: Option<String>,
    proton_reports: Option<u32>,
    requirements: Option<Requirements>,
    url: String,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameLauncher {
    #[serde(rename = "type")]
    kind: String,
    app_id: String,
}

#[derive(Clone, Deserialize)]
struct Requirements {
    platforms: BTreeMap<String, BTreeMap<String, BTreeMap<String, Value>>>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    rating: String,
    launcher: Option<String>,
    runner: Option<String>,
    notes: Option<String>,
    launch_args: Option<String>,
    distro: Option<String>,
    gpu: Option<Value>,
    driver: Option<Value>,
}

#[derive(Deserialize)]
struct ReportsResponse {
    reports: Vec<Report>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Extras {
    #[serde(default)]
    variants: Vec<ExtraGame>,
    #[serde(default)]
    mods: Vec<ExtraGame>,
    #[serde(default)]
    videos: Vec<ExtraVideo>,
    #[serde(default)]
    screenshots: Vec<ExtraScreenshot>,
    #[serde(default)]
    guides: Vec<ExtraGuide>,
    #[serde(default)]
    articles: Vec<ExtraArticle>,
}

#[derive(Clone, Deserialize)]
struct ExtraGame {
    slug: String,
    title: String,
    kind: String,
    rating: Option<String>,
}

#[derive(Clone, Deserialize)]
struct ExtraVideo {
    url: String,
    title: Option<String>,
}

#[derive(Clone, Deserialize)]
struct ExtraScreenshot {
    url: String,
    title: Option<String>,
}

#[derive(Clone, Deserialize)]
struct ExtraGuide {
    title: String,
    excerpt: String,
    language: String,
    category: String,
    url: String,
}

#[derive(Clone, Deserialize)]
struct ExtraArticle {
    title: String,
    excerpt: Option<String>,
    url: String,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum ExtrasTab {
    #[default]
    Variants,
    Mods,
    Videos,
    Screenshots,
    Guides,
    Articles,
}

impl ExtrasTab {
    fn label(self) -> &'static str {
        match self {
            Self::Variants => "Variants",
            Self::Mods => "Mods",
            Self::Videos => "Videos",
            Self::Screenshots => "Screenshots",
            Self::Guides => "Guides",
            Self::Articles => "Articles",
        }
    }
}

struct LoadTask {
    sequence: u64,
    result: Result<(GameDetail, Vec<Report>, Result<Extras, String>), String>,
}

#[derive(Clone)]
struct RunnerTarget {
    launcher: String,
    id: String,
    game_title: String,
    runner_name: String,
    runner_path: String,
    runner_kind: String,
}

#[derive(Clone)]
struct RunnerConfirm {
    target: RunnerTarget,
    close_manually: bool,
}

enum RunnerTask {
    Directories(Result<Vec<crate::runners::RunnerDir>, String>),
    Applied(RunnerTarget, Result<String, String>),
}

pub(super) struct State {
    slug: String,
    back_page: super::Page,
    launcher_target: Option<(String, String, bool)>,
    sequence: u64,
    loading: bool,
    data: Option<Result<(GameDetail, Vec<Report>, Result<Extras, String>), String>>,
    extras_tab: ExtrasTab,
    link_error: Option<String>,
    report_notice: Option<String>,
    report: report::State,
    tx: Sender<LoadTask>,
    rx: Receiver<LoadTask>,
    runner_tx: Sender<RunnerTask>,
    runner_rx: Receiver<RunnerTask>,
    runner_dirs: Option<Result<Vec<crate::runners::RunnerDir>, String>>,
    runner_loading: bool,
    runner_busy: Option<String>,
    runner_notice: Option<(String, bool)>,
    runner_confirm: Option<RunnerConfirm>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        let (runner_tx, runner_rx) = mpsc::channel();
        Self {
            slug: String::new(),
            back_page: super::Page::Games,
            launcher_target: None,
            sequence: 0,
            loading: false,
            data: None,
            extras_tab: ExtrasTab::default(),
            link_error: None,
            report_notice: None,
            report: report::State::default(),
            tx,
            rx,
            runner_tx,
            runner_rx,
            runner_dirs: None,
            runner_loading: false,
            runner_busy: None,
            runner_notice: None,
            runner_confirm: None,
        }
    }
}

impl State {
    pub(super) fn open(&mut self, slug: String, context: &egui::Context) {
        self.sequence = self.sequence.wrapping_add(1);
        self.slug = slug.clone();
        self.launcher_target = None;
        self.loading = true;
        self.data = None;
        self.link_error = None;
        self.report_notice = None;
        self.runner_notice = None;
        self.runner_confirm = None;
        let sequence = self.sequence;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(load_game(&slug)));
            let _ = sender.send(LoadTask { sequence, result });
            context.request_repaint();
        });
    }

    pub(super) fn open_from_launcher(
        &mut self,
        slug: String,
        launcher: String,
        id: String,
        installed: bool,
        context: &egui::Context,
    ) {
        self.open(slug, context);
        self.launcher_target = Some((launcher, id, installed));
        self.back_page = super::Page::Launchers;
    }

    fn poll(&mut self) {
        while let Ok(task) = self.rx.try_recv() {
            if task.sequence != self.sequence {
                continue;
            }

            self.loading = false;
            self.data = Some(task.result);
        }
        while let Ok(task) = self.runner_rx.try_recv() {
            match task {
                RunnerTask::Directories(result) => {
                    self.runner_loading = false;
                    self.runner_dirs = Some(result);
                }
                RunnerTask::Applied(target, Ok(_)) => {
                    self.runner_busy = None;
                    self.runner_notice = Some((
                        format!("Set {} to {}.", target.game_title, target.runner_name),
                        true,
                    ));
                }
                RunnerTask::Applied(target, Err(error)) if error == "steam_running" => {
                    self.runner_busy = None;
                    self.runner_confirm = Some(RunnerConfirm {
                        target,
                        close_manually: false,
                    });
                }
                RunnerTask::Applied(target, Err(error)) if error == "steam_closed_required" => {
                    self.runner_busy = None;
                    self.runner_confirm = Some(RunnerConfirm {
                        target,
                        close_manually: true,
                    });
                }
                RunnerTask::Applied(_, Err(error)) => {
                    self.runner_busy = None;
                    self.runner_notice = Some((error, false));
                }
            }
        }
    }

    pub(super) fn set_back_page(&mut self, page: super::Page) {
        self.back_page = page;
    }

    fn load_runners(&mut self, context: &egui::Context) {
        if self.runner_dirs.is_some() || self.runner_loading {
            return;
        }
        self.runner_loading = true;
        let sender = self.runner_tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(crate::runners::list_runners()));
            let _ = sender.send(RunnerTask::Directories(result));
            context.request_repaint();
        });
    }

    fn apply_runner(
        &mut self,
        target: RunnerTarget,
        restart_steam: bool,
        steam_closed: bool,
        context: &egui::Context,
    ) {
        self.runner_busy = Some(target.game_title.clone());
        self.runner_notice = None;
        let sender = self.runner_tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(async {
                        match target.launcher.as_str() {
                            "steam" => {
                                crate::apply::apply_steam(
                                    vec![crate::apply::SteamChange {
                                        appid: target.id.clone(),
                                        options: None,
                                        tool: Some(target.runner_name.clone()),
                                    }],
                                    restart_steam,
                                    steam_closed,
                                )
                                .await
                            }
                            "lutris" => {
                                crate::apply::set_lutris_runner(
                                    target.id.clone(),
                                    target.runner_name.clone(),
                                )
                                .await
                            }
                            "heroic" => {
                                crate::apply::set_heroic_runner(
                                    target.id.clone(),
                                    target.runner_path.clone(),
                                    target.runner_kind == "proton",
                                )
                                .await
                            }
                            _ => Err("Runner selection is not supported for this launcher.".into()),
                        }
                    })
                });
            let _ = sender.send(RunnerTask::Applied(target, result));
            context.request_repaint();
        });
    }
}

async fn load_game(
    slug: &str,
) -> Result<(GameDetail, Vec<Report>, Result<Extras, String>), String> {
    if slug.is_empty()
        || !slug
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err("Invalid game slug.".into());
    }
    let (game, reports, extras) = tokio::join!(
        crate::api::request(
            reqwest::Method::GET,
            super::API_BASE.to_string(),
            format!("/games/{slug}"),
            None,
            None,
        ),
        crate::api::request(
            reqwest::Method::GET,
            super::API_BASE.to_string(),
            format!("/games/{slug}/reports"),
            None,
            None,
        ),
        crate::api::request(
            reqwest::Method::GET,
            super::API_BASE.to_string(),
            format!("/games/{slug}/extras"),
            None,
            None,
        ),
    );
    let game =
        serde_json::from_value(game?).map_err(|error| format!("Invalid game response: {error}"))?;
    let reports = serde_json::from_value::<ReportsResponse>(reports?)
        .map_err(|error| format!("Invalid reports response: {error}"))?;
    let extras = extras.and_then(|value| {
        serde_json::from_value(value).map_err(|error| format!("Invalid extras response: {error}"))
    });
    Ok((game, reports.reports, extras))
}

pub(super) fn page(app: &mut NativeApp, ui: &mut egui::Ui) {
    let context = ui.ctx().clone();
    let state = &mut app.game_detail;
    state.poll();
    state.load_runners(&context);
    let mut open_game = None;
    let mut runner_request = None;
    let mut import_profile_request = None;
    let mut link_error = state.link_error.clone();
    ui.add_space(16.0);
    let back_label = match state.back_page {
        super::Page::Launchers => "Back to Launchers",
        _ => "Back to Games",
    };
    if ui.button(back_label).clicked() {
        app.page = state.back_page;
        return;
    }
    if let Some(error) = &app.profile_error {
        ui.colored_label(
            Color32::LIGHT_RED,
            format!("Native profiles cannot be saved or loaded: {error}"),
        );
    }

    if state.loading {
        ui.add_space(16.0);
        super::components::loading_message(ui, "Loading game details…");
    }
    if let Some(title) = &state.runner_busy {
        super::components::loading_message(ui, format!("Applying runner to {title}…"));
    }
    match state.data.clone() {
        Some(Ok((game, reports, extras))) => {
            let runner_dirs = state.runner_dirs.clone();
            let local_launchers = app
                .home
                .as_ref()
                .and_then(|home| home.launchers.as_ref().ok());
            app.cover_art
                .request_many(&context, game.cover.clone().into_iter().collect::<Vec<_>>());
            ui.add_space(12.0);
            super::components::panel().show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    app.cover_art
                        .show(ui, game.cover.as_deref(), egui::vec2(144.0, 192.0));
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(&game.title)
                                    .heading()
                                    .size(30.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .wrap(),
                        );
                        ui.horizontal_wrapped(|ui| {
                            if let Some(rating) = &game.rating {
                                super::components::rating_badge(ui, rating);
                            }
                            ui.label(
                                RichText::new(format!("{} reports", game.report_count))
                                    .size(12.0)
                                    .color(MUTED),
                            );
                            if let Some(anticheat) = &game.anticheat {
                                ui.label(
                                    RichText::new(format!("Anti-cheat: {anticheat}"))
                                        .size(11.0)
                                        .color(Color32::LIGHT_RED),
                                );
                            }
                        });
                        ui.add_space(12.0);
                        if ui
                            .add(super::components::primary_button(
                                "Add compatibility report",
                            ))
                            .clicked()
                        {
                            state.report.open(
                                state.slug.clone(),
                                game.title.clone(),
                                game.platforms.clone(),
                                &context,
                            );
                        }
                    });
                })
            });

            section(ui, "About", |ui| {
                if let Some(summary) = &game.summary {
                    ui.label(RichText::new(summary).color(Color32::from_rgb(209, 213, 219)));
                }
                if let Some(storyline) = &game.storyline {
                    ui.collapsing("Storyline", |ui| {
                        ui.label(RichText::new(storyline).color(MUTED));
                    });
                }
                fact(ui, "Released", game.release_date.clone());
                fact(ui, "Developers", joined(&game.developers));
                fact(ui, "Publishers", joined(&game.publishers));
                fact(ui, "Genres", joined(&game.genres));
                fact(ui, "Themes", joined(&game.themes));
                fact(ui, "Modes", joined(&game.modes));
                fact(ui, "Platforms", joined(&game.platforms));
                fact(ui, "Engine", joined(&game.engines));
                if let Some(score) = game.score {
                    fact(ui, "Score", Some(format!("{score} / 10")));
                }
                if let Some(tier) = &game.proton_tier {
                    fact(
                        ui,
                        "ProtonDB",
                        Some(match game.proton_reports {
                            Some(count) => format!("{tier} · {count} reports"),
                            None => tier.clone(),
                        }),
                    );
                }
                for launcher in &game.launchers {
                    fact(
                        ui,
                        "Launcher ID",
                        Some(format!("{} · {}", launcher.kind, launcher.app_id)),
                    );
                }
                if let Some(url) = &game.website {
                    if ui.link("Official website").clicked() {
                        if let Err(error) = crate::system::open_url(url.clone()) {
                            ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                        }
                    }
                }
                if ui.link("Open on PenguinDB").clicked() {
                    if let Err(error) = crate::system::open_url(game.url.clone()) {
                        ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                    }
                }
            });

            if let Some(requirements) = &game.requirements {
                for (platform, tiers) in &requirements.platforms {
                    section(ui, &format!("System requirements · {platform}"), |ui| {
                        for (tier, values) in tiers {
                            ui.label(
                                RichText::new(tier)
                                    .strong()
                                    .color(Color32::from_rgb(196, 181, 253)),
                            );
                            for (name, value) in values {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(name).color(MUTED));
                                    ui.label(
                                        RichText::new(value_text(value)).color(Color32::WHITE),
                                    );
                                });
                            }
                            ui.add_space(5.0);
                        }
                    });
                }
            }

            match extras {
                Ok(extras) => render_extras(
                    ui,
                    &extras,
                    &mut state.extras_tab,
                    &mut open_game,
                    &mut link_error,
                ),
                Err(error) => section(ui, "Extras", |ui| {
                    ui.label(
                        RichText::new(format!("Could not load game extras: {error}"))
                            .color(Color32::LIGHT_RED),
                    );
                }),
            }

            ui.add_space(12.0);
            ui.heading(
                RichText::new("Reports")
                    .size(18.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            if reports.is_empty() {
                ui.label(RichText::new("No reports yet.").color(MUTED));
            }
            if let Some(Err(error)) = &runner_dirs {
                ui.label(
                    RichText::new(format!("Could not scan installed runners: {error}"))
                        .size(11.0)
                        .color(Color32::LIGHT_RED),
                );
            }
            for report in reports {
                section(ui, &report.rating, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if let Some(launcher) = &report.launcher {
                            ui.label(RichText::new(launcher).color(Color32::WHITE));
                        }
                        if let Some(runner) = &report.runner {
                            ui.label(RichText::new(format!("· {runner}")).color(MUTED));
                        }
                    });
                    let system = [
                        report.distro.clone(),
                        report.gpu.as_ref().map(value_text),
                        report.driver.as_ref().map(value_text),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" · ");
                    if !system.is_empty() {
                        ui.label(RichText::new(system).size(11.0).color(MUTED));
                    }
                    if let Some(args) = &report.launch_args {
                        ui.label(
                            RichText::new(format!("Launch options: {args}"))
                                .monospace()
                                .color(MUTED),
                        );
                    }
                    if let Some(notes) = &report.notes {
                        ui.label(RichText::new(notes).color(Color32::from_rgb(209, 213, 219)));
                    }
                    let local_target = local_game_target(
                        &game,
                        &report,
                        local_launchers,
                        state.launcher_target.as_ref(),
                    );
                    if let Some(runner_name) = &report.runner {
                        if let Some(target) = runner_target(
                            &game,
                            &report,
                            local_launchers,
                            runner_dirs.as_ref().and_then(|result| result.as_ref().ok()),
                            state.launcher_target.as_ref(),
                        ) {
                            if ui
                                .add_enabled(
                                    state.runner_busy.is_none(),
                                    egui::Button::new(format!("Use this runner: {runner_name}")),
                                )
                                .clicked()
                            {
                                runner_request = Some(target);
                            }
                        } else if state.runner_loading {
                            super::components::loading_message(
                                ui,
                                RichText::new("Checking installed runners…")
                                    .size(10.0)
                                    .color(MUTED),
                            );
                        } else if matches!(
                            report.launcher.as_deref().and_then(supported_launcher),
                            Some("steam" | "lutris" | "heroic")
                        ) {
                            ui.label(
                                RichText::new(format!(
                                    "Runner {runner_name} is not installed for a matching local game."
                                ))
                                .size(10.0)
                                .color(MUTED),
                            );
                        }
                    }
                    if let Some((launcher, id)) = local_target {
                        if let Some(args) = report
                            .launch_args
                            .as_deref()
                            .filter(|args| !args.trim().is_empty())
                        {
                            if ui
                                .add_enabled(
                                    app.profile_error.is_none(),
                                    egui::Button::new("Try this"),
                                )
                                .clicked()
                            {
                                import_profile_request = Some((
                                    launcher,
                                    id,
                                    format!(
                                        "{} ({})",
                                        game.title,
                                        report
                                            .runner
                                            .as_deref()
                                            .or(report.launcher.as_deref())
                                            .unwrap_or("report")
                                    ),
                                    args.to_string(),
                                ));
                            }
                        }
                    }
                });
            }
        }
        Some(Err(error)) => {
            ui.add_space(16.0);
            ui.label(RichText::new(error).color(Color32::LIGHT_RED));
        }
        None if !state.loading => {
            ui.add_space(16.0);
            ui.label(RichText::new("Choose a game from the catalogue.").color(MUTED));
        }
        None => {}
    }
    if let Some(slug) = open_game {
        state.open(slug, &ui.ctx().clone());
    } else {
        state.link_error = link_error;
    }
    if let Some(target) = runner_request {
        state.apply_runner(target, false, false, &context);
    }
    if let Some((launcher, game_id, name, launch_options)) = import_profile_request {
        let profile_id = format!("report-{}", profile_timestamp());
        match crate::profiles::ProfileStore::from_launch_options(
            &launch_options,
            profile_id.clone(),
            name.clone(),
        ) {
            Ok(profile) => {
                app.profiles.profiles.push(profile);
                let assignment_key = format!("{launcher}:{game_id}");
                let previous_assignment = app
                    .profiles
                    .assignments
                    .insert(assignment_key.clone(), profile_id);
                match app.profiles.save() {
                    Ok(()) => {
                        app.profile_error = None;
                        state.runner_notice = Some((
                            format!(
                                "Created and assigned “{name}”. Review it in Environment, then apply."
                            ),
                            true,
                        ));
                    }
                    Err(error) => {
                        app.profiles.profiles.pop();
                        match previous_assignment {
                            Some(previous) => {
                                app.profiles.assignments.insert(assignment_key, previous);
                            }
                            None => {
                                app.profiles.assignments.remove(&assignment_key);
                            }
                        }
                        app.profile_error = Some(error.clone());
                        state.runner_notice = Some((
                            format!("Could not save the imported profile: {error}"),
                            false,
                        ));
                    }
                }
            }
            Err(error) => state.runner_notice = Some((error, false)),
        }
    }
    if let Some((notice, success)) = &state.runner_notice {
        ui.colored_label(
            if *success {
                Color32::from_rgb(110, 231, 183)
            } else {
                Color32::LIGHT_RED
            },
            notice,
        );
    }
    if let Some(confirm) = state.runner_confirm.clone() {
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        super::components::dialog(&context, if confirm.close_manually {
            "Close Steam before applying"
        } else {
            "Restart Steam to apply runner"
        })
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(&context, |ui| {
            if confirm.close_manually {
                ui.label("Close Flatpak Steam manually, then continue to update its compatibility tool.");
            } else {
                ui.label("Steam is running. PenguinDB can close Steam, update the compatibility tool, and restart it.");
            }
            match super::components::confirmation_actions(
                ui,
                egui::Button::new(if confirm.close_manually {
                    "I closed Steam; apply"
                } else {
                    "Close, apply & restart"
                }),
                state.runner_busy.is_none(),
            ) {
                Some(super::components::ConfirmationAction::Confirm) => {
                    apply = true;
                }
                Some(super::components::ConfirmationAction::Cancel) => {
                    cancel = true;
                }
                None => {}
            }
        });
        if apply {
            state.runner_confirm = None;
            state.apply_runner(
                confirm.target,
                !confirm.close_manually,
                confirm.close_manually,
                &context,
            );
        } else if cancel || !open {
            state.runner_confirm = None;
        }
    }
    state.report.render(&context);
    if state.report.take_submitted() {
        state.open(state.slug.clone(), &context);
        state.report_notice = Some("Compatibility report submitted. Thank you.".into());
    }
    if let Some(notice) = &state.report_notice {
        ui.colored_label(Color32::from_rgb(110, 231, 183), notice);
    }
    if let Some(error) = &state.link_error {
        ui.label(RichText::new(error).color(Color32::LIGHT_RED));
    }
}

fn section(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(10.0);
    super::components::panel().show(ui, |ui| {
        ui.label(
            RichText::new(title)
                .size(16.0)
                .strong()
                .color(Color32::WHITE),
        );
        ui.add_space(6.0);
        content(ui);
    });
}

fn supported_launcher(value: &str) -> Option<&'static str> {
    let value = value.to_ascii_lowercase();
    if value.contains("steam") {
        Some("steam")
    } else if value.contains("lutris") {
        Some("lutris")
    } else if value.contains("heroic") {
        Some("heroic")
    } else {
        None
    }
}

fn runner_key(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .flat_map(char::to_lowercase)
        .collect()
}

fn profile_timestamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

fn runner_kind_supported(launcher: &str, kind: &str) -> bool {
    match launcher {
        "steam" => kind == "proton",
        "lutris" => kind == "wine",
        "heroic" => matches!(kind, "proton" | "wine"),
        _ => false,
    }
}

fn find_installed_runner<'a>(
    dirs: &'a [crate::runners::RunnerDir],
    launcher: &str,
    requested: &str,
) -> Option<(&'a crate::runners::RunnerDir, &'a crate::runners::Runner)> {
    let requested = runner_key(requested);
    dirs.iter()
        .filter(|dir| dir.launcher == launcher && runner_kind_supported(launcher, dir.kind))
        .find_map(|dir| {
            dir.runners
                .iter()
                .find(|runner| runner_key(&runner.name) == requested)
                .map(|runner| (dir, runner))
        })
}

fn runner_target(
    game: &GameDetail,
    report: &Report,
    local_launchers: Option<&Vec<crate::launchers::LauncherInfo>>,
    runner_dirs: Option<&Vec<crate::runners::RunnerDir>>,
    launcher_context: Option<&(String, String, bool)>,
) -> Option<RunnerTarget> {
    let (launcher, app_id) = local_game_target(game, report, local_launchers, launcher_context)?;
    let runner_name = report.runner.as_deref()?;
    let dirs = runner_dirs?;
    let (dir, runner) = find_installed_runner(dirs, &launcher, runner_name)?;
    Some(RunnerTarget {
        launcher,
        id: app_id,
        game_title: game.title.clone(),
        runner_name: runner.name.clone(),
        runner_path: runner.path.clone(),
        runner_kind: dir.kind.into(),
    })
}

fn local_game_target(
    game: &GameDetail,
    report: &Report,
    local_launchers: Option<&Vec<crate::launchers::LauncherInfo>>,
    launcher_context: Option<&(String, String, bool)>,
) -> Option<(String, String)> {
    let launcher = supported_launcher(report.launcher.as_deref()?)?;
    if let Some((context_launcher, id, installed)) = launcher_context {
        if *installed && context_launcher == launcher {
            return Some((context_launcher.clone(), id.clone()));
        }
    }
    let local_launchers = local_launchers?;
    let app_id = game
        .launchers
        .iter()
        .filter(|entry| supported_launcher(&entry.kind) == Some(launcher))
        .find(|entry| {
            local_launchers.iter().any(|local| {
                local.kind == launcher
                    && local
                        .games
                        .iter()
                        .any(|installed| installed.id == entry.app_id && installed.installed)
            })
        })?
        .app_id
        .clone();
    Some((launcher.into(), app_id))
}

fn fact(ui: &mut egui::Ui, label: &str, value: Option<String>) {
    if let Some(value) = value.filter(|value| !value.is_empty()) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{label}:")).color(MUTED));
            ui.label(RichText::new(value).color(Color32::WHITE));
        });
    }
}

fn joined(values: &[String]) -> Option<String> {
    (!values.is_empty()).then(|| values.join(", "))
}

fn value_text(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_string)
}

fn render_extras(
    ui: &mut egui::Ui,
    extras: &Extras,
    selected_tab: &mut ExtrasTab,
    open_game: &mut Option<String>,
    link_error: &mut Option<String>,
) {
    let tabs = [
        (ExtrasTab::Variants, extras.variants.len()),
        (ExtrasTab::Mods, extras.mods.len()),
        (ExtrasTab::Videos, extras.videos.len()),
        (ExtrasTab::Screenshots, extras.screenshots.len()),
        (ExtrasTab::Guides, extras.guides.len()),
        (ExtrasTab::Articles, extras.articles.len()),
    ]
    .into_iter()
    .filter(|(_, count)| *count > 0)
    .collect::<Vec<_>>();

    section(ui, "Extras and media", |ui| {
        if tabs.is_empty() {
            ui.label(RichText::new("No extras or media are available.").color(MUTED));
            return;
        }
        if !tabs.iter().any(|(tab, _)| tab == selected_tab) {
            *selected_tab = tabs[0].0;
        }
        ui.horizontal_wrapped(|ui| {
            for (tab, count) in &tabs {
                ui.selectable_value(selected_tab, *tab, format!("{} · {count}", tab.label()));
            }
        });
        ui.separator();
        match *selected_tab {
            ExtrasTab::Variants => {
                for game in &extras.variants {
                    ui.horizontal_wrapped(|ui| {
                        if ui.link(&game.title).clicked() {
                            *open_game = Some(game.slug.clone());
                        }
                        ui.label(RichText::new(&game.kind).size(11.0).color(MUTED));
                        if let Some(rating) = &game.rating {
                            ui.label(RichText::new(rating).size(11.0).color(PURPLE));
                        }
                    });
                }
            }
            ExtrasTab::Mods => {
                for game in &extras.mods {
                    ui.horizontal_wrapped(|ui| {
                        if ui.link(&game.title).clicked() {
                            *open_game = Some(game.slug.clone());
                        }
                        ui.label(RichText::new(&game.kind).size(11.0).color(MUTED));
                        if let Some(rating) = &game.rating {
                            ui.label(RichText::new(rating).size(11.0).color(PURPLE));
                        }
                    });
                }
            }
            ExtrasTab::Videos => {
                for video in &extras.videos {
                    let title = video.title.as_deref().unwrap_or("Video");
                    if ui.link(format!("Video: {title}")).clicked() {
                        open_external(&video.url, link_error);
                    }
                }
            }
            ExtrasTab::Screenshots => {
                for screenshot in &extras.screenshots {
                    let title = screenshot.title.as_deref().unwrap_or("View screenshot");
                    if ui.link(format!("Screenshot: {title}")).clicked() {
                        open_external(&screenshot.url, link_error);
                    }
                }
            }
            ExtrasTab::Guides => {
                for guide in &extras.guides {
                    if ui.link(&guide.title).clicked() {
                        open_external(&guide.url, link_error);
                    }
                    ui.label(
                        RichText::new(format!(
                            "{} · {} — {}",
                            guide.category, guide.language, guide.excerpt
                        ))
                        .size(11.0)
                        .color(MUTED),
                    );
                }
            }
            ExtrasTab::Articles => {
                for article in &extras.articles {
                    if ui.link(&article.title).clicked() {
                        open_external(&article.url, link_error);
                    }
                    if let Some(excerpt) = &article.excerpt {
                        ui.label(RichText::new(excerpt).size(11.0).color(MUTED));
                    }
                }
            }
        }
    });
}

fn open_external(url: &str, error: &mut Option<String>) {
    *error = crate::system::open_url(url.to_string()).err();
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/game_detail.rs"]
mod tests;

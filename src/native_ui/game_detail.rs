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

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum DetailTab {
    #[default]
    Overview,
    Requirements,
    Reports,
    Media,
}

pub(super) struct State {
    slug: String,
    back_page: super::Page,
    launcher_target: Option<(String, String, bool)>,
    sequence: u64,
    loading: bool,
    data: Option<Result<(GameDetail, Vec<Report>, Result<Extras, String>), String>>,
    extras_tab: ExtrasTab,
    detail_tab: DetailTab,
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
            detail_tab: DetailTab::default(),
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
        self.detail_tab = DetailTab::Overview;
        self.extras_tab = ExtrasTab::default();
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

    pub(super) fn show_reports(&mut self) {
        self.detail_tab = DetailTab::Reports;
    }

    pub(super) fn title(&self) -> Option<&str> {
        self.data
            .as_ref()
            .and_then(|data| data.as_ref().ok())
            .map(|(game, _, _)| game.title.as_str())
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
        super::Page::Home => "Back to Home",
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
            match game_header(ui, &game, &mut app.cover_art) {
                Some(HeaderAction::AddReport) => state.report.open(
                    state.slug.clone(),
                    game.title.clone(),
                    game.platforms.clone(),
                    &context,
                ),
                Some(HeaderAction::Reports) => state.detail_tab = DetailTab::Reports,
                Some(HeaderAction::Web) => {
                    if let Err(error) = crate::system::open_url(game.url.clone()) {
                        link_error = Some(error);
                    }
                }
                Some(HeaderAction::Website) => {
                    if let Some(url) = &game.website {
                        if let Err(error) = crate::system::open_url(url.clone()) {
                            link_error = Some(error);
                        }
                    }
                }
                None => {}
            }
            ui.add_space(14.0);
            detail_tabs(ui, &mut state.detail_tab, game.report_count);
            if state.detail_tab == DetailTab::Overview {
                game_overview(ui, &game);
            }
            if state.detail_tab == DetailTab::Requirements {
                if game
                    .requirements
                    .as_ref()
                    .is_none_or(|requirements| requirements.platforms.is_empty())
                {
                    section(ui, "System requirements", |ui| {
                        ui.label(
                            RichText::new("No system requirements are available yet.").color(MUTED),
                        );
                    });
                }
                if let Some(requirements) = &game.requirements {
                    for (platform, tiers) in &requirements.platforms {
                        section(ui, "System requirements", |ui| {
                            platform_chip(ui, platform);
                            ui.add_space(12.0);
                            for (tier, values) in tiers {
                                ui.label(
                                    RichText::new(tier)
                                        .strong()
                                        .color(Color32::from_rgb(196, 181, 253)),
                                );
                                for (name, value) in values {
                                    ui.horizontal_wrapped(|ui| {
                                        let icon = match name.as_str() {
                                            "os" => platform_icon(platform),
                                            "cpu" => Some(super::components::WebIcon::Cpu),
                                            "ram" => Some(super::components::WebIcon::Memory),
                                            "gpu" => Some(super::components::WebIcon::Display),
                                            "storage" => Some(super::components::WebIcon::Storage),
                                            _ => None,
                                        };
                                        if let Some(icon) = icon {
                                            ui.label(icon.text(14.0, PURPLE));
                                        }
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
            }
            if state.detail_tab == DetailTab::Media {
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
            }
            if state.detail_tab == DetailTab::Reports {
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
                    super::components::column_panel(
                        ui,
                        super::components::panel().stroke(egui::Stroke::new(
                            1.0,
                            super::components::rating_color(&report.rating).gamma_multiply(0.35),
                        )),
                        ui.available_width(),
                        |ui| {
                            report_metadata(ui, &report);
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
                                            egui::Button::new(format!(
                                                "Use this runner: {runner_name}"
                                            )),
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
                        },
                    );
                    ui.add_space(12.0);
                }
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
        let launcher_target = state.launcher_target.clone();
        state.open(state.slug.clone(), &context);
        state.launcher_target = launcher_target;
        state.show_reports();
        state.report_notice = Some("Compatibility report submitted. Thank you.".into());
    }
    if let Some(notice) = &state.report_notice {
        ui.colored_label(Color32::from_rgb(110, 231, 183), notice);
    }
    if let Some(error) = &state.link_error {
        ui.label(RichText::new(error).color(Color32::LIGHT_RED));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeaderAction {
    AddReport,
    Reports,
    Web,
    Website,
}

fn game_header(
    ui: &mut egui::Ui,
    game: &GameDetail,
    covers: &mut super::cover_art::CoverArt,
) -> Option<HeaderAction> {
    let mut action = None;
    let background = ui.painter().add(egui::Shape::Noop);
    let artwork = ui.painter().add(egui::Shape::Noop);
    let frame = super::components::panel()
        .fill(Color32::TRANSPARENT)
        .corner_radius(20)
        .stroke(egui::Stroke::new(1.0, PURPLE.gamma_multiply(0.35)))
        .inner_margin(if ui.available_width() < 1000.0 {
            20
        } else {
            32
        });
    let response = super::components::column_panel(ui, frame, ui.available_width(), |ui| {
        let width = ui.available_width();
        let sidebar = width >= 1120.0;
        let cover_width = if sidebar {
            208.0
        } else if width >= 760.0 {
            176.0
        } else if width >= 520.0 {
            128.0
        } else {
            96.0
        };
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.horizontal_top(|ui| {
            covers.show(
                ui,
                game.cover.as_deref(),
                egui::vec2(cover_width, cover_width * 4.0 / 3.0),
            );
            let info_width = width - cover_width - 24.0 - if sidebar { 312.0 } else { 0.0 };
            ui.allocate_ui_with_layout(
                egui::vec2(info_width, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(info_width);
                    ui.spacing_mut().interact_size.y = 24.0;
                    ui.label(
                        RichText::new(&game.title)
                            .size(if width >= 760.0 { 48.0 } else { 32.0 })
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        for (icon, label, companies) in [
                            (
                                super::components::WebIcon::Code,
                                "Developer",
                                &game.developers,
                            ),
                            (
                                super::components::WebIcon::Building,
                                "Publisher",
                                &game.publishers,
                            ),
                            (
                                super::components::WebIcon::Gears,
                                "Game engine",
                                &game.engines,
                            ),
                        ] {
                            if let Some(names) = joined(companies) {
                                ui.label(icon.text(13.0, PURPLE));
                                ui.label(
                                    RichText::new(format!("{label}: {names}"))
                                        .size(13.0)
                                        .color(MUTED),
                                );
                            }
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        for genre in &game.genres {
                            metadata_chip(ui, genre, None);
                        }
                        for platform in &game.platforms {
                            platform_chip(ui, platform);
                        }
                    });
                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Open on PenguinDB").clicked() {
                            action = Some(HeaderAction::Web);
                        }
                        if game.website.is_some() {
                            ui.label(
                                super::components::WebIcon::Globe
                                    .text(13.0, Color32::from_rgb(56, 189, 248)),
                            );
                            if ui.link("Official website").clicked() {
                                action = Some(HeaderAction::Website);
                            }
                        }
                    });
                    if !game.launchers.is_empty() {
                        ui.add_space(14.0);
                        super::components::column_panel(
                            ui,
                            super::components::panel()
                                .fill(Color32::from_black_alpha(60))
                                .inner_margin(12),
                            info_width,
                            |ui| {
                                ui.label(RichText::new("Launcher IDs").small().color(MUTED));
                                ui.horizontal_wrapped(|ui| {
                                    for launcher in &game.launchers {
                                        metadata_chip(
                                            ui,
                                            &format!("{} · {}", launcher.kind, launcher.app_id),
                                            (launcher.kind == "steam")
                                                .then_some(super::components::WebIcon::Steam),
                                        );
                                    }
                                });
                            },
                        );
                    }
                },
            );
            if sidebar {
                ui.allocate_ui_with_layout(
                    egui::vec2(288.0, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(288.0);
                        compatibility_panel(ui, game, false, &mut action);
                    },
                );
            }
        });
        if !sidebar {
            ui.add_space(12.0);
            compatibility_panel(ui, game, width >= 620.0, &mut action);
        }
    });
    ui.painter()
        .set(background, hero_gradient(response.response.rect));
    if let Some(shape) = covers.backdrop_shape(game.cover.as_deref(), response.response.rect) {
        ui.painter().set(artwork, shape);
    }
    action
}

fn hero_gradient(rect: egui::Rect) -> egui::Shape {
    let mut mesh = egui::epaint::Mesh::default();
    let color = |x: f32| {
        let t = ((x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        Color32::from_rgb(
            (16.0 + 34.0 * t) as u8,
            (22.0 + 7.0 * t) as u8,
            (35.0 + 39.0 * t) as u8,
        )
    };
    mesh.colored_vertex(rect.center(), color(rect.center().x));
    let radius = 20.0;
    for (center, start) in [
        (rect.right_top() + egui::vec2(-radius, radius), -90.0_f32),
        (rect.right_bottom() + egui::vec2(-radius, -radius), 0.0),
        (rect.left_bottom() + egui::vec2(radius, -radius), 90.0),
        (rect.left_top() + egui::vec2(radius, radius), 180.0),
    ] {
        for step in 0..=8 {
            let angle = (start + step as f32 * 90.0 / 8.0).to_radians();
            let point = center + egui::vec2(angle.cos(), angle.sin()) * radius;
            mesh.colored_vertex(point, color(point.x));
        }
    }
    let count = mesh.vertices.len() as u32 - 1;
    for vertex in 1..=count {
        mesh.add_triangle(0, vertex, vertex % count + 1);
    }
    egui::Shape::mesh(mesh)
}

fn metadata_chip(ui: &mut egui::Ui, label: &str, icon: Option<super::components::WebIcon>) {
    let mut job = egui::text::LayoutJob::default();
    if let Some(icon) = icon {
        let color = match icon {
            super::components::WebIcon::Windows => Color32::from_rgb(56, 189, 248),
            super::components::WebIcon::Linux => Color32::from_rgb(250, 204, 21),
            _ => Color32::from_rgb(209, 213, 219),
        };
        icon.text(14.0, color).append_to(
            &mut job,
            ui.style(),
            egui::FontSelection::Default,
            egui::Align::Center,
        );
    }
    job.append(
        label,
        if icon.is_some() { 6.0 } else { 0.0 },
        egui::TextFormat {
            font_id: egui::FontId::proportional(12.0),
            color: Color32::from_rgb(209, 213, 219),
            ..Default::default()
        },
    );
    job.wrap.max_width = (ui.max_rect().width() - 18.0).max(1.0);
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let (rect, _) =
        ui.allocate_exact_size(galley.size() + egui::vec2(18.0, 8.0), egui::Sense::hover());
    ui.painter().rect(
        rect,
        20,
        Color32::from_white_alpha(8),
        egui::Stroke::new(1.0, Color32::from_white_alpha(24)),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.min + egui::vec2(9.0, 4.0), galley, Color32::WHITE);
}

fn platform_icon(platform: &str) -> Option<super::components::WebIcon> {
    use super::components::WebIcon;
    match platform.to_ascii_lowercase().as_str() {
        "windows" | "win" => Some(WebIcon::Windows),
        "linux" => Some(WebIcon::Linux),
        "mac" | "macos" => Some(WebIcon::Apple),
        _ => None,
    }
}

fn platform_chip(ui: &mut egui::Ui, platform: &str) {
    let label = match platform.to_ascii_lowercase().as_str() {
        "windows" | "win" => "Windows",
        "linux" => "Linux",
        "mac" | "macos" => "macOS",
        "dos" => "DOS",
        _ => platform,
    };
    metadata_chip(ui, label, platform_icon(platform));
}

fn compatibility_panel(
    ui: &mut egui::Ui,
    game: &GameDetail,
    compact: bool,
    action: &mut Option<HeaderAction>,
) {
    super::components::column_panel(
        ui,
        super::components::panel()
            .fill(Color32::from_rgba_unmultiplied(17, 24, 39, 230))
            .stroke(egui::Stroke::new(1.0, PURPLE.gamma_multiply(0.3)))
            .inner_margin(if compact { 14 } else { 18 }),
        ui.available_width(),
        |ui| {
            if compact {
                let score_width = ui.available_width() * 0.45;
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(score_width, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(score_width);
                            overall_score(ui, game);
                        },
                    );
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        compatibility_details(ui, game, action);
                    });
                });
            } else {
                overall_score(ui, game);
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);
                compatibility_details(ui, game, action);
            }
        },
    );
}

fn overall_score(ui: &mut egui::Ui, game: &GameDetail) {
    ui.horizontal_top(|ui| {
        let color = game
            .rating
            .as_deref()
            .map(super::components::rating_color)
            .unwrap_or(super::BORDER);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(76.0, 76.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(rect.center(), 35.0, super::SURFACE);
        ui.painter()
            .circle_stroke(rect.center(), 35.0, egui::Stroke::new(3.0, color));
        ui.painter().text(
            rect.center() - egui::vec2(0.0, 5.0),
            egui::Align2::CENTER_CENTER,
            game.score
                .map_or_else(|| "-".into(), |score| format!("{score:.1}")),
            egui::FontId::proportional(26.0),
            Color32::WHITE,
        );
        if game.score.is_some() {
            ui.painter().text(
                rect.center() + egui::vec2(0.0, 18.0),
                egui::Align2::CENTER_CENTER,
                "/ 10",
                egui::FontId::proportional(10.0),
                MUTED,
            );
        }
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Overall score").size(11.0).color(MUTED));
            if let Some(rating) = &game.rating {
                super::components::rating_badge(ui, rating);
            } else {
                ui.label(RichText::new("Not rated yet").color(MUTED));
            }
            ui.label(
                RichText::new(format!(
                    "Based on {} report{}",
                    game.report_count,
                    if game.report_count == 1 { "" } else { "s" }
                ))
                .size(11.0)
                .color(MUTED),
            );
        });
    });
}

fn compatibility_details(ui: &mut egui::Ui, game: &GameDetail, action: &mut Option<HeaderAction>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(super::components::WebIcon::Shield.text(16.0, MUTED));
        ui.label(RichText::new("Anti-cheat:").color(MUTED));
        ui.label(game.anticheat.as_deref().unwrap_or("Not reported"));
    });
    if let Some(tier) = &game.proton_tier {
        fact(
            ui,
            "ProtonDB",
            Some(
                game.proton_reports
                    .map_or_else(|| tier.clone(), |count| format!("{tier} · {count} reports")),
            ),
        );
    }
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add(super::components::primary_button(
                "Add compatibility report",
            ))
            .clicked()
        {
            *action = Some(HeaderAction::AddReport);
        }
        if ui.button("View reports").clicked() {
            *action = Some(HeaderAction::Reports);
        }
    });
}

fn report_metadata(ui: &mut egui::Ui, report: &Report) {
    use super::components::WebIcon;
    ui.horizontal_wrapped(|ui| {
        super::components::rating_badge(ui, &report.rating);
        if let Some(launcher) = &report.launcher {
            metadata_chip(
                ui,
                launcher,
                (launcher == "steam").then_some(WebIcon::Steam),
            );
        }
        if let Some(runner) = &report.runner {
            metadata_chip(ui, runner, Some(WebIcon::Gears));
        }
    });
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        for (icon, label, value) in [
            (WebIcon::Linux, "OS", report.distro.clone()),
            (WebIcon::Display, "GPU", report.gpu.as_ref().map(value_text)),
            (
                WebIcon::Gears,
                "Driver",
                report.driver.as_ref().map(value_text),
            ),
        ] {
            if let Some(value) = value {
                metadata_chip(ui, &format!("{label}: {value}"), Some(icon));
            }
        }
    });
    if let Some(args) = &report.launch_args {
        ui.add_space(10.0);
        super::components::column_panel(
            ui,
            super::components::panel()
                .fill(super::BACKGROUND)
                .inner_margin(12),
            ui.available_width(),
            |ui| {
                ui.label(RichText::new("Launch options").small().color(MUTED));
                ui.label(
                    RichText::new(args)
                        .monospace()
                        .color(Color32::from_rgb(209, 213, 219)),
                );
            },
        );
    }
    if let Some(notes) = &report.notes {
        ui.add_space(10.0);
        ui.label(
            RichText::new(notes)
                .line_height(Some(22.0))
                .color(Color32::from_rgb(209, 213, 219)),
        );
    }
    ui.add_space(8.0);
}

fn game_overview(ui: &mut egui::Ui, game: &GameDetail) {
    let description = |ui: &mut egui::Ui| {
        section(ui, "About this game", |ui| {
            if let Some(summary) = &game.summary {
                ui.label(RichText::new(summary).color(Color32::from_rgb(209, 213, 219)));
            } else {
                ui.label(RichText::new("No description is available yet.").color(MUTED));
            }
            if let Some(storyline) = &game.storyline {
                ui.add_space(8.0);
                ui.collapsing("Storyline", |ui| {
                    ui.label(RichText::new(storyline).color(MUTED));
                });
            }
        })
    };
    let facts = |ui: &mut egui::Ui| {
        section(ui, "Game facts", |ui| {
            fact(ui, "Released", game.release_date.clone());
            fact(ui, "Themes", joined(&game.themes));
            fact(ui, "Modes", joined(&game.modes));
            fact(ui, "Engine", joined(&game.engines));
            for launcher in &game.launchers {
                fact(
                    ui,
                    "Launcher ID",
                    Some(format!("{} · {}", launcher.kind, launcher.app_id)),
                );
            }
        })
    };
    let width = ui.available_width();
    if width >= 820.0 {
        ui.horizontal_top(|ui| {
            let description_width = width - 290.0 - ui.spacing().item_spacing.x;
            ui.allocate_ui_with_layout(
                egui::vec2(description_width, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(description_width);
                    description(ui);
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(290.0, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(290.0);
                    facts(ui);
                },
            );
        });
    } else {
        description(ui);
        facts(ui);
    }
}

fn detail_tabs(ui: &mut egui::Ui, selected: &mut DetailTab, report_count: u32) {
    super::components::tab_group(ui, |ui| {
        for (tab, label) in [
            (DetailTab::Overview, "Overview".to_string()),
            (DetailTab::Requirements, "Requirements".to_string()),
            (DetailTab::Reports, format!("Reports ({report_count})")),
            (DetailTab::Media, "Related & media".to_string()),
        ] {
            if ui
                .add(super::components::tab(*selected == tab, &label))
                .clicked()
            {
                *selected = tab;
            }
        }
    });
}

fn section(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(10.0);
    let width = ui.available_width();
    super::components::column_panel(ui, super::components::panel(), width, |ui| {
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
    ui.spacing_mut().item_spacing.y = 5.0;
    ui.spacing_mut().interact_size.y = 24.0;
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

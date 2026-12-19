use super::{Color32, NativeApp, RichText, MUTED, PURPLE};
use eframe::egui;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use super::report;

const REPORT_CARD_MIN_WIDTH: f32 = 720.0;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct GameDetail {
    title: String,
    cover: Option<String>,
    rating: Option<String>,
    report_count: u32,
    anticheat: Option<String>,
    #[serde(default)]
    launchers: Vec<GameLauncher>,
    clients: Option<Vec<ClientRequirement>>,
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
    kind: Option<String>,
    version: Option<String>,
    game_status: Option<String>,
    #[serde(default)]
    age_ratings: Vec<String>,
    #[serde(default)]
    localizations: Vec<String>,
    multiplayer: Option<Multiplayer>,
    anticheat_details: Option<AnticheatDetails>,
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
    #[serde(default)]
    clients: Vec<ClientRequirement>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientRequirement {
    code: String,
    product_id: Option<String>,
}

impl GameDetail {
    fn client_connections(&self) -> Vec<(String, String, Option<String>)> {
        if let Some(clients) = &self.clients {
            return clients
                .iter()
                .map(|client| {
                    (
                        client.code.clone(),
                        client.code.clone(),
                        client.product_id.clone(),
                    )
                })
                .collect();
        }
        let mut products = BTreeMap::<&str, std::collections::BTreeSet<&str>>::new();
        for client in self.launchers.iter().flat_map(|launcher| &launcher.clients) {
            let ids = products.entry(&client.code).or_default();
            if let Some(product) = &client.product_id {
                ids.insert(product);
            }
        }
        products
            .into_iter()
            .map(|(code, ids)| {
                let product = if ids.len() == 1 {
                    ids.first().map(|id| (*id).to_owned())
                } else {
                    None
                };
                (code.to_owned(), code.to_owned(), product)
            })
            .collect()
    }
}

#[derive(Clone, Deserialize)]
struct Requirements {
    #[serde(default)]
    source: Option<String>,
    platforms: BTreeMap<String, BTreeMap<String, BTreeMap<String, Value>>>,
}

#[derive(Default)]
pub(super) struct RequirementSelection {
    pub(super) platform: String,
    pub(super) tier: String,
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Report {
    rating: String,
    launcher: Option<String>,
    storefront: Option<String>,
    #[serde(default)]
    client_types: Vec<String>,
    runner: Option<String>,
    notes: Option<String>,
    launch_args: Option<String>,
    launch_explanation: Option<Vec<LaunchExplanation>>,
    distro: Option<String>,
    gpu: Option<Value>,
    driver: Option<Value>,
    created_at: Option<String>,
    author: Option<ReportAuthor>,
    runner_name: Option<String>,
    runner_version: Option<String>,
    survey: Option<ReportSurvey>,
    system: Option<ReportSystem>,
    #[serde(default)]
    votes: ReportVotes,
    winetricks: Option<String>,
    #[serde(default)]
    installed_components: Vec<report::InstalledComponent>,
}

#[derive(Clone, Deserialize)]
struct LaunchExplanation {
    token: String,
    kind: String,
    text: String,
}

#[derive(Clone, Deserialize)]
struct Multiplayer {
    features: Vec<MultiplayerFeature>,
    online: Option<u32>,
    offline: Option<u32>,
}

#[derive(Clone, Deserialize)]
struct MultiplayerFeature {
    label: String,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnticheatDetails {
    status: Option<String>,
    names: Vec<String>,
    notes: Option<String>,
    reference_url: Option<String>,
    last_synced_at: Option<String>,
}

#[derive(Clone, Deserialize)]
struct ReportAuthor {
    name: String,
}

#[derive(Clone, Deserialize, Default)]
struct ReportVotes {
    up: u32,
    down: u32,
}

#[derive(Clone, Deserialize)]
struct ReportSurvey {
    starts: String,
    tweaks: Option<String>,
    impact: Option<String>,
    performance: Option<String>,
    #[serde(default)]
    issues: Vec<String>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReportSystem {
    distro: Option<String>,
    kernel: Option<String>,
    cpu: Option<String>,
    cpu_vendor: Option<String>,
    gpu_model: Option<String>,
    gpu_vendor: Option<String>,
    driver_version: Option<String>,
    ram_gb: Option<f64>,
    desktop: Option<String>,
    architecture: Option<String>,
    display_server: Option<String>,
    cpu_features: Option<String>,
}

#[derive(Deserialize)]
struct ReportsResponse {
    reports: Vec<Report>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct Extras {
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
    #[serde(default)]
    links: Vec<UsefulLink>,
    #[serde(default)]
    similar_games: Vec<ExtraGame>,
    commerce: Option<Commerce>,
}

#[derive(Clone, Deserialize)]
struct ExtraGame {
    slug: String,
    title: String,
    #[serde(default)]
    kind: String,
    rating: Option<String>,
    cover: Option<String>,
    #[serde(default)]
    report_count: u32,
}

#[derive(Clone, Deserialize)]
struct ExtraVideo {
    url: String,
    title: Option<String>,
    thumbnail: Option<String>,
}

#[derive(Clone, Deserialize)]
struct ExtraScreenshot {
    url: String,
    title: Option<String>,
}

#[derive(Clone, Deserialize)]
struct ExtraGuide {
    title: String,
    cover: Option<String>,
    excerpt: String,
    language: String,
    category: String,
    url: String,
}

#[derive(Clone, Deserialize)]
struct ExtraArticle {
    title: String,
    cover: Option<String>,
    excerpt: Option<String>,
    url: String,
}

#[derive(Clone, Deserialize)]
struct UsefulLink {
    title: String,
    url: String,
    description: Option<String>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Commerce {
    stores: Vec<StoreLink>,
    buy_links: Vec<BuyLink>,
    prices: Vec<Price>,
    deals: Vec<Deal>,
    yuplay_offer: Option<YuplayOffer>,
}

#[derive(Clone, Deserialize)]
struct StoreLink {
    store: String,
    label: String,
    url: String,
}

#[derive(Clone, Deserialize)]
struct BuyLink {
    name: String,
    url: String,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Price {
    store: String,
    url: Option<String>,
    formatted_price: String,
    formatted_lowest_price: Option<String>,
    formatted_converted_price: Option<String>,
    discount_percent: Option<f64>,
    expires_at: Option<String>,
    updated_at: Option<String>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Deal {
    store: String,
    url: Option<String>,
    formatted_sale_price: String,
    formatted_original_price: Option<String>,
    expires_at: Option<String>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct YuplayOffer {
    name: String,
    url: String,
    formatted_price: String,
    checked_at: Option<i64>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ExtrasTab {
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

#[derive(Default)]
struct ReportFilters {
    rating: String,
    launcher: String,
    runner: String,
}

impl ReportFilters {
    fn matches(&self, report: &Report) -> bool {
        (self.rating.is_empty() || self.rating.eq_ignore_ascii_case(&report.rating))
            && (self.launcher.is_empty() || report.launcher.as_deref() == Some(&self.launcher))
            && (self.runner.is_empty() || report.runner.as_deref() == Some(&self.runner))
    }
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
    requirement_selection: RequirementSelection,
    requirement_checks: super::requirement_checks::State,
    link_error: Option<String>,
    report_notice: Option<String>,
    report: report::State,
    report_filters: ReportFilters,
    gallery: super::gallery::State,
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
            requirement_selection: RequirementSelection::default(),
            requirement_checks: super::requirement_checks::State::default(),
            link_error: None,
            report_notice: None,
            report: report::State::default(),
            report_filters: ReportFilters::default(),
            gallery: super::gallery::State::default(),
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
        self.requirement_selection = RequirementSelection::default();
        self.requirement_checks.reset();
        self.extras_tab = ExtrasTab::default();
        self.link_error = None;
        self.report_notice = None;
        self.report_filters = ReportFilters::default();
        self.gallery.reset();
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

    pub(super) fn close_gallery(&mut self, video: &mut super::video::Player) {
        self.gallery.close(video);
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
    let mut game_install_request = None;
    let mut report_install_request = None;
    let mut client_action = None;
    let mut link_error = state.link_error.clone();
    ui.add_space(16.0);
    let back_label = match state.back_page {
        super::Page::Launchers => "Back to Launchers",
        super::Page::Home => "Back to Home",
        super::Page::GameClients => "Back to Game clients",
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

    if let Some(result) = &app.install_notice {
        let (message, kind) = match result {
            Ok(message) => (message, super::components::StatusKind::Success),
            Err(error) => (error, super::components::StatusKind::Error),
        };
        super::components::status_message(ui, message, kind);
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
            let install_targets = if app.launch_busy.is_none() {
                game_install_targets(&game, local_launchers, state.launcher_target.as_ref())
            } else {
                Vec::new()
            };
            match game_header(ui, &game, &mut app.cover_art, &install_targets) {
                Some(HeaderAction::InstallGame(index)) => {
                    if let Some(target) = install_targets.get(index) {
                        game_install_request = Some((target.clone(), game.title.clone()));
                    }
                }
                Some(HeaderAction::AddReport) => state.report.open(
                    state.slug.clone(),
                    game.title.clone(),
                    game.platforms.clone(),
                    report_launcher_target(&game, local_launchers, state.launcher_target.as_ref()),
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
                let client_requirements = game.client_connections();
                client_action = app.clients.detail_controls(
                    ui,
                    &state.slug,
                    &game.title,
                    &client_requirements,
                    &app.profiles.profiles,
                    app.home.as_ref().map(|home| &home.launchers),
                );
                game_overview(ui, &game);
                match &extras {
                    Ok(extras) => render_supplementary(
                        ui,
                        &game,
                        extras,
                        &mut app.cover_art,
                        &mut open_game,
                        &mut link_error,
                    ),
                    Err(error) => {
                        ui.colored_label(
                            Color32::LIGHT_RED,
                            format!("Could not load additional game details: {error}"),
                        );
                    }
                }
            }
            if state.detail_tab == DetailTab::Requirements {
                if game.requirements.as_ref().is_some_and(|requirements| {
                    requirements
                        .platforms
                        .values()
                        .any(|tiers| !tiers.is_empty())
                }) {
                    state.requirement_checks.poll(&state.slug, ui.ctx());
                }
                render_requirements(
                    ui,
                    &game,
                    &mut state.requirement_selection,
                    &mut link_error,
                    Some(&mut state.requirement_checks),
                );
            }
            if state.detail_tab == DetailTab::Media {
                match extras {
                    Ok(extras) => render_extras(
                        ui,
                        &extras,
                        &mut state.extras_tab,
                        &mut open_game,
                        &mut link_error,
                        &mut app.cover_art,
                        &mut state.gallery,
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
                if !reports.is_empty() {
                    report_filters(ui, &mut state.report_filters, &reports);
                    let shown = reports
                        .iter()
                        .filter(|report| state.report_filters.matches(report))
                        .count();
                    ui.label(
                        RichText::new(format!(
                            "Showing {shown} of {} loaded reports",
                            reports.len()
                        ))
                        .small()
                        .color(MUTED),
                    );
                }
                if let Some(Err(error)) = &runner_dirs {
                    ui.label(
                        RichText::new(format!("Could not scan installed runners: {error}"))
                            .size(11.0)
                            .color(Color32::LIGHT_RED),
                    );
                }
                let visible_reports: Vec<_> = reports
                    .iter()
                    .enumerate()
                    .filter(|(_, report)| state.report_filters.matches(report))
                    .collect();
                super::components::card_grid(
                    ui,
                    &visible_reports,
                    REPORT_CARD_MIN_WIDTH,
                    f32::INFINITY,
                    |(index, _)| egui::IdSalt::new(*index),
                    |ui, (index, report), width| {
                        super::components::column_panel(
                            ui,
                            super::components::panel().stroke(egui::Stroke::new(
                                1.0,
                                super::components::rating_color(&report.rating)
                                    .gamma_multiply(0.35),
                            )),
                            width,
                            |ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                report_metadata(
                                    ui,
                                    report,
                                    egui::IdSalt::new((&state.slug, *index)),
                                );
                                if ui.link("Vote or comment on the web").clicked() {
                                    open_external(
                                        &format!("{}#reports", game.url),
                                        &mut link_error,
                                    );
                                }
                                if ui.button("Install with PrefixNest").clicked() {
                                    report_install_request = Some((
                                        game.title.clone(),
                                        super::install::ReportRecommendation {
                                            game: crate::matching::MatchedGame {
                                                slug: state.slug.clone(),
                                                title: game.title.clone(),
                                                cover: game.cover.clone(),
                                                report_count: game.report_count,
                                                rating: game.rating.clone(),
                                            },
                                            runner: report.runner.clone().unwrap_or_else(|| {
                                                format!(
                                                    "{} {}",
                                                    report.runner_name.as_deref().unwrap_or(""),
                                                    report.runner_version.as_deref().unwrap_or("")
                                                )
                                                .trim()
                                                .to_owned()
                                            }),
                                            launch_options: report
                                                .launch_args
                                                .clone()
                                                .unwrap_or_default(),
                                            winetricks: report
                                                .winetricks
                                                .clone()
                                                .unwrap_or_default(),
                                            components: report.installed_components.clone(),
                                        },
                                    ));
                                }
                                let local_target = local_game_target(
                                    &game,
                                    report,
                                    local_launchers,
                                    state.launcher_target.as_ref(),
                                );
                                if let Some(runner_name) = &report.runner {
                                    if let Some(target) = runner_target(
                                        &game,
                                        report,
                                        local_launchers,
                                        runner_dirs
                                            .as_ref()
                                            .and_then(|result| result.as_ref().ok()),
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
                    },
                );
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
    if let Some((title, recommendation)) = report_install_request {
        match app.install.prepare_report(title, recommendation) {
            Ok(()) => app.page = super::Page::Install,
            Err(error) => state.runner_notice = Some((error, false)),
        }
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
    state.gallery.render(
        &context,
        &mut app.cover_art,
        &mut app.video,
        &mut state.link_error,
    );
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
    if let Some((target, title)) = game_install_request {
        app.request_game_install(&target, &title);
    }
    if let Some(action) = client_action {
        app.client_catalogue_action(action, &context);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeaderAction {
    InstallGame(usize),
    AddReport,
    Reports,
    Web,
    Website,
}

fn game_header(
    ui: &mut egui::Ui,
    game: &GameDetail,
    covers: &mut super::cover_art::CoverArt,
    install_targets: &[crate::apply::GameInstallTarget],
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
                        for (index, target) in install_targets.iter().enumerate() {
                            if ui
                                .button(format!("Install via {}", target.label()))
                                .on_hover_text(format!(
                                    "Open the {} installation dialog",
                                    target.label()
                                ))
                                .clicked()
                            {
                                action = Some(HeaderAction::InstallGame(index));
                            }
                        }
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

#[derive(Debug, PartialEq, Eq)]
enum ReportStatus {
    TweaksRequired,
    Broken,
    OutOfTheBox,
}

fn report_status(report: &Report) -> ReportStatus {
    if let Some(survey) = &report.survey {
        if survey.tweaks.as_deref() == Some("needed") {
            ReportStatus::TweaksRequired
        } else if survey.starts == "no" {
            ReportStatus::Broken
        } else {
            ReportStatus::OutOfTheBox
        }
    } else if !report.installed_components.is_empty()
        || [&report.launch_args, &report.winetricks]
            .into_iter()
            .any(|value| {
                value
                    .as_deref()
                    .is_some_and(|value| !value.trim().is_empty())
            })
    {
        ReportStatus::TweaksRequired
    } else if ["broken", "borked"]
        .iter()
        .any(|rating| report.rating.eq_ignore_ascii_case(rating))
    {
        ReportStatus::Broken
    } else {
        ReportStatus::OutOfTheBox
    }
}

fn report_system_specs(report: &Report) -> Vec<(&'static str, String, super::components::WebIcon)> {
    use super::components::WebIcon;
    let system = report.system.as_ref();
    let nonempty = |value: Option<&String>| value.filter(|value| !value.trim().is_empty()).cloned();
    let legacy = |value: Option<&Value>| {
        value
            .filter(|value| !value.is_null())
            .map(value_text)
            .filter(|value| !value.trim().is_empty())
    };
    [
        (
            "OS",
            nonempty(system.and_then(|s| s.distro.as_ref()))
                .or_else(|| nonempty(report.distro.as_ref())),
            WebIcon::Linux,
        ),
        (
            "Kernel",
            nonempty(system.and_then(|s| s.kernel.as_ref())),
            WebIcon::Gears,
        ),
        (
            "CPU",
            nonempty(system.and_then(|s| s.cpu.as_ref())),
            WebIcon::Cpu,
        ),
        (
            "GPU",
            nonempty(system.and_then(|s| s.gpu_model.as_ref()))
                .or_else(|| legacy(report.gpu.as_ref()))
                .or_else(|| nonempty(system.and_then(|s| s.gpu_vendor.as_ref()))),
            WebIcon::Display,
        ),
        (
            "Driver",
            nonempty(system.and_then(|s| s.driver_version.as_ref()))
                .or_else(|| legacy(report.driver.as_ref())),
            WebIcon::Gears,
        ),
        (
            "RAM",
            system.and_then(|s| s.ram_gb).map(|ram| format!("{ram} GB")),
            WebIcon::Memory,
        ),
        (
            "DE",
            nonempty(system.and_then(|s| s.desktop.as_ref())),
            WebIcon::Computer,
        ),
        (
            "Session",
            nonempty(system.and_then(|s| s.display_server.as_ref())).map(|value| {
                match value.as_str() {
                    "wayland" => "Wayland".to_owned(),
                    "x11" => "X11".to_owned(),
                    _ => value,
                }
            }),
            WebIcon::Display,
        ),
    ]
    .into_iter()
    .filter_map(|(label, value, icon)| value.map(|value| (label, value, icon)))
    .collect()
}

fn report_metadata(ui: &mut egui::Ui, report: &Report, id_salt: egui::IdSalt) {
    use super::components::WebIcon;
    let color = super::components::rating_color(&report.rating);
    let rating_icon = match report.rating.to_ascii_lowercase().as_str() {
        "platinum" => WebIcon::Gem,
        "gold" => WebIcon::Coins,
        "silver" => WebIcon::Medal,
        "bronze" => WebIcon::Award,
        "broken" | "borked" => WebIcon::Skull,
        _ => WebIcon::Star,
    };
    let (status, status_icon, status_color) = match report_status(report) {
        ReportStatus::TweaksRequired => (
            "Tweaks required",
            WebIcon::Wrench,
            Color32::from_rgb(253, 224, 71),
        ),
        ReportStatus::Broken => (
            "Broken",
            WebIcon::CircleXmark,
            Color32::from_rgb(252, 165, 165),
        ),
        ReportStatus::OutOfTheBox => (
            "Out of the box",
            WebIcon::CircleCheck,
            Color32::from_rgb(110, 231, 183),
        ),
    };
    super::components::column_panel(
        ui,
        super::components::panel()
            .fill(Color32::from_rgba_unmultiplied(
                color.r(),
                color.g(),
                color.b(),
                22,
            ))
            .stroke(egui::Stroke::NONE)
            .inner_margin(12),
        ui.available_width(),
        |ui| {
            let author = |ui: &mut egui::Ui| {
                ui.horizontal_top(|ui| {
                    egui::Frame::new()
                        .fill(super::BACKGROUND)
                        .corner_radius(20)
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.label(WebIcon::User.text(17.0, MUTED));
                        });
                    ui.vertical(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.label(
                            RichText::new(
                                report
                                    .author
                                    .as_ref()
                                    .map_or("Anonymous", |author| author.name.as_str()),
                            )
                            .strong()
                            .color(Color32::WHITE),
                        );
                        if let Some(date) = &report.created_at {
                            let day = date.split('T').next().unwrap_or(date);
                            ui.label(WebIcon::Calendar.label(ui.style(), day, 11.0, MUTED))
                                .on_hover_text(date);
                        }
                    });
                });
            };
            let rating = |ui: &mut egui::Ui| {
                ui.horizontal_top(|ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(
                            color.r(),
                            color.g(),
                            color.b(),
                            30,
                        ))
                        .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.5)))
                        .corner_radius(10)
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.label(rating_icon.text(18.0, color));
                        });
                    ui.vertical(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.label(
                            RichText::new(report.rating.to_ascii_uppercase())
                                .strong()
                                .color(color),
                        );
                        ui.label(status_icon.label(ui.style(), status, 11.0, status_color));
                    });
                });
            };
            if ui.available_width() >= 420.0 {
                ui.columns(2, |columns| {
                    author(&mut columns[0]);
                    rating(&mut columns[1]);
                });
            } else {
                author(ui);
                ui.add_space(6.0);
                rating(ui);
            }
        },
    );
    ui.add_space(12.0);
    ui.horizontal_wrapped(|ui| {
        if let Some(launcher) = &report.launcher {
            metadata_chip(
                ui,
                &format!("Launcher: {launcher}"),
                (launcher == "steam").then_some(WebIcon::Steam),
            );
        }
        if let Some(runner) = &report.runner {
            metadata_chip(ui, &format!("Runner: {runner}"), Some(WebIcon::Gears));
        }
        if let Some(storefront) = &report.storefront {
            metadata_chip(ui, &format!("Store: {storefront}"), None);
        }
        for code in &report.client_types {
            let label = crate::game_clients::ClientKind::parse(code)
                .map_or(code.as_str(), |kind| kind.label());
            metadata_chip(ui, &format!("Client: {label}"), None);
        }
        if report.runner.is_none() {
            if let Some(name) = &report.runner_name {
                metadata_chip(
                    ui,
                    &format!(
                        "{} {}",
                        name,
                        report.runner_version.as_deref().unwrap_or("")
                    )
                    .trim(),
                    Some(WebIcon::Gears),
                );
            }
        }
    });
    if let Some(notes) = report
        .notes
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        ui.add_space(10.0);
        super::components::column_panel(
            ui,
            super::components::panel()
                .fill(Color32::from_rgba_unmultiplied(
                    PURPLE.r(),
                    PURPLE.g(),
                    PURPLE.b(),
                    14,
                ))
                .stroke(egui::Stroke::new(1.0, PURPLE.gamma_multiply(0.35)))
                .inner_margin(12),
            ui.available_width(),
            |ui| {
                ui.label(
                    RichText::new(notes)
                        .line_height(Some(22.0))
                        .color(Color32::from_rgb(209, 213, 219)),
                );
            },
        );
    }
    let specs = report_system_specs(report);
    if !specs.is_empty() {
        ui.add_space(12.0);
        ui.label(WebIcon::Computer.label(ui.style(), "SYSTEM", 12.0, PURPLE));
        super::components::card_grid(
            ui,
            &specs,
            160.0,
            f32::INFINITY,
            |(label, _, _)| egui::IdSalt::new(*label),
            |ui, (label, value, icon), width| {
                super::components::column_panel(
                    ui,
                    super::components::panel()
                        .fill(super::BACKGROUND)
                        .inner_margin(10),
                    width,
                    |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.label(icon.label(ui.style(), label, 11.0, PURPLE));
                        ui.label(
                            RichText::new(value)
                                .monospace()
                                .size(12.0)
                                .color(Color32::from_rgb(229, 231, 235)),
                        );
                    },
                );
            },
        );
    }
    if let Some(system) = &report.system {
        if [
            &system.cpu_vendor,
            &system.gpu_vendor,
            &system.architecture,
            &system.cpu_features,
        ]
        .iter()
        .any(|value| {
            value
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty())
        }) {
            egui::CollapsingHeader::new("System details")
                .id_salt(id_salt)
                .show(ui, |ui| {
                    for (label, value) in [
                        ("CPU vendor", &system.cpu_vendor),
                        ("GPU vendor", &system.gpu_vendor),
                        ("Architecture", &system.architecture),
                        ("CPU features", &system.cpu_features),
                    ] {
                        fact(ui, label, value.clone());
                    }
                });
        }
    }
    if let Some(survey) = &report.survey {
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            metadata_chip(
                ui,
                if survey.starts == "yes" {
                    "Starts"
                } else {
                    "Does not start"
                },
                report::choice_icon(&survey.starts),
            );
            if survey.starts == "yes" {
                for (label, value) in [
                    ("Tweaks", survey.tweaks.as_deref()),
                    ("Impact", survey.impact.as_deref()),
                    ("Performance", survey.performance.as_deref()),
                ] {
                    if let Some(value) = value {
                        let description = match (label, value) {
                            ("Tweaks", "none") => "Works out of the box",
                            ("Tweaks", "needed") => "Tweaks needed",
                            ("Impact", "none") => "No problems",
                            ("Impact", "minor") => "Minor problems",
                            ("Impact", "significant") => "Significant problems",
                            ("Impact", "unplayable") => "Unplayable",
                            ("Performance", "smooth") => "Smooth",
                            ("Performance", "ok") => "Occasional stutter",
                            ("Performance", "poor") => "Poor performance",
                            _ => value,
                        };
                        metadata_chip(ui, description, report::choice_icon(value));
                    }
                }
                for issue in &survey.issues {
                    let label = match issue.as_str() {
                        "audio" => "Audio",
                        "graphics" => "Graphics glitches",
                        "input" => "Controls and controllers",
                        "performance" => "Low FPS or stutter",
                        "stability" => "Crashes or freezes",
                        "windowing" => "Fullscreen and resolution",
                        "video" => "Video cutscenes",
                        "saves" => "Saves and cloud sync",
                        "online" => "Multiplayer and anti-cheat",
                        "install" => "Installation or launcher",
                        _ => issue,
                    };
                    metadata_chip(ui, label, report::choice_icon(issue));
                }
            }
        });
    }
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
                if !args.trim().is_empty() {
                    egui::CollapsingHeader::new("Explain these options")
                        .id_salt((id_salt, "launch-explanation"))
                        .show(ui, |ui| match &report.launch_explanation {
                            Some(parts) if !parts.is_empty() => {
                                for part in parts {
                                    ui.separator();
                                    let token = |ui: &mut egui::Ui| {
                                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                        ui.label(RichText::new(&part.token).monospace().color(PURPLE));
                                        let kind = match part.kind.as_str() {
                                            "env" => "Environment variable",
                                            "wrapper" => "Wrapper",
                                            "placeholder" => "Placeholder",
                                            "gamescope" => "Gamescope option",
                                            "argument" => "Game argument",
                                            _ => &part.kind,
                                        };
                                        ui.label(RichText::new(kind).small().color(MUTED));
                                    };
                                    let description = |ui: &mut egui::Ui| {
                                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                        ui.label(RichText::new(&part.text).color(Color32::from_rgb(209, 213, 219)));
                                    };
                                    if ui.available_width() >= 520.0 {
                                        ui.columns(2, |columns| {
                                            token(&mut columns[0]);
                                            description(&mut columns[1]);
                                        });
                                    } else {
                                        token(ui);
                                        description(ui);
                                    }
                                }
                            }
                            Some(_) => {
                                ui.label(RichText::new("No explanation is available for these options.").color(MUTED));
                            }
                            None => {
                                ui.label(RichText::new("Explanation is unavailable in this server response or cached report. Open the report on the web.").color(MUTED));
                            }
                        });
                }
            },
        );
    }
    if report.installed_components.is_empty() {
        fact(ui, "Winetricks", report.winetricks.clone());
    } else {
        ui.label(RichText::new("Installed components").strong());
        for component in &report.installed_components {
            ui.label(format!(
                "{}: {}{}",
                component.method,
                component.name,
                component
                    .note
                    .as_ref()
                    .map_or_else(String::new, |note| format!(" — {note}"))
            ));
        }
    }
    ui.add_space(8.0);
    ui.separator();
    ui.label(
        RichText::new(format!(
            "Helpful: {} · Not helpful: {}",
            report.votes.up, report.votes.down
        ))
        .small()
        .color(MUTED),
    );
}

fn report_filters(ui: &mut egui::Ui, filters: &mut ReportFilters, reports: &[Report]) {
    ui.horizontal_wrapped(|ui| {
        for (label, selected, options) in [
            (
                "Rating",
                &mut filters.rating,
                reports
                    .iter()
                    .map(|report| report.rating.clone())
                    .collect::<std::collections::BTreeSet<_>>(),
            ),
            (
                "Launcher",
                &mut filters.launcher,
                reports
                    .iter()
                    .filter_map(|report| report.launcher.clone())
                    .collect(),
            ),
            (
                "Runner",
                &mut filters.runner,
                reports
                    .iter()
                    .filter_map(|report| report.runner.clone())
                    .collect(),
            ),
        ] {
            egui::ComboBox::from_id_salt(("report-filter", label))
                .width(160.0)
                .selected_text(if selected.is_empty() {
                    format!("All {}", label.to_ascii_lowercase())
                } else {
                    selected.clone()
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(selected, String::new(), "All");
                    for option in options {
                        ui.selectable_value(selected, option.clone(), option);
                    }
                });
        }
        if ui.button("Reset filters").clicked() {
            *filters = ReportFilters::default();
        }
    });
    ui.horizontal_wrapped(|ui| {
        let mut counts = BTreeMap::<String, usize>::new();
        for report in reports {
            *counts.entry(report.rating.clone()).or_default() += 1;
        }
        for (rating, count) in counts {
            metadata_chip(ui, &format!("{rating}: {count}"), None);
        }
    });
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
            fact(ui, "Kind", game.kind.clone());
            fact(ui, "Version", game.version.clone());
            fact(ui, "Game status", game.game_status.clone());
            fact(ui, "Age ratings", joined(&game.age_ratings));
            fact(ui, "Localizations", joined(&game.localizations));
            if let Some(multiplayer) = &game.multiplayer {
                fact(
                    ui,
                    "Multiplayer",
                    joined(
                        &multiplayer
                            .features
                            .iter()
                            .map(|feature| feature.label.clone())
                            .collect::<Vec<_>>(),
                    ),
                );
                fact(
                    ui,
                    "Online players",
                    multiplayer
                        .online
                        .filter(|count| *count > 0)
                        .map(|count| count.to_string()),
                );
                fact(
                    ui,
                    "Offline players",
                    multiplayer
                        .offline
                        .filter(|count| *count > 0)
                        .map(|count| count.to_string()),
                );
            }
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

pub(super) fn render_requirements(
    ui: &mut egui::Ui,
    game: &GameDetail,
    selected: &mut RequirementSelection,
    error: &mut Option<String>,
    mut comparison: Option<&mut super::requirement_checks::State>,
) {
    use super::components::WebIcon;
    let sky = Color32::from_rgb(125, 211, 252);
    ui.add_space(10.0);
    super::components::column_panel(ui, super::components::panel(), ui.available_width(), |ui| {
        let requirements = game.requirements.as_ref().filter(|requirements| {
            requirements
                .platforms
                .values()
                .any(|tiers| !tiers.is_empty())
        });
        if let Some(requirements) = requirements {
            let platforms: Vec<_> = requirements
                .platforms
                .iter()
                .filter(|(_, tiers)| !tiers.is_empty())
                .map(|(platform, _)| platform.as_str())
                .collect();
            if !platforms.contains(&selected.platform.as_str()) {
                selected.platform = platforms
                    .iter()
                    .copied()
                    .find(|platform| *platform == "linux")
                    .or_else(|| {
                        platforms
                            .iter()
                            .copied()
                            .find(|platform| *platform == "windows")
                    })
                    .unwrap_or(platforms[0])
                    .to_string();
            }
            let heading = |ui: &mut egui::Ui| {
                ui.label(WebIcon::Cpu.label(ui.style(), "System requirements", 20.0, sky));
                if let Some(source) = requirements.source.as_deref() {
                    let label = match source {
                        "community" => "Requirements entered by the community".to_string(),
                        "gog" => "Requirements from GOG".to_string(),
                        "steam" => "Requirements from Steam".to_string(),
                        _ => format!("Requirements from {source}"),
                    };
                    ui.label(RichText::new(label).size(12.0).color(MUTED));
                }
            };
            let platform_tabs = |ui: &mut egui::Ui, selected: &mut RequirementSelection| {
                ui.scope(|ui| {
                    ui.visuals_mut().selection.bg_fill = Color32::from_rgb(2, 132, 199);
                    super::components::tab_group(ui, |ui| {
                        for &platform in &platforms {
                            let label = match platform {
                                "linux" => "Linux",
                                "windows" => "Windows",
                                "mac" | "macos" => "macOS",
                                _ => platform,
                            };
                            let text = platform_icon(platform)
                                .map(|icon| icon.label(ui.style(), label, 14.0, Color32::WHITE))
                                .unwrap_or_else(|| label.into());
                            if ui
                                .selectable_label(selected.platform == platform, text)
                                .clicked()
                            {
                                selected.platform = platform.to_string();
                            }
                        }
                    });
                });
            };
            if ui.available_width() >= 700.0 {
                ui.columns(2, |columns| {
                    heading(&mut columns[0]);
                    columns[1]
                        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            platform_tabs(ui, selected)
                        });
                });
            } else {
                heading(ui);
                ui.add_space(10.0);
                platform_tabs(ui, selected);
            }
            let tiers = &requirements.platforms[&selected.platform];
            if !tiers.contains_key(&selected.tier) {
                selected.tier = if tiers.contains_key("minimum") {
                    "minimum".to_string()
                } else {
                    tiers
                        .keys()
                        .next()
                        .expect("Nonempty requirement tiers")
                        .clone()
                };
            }
            ui.add_space(14.0);
            let tier_tabs = |ui: &mut egui::Ui, selected: &mut RequirementSelection| {
                super::components::tab_group(ui, |ui| {
                    let mut keys: Vec<_> = tiers.keys().collect();
                    keys.sort_by_key(|tier| match tier.as_str() {
                        "minimum" => 0,
                        "recommended" => 1,
                        _ => 2,
                    });
                    for tier in keys {
                        let label = match tier.as_str() {
                            "minimum" => "Minimum",
                            "recommended" => "Recommended",
                            _ => tier,
                        };
                        if ui.selectable_label(selected.tier == *tier, label).clicked() {
                            selected.tier = tier.clone();
                        }
                    }
                });
            };
            if ui.available_width() >= 800.0 {
                ui.horizontal_top(|ui| {
                    tier_tabs(ui, selected);
                    if let Some(comparison) = comparison.as_deref_mut() {
                        ui.add_space(12.0);
                        comparison.picker(ui);
                    }
                });
            } else {
                tier_tabs(ui, selected);
                if let Some(comparison) = comparison.as_deref_mut() {
                    ui.add_space(8.0);
                    comparison.picker(ui);
                }
            }
            if let Some(comparison) = comparison.as_deref() {
                ui.add_space(8.0);
                comparison.status(ui);
            }
            let mut fields: Vec<_> = tiers[&selected.tier]
                .iter()
                .filter(|(_, value)| !value.is_null())
                .collect();
            let order = ["os", "cpu", "ram", "gpu", "storage"];
            fields.sort_by_key(|(key, _)| {
                order
                    .iter()
                    .position(|field| *field == key.as_str())
                    .unwrap_or(order.len())
            });
            ui.add_space(12.0);
            let row = comparison
                .as_deref()
                .and_then(|comparison| comparison.active());
            let mut tile_height = None;
            let mut highlighted = None;
            let mut tile_shapes = Vec::new();
            super::components::card_grid(
                ui,
                &fields,
                190.0,
                f32::INFINITY,
                |(key, _)| egui::IdSalt::new(key),
                |ui, (key, value), width| {
                    let height = *tile_height.get_or_insert_with(|| {
                        fields
                            .iter()
                            .map(|(key, value)| {
                                let mut measure = ui.new_child(
                                    egui::UiBuilder::new()
                                        .id_salt(("measure-requirement", key))
                                        .max_rect(egui::Rect::from_min_size(
                                            egui::Pos2::ZERO,
                                            egui::vec2(width, 10000.0),
                                        ))
                                        .layout(egui::Layout::top_down(egui::Align::Min))
                                        .invisible(),
                                );
                                requirement_tile(
                                    &mut measure,
                                    key,
                                    value,
                                    width,
                                    0.0,
                                    selected,
                                    row,
                                )
                                .response
                                .rect
                                .height()
                                    - 32.0
                            })
                            .fold(130.0, f32::max)
                    });
                    let start = ui.painter().add(egui::Shape::Noop);
                    let tile = requirement_tile(ui, key, value, width, height, selected, row);
                    let end = ui.painter().add(egui::Shape::Noop);
                    tile_shapes.push((key.as_str(), tile.response.rect, start, end));
                    if ui.rect_contains_pointer(tile.response.rect) {
                        highlighted = Some(key.as_str());
                    }
                },
            );
            if let Some(comparison) = comparison.as_deref_mut() {
                comparison.summaries(ui, &selected.platform, &selected.tier, &mut highlighted);
            }
            for (key, rect, start, end) in tile_shapes {
                let focus = ui.ctx().animate_bool_with_time(
                    ui.make_persistent_id((
                        "requirement-focus",
                        &selected.platform,
                        &selected.tier,
                        key,
                    )),
                    highlighted == Some(key),
                    0.25,
                );
                let dim = ui.ctx().animate_bool_with_time(
                    ui.make_persistent_id((
                        "requirement-dim",
                        &selected.platform,
                        &selected.tier,
                        key,
                    )),
                    highlighted.is_some_and(|highlighted| highlighted != key),
                    0.20,
                );
                let scaling = 1.0 + 0.03 * focus;
                let transform = egui::emath::TSTransform {
                    scaling,
                    translation: rect.center().to_vec2() * (1.0 - scaling)
                        + egui::vec2(0.0, -4.0 * focus),
                };
                // Transform paint only: hover effects must not reflow the grid or move hit targets.
                if focus > 0.0 || dim > 0.0 {
                    ui.ctx().graphics_mut(|graphics| {
                        let list = graphics.entry(ui.layer_id());
                        for index in start.0..end.0 {
                            list.mutate_shape(egui::layers::ShapeIdx(index), |shape| {
                                shape.shape.transform(transform);
                                if dim > 0.0 {
                                    egui::epaint::shape_transform::adjust_colors(
                                        &mut shape.shape,
                                        move |color| {
                                            if *color != Color32::PLACEHOLDER {
                                                *color = color.gamma_multiply(1.0 - 0.55 * dim);
                                            }
                                        },
                                    );
                                }
                            });
                        }
                    });
                }
                if focus > 0.0 {
                    let rect = transform * rect;
                    let color = super::requirement_checks::SPEC_HIGHLIGHT;
                    for spread in [2.0, 4.0, 6.0] {
                        ui.painter().rect_stroke(
                            rect.expand(spread),
                            14,
                            egui::Stroke::new(3.0, color.gamma_multiply(0.06 * focus)),
                            egui::StrokeKind::Outside,
                        );
                    }
                    ui.painter().rect_stroke(
                        rect,
                        14,
                        egui::Stroke::new(2.0, color.gamma_multiply(focus)),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        } else {
            ui.label(WebIcon::Cpu.label(ui.style(), "System requirements", 20.0, sky));
            ui.add_space(8.0);
            ui.label(RichText::new("No system requirements are available yet.").color(MUTED));
        }
        ui.add_space(12.0);
        if ui.link("Suggest requirements").clicked() {
            open_external(
                &format!("{}/requirements", game.url.trim_end_matches('/')),
                error,
            );
        }
    });
}

pub(super) fn requirement_tile(
    ui: &mut egui::Ui,
    key: &str,
    value: &Value,
    width: f32,
    height: f32,
    selected: &RequirementSelection,
    row: Option<&super::requirement_checks::Comparison>,
) -> egui::InnerResponse<()> {
    use super::components::WebIcon;
    let sky = Color32::from_rgb(125, 211, 252);
    let (label, icon) = match key {
        "os" => ("OS", platform_icon(&selected.platform)),
        "cpu" => ("CPU", Some(WebIcon::Cpu)),
        "ram" => ("RAM", Some(WebIcon::Memory)),
        "gpu" => ("GPU", Some(WebIcon::Display)),
        "storage" => ("Storage", Some(WebIcon::Storage)),
        _ => (key, None),
    };
    let color = row
        .and_then(|row| row.tier(&selected.platform, &selected.tier))
        .and_then(|checks| checks.color(key));
    let mut glow = None;
    let card = super::components::column_panel(
        ui,
        super::components::panel()
            .fill(Color32::from_rgb(17, 24, 39))
            .stroke(egui::Stroke::new(
                1.0,
                color
                    .map(|color| color.gamma_multiply(0.45))
                    .unwrap_or(super::BORDER),
            ))
            .inner_margin(16),
        width,
        |ui| {
            glow = Some(ui.painter().add(egui::Shape::Noop));
            ui.set_min_height(height);
            ui.horizontal(|ui| {
                if let Some(icon) = icon {
                    egui::Frame::new()
                        .fill(color.unwrap_or(sky).gamma_multiply(0.10))
                        .corner_radius(10)
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.label(icon.text(20.0, color.unwrap_or(sky)));
                        });
                }
                if let Some((status, color, hint)) = row
                    .and_then(|row| row.tier(&selected.platform, &selected.tier))
                    .and_then(|checks| checks.indicator(key))
                {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(status.text(18.0, color))
                            .on_hover_cursor(egui::CursorIcon::Help)
                            .on_hover_text(hint);
                    });
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new(label).size(11.0).strong().color(MUTED));
            ui.label(
                RichText::new(value_text(value))
                    .size(14.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            if let Some(row) = row {
                ui.add_space(6.0);
                if height == 0.0 {
                    super::requirement_checks::tile(
                        ui,
                        row,
                        &selected.platform,
                        &selected.tier,
                        key,
                    );
                } else {
                    super::requirement_checks::tile_details(
                        ui,
                        row,
                        &selected.platform,
                        &selected.tier,
                        key,
                    );
                    let mut footer = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt(("measure-requirement-footer", key))
                            .max_rect(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(ui.available_width(), 10000.0),
                            ))
                            .layout(egui::Layout::top_down(egui::Align::Min))
                            .invisible(),
                    );
                    super::requirement_checks::tile_system(&mut footer, row, key);
                    let used = ui.cursor().top() - ui.max_rect().top();
                    ui.add_space((height - used - footer.min_rect().height()).max(0.0));
                    super::requirement_checks::tile_system(ui, row, key);
                }
            }
        },
    );
    super::requirement_checks::card_effect(
        ui,
        card.response.rect,
        color.unwrap_or(sky),
        glow,
        "requirement-card-effect",
    );
    card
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

fn game_install_targets(
    game: &GameDetail,
    local_launchers: Option<&Vec<crate::launchers::LauncherInfo>>,
    context: Option<&(String, String, bool)>,
) -> Vec<crate::apply::GameInstallTarget> {
    use crate::apply::{library_install_target, GameInstallTarget};
    let mut targets = Vec::new();
    if let Some(id) = steam_install_target(game, local_launchers, context) {
        targets.push(GameInstallTarget::Steam(id.into()));
    }
    if let Some((kind, id, false)) = context {
        for local in local_launchers
            .into_iter()
            .flatten()
            .filter(|local| &local.kind == kind)
        {
            if let Some(game) = local.games.iter().find(|game| &game.id == id) {
                if let Some(target) = library_install_target(kind, game) {
                    if !targets.contains(&target) {
                        targets.push(target);
                    }
                }
            }
        }
    }
    for entry in &game.launchers {
        for local in local_launchers
            .into_iter()
            .flatten()
            .filter(|local| local.root.is_some() && local.error.is_none())
        {
            if local.kind == "lutris"
                && matches!(entry.kind.as_str(), "lutris" | "lutris_standalone")
                && !local
                    .games
                    .iter()
                    .any(|game| game.id == entry.app_id && game.installed)
                && !context.is_some_and(|(kind, id, installed)| {
                    kind == "lutris" && id == &entry.app_id && *installed
                })
            {
                let target = GameInstallTarget::Lutris(entry.app_id.clone());
                if target.url().is_ok() && !targets.contains(&target) {
                    targets.push(target);
                }
            }
            if local.kind == "heroic" {
                for game in local.games.iter().filter(|game| game.id == entry.app_id) {
                    let source_matches = match entry.kind.as_str() {
                        "heroic" => true,
                        "epic" | "legendary" => game.heroic_runner.as_deref() == Some("legendary"),
                        "gog" => game.heroic_runner.as_deref() == Some("gog"),
                        "amazon" | "nile" => game.heroic_runner.as_deref() == Some("nile"),
                        _ => false,
                    };
                    if source_matches
                        && !context.is_some_and(|(kind, id, installed)| {
                            kind == "heroic" && id == &game.id && *installed
                        })
                    {
                        if let Some(target) = library_install_target("heroic", game) {
                            if !targets.contains(&target) {
                                targets.push(target);
                            }
                        }
                    }
                }
            }
        }
    }
    targets
}

fn steam_install_target<'a>(
    game: &'a GameDetail,
    local_launchers: Option<&Vec<crate::launchers::LauncherInfo>>,
    context: Option<&'a (String, String, bool)>,
) -> Option<&'a str> {
    let context_id = context
        .filter(|(launcher, _, installed)| launcher == "steam" && !installed)
        .map(|(_, id, _)| id.as_str());
    context_id
        .into_iter()
        .chain(
            game.launchers
                .iter()
                .filter(|entry| entry.kind == "steam")
                .map(|entry| entry.app_id.as_str()),
        )
        .find(|id| {
            crate::apply::steam_install_url(id).is_ok()
                && !context.is_some_and(|(launcher, installed_id, installed)| {
                    launcher == "steam" && *installed && installed_id == *id
                })
                && !local_launchers.is_some_and(|launchers| {
                    launchers.iter().any(|launcher| {
                        launcher.kind == "steam"
                            && launcher
                                .games
                                .iter()
                                .any(|game| game.installed && !game.nonsteam && game.id == *id)
                    })
                })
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

fn report_launcher_target(
    game: &GameDetail,
    local_launchers: Option<&Vec<crate::launchers::LauncherInfo>>,
    context: Option<&(String, String, bool)>,
) -> Option<(String, String)> {
    if let Some((launcher, id, true)) = context {
        if supported_launcher(launcher).is_some() {
            return Some((launcher.clone(), id.clone()));
        }
    }
    let mut targets = game
        .launchers
        .iter()
        .filter_map(|entry| {
            let launcher = supported_launcher(&entry.kind)?;
            local_launchers?
                .iter()
                .any(|local| {
                    local.kind == launcher
                        && local
                            .games
                            .iter()
                            .any(|game| game.installed && game.id == entry.app_id)
                })
                .then(|| (launcher.to_string(), entry.app_id.clone()))
        })
        .collect::<Vec<_>>();
    targets.sort();
    targets.dedup();
    (targets.len() == 1).then(|| targets.remove(0))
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

fn render_supplementary(
    ui: &mut egui::Ui,
    game: &GameDetail,
    extras: &Extras,
    covers: &mut super::cover_art::CoverArt,
    open_game: &mut Option<String>,
    error: &mut Option<String>,
) {
    if let Some(anticheat) = &game.anticheat_details {
        section(ui, "Anti-cheat", |ui| {
            fact(ui, "Status", anticheat.status.clone());
            fact(ui, "Software", joined(&anticheat.names));
            if let Some(notes) = &anticheat.notes {
                ui.label(notes);
            }
            if let Some(url) = &anticheat.reference_url {
                if ui.link("Reference").clicked() {
                    open_external(url, error);
                }
            }
            fact(ui, "Last checked", anticheat.last_synced_at.clone());
        });
    }
    if let Some(commerce) = &extras.commerce {
        render_commerce(ui, commerce, error);
    }
    section(ui, "Useful links", |ui| {
        if extras.links.is_empty() {
            ui.label(RichText::new("No useful links for this game yet.").color(MUTED));
        }
        for link in &extras.links {
            if ui.link(&link.title).clicked() {
                open_external(&link.url, error);
            }
            if let Some(description) = &link.description {
                ui.label(RichText::new(description).color(MUTED));
            }
            ui.add_space(6.0);
        }
    });
    if !extras.similar_games.is_empty() {
        section(ui, "Similar games", |ui| {
            render_related(ui, &extras.similar_games, covers, open_game)
        });
    }
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        for (label, suffix) in [
            ("Suggest edits", "edit"),
            ("Suggest price or offer", "deals/suggest"),
            ("Suggest similar game", "similar/suggest"),
            ("Suggest a link", "links"),
        ] {
            if ui.button(label).clicked() {
                open_external(
                    &format!("{}/{suffix}", game.url.trim_end_matches('/')),
                    error,
                );
            }
        }
    });
}

fn render_commerce(ui: &mut egui::Ui, commerce: &Commerce, error: &mut Option<String>) {
    section(ui, "Where to buy", |ui| {
        ui.horizontal_wrapped(|ui| {
            for store in &commerce.stores {
                if ui.button(&store.label).clicked() {
                    open_external(&store.url, error);
                }
            }
            for link in &commerce.buy_links {
                if ui.button(&link.name).clicked() {
                    open_external(&link.url, error);
                }
            }
        });
        let store_label = |store: &str| {
            commerce
                .stores
                .iter()
                .find(|entry| entry.store == store)
                .map(|entry| entry.label.clone())
                .unwrap_or_else(|| store.to_string())
        };
        for price in &commerce.prices {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let label = store_label(&price.store);
                if let Some(url) = &price.url {
                    if ui.link(label).clicked() {
                        open_external(url, error);
                    }
                } else {
                    ui.label(label);
                }
                ui.label(
                    RichText::new(&price.formatted_price)
                        .strong()
                        .color(Color32::from_rgb(110, 231, 183)),
                );
                if let Some(discount) = price.discount_percent.filter(|discount| *discount > 0.0) {
                    metadata_chip(ui, &format!("-{discount:.0}%"), None);
                }
            });
            fact(
                ui,
                "Converted price",
                price.formatted_converted_price.clone(),
            );
            fact(ui, "Historical low", price.formatted_lowest_price.clone());
            fact(ui, "Offer ends", price.expires_at.clone());
            fact(ui, "Updated", price.updated_at.clone());
        }
        for deal in &commerce.deals {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let label = store_label(&deal.store);
                if let Some(url) = &deal.url {
                    if ui.link(label).clicked() {
                        open_external(url, error);
                    }
                } else {
                    ui.label(label);
                }
                ui.label(
                    RichText::new(&deal.formatted_sale_price)
                        .strong()
                        .color(PURPLE),
                );
                if let Some(original) = &deal.formatted_original_price {
                    ui.label(RichText::new(original).strikethrough().color(MUTED));
                }
            });
            fact(ui, "Offer ends", deal.expires_at.clone());
        }
        if let Some(offer) = &commerce.yuplay_offer {
            ui.separator();
            if ui
                .link(format!("{} · {}", offer.name, offer.formatted_price))
                .clicked()
            {
                open_external(&offer.url, error);
            }
            fact(
                ui,
                "Last checked (Unix time)",
                offer.checked_at.map(|timestamp| timestamp.to_string()),
            );
        }
        if commerce.prices.is_empty()
            && commerce.deals.is_empty()
            && commerce.yuplay_offer.is_none()
        {
            ui.label(RichText::new("No price information is available yet.").color(MUTED));
        }
    });
}

fn render_related(
    ui: &mut egui::Ui,
    games: &[ExtraGame],
    covers: &mut super::cover_art::CoverArt,
    open_game: &mut Option<String>,
) {
    super::components::card_grid(
        ui,
        games,
        165.0,
        230.0,
        |game| egui::IdSalt::new(("related", &game.slug)),
        |ui, game, width| {
            if (super::components::GameCard {
                title: &game.title,
                cover: game.cover.as_deref(),
                rating: game.rating.as_deref(),
                report_count: game.report_count,
                kind: (!game.kind.is_empty()).then_some(game.kind.as_str()),
            })
            .show(ui, covers, egui::IdSalt::new(&game.slug), width)
            .clicked()
            {
                *open_game = Some(game.slug.clone());
            }
        },
    );
}

fn value_text(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_string)
}

pub(super) fn render_extras(
    ui: &mut egui::Ui,
    extras: &Extras,
    selected_tab: &mut ExtrasTab,
    open_game: &mut Option<String>,
    link_error: &mut Option<String>,
    covers: &mut super::cover_art::CoverArt,
    gallery: &mut super::gallery::State,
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
                render_related(ui, &extras.variants, covers, open_game);
            }
            ExtrasTab::Mods => {
                render_related(ui, &extras.mods, covers, open_game);
            }
            ExtrasTab::Videos => {
                super::components::card_grid(
                    ui,
                    &extras.videos.iter().enumerate().collect::<Vec<_>>(),
                    240.0,
                    360.0,
                    |(_, video)| egui::IdSalt::new(&video.url),
                    |ui, (index, video), width| {
                        if media_card(
                            ui,
                            covers,
                            video.thumbnail.as_deref(),
                            video.title.as_deref().unwrap_or("Video"),
                            width,
                            None,
                        ) {
                            gallery.open(
                                extras
                                    .videos
                                    .iter()
                                    .map(|video| super::gallery::Item {
                                        kind: super::gallery::Kind::Video,
                                        url: video.url.clone(),
                                        preview: video.thumbnail.clone(),
                                        title: video.title.clone(),
                                    })
                                    .collect(),
                                *index,
                            );
                        }
                    },
                );
            }
            ExtrasTab::Screenshots => {
                super::components::card_grid(
                    ui,
                    &extras.screenshots.iter().enumerate().collect::<Vec<_>>(),
                    240.0,
                    360.0,
                    |(_, shot)| egui::IdSalt::new(&shot.url),
                    |ui, (index, shot), width| {
                        if media_card(
                            ui,
                            covers,
                            Some(&shot.url),
                            shot.title.as_deref().unwrap_or("View screenshot"),
                            width,
                            None,
                        ) {
                            gallery.open(
                                extras
                                    .screenshots
                                    .iter()
                                    .map(|shot| super::gallery::Item {
                                        kind: super::gallery::Kind::Image,
                                        url: shot.url.clone(),
                                        preview: Some(shot.url.clone()),
                                        title: shot.title.clone(),
                                    })
                                    .collect(),
                                *index,
                            );
                        }
                    },
                );
            }
            ExtrasTab::Guides => {
                super::components::card_grid(
                    ui,
                    &extras.guides,
                    240.0,
                    360.0,
                    |guide| egui::IdSalt::new(&guide.url),
                    |ui, guide, width| {
                        let details = format!(
                            "{} · {} — {}",
                            guide.category, guide.language, guide.excerpt
                        );
                        if media_card(
                            ui,
                            covers,
                            guide.cover.as_deref(),
                            &guide.title,
                            width,
                            Some(&details),
                        ) {
                            open_external(&guide.url, link_error);
                        }
                    },
                );
            }
            ExtrasTab::Articles => {
                super::components::card_grid(
                    ui,
                    &extras.articles,
                    240.0,
                    360.0,
                    |article| egui::IdSalt::new(&article.url),
                    |ui, article, width| {
                        if media_card(
                            ui,
                            covers,
                            article.cover.as_deref(),
                            &article.title,
                            width,
                            article.excerpt.as_deref(),
                        ) {
                            open_external(&article.url, link_error);
                        }
                    },
                );
            }
        }
    });
}

fn open_external(url: &str, error: &mut Option<String>) {
    *error = crate::system::open_url(url.to_string()).err();
}

fn media_card(
    ui: &mut egui::Ui,
    covers: &mut super::cover_art::CoverArt,
    preview: Option<&str>,
    title: &str,
    width: f32,
    description: Option<&str>,
) -> bool {
    super::components::column_panel(ui, super::components::panel(), width, |ui| {
        let response =
            covers.show_preview(ui, preview, egui::vec2(ui.available_width() - 2.0, 135.0));
        let preview_clicked = ui
            .interact(
                response.rect,
                ui.scope_id().with_salt(egui::IdSalt::new("media-preview")),
                egui::Sense::click(),
            )
            .clicked();
        ui.add_space(8.0);
        let title_clicked = ui.link(title).clicked();
        if let Some(description) = description {
            ui.label(RichText::new(description).size(11.0).color(MUTED));
        }
        preview_clicked || title_clicked
    })
    .inner
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/game_detail.rs"]
mod tests;

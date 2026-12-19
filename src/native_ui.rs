use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

mod bulk_match;
mod clients;
mod components;
mod cover_art;
mod custom_launchers;
mod gallery;
mod game_detail;
mod game_suggestion;
mod games;
mod image_cache;
mod install;
mod performance;
mod prefixnest;
mod report;
mod requirement_checks;
mod runners;
mod settings;
mod shell;
mod system;
mod video;
mod window_chrome;

use components::{rating_badge, GameCard};

const API_BASE: &str = crate::api::BASE_URL;
const BACKGROUND: Color32 = Color32::from_rgb(16, 17, 24);
const PANEL: Color32 = Color32::from_rgb(24, 25, 35);
const SURFACE: Color32 = Color32::from_rgb(29, 30, 42);
const BORDER: Color32 = Color32::from_rgb(48, 50, 66);
const SIDEBAR: Color32 = Color32::from_rgb(19, 20, 29);
const PURPLE: Color32 = Color32::from_rgb(159, 133, 255);
const ACCENT_SURFACE: Color32 = Color32::from_rgb(44, 37, 66);
const TEXT: Color32 = Color32::from_rgb(237, 239, 248);
const MUTED: Color32 = Color32::from_rgb(176, 183, 200);

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Page {
    Home,
    Games,
    GameDetail,
    Launchers,
    GameClients,
    Install,
    CustomLaunchers,
    Runners,
    PrefixNest,
    Environment,
    GamingTools,
    MySystem,
    Settings,
}

impl Page {
    const ALL: [(Self, &'static str); 12] = [
        (Self::Home, "Home"),
        (Self::Games, "Games"),
        (Self::Launchers, "Launchers"),
        (Self::GameClients, "Game clients"),
        (Self::CustomLaunchers, "Custom launchers"),
        (Self::Install, "Install"),
        (Self::Runners, "Runners"),
        (Self::PrefixNest, "PrefixNest"),
        (Self::Environment, "Environment"),
        (Self::GamingTools, "Gaming tools"),
        (Self::MySystem, "My system"),
        (Self::Settings, "Settings"),
    ];
}

#[derive(Deserialize)]
struct CatalogResponse {
    #[serde(default)]
    total: u64,
    #[serde(default)]
    games: Vec<CatalogGame>,
}

#[derive(Deserialize)]
struct CatalogGame {
    title: String,
    slug: String,
    #[serde(default, rename = "reportCount")]
    report_count: u32,
    rating: Option<String>,
    cover: Option<String>,
}

struct HomeSnapshot {
    launchers: Result<Vec<crate::launchers::LauncherInfo>, String>,
    catalog: Result<CatalogResponse, String>,
}

#[derive(Clone)]
struct LaunchRequest {
    launcher: String,
    id: String,
    title: String,
    nonsteam: bool,
}

enum MatchTask {
    Automatic(
        String,
        u64,
        LaunchRequest,
        Result<Option<crate::matching::MatchedGame>, String>,
    ),
    Cover(
        String,
        u64,
        Result<Option<crate::matching::MatchedGame>, String>,
    ),
    Search(
        String,
        u64,
        String,
        Result<crate::matching::TitleCheck, String>,
    ),
}

struct MatchDialog {
    key: String,
    launcher: String,
    id: String,
    title: String,
    query: String,
    results: Vec<crate::matching::MatchedGame>,
    searching: bool,
    error: Option<String>,
    nonsteam: bool,
    request: u64,
    checked_query: Option<String>,
    check: Option<crate::matching::TitleCheck>,
}

pub struct NativeApp {
    page: Page,
    home: Option<HomeSnapshot>,
    home_rx: Receiver<HomeSnapshot>,
    selected_launcher: Option<usize>,
    launcher_installed: bool,
    launcher_source: components::SteamFilter,
    launcher_query: String,
    launcher_limit: usize,
    launch_tx: mpsc::Sender<(String, Result<(), String>)>,
    launch_rx: Receiver<(String, Result<(), String>)>,
    launch_conflict: Option<LaunchRequest>,
    launch_busy: Option<String>,
    launch_notice: Option<(String, Result<(), String>)>,
    install_notice: Option<Result<String, String>>,
    profiles: crate::profiles::ProfileStore,
    selected_profile: Option<String>,
    profile_error: Option<String>,
    apply_tx: Sender<(String, Result<String, String>)>,
    apply_rx: Receiver<(String, Result<String, String>)>,
    apply_busy: Option<String>,
    apply_notice: Option<(String, Result<String, String>)>,
    manual_links: crate::matching::ManualLinks,
    matching_error: Option<String>,
    match_results: HashMap<String, MatchState>,
    match_jobs: bulk_match::MatchJobs,
    bulk_match: bulk_match::State,
    cover_matches: HashMap<String, CoverMatch>,
    next_cover_request: u64,
    match_tx: Sender<MatchTask>,
    match_rx: Receiver<MatchTask>,
    match_dialog: Option<MatchDialog>,
    next_match_search: u64,
    game_suggestion: game_suggestion::State,
    cover_art: cover_art::CoverArt,
    logo: egui::TextureHandle,
    window_title: String,
    games: games::State,
    game_detail: game_detail::State,
    clients: clients::State,
    desktop_links: Option<crate::desktop_protocol::DesktopLinkSession>,
    video: video::Player,
    install: install::State,
    custom_launchers: custom_launchers::State,
    performance_tools: performance::State,
    runners: runners::State,
    prefixnest: prefixnest::State,
    settings: settings::State,
    system_info: system::State,
}

#[derive(Clone)]
enum MatchState {
    Loading,
    Ready(Option<crate::matching::MatchedGame>),
    Error(String),
}

fn library_game_title(
    game: &crate::launchers::LibraryGame,
    manual: Option<&crate::matching::ManualLink>,
    matched: Option<&MatchState>,
    cover: Option<&MatchState>,
) -> String {
    if !game.title.trim().is_empty() {
        return game.title.clone();
    }
    if let Some(link) = manual.filter(|link| !link.title.trim().is_empty()) {
        return link.title.clone();
    }
    for state in [matched, cover].into_iter().flatten() {
        if let MatchState::Ready(Some(game)) = state {
            if !game.title.trim().is_empty() {
                return game.title.clone();
            }
        }
    }
    game.id.clone()
}

fn restored_match_states(links: &crate::matching::ManualLinks) -> HashMap<String, MatchState> {
    links
        .cached_matches()
        .map(|(key, game)| (key, MatchState::Ready(Some(game))))
        .collect()
}

#[derive(Clone)]
struct CoverMatch {
    request: u64,
    state: MatchState,
}

impl NativeApp {
    pub fn new(context: &eframe::CreationContext<'_>) -> Self {
        configure_style(&context.egui_ctx);
        let logo = load_logo(&context.egui_ctx);
        let (launch_tx, launch_rx) = mpsc::channel();
        let (apply_tx, apply_rx) = mpsc::channel();
        let (match_tx, match_rx) = mpsc::channel();
        let (profiles, profile_error) = match crate::profiles::ProfileStore::load() {
            Ok(profiles) => (profiles, None),
            Err(error) => (crate::profiles::ProfileStore::default(), Some(error)),
        };
        let (manual_links, matching_error) = match crate::matching::ManualLinks::load() {
            Ok(links) => (links, None),
            Err(error) => (crate::matching::ManualLinks::default(), Some(error)),
        };
        let match_results = restored_match_states(&manual_links);
        let mut app = Self {
            page: Page::Home,
            home: None,
            home_rx: load_in_background(),
            selected_launcher: None,
            launcher_installed: true,
            launcher_source: components::SteamFilter::default(),
            launcher_query: String::new(),
            launcher_limit: 90,
            launch_tx,
            launch_rx,
            launch_conflict: None,
            launch_busy: None,
            launch_notice: None,
            install_notice: None,
            profiles,
            selected_profile: None,
            profile_error,
            apply_tx,
            apply_rx,
            apply_busy: None,
            apply_notice: None,
            manual_links,
            matching_error,
            match_results,
            match_jobs: bulk_match::MatchJobs::default(),
            bulk_match: bulk_match::State::default(),
            cover_matches: HashMap::new(),
            next_cover_request: 0,
            match_tx,
            match_rx,
            match_dialog: None,
            next_match_search: 0,
            game_suggestion: game_suggestion::State::default(),
            cover_art: cover_art::CoverArt::default(),
            logo,
            window_title: "PenguinDB".into(),
            games: games::State::default(),
            game_detail: game_detail::State::default(),
            clients: clients::State::default(),
            desktop_links: None,
            video: video::Player::new(context),
            install: install::State::default(),
            custom_launchers: custom_launchers::State::default(),
            performance_tools: performance::State::default(),
            runners: runners::State::default(),
            prefixnest: prefixnest::State::default(),
            settings: settings::State::default(),
            system_info: system::State::default(),
        };
        app.system_info.startup_sync(&context.egui_ctx);
        app.settings.startup_sync(&context.egui_ctx);
        app
    }

    fn reload_home(&mut self) {
        self.home = None;
        self.home_rx = load_in_background();
    }

    fn client_catalogue_action(
        &mut self,
        action: clients::CatalogueAction,
        context: &egui::Context,
    ) {
        match action {
            clients::CatalogueAction::Game(slug) => {
                self.game_detail.set_back_page(Page::GameClients);
                self.game_detail.open(slug, context);
                self.page = Page::GameDetail;
            }
            clients::CatalogueAction::SteamLibrary => {
                self.selected_launcher = self
                    .home
                    .as_ref()
                    .and_then(|home| home.launchers.as_ref().ok())
                    .and_then(|launchers| {
                        launchers
                            .iter()
                            .position(|launcher| launcher.kind == "steam")
                    });
                self.launcher_installed = true;
                self.launcher_source = components::SteamFilter::Steam;
                self.launcher_query.clear();
                self.launcher_limit = 90;
                self.page = Page::Launchers;
            }
            clients::CatalogueAction::RescanSteam => self.reload_home(),
        }
    }

    fn request_launch(&mut self, request: LaunchRequest) {
        self.launch_notice = None;
        match crate::apply::launch_game_native(&request.launcher, &request.id, request.nonsteam) {
            Ok(()) => self.launch_notice = Some((request.title, Ok(()))),
            Err(error) if error == "steam_conflict" => self.launch_conflict = Some(request),
            Err(error) => self.launch_notice = Some((request.title, Err(error))),
        }
    }

    fn close_flatpak_steam_and_launch(&mut self, request: LaunchRequest, context: &egui::Context) {
        self.launch_conflict = None;
        self.launch_busy = Some(request.title.clone());
        let sender = self.launch_tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = crate::apply::stop_flatpak_steam().and_then(|()| {
                thread::sleep(std::time::Duration::from_millis(1500));
                crate::apply::launch_game_native(&request.launcher, &request.id, request.nonsteam)
            });
            let _ = sender.send((request.title, result));
            context.request_repaint();
        });
    }

    fn poll_launch(&mut self) {
        if let Ok(result) = self.launch_rx.try_recv() {
            self.launch_busy = None;
            self.launch_notice = Some(result);
        }
    }

    fn persist_profiles(&mut self) {
        self.profile_error = self.profiles.save().err();
    }

    fn request_profile_apply(
        &mut self,
        kind: String,
        id: String,
        title: String,
        profile: crate::profiles::EnvironmentProfile,
        context: &egui::Context,
    ) {
        if self.apply_busy.is_some() {
            return;
        }
        if let Err(error) = crate::profiles::ProfileStore::setup(&profile, &id) {
            self.apply_notice = Some((title, Err(error)));
            return;
        }

        self.apply_notice = None;
        self.apply_busy = Some(title.clone());
        let sender = self.apply_tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(apply_profile(&kind, &id, &profile)));
            let _ = sender.send((title, result));
            context.request_repaint();
        });
    }

    fn poll_profile_apply(&mut self) {
        if let Ok(result) = self.apply_rx.try_recv() {
            self.apply_busy = None;
            self.apply_notice = Some(result);
        }
    }

    fn request_match(
        &mut self,
        launcher: String,
        id: String,
        title: String,
        nonsteam: bool,
        context: &egui::Context,
        cover_only: bool,
    ) {
        let key = format!("{launcher}:{id}");
        let request = if cover_only {
            self.next_cover_request += 1;
            self.cover_matches.insert(
                key.clone(),
                CoverMatch {
                    request: self.next_cover_request,
                    state: MatchState::Loading,
                },
            );
            self.next_cover_request
        } else {
            if matches!(self.match_results.get(&key), Some(MatchState::Loading)) {
                return;
            }
            let Some(request) = self.match_jobs.begin(&key) else {
                self.matching_error =
                    Some("Matching is busy. Wait for the current requests to finish.".into());
                return;
            };
            self.match_results.insert(key.clone(), MatchState::Loading);
            request
        };
        context.request_repaint();
        let manual = self.manual_links.get(&launcher, &id).map(<[_]>::to_vec);
        let sender = self.match_tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::matching::find_match(
                        &launcher, &id, &title, nonsteam, manual,
                    ))
                });
            let task = if cover_only {
                MatchTask::Cover(key, request, result)
            } else {
                MatchTask::Automatic(
                    key,
                    request,
                    LaunchRequest {
                        launcher,
                        id,
                        title,
                        nonsteam,
                    },
                    result,
                )
            };
            let _ = sender.send(task);
            context.request_repaint();
        });
    }

    fn open_match_dialog(
        &mut self,
        launcher: String,
        id: String,
        title: String,
        nonsteam: bool,
        context: &egui::Context,
    ) {
        let key = format!("{launcher}:{id}");
        let query = self
            .manual_links
            .get(&launcher, &id)
            .and_then(|links| links.first())
            .map(|link| link.title.clone())
            .filter(|query| !query.is_empty())
            .unwrap_or_else(|| title.clone());
        self.next_match_search += 1;
        let request = self.next_match_search;
        let search = query.trim().to_string();
        self.match_dialog = Some(MatchDialog {
            key: key.clone(),
            launcher,
            id,
            title,
            query,
            results: Vec::new(),
            searching: !search.is_empty(),
            error: None,
            nonsteam,
            request,
            checked_query: None,
            check: None,
        });
        if !search.is_empty() {
            self.start_match_search(key, request, search, context);
        }
        context.request_repaint();
    }

    fn start_match_search(
        &mut self,
        key: String,
        request: u64,
        query: String,
        context: &egui::Context,
    ) {
        context.request_repaint();
        let sender = self.match_tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(crate::matching::check_title(&query)));
            let _ = sender.send(MatchTask::Search(key, request, query, result));
            context.request_repaint();
        });
    }

    fn poll_matches(&mut self, context: &egui::Context) {
        while let Ok(task) = self.match_rx.try_recv() {
            match task {
                MatchTask::Automatic(key, request, game, result) => {
                    let accepted = self.match_jobs.finish(&key, request);
                    let batch = self.bulk_match.finish(request, &result, accepted);
                    if !accepted {
                        continue;
                    }
                    if let Ok(Some(matched)) = &result {
                        self.manual_links
                            .remember_match(&game.launcher, &game.id, matched);
                        self.save_manual_links();
                    }
                    if matches!(&result, Ok(None))
                        && !batch
                        && self.match_dialog.is_none()
                        && !self.game_suggestion.is_open()
                    {
                        self.open_match_dialog(
                            game.launcher,
                            game.id,
                            game.title,
                            game.nonsteam,
                            context,
                        );
                    }
                    self.match_results.insert(
                        key,
                        match result {
                            Ok(game) => MatchState::Ready(game),
                            Err(error) => MatchState::Error(error),
                        },
                    );
                }
                MatchTask::Cover(key, request, result) => {
                    finish_cover_lookup(&mut self.cover_matches, &key, request, result);
                }
                MatchTask::Search(key, request, query, result) => {
                    if let Some(dialog) = self
                        .match_dialog
                        .as_mut()
                        .filter(|d| d.key == key && d.request == request)
                    {
                        dialog.searching = false;
                        match result {
                            Ok(check) => {
                                dialog.results = check
                                    .games
                                    .iter()
                                    .map(|candidate| candidate.game.clone())
                                    .collect();
                                dialog.checked_query = Some(query);
                                dialog.check = Some(check);
                                dialog.error = None;
                            }
                            Err(error) => dialog.error = Some(error),
                        }
                    }
                }
            }
        }
    }

    fn save_manual_links(&mut self) {
        self.matching_error = self.manual_links.save().err();
    }

    fn matching_dialog(&mut self, context: &egui::Context) {
        let Some(mut dialog) = self.match_dialog.take() else {
            return;
        };
        let existing_links = self
            .manual_links
            .get(&dialog.launcher, &dialog.id)
            .unwrap_or_default()
            .to_vec();
        let mut open = true;
        let mut search_query = None;
        let mut selected_game = None;
        let mut removed_link = None;
        let mut unlink = false;
        let mut suggest = false;
        let can_unlink = self
            .manual_links
            .get(&dialog.launcher, &dialog.id)
            .is_some();
        components::dialog(context, "Link a PenguinDB game")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(480.0)
            .show(context, |ui| {
                ui.label(format!(
                    "Choose the catalogue entry for {}.",
                    if dialog.title.is_empty() {
                        &dialog.id
                    } else {
                        &dialog.title
                    }
                ));
                if !existing_links.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Linked games").strong().color(Color32::WHITE));
                    for link in &existing_links {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(&link.title);
                            if ui.small_button("Remove").clicked() {
                                removed_link = Some(link.slug.clone());
                            }
                        });
                    }
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let edited = ui
                        .add_enabled(
                            !dialog.searching,
                            egui::TextEdit::singleline(&mut dialog.query)
                                .char_limit(150)
                                .hint_text("Search PenguinDB games…")
                                .desired_width(330.0),
                        )
                        .changed();
                    if edited {
                        dialog.results.clear();
                        dialog.check = None;
                        dialog.checked_query = None;
                    }
                    if ui
                        .add_enabled(
                            !dialog.query.trim().is_empty() && !dialog.searching,
                            egui::Button::new("Search"),
                        )
                        .clicked()
                    {
                        search_query = Some((dialog.key.clone(), dialog.query.trim().to_string()));
                    }
                });
                if dialog.searching {
                    components::loading_message(ui, "Searching…");
                }
                if let Some(error) = &dialog.error {
                    ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                }
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        for game in &dialog.results {
                            Frame::new()
                                .fill(PANEL)
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(10.0)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(&game.title)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} reports{}",
                                                    game.report_count,
                                                    game.rating
                                                        .as_deref()
                                                        .map(|rating| format!(" · {rating}"))
                                                        .unwrap_or_default()
                                                ))
                                                .size(11.0)
                                                .color(MUTED),
                                            );
                                        });
                                        ui.vertical(|ui| {
                                            if ui.button("Link").clicked() {
                                                selected_game = Some((game.clone(), false));
                                            }
                                            if !existing_links.is_empty()
                                                && ui.small_button("Add").clicked()
                                            {
                                                selected_game = Some((game.clone(), true));
                                            }
                                        });
                                    });
                                });
                            ui.add_space(5.0);
                        }
                    });
                if !dialog.searching && dialog.error.is_none() && dialog.results.is_empty() {
                    ui.label(
                        RichText::new(if dialog.checked_query.is_some() {
                            "No database games found for this title."
                        } else {
                            "Search for a game to link it."
                        })
                        .color(MUTED),
                    );
                }
                if !dialog.searching
                    && dialog.error.is_none()
                    && dialog.checked_query.as_deref() == Some(dialog.query.trim())
                {
                    if let Some(check) = &dialog.check {
                        if check.can_suggest {
                            ui.label(
                                "None of these is your game? Suggest a missing game for review.",
                            );
                            if ui.button("Suggest game").clicked() {
                                suggest = true;
                            }
                        } else {
                            ui.label(
                                "An exact or alternative title already exists. Link it above.",
                            );
                        }
                    }
                }
                ui.add_space(6.0);
                if ui
                    .add_enabled(can_unlink, egui::Button::new("Unlink"))
                    .clicked()
                {
                    unlink = true;
                }
            });

        if !open {
            self.match_dialog = None;
            context.request_repaint();
            return;
        }
        if suggest {
            if let Some(check) = dialog.check.take() {
                self.game_suggestion.open(
                    dialog.launcher,
                    dialog.id,
                    dialog.query.trim().to_string(),
                    dialog.nonsteam,
                    check,
                    context,
                );
            }
            return;
        }
        if let Some((game, add)) = selected_game {
            self.match_jobs.invalidate(&dialog.key);
            self.cover_matches.remove(&dialog.key);
            if add {
                self.manual_links.add(&dialog.launcher, &dialog.id, &game);
                self.match_results.remove(&dialog.key);
            } else {
                self.manual_links.set(&dialog.launcher, &dialog.id, &game);
                self.match_results
                    .insert(dialog.key.clone(), MatchState::Ready(Some(game)));
            }
            self.save_manual_links();
            return;
        }
        if let Some(slug) = removed_link {
            self.match_jobs.invalidate(&dialog.key);
            self.cover_matches.remove(&dialog.key);
            self.manual_links
                .remove_one(&dialog.launcher, &dialog.id, &slug);
            self.match_results.remove(&dialog.key);
            self.save_manual_links();
            return;
        }
        if unlink {
            self.match_jobs.invalidate(&dialog.key);
            self.cover_matches.remove(&dialog.key);
            self.manual_links.remove(&dialog.launcher, &dialog.id);
            self.match_results.remove(&dialog.key);
            self.save_manual_links();
            return;
        }
        if let Some((key, query)) = search_query {
            self.next_match_search += 1;
            let request = self.next_match_search;
            dialog.request = request;
            dialog.searching = true;
            dialog.error = None;
            dialog.check = None;
            dialog.checked_query = None;
            self.match_dialog = Some(dialog);
            self.start_match_search(key, request, query, context);
        } else {
            self.match_dialog = Some(dialog);
        }
    }

    fn environment_page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(20.0);
        components::page_heading(
            ui,
            "Environment profiles",
            "Create reusable environment variables, wrapper commands and launch arguments.",
        );
        ui.add_space(14.0);
        if let Some(error) = &self.profile_error {
            ui.label(RichText::new(error).color(Color32::LIGHT_RED));
            ui.add_space(8.0);
        }

        if self.selected_profile.as_ref().is_none_or(|selected| {
            !self
                .profiles
                .profiles
                .iter()
                .any(|profile| &profile.id == selected)
        }) {
            self.selected_profile = self
                .profiles
                .profiles
                .first()
                .map(|profile| profile.id.clone());
        }
        let mut changed = false;
        let panel_width = ui.available_width();
        let wide = panel_width >= 960.0;
        let selector_width = if wide { 248.0 } else { panel_width };
        let render = |ui: &mut egui::Ui| {
            let mut create_profile = false;
            let mut delete_profile = false;
            let mut requested_profile = None;
            let frame = components::panel().fill(PANEL);
            components::column_panel(ui, frame, selector_width, |ui| {
                ui.label(RichText::new("Profiles").strong().color(Color32::WHITE));
                ui.add_space(8.0);
                if ui
                    .add(components::primary_button("+ New profile"))
                    .clicked()
                {
                    create_profile = true;
                }
                ui.add_space(8.0);
                for profile in &self.profiles.profiles {
                    if ui
                        .add_sized(
                            egui::vec2(ui.available_width(), 36.0),
                            components::tab(
                                self.selected_profile.as_deref() == Some(&profile.id),
                                &profile.name,
                            )
                            .wrap_mode(egui::TextWrapMode::Truncate),
                        )
                        .on_hover_text(&profile.name)
                        .clicked()
                    {
                        requested_profile = Some(profile.id.clone());
                    }
                }
                ui.add_space(8.0);
                if ui
                    .add_enabled(
                        self.selected_profile.is_some(),
                        components::destructive_button("Delete profile"),
                    )
                    .clicked()
                {
                    delete_profile = true;
                }
            });

            if create_profile {
                let id = format!(
                    "native-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |time| time.as_nanos())
                );
                self.profiles
                    .profiles
                    .push(crate::profiles::EnvironmentProfile {
                        id: id.clone(),
                        name: "New profile".into(),
                        ..Default::default()
                    });
                self.selected_profile = Some(id);
                changed = true;
            } else if delete_profile {
                if let Some(selected) = self.selected_profile.clone() {
                    self.profiles
                        .profiles
                        .retain(|profile| profile.id != selected);
                    self.profiles.assignments.retain(|_, id| id != &selected);
                    self.selected_profile = self.profiles.profiles.first().map(|p| p.id.clone());
                    changed = true;
                }
            } else if let Some(selected) = requested_profile {
                self.selected_profile = Some(selected);
            }

            ui.add_space(if wide { 8.0 } else { 12.0 });
            components::column_panel(ui, components::panel(), ui.available_width(), |ui| {
                let selected_id = self.selected_profile.clone().unwrap_or_default();
                if let Some(profile) = self
                    .profiles
                    .profiles
                    .iter_mut()
                    .find(|profile| profile.id == selected_id)
                {
                    ui.label(
                        RichText::new("Profile settings")
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.add_space(8.0);
                    changed |= components::profile_editor(ui, profile);
                } else {
                    ui.label(
                        RichText::new("Create a profile to configure per-game settings.")
                            .color(MUTED),
                    );
                }
            });
        };
        if wide {
            ui.horizontal_top(render);
        } else {
            ui.vertical(render);
        }
        if changed {
            self.persist_profiles();
        }
    }

    fn launch_dialog(&mut self, context: &egui::Context) {
        let Some(request) = self.launch_conflict.clone() else {
            return;
        };
        components::dialog(context, "Steam clients are both running")
            .collapsible(false)
            .resizable(false)
            .show(context, |ui| {
                ui.label("Native Steam and Flatpak Steam share one Steam folder. Running both can prevent the game from starting correctly.");
                ui.add_space(8.0);
                ui.label(format!("Close Flatpak Steam and start {}?", request.title));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.launch_conflict = None;
                    }
                    if ui.button("Close Flatpak Steam and launch").clicked() {
                        self.close_flatpak_steam_and_launch(request.clone(), context);
                    }
                });
            });
    }

    pub fn set_desktop_links(&mut self, links: crate::desktop_protocol::DesktopLinkSession) {
        self.desktop_links = Some(links);
    }

    fn poll_desktop_links(&mut self, context: &egui::Context) {
        let Some(links) = &self.desktop_links else {
            return;
        };
        while let Ok(slug) = links.receiver.try_recv() {
            if self.page != Page::GameDetail {
                self.game_detail.set_back_page(self.page);
            }
            self.game_detail.open(slug, context);
            self.page = Page::GameDetail;
        }
    }

    fn poll_home(&mut self, context: &egui::Context) {
        if self.home.is_none() {
            if let Ok(home) = self.home_rx.try_recv() {
                self.home = Some(home);
                context.request_repaint();
            } else {
                context.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
    }

    fn home_page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(16.0);
        if let Some(page) = components::dashboard_hero(ui) {
            self.page = page;
        }

        ui.add_space(18.0);
        if let Some(home) = &self.home {
            let (launcher_count, installed_count, available_games) = match &home.launchers {
                Ok(launchers) => {
                    let detected: Vec<_> = launchers
                        .iter()
                        .filter(|launcher| launcher.root.is_some())
                        .collect();
                    let installed = detected
                        .iter()
                        .map(|launcher| launcher.games.iter().filter(|game| game.installed).count())
                        .sum::<usize>();
                    let available = detected
                        .iter()
                        .map(|launcher| launcher.games.len())
                        .sum::<usize>();
                    (
                        detected.len().to_string(),
                        installed.to_string(),
                        available.to_string(),
                    )
                }
                Err(_) => ("–".into(), "–".into(), "–".into()),
            };
            let installed_label = format!("installed · of {available_games}");
            let games_total = home
                .catalog
                .as_ref()
                .map(|catalog| catalog.total.to_string())
                .unwrap_or_else(|_| "–".into());
            components::dashboard_metrics(
                ui,
                &[
                    (&launcher_count, "launchers detected"),
                    (&installed_count, &installed_label),
                    (
                        &self.profiles.profiles.len().to_string(),
                        "environment profiles",
                    ),
                    (&games_total, "games in PenguinDB"),
                ],
            );
            if let Err(error) = &home.launchers {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("Could not scan launchers: {error}"))
                        .size(11.0)
                        .color(Color32::LIGHT_RED),
                );
            }
        } else {
            components::dashboard_metrics(
                ui,
                &[
                    ("…", "launchers detected"),
                    ("…", "installed games"),
                    (
                        &self.profiles.profiles.len().to_string(),
                        "environment profiles",
                    ),
                    ("…", "games in PenguinDB"),
                ],
            );
            components::loading_message(ui, "Reading your library and catalogue…");
        }

        ui.add_space(24.0);
        components::page_header(ui, "Discover", "Popular games from the community.", |ui| {
            if ui.button("View catalogue").clicked() {
                self.page = Page::Games;
            }
        });
        ui.add_space(10.0);
        self.catalogue(ui);
        ui.add_space(24.0);
        ui.heading(
            RichText::new("Your workspace")
                .size(20.0)
                .strong()
                .color(Color32::WHITE),
        );
        ui.add_space(10.0);
        if let Some(page) = components::dashboard_shortcuts(ui) {
            self.page = page;
        }
    }

    fn catalogue(&mut self, ui: &mut egui::Ui) {
        let mut open_slug = None;
        match self
            .home
            .as_ref()
            .and_then(|home| home.catalog.as_ref().ok())
        {
            Some(catalog) if !catalog.games.is_empty() => {
                components::card_grid(
                    ui,
                    &catalog.games,
                    200.0,
                    280.0,
                    |game| egui::IdSalt::new(("home-catalogue-card", &game.slug)),
                    |ui, game, card_width| {
                        let response = GameCard {
                            title: &game.title,
                            cover: game.cover.as_deref(),
                            rating: game.rating.as_deref(),
                            report_count: game.report_count,
                            kind: None,
                        }
                        .show(
                            ui,
                            &mut self.cover_art,
                            egui::IdSalt::new(("home-catalogue-card", &game.slug)),
                            card_width,
                        );
                        if response.clicked() {
                            open_slug = Some(game.slug.clone());
                        }
                    },
                );
                if let Some(slug) = open_slug.take() {
                    self.game_detail.open(slug, ui.ctx());
                    self.game_detail.set_back_page(Page::Home);
                    self.page = Page::GameDetail;
                }
            }
            Some(_) => {
                ui.label(RichText::new("The catalogue is empty.").color(MUTED));
            }
            None if self.home.is_some() => {
                let error = self
                    .home
                    .as_ref()
                    .and_then(|home| home.catalog.as_ref().err())
                    .map(String::as_str)
                    .unwrap_or("Unable to load games.");
                ui.label(RichText::new(error).color(Color32::LIGHT_RED));
            }
            None => {
                components::loading_message(ui, "Loading games…");
            }
        }
    }

    fn launchers_page(&mut self, ui: &mut egui::Ui) {
        let context = ui.ctx().clone();
        ui.add_space(16.0);
        components::page_header(
            ui,
            "Launchers",
            "Game libraries found on this computer.",
            |ui| {
                if ui
                    .add_enabled(
                        self.home
                            .as_ref()
                            .is_some_and(|home| home.launchers.is_ok()),
                        egui::Button::new("Auto-match games"),
                    )
                    .clicked()
                {
                    self.bulk_match.dialog_open = true;
                    self.refresh_bulk_preview();
                }
                if ui.button("Rescan").clicked() {
                    self.reload_home();
                }
            },
        );
        self.bulk_match_status(ui);
        self.clients.section(ui, &self.profiles.profiles);
        if let Some(title) = &self.launch_busy {
            components::loading_message(
                ui,
                format!("Closing Flatpak Steam before starting {title}…"),
            );
        }
        if let Some((title, result)) = &self.launch_notice {
            let (message, color) = match result {
                Ok(()) => (
                    format!("Starting {title}…"),
                    Color32::from_rgb(110, 231, 183),
                ),
                Err(error) => (
                    format!("Could not start {title}: {error}"),
                    Color32::LIGHT_RED,
                ),
            };
            ui.label(RichText::new(message).color(color));
        }
        if let Some(title) = &self.apply_busy {
            components::loading_message(ui, format!("Applying profile to {title}…"));
        }
        if let Some((title, result)) = &self.apply_notice {
            let (message, color) = match result {
                Ok(detail) => (
                    format!("Applied profile to {title}. {detail}"),
                    Color32::from_rgb(110, 231, 183),
                ),
                Err(error) => (
                    format!("Could not apply profile to {title}: {error}"),
                    Color32::LIGHT_RED,
                ),
            };
            ui.label(RichText::new(message).color(color));
        }
        if let Some(error) = &self.matching_error {
            ui.label(RichText::new(error).color(Color32::LIGHT_RED));
        }
        if let Some(result) = &self.install_notice {
            match result {
                Ok(message) => {
                    components::status_message(ui, message, components::StatusKind::Success);
                }
                Err(error) => {
                    components::status_message(ui, error, components::StatusKind::Error);
                }
            }
        }

        let launchers = match self.home.as_ref().map(|home| &home.launchers) {
            None => {
                ui.add_space(24.0);
                components::loading_message(ui, "Scanning launchers…");
                return;
            }
            Some(Err(error)) => {
                ui.add_space(16.0);
                ui.label(
                    RichText::new(format!("Could not scan launchers: {error}"))
                        .color(Color32::LIGHT_RED),
                );
                return;
            }
            Some(Ok(launchers)) => launchers,
        };
        if launchers.is_empty() {
            ui.add_space(24.0);
            ui.label(RichText::new("No launcher was detected.").color(MUTED));
            return;
        }

        let default_index = launchers
            .iter()
            .position(|launcher| launcher.root.is_some())
            .unwrap_or(0);
        if self
            .selected_launcher
            .is_none_or(|index| index >= launchers.len())
        {
            self.selected_launcher = Some(default_index);
        }
        ui.add_space(18.0);
        components::tab_group(ui, |ui| {
            for (index, launcher) in launchers.iter().enumerate() {
                let selected = self.selected_launcher == Some(index);
                let title = if launcher.root.is_some() {
                    launcher.name.clone()
                } else {
                    format!("{} · not found", launcher.name)
                };
                if ui.add(components::tab(selected, &title)).clicked() {
                    self.selected_launcher = Some(index);
                }
            }
        });

        let index = self.selected_launcher.unwrap_or(default_index);
        let Some(launcher) = launchers.get(index) else {
            return;
        };
        ui.add_space(16.0);
        Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&launcher.name).strong().color(Color32::WHITE));
                        ui.label(
                            RichText::new(launcher.root.as_deref().unwrap_or("Not found"))
                                .size(11.0)
                                .color(MUTED),
                        );
                    });
                    if launcher.flatpak {
                        ui.label(RichText::new("Flatpak").size(11.0).color(PURPLE));
                    }
                });
            });
        if let Some(error) = &launcher.error {
            ui.add_space(8.0);
            ui.label(RichText::new(error).size(12.0).color(Color32::LIGHT_RED));
        }

        ui.add_space(12.0);
        if components::library_filters(
            ui,
            &launcher.games,
            launcher.kind == "steam",
            &mut self.launcher_installed,
            &mut self.launcher_source,
            &mut self.launcher_query,
        )
        .inner
        {
            self.launcher_limit = 90;
        }
        let games = filtered_launcher_games(
            launcher,
            self.launcher_installed,
            self.launcher_source,
            &self.launcher_query,
        );
        ui.add_space(10.0);
        ui.label(
            RichText::new(format!("{} games", games.len()))
                .size(11.0)
                .color(MUTED),
        );
        let mut launch_request = None;
        let mut game_install_request = None;
        let mut profile_apply_request = None;
        let mut automatic_match_request = None;
        let mut cover_match_requests = Vec::new();
        let mut manual_match_request = None;
        let mut unlink_match_request = None;
        let mut open_matched_game: Option<(String, String, String, bool)> = None;
        let mut open_details: Option<(String, String, String, bool)> = None;
        let mut profiles_changed = false;
        if games.is_empty() {
            ui.add_space(12.0);
            ui.label(RichText::new("No games match this filter.").color(MUTED));
        } else {
            let visible_games: Vec<_> = games.iter().copied().take(self.launcher_limit).collect();
            cover_match_requests = cover_match_candidates(
                &visible_games,
                &launcher.kind,
                &self.cover_art,
                &self.match_results,
                &self.cover_matches,
            )
            .into_iter()
            .map(|game| {
                (
                    launcher.kind.clone(),
                    game.id.clone(),
                    game.title.clone(),
                    game.nonsteam,
                )
            })
            .collect();
            components::card_grid(
                ui,
                &visible_games,
                240.0,
                300.0,
                |game| egui::IdSalt::new(("launcher-card", &launcher.kind, &game.id)),
                |ui, game, card_width| {
                    let assignment_key = format!("{}:{}", launcher.kind, game.id);
                    let match_key = assignment_key.clone();
                    let mut assigned_profile =
                        self.profiles.assignments.get(&assignment_key).cloned();
                    let manual_links = self.manual_links.get(&launcher.kind, &game.id);
                    let manual_link = manual_links.and_then(|links| links.first());
                    let match_state = self.match_results.get(&match_key).cloned();
                    let cover_match = self.cover_matches.get(&match_key).cloned();
                    let can_apply = matches!(launcher.kind.as_str(), "steam" | "lutris" | "heroic")
                        || launcher.kind.starts_with(crate::custom::PREFIX);
                    let cover_state = cover_match.as_ref().map(|cover| &cover.state);
                    let game_title =
                        library_game_title(game, manual_link, match_state.as_ref(), cover_state);
                    let matched_cover = lookup_cover(match_state.as_ref(), cover_state);
                    let cover = self
                        .cover_art
                        .preferred_url(game.cover.as_deref(), matched_cover);
                    let needs_cover_fallback = self.cover_art.needs_fallback(game.cover.as_deref());
                    let loading_cover = needs_cover_fallback
                        && matches!(
                            cover_lookup_state(match_state.as_ref(), cover_state),
                            None | Some(MatchState::Loading)
                        );
                    let cover_error = if needs_cover_fallback {
                        match cover_lookup_state(match_state.as_ref(), cover_state) {
                            Some(MatchState::Error(error)) => Some(error.as_str()),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    let detail_slug =
                        library_detail_slug(manual_link, match_state.as_ref(), cover_state);
                    let card = components::LibraryCard {
                        title: &game_title,
                        game_id: &game.id,
                        cover,
                        loading_cover,
                        cover_error,
                        details_enabled: detail_slug.is_some(),
                    }
                    .show(ui, &mut self.cover_art, card_width, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if game.installed && launcher.kind != "bottles" {
                                let play = ui.add_enabled(
                                    self.launch_busy.is_none(),
                                    egui::Button::new("Play"),
                                );
                                if play.clicked() {
                                    launch_request = Some(LaunchRequest {
                                        launcher: launcher.kind.clone(),
                                        id: game.id.clone(),
                                        title: game_title.clone(),
                                        nonsteam: game.nonsteam,
                                    });
                                }
                            } else if let Some(target) =
                                crate::apply::library_install_target(&launcher.kind, game)
                            {
                                if ui
                                    .add_enabled(
                                        self.launch_busy.is_none(),
                                        egui::Button::new("Install"),
                                    )
                                    .on_hover_text(format!(
                                        "Open the {} installation dialog",
                                        target.label()
                                    ))
                                    .clicked()
                                {
                                    game_install_request = Some((target, game_title.clone()));
                                }
                            }
                            ui.label(
                                RichText::new(if game.installed {
                                    "Installed"
                                } else {
                                    "Available"
                                })
                                .size(10.0)
                                .color(if game.installed {
                                    Color32::from_rgb(110, 231, 183)
                                } else {
                                    MUTED
                                }),
                            );
                            if game.nonsteam {
                                ui.label(RichText::new("Non-Steam").size(10.0).color(PURPLE));
                            }
                            if game.title.trim().is_empty() && !needs_cover_fallback {
                                if let Some(MatchState::Error(error)) =
                                    cover_lookup_state(match_state.as_ref(), cover_state)
                                {
                                    ui.label(
                                        RichText::new(format!("Title: {error}"))
                                            .size(12.0)
                                            .color(Color32::LIGHT_RED),
                                    );
                                }
                            }
                            if game.playtime > 0 {
                                ui.label(
                                    RichText::new(format_playtime(game.playtime))
                                        .size(10.0)
                                        .color(MUTED),
                                );
                            }
                        });
                        ui.add_space(10.0);
                        ui.label(RichText::new("Environment profile").size(10.0).color(MUTED));
                        components::profile_picker(
                            ui,
                            egui::IdSalt::new(("profile-assignment", &assignment_key)),
                            &mut assigned_profile,
                            &self.profiles.profiles,
                            "No profile",
                        );
                        if assigned_profile
                            != self.profiles.assignments.get(&assignment_key).cloned()
                        {
                            match &assigned_profile {
                                Some(profile_id) => {
                                    self.profiles
                                        .assignments
                                        .insert(assignment_key.clone(), profile_id.clone());
                                }
                                None => {
                                    self.profiles.assignments.remove(&assignment_key);
                                }
                            }
                            profiles_changed = true;
                        }
                        let selected_profile = assigned_profile
                            .as_deref()
                            .and_then(|id| self.profiles.profile(id))
                            .cloned();
                        if let Some(profile) = selected_profile {
                            let button_text = if launcher.kind == "steam" {
                                "Apply (Steam closed)"
                            } else {
                                "Apply profile"
                            };
                            if ui
                                .add_enabled(
                                    can_apply && game.installed && self.apply_busy.is_none(),
                                    egui::Button::new(button_text),
                                )
                                .clicked()
                            {
                                profile_apply_request = Some((
                                    launcher.kind.clone(),
                                    game.id.clone(),
                                    game_title.clone(),
                                    profile,
                                ));
                            }
                        }
                        if !can_apply {
                            ui.label(
                                RichText::new("Profile apply unavailable")
                                    .size(10.0)
                                    .color(MUTED),
                            );
                        }
                        if launcher.kind != "bottles" {
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                match match_state.as_ref() {
                                    Some(MatchState::Loading) => {
                                        components::loading_message(
                                            ui,
                                            RichText::new("Matching…").size(11.0).color(MUTED),
                                        );
                                    }
                                    Some(MatchState::Ready(Some(matched))) => {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} reports",
                                                matched.report_count
                                            ))
                                            .size(11.0)
                                            .color(PURPLE),
                                        );
                                        if let Some(rating) = &matched.rating {
                                            rating_badge(ui, rating);
                                        }
                                        if ui.button("Reports").clicked() {
                                            open_matched_game = Some((
                                                matched.slug.clone(),
                                                launcher.kind.clone(),
                                                game.id.clone(),
                                                game.installed,
                                            ));
                                        }
                                    }
                                    Some(MatchState::Ready(None)) => {
                                        ui.label(
                                            RichText::new("No exact database match")
                                                .size(11.0)
                                                .color(MUTED),
                                        );
                                    }
                                    Some(MatchState::Error(error)) => {
                                        ui.label(
                                            RichText::new(format!("Match failed: {error}"))
                                                .size(11.0)
                                                .color(Color32::LIGHT_RED),
                                        );
                                    }
                                    None => {
                                        if let Some(link) = manual_link {
                                            ui.label(
                                                RichText::new(format!(
                                                    "Manual link: {}{}",
                                                    link.title,
                                                    manual_links
                                                        .map(|links| links.len().saturating_sub(1))
                                                        .filter(|count| *count > 0)
                                                        .map(|count| format!(" (+{count} more)"))
                                                        .unwrap_or_default()
                                                ))
                                                .size(11.0)
                                                .color(PURPLE),
                                            );
                                            if ui.button("Reports").clicked() {
                                                open_matched_game = Some((
                                                    link.slug.clone(),
                                                    launcher.kind.clone(),
                                                    game.id.clone(),
                                                    game.installed,
                                                ));
                                            }
                                        } else {
                                            ui.label(
                                                RichText::new("Not matched")
                                                    .size(11.0)
                                                    .color(MUTED),
                                            );
                                        }
                                    }
                                }
                                if ui
                                    .add_enabled(
                                        !matches!(match_state.as_ref(), Some(MatchState::Loading))
                                            && self.match_jobs.available() > 0,
                                        egui::Button::new("Match"),
                                    )
                                    .clicked()
                                {
                                    automatic_match_request = Some((
                                        launcher.kind.clone(),
                                        game.id.clone(),
                                        game_title.clone(),
                                        game.nonsteam,
                                    ));
                                }
                                if ui
                                    .add_enabled(
                                        !matches!(match_state.as_ref(), Some(MatchState::Loading)),
                                        egui::Button::new("Link manually"),
                                    )
                                    .clicked()
                                {
                                    manual_match_request = Some((
                                        launcher.kind.clone(),
                                        game.id.clone(),
                                        game_title.clone(),
                                        game.nonsteam,
                                    ));
                                }
                                if ui
                                    .add_enabled(
                                        manual_link.is_some()
                                            && !matches!(
                                                match_state.as_ref(),
                                                Some(MatchState::Loading)
                                            ),
                                        egui::Button::new("Unlink"),
                                    )
                                    .clicked()
                                {
                                    unlink_match_request = Some((
                                        launcher.kind.clone(),
                                        game.id.clone(),
                                        match_key.clone(),
                                    ));
                                }
                            });
                        }
                    });
                    if card.response.clicked() {
                        if let Some(slug) = detail_slug {
                            open_details = Some((
                                slug.to_string(),
                                launcher.kind.clone(),
                                game.id.clone(),
                                game.installed,
                            ));
                        }
                    }
                },
            );
            if games.len() > self.launcher_limit
                && ui
                    .button(format!("Show more ({})", games.len() - self.launcher_limit))
                    .clicked()
            {
                self.launcher_limit += 90;
            }
        }
        if profiles_changed {
            self.persist_profiles();
        }
        if let Some((launcher, id, key)) = unlink_match_request {
            self.match_jobs.invalidate(&key);
            self.cover_matches.remove(&key);
            self.manual_links.remove(&launcher, &id);
            self.match_results.remove(&key);
            self.save_manual_links();
        }
        if let Some((launcher, id, title, nonsteam)) = manual_match_request {
            self.open_match_dialog(launcher, id, title, nonsteam, &context);
        }
        if let Some((launcher, id, title, nonsteam)) = automatic_match_request {
            self.request_match(launcher, id, title, nonsteam, &context, false);
        }
        for (launcher, id, title, nonsteam) in cover_match_requests {
            let key = format!("{launcher}:{id}");
            if !self.match_results.contains_key(&key) && !self.cover_matches.contains_key(&key) {
                self.request_match(launcher, id, title, nonsteam, &context, true);
            }
        }
        if let Some(request) = launch_request {
            self.request_launch(request);
        }
        if let Some((target, title)) = game_install_request {
            self.request_game_install(&target, &title);
        }
        if let Some((kind, id, title, profile)) = profile_apply_request {
            self.request_profile_apply(kind, id, title, profile, &context);
        }
        if let Some((slug, launcher, id, installed)) = open_details {
            self.game_detail
                .open_from_launcher(slug, launcher, id, installed, &context);
            self.page = Page::GameDetail;
        } else if let Some((slug, launcher, id, installed)) = open_matched_game {
            self.game_detail
                .open_from_launcher(slug, launcher, id, installed, &context);
            self.game_detail.show_reports();
            self.page = Page::GameDetail;
        }
    }

    fn request_game_install(&mut self, target: &crate::apply::GameInstallTarget, title: &str) {
        self.install_notice = Some(crate::apply::install_game_native(target).map(|()| {
            format!(
                "Opened {} installation for {title}. Rescan the library after installation.",
                target.label()
            )
        }));
    }
}

impl eframe::App for NativeApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.video.shutdown();
    }
    fn raw_input_hook(&mut self, context: &egui::Context, input: &mut egui::RawInput) {
        preserve_zoom_wheel_speed(context, input);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let context = ui.ctx().clone();
        self.poll_home(&context);
        self.clients.poll();
        self.poll_desktop_links(&context);
        self.cover_art.poll(&context);
        self.settings.image_cache.poll(&mut self.cover_art);
        self.poll_launch();
        self.poll_profile_apply();
        self.poll_matches(&context);
        self.advance_bulk_matches(&context);
        if self.runners.poll() {
            self.settings.sync_runners_after_change(&context);
        }
        window_chrome::show(ui, &self.window_title, &self.logo);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BACKGROUND))
            .show(ui, |ui| {
                shell::workspace(ui, self.page, |ui, page| {
                    self.page = page;
                    match page {
                        Page::Home => self.home_page(ui),
                        Page::Games => games::page(self, ui),
                        Page::GameDetail => game_detail::page(self, ui),
                        Page::Launchers => self.launchers_page(ui),
                        Page::GameClients => {
                            let action = self.clients.catalogue_page(
                                ui,
                                &mut self.cover_art,
                                &self.profiles.profiles,
                                self.home.as_ref().map(|home| &home.launchers),
                            );
                            if let Some(action) = action {
                                self.client_catalogue_action(action, ui.ctx());
                            }
                        }
                        Page::CustomLaunchers => {
                            if custom_launchers::page(&mut self.custom_launchers, ui) {
                                self.reload_home();
                            }
                        }
                        Page::Install => {
                            components::content_column(ui, 1040.0, |ui| install::page(self, ui));
                        }
                        Page::Runners => runners::page(self, ui),
                        Page::PrefixNest => prefixnest::page(&mut self.prefixnest, ui),
                        Page::Environment => self.environment_page(ui),
                        Page::GamingTools => performance::page(self, ui),
                        Page::MySystem => system::page(self, ui),
                        Page::Settings => {
                            components::content_column(ui, 1040.0, |ui| settings::page(self, ui));
                        }
                    }
                });
            });
        if self.page != Page::GameDetail {
            self.game_detail.close_gallery(&mut self.video);
        }
        self.launch_dialog(&context);
        self.matching_dialog(&context);
        self.bulk_match_dialog(&context);
        self.clients.dialogs(&context, &self.profiles.profiles);
        if let Some(action) = self.game_suggestion.render(&context) {
            match action {
                game_suggestion::Action::Settings => self.page = Page::Settings,
                game_suggestion::Action::Link(launcher, id, game) => {
                    let key = format!("{launcher}:{id}");
                    self.match_jobs.invalidate(&key);
                    self.cover_matches.remove(&key);
                    self.manual_links.set(&launcher, &id, &game);
                    self.match_results
                        .insert(key, MatchState::Ready(Some(game)));
                    self.save_manual_links();
                }
            }
        }
        self.cover_art.load_visible(&context);
        let title = window_chrome::title(self.page, self.game_detail.title());
        if self.window_title != title {
            self.window_title = title;
            context.send_viewport_cmd(egui::ViewportCommand::Title(self.window_title.clone()));
            context.request_repaint();
        }
        window_chrome::resize_edges(&context);
        runners::migration_dialog(&mut self.runners, &context);
        if let Some(error) = self.runners.sharing_error.clone() {
            components::dialog(&context, "Runner sharing preferences")
                .collapsible(false)
                .resizable(false)
                .show(&context, |ui| {
                    ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                    if ui.button("Dismiss").clicked() {
                        self.runners.sharing_error = None;
                    }
                });
        }
    }
}

fn paint_page_icon(painter: &egui::Painter, rect: egui::Rect, page: Page, color: Color32) {
    let stroke = Stroke::new(1.7, color);
    let center = rect.center();
    let left = rect.left();
    let right = rect.right();
    let top = rect.top();
    let bottom = rect.bottom();
    match page {
        Page::Home => {
            painter.line_segment([center, egui::pos2(left + 1.0, top + 8.0)], stroke);
            painter.line_segment([center, egui::pos2(right - 1.0, top + 8.0)], stroke);
            painter.rect_stroke(
                egui::Rect::from_min_max(
                    egui::pos2(left + 4.0, top + 8.0),
                    egui::pos2(right - 4.0, bottom - 1.0),
                ),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        Page::Games | Page::GameDetail => {
            painter.rect_stroke(
                rect.shrink(2.0),
                CornerRadius::same(6),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    egui::pos2(left + 5.0, center.y),
                    egui::pos2(left + 12.0, center.y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(left + 8.5, center.y - 3.5),
                    egui::pos2(left + 8.5, center.y + 3.5),
                ],
                stroke,
            );
            painter.circle_filled(egui::pos2(right - 6.0, center.y - 2.0), 1.4, color);
            painter.circle_filled(egui::pos2(right - 9.0, center.y + 2.0), 1.4, color);
        }
        Page::GameClients => {
            painter.rect_stroke(
                rect.shrink(2.0),
                CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    egui::pos2(left + 3.0, top + 7.0),
                    egui::pos2(right - 3.0, top + 7.0),
                ],
                stroke,
            );
            painter.circle_filled(egui::pos2(left + 5.0, top + 4.5), 0.7, color);
            painter.circle_filled(egui::pos2(left + 8.0, top + 4.5), 0.7, color);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(center.x - 2.5, top + 10.0),
                    egui::pos2(center.x - 2.5, bottom - 4.0),
                    egui::pos2(center.x + 3.5, (top + 10.0 + bottom - 4.0) / 2.0),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Page::Launchers => {
            painter.circle_stroke(center, 7.0, stroke);
            for (start, end) in [
                (
                    egui::pos2(center.x, top + 1.0),
                    egui::pos2(center.x, top + 5.0),
                ),
                (
                    egui::pos2(center.x, bottom - 5.0),
                    egui::pos2(center.x, bottom - 1.0),
                ),
                (
                    egui::pos2(left + 1.0, center.y),
                    egui::pos2(left + 5.0, center.y),
                ),
                (
                    egui::pos2(right - 5.0, center.y),
                    egui::pos2(right - 1.0, center.y),
                ),
            ] {
                painter.line_segment([start, end], stroke);
            }
        }
        Page::CustomLaunchers => {
            painter.rect_stroke(
                egui::Rect::from_min_max(
                    egui::pos2(left + 2.0, top + 6.0),
                    egui::pos2(right - 2.0, bottom - 2.0),
                ),
                CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    egui::pos2(left + 7.0, top + 6.0),
                    egui::pos2(left + 7.0, top + 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(right - 7.0, top + 6.0),
                    egui::pos2(right - 7.0, top + 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(left + 7.0, top + 2.0),
                    egui::pos2(right - 7.0, top + 2.0),
                ],
                stroke,
            );
        }
        Page::Install => {
            painter.line_segment(
                [
                    egui::pos2(center.x, top + 1.0),
                    egui::pos2(center.x, bottom - 5.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(center.x - 4.0, center.y + 1.0),
                    egui::pos2(center.x, bottom - 5.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(center.x + 4.0, center.y + 1.0),
                    egui::pos2(center.x, bottom - 5.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(left + 3.0, bottom - 2.0),
                    egui::pos2(right - 3.0, bottom - 2.0),
                ],
                stroke,
            );
        }
        Page::Runners => {
            painter.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(left + 4.0, top + 2.0),
                    egui::pos2(right - 2.0, center.y),
                    egui::pos2(left + 4.0, bottom - 2.0),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Page::PrefixNest => {
            painter.circle_stroke(center, 7.0, stroke);
            painter.circle_stroke(center, 4.0, stroke);
            painter.circle_filled(center, 1.2, color);
        }
        Page::Environment => {
            for (index, fraction) in [0.28, 0.72, 0.45].into_iter().enumerate() {
                let y = top + (index as f32 + 0.5) * rect.height() / 3.0;
                let x = left + fraction * rect.width();
                painter.line_segment(
                    [egui::pos2(left + 2.0, y), egui::pos2(right - 2.0, y)],
                    stroke,
                );
                painter.circle_filled(egui::pos2(x, y), 2.2, SIDEBAR);
                painter.circle_stroke(egui::pos2(x, y), 2.2, stroke);
            }
        }
        Page::GamingTools | Page::Settings => {
            painter.circle_stroke(center, 6.5, stroke);
            painter.circle_filled(center, 2.0, color);
            for angle in [
                0.0_f32,
                std::f32::consts::FRAC_PI_2,
                std::f32::consts::PI,
                3.0 * std::f32::consts::FRAC_PI_2,
            ] {
                let direction = egui::vec2(angle.cos(), angle.sin());
                painter.line_segment([center + direction * 8.0, center + direction * 9.0], stroke);
            }
        }
        Page::MySystem => {
            painter.rect_stroke(
                egui::Rect::from_min_max(
                    egui::pos2(left + 1.0, top + 2.0),
                    egui::pos2(right - 1.0, bottom - 5.0),
                ),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    egui::pos2(center.x, bottom - 5.0),
                    egui::pos2(center.x, bottom - 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(left + 5.0, bottom - 1.0),
                    egui::pos2(right - 5.0, bottom - 1.0),
                ],
                stroke,
            );
        }
    }
}

fn preserve_zoom_wheel_speed(context: &egui::Context, input: &mut egui::RawInput) {
    let (zoom_modifier, line_speed) = context.options(|options| {
        (
            options.input_options.zoom_modifier,
            options.input_options.line_scroll_speed,
        )
    });
    for event in &mut input.events {
        if let egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta,
            modifiers,
            ..
        } = event
        {
            if modifiers.matches_any(zoom_modifier) {
                // Faster navigation scrolling must not also accelerate Ctrl/Cmd-wheel zoom.
                *delta *= egui::InputOptions::default().line_scroll_speed / line_speed;
            }
        }
    }
}

struct ButtonCursor;

impl egui::plugin::Plugin for ButtonCursor {
    fn debug_name(&self) -> &'static str {
        "Button hover cursor"
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        let context = ui.ctx();
        // Custom click-only controls, including egui's dialog X, bypass Button styling.
        if context.output(|output| output.cursor_icon != egui::CursorIcon::Default) {
            return;
        }
        let hovered = context.interaction_snapshot(|snapshot| snapshot.hovered.clone());
        if hovered
            .into_iter()
            .filter_map(|id| context.read_response(id))
            .any(|response| response.sense == egui::Sense::click() && response.hovered())
        {
            context.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
}

fn configure_style(context: &egui::Context) {
    context.add_plugin(ButtonCursor);
    components::configure_fonts(context);
    context.options_mut(|options| options.input_options.line_scroll_speed = 80.0);
    let mut visuals = egui::Visuals::dark();
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
    visuals.override_text_color = Some(TEXT);
    visuals.widgets.noninteractive.bg_fill = BACKGROUND;
    visuals.widgets.noninteractive.weak_bg_fill = PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.inactive.weak_bg_fill = SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.bg_fill = ACCENT_SURFACE;
    visuals.widgets.hovered.weak_bg_fill = ACCENT_SURFACE;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, PURPLE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.bg_fill = ACCENT_SURFACE;
    visuals.widgets.active.weak_bg_fill = ACCENT_SURFACE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, PURPLE);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    visuals.window_fill = PANEL;
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.window_corner_radius = CornerRadius::same(16);
    visuals.panel_fill = BACKGROUND;
    visuals.hyperlink_color = PURPLE;
    visuals.extreme_bg_color = BACKGROUND;
    visuals.selection.bg_fill = ACCENT_SURFACE;
    visuals.selection.stroke = Stroke::new(1.0, TEXT);
    context.set_visuals(visuals);
    context.style_mut_of(egui::Theme::Dark, |style| {
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.extra_text_line_spacing = 2.0;
        style.spacing.button_padding = egui::vec2(14.0, 9.0);
        style.spacing.interact_size.y = 40.0;
        style.spacing.window_margin = Margin::same(22);
        for (text_style, size) in [
            (egui::TextStyle::Heading, 30.0),
            (egui::TextStyle::Body, 14.0),
            (egui::TextStyle::Button, 13.0),
            (egui::TextStyle::Small, 11.0),
        ] {
            style
                .text_styles
                .insert(text_style, egui::FontId::proportional(size));
        }
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, egui::FontId::monospace(13.0));
    });
}

fn load_logo(context: &egui::Context) -> egui::TextureHandle {
    let image = image::load_from_memory(include_bytes!("../icons/icon.png"))
        .expect("the bundled application icon must be a valid image")
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    context.load_texture("penguindb-logo", image, egui::TextureOptions::LINEAR)
}

fn load_in_background() -> Receiver<HomeSnapshot> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map(|runtime| runtime.block_on(load_home()));

        let home = match result {
            Ok(home) => home,
            Err(error) => HomeSnapshot {
                launchers: Err(error.to_string()),
                catalog: Err(error.to_string()),
            },
        };
        let _ = sender.send(home);
    });
    receiver
}

async fn load_home() -> HomeSnapshot {
    let (launchers, catalog) = tokio::join!(scan_launchers(), fetch_catalog());
    HomeSnapshot { launchers, catalog }
}

async fn scan_launchers() -> Result<Vec<crate::launchers::LauncherInfo>, String> {
    tokio::task::spawn_blocking(crate::launchers::scan_all)
        .await
        .map_err(|error| error.to_string())
}

fn format_playtime(minutes: u32) -> String {
    if minutes >= 60 {
        format!("{} h", (minutes as f32 / 60.0 * 10.0).round() / 10.0)
    } else {
        format!("{minutes} min")
    }
}

async fn fetch_catalog() -> Result<CatalogResponse, String> {
    crate::api::request(
        reqwest::Method::GET,
        API_BASE.to_owned(),
        "/games?page=1&perPage=6&sort=popular".to_owned(),
        None,
        None,
    )
    .await
    .and_then(|value| {
        serde_json::from_value(value)
            .map_err(|error| format!("Invalid game catalogue response: {error}"))
    })
}

async fn apply_profile(
    kind: &str,
    id: &str,
    profile: &crate::profiles::EnvironmentProfile,
) -> Result<String, String> {
    let setup = crate::profiles::ProfileStore::setup(profile, id)?;
    if setup.env.is_empty() && setup.wrappers.is_empty() && setup.args.is_empty() {
        return Err("This profile has no settings to apply".into());
    }
    match kind {
        "steam" => {
            let current = crate::apply::read_setup(kind.to_string(), id.to_string()).await?;
            let options = steam_options(current.raw.as_deref().unwrap_or_default(), &setup);
            crate::apply::apply_steam(
                vec![crate::apply::SteamChange {
                    appid: id.to_string(),
                    options: Some(options),
                    tool: None,
                }],
                false,
                true,
            )
            .await
            .map_err(|error| match error.as_str() {
                "steam_running" => "Close Steam before applying this profile, then retry.".into(),
                "steam_closed_required" => {
                    "Close Steam manually before applying this profile.".into()
                }
                _ => error,
            })
            .map(|_| "Close and reopen Steam to use the new options.".into())
        }
        "lutris" => crate::apply::apply_lutris(setup)
            .await
            .map(|path| format!("Updated {path}")),
        "heroic" => crate::apply::apply_heroic(setup)
            .await
            .map(|path| format!("Updated {path}")),
        _ if kind.starts_with(crate::custom::PREFIX) => {
            crate::custom::apply_setup(kind, id, &setup)?;
            Ok("Custom launcher configuration updated.".into())
        }
        _ => Err("Profile application is not supported for this launcher".into()),
    }
}

fn steam_options(current: &str, setup: &crate::apply::Setup) -> String {
    let tokens = shell_tokens(current);
    let command_index = tokens.iter().position(|token| token == "%command%");
    let prefix_end = command_index.unwrap_or(tokens.len());
    let mut environment: Vec<(String, String)> = Vec::new();
    let mut prefix = Vec::new();
    let mut past_environment = false;
    for token in &tokens[..prefix_end] {
        if !past_environment {
            if let Some((key, value)) = token
                .split_once('=')
                .filter(|(key, _)| profile_key_valid(key))
            {
                if let Some(existing) = environment.iter_mut().find(|(old, _)| old == key) {
                    existing.1 = value.to_string();
                } else {
                    environment.push((key.to_string(), value.to_string()));
                }
                continue;
            }
        }
        past_environment = true;
        prefix.push(token.clone());
    }
    for (key, value) in &setup.env {
        environment.retain(|(old, _)| old != key);
        environment.push((key.clone(), value.clone()));
    }

    let wrappers: Vec<_> = setup
        .wrappers
        .iter()
        .filter(|wrapper| !contains_tokens(&prefix, &shell_tokens(wrapper.trim())))
        .map(|wrapper| wrapper.trim())
        .filter(|wrapper| !wrapper.is_empty())
        .collect();
    let mut before_command: Vec<String> = environment
        .iter()
        .map(|(key, value)| format!("{key}={}", shell_quote(value)))
        .collect();
    before_command.extend(prefix.iter().map(|token| shell_quote(token)));
    before_command.extend(wrappers.iter().map(|wrapper| wrapper.to_string()));

    let mut arguments: Vec<String> = command_index
        .map(|index| {
            tokens[index + 1..]
                .iter()
                .map(|token| shell_quote(token))
                .collect()
        })
        .unwrap_or_default();
    let existing_argument_tokens: Vec<_> = arguments
        .iter()
        .flat_map(|argument| shell_tokens(argument))
        .collect();
    let added_argument_tokens = shell_tokens(setup.args.trim());
    if !setup.args.trim().is_empty()
        && !contains_tokens(&existing_argument_tokens, &added_argument_tokens)
    {
        arguments.push(setup.args.trim().to_string());
    }

    before_command.push("%command%".into());
    before_command.extend(arguments);
    before_command.join(" ")
}

fn contains_tokens(tokens: &[String], target: &[String]) -> bool {
    !target.is_empty() && tokens.windows(target.len()).any(|window| window == target)
}

fn shell_tokens(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let (mut current, mut quote, mut has_token) = (String::new(), None, false);
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(delimiter) = quote {
            if c == delimiter {
                quote = None;
            } else if c == '\\' && delimiter == '"' {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            } else {
                current.push(c);
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
            has_token = true;
        } else if c.is_whitespace() {
            if !current.is_empty() || has_token {
                tokens.push(std::mem::take(&mut current));
                has_token = false;
            }
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() || has_token {
        tokens.push(current);
    }
    tokens
}

fn profile_key_valid(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn shell_quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_./:,=+@%-".contains(c))
    {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

fn filtered_launcher_games<'a>(
    launcher: &'a crate::launchers::LauncherInfo,
    installed: bool,
    source: components::SteamFilter,
    query: &str,
) -> Vec<&'a crate::launchers::LibraryGame> {
    let query = query.trim().to_lowercase();
    launcher
        .games
        .iter()
        .filter(|game| game.installed == installed)
        .filter(|game| launcher.kind != "steam" || source.includes(game.nonsteam))
        .filter(|game| {
            query.is_empty()
                || game.title.to_lowercase().contains(&query)
                || game.id.to_lowercase().contains(&query)
        })
        .collect()
}

fn cover_match_candidates<'a>(
    games: &[&'a crate::launchers::LibraryGame],
    launcher: &str,
    covers: &cover_art::CoverArt,
    matches: &HashMap<String, MatchState>,
    cover_matches: &HashMap<String, CoverMatch>,
) -> Vec<&'a crate::launchers::LibraryGame> {
    let loading = cover_matches
        .values()
        .filter(|cover| matches!(cover.state, MatchState::Loading))
        .count();
    let mut seen = std::collections::HashSet::new();
    games
        .iter()
        .copied()
        .filter(|game| {
            covers.needs_fallback(game.cover.as_deref())
                || (launcher == "steam" && !game.nonsteam && game.title.trim().is_empty())
        })
        .filter(|game| {
            let key = format!("{launcher}:{}", game.id);
            !matches.contains_key(&key) && !cover_matches.contains_key(&key) && seen.insert(key)
        })
        .take(4_usize.saturating_sub(loading))
        .collect()
}

fn finish_cover_lookup(
    covers: &mut HashMap<String, CoverMatch>,
    key: &str,
    request: u64,
    result: Result<Option<crate::matching::MatchedGame>, String>,
) {
    if let Some(cover) = covers.get_mut(key).filter(|cover| cover.request == request) {
        cover.state = match result {
            Ok(game) => MatchState::Ready(game),
            Err(error) => MatchState::Error(error),
        };
    }
}

fn library_detail_slug<'a>(
    link: Option<&'a crate::matching::ManualLink>,
    matched: Option<&'a MatchState>,
    cover: Option<&'a MatchState>,
) -> Option<&'a str> {
    link.map(|link| link.slug.as_str()).or_else(|| {
        [matched, cover].into_iter().find_map(|state| match state {
            Some(MatchState::Ready(Some(game))) => Some(game.slug.as_str()),
            _ => None,
        })
    })
}

fn lookup_cover<'a>(
    manual: Option<&'a MatchState>,
    automatic: Option<&'a MatchState>,
) -> Option<&'a str> {
    match cover_lookup_state(manual, automatic) {
        Some(MatchState::Ready(Some(game))) => game.cover.as_deref(),
        _ => None,
    }
}

fn cover_lookup_state<'a>(
    manual: Option<&'a MatchState>,
    automatic: Option<&'a MatchState>,
) -> Option<&'a MatchState> {
    if matches!(manual, Some(MatchState::Ready(_) | MatchState::Loading)) {
        manual
    } else {
        automatic.or(manual)
    }
}

#[cfg(test)]
#[path = "../tests/unit/native_ui_profile_tests.rs"]
mod profile_tests;

#[cfg(test)]
#[path = "../tests/unit/native_ui_launcher_filters.rs"]
mod launcher_filter_tests;

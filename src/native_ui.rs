use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

mod cover_art;
mod custom_launchers;
mod game_detail;
mod games;
mod install;
mod performance;
mod report;
mod runners;
mod settings;
mod system;

const API_BASE: &str = "https://penguindb.jangalek.dev";
const BACKGROUND: Color32 = Color32::from_rgb(7, 10, 18);
const PANEL: Color32 = Color32::from_rgb(17, 24, 39);
const SURFACE: Color32 = Color32::from_rgb(20, 28, 44);
const BORDER: Color32 = Color32::from_rgb(38, 48, 65);
const SIDEBAR: Color32 = Color32::from_rgb(12, 16, 27);
const PURPLE: Color32 = Color32::from_rgb(139, 92, 246);
const MUTED: Color32 = Color32::from_rgb(156, 163, 175);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Games,
    GameDetail,
    Launchers,
    Install,
    CustomLaunchers,
    Runners,
    Environment,
    GamingTools,
    MySystem,
    Settings,
}

impl Page {
    const ALL: [(Self, &'static str); 10] = [
        (Self::Home, "Home"),
        (Self::Games, "Games"),
        (Self::Launchers, "Launchers"),
        (Self::CustomLaunchers, "Custom launchers"),
        (Self::Install, "Install"),
        (Self::Runners, "Runners"),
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
    Automatic(String, Result<Option<crate::matching::MatchedGame>, String>),
    Search(String, Result<Vec<crate::matching::MatchedGame>, String>),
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
}

pub struct NativeApp {
    page: Page,
    home: Option<HomeSnapshot>,
    home_rx: Receiver<HomeSnapshot>,
    selected_launcher: Option<usize>,
    launcher_installed: bool,
    launcher_query: String,
    launcher_limit: usize,
    launch_tx: mpsc::Sender<(String, Result<(), String>)>,
    launch_rx: Receiver<(String, Result<(), String>)>,
    launch_conflict: Option<LaunchRequest>,
    launch_busy: Option<String>,
    launch_notice: Option<(String, Result<(), String>)>,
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
    match_tx: Sender<MatchTask>,
    match_rx: Receiver<MatchTask>,
    match_dialog: Option<MatchDialog>,
    cover_art: cover_art::CoverArt,
    games: games::State,
    game_detail: game_detail::State,
    install: install::State,
    custom_launchers: custom_launchers::State,
    performance_tools: performance::State,
    runners: runners::State,
    settings: settings::State,
    system_info: system::State,
}

#[derive(Clone)]
enum MatchState {
    Loading,
    Ready(Option<crate::matching::MatchedGame>),
    Error(String),
}

impl NativeApp {
    pub fn new(context: &eframe::CreationContext<'_>) -> Self {
        configure_style(&context.egui_ctx);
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
        let mut app = Self {
            page: Page::Home,
            home: None,
            home_rx: load_in_background(),
            selected_launcher: None,
            launcher_installed: true,
            launcher_query: String::new(),
            launcher_limit: 90,
            launch_tx,
            launch_rx,
            launch_conflict: None,
            launch_busy: None,
            launch_notice: None,
            profiles,
            selected_profile: None,
            profile_error,
            apply_tx,
            apply_rx,
            apply_busy: None,
            apply_notice: None,
            manual_links,
            matching_error,
            match_results: HashMap::new(),
            match_tx,
            match_rx,
            match_dialog: None,
            cover_art: cover_art::CoverArt::default(),
            games: games::State::default(),
            game_detail: game_detail::State::default(),
            install: install::State::default(),
            custom_launchers: custom_launchers::State::default(),
            performance_tools: performance::State::default(),
            runners: runners::State::default(),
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
    ) {
        let key = format!("{launcher}:{id}");
        if matches!(self.match_results.get(&key), Some(MatchState::Loading)) {
            return;
        }
        self.match_results.insert(key.clone(), MatchState::Loading);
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
            let _ = sender.send(MatchTask::Automatic(key, result));
            context.request_repaint();
        });
    }

    fn open_match_dialog(&mut self, launcher: String, id: String, title: String) {
        let key = format!("{launcher}:{id}");
        let query = self
            .manual_links
            .get(&launcher, &id)
            .and_then(|links| links.first())
            .map(|link| link.title.clone())
            .filter(|query| !query.is_empty())
            .unwrap_or_else(|| title.clone());
        self.match_dialog = Some(MatchDialog {
            key,
            launcher,
            id,
            title,
            query,
            results: Vec::new(),
            searching: false,
            error: None,
        });
    }

    fn start_match_search(&mut self, key: String, query: String, context: &egui::Context) {
        let sender = self.match_tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(crate::matching::search_games(&query, 10)));
            let _ = sender.send(MatchTask::Search(key, result));
            context.request_repaint();
        });
    }

    fn poll_matches(&mut self) {
        while let Ok(task) = self.match_rx.try_recv() {
            match task {
                MatchTask::Automatic(key, result) => {
                    self.match_results.insert(
                        key,
                        match result {
                            Ok(game) => MatchState::Ready(game),
                            Err(error) => MatchState::Error(error),
                        },
                    );
                }
                MatchTask::Search(key, result) => {
                    if let Some(dialog) = self.match_dialog.as_mut().filter(|d| d.key == key) {
                        dialog.searching = false;
                        match result {
                            Ok(games) => {
                                dialog.results = games;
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
        let can_unlink = self
            .manual_links
            .get(&dialog.launcher, &dialog.id)
            .is_some();
        egui::Window::new("Link a PenguinDB game")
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
                        ui.horizontal(|ui| {
                            ui.label(&link.title);
                            if ui.small_button("Remove").clicked() {
                                removed_link = Some(link.slug.clone());
                            }
                        });
                    }
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut dialog.query)
                            .hint_text("Search PenguinDB games…")
                            .desired_width(330.0),
                    );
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
                    ui.label(RichText::new("Searching…").color(MUTED));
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
                        RichText::new("No results yet. Search for a game to link it.").color(MUTED),
                    );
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
            return;
        }
        if let Some((game, add)) = selected_game {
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
            self.manual_links
                .remove_one(&dialog.launcher, &dialog.id, &slug);
            self.match_results.remove(&dialog.key);
            self.save_manual_links();
            return;
        }
        if unlink {
            self.manual_links.remove(&dialog.launcher, &dialog.id);
            self.match_results.remove(&dialog.key);
            self.save_manual_links();
            return;
        }
        if let Some((key, query)) = search_query {
            dialog.searching = true;
            dialog.error = None;
            self.match_dialog = Some(dialog);
            self.start_match_search(key, query, context);
        } else {
            self.match_dialog = Some(dialog);
        }
    }

    fn environment_page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(16.0);
        ui.heading(
            RichText::new("Environment profiles")
                .size(28.0)
                .strong()
                .color(Color32::WHITE),
        );
        ui.label(
            RichText::new(
                "Create reusable environment variables, wrapper commands and launch arguments.",
            )
            .size(13.0)
            .color(MUTED),
        );
        ui.add_space(14.0);
        if let Some(error) = &self.profile_error {
            ui.label(RichText::new(error).color(Color32::LIGHT_RED));
            ui.add_space(8.0);
        }

        let mut changed = false;
        ui.horizontal(|ui| {
            if ui.button("New profile").clicked() {
                let id = format!(
                    "native-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |time| time.as_nanos())
                );
                let profile = crate::profiles::EnvironmentProfile {
                    id: id.clone(),
                    name: "New profile".into(),
                    ..Default::default()
                };
                self.profiles.profiles.push(profile);
                self.selected_profile = Some(id);
                changed = true;
            }
            if let Some(selected) = self.selected_profile.as_deref() {
                if ui.button("Delete profile").clicked() {
                    self.profiles
                        .profiles
                        .retain(|profile| profile.id != selected);
                    self.profiles.assignments.retain(|_, id| id != selected);
                    self.selected_profile = self.profiles.profiles.first().map(|p| p.id.clone());
                    changed = true;
                }
            }
        });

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
        if self.profiles.profiles.is_empty() {
            ui.add_space(10.0);
            ui.label(
                RichText::new("No profiles yet. Create one to assign it to games.").color(MUTED),
            );
        } else {
            let selected_name = self
                .profiles
                .profile(self.selected_profile.as_deref().unwrap_or_default())
                .map_or("Select a profile", |profile| profile.name.as_str())
                .to_string();
            egui::ComboBox::from_id_salt("native-profile-editor")
                .selected_text(selected_name)
                .show_ui(ui, |ui| {
                    for profile in &self.profiles.profiles {
                        ui.selectable_value(
                            &mut self.selected_profile,
                            Some(profile.id.clone()),
                            &profile.name,
                        );
                    }
                });
            ui.add_space(8.0);
            let selected_id = self.selected_profile.clone().unwrap_or_default();
            if let Some(profile) = self
                .profiles
                .profiles
                .iter_mut()
                .find(|profile| profile.id == selected_id)
            {
                ui.label(RichText::new("Profile name").size(12.0).color(MUTED));
                changed |= ui.text_edit_singleline(&mut profile.name).changed();
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Environment · one KEY=VALUE per line")
                        .size(12.0)
                        .color(MUTED),
                );
                changed |= ui
                    .add(
                        egui::TextEdit::multiline(&mut profile.environment)
                            .desired_rows(5)
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Wrapper commands · one per line")
                        .size(12.0)
                        .color(MUTED),
                );
                changed |= ui
                    .add(
                        egui::TextEdit::multiline(&mut profile.wrappers)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Extra launch arguments")
                        .size(12.0)
                        .color(MUTED),
                );
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut profile.arguments)
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
            }
        }
        if changed {
            self.persist_profiles();
        }
    }

    fn launch_dialog(&mut self, context: &egui::Context) {
        let Some(request) = self.launch_conflict.clone() else {
            return;
        };
        egui::Window::new("Steam clients are both running")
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

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        Frame::new()
            .fill(SIDEBAR)
            .stroke(Stroke::new(1.0, BORDER))
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.set_min_height(ui.max_rect().height());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    Frame::new()
                        .fill(Color32::from_rgb(61, 43, 96))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(6.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("P").size(22.0).strong().color(Color32::WHITE));
                        });
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("PenguinDB")
                                .strong()
                                .size(17.0)
                                .color(Color32::WHITE),
                        );
                        ui.label(RichText::new("Desktop companion").size(11.0).color(MUTED));
                    });
                });
                ui.add_space(30.0);
                ui.label(RichText::new("MENU").size(10.0).strong().color(MUTED));
                ui.add_space(8.0);

                for (page, label) in Page::ALL {
                    let active = self.page == page;
                    let button =
                        egui::Button::new(RichText::new(label).size(14.0).color(if active {
                            Color32::WHITE
                        } else {
                            MUTED
                        }))
                        .fill(if active {
                            Color32::from_rgba_unmultiplied(139, 92, 246, 40)
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(11));
                    if ui.add_sized([ui.available_width(), 40.0], button).clicked() {
                        self.page = page;
                    }
                    ui.add_space(3.0);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        RichText::new("NATIVE LINUX CLIENT")
                            .size(10.0)
                            .strong()
                            .color(MUTED),
                    );
                });
            });
    }

    fn home_page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(16.0);
        let wide_hero = ui.available_width() >= 760.0;
        Frame::new()
            .fill(Color32::from_rgb(35, 25, 59))
            .stroke(Stroke::new(1.0, Color32::from_rgb(55, 42, 78)))
            .corner_radius(CornerRadius::same(24))
            .inner_margin(Margin::same(28))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if wide_hero {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_min_width(ui.available_width() - 220.0);
                            ui.label(
                                RichText::new("PENGUINDB DESKTOP")
                                    .size(11.0)
                                    .strong()
                                    .color(Color32::from_rgb(196, 181, 253)),
                            );
                            ui.add_space(9.0);
                            ui.heading(
                                RichText::new("Linux gaming, set up right")
                                    .size(30.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("Pick settings that worked for other players, configure your launchers, manage runners and share your results.")
                                    .size(14.0)
                                    .color(Color32::from_rgb(209, 213, 219)),
                            );
                        });
                        ui.add_space(16.0);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("QUICK ACCESS")
                                    .size(10.0)
                                    .strong()
                                    .color(Color32::from_rgb(196, 181, 253)),
                            );
                            ui.add_space(8.0);
                            if ui
                                .add_sized(
                                    [ui.available_width(), 40.0],
                                    egui::Button::new(
                                        RichText::new("Open my library").strong(),
                                    ),
                                )
                                .clicked()
                            {
                                self.page = Page::Launchers;
                            }
                            if ui
                                .add_sized(
                                    [ui.available_width(), 40.0],
                                    egui::Button::new("Browse the catalogue"),
                                )
                                .clicked()
                            {
                                self.page = Page::Games;
                            }
                        });
                    });
                } else {
                    ui.label(
                        RichText::new("PENGUINDB DESKTOP")
                            .size(11.0)
                            .strong()
                            .color(Color32::from_rgb(196, 181, 253)),
                    );
                    ui.add_space(9.0);
                    ui.heading(
                        RichText::new("Linux gaming, set up right")
                            .size(30.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Pick settings that worked for other players, configure your launchers, manage runners and share your results.")
                            .size(14.0)
                            .color(Color32::from_rgb(209, 213, 219)),
                    );
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new("Open my library").strong()).clicked() {
                            self.page = Page::Launchers;
                        }
                        if ui.button("Browse the catalogue").clicked() {
                            self.page = Page::Games;
                        }
                    });
                }
            });

        ui.add_space(22.0);
        if let Some(home) = &self.home {
            let (launcher_count, installed_count) = match &home.launchers {
                Ok(launchers) => {
                    let detected: Vec<_> = launchers
                        .iter()
                        .filter(|launcher| launcher.root.is_some())
                        .collect();
                    let installed = detected
                        .iter()
                        .map(|launcher| launcher.games.iter().filter(|game| game.installed).count())
                        .sum::<usize>();
                    (detected.len().to_string(), installed.to_string())
                }
                Err(_) => ("–".into(), "–".into()),
            };
            let games_total = home
                .catalog
                .as_ref()
                .map(|catalog| catalog.total.to_string())
                .unwrap_or_else(|_| "–".into());
            ui.columns(4, |columns| {
                stat_card(&mut columns[0], &launcher_count, "launchers detected");
                stat_card(&mut columns[1], &installed_count, "installed games");
                stat_card(
                    &mut columns[2],
                    &self.profiles.profiles.len().to_string(),
                    "native profiles",
                );
                stat_card(&mut columns[3], &games_total, "games in PenguinDB");
            });
            if let Err(error) = &home.launchers {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("Could not scan launchers: {error}"))
                        .size(11.0)
                        .color(Color32::LIGHT_RED),
                );
            }
        } else {
            ui.columns(4, |columns| {
                stat_card(&mut columns[0], "…", "launchers detected");
                stat_card(&mut columns[1], "…", "installed games");
                stat_card(
                    &mut columns[2],
                    &self.profiles.profiles.len().to_string(),
                    "native profiles",
                );
                stat_card(&mut columns[3], "…", "games in PenguinDB");
            });
        }

        ui.add_space(24.0);
        ui.heading(
            RichText::new("Get started")
                .size(18.0)
                .strong()
                .color(Color32::WHITE),
        );
        ui.add_space(10.0);
        let shortcuts = [
            (
                "Launchers",
                "Apply a profile to a game, inspect its setup and start it.",
                Page::Launchers,
            ),
            (
                "Runners",
                "Install GE-Proton, DXVK and VKD3D-Proton.",
                Page::Runners,
            ),
            (
                "Environment",
                "Build environment profiles and toggle performance features.",
                Page::Environment,
            ),
            (
                "Compatibility reports",
                "Read community reports and share your own.",
                Page::Games,
            ),
        ];
        let width = ui.available_width();
        let columns = if width >= 900.0 {
            4
        } else if width >= 520.0 {
            2
        } else {
            1
        };
        let gap = ui.spacing().item_spacing.x;
        let card_width = (width - gap * (columns - 1) as f32) / columns as f32;
        for row in shortcuts.chunks(columns) {
            ui.horizontal(|ui| {
                for (title, description, page) in row {
                    let button = egui::Button::new(format!("{title}\n{description}"))
                        .wrap()
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(CornerRadius::same(12));
                    if ui.add_sized([card_width, 84.0], button).clicked() {
                        self.page = *page;
                    }
                }
            });
            ui.add_space(8.0);
        }

        ui.add_space(24.0);
        ui.heading(
            RichText::new("Most reported games")
                .size(18.0)
                .strong()
                .color(Color32::WHITE),
        );
        ui.add_space(10.0);
        self.catalogue(ui);
    }

    fn catalogue(&mut self, ui: &mut egui::Ui) {
        let cover_urls: Vec<String> = self
            .home
            .as_ref()
            .and_then(|home| home.catalog.as_ref().ok())
            .map(|catalog| {
                catalog
                    .games
                    .iter()
                    .filter_map(|game| game.cover.clone())
                    .collect()
            })
            .unwrap_or_default();
        self.cover_art.request_many(ui.ctx(), cover_urls);
        let mut open_slug = None;
        match self
            .home
            .as_ref()
            .and_then(|home| home.catalog.as_ref().ok())
        {
            Some(catalog) if !catalog.games.is_empty() => {
                let width = ui.available_width();
                let columns = if width >= 850.0 {
                    3
                } else if width >= 560.0 {
                    2
                } else {
                    1
                };
                let gap = ui.spacing().item_spacing.x;
                let card_width = (width - gap * (columns - 1) as f32) / columns as f32;
                let content_width = card_width - 24.0;

                for row in catalog.games.chunks(columns) {
                    ui.horizontal(|ui| {
                        for game in row {
                            let card = Frame::new()
                                .fill(SURFACE)
                                .stroke(Stroke::new(1.0, BORDER))
                                .corner_radius(CornerRadius::same(12))
                                .inner_margin(Margin::same(12))
                                .show(ui, |ui| {
                                    ui.set_min_width(content_width);
                                    ui.set_max_width(content_width);
                                    ui.set_min_height(92.0);
                                    ui.horizontal(|ui| {
                                        self.cover_art.show(
                                            ui,
                                            game.cover.as_deref(),
                                            egui::vec2(66.0, 86.0),
                                        );
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(&game.title)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            );
                                            ui.add_space(4.0);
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
                                            ui.add_space(6.0);
                                            if ui.small_button("View details").clicked() {
                                                open_slug = Some(game.slug.clone());
                                            }
                                        });
                                    });
                                });
                            let response = ui.interact(
                                card.response.rect,
                                ui.make_persistent_id(("home-catalogue", &game.slug)),
                                egui::Sense::click(),
                            );
                            if response.clicked() {
                                open_slug = Some(game.slug.clone());
                            }
                            response.on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                    });
                    ui.add_space(8.0);
                }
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
                ui.label(RichText::new("Loading games…").color(MUTED));
            }
        }
    }

    fn launchers_page(&mut self, ui: &mut egui::Ui) {
        let context = ui.ctx().clone();
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.heading(
                    RichText::new("Launchers")
                        .size(28.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new("Game libraries found on this computer.")
                        .size(13.0)
                        .color(MUTED),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Rescan").clicked() {
                    self.reload_home();
                }
            });
        });
        if let Some(title) = &self.launch_busy {
            ui.label(
                RichText::new(format!("Closing Flatpak Steam before starting {title}…"))
                    .color(MUTED),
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
            ui.label(RichText::new(format!("Applying profile to {title}…")).color(MUTED));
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

        let launchers = match self.home.as_ref().map(|home| &home.launchers) {
            None => {
                ui.add_space(24.0);
                ui.label(RichText::new("Scanning launchers…").color(MUTED));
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
        ui.horizontal_wrapped(|ui| {
            for (index, launcher) in launchers.iter().enumerate() {
                let selected = self.selected_launcher == Some(index);
                let title = if launcher.root.is_some() {
                    launcher.name.clone()
                } else {
                    format!("{} · not found", launcher.name)
                };
                let button = egui::Button::new(RichText::new(title).color(if selected {
                    Color32::WHITE
                } else {
                    MUTED
                }))
                .fill(if selected {
                    Color32::from_rgba_unmultiplied(139, 92, 246, 40)
                } else {
                    PANEL
                })
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(10));
                if ui.add(button).clicked() {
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

        let installed_count = launcher.games.iter().filter(|game| game.installed).count();
        let other_count = launcher.games.len().saturating_sub(installed_count);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.selectable_value(
                &mut self.launcher_installed,
                true,
                format!("Installed · {installed_count}"),
            );
            ui.selectable_value(
                &mut self.launcher_installed,
                false,
                format!("Not installed · {other_count}"),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.launcher_query)
                    .hint_text("Search games…")
                    .desired_width(220.0),
            );
        });

        let query = self.launcher_query.trim().to_lowercase();
        let games: Vec<_> = launcher
            .games
            .iter()
            .filter(|game| game.installed == self.launcher_installed)
            .filter(|game| {
                query.is_empty()
                    || game.title.to_lowercase().contains(&query)
                    || game.id.to_lowercase().contains(&query)
            })
            .collect();
        let available_profiles: Vec<_> = self
            .profiles
            .profiles
            .iter()
            .map(|profile| (profile.id.clone(), profile.name.clone()))
            .collect();
        ui.add_space(10.0);
        ui.label(
            RichText::new(format!("{} games", games.len()))
                .size(11.0)
                .color(MUTED),
        );
        let mut launch_request = None;
        let mut profile_apply_request = None;
        let mut automatic_match_request = None;
        let mut manual_match_request = None;
        let mut unlink_match_request = None;
        let mut open_matched_game: Option<(String, String, String, bool)> = None;
        let mut profiles_changed = false;
        if games.is_empty() {
            ui.add_space(12.0);
            ui.label(RichText::new("No games match this filter.").color(MUTED));
        } else {
            for game in games.iter().take(self.launcher_limit) {
                let assignment_key = format!("{}:{}", launcher.kind, game.id);
                let match_key = assignment_key.clone();
                let mut assigned_profile = self.profiles.assignments.get(&assignment_key).cloned();
                let manual_links = self.manual_links.get(&launcher.kind, &game.id);
                let manual_link = manual_links.and_then(|links| links.first());
                let match_state = self.match_results.get(&match_key).cloned();
                let can_apply = matches!(launcher.kind.as_str(), "steam" | "lutris" | "heroic")
                    || launcher.kind.starts_with(crate::custom::PREFIX);
                let game_title = if game.title.is_empty() {
                    game.id.clone()
                } else {
                    game.title.clone()
                };
                Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(13))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                let title = if game.title.is_empty() {
                                    &game.id
                                } else {
                                    &game.title
                                };
                                ui.label(RichText::new(title).strong().color(Color32::WHITE));
                                ui.label(RichText::new(&game.id).size(11.0).color(MUTED));
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if game.installed && launcher.kind != "bottles" {
                                        let play = ui.add_enabled(
                                            self.launch_busy.is_none(),
                                            egui::Button::new("Play"),
                                        );
                                        if play.clicked() {
                                            launch_request = Some(LaunchRequest {
                                                launcher: launcher.kind.clone(),
                                                id: game.id.clone(),
                                                title: if game.title.is_empty() {
                                                    game.id.clone()
                                                } else {
                                                    game.title.clone()
                                                },
                                                nonsteam: game.nonsteam,
                                            });
                                        }
                                    }
                                    if game.nonsteam {
                                        ui.label(
                                            RichText::new("Non-Steam").size(11.0).color(PURPLE),
                                        );
                                    }
                                    if game.playtime > 0 {
                                        ui.label(
                                            RichText::new(format_playtime(game.playtime))
                                                .size(11.0)
                                                .color(MUTED),
                                        );
                                    }
                                },
                            );
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_salt(("profile-assignment", &assignment_key))
                                .selected_text(
                                    assigned_profile
                                        .as_ref()
                                        .and_then(|id| {
                                            available_profiles
                                                .iter()
                                                .find(|(profile_id, _)| profile_id == id)
                                                .map(|(_, name)| name.as_str())
                                        })
                                        .unwrap_or("No profile"),
                                )
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut assigned_profile, None, "No profile");
                                    for (id, name) in &available_profiles {
                                        ui.selectable_value(
                                            &mut assigned_profile,
                                            Some(id.clone()),
                                            name,
                                        );
                                    }
                                });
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
                        });
                        if launcher.kind != "bottles" {
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                match match_state.as_ref() {
                                    Some(MatchState::Loading) => {
                                        ui.label(
                                            RichText::new("Matching…").size(11.0).color(MUTED),
                                        );
                                    }
                                    Some(MatchState::Ready(Some(matched))) => {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {} reports{}",
                                                matched.title,
                                                matched.report_count,
                                                matched
                                                    .rating
                                                    .as_deref()
                                                    .map(|rating| format!(" · {rating}"))
                                                    .unwrap_or_default()
                                            ))
                                            .size(11.0)
                                            .color(PURPLE),
                                        );
                                        if ui.small_button("Reports").clicked() {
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
                                            if ui.small_button("Reports").clicked() {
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
                                        !matches!(match_state.as_ref(), Some(MatchState::Loading)),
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
                ui.add_space(5.0);
            }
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
            self.manual_links.remove(&launcher, &id);
            self.match_results.remove(&key);
            self.save_manual_links();
        }
        if let Some((launcher, id, title)) = manual_match_request {
            self.open_match_dialog(launcher, id, title);
        }
        if let Some((launcher, id, title, nonsteam)) = automatic_match_request {
            self.request_match(launcher, id, title, nonsteam, &context);
        }
        if let Some(request) = launch_request {
            self.request_launch(request);
        }
        if let Some((kind, id, title, profile)) = profile_apply_request {
            self.request_profile_apply(kind, id, title, profile, &context);
        }
        if let Some((slug, launcher, id, installed)) = open_matched_game {
            self.game_detail
                .open_from_launcher(slug, launcher, id, installed, &context);
            self.page = Page::GameDetail;
        }
    }
}

impl eframe::App for NativeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let context = ui.ctx().clone();
        self.poll_home(&context);
        self.cover_art.poll(&context);
        self.poll_launch();
        self.poll_profile_apply();
        self.poll_matches();
        if self.runners.poll() {
            self.settings.sync_runners_after_change(&context);
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BACKGROUND))
            .show(ui, |ui| {
                let area = ui.available_size();
                ui.allocate_ui_with_layout(
                    area,
                    egui::Layout::left_to_right(egui::Align::Min),
                    |ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(232.0, ui.available_height()),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| self.sidebar(ui),
                        );
                        ui.add_space(16.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), ui.available_height()),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                egui::ScrollArea::vertical().show(ui, |ui| {
                                    Frame::new()
                                        .fill(BACKGROUND)
                                        .inner_margin(Margin {
                                            left: 28,
                                            right: 28,
                                            top: 16,
                                            bottom: 24,
                                        })
                                        .show(ui, |ui| match self.page {
                                            Page::Home => self.home_page(ui),
                                            Page::Games => games::page(self, ui),
                                            Page::GameDetail => game_detail::page(self, ui),
                                            Page::Launchers => self.launchers_page(ui),
                                            Page::CustomLaunchers => {
                                                if custom_launchers::page(
                                                    &mut self.custom_launchers,
                                                    ui,
                                                ) {
                                                    self.reload_home();
                                                }
                                            }
                                            Page::Install => install::page(self, ui),
                                            Page::Runners => runners::page(self, ui),
                                            Page::Environment => self.environment_page(ui),
                                            Page::GamingTools => performance::page(self, ui),
                                            Page::MySystem => system::page(self, ui),
                                            Page::Settings => settings::page(self, ui),
                                        });
                                });
                            },
                        );
                    },
                );
            });
        self.launch_dialog(&context);
        self.matching_dialog(&context);
        runners::migration_dialog(&mut self.runners, &context);
        if let Some(error) = self.runners.sharing_error.clone() {
            egui::Window::new("Runner sharing preferences")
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

fn configure_style(context: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.widgets.noninteractive.bg_fill = BACKGROUND;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.inactive.weak_bg_fill = SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(52, 39, 78);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(52, 39, 78);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(167, 139, 250));
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.bg_fill = PURPLE;
    visuals.widgets.active.weak_bg_fill = PURPLE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, Color32::from_rgb(196, 181, 253));
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    visuals.window_fill = PANEL;
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.panel_fill = BACKGROUND;
    visuals.hyperlink_color = Color32::from_rgb(167, 139, 250);
    visuals.extreme_bg_color = Color32::from_rgb(9, 13, 22);
    visuals.selection.bg_fill = PURPLE;
    context.set_visuals(visuals);
    context.style_mut_of(egui::Theme::Dark, |style| {
        style.spacing.item_spacing = egui::vec2(10.0, 5.0);
        style.spacing.button_padding = egui::vec2(12.0, 8.0);
        style.spacing.interact_size.y = 36.0;
        style.spacing.window_margin = Margin::same(18);
    });
}

fn stat_card(ui: &mut egui::Ui, value: &str, label: &str) {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.label(
                RichText::new(value)
                    .size(25.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.label(RichText::new(label).size(11.0).color(MUTED));
        });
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

#[cfg(test)]
mod profile_tests {
    use super::*;

    #[test]
    fn steam_profile_overrides_environment_and_preserves_existing_options() {
        let setup = crate::apply::Setup {
            id: "123".into(),
            env: vec![
                ("DXVK_HUD".into(), "fps,gpuload".into()),
                ("MODE".into(), "new".into()),
            ],
            wrappers: vec!["mangohud".into()],
            args: "-windowed".into(),
        };
        assert_eq!(
            steam_options("MODE=old gamemoderun %command% -old", &setup),
            "DXVK_HUD=fps,gpuload MODE=new gamemoderun mangohud %command% -old -windowed"
        );
    }

    #[test]
    fn steam_profile_quotes_values_and_does_not_duplicate_existing_entries() {
        let setup = crate::apply::Setup {
            id: "123".into(),
            env: vec![("CUSTOM".into(), "two words".into())],
            wrappers: vec!["gamemoderun".into()],
            args: "-safe".into(),
        };
        assert_eq!(
            steam_options("CUSTOM='two words' gamemoderun %command% -safe", &setup),
            "CUSTOM='two words' gamemoderun %command% -safe"
        );
    }
}

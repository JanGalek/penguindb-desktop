use super::{components, Color32, MUTED};
use crate::game_clients::{
    ClientGameBinding, ClientInstallation, ClientKind, ClientLaunch, ClientStore,
};
use crate::launchers::LauncherInfo;
use crate::profiles::EnvironmentProfile;
use eframe::egui;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum CatalogueAction {
    Game(String),
    SteamLibrary,
    RescanSteam,
}

enum Task {
    Catalogue(Result<Vec<ClientDefinition>, String>),
    ClientDetails(u64, Result<ClientDetails, String>),
    Discovered(Result<Vec<ClientInstallation>, String>),
    Games(
        String,
        Result<Vec<crate::game_clients::DetectedClientGame>, String>,
    ),
    Action(Result<String, String>),
    Installed(Result<ClientInstallation, String>),
}

struct Editor {
    installation: ClientInstallation,
    acknowledge_shared: bool,
}

#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientDefinition {
    code: String,
    label: String,
    #[serde(default)]
    legacy: bool,
    website_url: Option<String>,
    #[serde(default = "active_default")]
    active: bool,
    platform: Option<String>,
    #[serde(default)]
    description: String,
    cover_url: Option<String>,
    launch: Option<ClientLaunch>,
}

impl ClientDefinition {
    fn steam() -> Self {
        Self {
            code: "steam".into(),
            label: "Steam".into(),
            legacy: false,
            website_url: Some("https://store.steampowered.com/about/".into()),
            active: true,
            platform: Some("windows_linux_mac".into()),
            description: "Steam uses the existing detected library; no separate client registration is needed.".into(),
            cover_url: None,
            launch: None,
        }
    }

    fn card(
        &self,
        ui: &mut egui::Ui,
        covers: &mut super::cover_art::CoverArt,
        width: f32,
        installations: impl FnOnce(&mut egui::Ui),
    ) -> egui::Response {
        let id = ui.scope_id().with("client-card");
        let hovered = ui
            .ctx()
            .read_response(id)
            .is_some_and(|response| response.hovered());
        let card = egui::Frame::new()
            .fill(super::SURFACE)
            .stroke(egui::Stroke::new(
                1.0,
                if hovered {
                    super::PURPLE
                } else {
                    super::BORDER
                },
            ))
            .corner_radius(egui::CornerRadius::same(14))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    let content_width = (width - 2.0).max(1.0);
                    ui.set_width(content_width);
                    let summary = ui
                        .vertical(|ui| {
                            components::card_cover(
                                ui,
                                covers,
                                self.cover_url.as_deref(),
                                content_width,
                                (content_width - 22.0) * 9.0 / 16.0,
                                false,
                            );
                            components::card_body(ui, content_width, 120.0, |ui| {
                                ui.add_space(8.0);
                                ui.add_sized(
                                    egui::vec2(ui.available_width(), 24.0),
                                    egui::Label::new(
                                        egui::RichText::new(&self.label)
                                            .size(16.0)
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .truncate(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(self.platform_label())
                                            .small()
                                            .color(MUTED),
                                    )
                                    .truncate(),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    if self.legacy {
                                        ui.label(
                                            egui::RichText::new("Legacy client")
                                                .small()
                                                .color(MUTED),
                                        );
                                    }
                                    if !self.active {
                                        ui.label(
                                            egui::RichText::new("Retired client")
                                                .small()
                                                .color(MUTED),
                                        );
                                    }
                                });
                                ui.label(
                                    egui::RichText::new("View client")
                                        .small()
                                        .color(super::PURPLE),
                                );
                                ui.add_space(11.0);
                            });
                        })
                        .response;
                    installations(ui);
                    summary
                })
                .inner
            });
        ui.interact(card.inner.rect, id, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{}\n{}", self.label, self.description))
    }

    fn supports(&self, platform: &str) -> bool {
        self.platform
            .as_deref()
            .is_some_and(|value| value.split('_').any(|part| part == platform))
    }

    fn windows_installer_supported(&self) -> bool {
        self.code != "steam"
            && self.active
            && !self.legacy
            && (self.supports("windows")
                || self
                    .platform
                    .as_deref()
                    .is_none_or(|value| value == "unknown"))
    }

    fn platform_label(&self) -> String {
        let labels: Vec<_> = [("windows", "Windows"), ("linux", "Linux"), ("mac", "macOS")]
            .into_iter()
            .filter_map(|(code, label)| self.supports(code).then_some(label))
            .collect();
        if labels.is_empty() {
            "Native platforms unknown".into()
        } else {
            labels.join(" · ")
        }
    }
}

#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientDetails {
    client: ClientDefinition,
    total: usize,
    game_count: usize,
    page: usize,
    per_page: usize,
    games: Vec<ClientGame>,
}

#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientGame {
    title: String,
    slug: String,
    cover: Option<String>,
    product_id: Option<String>,
}

fn absolute_cover_url(url: &str) -> Result<String, String> {
    let url = reqwest::Url::parse(super::API_BASE)
        .and_then(|base| base.join(url))
        .map_err(|error| format!("Invalid cover URL: {error}"))?;
    if !matches!(url.scheme(), "https" | "http") {
        return Err("Cover URLs must use HTTP or HTTPS.".into());
    }
    Ok(url.into())
}

fn normalize_cover(url: &mut Option<String>) -> Result<(), String> {
    if let Some(source) = url {
        *source = absolute_cover_url(source)?;
    }
    Ok(())
}

fn active_default() -> bool {
    true
}

struct BindingEditor {
    binding: ClientGameBinding,
    original_key: Option<(String, String, String)>,
    fixed_game: bool,
    launch_reviewed: bool,
}

struct Installer {
    kind: ClientKind,
    client_code: Option<String>,
    name: String,
    installer: String,
    folder: String,
    runner_dir: String,
    proton: bool,
    profile_id: Option<String>,
    trusted: bool,
}

pub(super) struct State {
    store: Option<ClientStore>,
    load_error: Option<String>,
    notice: Option<Result<String, String>>,
    busy: bool,
    editor: Option<Editor>,
    binding_editor: Option<BindingEditor>,
    installer: Option<Installer>,
    remove: Option<String>,
    detected_games: std::collections::HashMap<String, Vec<crate::game_clients::DetectedClientGame>>,
    catalogue: Vec<ClientDefinition>,
    catalogue_started: bool,
    catalogue_busy: bool,
    catalogue_error: Option<String>,
    catalogue_search: String,
    catalogue_platform: String,
    selected_client: Option<String>,
    detail: Option<ClientDetails>,
    detail_page: usize,
    detail_request: u64,
    detail_busy: bool,
    detail_error: Option<String>,
    tx: Sender<Task>,
    rx: Receiver<Task>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        let (store, load_error) = match ClientStore::load() {
            Ok(store) => (Some(store), None),
            Err(error) => (None, Some(error)),
        };
        Self {
            store,
            load_error,
            notice: None,
            busy: false,
            editor: None,
            binding_editor: None,
            installer: None,
            remove: None,
            detected_games: std::collections::HashMap::new(),
            catalogue: Vec::new(),
            catalogue_started: false,
            catalogue_busy: false,
            catalogue_error: None,
            catalogue_search: String::new(),
            catalogue_platform: String::new(),
            selected_client: None,
            detail: None,
            detail_page: 1,
            detail_request: 0,
            detail_busy: false,
            detail_error: None,
            tx,
            rx,
        }
    }
}

fn new_id() -> String {
    let timestamp = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(duration) => duration.as_nanos().to_string(),
        Err(error) => format!("pre-{}", error.duration().as_nanos()),
    };
    format!("client-{}-{timestamp}", std::process::id())
}

fn blank_installation(kind: ClientKind) -> ClientInstallation {
    ClientInstallation {
        id: new_id(),
        kind,
        client_code: None,
        native: kind == ClientKind::Itch,
        steam_shortcut: None,
        name: kind.label().into(),
        prefix: String::new(),
        executable: String::new(),
        runner_dir: String::new(),
        proton: false,
        profile_id: None,
    }
}

fn official_url(kind: ClientKind) -> Option<&'static str> {
    match kind {
        ClientKind::BattleNet => Some("https://download.battle.net/"),
        ClientKind::EaApp | ClientKind::Origin => Some("https://www.ea.com/ea-app"),
        ClientKind::UbisoftConnect => Some("https://ubisoftconnect.com/"),
        ClientKind::EpicGames => Some("https://store.epicgames.com/download"),
        ClientKind::GogGalaxy => Some("https://www.gog.com/galaxy"),
        ClientKind::Itch => Some("https://itch.io/app"),
        ClientKind::Custom => None,
    }
}

impl State {
    pub(super) fn poll(&mut self) {
        while let Ok(task) = self.rx.try_recv() {
            if !matches!(&task, Task::Catalogue(_) | Task::ClientDetails(_, _)) {
                self.busy = false;
            }
            match task {
                Task::Catalogue(result) => {
                    self.catalogue_busy = false;
                    match result {
                        Ok(clients) => {
                            self.catalogue = clients;
                            self.catalogue_error = None;
                        }
                        Err(error) => self.catalogue_error = Some(error),
                    }
                }
                Task::ClientDetails(request, result) => {
                    if request == self.detail_request {
                        self.detail_busy = false;
                        match result {
                            Ok(detail) => {
                                self.detail = Some(detail);
                                self.detail_error = None;
                            }
                            Err(error) => self.detail_error = Some(error),
                        }
                    }
                }
                Task::Games(id, result) => match result {
                    Ok(games) => {
                        self.notice = Some(Ok(format!("Found {} manifest-backed games. Link them to PenguinDB manually; this does not verify ownership or enable Play.", games.len())));
                        self.detected_games.insert(id, games);
                    }
                    Err(error) => self.notice = Some(Err(error)),
                },
                Task::Action(result) => self.notice = Some(result),
                Task::Installed(result) => match result {
                    Ok(installation) => {
                        self.editor = Some(Editor {
                            installation,
                            acknowledge_shared: false,
                        });
                        self.installer = None;
                        self.notice = Some(Ok("Installer completed. Select the installed client executable and save its registration.".into()));
                    }
                    Err(error) => self.notice = Some(Err(error)),
                },
                Task::Discovered(result) => match result {
                    Ok(found) => {
                        if let Some(mut store) = self.store.clone() {
                            let mut added = 0;
                            for installation in found {
                                if !store.installations.iter().any(|known| {
                                    known.kind == installation.kind
                                        && known.prefix == installation.prefix
                                        && known.executable == installation.executable
                                        && known.steam_shortcut == installation.steam_shortcut
                                }) {
                                    store.installations.push(installation);
                                    added += 1;
                                }
                            }
                            if self.persist(store) {
                                self.notice = Some(Ok(format!("Imported {added} client installations. Existing registrations were preserved.")));
                            }
                        }
                    }
                    Err(error) => self.notice = Some(Err(error)),
                },
            }
        }
    }

    fn persist(&mut self, store: ClientStore) -> bool {
        match store.save() {
            Ok(()) => {
                self.store = Some(store);
                true
            }
            Err(error) => {
                self.notice = Some(Err(error));
                false
            }
        }
    }

    fn load_catalogue(&mut self, context: &egui::Context) {
        if self.catalogue_busy {
            return;
        }
        self.catalogue_started = true;
        self.catalogue_busy = true;
        self.catalogue_error = None;
        let tx = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::api::request(
                        reqwest::Method::GET,
                        super::API_BASE.into(),
                        "/clients".into(),
                        None,
                        None,
                    ))
                })
                .and_then(|value| {
                    let clients = value
                        .get("clients")
                        .ok_or("The client catalogue response is missing clients.")?;
                    serde_json::from_value::<Vec<ClientDefinition>>(clients.clone())
                        .map_err(|error| format!("Cannot read the client catalogue: {error}"))
                })
                .and_then(|mut clients| {
                    for client in &mut clients {
                        normalize_cover(&mut client.cover_url)?;
                        if let Some(launch) = &client.launch {
                            launch.validate()?;
                        }
                    }
                    Ok(clients)
                });
            let _ = tx.send(Task::Catalogue(result));
            context.request_repaint();
        });
    }

    fn load_client_details(&mut self, code: String, page: usize, context: &egui::Context) {
        self.selected_client = Some(code.clone());
        self.detail_page = page;
        self.detail_request += 1;
        let request = self.detail_request;
        self.detail = None;
        self.detail_error = None;
        self.detail_busy = true;
        let tx = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::api::request(
                        reqwest::Method::GET,
                        super::API_BASE.into(),
                        format!("/clients/{code}?page={page}"),
                        None,
                        None,
                    ))
                })
                .and_then(|value| {
                    serde_json::from_value::<ClientDetails>(value)
                        .map_err(|error| format!("Cannot read the client detail: {error}"))
                })
                .and_then(|mut detail| {
                    if detail.client.code != code
                        || detail.page != page
                        || detail.per_page != 40
                        || detail.games.len() > detail.per_page
                        || detail.total < detail.games.len()
                    {
                        return Err(
                            "The client detail response has invalid pagination or client identity."
                                .into(),
                        );
                    }
                    normalize_cover(&mut detail.client.cover_url)?;
                    if let Some(launch) = &detail.client.launch {
                        launch.validate()?;
                    }
                    for game in &mut detail.games {
                        normalize_cover(&mut game.cover)?;
                    }
                    Ok(detail)
                });
            let _ = tx.send(Task::ClientDetails(request, result));
            context.request_repaint();
        });
    }

    fn register_catalogue_client(&mut self, client: &ClientDefinition) {
        let kind = ClientKind::parse(&client.code).unwrap_or(ClientKind::Custom);
        let mut installation = blank_installation(kind);
        installation.client_code = (kind == ClientKind::Custom).then(|| client.code.clone());
        installation.name = client.label.clone();
        installation.native = client.supports("linux");
        self.notice = None;
        self.editor = Some(Editor {
            installation,
            acknowledge_shared: false,
        });
    }

    fn install_catalogue_client(&mut self, client: &ClientDefinition) {
        let kind = ClientKind::parse(&client.code).unwrap_or(ClientKind::Custom);
        self.open_installer(kind);
        if let Some(installer) = &mut self.installer {
            installer.client_code = (kind == ClientKind::Custom).then(|| client.code.clone());
            installer.name = client.label.clone();
        }
    }

    pub(super) fn catalogue_page(
        &mut self,
        ui: &mut egui::Ui,
        covers: &mut super::cover_art::CoverArt,
        profiles: &[EnvironmentProfile],
        launchers: Option<&Result<Vec<LauncherInfo>, String>>,
    ) -> Option<CatalogueAction> {
        let context = ui.ctx().clone();
        if !self.catalogue_started {
            self.load_catalogue(&context);
        }
        components::page_header(
            ui,
            "Game clients",
            "Browse clients, their native platforms and connected games.",
            |ui| {
                if ui
                    .add_enabled(
                        !self.catalogue_busy && !self.detail_busy,
                        egui::Button::new("Refresh"),
                    )
                    .clicked()
                {
                    self.load_catalogue(&context);
                    if let Some(code) = self.selected_client.clone() {
                        self.load_client_details(code, self.detail_page, &context);
                    }
                }
            },
        );
        if self.catalogue_busy {
            components::loading_message(ui, "Loading client catalogue…");
        }
        if let Some(error) = &self.catalogue_error {
            components::status_message(ui, error, components::StatusKind::Error);
        }
        if let Some(code) = self.selected_client.clone() {
            if ui.button("Back to client catalogue").clicked() {
                self.selected_client = None;
                self.detail_request += 1;
                self.detail_busy = false;
                self.detail = None;
                return None;
            }
            return self.catalogue_detail(ui, covers, profiles, &code, launchers);
        }
        self.management_panel(ui, profiles, false);
        ui.add_space(24.0);
        ui.heading("Client catalogue");
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.catalogue_search)
                    .hint_text("Search clients")
                    .desired_width(240.0),
            );
            egui::ComboBox::from_id_salt("client-catalogue-platform")
                .selected_text(match self.catalogue_platform.as_str() {
                    "windows" => "Windows",
                    "linux" => "Linux",
                    "mac" => "macOS",
                    _ => "All platforms",
                })
                .show_ui(ui, |ui| {
                    for (code, label) in [
                        ("", "All platforms"),
                        ("windows", "Windows"),
                        ("linux", "Linux"),
                        ("mac", "macOS"),
                    ] {
                        ui.selectable_value(&mut self.catalogue_platform, code.into(), label);
                    }
                });
        });
        let query = self.catalogue_search.trim().to_lowercase();
        let store = self.store.clone();
        let mut catalogue = self.catalogue.clone();
        if !catalogue.iter().any(|client| client.code == "steam")
            && launchers
                .and_then(|result| result.as_ref().ok())
                .is_some_and(|launchers| {
                    launchers
                        .iter()
                        .any(|launcher| launcher.kind == "steam" && launcher.root.is_some())
                })
        {
            catalogue.push(ClientDefinition::steam());
        }
        if let Some(store) = &store {
            for installation in &store.installations {
                let code = installation.catalogue_code();
                if !catalogue.iter().any(|client| client.code == code) {
                    catalogue.push(ClientDefinition {
                        code: code.into(),
                        label: installation.name.clone(),
                        legacy: installation.kind == ClientKind::Origin,
                        website_url: None,
                        active: true,
                        platform: None,
                        description:
                            "Locally registered client. Catalogue information is unavailable."
                                .into(),
                        cover_url: None,
                        launch: None,
                    });
                }
            }
        }
        let clients: Vec<_> = catalogue
            .iter()
            .filter(|client| {
                (query.is_empty() || client.label.to_lowercase().contains(&query))
                    && (self.catalogue_platform.is_empty()
                        || client.supports(&self.catalogue_platform))
            })
            .cloned()
            .collect();
        if clients.is_empty() && !self.catalogue_busy && self.catalogue_error.is_none() {
            ui.label("No matching clients.");
        }
        ui.add_space(12.0);
        let mut action = None;
        components::card_grid(
            ui,
            &clients,
            240.0,
            340.0,
            |client| egui::IdSalt::new(&client.code),
            |ui, client, width| {
                let response = client.card(ui, covers, width, |ui| {
                    if client.code == "steam" {
                        components::card_body(ui, (width - 2.0).max(1.0), 0.0, |ui| {
                            action = self.steam_controls(ui, launchers);
                            ui.add_space(11.0);
                        });
                        return;
                    }
                    let Some(store) = &store else { return };
                    let installations: Vec<_> = store
                        .installations
                        .iter()
                        .filter(|installation| installation.catalogue_code() == client.code)
                        .collect();
                    if installations.is_empty() {
                        return;
                    }
                    components::card_body(ui, (width - 2.0).max(1.0), 0.0, |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} registered installation(s)",
                                installations.len()
                            ))
                            .small()
                            .color(MUTED),
                        );
                        for installation in installations {
                            self.installation_controls(ui, installation, store, profiles);
                        }
                        ui.add_space(11.0);
                    });
                });
                if response.clicked() {
                    self.load_client_details(client.code.clone(), 1, &context);
                }
            },
        );
        action
    }

    fn catalogue_detail(
        &mut self,
        ui: &mut egui::Ui,
        covers: &mut super::cover_art::CoverArt,
        profiles: &[EnvironmentProfile],
        code: &str,
        launchers: Option<&Result<Vec<LauncherInfo>, String>>,
    ) -> Option<CatalogueAction> {
        let context = ui.ctx().clone();
        let client = self
            .catalogue
            .iter()
            .find(|client| client.code == code)
            .cloned()
            .or_else(|| self.detail.as_ref().map(|detail| detail.client.clone()))
            .or_else(|| (code == "steam").then(ClientDefinition::steam));
        let mut selected_game = None;
        if let Some(client) = client {
            let panel = components::panel();
            let width = (ui.available_width() - panel.total_margin().sum().x).max(1.0);
            panel.show(ui, |ui| {
                ui.set_width(width);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                let mut information = |ui: &mut egui::Ui| {
                    ui.heading(&client.label);
                    ui.label(egui::RichText::new(client.platform_label()).color(MUTED));
                    if client.legacy {
                        ui.label("Legacy client — use an existing installation or follow the publisher's migration guidance.");
                    }
                    if !client.active {
                        ui.label("This client is retired. Existing registrations remain available.");
                    }
                    ui.label(&client.description);
                    let runnable = client.supports("linux") || client.supports("windows")
                        || client.platform.as_deref().is_none_or(|value| value == "unknown");
                    ui.horizontal_wrapped(|ui| {
                        if let Some(url) = &client.website_url {
                            if ui.button("Official website").clicked() {
                                let result = if url.starts_with("https://") || url.starts_with("http://") {
                                    crate::system::open_url(url.clone())
                                } else { Err("The client website must use HTTP or HTTPS.".into()) };
                                if let Err(error) = result { self.notice = Some(Err(error)); }
                            }
                        }
                        if client.code != "steam" {
                            if ui.add_enabled(!self.busy && self.store.is_some() && client.active && runnable, egui::Button::new("Register existing client")).clicked() {
                                self.register_catalogue_client(&client);
                            }
                            if ui.add_enabled(!self.busy && self.store.is_some() && client.windows_installer_supported(), egui::Button::new("Install Windows client")).clicked() {
                                self.install_catalogue_client(&client);
                            }
                        }
                    });
                    ui.label(egui::RichText::new("Native client platforms are not game compatibility ratings. On Linux, Windows clients use Wine or Proton; macOS binaries cannot run.").small().color(MUTED));
                };
                if width >= 680.0 {
                    ui.horizontal_top(|ui| {
                        covers.show(ui, client.cover_url.as_deref(), egui::vec2(280.0, 157.5));
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            information(ui);
                        });
                    });
                } else {
                    let cover_width = width.min(320.0);
                    covers.show(ui, client.cover_url.as_deref(), egui::vec2(cover_width, cover_width * 9.0 / 16.0));
                    ui.add_space(8.0);
                    information(ui);
                }
            });
        }
        self.status(ui);
        if code == "steam" {
            ui.add_space(12.0);
            ui.heading("Your Steam installation");
            if let Some(action) = self.steam_controls(ui, launchers) {
                return Some(action);
            }
        }
        if let Some(error) = &self.load_error {
            components::status_message(ui, error, components::StatusKind::Error);
        }
        let installations: Vec<_> = self
            .store
            .as_ref()
            .map(|store| {
                store
                    .installations
                    .iter()
                    .filter(|installation| code != "steam" && installation.catalogue_code() == code)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if !installations.is_empty() {
            ui.add_space(12.0);
            ui.label(egui::RichText::new("Your installations").strong());
        }
        for installation in &installations {
            ui.push_id(&installation.id, |ui| {
                let panel = components::panel();
                let width = (ui.available_width() - panel.total_margin().sum().x).max(1.0);
                panel.show(ui, |ui| {
                    ui.set_width(width);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(&installation.name).strong());
                        if ui
                            .add_enabled(!self.busy, egui::Button::new("Open client"))
                            .clicked()
                        {
                            self.start_action(installation.clone(), None, profiles, &context);
                        }
                        if ui
                            .add_enabled(!self.busy, egui::Button::new("Edit installation"))
                            .clicked()
                        {
                            self.editor = Some(Editor {
                                installation: installation.clone(),
                                acknowledge_shared: false,
                            });
                        }
                    });
                    ui.label(
                        egui::RichText::new(if installation.steam_shortcut.is_some() {
                            "Steam Non-Steam shortcut · runtime managed by Steam"
                        } else if installation.native {
                            "Native Linux installation"
                        } else {
                            "Windows client · Wine / Proton prefix"
                        })
                        .small()
                        .color(MUTED),
                    );
                });
            });
        }
        if self.detail_busy {
            components::loading_message(ui, "Loading linked games…");
        }
        if let Some(error) = &self.detail_error {
            components::status_message(ui, error, components::StatusKind::Error);
            if ui.button("Retry client detail").clicked() {
                self.load_client_details(code.into(), self.detail_page, &context);
            }
        }
        if let Some(detail) = self.detail.clone() {
            ui.add_space(24.0);
            ui.heading(format!("{} linked games", detail.game_count));
            ui.label(egui::RichText::new("Clients are connected directly to games. Linking does not verify ownership or an installed game.").small().color(MUTED));
            if detail.games.is_empty() {
                ui.label("No linked games yet.");
            }
            ui.add_space(12.0);
            components::card_grid(
                ui,
                &detail.games,
                300.0,
                460.0,
                |game| egui::IdSalt::new(&game.slug),
                |ui, game, width| {
                    let panel = components::panel();
                    let content_width = (width - panel.total_margin().sum().x).max(1.0);
                    panel.show(ui, |ui| {
                        ui.set_width(content_width);
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.horizontal_top(|ui| {
                            let cover = ui.scope(|ui| {
                                covers.show(ui, game.cover.as_deref(), egui::vec2(64.0, 88.0));
                            });
                            if ui
                                .interact(
                                    cover.response.rect,
                                    ui.scope_id().with("game-cover"),
                                    egui::Sense::click(),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                selected_game = Some(CatalogueAction::Game(game.slug.clone()));
                            }
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width());
                                if ui
                                    .add(
                                        egui::Label::new(egui::RichText::new(&game.title).strong())
                                            .wrap()
                                            .sense(egui::Sense::click()),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    selected_game = Some(CatalogueAction::Game(game.slug.clone()));
                                }
                                ui.horizontal_wrapped(|ui| {
                                    if ui.button("View game").clicked() {
                                        selected_game =
                                            Some(CatalogueAction::Game(game.slug.clone()));
                                    }
                                    for installation in &installations {
                                        if ui
                                            .add_enabled(
                                                !self.busy,
                                                egui::Button::new(format!(
                                                    "Link with {}",
                                                    installation.name
                                                ))
                                                .wrap(),
                                            )
                                            .clicked()
                                        {
                                            self.open_binding(ClientGameBinding {
                                                installation_id: installation.id.clone(),
                                                slug: game.slug.clone(),
                                                title: game.title.clone(),
                                                distribution: code.into(),
                                                product_id: game.product_id.clone(),
                                                game_executable: None,
                                                launch: None,
                                            });
                                        }
                                    }
                                });
                            });
                        });
                    });
                },
            );
            let pages = detail.total.div_ceil(detail.per_page).max(1);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.detail_busy && detail.page > 1,
                        egui::Button::new("Previous"),
                    )
                    .clicked()
                {
                    self.load_client_details(code.into(), detail.page - 1, &context);
                }
                ui.label(format!("Page {} of {pages}", detail.page));
                if ui
                    .add_enabled(
                        !self.detail_busy && detail.page < pages,
                        egui::Button::new("Next"),
                    )
                    .clicked()
                {
                    self.load_client_details(code.into(), detail.page + 1, &context);
                }
            });
        }
        selected_game
    }

    fn steam_controls(
        &mut self,
        ui: &mut egui::Ui,
        launchers: Option<&Result<Vec<LauncherInfo>, String>>,
    ) -> Option<CatalogueAction> {
        let mut action = None;
        match launchers {
            None => {
                components::loading_message(ui, "Scanning Steam…");
            }
            Some(Err(error)) => {
                components::status_message(ui, error, components::StatusKind::Error);
            }
            Some(Ok(launchers)) => {
                if let Some(steam) = launchers
                    .iter()
                    .find(|launcher| launcher.kind == "steam" && launcher.root.is_some())
                {
                    ui.label(
                        egui::RichText::new(if steam.flatpak {
                            "Flatpak installation"
                        } else {
                            "Native Linux installation"
                        })
                        .small()
                        .color(MUTED),
                    );
                    if let Some(root) = &steam.root {
                        ui.add(
                            egui::Label::new(egui::RichText::new(root).small().color(MUTED)).wrap(),
                        );
                    }
                    let installed = steam
                        .games
                        .iter()
                        .filter(|game| game.installed && !game.nonsteam)
                        .count();
                    ui.label(format!("Installed Steam games: {installed}"));
                    if let Some(error) = &steam.error {
                        components::status_message(ui, error, components::StatusKind::Error);
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(!self.busy, egui::Button::new("Open Steam"))
                            .clicked()
                        {
                            let tx = self.tx.clone();
                            let context = ui.ctx().clone();
                            self.busy = true;
                            self.notice = None;
                            thread::spawn(move || {
                                let result = crate::apply::open_steam_native()
                                    .map(|()| "Opened Steam.".into());
                                let _ = tx.send(Task::Action(result));
                                context.request_repaint();
                            });
                        }
                        if ui.button("View installed games").clicked() {
                            action = Some(CatalogueAction::SteamLibrary);
                        }
                    });
                } else {
                    ui.label("Steam was not detected.");
                    if ui.button("Get Steam").clicked() {
                        if let Err(error) =
                            crate::system::open_url("https://store.steampowered.com/about/".into())
                        {
                            self.notice = Some(Err(error));
                        }
                    }
                }
            }
        }
        if ui
            .add_enabled(launchers.is_some(), egui::Button::new("Rescan Steam"))
            .clicked()
        {
            action = Some(CatalogueAction::RescanSteam);
        }
        action
    }

    fn discover(&mut self, context: &egui::Context) {
        let tx = self.tx.clone();
        let context = context.clone();
        self.busy = true;
        self.notice = None;
        thread::spawn(move || {
            let _ = tx.send(Task::Discovered(crate::game_clients::discover()));
            context.request_repaint();
        });
    }

    fn start_action(
        &mut self,
        installation: ClientInstallation,
        binding: Option<ClientGameBinding>,
        profiles: &[EnvironmentProfile],
        context: &egui::Context,
    ) {
        let profile = installation
            .profile_id
            .as_deref()
            .and_then(|id| profiles.iter().find(|profile| profile.id == id))
            .cloned();
        if installation.profile_id.is_some() && profile.is_none() {
            self.notice = Some(Err(
                "The assigned environment profile is missing. Edit the client installation.".into(),
            ));
            return;
        }
        let tx = self.tx.clone();
        let context = context.clone();
        self.busy = true;
        self.notice = None;
        thread::spawn(move || {
            let result = match binding {
                Some(binding) => {
                    crate::game_clients::play_game(&installation, &binding, profile.as_ref())
                        .map(|()| format!("Sent the game launch request to {}.", installation.name))
                }
                None => crate::game_clients::open_client(&installation, profile.as_ref())
                    .map(|()| format!("Opened {} in its registered prefix.", installation.name)),
            };
            let _ = tx.send(Task::Action(result));
            context.request_repaint();
        });
    }

    fn scan_games(&mut self, installation: ClientInstallation, context: &egui::Context) {
        let tx = self.tx.clone();
        let context = context.clone();
        self.busy = true;
        self.notice = None;
        self.detected_games.remove(&installation.id);
        thread::spawn(move || {
            let result = crate::game_clients::discover_games(&installation);
            let _ = tx.send(Task::Games(installation.id, result));
            context.request_repaint();
        });
    }

    pub(super) fn section(&mut self, ui: &mut egui::Ui, profiles: &[EnvironmentProfile]) {
        self.management_panel(ui, profiles, true);
    }

    fn management_panel(
        &mut self,
        ui: &mut egui::Ui,
        profiles: &[EnvironmentProfile],
        show_installations: bool,
    ) {
        let context = ui.ctx().clone();
        if !self.catalogue_started {
            self.load_catalogue(&context);
        }
        ui.add_space(12.0);
        let panel = components::panel();
        let width = (ui.available_width() - panel.total_margin().sum().x).max(1.0);
        panel.show(ui, |ui| {
            ui.set_width(width);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.heading("Gaming clients");
            ui.label(egui::RichText::new("Installations of clients from the shared catalogue, including GOG Galaxy, itch and custom clients. Windows clients use Wine/Proton; native Linux apps run directly.").color(MUTED));
            if self.catalogue_busy { components::loading_message(ui, "Loading client catalogue…"); }
            if let Some(error) = &self.catalogue_error {
                components::status_message(ui, error, components::StatusKind::Error);
            }
            if ui.add_enabled(!self.catalogue_busy, egui::Button::new("Refresh client catalogue")).clicked() {
                self.load_catalogue(&context);
            }
            if let Some(error) = &self.load_error {
                components::status_message(ui, error, components::StatusKind::Error);
                if ui.button("Retry loading client registrations").clicked() {
                    match ClientStore::load() {
                        Ok(store) => { self.store = Some(store); self.load_error = None; }
                        Err(error) => self.load_error = Some(error),
                    }
                }
                return;
            }
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(!self.busy, egui::Button::new("Import detected clients")).clicked() {
                    self.discover(&context);
                }
                if ui.add_enabled(!self.busy, egui::Button::new("Register existing client")).clicked() {
                    self.editor = Some(Editor { installation: blank_installation(ClientKind::BattleNet), acknowledge_shared: false });
                }
                if ui.add_enabled(!self.busy, egui::Button::new("Install a client")).clicked() {
                    self.open_installer(ClientKind::BattleNet);
                }
            });
            self.status(ui);
            let Some(store) = self.store.clone() else { return };
            if store.installations.is_empty() {
                ui.label("No clients registered. Import an existing Steam Non-Steam/Lutris/Bottles client or register its prefix and executable.");
            }
            if show_installations {
                for installation in &store.installations {
                    self.installation_controls(ui, installation, &store, profiles);
                }
            }
        });
    }

    fn installation_controls(
        &mut self,
        ui: &mut egui::Ui,
        installation: &ClientInstallation,
        store: &ClientStore,
        profiles: &[EnvironmentProfile],
    ) {
        let context = ui.ctx().clone();
        ui.push_id(&installation.id, |ui| {
                    ui.separator();
                    ui.label(egui::RichText::new(format!("{} · {}", installation.name, installation.catalogue_code())).strong());
                    if installation.native {
                        ui.label(egui::RichText::new("Native Linux app").small().color(MUTED));
                    } else {
                        ui.label(egui::RichText::new(format!("Prefix: {}", installation.prefix)).small().color(MUTED));
                        ui.label(egui::RichText::new(format!("Runner: {}", if installation.steam_shortcut.is_some() { "Managed by Steam (Proton)" } else if installation.runner_dir.is_empty() { "System Wine" } else { &installation.runner_dir })).small().color(MUTED));
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy, egui::Button::new("Open client")).clicked() {
                            self.start_action(installation.clone(), None, profiles, &context);
                        }
                        if ui.add_enabled(!self.busy, egui::Button::new("Edit installation")).clicked() {
                            self.editor = Some(Editor { installation: installation.clone(), acknowledge_shared: false });
                        }
                        if ui.add_enabled(!self.busy, egui::Button::new("Link game")).clicked() {
                            self.open_binding(ClientGameBinding {
                                installation_id: installation.id.clone(), slug: String::new(), title: String::new(),
                                distribution: installation.catalogue_code().into(), product_id: None, game_executable: None, launch: None,
                            });
                        }
                        if installation.kind == ClientKind::EpicGames
                            && ui.add_enabled(!self.busy, egui::Button::new("Scan installed games")).clicked() {
                            self.scan_games(installation.clone(), &context);
                        }
                        if ui.add_enabled(!self.busy, egui::Button::new("Remove registration")).clicked() {
                            self.remove = Some(installation.id.clone());
                        }
                    });
                    let selected = self.detected_games.get(&installation.id).and_then(|games| {
                        let mut selected = None;
                        for (index, game) in games.iter().enumerate() {
                            ui.push_id(("detected", index), |ui| {
                                ui.label(egui::RichText::new(&game.title).strong());
                                ui.label(egui::RichText::new(&game.install_path).small().color(MUTED));
                                if let Some(id) = &game.catalog_item_id {
                                    ui.label(egui::RichText::new(format!("Catalogue ID: {id} (not a verified launch target)")).small().color(MUTED));
                                }
                                if ui.add_enabled(!self.busy, egui::Button::new("Link detected game")).clicked() {
                                    selected = Some((game.title.clone(), game.catalog_item_id.clone()));
                                }
                            });
                        }
                        selected
                    });
                    if let Some((title, product_id)) = selected {
                        self.open_binding(ClientGameBinding {
                            installation_id: installation.id.clone(), slug: String::new(), title,
                            distribution: "epic".into(), product_id, game_executable: None, launch: None,
                        });
                    }
                    for binding in store.bindings.iter().filter(|binding| binding.installation_id == installation.id) {
                        ui.push_id((&binding.slug, &binding.distribution), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(format!("{} · {}", binding.title, binding.distribution));
                                let playable = crate::game_clients::can_play(installation, binding);
                                if ui.add_enabled(!self.busy && playable, egui::Button::new("Play"))
                                    .on_hover_text("Use Edit link to review a verified launch recipe. Otherwise use Open client.").clicked() {
                                    self.start_action(installation.clone(), Some(binding.clone()), profiles, &context);
                                }
                                if ui.add_enabled(!self.busy, egui::Button::new("Edit link")).clicked() {
                                    self.open_binding(binding.clone());
                                }
                                if ui.add_enabled(!self.busy, egui::Button::new("Unlink")).clicked() {
                                    let mut updated = store.clone();
                                    updated.bindings.retain(|item| !(item.installation_id == binding.installation_id && item.slug == binding.slug && item.distribution == binding.distribution));
                                    self.persist(updated);
                                }
                            });
                        });
            }
        });
    }

    fn status(&self, ui: &mut egui::Ui) {
        if self.busy {
            components::loading_message(ui, "Working with gaming clients…");
        }
        show_notice(ui, self.notice.as_ref());
    }

    fn open_installer(&mut self, kind: ClientKind) {
        self.notice = None;
        self.installer = Some(Installer {
            kind,
            client_code: None,
            name: kind.label().into(),
            installer: String::new(),
            folder: client_folder(kind),
            runner_dir: String::new(),
            proton: false,
            profile_id: None,
            trusted: false,
        });
    }

    pub(super) fn detail_controls(
        &mut self,
        ui: &mut egui::Ui,
        slug: &str,
        title: &str,
        requirements: &[(String, String, Option<String>)],
        profiles: &[EnvironmentProfile],
        launchers: Option<&Result<Vec<LauncherInfo>, String>>,
    ) -> Option<CatalogueAction> {
        let context = ui.ctx().clone();
        if requirements.is_empty()
            && !self
                .store
                .as_ref()
                .is_some_and(|store| store.bindings.iter().any(|binding| binding.slug == slug))
        {
            return None;
        }
        if !self.catalogue_started {
            self.load_catalogue(&context);
        }
        let mut action = None;
        components::panel().show(ui, |ui| {
            ui.heading("Gaming clients");
            if self.catalogue_busy {
                components::loading_message(ui, "Loading client catalogue…");
            }
            if let Some(error) = &self.catalogue_error {
                components::status_message(ui, error, components::StatusKind::Error);
            }
            self.status(ui);
            if requirements.iter().any(|(_, code, _)| code == "steam") {
                ui.label(egui::RichText::new("Steam").strong());
                action = self.steam_controls(ui, launchers);
            }
            if let Some(error) = &self.load_error {
                components::status_message(ui, error, components::StatusKind::Error);
                return;
            }
            let Some(store) = self.store.clone() else {
                return;
            };
            for (scope, code, product_id) in requirements {
                if code == "steam" {
                    continue;
                }
                ui.push_id((scope, code), |ui| {
                    let kind = ClientKind::parse(code).unwrap_or(ClientKind::Custom);
                    let definition = self.catalogue.iter().find(|client| &client.code == code);
                    let label = definition.map_or_else(
                        || {
                            if kind == ClientKind::Custom {
                                code.as_str()
                            } else {
                                kind.label()
                            }
                        },
                        |client| client.label.as_str(),
                    );
                    let legacy = kind == ClientKind::Origin
                        || definition.is_some_and(|client| client.legacy || !client.active);
                    ui.label(egui::RichText::new(label).strong());
                    let installations: Vec<_> = store
                        .installations
                        .iter()
                        .filter(|item| item.catalogue_code() == code)
                        .collect();
                    if installations.is_empty() {
                        ui.label("No matching client installation registered on this computer.");
                        if !legacy
                            && ui
                                .add_enabled(!self.busy, egui::Button::new("Install client"))
                                .clicked()
                        {
                            self.open_installer(kind);
                            if let Some(installer) = &mut self.installer {
                                installer.client_code =
                                    (kind == ClientKind::Custom).then(|| code.clone());
                            }
                        }
                        if ui
                            .add_enabled(!self.busy, egui::Button::new("Register existing client"))
                            .clicked()
                        {
                            let mut installation = blank_installation(kind);
                            installation.client_code =
                                (kind == ClientKind::Custom).then(|| code.clone());
                            self.editor = Some(Editor {
                                installation,
                                acknowledge_shared: false,
                            });
                        }
                    }
                    for installation in installations {
                        ui.push_id(&installation.id, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(&installation.name);
                                if ui
                                    .add_enabled(!self.busy, egui::Button::new("Open client"))
                                    .clicked()
                                {
                                    self.start_action(
                                        installation.clone(),
                                        None,
                                        profiles,
                                        &context,
                                    );
                                }
                                if ui
                                    .add_enabled(!self.busy, egui::Button::new("Link this game"))
                                    .clicked()
                                {
                                    self.open_binding(ClientGameBinding {
                                        installation_id: installation.id.clone(),
                                        slug: slug.into(),
                                        title: title.into(),
                                        distribution: scope.clone(),
                                        product_id: product_id.clone(),
                                        game_executable: None,
                                        launch: None,
                                    });
                                }
                            });
                        });
                    }
                });
            }
            for binding in store.bindings.iter().filter(|binding| binding.slug == slug) {
                if let Some(installation) = store
                    .installations
                    .iter()
                    .find(|item| item.id == binding.installation_id)
                {
                    ui.push_id(
                        (
                            &binding.installation_id,
                            &binding.distribution,
                            "detail-binding",
                        ),
                        |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(format!(
                                    "{} · {}",
                                    installation.name, binding.distribution
                                ));
                                if ui
                                    .add_enabled(
                                        !self.busy
                                            && crate::game_clients::can_play(installation, binding),
                                        components::primary_button("Play"),
                                    )
                                    .on_hover_text(
                                        "Use Edit link to review a verified launch recipe. Steam-managed shortcuts must be opened through Steam.",
                                    )
                                    .clicked()
                                {
                                    self.start_action(
                                        installation.clone(),
                                        Some(binding.clone()),
                                        profiles,
                                        &context,
                                    );
                                }
                                if ui
                                    .add_enabled(!self.busy, egui::Button::new("Open client"))
                                    .clicked()
                                {
                                    self.start_action(
                                        installation.clone(),
                                        None,
                                        profiles,
                                        &context,
                                    );
                                }
                                if ui
                                    .add_enabled(!self.busy, egui::Button::new("Edit link"))
                                    .clicked()
                                {
                                    self.open_binding(binding.clone());
                                }
                            });
                        },
                    );
                }
            }
        });
        action
    }

    pub(super) fn dialogs(&mut self, context: &egui::Context, profiles: &[EnvironmentProfile]) {
        self.install_dialog(context, profiles);
        self.edit_dialog(context, profiles);
        self.binding_dialog(context);
        if let Some(id) = self.remove.clone() {
            let mut cancel = false;
            let mut confirm = false;
            super::components::dialog(context, "Remove client registration")
                .id(egui::Id::unique("remove-client-registration")).default_width(620.0).vscroll(true).show(context, |ui| {
                ui.label("Only the registration and its game links will be removed. The client, prefix and game files remain untouched.");
                ui.horizontal(|ui| {
                    confirm = ui.add_enabled(!self.busy, egui::Button::new("Remove registration")).clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
            if confirm {
                if let Some(mut store) = self.store.clone() {
                    store.installations.retain(|item| item.id != id);
                    store.bindings.retain(|item| item.installation_id != id);
                    if self.persist(store) {
                        self.remove = None;
                        self.detected_games.remove(&id);
                    }
                }
            } else if cancel {
                self.remove = None;
            }
        }
    }

    fn edit_dialog(&mut self, context: &egui::Context, profiles: &[EnvironmentProfile]) {
        let notice = self.notice.clone();
        let Some(editor) = &mut self.editor else {
            return;
        };
        let mut save = false;
        let mut cancel = false;
        super::components::dialog(context, "Client installation")
            .id(egui::Id::unique("client-installation-editor")).default_width(620.0).vscroll(true).show(context, |ui| {
            show_notice(ui, notice.as_ref());
            if let Some(id) = &editor.installation.steam_shortcut {
                ui.label(format!("Steam Non-Steam shortcut: {id}"));
                ui.label(format!("Executable: {}", editor.installation.executable));
                ui.label(format!("Prefix: {}", editor.installation.prefix));
                ui.label("Steam manages Proton and launch options. Edit those in Steam; this registration keeps using the same shortcut.");
                field(ui, "Instance name", &mut editor.installation.name);
            } else {
            let previous_kind = editor.installation.kind;
            let previous_code = editor.installation.client_code.clone();
            client_picker(ui, &mut editor.installation.kind, &mut editor.installation.client_code, &self.catalogue);
            if previous_kind != editor.installation.kind || previous_code != editor.installation.client_code {
                let code = editor.installation.client_code.as_deref().unwrap_or(editor.installation.kind.code());
                editor.installation.native = editor.installation.kind == ClientKind::Itch
                    || self.catalogue.iter().any(|client| client.code == code && client.supports("linux"));
            }
            if editor.installation.kind == ClientKind::Custom {
                optional_field(ui, "Catalogue code", &mut editor.installation.client_code);
            }
            if matches!(editor.installation.kind, ClientKind::Itch | ClientKind::Custom) {
                ui.checkbox(&mut editor.installation.native, "Native Linux application (no Wine prefix)");
            }
            field(ui, "Instance name", &mut editor.installation.name);
            field(ui, "Client executable (absolute path)", &mut editor.installation.executable);
            if !editor.installation.native {
                field(ui, "Wine prefix (folder containing drive_c)", &mut editor.installation.prefix);
                field(ui, "Runner folder (empty = system Wine)", &mut editor.installation.runner_dir);
                ui.checkbox(&mut editor.installation.proton, "Use Proton rather than Wine");
            } else {
                editor.installation.prefix.clear();
                editor.installation.runner_dir.clear();
                editor.installation.proton = false;
            }
            components::profile_picker(ui, egui::IdSalt::new("client-profile"), &mut editor.installation.profile_id, profiles, "No environment profile");
            }
            let affected = self.store.as_ref().map_or(0, |store| affected_links(store, &editor.installation));
            if affected > 0 {
                ui.colored_label(Color32::from_rgb(251, 191, 36), format!("This shared environment is used by {affected} game links. A runner/prefix change can affect all of them."));
                ui.checkbox(&mut editor.acknowledge_shared, "I understand the shared-environment impact");
            }
            ui.horizontal(|ui| {
                save = ui.add_enabled(!self.busy && (affected == 0 || editor.acknowledge_shared), components::primary_button("Save client")).clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel {
            self.editor = None;
            return;
        }
        if save {
            let installation = editor.installation.clone();
            if let Some(mut store) = self.store.clone() {
                if let Some(existing) = store
                    .installations
                    .iter_mut()
                    .find(|item| item.id == installation.id)
                {
                    *existing = installation;
                } else {
                    store.installations.push(installation);
                }
                if self.persist(store) {
                    self.editor = None;
                    self.notice = Some(Ok("Client registration saved.".into()));
                }
            }
        }
    }

    fn open_binding(&mut self, proposed: ClientGameBinding) {
        let existing = self.store.as_ref().and_then(|store| {
            store
                .bindings
                .iter()
                .find(|item| binding_key(item) == binding_key(&proposed))
        });
        let mut launch_reviewed = existing.is_some_and(|binding| binding.launch.is_some());
        let mut binding = existing.cloned().unwrap_or_else(|| proposed.clone());
        if binding.product_id.is_none() && proposed.product_id.is_some() {
            binding.product_id = proposed.product_id.clone();
            launch_reviewed = false;
        }
        if binding.launch.is_none() {
            binding.launch = self.launch_for_installation(&binding.installation_id);
        }
        self.binding_editor = Some(BindingEditor {
            fixed_game: !proposed.slug.trim().is_empty(),
            binding,
            original_key: existing.map(binding_key),
            launch_reviewed,
        });
        self.notice = None;
    }

    fn launch_for_installation(&self, id: &str) -> Option<ClientLaunch> {
        let installation = self
            .store
            .as_ref()?
            .installations
            .iter()
            .find(|installation| installation.id == id)?;
        let code = installation.catalogue_code();
        self.catalogue
            .iter()
            .find(|client| client.code == code)
            .or_else(|| {
                self.detail
                    .as_ref()
                    .map(|detail| &detail.client)
                    .filter(|client| client.code == code)
            })
            .and_then(|client| client.launch.clone())
    }

    fn binding_dialog(&mut self, context: &egui::Context) {
        let notice = self.notice.clone();
        let catalogue_launch = self
            .binding_editor
            .as_ref()
            .and_then(|editor| self.launch_for_installation(&editor.binding.installation_id));
        let Some(editor) = &mut self.binding_editor else {
            return;
        };
        let installation = self
            .store
            .as_ref()
            .and_then(|store| {
                store
                    .installations
                    .iter()
                    .find(|item| item.id == editor.binding.installation_id)
            })
            .cloned();
        let binding = &mut editor.binding;
        let previous_product_id = binding.product_id.clone();
        let mut save = false;
        let mut cancel = false;
        super::components::dialog(context, "Link game to client")
            .id(egui::Id::unique("client-game-binding")).default_width(620.0).default_height(520.0).vscroll(true).show(context, |ui| {
            show_notice(ui, notice.as_ref());
            if editor.fixed_game {
                ui.heading(&binding.title);
                if let Some(installation) = &installation {
                    ui.label(format!("Client installation: {}", installation.name));
                }
                ui.label("Connect this game to the selected local client installation.");
            } else {
                field(ui, "PenguinDB game slug", &mut binding.slug);
                field(ui, "Game title", &mut binding.title);
                field(ui, "Distribution / storefront", &mut binding.distribution);
            }
            ui.collapsing("Advanced launch settings", |ui| {
                optional_field(ui, "Verified client product ID (optional)", &mut binding.product_id);
                optional_field(ui, "Game executable inside this prefix (optional)", &mut binding.game_executable);
                ui.label("A verified product ID and reviewed client recipe are needed for Play. Do not enter launch commands here.");
            });
            if binding.product_id != previous_product_id {
                editor.launch_reviewed = false;
            }
            if let Some(launch) = &catalogue_launch {
                if ui.button("Load current catalogue launch recipe").clicked() {
                    binding.launch = Some(launch.clone());
                    editor.launch_reviewed = false;
                }
            }
            let mut launch_valid = false;
            if let Some(launch) = &binding.launch {
                ui.separator();
                ui.label("Client game launch recipe");
                ui.monospace(&launch.executable);
                match launch.resolve(binding.product_id.as_deref()) {
                    Ok(arguments) => {
                        for argument in arguments { ui.monospace(argument); }
                        launch_valid = installation.as_ref().is_some_and(|installation| crate::game_clients::can_play(installation, binding));
                        if !launch_valid {
                            ui.colored_label(Color32::LIGHT_RED, "This recipe does not match the selected executable, or Steam manages this shortcut. Use Open client.");
                        }
                    }
                    Err(error) => { ui.colored_label(Color32::LIGHT_RED, error); }
                }
                if launch.validate().is_ok() {
                    ui.hyperlink_to("Verification source", &launch.source_url);
                }
                ui.add_enabled_ui(launch_valid, |ui| {
                    ui.checkbox(&mut editor.launch_reviewed, "I reviewed these arguments and want to enable Play");
                });
                ui.label("Arguments go to this local client without a shell. Leave unchecked to save an Open client-only link. Catalogue changes never replace a saved recipe automatically.");
            } else {
                ui.label("No verified launch recipe is available. You can still save the link and open the client.");
            }
            ui.horizontal(|ui| {
                save = ui.add_enabled(!self.busy && (!editor.launch_reviewed || launch_valid), components::primary_button("Save game link")).clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel {
            self.binding_editor = None;
            return;
        }
        if save {
            let mut binding = binding.clone();
            if !editor.launch_reviewed {
                binding.launch = None;
            }
            let original_key = editor.original_key.clone();
            if let Some(mut store) = self.store.clone() {
                store.bindings.retain(|item| {
                    let key = binding_key(item);
                    key != binding_key(&binding) && original_key.as_ref() != Some(&key)
                });
                store.bindings.push(binding);
                if self.persist(store) {
                    self.binding_editor = None;
                    self.notice = Some(Ok("Game link saved.".into()));
                }
            }
        }
    }

    fn install_dialog(&mut self, context: &egui::Context, profiles: &[EnvironmentProfile]) {
        let notice = self.notice.clone();
        let Some(installer) = &mut self.installer else {
            return;
        };
        let mut run = false;
        let mut cancel = false;
        let mut open_website = false;
        super::components::dialog(context, "Install gaming client")
            .id(egui::Id::unique("gaming-client-installer")).default_width(620.0).vscroll(true).show(context, |ui| {
            show_notice(ui, notice.as_ref());
            let previous_kind = installer.kind;
            client_picker(ui, &mut installer.kind, &mut installer.client_code, &self.catalogue);
            if installer.kind == ClientKind::Custom {
                optional_field(ui, "Catalogue code", &mut installer.client_code);
            }
            if previous_kind != installer.kind {
                if installer.name == previous_kind.label() {
                    installer.name = installer.kind.label().into();
                }
                let previous_folder = client_folder(previous_kind);
                if installer.folder == previous_folder {
                    installer.folder = client_folder(installer.kind);
                }
            }
            field(ui, "Instance name", &mut installer.name);
            open_website = ui.button("Official client download / migration information").clicked();
            ui.label("This wizard runs Windows installers only. For native Linux clients such as itch, use the official Linux installer and Register existing client.");
            field(ui, "Downloaded Windows installer (.exe or .msi)", &mut installer.installer);
            field(ui, "New installation folder", &mut installer.folder);
            field(ui, "Runner folder (empty = system Wine)", &mut installer.runner_dir);
            ui.checkbox(&mut installer.proton, "Use Proton rather than Wine");
            components::profile_picker(ui, egui::IdSalt::new("client-installer-profile"), &mut installer.profile_id, profiles, "No environment profile");
            ui.checkbox(&mut installer.trusted, "I trust this local installer and want to run it in the selected environment");
            if installer.kind == ClientKind::Origin { ui.label("Origin is legacy. Register an existing installation; new setups should use EA App where compatible."); }
            let code = installer.client_code.as_deref().unwrap_or(installer.kind.code());
            let definition = self.catalogue.iter().find(|client| client.code == code);
            let installable = installer.kind != ClientKind::Origin
                && definition.is_none_or(ClientDefinition::windows_installer_supported);
            ui.horizontal(|ui| {
                run = ui.add_enabled(!self.busy && installer.trusted && installable, components::primary_button("Run client installer")).clicked();
                cancel = ui.add_enabled(!self.busy, egui::Button::new("Cancel")).clicked();
            });
        });
        if open_website {
            let code = installer
                .client_code
                .as_deref()
                .unwrap_or(installer.kind.code());
            let url = self
                .catalogue
                .iter()
                .find(|client| client.code == code)
                .and_then(|client| client.website_url.as_deref())
                .or_else(|| official_url(installer.kind));
            let result = url
                .ok_or_else(|| {
                    "This client has no official download URL in the catalogue.".to_string()
                })
                .and_then(|url| {
                    if url.starts_with("https://") || url.starts_with("http://") {
                        crate::system::open_url(url.into())
                    } else {
                        Err("The client download URL must use HTTP or HTTPS.".into())
                    }
                });
            if let Err(error) = result {
                self.notice = Some(Err(error));
            }
        }
        if cancel {
            self.installer = None;
            return;
        }
        if run {
            if let Err(error) = validate_installer(&installer.installer) {
                self.notice = Some(Err(error));
                return;
            }
            let profile = installer
                .profile_id
                .as_deref()
                .and_then(|id| profiles.iter().find(|profile| profile.id == id));
            if installer.profile_id.is_some() && profile.is_none() {
                self.notice = Some(Err(
                    "The selected environment profile no longer exists.".into()
                ));
                return;
            }
            let profile = profile.cloned();
            let installer_path = installer.installer.clone();
            let runner_dir = installer.runner_dir.clone();
            let proton = installer.proton;
            let folder = installer.folder.clone();
            let kind = installer.kind;
            let mut registration = blank_installation(installer.kind);
            registration.client_code = installer.client_code.clone();
            registration.native = false;
            registration.name = installer.name.clone();
            registration.runner_dir = installer.runner_dir.clone();
            registration.proton = installer.proton;
            registration.profile_id = installer.profile_id.clone();
            let tx = self.tx.clone();
            let context = context.clone();
            self.busy = true;
            self.notice = None;
            thread::spawn(move || {
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|error| format!("Cannot start the client installer: {error}"))
                    .and_then(|runtime| {
                        runtime.block_on(crate::game_clients::install_client(
                            kind,
                            installer_path,
                            runner_dir,
                            proton,
                            false,
                            folder,
                            profile.as_ref(),
                        ))
                    })
                    .and_then(|outcome| {
                        if outcome.exit_code != Some(0) {
                            return Err(format!(
                                "Client installer did not finish successfully (exit {:?}).",
                                outcome.exit_code
                            ));
                        }
                        let drive = std::path::Path::new(&outcome.plan.drive_c);
                        if !drive.is_dir() {
                            return Err(
                                "The installer did not create a usable prefix C: drive.".into()
                            );
                        }
                        registration.prefix = drive
                            .parent()
                            .ok_or("Invalid installed prefix")?
                            .display()
                            .to_string();
                        Ok(registration)
                    });
                let _ = tx.send(Task::Installed(result));
                context.request_repaint();
            });
        }
    }
}

fn field(ui: &mut egui::Ui, label: &str, value: &mut String) {
    components::form_field(
        ui,
        label,
        egui::TextEdit::singleline(value).desired_width(f32::INFINITY),
    );
}

fn client_folder(kind: ClientKind) -> String {
    crate::launchers::home()
        .join("Games/Clients")
        .join(kind.code())
        .display()
        .to_string()
}

fn validate_installer(path: &str) -> Result<(), String> {
    let path = std::path::Path::new(path);
    if path.is_absolute()
        && path.is_file()
        && path
            .extension()
            .and_then(|value| value.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe") || ext.eq_ignore_ascii_case("msi"))
    {
        Ok(())
    } else {
        Err("Choose an existing absolute Windows installer path (.exe or .msi).".into())
    }
}

fn binding_key(binding: &ClientGameBinding) -> (String, String, String) {
    (
        binding.installation_id.clone(),
        binding.slug.clone(),
        binding.distribution.clone(),
    )
}

fn affected_links(store: &ClientStore, edited: &ClientInstallation) -> usize {
    let original = store.installations.iter().find(|item| item.id == edited.id);
    if original.is_some_and(|item| {
        item.prefix == edited.prefix
            && item.runner_dir == edited.runner_dir
            && item.proton == edited.proton
            && item.profile_id == edited.profile_id
            && item.executable == edited.executable
            && item.kind == edited.kind
            && item.client_code == edited.client_code
            && item.native == edited.native
            && item.steam_shortcut == edited.steam_shortcut
    }) {
        return 0;
    }
    let ids = store
        .installations
        .iter()
        .filter(|item| {
            item.id == edited.id
                || same_prefix(&item.prefix, &edited.prefix)
                || original.is_some_and(|original| same_prefix(&item.prefix, &original.prefix))
        })
        .map(|item| &item.id)
        .collect::<Vec<_>>();
    store
        .bindings
        .iter()
        .filter(|binding| ids.contains(&&binding.installation_id))
        .count()
}

fn show_notice(ui: &mut egui::Ui, notice: Option<&Result<String, String>>) {
    if let Some(result) = notice {
        let (message, kind) = match result {
            Ok(message) => (message, components::StatusKind::Success),
            Err(error) => (error, components::StatusKind::Error),
        };
        components::status_message(ui, message, kind);
    }
}
fn optional_field(ui: &mut egui::Ui, label: &str, value: &mut Option<String>) {
    let mut text = value.clone().unwrap_or_default();
    field(ui, label, &mut text);
    *value = (!text.trim().is_empty()).then(|| text.trim().to_string());
}

fn same_prefix(left: &str, right: &str) -> bool {
    std::path::Path::new(left) == std::path::Path::new(right)
        || std::fs::canonicalize(left)
            .ok()
            .zip(std::fs::canonicalize(right).ok())
            .is_some_and(|(left, right)| left == right)
}

fn client_picker(
    ui: &mut egui::Ui,
    kind: &mut ClientKind,
    code: &mut Option<String>,
    catalogue: &[ClientDefinition],
) {
    let selected_code = code.as_deref().unwrap_or(kind.code()).to_string();
    let label = catalogue
        .iter()
        .find(|client| client.code == selected_code)
        .map_or_else(
            || {
                if *kind == ClientKind::Custom {
                    selected_code.as_str()
                } else {
                    kind.label()
                }
            },
            |client| client.label.as_str(),
        );
    egui::ComboBox::from_id_salt("gaming-client-kind")
        .selected_text(label)
        .show_ui(ui, |ui| {
            for client in catalogue {
                if client.code == "steam" {
                    continue;
                }
                if !client.active && client.code != selected_code {
                    continue;
                }
                if ui
                    .selectable_label(selected_code == client.code, &client.label)
                    .clicked()
                {
                    *kind = ClientKind::parse(&client.code).unwrap_or(ClientKind::Custom);
                    *code = (*kind == ClientKind::Custom).then(|| client.code.clone());
                }
            }
            for candidate in ClientKind::all() {
                if catalogue
                    .iter()
                    .any(|client| client.code == candidate.code())
                {
                    continue;
                }
                if ui
                    .selectable_label(*kind == *candidate && code.is_none(), candidate.label())
                    .clicked()
                {
                    *kind = *candidate;
                    *code = None;
                }
            }
        });
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/clients.rs"]
mod tests;

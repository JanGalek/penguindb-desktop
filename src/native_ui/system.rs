use super::{
    Color32, CornerRadius, Frame, Margin, NativeApp, RichText, Stroke, BORDER, MUTED, PURPLE,
    SURFACE,
};
use eframe::egui;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

const SYSTEM_KINDS: [(&str, &str); 5] = [
    ("desktop", "Desktop PC"),
    ("laptop", "Laptop"),
    ("handheld", "Handheld"),
    ("server", "Server"),
    ("other", "Other"),
];

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedSystem {
    id: String,
    name: String,
    kind: String,
    #[serde(rename = "default")]
    is_default: bool,
    #[serde(default)]
    specs: Value,
    #[serde(default)]
    gear: BTreeMap<String, String>,
}

impl State {
    pub(super) fn startup_sync(&mut self, context: &egui::Context) {
        if self.sync_started {
            return;
        }
        self.sync_started = true;
        let Some(system_id) = self.sync_system_id.clone() else {
            return;
        };
        if self.sync_settings_error.is_some() {
            return;
        }
        self.sync_busy = true;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = crate::credentials::load_token().and_then(|token| match token {
                None => Ok(SyncOutcome::default()),
                Some(token) => {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|error| error.to_string())?;
                    runtime.block_on(async {
                        let info = crate::system::system_info().await;
                        sync_selected_system(&token, &system_id, &info).await
                    })
                }
            });
            let _ = sender.send(Task::AutoSync(result));
            context.request_repaint();
        });
    }

    fn sync_now(
        &mut self,
        saved: &SavedSystem,
        detected: &crate::system::SystemInfo,
        context: &egui::Context,
    ) {
        self.sync_busy = true;
        self.error = None;
        self.notice = None;
        let system_id = saved.id.clone();
        let detected = detected.clone();
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = crate::credentials::load_token()
                .and_then(|token| {
                    token.ok_or_else(|| {
                        "Sign in from Settings to synchronize saved systems.".to_string()
                    })
                })
                .and_then(|token| {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|error| error.to_string())?;
                    runtime.block_on(sync_selected_system(&token, &system_id, &detected))
                });
            let _ = sender.send(Task::AutoSync(result));
            context.request_repaint();
        });
    }

    fn toggle_sync(
        &mut self,
        saved: &SavedSystem,
        detected: Option<&crate::system::SystemInfo>,
        context: &egui::Context,
    ) {
        let next = if self.sync_system_id.as_deref() == Some(&saved.id) {
            None
        } else {
            Some(saved.id.clone())
        };
        let settings = crate::system::SystemSyncSettings {
            system_id: next.clone(),
        };
        match settings.save() {
            Ok(()) => {
                self.sync_system_id = next;
                self.sync_settings_error = None;
                if self.sync_system_id.is_some() {
                    if let Some(detected) = detected {
                        self.sync_now(saved, detected, context);
                    } else {
                        self.notice =
                        Some("Automatic sync is enabled; system information is unavailable right now.".into());
                    }
                } else {
                    self.notice = Some("Automatic system sync disabled.".into());
                }
            }
            Err(error) => self.error = Some(error),
        }
    }
}

#[derive(Clone)]
struct EditDraft {
    id: String,
    name: String,
    kind: String,
    info: crate::system::SystemInfo,
    previous_specs: Value,
}

async fn sync_selected_system(
    token: &str,
    system_id: &str,
    detected: &crate::system::SystemInfo,
) -> Result<SyncOutcome, String> {
    let systems = load_saved_systems(token).await?;
    let Some(saved) = systems.iter().find(|saved| saved.id == system_id) else {
        crate::system::SystemSyncSettings::default().save()?;
        return Ok(SyncOutcome {
            notice: Some(
                "The synced system was deleted from your account; automatic sync is now disabled."
                    .into(),
            ),
            system_missing: true,
        });
    };
    let Some(body) = sync_payload(saved, detected)? else {
        return Ok(SyncOutcome::default());
    };
    let path = system_path(&saved.id, "")?;
    crate::api::request(
        reqwest::Method::PUT,
        super::API_BASE.to_string(),
        path,
        Some(token.to_string()),
        Some(body),
    )
    .await?;
    Ok(SyncOutcome {
        notice: Some(format!(
            "System “{}” updated from this computer.",
            saved.name
        )),
        system_missing: false,
    })
}

fn sync_payload(
    saved: &SavedSystem,
    detected: &crate::system::SystemInfo,
) -> Result<Option<Value>, String> {
    let detected = serde_json::to_value(detected).map_err(|error| error.to_string())?;
    let detected_specs = detected
        .as_object()
        .ok_or("Could not encode detected system details.")?;
    let mut specs = saved.specs.clone();
    let specs = specs
        .as_object_mut()
        .ok_or("Saved system details are not an object.")?;
    let mut changed = false;
    for (key, value) in detected_specs {
        if key == "gear" || is_empty_value(value) {
            continue;
        }
        if !specs
            .get(key)
            .is_some_and(|existing| same_system_value(existing, value))
        {
            specs.insert(key.clone(), value.clone());
            changed = true;
        }
    }

    let mut gear = saved.gear.clone();
    let detected_gear = detected_specs
        .get("gear")
        .and_then(Value::as_object)
        .ok_or("Could not encode detected equipment.")?;
    for (key, value) in detected_gear {
        let value = value.as_str().unwrap_or_default();
        if !value.is_empty() && gear.get(key).map_or(true, String::is_empty) {
            gear.insert(key.clone(), value.to_string());
            changed = true;
        }
    }
    if !changed {
        return Ok(None);
    }
    Ok(Some(json!({
        "name": saved.name,
        "kind": saved.kind,
        "specs": specs,
        "gear": gear,
    })))
}

fn is_empty_value(value: &Value) -> bool {
    value.is_null()
        || value.as_str().is_some_and(str::is_empty)
        || value.as_u64().is_some_and(|number| number == 0)
}

fn same_system_value(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::String(left), Value::String(right)) => left == right,
        (Value::String(left), Value::Number(right)) => left == &right.to_string(),
        (Value::Number(left), Value::String(right)) => left.to_string() == *right,
        _ => left == right,
    }
}

#[derive(Clone)]
enum Confirmation {
    Delete(SavedSystem),
    UpdateFromThisPc(SavedSystem),
}

enum Task {
    Detected(Result<crate::system::SystemInfo, String>),
    SavedSystems(Result<Option<Vec<SavedSystem>>, String>),
    Mutation(Result<(String, Vec<SavedSystem>), String>),
    AutoSync(Result<SyncOutcome, String>),
}

#[derive(Default)]
struct SyncOutcome {
    notice: Option<String>,
    system_missing: bool,
}

pub(super) struct State {
    info: Option<Result<crate::system::SystemInfo, String>>,
    loading: bool,
    systems: Option<Result<Option<Vec<SavedSystem>>, String>>,
    systems_loading: bool,
    mutating: bool,
    create_name: String,
    create_kind: String,
    editing: Option<EditDraft>,
    confirmation: Option<Confirmation>,
    sync_system_id: Option<String>,
    sync_settings_error: Option<String>,
    sync_started: bool,
    sync_busy: bool,
    error: Option<String>,
    notice: Option<String>,
    tx: Sender<Task>,
    rx: Receiver<Task>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        let (sync_system_id, sync_settings_error) = match crate::system::SystemSyncSettings::load()
        {
            Ok(settings) => (settings.system_id, None),
            Err(error) => (None, Some(error)),
        };
        Self {
            info: None,
            loading: false,
            systems: None,
            systems_loading: false,
            mutating: false,
            create_name: "My PC".into(),
            create_kind: "desktop".into(),
            editing: None,
            confirmation: None,
            sync_system_id,
            sync_settings_error,
            sync_started: false,
            sync_busy: false,
            error: None,
            notice: None,
            tx,
            rx,
        }
    }
}

impl State {
    fn load_detected(&mut self, context: &egui::Context) {
        self.loading = true;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map(|runtime| runtime.block_on(crate::system::system_info()))
                .map_err(|error| error.to_string());
            let _ = sender.send(Task::Detected(result));
            context.request_repaint();
        });
    }

    fn load_saved(&mut self, context: &egui::Context) {
        self.systems_loading = true;
        self.error = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = crate::credentials::load_token().and_then(|token| match token {
                None => Ok(None),
                Some(token) => {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|error| error.to_string())?;
                    runtime.block_on(load_saved_systems(&token)).map(Some)
                }
            });
            let _ = sender.send(Task::SavedSystems(result));
            context.request_repaint();
        });
    }

    fn mutate(
        &mut self,
        method: reqwest::Method,
        path: String,
        body: Option<Value>,
        success: String,
        context: &egui::Context,
    ) {
        self.mutating = true;
        self.error = None;
        self.notice = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = crate::credentials::load_token()
                .and_then(|token| {
                    token
                        .ok_or_else(|| "Sign in from Settings to manage saved systems.".to_string())
                })
                .and_then(|token| {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|error| error.to_string())?;
                    runtime.block_on(async {
                        crate::api::request(
                            method,
                            super::API_BASE.to_string(),
                            path,
                            Some(token.clone()),
                            body,
                        )
                        .await?;
                        let systems = load_saved_systems(&token).await?;
                        Ok((success, systems))
                    })
                });
            let _ = sender.send(Task::Mutation(result));
            context.request_repaint();
        });
    }

    fn create_system(&mut self, info: &crate::system::SystemInfo, context: &egui::Context) {
        match system_payload(&self.create_name, &self.create_kind, info, None) {
            Ok(body) => self.mutate(
                reqwest::Method::POST,
                "/me/systems".into(),
                Some(body),
                "System saved to your account.".into(),
                context,
            ),
            Err(error) => self.error = Some(error),
        }
    }

    fn start_edit(&mut self, saved: &SavedSystem) {
        let mut info: crate::system::SystemInfo = match system_info_from_saved(saved) {
            Ok(info) => info,
            Err(error) => {
                self.error = Some(format!("Invalid saved system details: {error}"));
                return;
            }
        };
        info.gear = saved.gear.clone();
        self.editing = Some(EditDraft {
            id: saved.id.clone(),
            name: saved.name.clone(),
            kind: saved.kind.clone(),
            info,
            previous_specs: saved.specs.clone(),
        });
        self.error = None;
    }

    fn save_edit(&mut self, context: &egui::Context) {
        let Some(edit) = self.editing.clone() else {
            return;
        };
        match system_payload(
            &edit.name,
            &edit.kind,
            &edit.info,
            Some(&edit.previous_specs),
        )
        .and_then(|body| system_path(&edit.id, "").map(|path| (body, path)))
        {
            Ok((body, path)) => self.mutate(
                reqwest::Method::PUT,
                path,
                Some(body),
                "System updated.".into(),
                context,
            ),
            Err(error) => self.error = Some(error),
        }
    }

    fn update_from_pc(
        &mut self,
        saved: &SavedSystem,
        detected: &crate::system::SystemInfo,
        context: &egui::Context,
    ) {
        match system_payload(&saved.name, &saved.kind, detected, Some(&saved.specs))
            .and_then(|body| system_path(&saved.id, "").map(|path| (body, path)))
        {
            Ok((body, path)) => self.mutate(
                reqwest::Method::PUT,
                path,
                Some(body),
                "Saved system updated from this computer.".into(),
                context,
            ),
            Err(error) => self.error = Some(error),
        }
    }

    fn make_default(&mut self, saved: &SavedSystem, context: &egui::Context) {
        match system_path(&saved.id, "/default") {
            Ok(path) => self.mutate(
                reqwest::Method::POST,
                path,
                Some(json!({})),
                "Default system changed.".into(),
                context,
            ),
            Err(error) => self.error = Some(error),
        }
    }

    fn delete(&mut self, saved: &SavedSystem, context: &egui::Context) {
        match system_path(&saved.id, "") {
            Ok(path) => self.mutate(
                reqwest::Method::DELETE,
                path,
                None,
                "System deleted.".into(),
                context,
            ),
            Err(error) => self.error = Some(error),
        }
    }

    fn poll(&mut self) {
        while let Ok(task) = self.rx.try_recv() {
            match task {
                Task::Detected(result) => {
                    self.info = Some(result);
                    self.loading = false;
                }
                Task::SavedSystems(result) => {
                    self.systems = Some(result);
                    self.systems_loading = false;
                }
                Task::Mutation(result) => {
                    self.mutating = false;
                    match result {
                        Ok((notice, systems)) => {
                            if self
                                .sync_system_id
                                .as_ref()
                                .is_some_and(|id| !systems.iter().any(|system| &system.id == id))
                            {
                                match crate::system::SystemSyncSettings::default().save() {
                                    Ok(()) => self.sync_system_id = None,
                                    Err(error) => {
                                        self.sync_settings_error = Some(error.clone());
                                        self.error = Some(error);
                                    }
                                }
                            }
                            self.systems = Some(Ok(Some(systems)));
                            self.notice = Some(notice);
                            self.editing = None;
                            self.confirmation = None;
                        }
                        Err(error) => self.error = Some(error),
                    }
                }
                Task::AutoSync(result) => {
                    self.sync_busy = false;
                    match result {
                        Ok(outcome) => {
                            if outcome.system_missing {
                                self.sync_system_id = None;
                            }
                            if let Some(notice) = outcome.notice {
                                self.notice = Some(notice);
                            }
                        }
                        Err(error) => self.error = Some(error),
                    }
                }
            }
        }
    }
}

async fn load_saved_systems(token: &str) -> Result<Vec<SavedSystem>, String> {
    let response = crate::api::request(
        reqwest::Method::GET,
        super::API_BASE.to_string(),
        "/me/systems".into(),
        Some(token.to_string()),
        None,
    )
    .await?;
    serde_json::from_value::<SystemsResponse>(response)
        .map(|response| response.systems)
        .map_err(|error| format!("Invalid saved systems response: {error}"))
}

#[derive(Deserialize)]
struct SystemsResponse {
    systems: Vec<SavedSystem>,
}

fn system_info_from_saved(saved: &SavedSystem) -> Result<crate::system::SystemInfo, String> {
    let mut specs = saved.specs.clone();
    let object = specs
        .as_object_mut()
        .ok_or("Saved system details are not an object.")?;
    if let Some(ram) = object.get_mut("ramGb") {
        let value = match ram {
            Value::Null => 0,
            Value::Number(number) => number
                .as_u64()
                .ok_or("Saved RAM value is not a non-negative integer.")?,
            Value::String(value) if value.trim().is_empty() => 0,
            Value::String(value) => value
                .trim()
                .parse()
                .map_err(|_| "Saved RAM value is not a valid number.")?,
            _ => return Err("Saved RAM value is not a number.".into()),
        };
        *ram = json!(value);
    }
    serde_json::from_value(specs).map_err(|error| error.to_string())
}

fn system_payload(
    name: &str,
    kind: &str,
    info: &crate::system::SystemInfo,
    previous_specs: Option<&Value>,
) -> Result<Value, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err("System name must contain between 1 and 60 characters.".into());
    }
    if !SYSTEM_KINDS.iter().any(|(value, _)| *value == kind) {
        return Err("Choose a valid system type.".into());
    }

    let mut specs = serde_json::to_value(info).map_err(|error| error.to_string())?;
    let object = specs
        .as_object_mut()
        .ok_or("Could not encode system details.")?;
    let gear = object.remove("gear").unwrap_or_else(|| json!({}));
    if let Some(previous) = previous_specs.and_then(Value::as_object) {
        for (key, value) in previous {
            if key == "gear" {
                continue;
            }
            object.entry(key.clone()).or_insert_with(|| value.clone());
        }
    }
    Ok(json!({
        "name": name,
        "kind": kind,
        "specs": specs,
        "gear": gear
    }))
}

fn system_path(id: &str, suffix: &str) -> Result<String, String> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err("Invalid saved system ID.".into());
    }
    Ok(format!("/me/systems/{id}{suffix}"))
}

pub(super) fn page(app: &mut NativeApp, ui: &mut egui::Ui) {
    let state = &mut app.system_info;
    let context = ui.ctx().clone();
    state.poll();
    if state.info.is_none() && !state.loading {
        state.load_detected(&context);
    }
    if state.systems.is_none() && !state.systems_loading {
        state.load_saved(&context);
    }
    let detected = state
        .info
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .cloned();

    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.heading(
                RichText::new("My system")
                    .size(28.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.label(
                RichText::new("Detected hardware and systems saved to your account.")
                    .size(13.0)
                    .color(MUTED),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(!state.loading, egui::Button::new("Refresh hardware"))
                .clicked()
            {
                state.load_detected(&context);
            }
        });
    });
    if state.loading {
        ui.add_space(14.0);
        ui.label(RichText::new("Detecting system…").color(MUTED));
    }
    match &state.info {
        Some(Ok(info)) => render_detected(ui, info),
        Some(Err(error)) => {
            ui.add_space(14.0);
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        None if !state.loading => {
            ui.add_space(14.0);
            ui.label(RichText::new("System information has not been loaded.").color(MUTED));
        }
        None => {}
    }

    if let Some(info) = detected.as_ref() {
        ui.add_space(12.0);
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new("Create from this device")
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.create_name)
                            .desired_width(220.0)
                            .hint_text("System name")
                            .char_limit(60),
                    );
                    kind_combo(ui, "create-system-kind", &mut state.create_kind);
                    if ui
                        .add_enabled(
                            !state.mutating,
                            egui::Button::new("Save system").fill(PURPLE),
                        )
                        .clicked()
                    {
                        state.create_system(info, &context);
                    }
                });
                if state.systems_loading {
                    ui.label(RichText::new("Loading your saved systems…").color(MUTED));
                } else if matches!(state.systems.as_ref(), Some(Ok(None))) {
                    ui.label(
                        RichText::new("Sign in from Settings to save systems to your account.")
                            .color(MUTED),
                    );
                }
            });
    }

    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.heading(
            RichText::new("Your saved systems")
                .size(18.0)
                .strong()
                .color(Color32::WHITE),
        );
        if ui
            .add_enabled(
                !state.systems_loading && !state.mutating,
                egui::Button::new("Reload"),
            )
            .clicked()
        {
            state.systems = None;
            state.load_saved(&context);
        }
    });
    match &state.systems {
        Some(Ok(Some(systems))) if systems.is_empty() => {
            ui.label(RichText::new("No saved systems yet.").color(MUTED));
        }
        Some(Ok(Some(systems))) => {
            let systems = systems.clone();
            for saved in systems {
                saved_card(ui, state, &saved, detected.as_ref(), &context);
            }
        }
        Some(Ok(None)) => {
            ui.label(RichText::new("Sign in from Settings to manage saved systems.").color(MUTED));
        }
        Some(Err(error)) => {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        None if state.systems_loading => {
            ui.label(RichText::new("Loading saved systems…").color(MUTED));
        }
        None => {}
    }

    if state.mutating {
        ui.label(RichText::new("Saving system changes…").color(MUTED));
    }
    if let Some(error) = &state.error {
        ui.colored_label(Color32::LIGHT_RED, error);
    }
    if let Some(notice) = &state.notice {
        ui.colored_label(Color32::from_rgb(110, 231, 183), notice);
    }
    if let Some(error) = &state.sync_settings_error {
        ui.colored_label(
            Color32::LIGHT_RED,
            format!("Automatic sync settings: {error}"),
        );
    }
    if state.sync_busy {
        ui.label(RichText::new("Synchronizing saved system…").color(MUTED));
    }
    render_editor(ui, state, &context);
    render_confirmation(state, &context, detected.as_ref());
}

fn render_detected(ui: &mut egui::Ui, info: &crate::system::SystemInfo) {
    ui.add_space(16.0);
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.label(
                RichText::new("Detected hardware")
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.columns(2, |columns| {
                field_card(&mut columns[0], "Operating system", &info.distro);
                field_card(&mut columns[1], "Kernel", &info.kernel);
                field_card(
                    &mut columns[0],
                    "Processor",
                    &join_nonempty(&[&info.cpu_vendor, &info.cpu]),
                );
                field_card(
                    &mut columns[1],
                    "Graphics",
                    &join_nonempty(&[&info.gpu_vendor, &info.gpu_model]),
                );
                field_card(&mut columns[0], "Graphics driver", &info.driver_version);
                field_card(&mut columns[1], "Desktop", &info.desktop);
                field_card(&mut columns[0], "Display server", &info.display_server);
                field_card(&mut columns[1], "Architecture", &info.architecture);
                field_card(
                    &mut columns[0],
                    "Memory",
                    &if info.ram_gb > 0 {
                        format!("{} GB", info.ram_gb)
                    } else {
                        String::new()
                    },
                );
            });
            if !info.gear.is_empty() {
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Connected equipment")
                        .size(11.0)
                        .strong()
                        .color(MUTED),
                );
                for (key, value) in &info.gear {
                    ui.label(format!("{}: {value}", equipment_name(key)));
                }
            }
            if ui.link("Open My system on PenguinDB").clicked() {
                if let Err(error) =
                    crate::system::open_url(format!("{}/profile/system", super::API_BASE))
                {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
            }
        });
}

fn saved_card(
    ui: &mut egui::Ui,
    state: &mut State,
    saved: &SavedSystem,
    detected: Option<&crate::system::SystemInfo>,
    context: &egui::Context,
) {
    ui.add_space(8.0);
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&saved.name).strong().color(Color32::WHITE));
                ui.label(
                    RichText::new(kind_label(&saved.kind))
                        .size(11.0)
                        .color(MUTED),
                );
                if saved.is_default {
                    ui.label(RichText::new("Default").size(11.0).color(PURPLE));
                }
            });
            let summary = [
                json_string(&saved.specs, "cpu"),
                json_string(&saved.specs, "gpuModel"),
                json_string(&saved.specs, "ramGb").map(|ram| format!("{ram} GB")),
                json_string(&saved.specs, "distro"),
            ]
            .into_iter()
            .flatten()
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
            ui.label(
                RichText::new(if summary.is_empty() {
                    "No hardware details"
                } else {
                    &summary
                })
                .size(11.0)
                .color(MUTED),
            );
            ui.horizontal_wrapped(|ui| {
                if state.sync_system_id.as_deref() == Some(&saved.id) {
                    ui.label(
                        RichText::new("Synced with this PC")
                            .size(11.0)
                            .color(PURPLE),
                    );
                }
                if ui
                    .add_enabled(!state.mutating, egui::Button::new("Edit"))
                    .clicked()
                {
                    state.start_edit(saved);
                }
                if detected.is_some() {
                    if ui
                        .add_enabled(!state.mutating, egui::Button::new("Update from this PC"))
                        .clicked()
                    {
                        state.confirmation = Some(Confirmation::UpdateFromThisPc(saved.clone()));
                    }
                }
                let syncing = state.sync_system_id.as_deref() == Some(&saved.id);
                if ui
                    .add_enabled(
                        !state.mutating && !state.sync_busy,
                        egui::Button::new(if syncing {
                            "Stop syncing"
                        } else {
                            "Keep in sync"
                        }),
                    )
                    .clicked()
                {
                    state.toggle_sync(saved, detected, context);
                }
                if !saved.is_default
                    && ui
                        .add_enabled(!state.mutating, egui::Button::new("Make default"))
                        .clicked()
                {
                    state.make_default(saved, context);
                }
                if ui
                    .add_enabled(!state.mutating, egui::Button::new("Delete"))
                    .clicked()
                {
                    state.confirmation = Some(Confirmation::Delete(saved.clone()));
                }
            });
        });
}

fn render_editor(ui: &mut egui::Ui, state: &mut State, context: &egui::Context) {
    let Some(edit) = &mut state.editing else {
        return;
    };
    let mut save = false;
    let mut cancel = false;
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.label(
                RichText::new("Edit saved system")
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.add(
                    egui::TextEdit::singleline(&mut edit.name)
                        .desired_width(220.0)
                        .char_limit(60),
                );
                kind_combo(ui, ("edit-system-kind", &edit.id), &mut edit.kind);
            });
            ui.columns(2, |columns| {
                edit_text(&mut columns[0], "Distribution", &mut edit.info.distro);
                edit_text(&mut columns[1], "Kernel", &mut edit.info.kernel);
                edit_text(&mut columns[0], "CPU vendor", &mut edit.info.cpu_vendor);
                edit_text(&mut columns[1], "CPU", &mut edit.info.cpu);
                edit_text(&mut columns[0], "GPU model", &mut edit.info.gpu_model);
                edit_text(&mut columns[1], "GPU vendor", &mut edit.info.gpu_vendor);
                edit_text(&mut columns[0], "Driver", &mut edit.info.driver_version);
                edit_text(
                    &mut columns[1],
                    "Desktop environment",
                    &mut edit.info.desktop,
                );
                edit_text(&mut columns[0], "Architecture", &mut edit.info.architecture);
                edit_text(
                    &mut columns[1],
                    "Display server",
                    &mut edit.info.display_server,
                );
                columns[0].horizontal(|ui| {
                    ui.label("RAM (GB)");
                    ui.add(egui::DragValue::new(&mut edit.info.ram_gb).range(0..=4096));
                });
            });
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !state.mutating,
                        egui::Button::new("Save changes").fill(PURPLE),
                    )
                    .clicked()
                {
                    save = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });
    if cancel {
        state.editing = None;
    } else if save {
        state.save_edit(context);
    }
}

fn render_confirmation(
    state: &mut State,
    context: &egui::Context,
    detected: Option<&crate::system::SystemInfo>,
) {
    let Some(action) = state.confirmation.clone() else {
        return;
    };
    let mut confirm = false;
    let mut cancel = false;
    egui::Window::new(match action {
        Confirmation::Delete(_) => "Delete saved system?",
        Confirmation::UpdateFromThisPc(_) => "Update saved system?",
    })
    .collapsible(false)
    .resizable(false)
    .show(context, |ui| {
        match &action {
            Confirmation::Delete(saved) => {
                ui.label(format!("Delete “{}” from your account?", saved.name));
            }
            Confirmation::UpdateFromThisPc(saved) => {
                ui.label(format!(
                    "Replace the saved hardware details for “{}” with this computer?",
                    saved.name
                ));
            }
        }
        ui.horizontal(|ui| {
            if ui.button("Confirm").clicked() {
                confirm = true;
            }
            if ui.button("Cancel").clicked() {
                cancel = true;
            }
        });
    });
    if cancel {
        state.confirmation = None;
    } else if confirm {
        state.confirmation = None;
        match action {
            Confirmation::Delete(saved) => state.delete(&saved, context),
            Confirmation::UpdateFromThisPc(saved) => {
                if let Some(info) = detected {
                    state.update_from_pc(&saved, info, context);
                } else {
                    state.error = Some("Detected system information is unavailable.".into());
                }
            }
        }
    }
}

fn kind_combo(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    selected: &mut String,
) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(kind_label(selected))
        .show_ui(ui, |ui| {
            for (value, label) in SYSTEM_KINDS {
                ui.selectable_value(selected, value.to_string(), label);
            }
        });
}

fn kind_label(kind: &str) -> &str {
    SYSTEM_KINDS
        .iter()
        .find(|(value, _)| *value == kind)
        .map_or(kind, |(_, label)| label)
}

fn edit_text(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(
            egui::TextEdit::singleline(value)
                .desired_width(f32::INFINITY)
                .char_limit(200),
        );
    });
}

fn json_string(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(|value| {
        value
            .as_str()
            .map(str::to_string)
            .or_else(|| value.as_u64().map(|number| number.to_string()))
    })
}

fn field_card(ui: &mut egui::Ui, label: &str, value: &str) {
    Frame::new()
        .fill(Color32::from_rgb(12, 17, 28))
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(11.0).color(MUTED));
            ui.label(
                RichText::new(if value.is_empty() {
                    "Not detected"
                } else {
                    value
                })
                .size(13.0)
                .color(Color32::WHITE),
            );
        });
}

fn join_nonempty(values: &[&str]) -> String {
    values
        .iter()
        .filter(|value| !value.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

fn equipment_name(key: &str) -> String {
    key.split('_')
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_accept_string_ram_and_preserve_unrecognized_saved_specs() {
        let saved: SavedSystem = serde_json::from_value(json!({
            "id": "system-1",
            "name": "My PC",
            "kind": "desktop",
            "default": true,
            "specs": {
                "cpu": "Old CPU",
                "ramGb": "16",
                "cpuFeatures": ["avx2"]
            },
            "gear": {"gamepad": "Controller"}
        }))
        .unwrap();
        let mut info = system_info_from_saved(&saved).unwrap();
        assert_eq!(info.ram_gb, 16);
        info.gear = saved.gear.clone();
        assert_eq!(info.gear["gamepad"], "Controller");
        info.cpu = "New CPU".into();

        let body = system_payload("Renamed PC", "desktop", &info, Some(&saved.specs)).unwrap();
        assert_eq!(body["specs"]["cpu"], "New CPU");
        assert_eq!(body["specs"]["ramGb"], 16);
        assert_eq!(body["specs"]["cpuFeatures"], json!(["avx2"]));
        assert_eq!(body["gear"]["gamepad"], "Controller");
        assert!(body["specs"].get("gear").is_none());
    }

    #[test]
    fn saved_system_routes_reject_path_injection() {
        assert_eq!(
            system_path("550e8400-e29b-41d4-a716-446655440000", "/default").unwrap(),
            "/me/systems/550e8400-e29b-41d4-a716-446655440000/default"
        );
        assert!(system_path("../other", "").is_err());
    }

    #[test]
    fn automatic_sync_updates_hardware_without_overwriting_equipment_or_extra_specs() {
        let saved: SavedSystem = serde_json::from_value(json!({
            "id": "system-1",
            "name": "My PC",
            "kind": "desktop",
            "default": true,
            "specs": {
                "distro": "Old Linux",
                "cpu": "Saved CPU",
                "ramGb": 32,
                "cpuFeatures": ["avx2"]
            },
            "gear": {
                "gamepad": "My controller",
                "storage": ""
            }
        }))
        .unwrap();
        let detected = crate::system::SystemInfo {
            distro: "New Linux".into(),
            gear: BTreeMap::from([
                ("gamepad".into(), "Detected controller".into()),
                ("storage".into(), "Detected SSD".into()),
            ]),
            ..Default::default()
        };

        let body = sync_payload(&saved, &detected).unwrap().unwrap();
        assert_eq!(body["specs"]["distro"], "New Linux");
        assert_eq!(body["specs"]["cpu"], "Saved CPU");
        assert_eq!(body["specs"]["ramGb"], 32);
        assert_eq!(body["specs"]["cpuFeatures"], json!(["avx2"]));
        assert_eq!(body["gear"]["gamepad"], "My controller");
        assert_eq!(body["gear"]["storage"], "Detected SSD");

        let updated: SavedSystem = serde_json::from_value(json!({
            "id": saved.id,
            "name": saved.name,
            "kind": saved.kind,
            "default": saved.is_default,
            "specs": body["specs"],
            "gear": body["gear"]
        }))
        .unwrap();
        assert!(sync_payload(&updated, &detected).unwrap().is_none());
    }
}

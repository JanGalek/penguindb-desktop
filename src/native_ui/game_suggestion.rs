use super::components;
use crate::matching::{MatchedGame, TitleCheck};
use eframe::egui;
use std::sync::mpsc::{self, Receiver, Sender};

#[derive(Default)]
struct Draft {
    title: String,
    url: String,
    notes: String,
    force: bool,
}

impl Draft {
    fn body(&self, checked: Option<&(String, TitleCheck)>) -> Result<serde_json::Value, String> {
        let title = self.title.trim();
        if title.is_empty() || title.chars().count() > 150 {
            return Err("Enter a game title (up to 150 characters).".into());
        }
        if self.url.trim().len() > 500 || self.notes.trim().chars().count() > 1000 {
            return Err("The link or note is too long.".into());
        }
        let check = checked
            .filter(|(checked_title, _)| checked_title == title)
            .map(|(_, check)| check)
            .ok_or("Check this title before submitting a suggestion.")?;
        if !check.can_suggest || check.games.iter().any(|game| game.exact) {
            return Err("This game already exists. Link an existing game instead.".into());
        }
        if check.requires_confirmation && !self.force {
            return Err("Link a similar game or confirm that this is a different game.".into());
        }
        Ok(serde_json::json!({
            "title": title, "url": self.url.trim(), "notes": self.notes.trim(),
            "force": check.requires_confirmation && self.force,
        }))
    }
}

enum Task {
    Checked(u64, String, Result<TitleCheck, String>),
    Sent(u64, Result<(), String>),
}

pub(super) enum Action {
    Link(String, String, MatchedGame),
    Settings,
}

pub(super) struct State {
    open: bool,
    generation: u64,
    launcher: String,
    id: String,
    draft: Draft,
    checked: Option<(String, TitleCheck)>,
    checking: bool,
    sending: bool,
    sent: bool,
    error: Option<String>,
    tx: Sender<Task>,
    rx: Receiver<Task>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            open: false,
            generation: 0,
            launcher: String::new(),
            id: String::new(),
            draft: Draft::default(),
            checked: None,
            checking: false,
            sending: false,
            sent: false,
            error: None,
            tx,
            rx,
        }
    }
}

impl State {
    pub(super) fn open(
        &mut self,
        launcher: String,
        id: String,
        title: String,
        nonsteam: bool,
        check: TitleCheck,
        context: &egui::Context,
    ) {
        if self.sending {
            self.error =
                Some("A game suggestion is already being sent. Wait for it to finish.".into());
            context.request_repaint();
            return;
        }
        self.generation += 1;
        self.draft = Draft {
            title: title.clone(),
            url: steam_url(&launcher, &id, nonsteam),
            ..Default::default()
        };
        self.launcher = launcher;
        self.id = id;
        self.checked = Some((title, check));
        self.checking = false;
        self.sending = false;
        self.sent = false;
        self.error = None;
        self.open = true;
        context.request_repaint();
    }

    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    fn title_changed(&mut self) {
        self.checked = None;
        self.draft.force = false;
        self.error = None;
    }

    fn finish(&mut self, task: Task) {
        match task {
            Task::Checked(generation, title, result) if generation == self.generation => {
                self.checking = false;
                match result {
                    Ok(check) => {
                        self.checked = Some((title, check));
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            Task::Sent(generation, result) if generation == self.generation => {
                self.sending = false;
                match result {
                    Ok(()) => {
                        self.sent = true;
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            _ => {}
        }
    }

    pub(super) fn render(&mut self, context: &egui::Context) -> Option<Action> {
        while let Ok(task) = self.rx.try_recv() {
            self.finish(task);
        }
        if !self.open {
            return None;
        }
        let mut open = true;
        let mut close = false;
        let mut check_requested = false;
        let mut send = false;
        let mut selected = None;
        let mut settings = false;
        let mut window = components::dialog(context, "Suggest game")
            .collapsible(false)
            .vscroll(true)
            .max_width((context.content_rect().width() - 48.0).max(240.0))
            .max_height((context.content_rect().height() - 48.0).max(240.0))
            .default_width(580.0);
        if !self.sending {
            window = window.open(&mut open);
        }
        window.show(context, |ui| {
            if self.sent {
                components::status_message(ui, "Thank you! Your suggestion will be reviewed.", components::StatusKind::Success);
            } else {
                ui.label("First check the title and link an existing game if appropriate. New suggestions join the same moderation queue as the web form.");
                ui.add_space(8.0);
                ui.add_enabled_ui(!self.checking && !self.sending, |ui| {
                    ui.label("Game title");
                    if ui.add(egui::TextEdit::singleline(&mut self.draft.title)
                        .char_limit(150).desired_width(ui.available_width())).changed() {
                        self.title_changed();
                    }
                    if ui.add_enabled(!self.draft.title.trim().is_empty(),
                        egui::Button::new("Check title")).clicked() { check_requested = true; }
                    ui.label("Link to the game (optional)");
                    ui.add(egui::TextEdit::singleline(&mut self.draft.url)
                        .desired_width(ui.available_width()).hint_text("Steam, GOG or official website"));
                    ui.label("Note (optional)");
                    ui.add(egui::TextEdit::multiline(&mut self.draft.notes)
                        .char_limit(1000).desired_rows(3).desired_width(ui.available_width()));
                    if let Some((_, check)) = &self.checked {
                        ui.separator();
                        if check.games.is_empty() { ui.label("No matching database games found."); }
                        egui::ScrollArea::vertical().id_salt("suggest-game-candidates")
                            .max_height(180.0).show(ui, |ui| {
                            for candidate in &check.games {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(&candidate.game.title);
                                    if candidate.exact { ui.label("Exact / alternative title"); }
                                    if ui.button("Link this game").clicked() {
                                        selected = Some(candidate.game.clone());
                                    }
                                });
                            }
                        });
                        if check.requires_confirmation {
                            ui.checkbox(&mut self.draft.force, "It is a different game, suggest it anyway");
                        }
                        if !check.can_suggest {
                            ui.label("This title already exists. Link it instead of creating a duplicate.");
                        }
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Sign in from Settings before submitting.").small().color(super::MUTED));
                    let validation = self.draft.body(self.checked.as_ref());
                    if let Err(error) = &validation {
                        ui.label(egui::RichText::new(error).small().color(super::MUTED));
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(validation.is_ok(),
                            components::primary_button("Send suggestion")).clicked() { send = true; }
                        if ui.button("Open Settings").clicked() { settings = true; }
                    });
                });
                if self.checking { components::loading_message(ui, "Checking the title…"); }
                if self.sending { components::loading_message(ui, "Sending suggestion…"); }
            }
            if let Some(error) = &self.error {
                components::status_message(ui, error, components::StatusKind::Error);
            }
            if ui.add_enabled(!self.sending, egui::Button::new("Close")).clicked() { close = true; }
        });
        self.open = open && !close && selected.is_none() && !settings;
        if !self.open {
            context.request_repaint();
        }
        if check_requested {
            self.generation += 1;
            self.checking = true;
            self.checked = None;
            self.draft.force = false;
            self.error = None;
            let generation = self.generation;
            let title = self.draft.title.trim().to_string();
            let sender = self.tx.clone();
            let worker_context = context.clone();
            std::thread::spawn(move || {
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|error| error.to_string())
                    .and_then(|runtime| runtime.block_on(crate::matching::check_title(&title)));
                let _ = sender.send(Task::Checked(generation, title, result));
                worker_context.request_repaint();
            });
            context.request_repaint();
        }
        if send {
            match self.draft.body(self.checked.as_ref()) {
                Err(error) => self.error = Some(error),
                Ok(body) => {
                    self.sending = true;
                    self.error = None;
                    let generation = self.generation;
                    let sender = self.tx.clone();
                    let worker_context = context.clone();
                    std::thread::spawn(move || {
                        let result = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                            .map_err(|error| error.to_string())
                            .and_then(|runtime| {
                                runtime.block_on(async {
                                    let token = crate::credentials::load_token()?
                                        .ok_or("Sign in from Settings before suggesting a game.")?;
                                    crate::api::request(
                                        reqwest::Method::POST,
                                        super::API_BASE.to_string(),
                                        "/game-requests".into(),
                                        Some(token),
                                        Some(body),
                                    )
                                    .await
                                    .map(|_| ())
                                })
                            });
                        let _ = sender.send(Task::Sent(generation, result));
                        worker_context.request_repaint();
                    });
                    context.request_repaint();
                }
            }
        }
        if settings {
            Some(Action::Settings)
        } else {
            selected.map(|game| Action::Link(self.launcher.clone(), self.id.clone(), game))
        }
    }
}

fn steam_url(launcher: &str, id: &str, nonsteam: bool) -> String {
    if launcher == "steam"
        && !nonsteam
        && !id.is_empty()
        && id.len() <= 10
        && id.bytes().all(|byte| byte.is_ascii_digit())
    {
        format!("https://store.steampowered.com/app/{id}")
    } else {
        String::new()
    }
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/game_suggestion.rs"]
mod tests;

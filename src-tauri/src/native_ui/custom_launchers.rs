use super::{MUTED, PANEL, PURPLE};
use crate::custom::{CustomGame, CustomLauncher};
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

enum TaskResult {
    Loaded(Result<Vec<CustomLauncher>, String>),
    Changed(Result<(), String>),
    PrefixTool(String, Result<Option<i32>, String>),
}

struct GameEditor {
    game: CustomGame,
    env: String,
    wrappers: String,
    index: Option<usize>,
    error: Option<String>,
}

struct LauncherEditor {
    launcher: CustomLauncher,
    game: Option<GameEditor>,
    error: Option<String>,
}

pub(super) struct State {
    tx: Sender<TaskResult>,
    rx: Receiver<TaskResult>,
    launchers: Option<Result<Vec<CustomLauncher>, String>>,
    editor: Option<LauncherEditor>,
    pending_delete: Option<String>,
    busy: bool,
    notice: Option<(String, bool)>,
    prefix_busy: Option<String>,
    prefix_notice: Option<(String, bool)>,
    winetricks_verbs: HashMap<String, String>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            launchers: None,
            editor: None,
            pending_delete: None,
            busy: false,
            notice: None,
            prefix_busy: None,
            prefix_notice: None,
            winetricks_verbs: HashMap::new(),
        }
    }
}

impl State {
    fn refresh(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(crate::custom::custom_list()));
            let _ = tx.send(TaskResult::Loaded(result));
        });
    }

    fn save(&mut self, launcher: CustomLauncher) {
        self.busy = true;
        self.notice = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(crate::custom::custom_save(launcher)));
            let _ = tx.send(TaskResult::Changed(result));
        });
    }

    fn delete(&mut self, id: String) {
        self.busy = true;
        self.notice = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(crate::custom::custom_delete(id)));
            let _ = tx.send(TaskResult::Changed(result));
        });
    }

    fn run_prefix_tool(
        &mut self,
        key: String,
        env: Vec<(String, String)>,
        tool: String,
        verbs: Vec<String>,
    ) {
        self.prefix_busy = Some(key.clone());
        self.prefix_notice = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::installer::prefix_tool(env, tool, verbs))
                });
            let _ = tx.send(TaskResult::PrefixTool(key, result));
        });
    }

    fn poll(&mut self, context: &egui::Context) -> bool {
        let mut should_refresh = false;
        let mut changed = false;
        while let Ok(result) = self.rx.try_recv() {
            match result {
                TaskResult::Loaded(Ok(launchers)) => {
                    self.busy = false;
                    self.launchers = Some(Ok(launchers));
                }
                TaskResult::Loaded(Err(error)) => {
                    self.busy = false;
                    self.launchers = Some(Err(error));
                }
                TaskResult::Changed(Ok(())) => {
                    self.busy = false;
                    self.notice = Some(("Changes saved.".into(), true));
                    should_refresh = true;
                    changed = true;
                }
                TaskResult::Changed(Err(error)) => {
                    self.busy = false;
                    self.notice = Some((error, false));
                }
                TaskResult::PrefixTool(key, result) => {
                    self.prefix_busy = None;
                    self.prefix_notice = Some(match result {
                        Ok(Some(code)) if code != 0 => {
                            (format!("{key}: tool exited with code {code}."), false)
                        }
                        Ok(_) => (format!("{key}: tool finished."), true),
                        Err(error) => (format!("{key}: {error}"), false),
                    });
                }
            }
        }
        if should_refresh {
            self.refresh();
        }
        if self.launchers.is_none() && !self.busy {
            self.refresh();
        }
        if self.busy || self.prefix_busy.is_some() {
            context.request_repaint_after(std::time::Duration::from_millis(100));
        }
        changed
    }
}

pub(super) fn page(state: &mut State, ui: &mut egui::Ui) -> bool {
    let context = ui.ctx().clone();
    let changed = state.poll(&context);

    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.heading(
                RichText::new("Custom launchers")
                    .size(28.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.label(
                RichText::new("Create launchers and add games with custom commands.")
                    .size(13.0)
                    .color(MUTED),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(!state.busy, egui::Button::new("Refresh"))
                .clicked()
            {
                state.refresh();
            }
            if ui
                .add_enabled(!state.busy, egui::Button::new("Add launcher").fill(PURPLE))
                .clicked()
            {
                state.editor = Some(LauncherEditor {
                    launcher: CustomLauncher {
                        id: format!("custom-{}", timestamp()),
                        ..Default::default()
                    },
                    game: None,
                    error: None,
                });
            }
        });
    });

    if state.busy {
        ui.add_space(12.0);
        ui.label(RichText::new("Working…").color(MUTED));
    }
    if let Some((notice, success)) = &state.notice {
        ui.add_space(8.0);
        ui.label(RichText::new(notice).color(if *success {
            Color32::from_rgb(110, 231, 183)
        } else {
            Color32::LIGHT_RED
        }));
    }

    let launchers_result = state.launchers.clone();
    let mut prefix_request = None;
    match launchers_result {
        None => {
            ui.add_space(20.0);
            ui.label(RichText::new("Loading custom launchers…").color(MUTED));
        }
        Some(Err(error)) => {
            ui.add_space(20.0);
            ui.label(
                RichText::new(format!("Could not load custom launchers: {error}"))
                    .color(Color32::LIGHT_RED),
            );
        }
        Some(Ok(launchers)) if launchers.is_empty() => {
            ui.add_space(20.0);
            ui.label(RichText::new("No custom launchers yet.").color(MUTED));
        }
        Some(Ok(launchers)) => {
            ui.add_space(16.0);
            for launcher in &launchers {
                Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, Color32::from_rgb(38, 48, 65)))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(&launcher.name).strong().color(Color32::WHITE),
                                );
                                ui.label(
                                    RichText::new(format!("{} games", launcher.games.len()))
                                        .size(11.0)
                                        .color(MUTED),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_enabled(!state.busy, egui::Button::new("Delete"))
                                        .clicked()
                                    {
                                        state.pending_delete = Some(launcher.id.clone());
                                    }
                                    if ui
                                        .add_enabled(!state.busy, egui::Button::new("Edit"))
                                        .clicked()
                                    {
                                        state.editor = Some(LauncherEditor {
                                            launcher: launcher.clone(),
                                            game: None,
                                            error: None,
                                        });
                                    }
                                },
                            );
                        });
                        ui.collapsing("Games and Wine prefix tools", |ui| {
                            if launcher.games.is_empty() {
                                ui.label(RichText::new("No games added.").size(11.0).color(MUTED));
                            }
                            for game in &launcher.games {
                                let key = format!("{}/{}", launcher.id, game.id);
                                let prefix = game
                                    .env
                                    .iter()
                                    .find(|(name, _)| {
                                        name == "WINEPREFIX" || name == "STEAM_COMPAT_DATA_PATH"
                                    })
                                    .map(|(_, value)| value.clone());
                                ui.separator();
                                ui.label(
                                    RichText::new(format!("{} · {}", game.title, game.id))
                                        .color(Color32::WHITE),
                                );
                                if let Some(prefix) = prefix {
                                    ui.label(
                                        RichText::new(format!("Prefix: {prefix}"))
                                            .size(10.0)
                                            .color(MUTED),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        let enabled = state.prefix_busy.is_none();
                                        if ui
                                            .add_enabled(enabled, egui::Button::new("winecfg"))
                                            .clicked()
                                        {
                                            prefix_request = Some((
                                                key.clone(),
                                                game.env.clone(),
                                                "winecfg".into(),
                                                Vec::new(),
                                            ));
                                        }
                                        if ui
                                            .add_enabled(
                                                enabled,
                                                egui::Button::new("Restart prefix"),
                                            )
                                            .clicked()
                                        {
                                            prefix_request = Some((
                                                key.clone(),
                                                game.env.clone(),
                                                "wineboot".into(),
                                                Vec::new(),
                                            ));
                                        }
                                        let verbs =
                                            state.winetricks_verbs.entry(key.clone()).or_default();
                                        ui.add(
                                            egui::TextEdit::singleline(verbs)
                                                .hint_text("winetricks verbs")
                                                .desired_width(180.0),
                                        );
                                        if ui
                                            .add_enabled(
                                                enabled,
                                                egui::Button::new("Install verbs"),
                                            )
                                            .clicked()
                                        {
                                            let verbs = verbs
                                                .split_whitespace()
                                                .map(str::to_owned)
                                                .collect();
                                            prefix_request = Some((
                                                key.clone(),
                                                game.env.clone(),
                                                "winetricks".into(),
                                                verbs,
                                            ));
                                        }
                                    });
                                } else {
                                    ui.label(
                                        RichText::new(
                                            "No Wine prefix is configured for this game.",
                                        )
                                        .size(11.0)
                                        .color(MUTED),
                                    );
                                }
                            }
                        });
                    });
                ui.add_space(8.0);
            }
        }
    }
    if let Some((key, env, tool, verbs)) = prefix_request {
        state.run_prefix_tool(key, env, tool, verbs);
    }
    if let Some((notice, success)) = &state.prefix_notice {
        ui.add_space(8.0);
        ui.label(RichText::new(notice).color(if *success {
            Color32::from_rgb(110, 231, 183)
        } else {
            Color32::LIGHT_RED
        }));
    }

    let mut save_request = None;
    if let Some(mut editor) = state.editor.take() {
        let mut open = true;
        let mut close_requested = false;
        egui::Window::new("Edit custom launcher")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .show(&context, |ui| {
                ui.label(
                    RichText::new(format!("ID: {}", editor.launcher.id))
                        .size(11.0)
                        .color(MUTED),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut editor.launcher.name)
                        .hint_text("Launcher name")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Games").strong());
                    if ui.button("Add game").clicked() {
                        editor.game = Some(new_game_editor());
                    }
                });
                if editor.launcher.games.is_empty() {
                    ui.label(RichText::new("No games added.").size(12.0).color(MUTED));
                }
                let mut edit_game = None;
                let mut remove_game = None;
                for (index, game) in editor.launcher.games.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("{}  ·  {}", game.title, game.id));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Remove").clicked() {
                                remove_game = Some(index);
                            }
                            if ui.button("Edit").clicked() {
                                edit_game = Some(index);
                            }
                        });
                    });
                }
                if let Some(index) = remove_game {
                    editor.launcher.games.remove(index);
                }
                if let Some(index) = edit_game {
                    editor.game = Some(game_editor(&editor.launcher.games[index], index));
                }
                if let Some(error) = &editor.error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!state.busy, egui::Button::new("Save launcher").fill(PURPLE))
                        .clicked()
                    {
                        match crate::custom::validate_custom_launcher(&editor.launcher) {
                            Ok(()) => save_request = Some(editor.launcher.clone()),
                            Err(error) => editor.error = Some(error),
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        close_requested = true;
                    }
                });
            });
        if close_requested {
            open = false;
        }

        if let Some(mut game) = editor.game.take() {
            let mut game_open = true;
            let mut close_game_requested = false;
            let mut save_game = false;
            egui::Window::new(if game.index.is_some() {
                "Edit game"
            } else {
                "Add game"
            })
            .open(&mut game_open)
            .collapsible(false)
            .resizable(true)
            .default_width(520.0)
            .show(&context, |ui| {
                ui.label("Game ID");
                ui.text_edit_singleline(&mut game.game.id);
                ui.label("Title");
                ui.text_edit_singleline(&mut game.game.title);
                ui.label("Command");
                ui.add(
                    egui::TextEdit::multiline(&mut game.game.command)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                ui.label("Working directory");
                ui.text_edit_singleline(&mut game.game.cwd);
                ui.label("Cover URL or path");
                ui.text_edit_singleline(&mut game.game.cover);
                ui.label("Environment variables (KEY=VALUE, one per line)");
                ui.add(
                    egui::TextEdit::multiline(&mut game.env)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                ui.label("Wrapper commands (one per line)");
                ui.add(
                    egui::TextEdit::multiline(&mut game.wrappers)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
                ui.label("Arguments");
                ui.text_edit_singleline(&mut game.game.args);
                if let Some(error) = &game.error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                ui.horizontal(|ui| {
                    if ui.button("Save game").clicked() {
                        save_game = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close_game_requested = true;
                    }
                });
            });
            if close_game_requested {
                game_open = false;
            }
            if save_game {
                match parse_game(&game) {
                    Ok(parsed) => match game.index {
                        Some(index) => editor.launcher.games[index] = parsed,
                        None => editor.launcher.games.push(parsed),
                    },
                    Err(error) => game.error = Some(error),
                }
            }
            if game_open {
                editor.game = Some(game);
            }
        }
        if open {
            state.editor = Some(editor);
        }
    }
    if let Some(launcher) = save_request {
        state.editor = None;
        state.save(launcher);
    }

    if let Some(id) = state.pending_delete.clone() {
        let mut open = true;
        let mut close_requested = false;
        egui::Window::new("Delete custom launcher?")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(&context, |ui| {
                ui.label("This removes the launcher and its game entries.");
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !state.busy,
                            egui::Button::new("Delete").fill(Color32::from_rgb(185, 28, 28)),
                        )
                        .clicked()
                    {
                        state.pending_delete = None;
                        state.delete(id.clone());
                        close_requested = true;
                    }
                    if ui.button("Cancel").clicked() {
                        state.pending_delete = None;
                        close_requested = true;
                    }
                });
            });
        if close_requested {
            open = false;
        }
        if !open {
            state.pending_delete = None;
        }
    }
    changed
}

fn new_game_editor() -> GameEditor {
    GameEditor {
        game: CustomGame {
            id: format!("game-{}", timestamp()),
            ..Default::default()
        },
        env: String::new(),
        wrappers: String::new(),
        index: None,
        error: None,
    }
}

fn game_editor(game: &CustomGame, index: usize) -> GameEditor {
    GameEditor {
        game: game.clone(),
        env: game
            .env
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("\n"),
        wrappers: game.wrappers.join("\n"),
        index: Some(index),
        error: None,
    }
}

fn parse_game(editor: &GameEditor) -> Result<CustomGame, String> {
    let mut game = editor.game.clone();
    game.env = editor
        .env
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            line.split_once('=')
                .map(|(key, value)| (key.trim().to_owned(), value.to_owned()))
                .ok_or_else(|| format!("Environment variable must use KEY=VALUE: {line}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    game.wrappers = editor
        .wrappers
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    Ok(game)
}

fn timestamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_editor_parses_environment_and_wrapper_lines() {
        let editor = GameEditor {
            game: CustomGame::default(),
            env: "WINEPREFIX=/games/prefix\nAPP_ARGS=one=two".into(),
            wrappers: "gamemoderun\n mangohud ".into(),
            index: None,
            error: None,
        };

        let game = parse_game(&editor).unwrap();
        assert_eq!(
            game.env,
            vec![
                ("WINEPREFIX".into(), "/games/prefix".into()),
                ("APP_ARGS".into(), "one=two".into())
            ]
        );
        assert_eq!(game.wrappers, vec!["gamemoderun", "mangohud"]);
    }

    #[test]
    fn game_editor_rejects_malformed_environment_lines() {
        let editor = GameEditor {
            game: CustomGame::default(),
            env: "WINEPREFIX=/games/prefix\nNOT_AN_ASSIGNMENT".into(),
            wrappers: String::new(),
            index: None,
            error: None,
        };

        assert!(parse_game(&editor)
            .err()
            .is_some_and(|error| error.contains("KEY=VALUE")));
    }
}

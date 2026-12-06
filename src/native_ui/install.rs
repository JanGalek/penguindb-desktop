use super::{Color32, CornerRadius, Frame, Margin, NativeApp, RichText, MUTED, PANEL, PURPLE};
use crate::installer::{InstallOutcome, InstallPlan};
use crate::profiles::EnvironmentProfile;
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

const INSTALLED_LAUNCHER_ID: &str = "installed";

#[derive(Clone)]
struct RunnerChoice {
    name: String,
    path: String,
    proton: bool,
    launcher: String,
}

enum Task {
    Runners(Result<Vec<RunnerChoice>, String>),
    Installer(Result<(InstallOutcome, String, Option<EnvironmentProfile>), String>),
    Added(Result<AddResult, String>),
}

struct AddResult {
    message: String,
    assignment: Option<(String, String)>,
}

pub(super) struct State {
    installer_path: String,
    title: String,
    games_root: String,
    runner_path: String,
    profile_id: String,
    program_path: String,
    runners: Option<Result<Vec<RunnerChoice>, String>>,
    loading_runners: bool,
    running: bool,
    adding: bool,
    install_plan: Option<InstallPlan>,
    installed_title: String,
    installed_profile: Option<EnvironmentProfile>,
    notice: Option<Result<String, String>>,
    assignment: Option<(String, String)>,
    tx: Sender<Task>,
    rx: Receiver<Task>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            installer_path: String::new(),
            title: String::new(),
            games_root: "~/Games".into(),
            runner_path: String::new(),
            profile_id: String::new(),
            program_path: String::new(),
            runners: None,
            loading_runners: false,
            running: false,
            adding: false,
            install_plan: None,
            installed_title: String::new(),
            installed_profile: None,
            notice: None,
            assignment: None,
            tx,
            rx,
        }
    }
}

impl State {
    fn load_runners(&mut self, context: &egui::Context) {
        self.loading_runners = true;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(crate::runners::list_runners()))
                .map(|dirs| {
                    dirs.into_iter()
                        .filter(|dir| dir.kind == "wine" || dir.kind == "proton")
                        .flat_map(|dir| {
                            let proton = dir.kind == "proton";
                            dir.runners.into_iter().map(move |runner| RunnerChoice {
                                name: runner.name,
                                path: runner.path,
                                proton,
                                launcher: dir.label.to_string(),
                            })
                        })
                        .collect()
                });
            let _ = sender.send(Task::Runners(result));
            context.request_repaint();
        });
    }

    fn run_installer(&mut self, profile: Option<EnvironmentProfile>, context: &egui::Context) {
        let installer = self.installer_path.trim().to_string();
        let title = self.title.trim().to_string();
        let root = self.games_root.trim().trim_end_matches('/').to_string();
        if !supported_windows_file(&installer) {
            self.notice = Some(Err(
                "Choose a Windows installer file (.exe, .msi, .bat or .lnk).".into(),
            ));
            return;
        }
        let folder = format!("{root}/{}", folder_name(&title));
        let runner = self.runner_path.clone();
        let (runner_dir, proton) = self
            .runners
            .as_ref()
            .and_then(|result| result.as_ref().ok())
            .and_then(|runners| runners.iter().find(|item| item.path == runner))
            .map_or_else(
                || (String::new(), false),
                |runner| (runner.path.clone(), runner.proton),
            );
        let env = match profile.as_ref() {
            Some(profile) => match crate::profiles::ProfileStore::setup(profile, "installer") {
                Ok(setup) => setup.env,
                Err(error) => {
                    self.notice = Some(Err(error));
                    return;
                }
            },
            None => Vec::new(),
        };
        let request = crate::installer::InstallRequest {
            installer,
            runner_dir,
            proton,
            folder,
            env,
        };
        let sender = self.tx.clone();
        let context = context.clone();
        self.running = true;
        self.notice = None;
        self.install_plan = None;
        self.program_path.clear();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(crate::installer::run_installer(request)))
                .map(|outcome| (outcome, title, profile));
            let _ = sender.send(Task::Installer(result));
            context.request_repaint();
        });
    }

    fn add_game(&mut self, context: &egui::Context) {
        let Some(plan) = self.install_plan.clone() else {
            return;
        };
        let title = self.installed_title.clone();
        let program = expand_home(self.program_path.trim());
        if !supported_windows_file(&program.display().to_string()) {
            self.notice = Some(Err(
                "Choose a Windows game program (.exe, .msi, .bat or .lnk).".into(),
            ));
            return;
        }
        let profile = self.installed_profile.clone();
        let sender = self.tx.clone();
        let context = context.clone();
        self.adding = true;
        self.notice = None;
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(async move {
                        if !program.is_file() {
                            return Err(format!("{} is not a file.", program.display()));
                        }
                        let launchers = crate::custom::custom_list().await?;
                        let mut launcher = launchers
                            .into_iter()
                            .find(|launcher| launcher.id == INSTALLED_LAUNCHER_ID)
                            .unwrap_or_else(|| crate::custom::CustomLauncher {
                                id: INSTALLED_LAUNCHER_ID.into(),
                                name: "Installed with PenguinDB".into(),
                                games: Vec::new(),
                            });
                        let base_id = game_id(&title);
                        let mut id = base_id.clone();
                        let mut suffix = 2;
                        while launcher.games.iter().any(|game| game.id == id) {
                            id = format!("{base_id}-{suffix}");
                            suffix += 1;
                        }
                        let setup = profile
                            .as_ref()
                            .map(|profile| crate::profiles::ProfileStore::setup(profile, &id))
                            .transpose()?;
                        let command = format!(
                            "{} {}",
                            plan.runner_command,
                            crate::installer::quote(&program.display().to_string())
                        );
                        let cwd = program
                            .parent()
                            .map(|path| path.display().to_string())
                            .unwrap_or_default();
                        launcher.games.push(crate::custom::CustomGame {
                            id: id.clone(),
                            title: title.clone(),
                            command,
                            cwd,
                            cover: String::new(),
                            env: plan.env,
                            wrappers: setup
                                .as_ref()
                                .map_or_else(Vec::new, |setup| setup.wrappers.clone()),
                            args: setup
                                .as_ref()
                                .map_or_else(String::new, |setup| setup.args.clone()),
                        });
                        crate::custom::custom_save(launcher).await?;
                        let assignment = profile.map(|profile| {
                            (format!("custom-{INSTALLED_LAUNCHER_ID}:{id}"), profile.id)
                        });
                        Ok(AddResult {
                            message: format!("{title} was added to the custom launcher."),
                            assignment,
                        })
                    })
                });
            let _ = sender.send(Task::Added(result));
            context.request_repaint();
        });
    }

    fn poll(&mut self) {
        while let Ok(task) = self.rx.try_recv() {
            match task {
                Task::Runners(result) => {
                    self.runners = Some(result);
                    self.loading_runners = false;
                }
                Task::Installer(result) => {
                    self.running = false;
                    match result {
                        Ok((outcome, title, profile)) => {
                            let status = match outcome.exit_code {
                                Some(0) | None => "The installer finished.".to_string(),
                                Some(code) => format!("The installer exited with code {code}."),
                            };
                            self.notice = Some(Ok(status));
                            self.install_plan = Some(outcome.plan);
                            self.installed_title = title;
                            self.installed_profile = profile;
                        }
                        Err(error) => self.notice = Some(Err(error)),
                    }
                }
                Task::Added(result) => {
                    self.adding = false;
                    match result {
                        Ok(result) => {
                            self.notice = Some(Ok(result.message));
                            self.assignment = result.assignment;
                            self.install_plan = None;
                        }
                        Err(error) => self.notice = Some(Err(error)),
                    }
                }
            }
        }
    }
}

pub(super) fn page(app: &mut NativeApp, ui: &mut egui::Ui) {
    let state = &mut app.install;
    let context = ui.ctx().clone();
    state.poll();
    if state.runners.is_none() && !state.loading_runners {
        state.load_runners(&context);
    }
    if let Some((key, profile_id)) = state.assignment.take() {
        app.profiles.assignments.insert(key, profile_id);
        if let Err(error) = app.profiles.save() {
            app.profile_error = Some(error);
        }
    }

    ui.add_space(16.0);
    ui.heading(
        RichText::new("Install a game")
            .size(28.0)
            .strong()
            .color(Color32::WHITE),
    );
    ui.label(
        RichText::new("Run a Windows installer in its own Wine or Proton prefix.")
            .size(13.0)
            .color(MUTED),
    );
    ui.add_space(12.0);
    Frame::new()
        .fill(PANEL)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(15))
        .show(ui, |ui| {
            ui.label(
                RichText::new("Installer file")
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.add(
                egui::TextEdit::singleline(&mut state.installer_path)
                    .desired_width(f32::INFINITY)
                    .hint_text("~/Downloads/setup.exe"),
            );
            ui.label(RichText::new("Game name").strong().color(Color32::WHITE));
            ui.add(
                egui::TextEdit::singleline(&mut state.title)
                    .desired_width(f32::INFINITY)
                    .hint_text("Game name"),
            );
            ui.label(RichText::new("Games folder").strong().color(Color32::WHITE));
            ui.add(
                egui::TextEdit::singleline(&mut state.games_root)
                    .desired_width(f32::INFINITY)
                    .hint_text("~/Games"),
            );
            let folder = format!(
                "{}/{}",
                state.games_root.trim().trim_end_matches('/'),
                folder_name(&state.title)
            );
            ui.label(
                RichText::new(format!("Prefix and game folder: {folder}"))
                    .size(10.0)
                    .color(MUTED),
            );

            ui.add_space(5.0);
            ui.label(RichText::new("Runner").strong().color(Color32::WHITE));
            match &state.runners {
                Some(Ok(runners)) => {
                    let selected = runners
                        .iter()
                        .find(|runner| runner.path == state.runner_path);
                    egui::ComboBox::from_id_salt("native-installer-runner")
                        .selected_text(
                            selected.map_or("System Wine", |runner| runner.name.as_str()),
                        )
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut state.runner_path,
                                String::new(),
                                "System Wine",
                            );
                            for runner in runners {
                                ui.selectable_value(
                                    &mut state.runner_path,
                                    runner.path.clone(),
                                    format!("{} · {}", runner.name, runner.launcher),
                                );
                            }
                        });
                }
                Some(Err(error)) => {
                    ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                }
                None => {
                    ui.label(RichText::new("Loading installed runners…").color(MUTED));
                }
            }

            ui.add_space(5.0);
            ui.label(
                RichText::new("Environment profile")
                    .strong()
                    .color(Color32::WHITE),
            );
            egui::ComboBox::from_id_salt("native-installer-profile")
                .selected_text(
                    app.profiles
                        .profile(&state.profile_id)
                        .map_or("None", |profile| profile.name.as_str()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut state.profile_id, String::new(), "None");
                    for profile in &app.profiles.profiles {
                        ui.selectable_value(
                            &mut state.profile_id,
                            profile.id.clone(),
                            profile.name.as_str(),
                        );
                    }
                });

            if state.loading_runners {
                ui.label(RichText::new("Scanning runners…").color(MUTED));
            }
            if let Some(Err(error)) = &state.runners {
                ui.label(RichText::new(error).color(Color32::LIGHT_RED));
            }
            ui.add_space(8.0);
            if ui
                .add_enabled(
                    !state.running
                        && !state.loading_runners
                        && !state.installer_path.trim().is_empty()
                        && !state.title.trim().is_empty()
                        && !state.games_root.trim().is_empty(),
                    egui::Button::new("Run installer").fill(PURPLE),
                )
                .clicked()
            {
                let profile = app.profiles.profile(&state.profile_id).cloned();
                state.run_installer(profile, &context);
            }
            if state.running {
                ui.label(
                    RichText::new(
                        "The installer is running. Complete its window, then return here.",
                    )
                    .color(MUTED),
                );
            }
        });

    if let Some(result) = &state.notice {
        ui.add_space(8.0);
        match result {
            Ok(message) => ui.label(RichText::new(message).color(Color32::from_rgb(110, 231, 183))),
            Err(error) => ui.label(RichText::new(error).color(Color32::LIGHT_RED)),
        };
    }

    if let Some(plan) = state.install_plan.clone() {
        ui.add_space(12.0);
        Frame::new()
            .fill(PANEL)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(15))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Add the installed game")
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new(format!("Prefix C: drive: {}", plan.drive_c))
                        .size(10.0)
                        .color(MUTED),
                );
                ui.label(RichText::new("Game program (usually an .exe file)").color(MUTED));
                ui.add(
                    egui::TextEdit::singleline(&mut state.program_path)
                        .desired_width(f32::INFINITY)
                        .hint_text("~/Games/Game/drive_c/Program Files/Game/game.exe"),
                );
                if ui
                    .add_enabled(
                        !state.adding && !state.program_path.trim().is_empty(),
                        egui::Button::new("Add to launchers").fill(PURPLE),
                    )
                    .clicked()
                {
                    state.add_game(&context);
                }
                if state.adding {
                    ui.label(RichText::new("Adding game to launchers…").color(MUTED));
                }
            });
    }
}

fn folder_name(title: &str) -> String {
    let cleaned = title
        .chars()
        .map(|character| {
            if matches!(
                character,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
            ) {
                ' '
            } else {
                character
            }
        })
        .collect::<String>();
    let name = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        "Game".into()
    } else {
        name
    }
}

fn game_id(title: &str) -> String {
    let mut id = String::new();
    let mut separator = false;
    for character in title.chars().flat_map(char::to_lowercase) {
        if character.is_ascii_alphanumeric() {
            if separator && !id.is_empty() {
                id.push('-');
            }
            id.push(character);
            separator = false;
        } else {
            separator = true;
        }
    }
    id.truncate(40);
    if id.is_empty() {
        "installed-game".into()
    } else {
        id
    }
}

fn expand_home(path: &str) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => crate::launchers::home().join(rest),
        None if path == "~" => crate::launchers::home(),
        None => Path::new(path).to_path_buf(),
    }
}

fn supported_windows_file(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["exe", "msi", "bat", "lnk"]
                .iter()
                .any(|supported| extension.eq_ignore_ascii_case(supported))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_installer_and_program_paths_to_supported_file_types() {
        assert!(supported_windows_file("/tmp/setup.EXE"));
        assert!(supported_windows_file("/tmp/game.msi"));
        assert!(supported_windows_file("/tmp/game.bat"));
        assert!(supported_windows_file("/tmp/game.lnk"));
        assert!(!supported_windows_file("/tmp/script.sh"));
        assert!(!supported_windows_file("/tmp/game"));
    }

    #[test]
    fn folder_and_launcher_ids_do_not_contain_path_separators() {
        assert_eq!(folder_name("../A: Game"), ".. A Game");
        assert_eq!(game_id("My Cool Game"), "my-cool-game");
        assert_eq!(game_id("!!!"), "installed-game");
        assert!(game_id(&"long ".repeat(20)).len() <= 40);
    }
}

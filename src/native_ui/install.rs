use super::{components, Color32, NativeApp, RichText, MUTED};
use crate::installer::{InstallOutcome, InstallPlan};
use crate::profiles::EnvironmentProfile;
use eframe::egui;
use serde::Deserialize;
use std::ffi::OsString;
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
    PrefixNestSources(Result<Vec<super::prefixnest::InstallSource>, String>),
    Installer(Result<(InstallOutcome, String, Option<EnvironmentProfile>), String>),
    PrefixNestInstaller(Result<(PrefixNestInstall, String, Option<EnvironmentProfile>), String>),
    Added(Result<AddResult, String>),
}

#[derive(Clone, Deserialize)]
struct PrefixNestInstall {
    prefix: String,
    path: PathBuf,
    candidates: Vec<String>,
}

#[derive(Deserialize)]
struct PrefixNestPrefix {
    prefix: String,
    path: PathBuf,
}

#[derive(Deserialize)]
struct PrefixNestCandidates {
    prefix: String,
    candidates: Vec<String>,
}

#[derive(Deserialize)]
struct PrefixNestApp {
    name: String,
    prefix: String,
    exe: PathBuf,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InstallMethod {
    Direct,
    PrefixNest,
}

pub(super) struct ReportRecommendation {
    pub(super) game: crate::matching::MatchedGame,
    pub(super) runner: String,
    pub(super) launch_options: String,
    pub(super) winetricks: String,
    pub(super) components: Vec<super::report::InstalledComponent>,
}

struct ReportDraft {
    recommendation: ReportRecommendation,
    profile: Result<EnvironmentProfile, String>,
    use_profile: bool,
    use_winetricks: bool,
    verbs: String,
    steam_app_id: String,
    proton_version: String,
}

#[derive(Clone)]
struct ComponentInstall {
    verbs: Vec<String>,
    proton: Option<(u32, String)>,
}

struct AddResult {
    message: String,
    assignment: Option<(String, String)>,
    id: String,
}

pub(super) struct State {
    installer_path: String,
    title: String,
    games_root: String,
    runner_path: String,
    method: InstallMethod,
    prefixnest_sources: Option<Result<Vec<super::prefixnest::InstallSource>, String>>,
    loading_prefixnest_sources: bool,
    prefixnest_source: String,
    prefixnest_name: String,
    prefixnest_install: Option<PrefixNestInstall>,
    report: Option<ReportDraft>,
    profile_id: String,
    program_path: String,
    runners: Option<Result<Vec<RunnerChoice>, String>>,
    loading_runners: bool,
    running: bool,
    adding: bool,
    install_plan: Option<InstallPlan>,
    installed_title: String,
    installed_profile: Option<EnvironmentProfile>,
    installed_report_game: Option<crate::matching::MatchedGame>,
    notice: Option<Result<String, String>>,
    assignment: Option<(String, String)>,
    pending_match: Option<(String, crate::matching::MatchedGame)>,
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
            method: InstallMethod::Direct,
            prefixnest_sources: None,
            loading_prefixnest_sources: false,
            prefixnest_source: String::new(),
            prefixnest_name: String::new(),
            prefixnest_install: None,
            report: None,
            profile_id: String::new(),
            program_path: String::new(),
            runners: None,
            loading_runners: false,
            running: false,
            adding: false,
            install_plan: None,
            installed_title: String::new(),
            installed_profile: None,
            installed_report_game: None,
            notice: None,
            assignment: None,
            pending_match: None,
            tx,
            rx,
        }
    }
}

impl State {
    pub(super) fn prepare_report(
        &mut self,
        title: String,
        recommendation: ReportRecommendation,
    ) -> Result<(), String> {
        if self.running
            || self.adding
            || self.install_plan.is_some()
            || self.prefixnest_install.is_some()
        {
            return Err(
                "Finish the current installation before starting one from a report.".into(),
            );
        }
        let profile = crate::profiles::ProfileStore::from_launch_options(
            &recommendation.launch_options,
            String::new(),
            format!("{title} report"),
        );
        self.title = title;
        self.method = InstallMethod::PrefixNest;
        self.installer_path.clear();
        self.prefixnest_name.clear();
        self.prefixnest_source.clear();
        self.prefixnest_sources = None;
        self.profile_id.clear();
        self.notice = None;
        let verbs = if recommendation.components.is_empty() {
            recommendation.winetricks.clone()
        } else {
            recommendation
                .components
                .iter()
                .filter(|item| matches!(item.method.as_str(), "winetricks" | "protontricks"))
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        };
        self.report = Some(ReportDraft {
            verbs,
            recommendation,
            profile,
            use_profile: false,
            use_winetricks: false,
            steam_app_id: String::new(),
            proton_version: String::new(),
        });
        Ok(())
    }

    fn load_prefixnest_sources(&mut self, context: &egui::Context) {
        if self.loading_prefixnest_sources {
            return;
        }
        self.loading_prefixnest_sources = true;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let _ = sender.send(Task::PrefixNestSources(super::prefixnest::install_sources()));
            context.request_repaint();
        });
    }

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
        self.prefixnest_install = None;
        self.installed_report_game = None;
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

    fn run_prefixnest_installer(
        &mut self,
        profile: Option<EnvironmentProfile>,
        context: &egui::Context,
    ) {
        let title = self.title.trim().to_owned();
        let name = if self.prefixnest_name.trim().is_empty() {
            game_id(&title)
        } else {
            self.prefixnest_name.trim().to_owned()
        };
        if !valid_prefixnest_name(&name) {
            self.notice = Some(Err(
                "Prefix name must use ASCII letters, digits, '.', '_' or '-'.".into(),
            ));
            return;
        }
        let installer = expand_home(self.installer_path.trim());
        if !installer
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            || !installer.is_file()
        {
            self.notice = Some(Err(
                "Choose an existing Windows .exe installer for PrefixNest.".into(),
            ));
            return;
        }
        let env = match profile
            .as_ref()
            .map(|profile| crate::profiles::ProfileStore::setup(profile, "installer"))
            .transpose()
        {
            Ok(setup) => setup.map_or_else(Vec::new, |setup| setup.env),
            Err(error) => {
                self.notice = Some(Err(error));
                return;
            }
        };
        if let Err(error) = validate_prefixnest_profile(&env) {
            self.notice = Some(Err(error));
            return;
        }
        let components = match self.report.as_ref().filter(|draft| draft.use_winetricks) {
            Some(draft) => match component_install(
                draft,
                self.prefixnest_sources.as_ref(),
                &self.prefixnest_source,
            ) {
                Ok(components) => Some(components),
                Err(error) => {
                    self.notice = Some(Err(error));
                    return;
                }
            },
            None => None,
        };
        let source = self.prefixnest_source.clone();
        let sender = self.tx.clone();
        let context = context.clone();
        self.running = true;
        self.notice = None;
        self.install_plan = None;
        self.prefixnest_install = None;
        self.installed_report_game = self
            .report
            .as_ref()
            .map(|report| report.recommendation.game.clone());
        self.program_path.clear();
        thread::spawn(move || {
            let result = if let Some(components) = components {
                prefixnest_install_with_components(&name, &source, &installer, &components, |args| {
                    super::prefixnest::run_json_with_env(args, &env)
                })
            } else {
                prefixnest_quickstart(&name, &source, &installer, |args| {
                    super::prefixnest::run_json_with_env(args, &env)
                })
            }
                .map(|install| (install, title, profile))
                .map_err(|error| format!("{error}\nPrefixNest may have created '{name}' or '{name}-base'. Review them on the PrefixNest page before retrying."));
            let _ = sender.send(Task::PrefixNestInstaller(result));
            context.request_repaint();
        });
    }

    fn add_game(&mut self, context: &egui::Context) {
        if self.install_plan.is_none() && self.prefixnest_install.is_none() {
            return;
        }
        let plan = self.install_plan.clone();
        let prefixnest = self.prefixnest_install.clone();
        let title = self.installed_title.clone();
        let program = if prefixnest.is_some() {
            PathBuf::from(self.program_path.trim())
        } else {
            expand_home(self.program_path.trim())
        };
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
                        if prefixnest.is_none() && !program.is_file() {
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
                        let (command, cwd, env) = if let Some(install) = prefixnest {
                            let binary = super::prefixnest::find_binary()?
                                .ok_or("PrefixNest is not installed.")?
                                .0;
                            register_prefixnest_app(&install.prefix, &program)?;
                            (
                                prefixnest_launch_command(&binary, &install.prefix),
                                String::new(),
                                setup
                                    .as_ref()
                                    .map_or_else(Vec::new, |setup| setup.env.clone()),
                            )
                        } else {
                            let plan = plan.ok_or("Installation details are missing.")?;
                            (
                                format!(
                                    "{} {}",
                                    plan.runner_command,
                                    crate::installer::quote(&program.display().to_string())
                                ),
                                program
                                    .parent()
                                    .map(|path| path.display().to_string())
                                    .unwrap_or_default(),
                                plan.env,
                            )
                        };
                        launcher.games.push(crate::custom::CustomGame {
                            id: id.clone(),
                            title: title.clone(),
                            command,
                            cwd,
                            cover: String::new(),
                            env,
                            wrappers: setup
                                .as_ref()
                                .map_or_else(Vec::new, |setup| setup.wrappers.clone()),
                            args: setup
                                .as_ref()
                                .map_or_else(String::new, |setup| setup.args.clone()),
                        });
                        crate::custom::custom_save(launcher).await?;
                        let assignment =
                            profile
                                .filter(|profile| !profile.id.is_empty())
                                .map(|profile| {
                                    (format!("custom-{INSTALLED_LAUNCHER_ID}:{id}"), profile.id)
                                });
                        Ok(AddResult {
                            message: format!("{title} was added to the custom launcher."),
                            assignment,
                            id,
                        })
                    })
                });
            let _ = sender.send(Task::Added(result));
            context.request_repaint();
        });
    }

    fn poll(&mut self) -> bool {
        let mut prefixnest_changed = false;
        while let Ok(task) = self.rx.try_recv() {
            match task {
                Task::Runners(result) => {
                    self.runners = Some(result);
                    self.loading_runners = false;
                }
                Task::PrefixNestSources(result) => {
                    self.loading_prefixnest_sources = false;
                    if let Ok(sources) = &result {
                        if !sources
                            .iter()
                            .any(|source| source.name == self.prefixnest_source)
                        {
                            self.prefixnest_source = if self.report.is_some() {
                                String::new()
                            } else {
                                sources
                                    .first()
                                    .map(|source| source.name.clone())
                                    .unwrap_or_default()
                            };
                        }
                    }
                    self.prefixnest_sources = Some(result);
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
                Task::PrefixNestInstaller(result) => {
                    self.running = false;
                    prefixnest_changed = true;
                    match result {
                        Ok((install, title, profile)) => {
                            self.program_path =
                                install.candidates.first().cloned().unwrap_or_default();
                            self.notice = Some(Ok(format!(
                                "Installer finished. Found {} executable(s).",
                                install.candidates.len()
                            )));
                            self.prefixnest_install = Some(install);
                            self.installed_title = title;
                            self.installed_profile = profile;
                        }
                        Err(error) => self.notice = Some(Err(error)),
                    }
                }
                Task::Added(result) => {
                    self.adding = false;
                    prefixnest_changed |= self.prefixnest_install.is_some();
                    match result {
                        Ok(result) => {
                            self.notice = Some(Ok(result.message));
                            self.assignment = result.assignment;
                            if let Some(game) = self.installed_report_game.take() {
                                self.pending_match = Some((result.id, game));
                                self.report = None;
                            }
                            self.install_plan = None;
                            self.prefixnest_install = None;
                        }
                        Err(error) => self.notice = Some(Err(error)),
                    }
                }
            }
        }
        prefixnest_changed
    }
}

fn valid_prefixnest_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

fn prefixnest_launch_command(binary: &Path, name: &str) -> String {
    format!(
        "{} app run {} --",
        crate::installer::quote(&binary.display().to_string()),
        crate::installer::quote(name)
    )
}

fn prefixnest_quickstart(
    name: &str,
    source: &str,
    installer: &Path,
    run: impl FnOnce(Vec<OsString>) -> Result<serde_json::Value, String>,
) -> Result<PrefixNestInstall, String> {
    let response = run(vec![
        "quickstart".into(),
        name.into(),
        "--source".into(),
        source.into(),
        "--installer".into(),
        installer.as_os_str().to_owned(),
    ])?;
    let install: PrefixNestInstall = serde_json::from_value(response)
        .map_err(|error| format!("Invalid PrefixNest installation response: {error}"))?;
    if install.prefix != name {
        return Err("PrefixNest returned a different prefix than requested.".into());
    }
    Ok(install)
}

fn component_install(
    draft: &ReportDraft,
    sources: Option<&Result<Vec<super::prefixnest::InstallSource>, String>>,
    source_name: &str,
) -> Result<ComponentInstall, String> {
    let verbs: Vec<String> = draft
        .verbs
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .collect();
    if verbs.is_empty()
        || verbs.iter().any(|verb| {
            !verb.as_bytes()[0].is_ascii_alphanumeric()
                || !verb
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        })
    {
        return Err("Enter Winetricks verbs only, separated by spaces or commas; options and commands are not supported.".into());
    }
    let source = sources
        .and_then(|result| result.as_ref().ok())
        .and_then(|sources| sources.iter().find(|source| source.name == source_name))
        .ok_or("Select a configured PrefixNest source.")?;
    let proton = if source.kind == "proton" || source.kind == "proton-base" {
        let id = draft
            .steam_app_id
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|id| *id != 0)
            .ok_or("Winetricks with Proton requires an installed Steam app ID.")?;
        let version = draft.proton_version.trim();
        if version.is_empty() {
            return Err("Winetricks with Proton requires the exact Steam Proton tool name.".into());
        }
        Some((id, version.to_owned()))
    } else {
        None
    };
    Ok(ComponentInstall { verbs, proton })
}

fn prefixnest_install_with_components(
    name: &str,
    source: &str,
    installer: &Path,
    components: &ComponentInstall,
    mut run: impl FnMut(Vec<OsString>) -> Result<serde_json::Value, String>,
) -> Result<PrefixNestInstall, String> {
    let response = run(vec![
        "quickstart".into(),
        name.into(),
        "--source".into(),
        source.into(),
        "--prefix-only".into(),
    ])
    .map_err(|error| format!("Prefix creation failed: {error}"))?;
    let prefix: PrefixNestPrefix = serde_json::from_value(response)
        .map_err(|error| format!("Invalid PrefixNest prefix response: {error}"))?;
    if prefix.prefix != name {
        return Err("PrefixNest returned a different prefix than requested.".into());
    }
    let mut args: Vec<OsString> = vec!["prefix".into(), "install".into(), name.into()];
    if let Some((id, version)) = &components.proton {
        args.extend([
            "--steam-app-id".into(),
            id.to_string().into(),
            "--proton-version".into(),
            version.into(),
        ]);
    }
    args.extend(components.verbs.iter().map(OsString::from));
    run(args).map_err(|error| {
        format!("Winetricks failed; the game installer was not started: {error}")
    })?;
    let response = run(vec![
        "app".into(),
        "install".into(),
        name.into(),
        installer.as_os_str().to_owned(),
    ])
    .map_err(|error| format!("Game installer failed: {error}"))?;
    let candidates: PrefixNestCandidates = serde_json::from_value(response)
        .map_err(|error| format!("Invalid PrefixNest installer response: {error}"))?;
    if candidates.prefix != name {
        return Err("PrefixNest returned candidates for a different prefix.".into());
    }
    Ok(PrefixNestInstall {
        prefix: prefix.prefix,
        path: prefix.path,
        candidates: candidates.candidates,
    })
}

fn validate_prefixnest_profile(env: &[(String, String)]) -> Result<(), String> {
    if let Some((key, _)) = env
        .iter()
        .find(|(key, _)| matches!(key.as_str(), "HOME" | "XDG_DATA_HOME" | "XDG_CONFIG_HOME"))
    {
        return Err(format!("The environment profile changes {key}, which would change PrefixNest's data or configuration. Remove it from the profile to use PrefixNest."));
    }
    Ok(())
}

fn register_prefixnest_app(name: &str, program: &Path) -> Result<(), String> {
    register_prefixnest_app_using(name, program, super::prefixnest::run_json)
}

fn register_prefixnest_app_using(
    name: &str,
    program: &Path,
    mut run: impl FnMut(Vec<OsString>) -> Result<serde_json::Value, String>,
) -> Result<(), String> {
    let apps: Vec<PrefixNestApp> = serde_json::from_value(run(vec!["app".into(), "list".into()])?)
        .map_err(|error| format!("Invalid PrefixNest application list: {error}"))?;
    if let Some(app) = apps.iter().find(|app| app.name == name) {
        return if app.prefix == name && app.exe == program {
            Ok(())
        } else {
            Err(format!(
                "PrefixNest application '{name}' already exists with a different executable."
            ))
        };
    }
    run(vec![
        "app".into(),
        "add".into(),
        name.into(),
        "--prefix".into(),
        name.into(),
        "--exe".into(),
        program.as_os_str().to_owned(),
    ])?;
    Ok(())
}

pub(super) fn page(app: &mut NativeApp, ui: &mut egui::Ui) {
    let state = &mut app.install;
    let context = ui.ctx().clone();
    if state.poll() {
        app.prefixnest.invalidate_snapshot();
    }
    if state.runners.is_none() && !state.loading_runners {
        state.load_runners(&context);
    }
    if state.method == InstallMethod::PrefixNest
        && state.prefixnest_sources.is_none()
        && !state.loading_prefixnest_sources
    {
        state.load_prefixnest_sources(&context);
    }
    if let Some((key, profile_id)) = state.assignment.take() {
        app.profiles.assignments.insert(key, profile_id);
        if let Err(error) = app.profiles.save() {
            app.profile_error = Some(error);
        }
        if let Some((id, game)) = state.pending_match.take() {
            let launcher = format!("custom-{INSTALLED_LAUNCHER_ID}");
            if app.matching_error.is_some() {
                state.notice = Some(Err("Game was added, but catalogue links could not be loaded. Fix the links error and link the game manually.".into()));
            } else {
                app.manual_links.set(&launcher, &id, &game);
                let key = format!("{launcher}:{id}");
                app.match_results
                    .insert(key, super::MatchState::Ready(Some(game)));
                app.matching_error = app.manual_links.save().err();
                if let Some(error) = &app.matching_error {
                    state.notice = Some(Err(format!(
                        "Game was added, but its catalogue link could not be saved: {error}"
                    )));
                }
            }
        }
    }

    ui.add_space(16.0);
    super::components::page_heading(
        ui,
        "Install a game",
        "Run a Windows installer in its own Wine or Proton prefix.",
    );
    ui.add_space(12.0);
    let mut open_prefixnest = false;
    components::panel().show(ui, |ui| {
        ui.label(
            RichText::new("Installation method")
                .strong()
                .color(Color32::WHITE),
        );
        ui.add_enabled_ui(!state.running && !state.adding, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.method, InstallMethod::Direct, "Wine / Proton");
                ui.selectable_value(&mut state.method, InstallMethod::PrefixNest, "PrefixNest");
            });
        });
        components::form_field(
            ui,
            RichText::new("Installer file")
                .strong()
                .color(Color32::WHITE),
            egui::TextEdit::singleline(&mut state.installer_path)
                .desired_width(f32::INFINITY)
                .hint_text("~/Downloads/setup.exe"),
        );
        components::form_field(
            ui,
            RichText::new("Game name").strong().color(Color32::WHITE),
            egui::TextEdit::singleline(&mut state.title)
                .desired_width(f32::INFINITY)
                .hint_text("Game name"),
        );
        if state.method == InstallMethod::Direct {
            direct_fields(state, ui);
        } else {
            open_prefixnest = prefixnest_fields(state, ui);
        }

        if state.method == InstallMethod::PrefixNest {
            report_fields(state, ui);
        }
        let report_profile = state.method == InstallMethod::PrefixNest
            && state
                .report
                .as_ref()
                .is_some_and(|report| report.use_profile);
        if !report_profile {
            ui.add_space(5.0);
            ui.label(
                RichText::new("Environment profile")
                    .strong()
                    .color(Color32::WHITE),
            );
            let mut profile_id = (!state.profile_id.is_empty()).then(|| state.profile_id.clone());
            components::profile_picker(
                ui,
                egui::IdSalt::new("native-installer-profile"),
                &mut profile_id,
                &app.profiles.profiles,
                "None",
            );
            state.profile_id = profile_id.unwrap_or_default();
        }

        if state.method == InstallMethod::Direct && state.loading_runners {
            components::loading_message(ui, "Scanning runners…");
        }
        ui.add_space(8.0);
        if ui
            .add_enabled(
                !state.running
                    && !state.adding
                    && state.install_plan.is_none()
                    && state.prefixnest_install.is_none()
                    && !state.installer_path.trim().is_empty()
                    && !state.title.trim().is_empty()
                    && match state.method {
                        InstallMethod::Direct => {
                            !state.loading_runners && !state.games_root.trim().is_empty()
                        }
                        InstallMethod::PrefixNest => {
                            !state.loading_prefixnest_sources
                                && state
                                    .prefixnest_sources
                                    .as_ref()
                                    .and_then(|r| r.as_ref().ok())
                                    .is_some_and(|sources| {
                                        sources
                                            .iter()
                                            .any(|source| source.name == state.prefixnest_source)
                                    })
                        }
                    },
                components::primary_button("Run installer"),
            )
            .clicked()
        {
            let profile = if let Some(report) = state.report.as_ref().filter(|_| report_profile) {
                report.profile.clone().map(Some)
            } else {
                Ok(app.profiles.profile(&state.profile_id).cloned())
            };
            match profile {
                Ok(profile) => match state.method {
                    InstallMethod::Direct => state.run_installer(profile, &context),
                    InstallMethod::PrefixNest => state.run_prefixnest_installer(profile, &context),
                },
                Err(error) => state.notice = Some(Err(error)),
            }
        }
        if state.running {
            ui.label(
                RichText::new("The installer is running. Complete its window, then return here.")
                    .color(MUTED),
            );
        }
    });
    if open_prefixnest {
        app.page = super::Page::PrefixNest;
    }

    if let Some(result) = &state.notice {
        ui.add_space(8.0);
        match result {
            Ok(message) => components::status_message(ui, message, components::StatusKind::Success),
            Err(error) => components::status_message(ui, error, components::StatusKind::Error),
        };
    }

    if state.install_plan.is_some() || state.prefixnest_install.is_some() {
        ui.add_space(12.0);
        components::panel().show(ui, |ui| {
            ui.label(
                RichText::new("Add the installed game")
                    .strong()
                    .color(Color32::WHITE),
            );
            let drive = state
                .prefixnest_install
                .as_ref()
                .map(|install| install.path.join("drive_c").display().to_string())
                .or_else(|| state.install_plan.as_ref().map(|plan| plan.drive_c.clone()))
                .unwrap_or_default();
            ui.label(
                RichText::new(format!("Prefix C: drive: {drive}"))
                    .size(10.0)
                    .color(MUTED),
            );
            if let Some(install) = &state.prefixnest_install {
                if !install.candidates.is_empty() {
                    egui::ComboBox::from_id_salt("install-prefixnest-program")
                        .selected_text(if state.program_path.is_empty() {
                            "Select executable"
                        } else {
                            &state.program_path
                        })
                        .show_ui(ui, |ui| {
                            for candidate in &install.candidates {
                                ui.selectable_value(
                                    &mut state.program_path,
                                    candidate.clone(),
                                    candidate,
                                );
                            }
                        });
                }
            }
            components::form_field(
                ui,
                RichText::new(if state.prefixnest_install.is_some() {
                    "Game program (relative to drive_c)"
                } else {
                    "Game program (usually an .exe file)"
                })
                .color(MUTED),
                egui::TextEdit::singleline(&mut state.program_path)
                    .desired_width(f32::INFINITY)
                    .hint_text(if state.prefixnest_install.is_some() {
                        "Program Files/Game/game.exe"
                    } else {
                        "~/Games/Game/drive_c/Program Files/Game/game.exe"
                    }),
            );
            if ui
                .add_enabled(
                    !state.adding && !state.program_path.trim().is_empty(),
                    components::primary_button("Add to launchers"),
                )
                .clicked()
            {
                state.add_game(&context);
            }
            if ui
                .add_enabled(!state.adding, egui::Button::new("Discard result"))
                .on_hover_text("Keep installed files but stop adding this game to launchers.")
                .clicked()
            {
                state.install_plan = None;
                state.prefixnest_install = None;
                state.installed_report_game = None;
                state.notice = Some(Ok(
                    "Installation result discarded; installed files were kept.".into(),
                ));
            }
            if state.adding {
                ui.label(RichText::new("Adding game to launchers…").color(MUTED));
            }
        });
    }
}

fn direct_fields(state: &mut State, ui: &mut egui::Ui) {
    components::form_field(
        ui,
        RichText::new("Games folder").strong().color(Color32::WHITE),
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
                .selected_text(selected.map_or("System Wine", |runner| runner.name.as_str()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut state.runner_path, String::new(), "System Wine");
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
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        None => {
            components::loading_message(ui, "Loading installed runners…");
        }
    }
}

fn prefixnest_fields(state: &mut State, ui: &mut egui::Ui) -> bool {
    ui.label(
        RichText::new("PrefixNest source")
            .strong()
            .color(Color32::WHITE),
    );
    match &state.prefixnest_sources {
        Some(Ok(sources)) if sources.is_empty() => {
            ui.label(
                RichText::new(
                    "No sources configured. Add a Wine or Proton source on the PrefixNest page.",
                )
                .color(MUTED),
            );
        }
        Some(Ok(sources)) => {
            egui::ComboBox::from_id_salt("install-prefixnest-source")
                .selected_text(if state.prefixnest_source.is_empty() {
                    "Select a source"
                } else {
                    &state.prefixnest_source
                })
                .show_ui(ui, |ui| {
                    for source in sources {
                        ui.selectable_value(
                            &mut state.prefixnest_source,
                            source.name.clone(),
                            format!("{} · {}", source.name, source.kind),
                        );
                    }
                });
        }
        Some(Err(error)) => {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        None => {
            components::loading_message(ui, "Loading PrefixNest sources…");
        }
    }
    let mut open = false;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                !state.loading_prefixnest_sources && !state.running,
                egui::Button::new("Refresh sources"),
            )
            .clicked()
        {
            state.load_prefixnest_sources(ui.ctx());
        }
        if ui
            .add_enabled(
                !state.loading_prefixnest_sources,
                egui::Button::new("Open PrefixNest"),
            )
            .clicked()
        {
            state.prefixnest_sources = None;
            open = true;
        }
    });
    components::form_field(
        ui,
        RichText::new("Prefix name (optional)")
            .strong()
            .color(Color32::WHITE),
        egui::TextEdit::singleline(&mut state.prefixnest_name)
            .desired_width(f32::INFINITY)
            .hint_text(game_id(&state.title)),
    );
    ui.label(RichText::new("PrefixNest runs .exe installers and creates a reusable base and prefix in its data directory.").small().color(MUTED));
    ui.label(
        RichText::new("Its data directory must be on a reflink-capable filesystem.")
            .small()
            .color(MUTED),
    );
    open
}

fn report_fields(state: &mut State, ui: &mut egui::Ui) {
    let proton = state
        .prefixnest_sources
        .as_ref()
        .and_then(|sources| sources.as_ref().ok())
        .and_then(|sources| {
            sources
                .iter()
                .find(|source| source.name == state.prefixnest_source)
        })
        .is_some_and(|source| matches!(source.kind.as_str(), "proton" | "proton-base"));
    let Some(draft) = state.report.as_mut() else {
        return;
    };
    ui.separator();
    ui.label(
        RichText::new("Review community report")
            .strong()
            .color(Color32::WHITE),
    );
    ui.label(RichText::new("Report settings are untrusted. Nothing is applied unless selected below; review before running.").color(Color32::LIGHT_RED));
    ui.label(format!(
        "Reported runner: {}",
        if draft.recommendation.runner.trim().is_empty() {
            "Not specified"
        } else {
            &draft.recommendation.runner
        }
    ));
    ui.label(
        RichText::new("Choose a source above; the report's runner is not selected automatically.")
            .small()
            .color(MUTED),
    );
    ui.label(
        RichText::new(format!(
            "Reported launch options: {}",
            if draft.recommendation.launch_options.trim().is_empty() {
                "None"
            } else {
                &draft.recommendation.launch_options
            }
        ))
        .monospace(),
    );
    ui.add_enabled_ui(!state.running && !state.adding, |ui| {
        ui.add_enabled(!draft.recommendation.launch_options.trim().is_empty(), egui::Checkbox::new(&mut draft.use_profile, "Use and review report launch options"));
        if draft.use_profile {
            ui.label(RichText::new("These environment variables apply to the installer and game. Wrappers and arguments apply when launching the game. Review and edit the converted values; they can run commands.").small().color(MUTED));
            match &mut draft.profile {
                Ok(profile) => { components::profile_editor(ui, profile); }
                Err(error) => { ui.colored_label(Color32::LIGHT_RED, error); }
            }
        }
        if draft.recommendation.components.is_empty() {
            ui.label(RichText::new(format!("Reported Winetricks: {}", if draft.recommendation.winetricks.trim().is_empty() { "None" } else { &draft.recommendation.winetricks })).monospace());
        } else {
            ui.label(RichText::new("Reported installed components").strong());
            for item in &draft.recommendation.components {
                ui.label(format!("{}: {}{}", item.method, item.name, item.note.as_ref().map_or_else(String::new, |note| format!(" — {note}"))));
            }
            ui.label(RichText::new("Manual and Linux package entries are informational and will not be installed.").small().color(MUTED));
        }
        let has_verbs = if draft.recommendation.components.is_empty() {
            !draft.recommendation.winetricks.trim().is_empty()
        } else {
            draft.recommendation.components.iter().any(|item| matches!(item.method.as_str(), "winetricks" | "protontricks"))
        };
        ui.add_enabled(has_verbs, egui::Checkbox::new(&mut draft.use_winetricks, "Install selected Winetricks/Protontricks components before the game"));
        if draft.use_winetricks {
            ui.label(RichText::new("Review the verbs; Winetricks can download and execute software. Separate verbs with spaces or commas.").small().color(MUTED));
            ui.text_edit_singleline(&mut draft.verbs);
            if proton {
                ui.label(RichText::new("Protontricks requires an installed Steam app and its exact Steam Proton tool name.").small().color(MUTED));
                ui.horizontal(|ui| {
                    ui.label("Steam app ID");
                    ui.text_edit_singleline(&mut draft.steam_app_id);
                    ui.label("Proton tool name");
                    ui.text_edit_singleline(&mut draft.proton_version);
                });
            }
        }
    });
    if ui
        .add_enabled(
            !state.running && !state.adding,
            egui::Button::new("Discard report settings"),
        )
        .clicked()
    {
        state.report = None;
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
#[path = "../../tests/unit/native_ui/install.rs"]
mod tests;

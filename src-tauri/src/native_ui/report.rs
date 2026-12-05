use eframe::egui;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

const OTHER: &str = "__other";
const RATINGS: [&str; 5] = ["broken", "bronze", "silver", "gold", "platinum"];
const RATING_LABELS: [&str; 5] = [
    "Borked (does not work)",
    "Bronze (barely playable)",
    "Silver (playable with problems)",
    "Gold (works after tweaks)",
    "Platinum (works out of the box)",
];

#[derive(Clone, Deserialize)]
struct LauncherOption {
    value: String,
    label: String,
}

#[derive(Clone, Deserialize)]
struct RunnerOption {
    name: String,
    versions: Vec<String>,
    #[serde(default)]
    recommended: bool,
}

#[derive(Clone, Deserialize)]
struct SurveyOptions {
    starts: BTreeMap<String, String>,
    tweaks: BTreeMap<String, String>,
    impact: BTreeMap<String, String>,
    performance: BTreeMap<String, String>,
    issues: BTreeMap<String, String>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SystemOptions {
    cpu_vendors: BTreeMap<String, String>,
    gpu_vendors: BTreeMap<String, String>,
    architectures: BTreeMap<String, String>,
    display_servers: BTreeMap<String, String>,
}

#[derive(Clone, Deserialize)]
struct ReportOptions {
    launchers: Vec<LauncherOption>,
    runners: Vec<RunnerOption>,
    survey: SurveyOptions,
    system: SystemOptions,
}

#[derive(Clone)]
struct Setup {
    options: ReportOptions,
    system: ReportSystem,
    installed_runners: Vec<String>,
    runner_warning: Option<String>,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ReportSystem {
    distro: String,
    kernel: String,
    cpu: String,
    cpu_vendor: String,
    gpu_model: String,
    gpu_vendor: String,
    driver_version: String,
    desktop: String,
    architecture: String,
    display_server: String,
    ram_gb: String,
}

impl From<crate::system::SystemInfo> for ReportSystem {
    fn from(info: crate::system::SystemInfo) -> Self {
        Self {
            distro: info.distro,
            kernel: info.kernel,
            cpu: info.cpu,
            cpu_vendor: info.cpu_vendor,
            gpu_model: info.gpu_model,
            gpu_vendor: info.gpu_vendor,
            driver_version: info.driver_version,
            desktop: info.desktop,
            architecture: info.architecture,
            display_server: info.display_server,
            ram_gb: (info.ram_gb > 0)
                .then(|| info.ram_gb.to_string())
                .unwrap_or_default(),
        }
    }
}

#[derive(Default)]
struct Draft {
    launcher: String,
    runner_choice: String,
    runner_custom: String,
    version_choice: String,
    version_custom: String,
    launch_args: String,
    starts: String,
    tweaks: String,
    impact: String,
    performance: String,
    issues: Vec<String>,
    system: Option<ReportSystem>,
    rating: String,
    notes: String,
}

enum Task {
    Loaded(u64, Result<Setup, String>),
    Submitted(u64, Result<(), String>),
}

pub(super) struct State {
    generation: u64,
    open: bool,
    loading: bool,
    saving: bool,
    slug: String,
    title: String,
    platforms: Vec<String>,
    setup: Option<Setup>,
    draft: Draft,
    error: Option<String>,
    notice: Option<String>,
    submitted: bool,
    tx: Sender<Task>,
    rx: Receiver<Task>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            generation: 0,
            open: false,
            loading: false,
            saving: false,
            slug: String::new(),
            title: String::new(),
            platforms: Vec::new(),
            setup: None,
            draft: Draft::default(),
            error: None,
            notice: None,
            submitted: false,
            tx,
            rx,
        }
    }
}

impl State {
    pub(super) fn open(
        &mut self,
        slug: String,
        title: String,
        platforms: Vec<String>,
        context: &egui::Context,
    ) {
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.slug = slug;
        self.title = title;
        self.platforms = platforms;
        self.open = true;
        self.loading = true;
        self.saving = false;
        self.setup = None;
        self.draft = Draft::default();
        self.error = None;
        self.notice = None;
        self.submitted = false;

        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(async {
                        let (options, system, runners) = tokio::join!(
                            crate::api::request(
                                reqwest::Method::GET,
                                super::API_BASE.to_string(),
                                "/report-options".into(),
                                None,
                                None,
                            ),
                            crate::system::system_info(),
                            crate::runners::list_runners(),
                        );
                        let options: ReportOptions = serde_json::from_value(options?)
                            .map_err(|error| format!("Invalid report options: {error}"))?;
                        let (installed_runners, runner_warning) = match runners {
                            Ok(dirs) => {
                                let mut names = dirs
                                    .into_iter()
                                    .flat_map(|dir| {
                                        dir.runners.into_iter().map(|runner| runner.name)
                                    })
                                    .collect::<Vec<_>>();
                                names.sort();
                                names.dedup();
                                (names, None)
                            }
                            Err(error) => (Vec::new(), Some(error)),
                        };
                        Ok(Setup {
                            options,
                            system: system.into(),
                            installed_runners,
                            runner_warning,
                        })
                    })
                });
            let _ = sender.send(Task::Loaded(generation, result));
            context.request_repaint();
        });
    }

    fn poll(&mut self) {
        while let Ok(task) = self.rx.try_recv() {
            match task {
                Task::Loaded(generation, result) if generation == self.generation => {
                    self.loading = false;
                    match result {
                        Ok(setup) => {
                            self.draft = Draft::from_setup(&setup);
                            self.setup = Some(setup);
                        }
                        Err(error) => self.error = Some(error),
                    }
                }
                Task::Submitted(generation, result) if generation == self.generation => {
                    self.saving = false;
                    match result {
                        Ok(()) => {
                            self.notice = Some("Report submitted. Thank you!".into());
                            self.submitted = true;
                        }
                        Err(error) => self.error = Some(error),
                    }
                }
                Task::Loaded(_, _) | Task::Submitted(_, _) => {}
            }
        }
    }

    pub(super) fn take_submitted(&mut self) -> bool {
        let submitted = std::mem::take(&mut self.submitted);
        if submitted {
            self.open = false;
        }
        submitted
    }

    pub(super) fn render(&mut self, context: &egui::Context) {
        self.poll();
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new(format!("Report compatibility · {}", self.title))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(620.0)
            .show(context, |ui| self.render_form(ui, context));
        self.open = open;
    }

    fn render_form(&mut self, ui: &mut egui::Ui, context: &egui::Context) {
        if self.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading report options and detecting your system…");
            });
            return;
        }
        let Some(setup) = self.setup.clone() else {
            if let Some(error) = &self.error {
                ui.colored_label(egui::Color32::LIGHT_RED, error);
            }
            if ui.button("Retry").clicked() {
                self.open(
                    self.slug.clone(),
                    self.title.clone(),
                    self.platforms.clone(),
                    context,
                );
            }
            return;
        };

        ui.label("Sign in from Settings before submitting a report.");
        if let Some(warning) = &setup.runner_warning {
            ui.colored_label(
                egui::Color32::from_rgb(252, 211, 77),
                format!("Could not list installed runners; select one manually: {warning}"),
            );
        }
        egui::ScrollArea::vertical()
            .max_height(560.0)
            .show(ui, |ui| {
                self.render_setup(ui, &setup);
                ui.separator();
                choice_group(
                    ui,
                    "Does it start?",
                    &mut self.draft.starts,
                    &setup.options.survey.starts,
                );
                if self.draft.starts != "no" {
                    choice_group(
                        ui,
                        "Did you have to tweak anything?",
                        &mut self.draft.tweaks,
                        &setup.options.survey.tweaks,
                    );
                    ui.label("Problems you noticed (optional)");
                    for (key, label) in &setup.options.survey.issues {
                        let mut selected = self.draft.issues.contains(key);
                        if ui.checkbox(&mut selected, label).changed() {
                            if selected {
                                self.draft.issues.push(key.clone());
                            } else {
                                self.draft.issues.retain(|issue| issue != key);
                            }
                        }
                    }
                    choice_group(
                        ui,
                        "How bad are the problems?",
                        &mut self.draft.impact,
                        &setup.options.survey.impact,
                    );
                    choice_group(
                        ui,
                        "How is performance?",
                        &mut self.draft.performance,
                        &setup.options.survey.performance,
                    );
                }
                self.render_system(ui, &setup.options.system);
                let allowed = allowed_ratings(&self.draft);
                if !allowed
                    .iter()
                    .any(|(rating, _)| *rating == self.draft.rating)
                {
                    self.draft.rating = suggested_rating(&self.draft).to_string();
                }
                choice_group(
                    ui,
                    "Rating (suggested from your answers; adjustable by one tier)",
                    &mut self.draft.rating,
                    &allowed
                        .into_iter()
                        .map(|(key, label)| (key.to_string(), label.to_string()))
                        .collect(),
                );
                ui.label("Notes (optional)");
                ui.add(
                    egui::TextEdit::multiline(&mut self.draft.notes)
                        .desired_width(f32::INFINITY)
                        .desired_rows(4)
                        .char_limit(5000)
                        .hint_text("What worked, what did not, any fixes…"),
                );
            });

        if let Some(error) = &self.error {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        }
        if let Some(notice) = &self.notice {
            ui.colored_label(egui::Color32::from_rgb(110, 231, 183), notice);
        }
        ui.horizontal(|ui| {
            if self.saving {
                ui.spinner();
                ui.label("Submitting report…");
            } else if ui.button("Submit report").clicked() {
                self.submit(context);
            }
        });
    }

    fn render_setup(&mut self, ui: &mut egui::Ui, setup: &Setup) {
        ui.label(egui::RichText::new("Setup").strong());
        combo(
            ui,
            "Launcher",
            &mut self.draft.launcher,
            setup
                .options
                .launchers
                .iter()
                .filter(|launcher| launcher.value != "native" || supports_linux(&self.platforms))
                .map(|launcher| (launcher.value.clone(), launcher.label.clone()))
                .collect(),
        );
        if self.draft.launcher != "native" {
            let previous_runner = self.draft.runner_choice.clone();
            let mut runner_options = setup
                .options
                .runners
                .iter()
                .map(|runner| {
                    (
                        runner.name.clone(),
                        format!(
                            "{}{}",
                            if runner.recommended { "★ " } else { "" },
                            runner.name
                        ),
                    )
                })
                .collect::<Vec<_>>();
            runner_options.push((OTHER.into(), "Other…".into()));
            combo_vec(ui, "Runner", &mut self.draft.runner_choice, runner_options);
            if previous_runner != self.draft.runner_choice {
                self.draft.version_choice.clear();
                self.draft.version_custom.clear();
            }
            if self.draft.runner_choice == OTHER {
                text_field(ui, "Runner name", &mut self.draft.runner_custom, 100);
            }
            let runner_name = self.runner_name();
            let runner = setup
                .options
                .runners
                .iter()
                .find(|runner| runner.name == runner_name);
            let mut version_options = vec![(String::new(), "Choose a version…".into())];
            if let Some(runner) = runner {
                version_options.extend(
                    runner
                        .versions
                        .iter()
                        .map(|version| (version.clone(), version.clone())),
                );
            }
            version_options.push((OTHER.into(), "Other…".into()));
            combo_vec(
                ui,
                "Version",
                &mut self.draft.version_choice,
                version_options,
            );
            if self.draft.version_choice == OTHER || self.draft.version_choice.is_empty() {
                text_field(ui, "Version", &mut self.draft.version_custom, 100);
            }
            if !setup.installed_runners.is_empty() {
                ui.label("Installed on this machine");
                ui.horizontal_wrapped(|ui| {
                    for name in &setup.installed_runners {
                        if ui.small_button(name).clicked() {
                            self.select_installed_runner(name, &setup.options.runners);
                        }
                    }
                });
            }
        }
        text_field(ui, "Launch options", &mut self.draft.launch_args, 500);
    }

    fn render_system(&mut self, ui: &mut egui::Ui, options: &SystemOptions) {
        ui.separator();
        ui.label(egui::RichText::new("Your system").strong());
        let Some(system) = &mut self.draft.system else {
            return;
        };
        text_field(ui, "Distribution", &mut system.distro, 200);
        text_field(ui, "Kernel", &mut system.kernel, 100);
        text_field(ui, "CPU", &mut system.cpu, 200);
        combo(
            ui,
            "CPU vendor",
            &mut system.cpu_vendor,
            values_as_options(&options.cpu_vendors),
        );
        text_field(ui, "GPU", &mut system.gpu_model, 200);
        combo(
            ui,
            "GPU vendor",
            &mut system.gpu_vendor,
            values_as_options(&options.gpu_vendors),
        );
        text_field(ui, "Driver version", &mut system.driver_version, 100);
        text_field(ui, "Desktop", &mut system.desktop, 100);
        combo(
            ui,
            "Architecture",
            &mut system.architecture,
            options.architectures.clone(),
        );
        combo(
            ui,
            "Display server",
            &mut system.display_server,
            options.display_servers.clone(),
        );
        text_field(ui, "RAM (GB)", &mut system.ram_gb, 10);
    }

    fn runner_name(&self) -> String {
        if self.draft.runner_choice == OTHER {
            self.draft.runner_custom.trim().to_string()
        } else {
            self.draft.runner_choice.clone()
        }
    }

    fn runner_version(&self) -> String {
        if self.draft.version_choice == OTHER || self.draft.version_choice.is_empty() {
            self.draft.version_custom.trim().to_string()
        } else {
            self.draft.version_choice.clone()
        }
    }

    fn select_installed_runner(&mut self, name: &str, options: &[RunnerOption]) {
        if let Some(runner) = options.iter().find(|runner| {
            name.get(..runner.name.len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(&runner.name))
        }) {
            self.draft.runner_choice = runner.name.clone();
            let version = name
                .get(runner.name.len()..)
                .unwrap_or_default()
                .trim_start_matches(|character| matches!(character, '-' | '_' | ' '))
                .to_string();
            if runner.versions.iter().any(|known| known == &version) {
                self.draft.version_choice = version;
                self.draft.version_custom.clear();
            } else {
                self.draft.version_choice = OTHER.into();
                self.draft.version_custom = version;
            }
        } else {
            self.draft.runner_choice = OTHER.into();
            self.draft.runner_custom = name.to_string();
            self.draft.version_choice = OTHER.into();
            self.draft.version_custom.clear();
        }
    }

    fn submit(&mut self, context: &egui::Context) {
        self.error = None;
        self.notice = None;
        let native = self.draft.launcher == "native";
        let runner_name = self.runner_name();
        let runner_version = self.runner_version();
        if !native && (runner_name.is_empty() || runner_version.is_empty()) {
            self.error = Some("Choose a runner and its version.".into());
            return;
        }
        let Some(system) = self.draft.system.clone() else {
            self.error = Some("System information is not ready.".into());
            return;
        };
        if self.setup.is_none() {
            self.error = Some("Report options are not ready.".into());
            return;
        }
        let body = report_body(&self.draft, system, native, runner_name, runner_version);
        let slug = self.slug.clone();
        let generation = self.generation;
        let sender = self.tx.clone();
        let context = context.clone();
        self.saving = true;
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(async {
                        let token = crate::credentials::load_token()?
                            .ok_or("Sign in from Settings before submitting a report.")?;
                        crate::api::request(
                            reqwest::Method::POST,
                            super::API_BASE.to_string(),
                            format!("/games/{slug}/reports"),
                            Some(token),
                            Some(body),
                        )
                        .await
                        .map(|_| ())
                    })
                });
            let _ = sender.send(Task::Submitted(generation, result));
            context.request_repaint();
        });
    }
}

impl Draft {
    fn from_setup(setup: &Setup) -> Self {
        let launcher = setup
            .options
            .launchers
            .iter()
            .find(|launcher| launcher.value == "steam")
            .or_else(|| setup.options.launchers.first())
            .map(|launcher| launcher.value.clone())
            .unwrap_or_default();
        let runner_choice = setup
            .options
            .runners
            .iter()
            .find(|runner| runner.recommended)
            .or_else(|| setup.options.runners.first())
            .map(|runner| runner.name.clone())
            .unwrap_or_default();
        let system = setup.system.clone();
        Self {
            launcher,
            runner_choice,
            starts: "yes".into(),
            tweaks: "none".into(),
            impact: "none".into(),
            performance: "smooth".into(),
            system: Some(system),
            rating: "platinum".into(),
            ..Self::default()
        }
    }
}

fn supports_linux(platforms: &[String]) -> bool {
    platforms.is_empty()
        || platforms
            .iter()
            .any(|platform| platform.to_ascii_lowercase().contains("linux"))
}

fn choice_group(
    ui: &mut egui::Ui,
    label: &str,
    selected: &mut String,
    choices: &BTreeMap<String, String>,
) {
    ui.label(label);
    ui.horizontal_wrapped(|ui| {
        for (key, value) in choices {
            ui.selectable_value(selected, key.clone(), value);
        }
    });
}

fn combo(ui: &mut egui::Ui, label: &str, selected: &mut String, options: BTreeMap<String, String>) {
    combo_vec(ui, label, selected, options.into_iter().collect::<Vec<_>>());
}

fn values_as_options(options: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    options
        .values()
        .map(|value| (value.clone(), value.clone()))
        .collect()
}

fn combo_vec(
    ui: &mut egui::Ui,
    label: &str,
    selected: &mut String,
    options: Vec<(String, String)>,
) {
    let selected_label = options
        .iter()
        .find(|(value, _)| value == selected)
        .map_or("Select…", |(_, label)| label);
    egui::ComboBox::from_label(label)
        .selected_text(selected_label)
        .show_ui(ui, |ui| {
            for (value, label) in options {
                ui.selectable_value(selected, value, label);
            }
        });
}

fn text_field(ui: &mut egui::Ui, label: &str, value: &mut String, max_chars: usize) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(
            egui::TextEdit::singleline(value)
                .desired_width(f32::INFINITY)
                .char_limit(max_chars),
        );
    });
}

fn suggested_rating(draft: &Draft) -> &'static str {
    if draft.starts == "no" {
        return "broken";
    }
    let mut rating = match draft.impact.as_str() {
        "unplayable" => "bronze",
        "significant" => "silver",
        "minor" => "gold",
        _ if draft.tweaks == "needed" => "gold",
        _ => "platinum",
    };
    if draft.performance == "poor" && rating_index(rating) > rating_index("silver") {
        rating = "silver";
    }
    rating
}

fn allowed_ratings(draft: &Draft) -> Vec<(&'static str, &'static str)> {
    let index = rating_index(suggested_rating(draft));
    let start = index.saturating_sub(1);
    let end = (index + 2).min(RATINGS.len());
    (start..end)
        .map(|index| (RATINGS[index], RATING_LABELS[index]))
        .collect()
}

fn rating_index(rating: &str) -> usize {
    RATINGS
        .iter()
        .position(|known| *known == rating)
        .unwrap_or(0)
}

fn report_body(
    draft: &Draft,
    system: ReportSystem,
    native: bool,
    runner_name: String,
    runner_version: String,
) -> Value {
    let survey = if draft.starts == "no" {
        json!({ "starts": "no" })
    } else {
        json!({
            "starts": draft.starts,
            "tweaks": draft.tweaks,
            "impact": draft.impact,
            "performance": draft.performance,
            "issues": draft.issues
        })
    };
    let mut body = json!({
        "launcher": draft.launcher,
        "runnerName": if native { "" } else { &runner_name },
        "runnerVersion": if native { "" } else { &runner_version },
        "rating": draft.rating,
        "survey": survey,
        "system": system
    });
    if !draft.launch_args.trim().is_empty() {
        body["launchArgs"] = json!(draft.launch_args.trim());
    }
    if !draft.notes.trim().is_empty() {
        body["notes"] = json!(draft.notes.trim());
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_report_options_from_the_api_shape() {
        let options: ReportOptions = serde_json::from_value(json!({
            "launchers": [{"value": "steam", "label": "Steam"}],
            "runners": [{"name": "GE-Proton", "versions": ["10-10"], "recommended": true}],
            "survey": {
                "starts": {"yes": "Yes", "no": "No"},
                "tweaks": {"none": "None", "needed": "Needed"},
                "impact": {"none": "None", "minor": "Minor"},
                "performance": {"smooth": "Smooth", "poor": "Poor"},
                "issues": {"crashes": "Crashes"}
            },
            "system": {
                "cpuVendors": {"unknown": "Unknown", "intel": "Intel"},
                "gpuVendors": {"unknown": "Unknown", "amd": "AMD"},
                "architectures": {"x86_64": "x86_64"},
                "displayServers": {"wayland": "Wayland"}
            }
        }))
        .unwrap();

        assert_eq!(options.runners[0].versions, ["10-10"]);
        assert_eq!(
            values_as_options(&options.system.cpu_vendors)["Intel"],
            "Intel"
        );
        assert_eq!(options.survey.issues["crashes"], "Crashes");
    }

    #[test]
    fn rating_suggestion_matches_web_questionnaire_rules() {
        let mut draft = Draft {
            starts: "yes".into(),
            tweaks: "none".into(),
            impact: "none".into(),
            performance: "smooth".into(),
            ..Draft::default()
        };
        assert_eq!(suggested_rating(&draft), "platinum");
        draft.impact = "significant".into();
        assert_eq!(suggested_rating(&draft), "silver");
        draft.impact = "none".into();
        draft.performance = "poor".into();
        assert_eq!(suggested_rating(&draft), "silver");
        draft.starts = "no".into();
        assert_eq!(suggested_rating(&draft), "broken");
    }

    #[test]
    fn native_report_omits_runner_and_unset_optional_fields() {
        let draft = Draft {
            launcher: "native".into(),
            starts: "no".into(),
            rating: "broken".into(),
            ..Draft::default()
        };
        let body = report_body(
            &draft,
            ReportSystem {
                distro: "Linux".into(),
                kernel: String::new(),
                cpu: String::new(),
                cpu_vendor: String::new(),
                gpu_model: String::new(),
                gpu_vendor: String::new(),
                driver_version: String::new(),
                desktop: String::new(),
                architecture: String::new(),
                display_server: String::new(),
                ram_gb: String::new(),
            },
            true,
            "ignored".into(),
            "ignored".into(),
        );
        assert_eq!(body["runnerName"], "");
        assert_eq!(body["runnerVersion"], "");
        assert_eq!(body["survey"], json!({ "starts": "no" }));
        assert!(body.get("notes").is_none());
        assert!(body.get("launchArgs").is_none());
    }
}

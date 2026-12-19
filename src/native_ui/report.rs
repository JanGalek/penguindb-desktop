use super::components;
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
    #[serde(default)]
    storefronts: Vec<LauncherOption>,
    #[serde(default)]
    clients: Vec<LauncherOption>,
    runners: Vec<RunnerOption>,
    #[serde(default, rename = "installedComponents")]
    installed_components: Vec<String>,
    survey: SurveyOptions,
    system: SystemOptions,
}

#[derive(Clone)]
struct Setup {
    options: ReportOptions,
    system: ReportSystem,
    installed_runners: Vec<String>,
    runner_warning: Option<String>,
    configured_runner: Option<(String, String)>,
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
    storefront: String,
    client_types: Vec<String>,
    runner_choice: String,
    runner_custom: String,
    version_choice: String,
    version_custom: String,
    launch_args: String,
    components: [String; 4],
    starts: String,
    tweaks: String,
    impact: String,
    performance: String,
    issues: Vec<String>,
    system: Option<ReportSystem>,
    rating: String,
    notes: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub(super) struct InstalledComponent {
    pub(super) method: String,
    pub(super) name: String,
    pub(super) note: Option<String>,
}

const COMPONENT_METHODS: [(&str, &str); 4] = [
    ("winetricks", "Winetricks components"),
    ("protontricks", "Protontricks components"),
    ("manual", "Manually installed components"),
    ("package", "Linux packages"),
];

fn supports_components(options: &ReportOptions) -> bool {
    COMPONENT_METHODS.iter().all(|(method, _)| {
        options
            .installed_components
            .iter()
            .any(|supported| supported == method)
    })
}

fn parse_components(fields: &[String; 4]) -> Result<Vec<InstalledComponent>, String> {
    let mut result = Vec::new();
    for ((method, _), field) in COMPONENT_METHODS.iter().zip(fields) {
        for line in field.lines().filter(|line| !line.trim().is_empty()) {
            let (name, note) = line.split_once('|').unwrap_or((line, ""));
            let name = name.trim();
            let note = note.trim();
            if name.is_empty()
                || name.chars().count() > 200
                || note.chars().count() > 500
                || name
                    .chars()
                    .chain(note.chars())
                    .any(|c| c.is_ascii_control())
                || (matches!(*method, "winetricks" | "protontricks")
                    && (!name.as_bytes()[0].is_ascii_alphanumeric()
                        || !name
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))))
            {
                return Err("Invalid components. Use one component per line; Winetricks and Protontricks entries must be valid verbs.".into());
            }
            result.push(InstalledComponent {
                method: (*method).into(),
                name: name.into(),
                note: (!note.is_empty()).then(|| note.to_owned()),
            });
        }
    }
    if result.len() > 40 {
        return Err("Use at most 40 installed components.".into());
    }
    Ok(result)
}

enum Task {
    Loaded(u64, Result<Setup, String>),
    Submitted(u64, Result<(), String>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Step {
    #[default]
    Setup,
    Starts,
    Tweaks,
    Performance,
    System,
    Result,
}

impl Step {
    fn title(self) -> &'static str {
        match self {
            Self::Setup => "Setup",
            Self::Starts => "Does it start?",
            Self::Tweaks => "Tweaks and problems",
            Self::Performance => "Performance",
            Self::System => "Your system",
            Self::Result => "Result",
        }
    }
}

pub(super) struct State {
    generation: u64,
    open: bool,
    loading: bool,
    saving: bool,
    slug: String,
    title: String,
    platforms: Vec<String>,
    launcher_target: Option<(String, String)>,
    setup: Option<Setup>,
    draft: Draft,
    step: Step,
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
            launcher_target: None,
            setup: None,
            draft: Draft::default(),
            step: Step::Setup,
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
        launcher_target: Option<(String, String)>,
        context: &egui::Context,
    ) {
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.slug = slug;
        self.title = title;
        self.platforms = platforms;
        self.launcher_target = launcher_target.clone();
        self.open = true;
        self.loading = true;
        self.saving = false;
        self.setup = None;
        self.draft = Draft::default();
        self.step = Step::Setup;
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
                            crate::runner_usage::report_runners(launcher_target),
                        );
                        let options: ReportOptions = serde_json::from_value(options?)
                            .map_err(|error| format!("Invalid report options: {error}"))?;
                        let (installed_runners, configured_runner, warnings) = match runners {
                            Ok(runners) => {
                                (runners.installed, runners.configured, runners.warnings)
                            }
                            Err(error) => (Vec::new(), None, vec![error]),
                        };
                        Ok(Setup {
                            options,
                            system: system.into(),
                            installed_runners,
                            runner_warning: (!warnings.is_empty()).then(|| warnings.join("\n")),
                            configured_runner,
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
                            if let Some((launcher, name)) = &setup.configured_runner {
                                self.draft.launcher = launcher.clone();
                                self.select_installed_runner(name, &setup.options.runners);
                            }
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
        super::components::dialog(
            context,
            components::WebIcon::Plus.label(
                &context.global_style(),
                &format!("Report compatibility · {}", self.title),
                20.0,
                super::PURPLE,
            ),
        )
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_width(760.0)
        .default_height(620.0)
        .max_height((context.content_rect().height() - 24.0).max(1.0))
        .frame(components::panel().fill(super::PANEL).inner_margin(18))
        .show(context, |ui| self.render_form(ui, context));
        self.open = self.open && open;
    }

    fn render_form(&mut self, ui: &mut egui::Ui, context: &egui::Context) {
        if self.loading {
            super::components::loading_message(
                ui,
                "Loading report options and detecting your system…",
            );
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
                    self.launcher_target.clone(),
                    context,
                );
            }
            return;
        };

        let steps = self.steps();
        let index = steps
            .iter()
            .position(|step| *step == self.step)
            .expect("The current report step must be active");
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(self.step.title()).size(18.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("{} / {}", index + 1, steps.len()))
                        .small()
                        .color(super::MUTED),
                );
            });
        });
        ui.add(
            egui::ProgressBar::new((index + 1) as f32 / steps.len() as f32)
                .fill(super::PURPLE)
                .desired_width(ui.available_width())
                .desired_height(6.0),
        );
        ui.add_space(12.0);
        if self.step == Step::Setup {
            if let Some(warning) = &setup.runner_warning {
                ui.colored_label(
                    egui::Color32::from_rgb(252, 211, 77),
                    format!("Runner detection needs attention; select missing details manually: {warning}"),
                );
            }
        }
        ui.add_enabled_ui(!self.saving, |ui| {
        egui::ScrollArea::vertical()
            .id_salt(("report-wizard", self.generation, self.step))
            .max_height(
                (ui.available_height() - 100.0)
                    .min(context.content_rect().height() - 240.0)
                    .clamp(100.0, 560.0),
            )
            .show(ui, |ui| {
                components::column_panel(ui, components::panel(), ui.available_width(), |ui| {
                    match self.step {
                    Step::Setup => self.render_setup(ui, &setup),
                    Step::Starts => {
                    if choice_group(
                        ui,
                        "Does it start?",
                        &mut self.draft.starts,
                        &setup.options.survey.starts,
                        &["yes", "no"],
                    ) { self.error = None; }
                    ui.label(egui::RichText::new(
                        "If it does not start, we will skip the questions about problems and performance.")
                        .color(super::MUTED).line_height(Some(22.0)));
                    }
                    Step::Tweaks => {
                        if choice_group(
                            ui,
                            "Did you have to tweak anything?",
                            &mut self.draft.tweaks,
                            &setup.options.survey.tweaks,
                            &["none", "needed"],
                        ) { self.error = None; }
                        ui.label(egui::RichText::new("Problems you noticed (optional)").strong());
                        for (key, label) in &setup.options.survey.issues {
                            let selected = self.draft.issues.contains(key);
                            if choice_card(ui, label, selected, choice_icon(key), egui::Color32::from_rgb(252, 211, 77)).clicked() {
                                self.error = None;
                                if !selected {
                                    self.draft.issues.push(key.clone());
                                } else {
                                    self.draft.issues.retain(|issue| issue != key);
                                }
                            }
                        }
                        if choice_group(
                            ui,
                            "How bad are the problems?",
                            &mut self.draft.impact,
                            &setup.options.survey.impact,
                            &["none", "minor", "significant", "unplayable"],
                        ) { self.error = None; }
                    }
                    Step::Performance => {
                        if choice_group(
                            ui,
                            "How is performance?",
                            &mut self.draft.performance,
                            &setup.options.survey.performance,
                            &["smooth", "ok", "poor"],
                        ) { self.error = None; }
                    }
                    Step::System => {
                        ui.label(components::WebIcon::Computer.label(ui.style(), "System information", 16.0, super::PURPLE));
                        ui.label(egui::RichText::new(
                            "Detected automatically. Review or edit the details before continuing.")
                            .color(super::MUTED).line_height(Some(22.0)));
                        ui.add_space(8.0);
                        self.render_system(ui, &setup.options.system);
                    }
                    Step::Result => self.render_result(ui, &setup),
                    }
                });
            });
        });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);
        if let Some(error) = &self.error {
            super::components::status_message(ui, error, super::components::StatusKind::Error);
        }
        if let Some(notice) = &self.notice {
            super::components::status_message(ui, notice, super::components::StatusKind::Success);
        }
        if self.saving {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Submitting report…");
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Cancel").clicked() {
                    self.open = false;
                }
                if self.step != Step::Setup
                    && ui
                        .button(components::WebIcon::ArrowLeft.label(
                            ui.style(),
                            "Back",
                            13.0,
                            super::PURPLE,
                        ))
                        .clicked()
                {
                    self.back();
                }
                if self.step == Step::Result {
                    if ui
                        .add(components::primary_button("Submit report"))
                        .clicked()
                    {
                        self.submit(context);
                    }
                } else if ui
                    .add(
                        egui::Button::new(components::WebIcon::ArrowRight.label(
                            ui.style(),
                            "Next",
                            13.0,
                            super::BACKGROUND,
                        ))
                        .fill(super::PURPLE),
                    )
                    .clicked()
                {
                    self.next();
                }
            });
        }
    }

    fn steps(&self) -> Vec<Step> {
        let mut steps = vec![Step::Setup, Step::Starts];
        if self.draft.starts != "no" {
            steps.extend([Step::Tweaks, Step::Performance]);
        }
        steps.extend([Step::System, Step::Result]);
        steps
    }

    fn step_error(&self) -> Option<&'static str> {
        let Some(setup) = &self.setup else {
            return Some("Report options are not ready.");
        };
        match self.step {
            Step::Setup if self.draft.launcher.is_empty() => Some("Choose a launcher."),
            Step::Setup
                if self.draft.launcher != "native"
                    && (self.runner_name().is_empty() || self.runner_version().is_empty()) =>
            {
                Some("Choose a runner and its version.")
            }
            Step::Starts if !setup.options.survey.starts.contains_key(&self.draft.starts) => {
                Some("Please answer the question to continue.")
            }
            Step::Tweaks
                if !setup.options.survey.tweaks.contains_key(&self.draft.tweaks)
                    || !setup.options.survey.impact.contains_key(&self.draft.impact) =>
            {
                Some("Please answer the questions about tweaks and impact to continue.")
            }
            Step::Performance
                if !setup
                    .options
                    .survey
                    .performance
                    .contains_key(&self.draft.performance) =>
            {
                Some("Please answer the question to continue.")
            }
            Step::System if self.draft.system.is_none() => Some("System information is not ready."),
            _ => None,
        }
    }

    fn next(&mut self) {
        if let Some(error) = self.step_error() {
            self.error = Some(error.into());
            return;
        }
        let steps = self.steps();
        let index = steps
            .iter()
            .position(|step| *step == self.step)
            .expect("The current report step must be active");
        if let Some(step) = steps.get(index + 1) {
            self.step = *step;
            self.error = None;
            if self.step == Step::Result {
                self.draft.rating = suggested_rating(&self.draft).into();
            }
        }
    }

    fn back(&mut self) {
        let steps = self.steps();
        let index = steps
            .iter()
            .position(|step| *step == self.step)
            .expect("The current report step must be active");
        if index > 0 {
            self.step = steps[index - 1];
            self.error = None;
        }
    }

    fn render_result(&mut self, ui: &mut egui::Ui, setup: &Setup) {
        let suggestion = suggested_rating(&self.draft);
        let allowed = allowed_ratings(&self.draft);
        if !allowed
            .iter()
            .any(|(rating, _)| *rating == self.draft.rating)
        {
            self.draft.rating = suggestion.into();
        }
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new("Suggested rating")
                    .small()
                    .color(super::MUTED),
            );
            ui.label(
                egui::RichText::new(RATING_LABELS[rating_index(suggestion)])
                    .size(22.0)
                    .strong()
                    .color(components::rating_color(suggestion)),
            );
            ui.label(
                egui::RichText::new("You can change the rating by one tier if you disagree.")
                    .color(super::MUTED),
            );
        });
        ui.add_space(12.0);
        combo_vec(
            ui,
            "Rating",
            &mut self.draft.rating,
            allowed
                .into_iter()
                .map(|(key, label)| (key.to_string(), label.to_string()))
                .collect(),
        );
        ui.add_space(12.0);
        ui.label(egui::RichText::new("Report summary").strong());
        let launcher = setup
            .options
            .launchers
            .iter()
            .find(|launcher| launcher.value == self.draft.launcher)
            .map_or(self.draft.launcher.as_str(), |launcher| {
                launcher.label.as_str()
            });
        summary_row(ui, "Launcher", launcher);
        if !self.draft.storefront.is_empty() {
            let label = setup
                .options
                .storefronts
                .iter()
                .find(|option| option.value == self.draft.storefront)
                .map_or(self.draft.storefront.as_str(), |option| {
                    option.label.as_str()
                });
            summary_row(ui, "Storefront", label);
        }
        if !self.draft.client_types.is_empty() {
            let labels = self
                .draft
                .client_types
                .iter()
                .map(|code| {
                    setup
                        .options
                        .clients
                        .iter()
                        .find(|option| &option.value == code)
                        .map_or(code.as_str(), |option| option.label.as_str())
                })
                .collect::<Vec<_>>()
                .join(", ");
            summary_row(ui, "Gaming clients", &labels);
        }
        if self.draft.launcher == "native" {
            summary_row(ui, "Build", "Native Linux");
        } else {
            summary_row(
                ui,
                "Runner",
                &format!("{} · {}", self.runner_name(), self.runner_version()),
            );
        }
        if let Some(system) = &self.draft.system {
            summary_row(ui, "Distribution", &system.distro);
            summary_row(ui, "CPU", &system.cpu);
            summary_row(ui, "GPU", &system.gpu_model);
        }
        if !self.draft.launch_args.trim().is_empty() {
            summary_row(ui, "Launch options", &self.draft.launch_args);
        }
        ui.add_space(12.0);
        ui.label(egui::RichText::new("Installed components (optional)").strong());
        if supports_components(&setup.options) {
            ui.label(egui::RichText::new("One component per line; optionally add a note after |. For Winetricks and Protontricks, enter verbs only.").small().color(super::MUTED));
            for ((_, label), value) in COMPONENT_METHODS
                .iter()
                .zip(self.draft.components.iter_mut())
            {
                components::form_field(
                    ui,
                    *label,
                    egui::TextEdit::multiline(value)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2)
                        .char_limit(5000)
                        .hint_text("Component | optional note"),
                );
            }
        } else {
            ui.label(
                egui::RichText::new(
                    "This server or cached report options do not support installed components yet.",
                )
                .small()
                .color(super::MUTED),
            );
        }
        ui.add_space(12.0);
        components::form_field(
            ui,
            "Notes (optional)",
            egui::TextEdit::multiline(&mut self.draft.notes)
                .desired_width(f32::INFINITY)
                .desired_rows(4)
                .char_limit(5000)
                .hint_text("What worked, what did not, any fixes…"),
        );
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Sign in from Settings before submitting a report.")
                .small()
                .color(super::MUTED),
        );
    }

    fn render_setup(&mut self, ui: &mut egui::Ui, setup: &Setup) {
        ui.label(egui::RichText::new("Setup").strong().color(super::PURPLE));
        ui.add_space(8.0);
        let previous_runner = self.draft.runner_choice.clone();
        let columns = if ui.available_width() >= 580.0 { 2 } else { 1 };
        ui.columns(columns, |columns| {
            let launchers = setup
                .options
                .launchers
                .iter()
                .filter(|launcher| launcher.value != "native" || supports_linux(&self.platforms))
                .map(|launcher| {
                    (
                        launcher.value.clone(),
                        if launcher.value == "native" {
                            components::WebIcon::Linux.label(
                                columns[0].style(),
                                &launcher.label,
                                13.0,
                                egui::Color32::from_rgb(250, 204, 21),
                            )
                        } else {
                            egui::WidgetText::from(launcher.label.clone())
                        },
                    )
                })
                .collect();
            combo_vec(
                &mut columns[0],
                "Launcher",
                &mut self.draft.launcher,
                launchers,
            );
            if self.draft.launcher != "native" {
                let runner_ui = columns.last_mut().expect("At least one setup column");
                let mut runner_options = setup
                    .options
                    .runners
                    .iter()
                    .map(|runner| (runner.name.clone(), runner_label(runner_ui, runner)))
                    .collect::<Vec<_>>();
                runner_options.push((OTHER.into(), egui::WidgetText::from("Other…")));
                combo_vec(
                    runner_ui,
                    "Runner",
                    &mut self.draft.runner_choice,
                    runner_options,
                );
            }
        });
        if !setup.options.storefronts.is_empty() {
            let mut storefronts = vec![(String::new(), egui::WidgetText::from("Not specified"))];
            storefronts.extend(setup.options.storefronts.iter().map(|option| {
                (
                    option.value.clone(),
                    egui::WidgetText::from(option.label.clone()),
                )
            }));
            combo_vec(ui, "Storefront", &mut self.draft.storefront, storefronts);
        }
        if !setup.options.clients.is_empty() {
            ui.label("Gaming clients used (optional)");
            ui.horizontal_wrapped(|ui| {
                for option in &setup.options.clients {
                    let mut selected = self.draft.client_types.contains(&option.value);
                    if ui.checkbox(&mut selected, &option.label).changed() {
                        self.draft.client_types.retain(|code| code != &option.value);
                        if selected {
                            self.draft.client_types.push(option.value.clone());
                        }
                    }
                }
            });
        }
        if self.draft.launcher != "native" {
            if previous_runner != self.draft.runner_choice {
                self.draft.version_choice.clear();
                self.draft.version_custom.clear();
            }
            if self.draft.runner_choice == OTHER {
                text_field(ui, "Runner name", &mut self.draft.runner_custom, 100);
            }
            let versions = version_options(setup, &self.runner_name());
            combo_vec(ui, "Version", &mut self.draft.version_choice, versions);
            if self.draft.version_choice == OTHER || self.draft.version_choice.is_empty() {
                text_field(ui, "Custom version", &mut self.draft.version_custom, 100);
            }
            if !setup.installed_runners.is_empty() {
                ui.add_space(8.0);
                components::column_panel(
                    ui,
                    components::panel().fill(super::BACKGROUND).inner_margin(12),
                    ui.available_width(),
                    |ui| {
                        ui.label(egui::RichText::new("Installed on this machine").strong());
                        ui.label(
                            egui::RichText::new("Select a runner to fill its name and version.")
                                .small()
                                .color(super::MUTED),
                        );
                        egui::ScrollArea::vertical()
                            .id_salt("report-installed-runners")
                            .max_height(160.0)
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for name in &setup.installed_runners {
                                        if ui.button(name).clicked() {
                                            self.select_installed_runner(
                                                name,
                                                &setup.options.runners,
                                            );
                                        }
                                    }
                                });
                            });
                    },
                );
            }
        }
        ui.add_space(8.0);
        text_field(ui, "Launch options", &mut self.draft.launch_args, 500);
    }

    fn render_system(&mut self, ui: &mut egui::Ui, options: &SystemOptions) {
        let Some(system) = &mut self.draft.system else {
            return;
        };
        let count = if ui.available_width() >= 580.0 { 2 } else { 1 };
        for row in (0..11).step_by(count) {
            ui.columns(count, |columns| {
                for (index, ui) in columns.iter_mut().enumerate() {
                    match row + index {
                        0 => text_field(ui, "Distribution", &mut system.distro, 200),
                        1 => text_field(ui, "Kernel", &mut system.kernel, 100),
                        2 => text_field(ui, "CPU", &mut system.cpu, 200),
                        3 => combo(
                            ui,
                            "CPU vendor",
                            &mut system.cpu_vendor,
                            values_as_options(&options.cpu_vendors),
                        ),
                        4 => text_field(ui, "GPU", &mut system.gpu_model, 200),
                        5 => combo(
                            ui,
                            "GPU vendor",
                            &mut system.gpu_vendor,
                            values_as_options(&options.gpu_vendors),
                        ),
                        6 => text_field(ui, "Driver version", &mut system.driver_version, 100),
                        7 => text_field(ui, "Desktop", &mut system.desktop, 100),
                        8 => combo(
                            ui,
                            "Architecture",
                            &mut system.architecture,
                            options.architectures.clone(),
                        ),
                        9 => combo(
                            ui,
                            "Display server",
                            &mut system.display_server,
                            options.display_servers.clone(),
                        ),
                        10 => text_field(ui, "RAM (GB)", &mut system.ram_gb, 10),
                        _ => {}
                    }
                }
            });
        }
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
        if let Some((runner, version)) = split_runner_version(name, options) {
            self.draft.runner_choice = runner.name.clone();
            self.draft.version_choice = version;
            self.draft.version_custom.clear();
        } else {
            self.draft.runner_choice = OTHER.into();
            self.draft.runner_custom = name.to_string();
            self.draft.version_choice = OTHER.into();
            self.draft.version_custom.clear();
        }
    }
}

fn split_runner_version<'a>(
    name: &str,
    options: &'a [RunnerOption],
) -> Option<(&'a RunnerOption, String)> {
    options
        .iter()
        .filter_map(|runner| {
            let mut actual = name
                .char_indices()
                .filter(|(_, c)| c.is_ascii_alphanumeric());
            let mut end = 0;
            for expected in runner.name.chars().filter(char::is_ascii_alphanumeric) {
                let (index, character) = actual.next()?;
                if !character.eq_ignore_ascii_case(&expected) {
                    return None;
                }
                end = index + character.len_utf8();
            }
            let version = name.get(end..)?.trim_start_matches(['-', '_', ' ']);
            if version.is_empty()
                || !(version.starts_with(|c: char| c.is_ascii_digit())
                    || version.eq_ignore_ascii_case("Experimental")
                    || runner.versions.iter().any(|known| known == version))
            {
                return None;
            }
            Some((runner, version.to_string()))
        })
        .max_by_key(|(runner, _)| runner.name.len())
}

fn version_options(setup: &Setup, runner_name: &str) -> Vec<(String, String)> {
    let mut options = vec![(String::new(), "Choose a version…".into())];
    if let Some(runner) = setup
        .options
        .runners
        .iter()
        .find(|runner| runner.name == runner_name)
    {
        for name in &setup.installed_runners {
            if let Some((installed, version)) = split_runner_version(name, &setup.options.runners) {
                if installed.name == runner.name
                    && !runner.versions.contains(&version)
                    && !options.iter().any(|(value, _)| value == &version)
                {
                    options.push((version.clone(), format!("{version} · Installed")));
                }
            }
        }
        for version in &runner.versions {
            if !options.iter().any(|(value, _)| value == version) {
                let installed = setup.installed_runners.iter().any(|name| {
                    split_runner_version(name, &setup.options.runners).is_some_and(
                        |(installed, local)| installed.name == runner.name && &local == version,
                    )
                });
                options.push((
                    version.clone(),
                    if installed {
                        format!("{version} · Installed")
                    } else {
                        version.clone()
                    },
                ));
            }
        }
    }
    options.push((OTHER.into(), "Other…".into()));
    options
}

impl State {
    fn submit(&mut self, context: &egui::Context) {
        self.error = None;
        self.notice = None;
        if self.step != Step::Result {
            self.error = Some("Complete the report wizard before submitting.".into());
            return;
        }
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
        let components = match parse_components(&self.draft.components) {
            Ok(components) => components,
            Err(error) => {
                self.error = Some(error);
                return;
            }
        };
        if !components.is_empty()
            && !self
                .setup
                .as_ref()
                .is_some_and(|setup| supports_components(&setup.options))
        {
            self.error = Some("The server does not support installed components. Refresh report options before submitting.".into());
            return;
        }
        let mut body = report_body(&self.draft, system, native, runner_name, runner_version);
        if !components.is_empty() {
            body["installedComponents"] = json!(components);
        }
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
    order: &[&str],
) -> bool {
    ui.label(egui::RichText::new(label).strong());
    let mut changed = false;
    let choices = order
        .iter()
        .filter_map(|key| choices.get_key_value(*key))
        .chain(
            choices
                .iter()
                .filter(|(key, _)| !order.contains(&key.as_str())),
        );
    for (key, value) in choices {
        if choice_card(
            ui,
            value,
            *selected == *key,
            choice_icon(key),
            super::PURPLE,
        )
        .clicked()
            && *selected != *key
        {
            *selected = key.clone();
            changed = true;
        }
    }
    ui.add_space(8.0);
    changed
}

pub(super) fn choice_icon(key: &str) -> Option<components::WebIcon> {
    use components::WebIcon;
    match key {
        "yes" => Some(WebIcon::CircleCheck),
        "no" => Some(WebIcon::CircleXmark),
        "smooth" => Some(WebIcon::Bolt),
        "ok" => Some(WebIcon::Gauge),
        "poor" => Some(WebIcon::Hourglass),
        "audio" => Some(WebIcon::Volume),
        "graphics" => Some(WebIcon::Image),
        "input" => Some(WebIcon::Gamepad),
        "performance" => Some(WebIcon::GaugeHigh),
        "stability" => Some(WebIcon::Bug),
        "windowing" => Some(WebIcon::Expand),
        "video" => Some(WebIcon::Film),
        "saves" => Some(WebIcon::Save),
        "online" => Some(WebIcon::Globe),
        "install" => Some(WebIcon::Download),
        _ => None,
    }
}

fn choice_card(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    icon: Option<components::WebIcon>,
    accent: egui::Color32,
) -> egui::Response {
    let text = icon.map_or_else(
        || egui::RichText::new(label).size(14.0).into(),
        |icon| icon.label(ui.style(), label, 14.0, accent),
    );
    let response = ui.add(
        egui::Button::new("")
            .left_text(text)
            .selected(selected)
            .min_size(egui::vec2(ui.available_width(), 44.0))
            .fill(if selected {
                accent.gamma_multiply(0.16)
            } else {
                super::BACKGROUND
            })
            .stroke(egui::Stroke::new(
                1.0,
                if selected { accent } else { super::BORDER },
            ))
            .corner_radius(12),
    );
    if response.hovered() {
        ui.painter().rect_stroke(
            response.rect,
            12,
            egui::Stroke::new(1.0, accent),
            egui::StrokeKind::Inside,
        );
    }
    response
}

fn summary_row(ui: &mut egui::Ui, label: &str, value: &str) {
    if value.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(format!("{label}:")).color(super::MUTED));
        ui.label(value);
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

fn combo_vec<T: Into<egui::WidgetText>>(
    ui: &mut egui::Ui,
    label: &str,
    selected: &mut String,
    options: Vec<(String, T)>,
) {
    let options: Vec<_> = options
        .into_iter()
        .map(|(value, label)| (value, label.into()))
        .collect();
    let selected_label = options
        .iter()
        .find(|(value, _)| value == selected)
        .map_or_else(
            || egui::WidgetText::from("Select…"),
            |(_, label)| label.clone(),
        );
    ui.label(label);
    egui::ComboBox::from_id_salt(("report-field", label))
        .width(ui.available_width())
        .truncate()
        .selected_text(selected_label)
        .show_ui(ui, |ui| {
            for (value, label) in options {
                ui.selectable_value(selected, value, label);
            }
        });
}

fn runner_label(ui: &egui::Ui, runner: &RunnerOption) -> egui::WidgetText {
    if !runner.recommended {
        return runner.name.clone().into();
    }
    let mut job = egui::text::LayoutJob::default();
    components::WebIcon::Star
        .text(14.0, egui::Color32::from_rgb(250, 204, 21))
        .append_to(
            &mut job,
            ui.style(),
            egui::FontSelection::Default,
            egui::Align::Center,
        );
    egui::RichText::new(format!(" {}", runner.name)).append_to(
        &mut job,
        ui.style(),
        egui::FontSelection::Default,
        egui::Align::Center,
    );
    job.into()
}

fn text_field(ui: &mut egui::Ui, label: &str, value: &mut String, max_chars: usize) {
    components::form_field(
        ui,
        label,
        egui::TextEdit::singleline(value)
            .desired_width(f32::INFINITY)
            .char_limit(max_chars),
    );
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
    if !draft.storefront.is_empty() {
        body["storefront"] = json!(draft.storefront);
    }
    if !draft.client_types.is_empty() {
        body["clientTypes"] = json!(draft.client_types);
    }
    if !draft.notes.trim().is_empty() {
        body["notes"] = json!(draft.notes.trim());
    }
    body
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/report.rs"]
mod tests;

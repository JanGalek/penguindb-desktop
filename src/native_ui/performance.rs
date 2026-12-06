use super::{
    Color32, CornerRadius, Frame, Margin, NativeApp, RichText, Stroke, BORDER, MUTED, PURPLE,
    SURFACE,
};
use crate::performance::{Action, Manager, PerformanceStatus, Tool, ToolUpdate};
use eframe::egui;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    Gaming,
    Monitoring,
    Other,
}

#[derive(Clone, Copy)]
struct ToolInfo {
    id: Tool,
    category: Category,
    group: &'static str,
    name: &'static str,
    description: &'static str,
    note: Option<&'static str>,
    url: Option<&'static str>,
    opt_in: bool,
}

const TOOLS: [ToolInfo; 10] = [
    ToolInfo {
        id: Tool::Gamemode,
        category: Category::Gaming,
        group: "Performance",
        name: "GameMode",
        description: "Temporarily applies performance optimisations while a game runs.",
        note: None,
        url: None,
        opt_in: false,
    },
    ToolInfo {
        id: Tool::Gamescope,
        category: Category::Gaming,
        group: "Display & visuals",
        name: "Gamescope",
        description: "Runs games in a dedicated compositor with scaling and display options.",
        note: None,
        url: None,
        opt_in: false,
    },
    ToolInfo {
        id: Tool::Vkbasalt,
        category: Category::Gaming,
        group: "Display & visuals",
        name: "vkBasalt",
        description: "Adds post-processing effects to Vulkan games; it may reduce performance.",
        note: None,
        url: None,
        opt_in: false,
    },
    ToolInfo {
        id: Tool::Mangohud,
        category: Category::Monitoring,
        group: "Monitoring & overlays",
        name: "MangoHud",
        description: "Shows FPS, frame times and hardware statistics in games.",
        note: None,
        url: None,
        opt_in: false,
    },
    ToolInfo {
        id: Tool::Goverlay,
        category: Category::Monitoring,
        group: "Monitoring & overlays",
        name: "Goverlay",
        description: "Graphical configuration for MangoHud and other gaming tools.",
        note: None,
        url: None,
        opt_in: false,
    },
    ToolInfo {
        id: Tool::Nvtop,
        category: Category::Monitoring,
        group: "Monitoring & overlays",
        name: "nvtop",
        description: "Terminal monitor for GPU usage and processes.",
        note: None,
        url: None,
        opt_in: true,
    },
    ToolInfo {
        id: Tool::Corectrl,
        category: Category::Monitoring,
        group: "GPU control",
        name: "CoreCtrl",
        description: "Controls hardware settings using profiles.",
        note: Some("Changing clocks, voltage or fan settings can cause instability. Avoid conflicting GPU profiles with LACT."),
        url: Some("https://gitlab.com/corectrl/corectrl"),
        opt_in: true,
    },
    ToolInfo {
        id: Tool::Lact,
        category: Category::Monitoring,
        group: "GPU control",
        name: "LACT",
        description: "Monitors and configures supported AMD, NVIDIA and Intel GPUs.",
        note: Some("GPU tuning can cause instability. Fedora needs the LACT COPR or an upstream RPM; Debian/Ubuntu may need an upstream package. The lactd service requires separate setup and is not enabled here."),
        url: Some("https://github.com/ilya-zlobintsev/LACT#installation"),
        opt_in: true,
    },
    ToolInfo {
        id: Tool::Protontricks,
        category: Category::Other,
        group: "Compatibility",
        name: "Protontricks",
        description: "Runs Winetricks for Steam Proton games.",
        note: Some("Requires Steam and Winetricks; native packages are not available in every distribution."),
        url: Some("https://github.com/Matoking/protontricks#installation"),
        opt_in: true,
    },
    ToolInfo {
        id: Tool::Obsvkcapture,
        category: Category::Other,
        group: "Recording & streaming",
        name: "OBS VkCapture",
        description: "Captures Vulkan and OpenGL games in OBS Studio.",
        note: Some("Often requires manual installation or an additional repository. Flatpak OBS and games need separate Flatpak components."),
        url: Some("https://github.com/nowrep/obs-vkcapture#readme"),
        opt_in: true,
    },
];

enum Task {
    Status(Result<PerformanceStatus, String>),
    Updates(Result<Vec<ToolUpdate>, String>),
    Install(Result<(), String>),
}

pub(super) struct State {
    status: Option<Result<PerformanceStatus, String>>,
    loading: bool,
    busy: bool,
    checking_updates: bool,
    selected: Vec<Tool>,
    action: Action,
    category: Category,
    updates: Option<Result<Vec<ToolUpdate>, String>>,
    plan: Option<Result<String, String>>,
    reviewing: bool,
    selection_error: Option<String>,
    notice: Option<Result<(), String>>,
    initialized: bool,
    tx: Sender<Task>,
    rx: Receiver<Task>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            status: None,
            loading: false,
            busy: false,
            checking_updates: false,
            selected: Vec::new(),
            action: Action::Install,
            category: Category::Gaming,
            updates: None,
            plan: None,
            reviewing: false,
            selection_error: None,
            notice: None,
            initialized: false,
            tx,
            rx,
        }
    }
}

impl State {
    fn load(&mut self, context: &egui::Context) {
        self.loading = true;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(crate::performance::performance_status()));
            let _ = sender.send(Task::Status(result));
            context.request_repaint();
        });
    }

    fn check_updates(
        &mut self,
        manager: Manager,
        status: &PerformanceStatus,
        context: &egui::Context,
    ) {
        let installed = status
            .tools
            .iter()
            .filter(|tool| tool.installed == Some(true))
            .map(|tool| tool.id)
            .collect::<Vec<_>>();
        if installed.is_empty() {
            self.updates = Some(Ok(Vec::new()));
            return;
        }
        self.busy = true;
        self.checking_updates = true;
        self.updates = None;
        self.selection_error = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::performance::check_performance_updates(
                        manager, installed,
                    ))
                });
            let _ = sender.send(Task::Updates(result));
            context.request_repaint();
        });
    }

    fn install(&mut self, manager: Manager, context: &egui::Context) {
        let tools = self.selected.clone();
        let action = self.action;
        let sender = self.tx.clone();
        let context = context.clone();
        self.busy = true;
        self.notice = None;
        self.plan = None;
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::performance::install_performance_tools(
                        manager, action, tools,
                    ))
                });
            let _ = sender.send(Task::Install(result));
            context.request_repaint();
        });
    }

    fn update_selection_defaults(&mut self, status: &PerformanceStatus) {
        self.selected = TOOLS
            .iter()
            .filter(|info| {
                !info.opt_in
                    && eligible(
                        info.id,
                        status,
                        self.action,
                        self.updates
                            .as_ref()
                            .and_then(|updates| updates.as_ref().ok()),
                    )
            })
            .map(|info| info.id)
            .collect();
        self.plan = None;
        self.selection_error = None;
    }

    fn poll(&mut self) {
        while let Ok(task) = self.rx.try_recv() {
            match task {
                Task::Status(result) => {
                    if let Ok(status) = &result {
                        if !self.initialized {
                            self.action = if status
                                .tools
                                .iter()
                                .any(|tool| tool.installed == Some(false))
                            {
                                Action::Install
                            } else {
                                Action::Reinstall
                            };
                            self.update_selection_defaults(status);
                            self.initialized = true;
                        } else {
                            let updates = self
                                .updates
                                .as_ref()
                                .and_then(|result| result.as_ref().ok());
                            self.selected
                                .retain(|tool| eligible(*tool, status, self.action, updates));
                        }
                    }
                    self.status = Some(result);
                    self.loading = false;
                }
                Task::Updates(result) => {
                    self.updates = Some(result);
                    self.busy = false;
                    self.checking_updates = false;
                    self.plan = None;
                }
                Task::Install(result) => {
                    self.notice = Some(result);
                    self.status = None;
                    self.updates = None;
                    self.selected.clear();
                    self.initialized = false;
                    self.busy = false;
                    self.reviewing = false;
                }
            }
        }
    }
}

pub(super) fn page(app: &mut NativeApp, ui: &mut egui::Ui) {
    let state = &mut app.performance_tools;
    let context = ui.ctx().clone();
    ui.set_max_width(1040.0);
    state.poll();
    if state.status.is_none() && !state.loading && !state.busy {
        state.load(&context);
    }

    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            super::components::page_heading(
                ui,
                "Gaming tools",
                "Install, reinstall and check updates for optional gaming tools.",
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(!state.loading && !state.busy, egui::Button::new("Refresh"))
                .clicked()
            {
                state.status = None;
                state.updates = None;
                state.load(&context);
            }
        });
    });

    if state.loading || state.checking_updates || state.busy {
        ui.add_space(10.0);
        ui.label(
            RichText::new(if state.checking_updates {
                "Checking package repositories…"
            } else if state.busy {
                "Running the package manager…"
            } else {
                "Checking installed packages…"
            })
            .color(MUTED),
        );
    }
    if let Some(result) = &state.notice {
        ui.add_space(8.0);
        match result {
            Ok(()) => ui.label(
                RichText::new("Package operation completed; refreshing status…")
                    .color(Color32::from_rgb(110, 231, 183)),
            ),
            Err(error) => ui.label(RichText::new(error).color(Color32::LIGHT_RED)),
        };
    }

    match state.status.clone() {
        Some(Ok(status)) if !state.reviewing => {
            ui.add_space(12.0);
            ui.label(
                RichText::new(format!(
                    "Detected system: {} · {}",
                    status.distro,
                    manager_name(status.manager)
                ))
                .size(12.0)
                .color(MUTED),
            );

            if let Some(manager) = status.manager {
                ui.add_space(10.0);
                let old_action = state.action;
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Action").color(MUTED));
                    ui.selectable_value(&mut state.action, Action::Install, "Install");
                    ui.selectable_value(&mut state.action, Action::Reinstall, "Reinstall");
                    if manager != Manager::Pacman {
                        ui.selectable_value(&mut state.action, Action::Update, "Update");
                    }
                });
                if old_action != state.action {
                    state.update_selection_defaults(&status);
                }

                if ui
                    .add_enabled(
                        !state.busy && status.tools.iter().any(|tool| tool.installed == Some(true)),
                        egui::Button::new("Check for updates"),
                    )
                    .clicked()
                {
                    state.check_updates(manager, &status, &context);
                }
                if let Some(Err(error)) = &state.updates {
                    ui.label(
                        RichText::new(format!("Update check failed: {error}"))
                            .color(Color32::LIGHT_RED),
                    );
                } else if let Some(Ok(_)) = &state.updates {
                    ui.label(
                        RichText::new(match manager {
                            Manager::Dnf => "Checked against refreshed repository metadata.",
                            Manager::Apt => "Checked against existing package metadata; it may be out of date.",
                            Manager::Pacman => "Checked existing metadata; upgrades must be applied as a full system upgrade.",
                        })
                        .size(10.0)
                        .color(MUTED),
                    );
                } else {
                    ui.label(
                        RichText::new(match manager {
                            Manager::Dnf => "DNF refreshes repository metadata during the check.",
                            Manager::Apt => "Refresh APT metadata with your system package manager first.",
                            Manager::Pacman => "Arch-family updates require a full system upgrade outside PenguinDB.",
                        })
                        .size(10.0)
                        .color(MUTED),
                    );
                }

                if manager == Manager::Pacman {
                    ui.label(
                        RichText::new("Reinstall is blocked if an update is available or a package is outside configured repositories.")
                            .size(10.0)
                            .color(Color32::from_rgb(252, 211, 77)),
                    );
                }

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    for (category, label) in [
                        (Category::Gaming, "Gaming"),
                        (Category::Monitoring, "Monitoring & GPU"),
                        (Category::Other, "Other"),
                    ] {
                        ui.selectable_value(&mut state.category, category, label);
                    }
                });

                ui.add_enabled_ui(!state.busy && !state.loading, |ui| {
                    let available_width = ui.available_width();
                    for group in groups(state.category) {
                        ui.add_space(8.0);
                        ui.label(RichText::new(*group).size(11.0).strong().color(MUTED));
                        let tools = TOOLS
                            .iter()
                            .filter(|info| info.category == state.category && info.group == *group)
                            .collect::<Vec<_>>();
                        let columns = 1;
                        let gap = ui.spacing().item_spacing.x;
                        let card_width =
                            (available_width - gap * (columns - 1) as f32) / columns as f32;
                        let content_width = card_width - 28.0;

                        for row in tools.chunks(columns) {
                                ui.horizontal_top(|ui| {
                                    for info in row {
                                        let Some(tool_status) =
                                            status.tools.iter().find(|status| status.id == info.id)
                                        else {
                                            continue;
                                        };
                                        let update = state.updates.as_ref().and_then(|result| {
                                            result
                                                .as_ref()
                                                .ok()?
                                                .iter()
                                                .find(|update| update.id == info.id)
                                        });
                                        let mut checked = state.selected.contains(&info.id);
                                        let allowed = eligible(
                                            info.id,
                                            &status,
                                            state.action,
                                            state
                                                .updates
                                                .as_ref()
                                                .and_then(|result| result.as_ref().ok()),
                                        );
                                        Frame::new()
                                            .fill(SURFACE)
                                            .stroke(Stroke::new(1.0, BORDER))
                                            .corner_radius(CornerRadius::same(12))
                                            .inner_margin(Margin::same(14))
                                            .show(ui, |ui| {
                                                ui.set_min_width(content_width);
                                                ui.set_max_width(content_width);
                                                ui.horizontal(|ui| {
                                                    if ui
                                                        .add_enabled(
                                                            allowed,
                                                            egui::Checkbox::new(&mut checked, ""),
                                                        )
                                                        .changed()
                                                    {
                                                        if checked {
                                                            state.selected.push(info.id);
                                                        } else {
                                                            state.selected.retain(|tool| *tool != info.id);
                                                        }
                                                        state.plan = None;
                                                    }
                                                    ui.vertical(|ui| {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(
                                                                RichText::new(info.name)
                                                                    .strong()
                                                                    .color(Color32::WHITE),
                                                            );
                                                            ui.label(
                                                                RichText::new(package_status(
                                                                    tool_status.installed,
                                                                ))
                                                                .size(10.0)
                                                                .color(
                                                                    if tool_status.installed
                                                                        == Some(true)
                                                                    {
                                                                        Color32::from_rgb(110, 231, 183)
                                                                    } else {
                                                                        MUTED
                                                                    },
                                                                ),
                                                            );
                                                            if tool_status.command_available
                                                                == Some(false)
                                                            {
                                                                ui.label(
                                                                    RichText::new(
                                                                        "command missing on PATH",
                                                                    )
                                                                    .size(10.0)
                                                                    .color(Color32::LIGHT_RED),
                                                                );
                                                            }
                                                            if let Some(update) = update {
                                                                ui.label(
                                                                    RichText::new(update_status(
                                                                        update.available,
                                                                    ))
                                                                    .size(10.0)
                                                                    .color(
                                                                        if update.available
                                                                            == Some(true)
                                                                        {
                                                                            Color32::from_rgb(
                                                                                252, 211, 77,
                                                                            )
                                                                        } else {
                                                                            MUTED
                                                                        },
                                                                    ),
                                                                );
                                                            }
                                                        });
                                                        ui.label(
                                                            RichText::new(info.description)
                                                                .size(11.0)
                                                                .color(MUTED),
                                                        );
                                                        if let Some(note) = info.note {
                                                            ui.label(
                                                                RichText::new(note)
                                                                    .size(10.0)
                                                                    .color(Color32::from_rgb(
                                                                        252, 211, 77,
                                                                    )),
                                                            );
                                                        }
                                                        if let Some(url) = info.url {
                                                            if ui
                                                                .link(
                                                                    "Installation and setup instructions",
                                                                )
                                                                .clicked()
                                                            {
                                                                if let Err(error) =
                                                                    crate::system::open_url(url.into())
                                                                {
                                                                    state.selection_error = Some(error);
                                                                }
                                                            }
                                                        }
                                                    });
                                                });
                                            });
                                    }
                                });
                                ui.add_space(8.0);
                            }
                        }
                });
                let eligible_total = status
                    .tools
                    .iter()
                    .filter(|tool| {
                        eligible(
                            tool.id,
                            &status,
                            state.action,
                            state
                                .updates
                                .as_ref()
                                .and_then(|result| result.as_ref().ok()),
                        )
                    })
                    .count();
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!(
                        "{} selected · {} eligible across all categories",
                        state.selected.len(),
                        eligible_total
                    ))
                    .size(10.0)
                    .color(MUTED),
                );
                if let Some(error) = &state.selection_error {
                    ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                }
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !state.selected.is_empty() && !state.busy,
                            egui::Button::new("Review selected tools").fill(PURPLE),
                        )
                        .clicked()
                    {
                        match crate::performance::performance_plan(
                            manager,
                            state.action,
                            state.selected.clone(),
                        ) {
                            Ok(command) => {
                                state.plan = Some(Ok(command));
                                state.reviewing = true;
                                state.selection_error = None;
                            }
                            Err(error) => state.selection_error = Some(error),
                        }
                    }
                });
            } else {
                ui.add_space(10.0);
                ui.label(
                    RichText::new(if status.distro.to_lowercase().contains("steamos") {
                        "SteamOS is immutable; this wizard does not change host packages. Install gaming tools using a SteamOS-compatible method."
                    } else {
                        "Automatic package management is not supported on this distribution or immutable system. Use your distribution’s instructions."
                    })
                    .color(Color32::from_rgb(252, 211, 77)),
                );
            }
        }
        Some(Ok(status)) => {
            ui.add_space(12.0);
            ui.heading(
                RichText::new(format!(
                    "Review {}",
                    action_name(state.action).to_lowercase()
                ))
                .size(18.0)
                .strong()
                .color(Color32::WHITE),
            );
            ui.label(
                RichText::new(format!(
                    "Selected: {}",
                    TOOLS
                        .iter()
                        .filter(|tool| state.selected.contains(&tool.id))
                        .map(|tool| tool.name)
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
                .color(MUTED),
            );
            ui.label(
                RichText::new("The package manager may install dependencies and needs administrator authentication. No launcher settings will be changed.")
                    .size(11.0)
                    .color(MUTED),
            );
            match &state.plan {
                Some(Ok(command)) => {
                    ui.add_space(8.0);
                    ui.code(command);
                }
                Some(Err(error)) => {
                    ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                }
                None => {}
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!state.busy, egui::Button::new("Confirm"))
                    .clicked()
                {
                    if let Some(manager) = status.manager {
                        state.install(manager, &context);
                    }
                }
                if ui
                    .add_enabled(!state.busy, egui::Button::new("Back"))
                    .clicked()
                {
                    state.reviewing = false;
                }
            });
        }
        Some(Err(error)) => {
            ui.add_space(14.0);
            ui.label(RichText::new(error).color(Color32::LIGHT_RED));
        }
        None => {
            ui.add_space(14.0);
            ui.label(RichText::new("Loading package status…").color(MUTED));
        }
    }
}

fn groups(category: Category) -> &'static [&'static str] {
    match category {
        Category::Gaming => &["Performance", "Display & visuals"],
        Category::Monitoring => &["Monitoring & overlays", "GPU control"],
        Category::Other => &["Compatibility", "Recording & streaming"],
    }
}

fn eligible(
    tool: Tool,
    status: &PerformanceStatus,
    action: Action,
    updates: Option<&Vec<ToolUpdate>>,
) -> bool {
    let Some(tool_status) = status.tools.iter().find(|item| item.id == tool) else {
        return false;
    };
    match action {
        Action::Install => tool_status.installed == Some(false),
        Action::Reinstall => tool_status.installed == Some(true),
        Action::Update => {
            tool_status.installed == Some(true)
                && updates.is_some_and(|updates| {
                    updates
                        .iter()
                        .any(|update| update.id == tool && update.available == Some(true))
                })
        }
    }
}

fn package_status(installed: Option<bool>) -> &'static str {
    match installed {
        Some(true) => "Installed package",
        Some(false) => "Package not installed",
        None => "Package status unavailable",
    }
}

fn update_status(available: Option<bool>) -> &'static str {
    match available {
        Some(true) => "Update available",
        Some(false) => "No update found",
        None => "No repository candidate; check manually",
    }
}

fn action_name(action: Action) -> &'static str {
    match action {
        Action::Install => "Install",
        Action::Reinstall => "Reinstall",
        Action::Update => "Update",
    }
}

fn manager_name(manager: Option<Manager>) -> &'static str {
    match manager {
        Some(Manager::Dnf) => "DNF",
        Some(Manager::Apt) => "APT",
        Some(Manager::Pacman) => "Pacman",
        None => "manual installation",
    }
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/performance.rs"]
mod tests;

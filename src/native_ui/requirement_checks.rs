use super::{
    components::{self, WebIcon},
    MUTED, PURPLE,
};
use eframe::egui;
use futures_util::{stream, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::mpsc, thread};

pub(super) const SPEC_HIGHLIGHT: egui::Color32 = egui::Color32::from_rgb(56, 189, 248);

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(try_from = "i8")]
pub(super) struct Grade(i8);

impl TryFrom<i8> for Grade {
    type Error = String;

    fn try_from(value: i8) -> Result<Self, Self::Error> {
        if matches!(value, -3..=-1 | 1..=4) {
            Ok(Self(value))
        } else {
            Err(format!("Invalid requirement grade: {value}"))
        }
    }
}

impl Grade {
    fn label(self) -> &'static str {
        match self.0 {
            -3 => "Far below",
            -2 => "Below",
            -1 => "Slightly below",
            1 => "Low",
            2 => "Medium",
            3 => "High",
            _ => "Ultra",
        }
    }

    fn color(self) -> egui::Color32 {
        let rgb = match self.0 {
            -3 => [248, 113, 113],
            -2 => [251, 146, 60],
            -1 => [251, 191, 36],
            1 => [163, 230, 53],
            2 => [52, 211, 153],
            3 => [56, 189, 248],
            _ => [192, 132, 252],
        };
        egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2])
    }

    fn hint(self) -> &'static str {
        match self.0 {
            -3 => {
                "Your part is less than half as fast as required, expect the game not to run well."
            }
            -2 => "Your part is noticeably weaker than required, expect low settings and stutter.",
            -1 => "Just under the requirement, the game will likely run with reduced settings.",
            1 => "Meets the requirement, up to about 1.3x faster; fine for low to medium settings.",
            2 => "About 1.3x to 1.8x the requirement; comfortable at the listed settings.",
            3 => "About 1.8x to 2.6x the requirement; plenty of headroom.",
            _ => "More than 2.6x the requirement; the game should run maxed out.",
        }
    }

    fn render(self, ui: &mut egui::Ui) {
        let galley = WebIcon::GaugeHigh
            .label(ui.style(), self.label(), 12.0, self.color())
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::FontSelection::Default,
            );
        let (rect, response) = ui.allocate_exact_size(
            galley.size() + egui::vec2(16.0, 8.0),
            egui::Sense::click_and_drag() - egui::Sense::FOCUSABLE,
        );
        ui.painter()
            .rect_filled(rect, 6, self.color().gamma_multiply(0.10));
        egui::text_selection::LabelSelectionState::label_text_selection(
            ui,
            &response,
            rect.min + egui::vec2(8.0, 4.0),
            galley,
            self.color(),
            egui::Stroke::NONE,
        );
        response
            .on_hover_cursor(egui::CursorIcon::Help)
            .on_hover_text(self.hint());
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TierChecks {
    ram: Option<bool>,
    cpu: Option<bool>,
    gpu: Option<bool>,
    gpu_detail: Option<GpuDetail>,
    grades: BTreeMap<String, Option<Grade>>,
}

#[derive(Clone, Deserialize)]
struct GpuDetail {
    dedicated: Option<bool>,
    integrated: Option<bool>,
    igpu: Option<String>,
}

#[derive(Clone, Deserialize)]
struct ChecksResponse {
    checks: BTreeMap<String, BTreeMap<String, TierChecks>>,
}

pub(super) struct Comparison {
    pub(super) id: String,
    pub(super) name: String,
    kind: String,
    specs: Value,
    result: Result<ChecksResponse, String>,
}

impl Comparison {
    pub(super) fn tier(&self, platform: &str, tier: &str) -> Option<&TierChecks> {
        self.result.as_ref().ok()?.checks.get(platform)?.get(tier)
    }

    fn mine(&self, field: &str) -> Option<String> {
        let text = |key: &str| {
            self.specs
                .get(key)
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
        };
        match field {
            "os" => text("distro").map(str::to_string),
            "cpu" => text("cpu").map(str::to_string),
            "gpu" => {
                let value = format!(
                    "{} {}",
                    text("gpuVendor").unwrap_or(""),
                    text("gpuModel").unwrap_or("")
                );
                (!value.trim().is_empty()).then(|| value.trim().to_string())
            }
            "ram" => self
                .specs
                .get("ramGb")
                .and_then(Value::as_u64)
                .filter(|value| *value > 0)
                .map(|value| format!("{value} GB")),
            _ => None,
        }
    }
}

impl TierChecks {
    pub(super) fn indicator(&self, field: &str) -> Option<(WebIcon, egui::Color32, &'static str)> {
        if !matches!(field, "cpu" | "gpu" | "ram") {
            return None;
        }
        Some(status_icon(
            self.check(field),
            self.grades.get(field).copied().flatten(),
        ))
    }
    fn check(&self, field: &str) -> Option<bool> {
        match field {
            "ram" => self.ram,
            "cpu" => self.cpu,
            "gpu" => self.gpu,
            _ => None,
        }
    }

    pub(super) fn color(&self, field: &str) -> Option<egui::Color32> {
        self.grades
            .get(field)
            .copied()
            .flatten()
            .map(Grade::color)
            .or_else(|| {
                self.check(field).map(|meets| {
                    if meets {
                        egui::Color32::from_rgb(52, 211, 153)
                    } else {
                        egui::Color32::from_rgb(251, 146, 60)
                    }
                })
            })
    }

    fn verdict(&self) -> &'static str {
        let checks = [self.cpu, self.gpu, self.ram];
        if checks.contains(&Some(false)) {
            "Below"
        } else if checks.iter().all(|check| *check == Some(true)) {
            "Meets"
        } else {
            "Unknown"
        }
    }
}

fn status_icon(
    check: Option<bool>,
    grade: Option<Grade>,
) -> (WebIcon, egui::Color32, &'static str) {
    match check {
        Some(true) => (
            WebIcon::CircleCheck,
            egui::Color32::from_rgb(52, 211, 153),
            "Your system meets this",
        ),
        Some(false) if grade.is_some_and(|grade| matches!(grade.0, -2 | -1)) => (
            WebIcon::CircleExclamation,
            grade.expect("Known negative grade").color(),
            "Your system is below this",
        ),
        Some(false) => (
            WebIcon::CircleXmark,
            egui::Color32::from_rgb(248, 113, 113),
            "Your system is below this",
        ),
        None => (
            WebIcon::CircleQuestion,
            MUTED,
            "Could not be compared with your system",
        ),
    }
}

fn check_label(ui: &mut egui::Ui, label: &str, check: Option<bool>, grade: Option<Grade>) {
    let (icon, color, hint) = status_icon(check, grade);
    ui.label(icon.label(ui.style(), label, 12.0, color))
        .on_hover_cursor(egui::CursorIcon::Help)
        .on_hover_text(hint);
}

pub(super) fn tile(ui: &mut egui::Ui, row: &Comparison, platform: &str, tier: &str, field: &str) {
    tile_details(ui, row, platform, tier, field);
    tile_system(ui, row, field);
}

pub(super) fn tile_details(
    ui: &mut egui::Ui,
    row: &Comparison,
    platform: &str,
    tier: &str,
    field: &str,
) {
    if let Some(checks) = row.tier(platform, tier) {
        if matches!(field, "cpu" | "gpu" | "ram") {
            let check = checks.check(field);
            check_label(
                ui,
                match check {
                    Some(true) => "Meets requirement",
                    Some(false) => "Below requirement",
                    None => "Cannot compare",
                },
                check,
                checks.grades.get(field).copied().flatten(),
            );
            if let Some(grade) = checks.grades.get(field).copied().flatten() {
                grade.render(ui);
            }
        }
        if field == "gpu" {
            if let Some(detail) = &checks.gpu_detail {
                check_label(ui, "Dedicated graphics", detail.dedicated, None);
                check_label(
                    ui,
                    &format!(
                        "Integrated graphics{}",
                        detail
                            .igpu
                            .as_deref()
                            .map(|name| format!(" ({name})"))
                            .unwrap_or_default()
                    ),
                    detail.integrated,
                    None,
                );
            }
        }
    }
}

pub(super) fn tile_system(ui: &mut egui::Ui, row: &Comparison, field: &str) {
    if let Some(mine) = row.mine(field) {
        ui.separator();
        ui.label(
            egui::RichText::new(format!("Your system: {mine}"))
                .size(12.0)
                .color(MUTED),
        );
    }
}

struct Loaded {
    sequence: u64,
    result: Result<(Vec<Comparison>, Option<String>), String>,
}

pub(super) struct State {
    slug: String,
    sequence: u64,
    started: bool,
    pub(super) loading: bool,
    pub(super) rows: Vec<Comparison>,
    pub(super) selected: usize,
    error: Option<String>,
    profile_notice: Option<String>,
    tx: mpsc::Sender<Loaded>,
    rx: mpsc::Receiver<Loaded>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            slug: String::new(),
            sequence: 0,
            started: false,
            loading: false,
            rows: vec![],
            selected: 0,
            error: None,
            profile_notice: None,
            tx,
            rx,
        }
    }
}

impl State {
    pub(super) fn reset(&mut self) {
        self.sequence = self.sequence.wrapping_add(1);
        self.started = false;
        self.slug.clear();
        self.loading = false;
        self.rows.clear();
        self.selected = 0;
        self.error = None;
        self.profile_notice = None;
    }

    pub(super) fn poll(&mut self, slug: &str, context: &egui::Context) {
        while let Ok(loaded) = self.rx.try_recv() {
            if loaded.sequence != self.sequence {
                continue;
            }
            self.loading = false;
            match loaded.result {
                Ok((rows, notice)) => {
                    let id = self.active().map(|row| row.id.clone());
                    self.selected = id
                        .and_then(|id| rows.iter().position(|row| row.id == id))
                        .unwrap_or(0);
                    self.rows = rows;
                    self.profile_notice = notice;
                }
                Err(error) => self.error = Some(error),
            }
        }
        if !self.started {
            self.refresh(slug, context);
        }
    }

    pub(super) fn refresh(&mut self, slug: &str, context: &egui::Context) {
        self.slug = slug.to_string();
        self.sequence = self.sequence.wrapping_add(1);
        self.started = true;
        self.loading = true;
        self.error = None;
        let sequence = self.sequence;
        let slug = slug.to_string();
        let tx = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| format!("Cannot start system comparison: {error}"))
                .and_then(|runtime| runtime.block_on(load(&slug)));
            let _ = tx.send(Loaded { sequence, result });
            context.request_repaint();
        });
    }

    pub(super) fn active(&self) -> Option<&Comparison> {
        self.rows.get(self.selected)
    }

    pub(super) fn picker(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if !self.rows.is_empty() {
                egui::ComboBox::from_id_salt("requirement-system")
                    .selected_text(
                        self.active()
                            .map(|row| row.name.as_str())
                            .unwrap_or("Current computer"),
                    )
                    .width(ui.available_width().min(240.0))
                    .show_ui(ui, |ui| {
                        for (index, row) in self.rows.iter().enumerate() {
                            ui.selectable_value(&mut self.selected, index, &row.name);
                        }
                    });
            }
            if ui
                .add_enabled(!self.loading, egui::Button::new("Refresh comparison"))
                .clicked()
            {
                let slug = self.slug.clone();
                self.refresh(&slug, ui.ctx());
            }
        });
    }

    pub(super) fn status(&self, ui: &mut egui::Ui) {
        if self.loading {
            components::loading_message(ui, "Comparing your systems…");
        }
        if let Some(error) = &self.error {
            components::status_message(ui, error, components::StatusKind::Error);
        }
        if let Some(notice) = &self.profile_notice {
            ui.label(egui::RichText::new(notice).size(12.0).color(MUTED));
        }
    }

    pub(super) fn summaries(
        &mut self,
        ui: &mut egui::Ui,
        platform: &str,
        tier: &str,
        highlighted: &mut Option<&str>,
    ) {
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.label(WebIcon::Computer.label(ui.style(), "Your systems", 15.0, PURPLE));
            let (line, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
            ui.painter().hline(
                line.x_range(),
                line.center().y,
                egui::Stroke::new(1.0, PURPLE.gamma_multiply(0.25)),
            );
        });
        ui.add_space(8.0);
        let mut parts = Vec::new();
        components::card_grid(
            ui,
            &self.rows,
            280.0,
            420.0,
            |row| egui::IdSalt::new(&row.id),
            |ui, row, width| {
                let index = self
                    .rows
                    .iter()
                    .position(|candidate| candidate.id == row.id)
                    .expect("Rendered system");
                let checks = row.tier(platform, tier);
                let color = checks
                    .filter(|checks| checks.verdict() != "Unknown")
                    .and_then(|checks| checks.grades.get("overall").copied().flatten())
                    .map(Grade::color)
                    .unwrap_or(MUTED);
                let mut glow = None;
                let mut name_clicked = false;
                let selection = ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt("select-comparison-system")
                        .sense(egui::Sense::click()),
                    |ui| {
                        components::column_panel(
                            ui,
                            components::panel()
                                .fill(egui::Color32::from_rgb(17, 24, 39))
                                .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.5))),
                            width,
                            |ui| {
                                glow = Some(ui.painter().add(egui::Shape::Noop));
                                let icon = match row.kind.as_str() {
                                    "laptop" => WebIcon::Laptop,
                                    "handheld" => WebIcon::Gamepad,
                                    _ => WebIcon::Computer,
                                };
                                ui.horizontal_top(|ui| {
                                    egui::Frame::new()
                                        .fill(PURPLE.gamma_multiply(0.12))
                                        .inner_margin(10)
                                        .corner_radius(10)
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(icon.text(22.0, PURPLE))
                                                    .selectable(false),
                                            );
                                        });
                                    ui.vertical(|ui| {
                                        name_clicked = ui
                                            .label(
                                                egui::RichText::new(&row.name).size(16.0).strong(),
                                            )
                                            .clicked();
                                        if let Some(checks) = checks {
                                            let verdict = checks.verdict();
                                            let check = match verdict {
                                                "Meets" => Some(true),
                                                "Below" => Some(false),
                                                _ => None,
                                            };
                                            let (status, color, hint) = status_icon(
                                                check,
                                                checks.grades.get("overall").copied().flatten(),
                                            );
                                            ui.label(status.label(
                                                ui.style(),
                                                verdict,
                                                13.0,
                                                color,
                                            ))
                                            .on_hover_cursor(egui::CursorIcon::Help)
                                            .on_hover_text(hint);
                                        }
                                        if self.selected == index {
                                            ui.label(
                                                egui::RichText::new("Selected for comparison")
                                                    .size(11.0)
                                                    .color(PURPLE),
                                            );
                                        }
                                    });
                                });
                                ui.add_space(10.0);
                                match &row.result {
                                    Err(error) => {
                                        components::status_message(
                                            ui,
                                            error,
                                            components::StatusKind::Error,
                                        );
                                    }
                                    Ok(_) => {
                                        if let Some(checks) = checks {
                                            parts.extend(performance_segments(ui, checks));
                                            ui.add_space(10.0);
                                            if let Some(grade) =
                                                checks.grades.get("overall").copied().flatten()
                                            {
                                                grade.render(ui);
                                            }
                                            ui.add_space(6.0);
                                            for (field, label) in
                                                [("cpu", "CPU"), ("gpu", "GPU"), ("ram", "RAM")]
                                            {
                                                let tint = ui.painter().add(egui::Shape::Noop);
                                                let part = ui.horizontal_top(|ui| {
                                                    ui.allocate_ui_with_layout(
                                                        egui::vec2(58.0, 0.0),
                                                        egui::Layout::top_down(egui::Align::Min),
                                                        |ui| {
                                                            check_label(
                                                                ui,
                                                                label,
                                                                checks.check(field),
                                                                checks
                                                                    .grades
                                                                    .get(field)
                                                                    .copied()
                                                                    .flatten(),
                                                            );
                                                        },
                                                    );
                                                    ui.label(
                                                        egui::RichText::new(
                                                            row.mine(field).unwrap_or_else(|| {
                                                                "Not provided".into()
                                                            }),
                                                        )
                                                        .size(13.0)
                                                        .color(egui::Color32::from_rgb(
                                                            209, 213, 219,
                                                        )),
                                                    );
                                                });
                                                parts.push(PartHighlight {
                                                    field,
                                                    rect: part.response.rect,
                                                    id: ui.make_persistent_id((
                                                        "comparison-part",
                                                        field,
                                                    )),
                                                    tint: Some(tint),
                                                    hovered: ui
                                                        .rect_contains_pointer(part.response.rect),
                                                });
                                            }
                                        } else {
                                            ui.label(
                                        egui::RichText::new(
                                            "Comparison unavailable for this platform and tier.",
                                        )
                                        .color(MUTED),
                                    );
                                        }
                                    }
                                }
                            },
                        )
                    },
                );
                let card = selection.inner;
                card_effect(
                    ui,
                    card.response.rect,
                    color,
                    glow,
                    "comparison-card-effect",
                );
                let response = selection
                    .response
                    .on_hover_text("Use this system for comparison");
                let response =
                    if ui.ctx().output(|output| output.cursor_icon) != egui::CursorIcon::Default {
                        response
                    } else {
                        response.on_hover_cursor(egui::CursorIcon::PointingHand)
                    };
                if response.clicked() || name_clicked {
                    self.selected = index;
                }
                if self.selected == index {
                    ui.painter().rect_stroke(
                        card.response.rect,
                        14,
                        egui::Stroke::new(1.5, PURPLE.gamma_multiply(0.65)),
                        egui::StrokeKind::Inside,
                    );
                }
            },
        );
        let hovered = parts
            .iter()
            .find(|part| part.hovered)
            .map(|part| part.field);
        *highlighted = (*highlighted).or(hovered);
        for part in parts {
            let fade =
                ui.ctx()
                    .animate_bool_with_time(part.id, *highlighted == Some(part.field), 0.16);
            if let Some(tint) = part.tint {
                ui.painter().set(
                    tint,
                    egui::Shape::rect_filled(
                        part.rect.expand(3.0),
                        5,
                        SPEC_HIGHLIGHT.gamma_multiply(0.12 * fade),
                    ),
                );
            } else if fade > 0.0 {
                ui.painter().rect_stroke(
                    part.rect.expand(2.0),
                    4,
                    egui::Stroke::new(1.0, SPEC_HIGHLIGHT.gamma_multiply(fade)),
                    egui::StrokeKind::Outside,
                );
            }
        }
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Fit scale:").size(12.0).color(MUTED));
            for value in [-3, -2, -1, 1, 2, 3, 4] {
                Grade(value).render(ui);
            }
        });
        ui.collapsing("About this comparison", |ui| {
            ui.label(egui::RichText::new("CPU and GPU are compared by estimated performance, so treat the result as a guideline. The weakest known part determines the fit grade; unknown parts are not a pass.").size(12.0).color(MUTED));
        });
    }
}

struct PartHighlight {
    field: &'static str,
    rect: egui::Rect,
    id: egui::Id,
    tint: Option<egui::layers::ShapeIdx>,
    hovered: bool,
}

fn performance_segments(ui: &mut egui::Ui, checks: &TierChecks) -> Vec<PartHighlight> {
    let width = (ui.available_width() - 8.0) / 3.0;
    let mut parts = Vec::new();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (field, label) in [("cpu", "CPU"), ("gpu", "GPU"), ("ram", "RAM")] {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(width, 6.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, 3, checks.color(field).unwrap_or(super::BORDER));
            parts.push(PartHighlight {
                field,
                rect,
                id: ui.make_persistent_id(("comparison-segment", field)),
                tint: None,
                hovered: response.hovered(),
            });
            response.on_hover_text(format!(
                "{label}: {}",
                match checks.check(field) {
                    Some(true) => "Meets requirement",
                    Some(false) => "Below requirement",
                    None => "Cannot compare",
                }
            ));
        }
    });
    parts
}

pub(super) fn card_effect(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    color: egui::Color32,
    slot: Option<egui::layers::ShapeIdx>,
    salt: &str,
) {
    if !ui.is_visible() {
        return;
    }
    let hover = ui.ctx().animate_bool_with_time(
        ui.make_persistent_id(salt),
        ui.rect_contains_pointer(rect),
        0.16,
    );
    let radius = 60.0_f32.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let center = egui::pos2(
        (rect.right() - 64.0).clamp(rect.left() + radius, rect.right() - radius),
        (rect.top() + 64.0).clamp(rect.top() + radius, rect.bottom() - radius),
    );
    let mut mesh = egui::Mesh::default();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: egui::epaint::WHITE_UV,
        color: egui::Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (18.0 + hover * 20.0) as u8,
        ),
    });
    for index in 0..=32 {
        let angle = std::f32::consts::TAU * index as f32 / 32.0;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: center + egui::vec2(angle.cos(), angle.sin()) * radius,
            uv: egui::epaint::WHITE_UV,
            color: egui::Color32::TRANSPARENT,
        });
        if index > 0 {
            mesh.indices.extend_from_slice(&[0, index, index + 1]);
        }
    }
    if let Some(slot) = slot {
        ui.painter().set(slot, egui::Shape::mesh(mesh));
    }
    if hover > 0.0 {
        ui.painter().rect_stroke(
            rect,
            14,
            egui::Stroke::new(1.0 + hover * 0.7, color.gamma_multiply(0.45 + hover * 0.45)),
            egui::StrokeKind::Inside,
        );
    }
}

fn comparison_specs(info: &crate::system::SystemInfo, previous: Option<&Value>) -> Value {
    let mut specs = json!({
        "cpu": info.cpu, "gpuModel": info.gpu_model, "gpuVendor": info.gpu_vendor,
        "architecture": info.architecture, "distro": info.distro,
    });
    if info.ram_gb > 0 {
        specs["ramGb"] = json!(info.ram_gb);
    }
    if let Some(features) = previous
        .and_then(|specs| specs.get("cpuFeatures"))
        .and_then(Value::as_str)
    {
        specs["cpuFeatures"] = json!(features);
    }
    specs
}

async fn load(slug: &str) -> Result<(Vec<Comparison>, Option<String>), String> {
    if slug.is_empty()
        || !slug
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err("Invalid game slug for system comparison.".into());
    }
    let info = crate::system::system_info().await;
    let mut rows = vec![Comparison {
        id: "current".into(),
        name: "Current computer".into(),
        kind: "desktop".into(),
        specs: comparison_specs(&info, None),
        result: Err("Comparison has not completed.".into()),
    }];
    let saved = match crate::credentials::load_token() {
        Ok(Some(token)) => super::system::load_saved_systems(&token).await.map(Some),
        Ok(None) => Ok(None),
        Err(error) => Err(error),
    };
    let notice = match saved {
        Ok(Some(saved)) => {
            for system in saved {
                let info = super::system::system_info_from_saved(&system);
                rows.push(Comparison {
                    id: format!("saved:{}", system.id),
                    name: system.name.clone(),
                    kind: system.kind.clone(),
                    specs: info
                        .as_ref()
                        .map(|info| comparison_specs(info, Some(&system.specs)))
                        .unwrap_or(Value::Null),
                    result: Err(info
                        .err()
                        .map(|error| format!("Invalid saved system: {error}"))
                        .unwrap_or_else(|| "Comparison has not completed.".into())),
                });
            }
            None
        }
        Ok(None) => Some("Sign in from Settings to compare saved system profiles as well.".into()),
        Err(error) => Some(format!("Could not load saved system profiles: {error}")),
    };
    let mut completed = stream::iter(rows.into_iter().enumerate().map(
        |(index, mut row)| async move {
            if !row.specs.is_null() {
                row.result = compare(slug, &row.specs).await;
            }
            (index, row)
        },
    ))
    .buffer_unordered(4)
    .collect::<Vec<_>>()
    .await;
    completed.sort_by_key(|(index, _)| *index);
    Ok((completed.into_iter().map(|(_, row)| row).collect(), notice))
}

async fn compare(slug: &str, specs: &Value) -> Result<ChecksResponse, String> {
    crate::api::request(
        reqwest::Method::POST,
        super::API_BASE.into(),
        format!("/games/{slug}/requirements-check"),
        None,
        Some(json!({ "system": specs })),
    )
    .await
    .and_then(|value| {
        serde_json::from_value(value)
            .map_err(|error| format!("Invalid requirement comparison response: {error}"))
    })
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/requirement_checks.rs"]
mod tests;

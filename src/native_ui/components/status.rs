use super::super::{Color32, RichText, MUTED};
use eframe::egui;

pub(in crate::native_ui) enum StatusKind {
    Info,
    Success,
    Error,
}

pub(in crate::native_ui) fn status_message(
    ui: &mut egui::Ui,
    text: &str,
    kind: StatusKind,
) -> egui::Response {
    let color = match kind {
        StatusKind::Info => MUTED,
        StatusKind::Success => Color32::from_rgb(110, 231, 183),
        StatusKind::Error => Color32::LIGHT_RED,
    };
    ui.label(RichText::new(text).color(color))
}

pub(in crate::native_ui) fn loading_message(
    ui: &mut egui::Ui,
    text: impl Into<egui::WidgetText>,
) -> egui::InnerResponse<egui::Response> {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(text)
    })
}

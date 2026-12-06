use super::super::{Color32, RichText, MUTED};
use eframe::egui;

pub(in crate::native_ui) fn page_heading(
    ui: &mut egui::Ui,
    title: &str,
    description: &str,
) -> egui::Response {
    let heading = ui.heading(
        RichText::new(title)
            .size(28.0)
            .strong()
            .color(Color32::WHITE),
    );
    heading.union(ui.label(RichText::new(description).size(13.0).color(MUTED)))
}

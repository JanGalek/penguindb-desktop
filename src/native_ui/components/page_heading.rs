use super::super::{Color32, RichText, MUTED};
use eframe::egui;

pub(in crate::native_ui) fn page_heading(
    ui: &mut egui::Ui,
    title: &str,
    description: &str,
) -> egui::Response {
    let heading = ui.heading(
        RichText::new(title)
            .size(30.0)
            .strong()
            .color(Color32::WHITE),
    );
    heading.union(ui.label(RichText::new(description).size(14.0).color(MUTED)))
}

pub(in crate::native_ui) fn page_header<R>(
    ui: &mut egui::Ui,
    title: &str,
    description: &str,
    actions: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    if ui.available_width() < 600.0 {
        ui.vertical(|ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            page_heading(ui, title, description);
            ui.add_space(8.0);
            ui.horizontal_wrapped(actions).inner
        })
    } else {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let result = actions(ui);
                ui.add_space(20.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    page_heading(ui, title, description);
                });
                result
            })
            .inner
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/native_ui/components/page_heading.rs"]
mod tests;

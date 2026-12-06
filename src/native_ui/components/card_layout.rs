use super::panel;
use eframe::egui;

pub(in crate::native_ui) fn card_body<R>(
    ui: &mut egui::Ui,
    width: f32,
    min_height: f32,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let gap = ui.spacing().item_spacing.x;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(11.0);
        let body = ui.allocate_ui_with_layout(
            egui::vec2((width - 22.0).max(1.0), min_height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                contents(ui)
            },
        );
        ui.add_space(11.0);
        body.inner
    })
}

pub(in crate::native_ui) fn selection_card<R>(
    ui: &mut egui::Ui,
    width: f32,
    selected: &mut bool,
    enabled: bool,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<(egui::Response, R)> {
    let frame = panel().stroke(egui::Stroke::new(
        1.0,
        if *selected {
            super::PURPLE
        } else {
            super::BORDER
        },
    ));
    let content_width = (width - frame.total_margin().sum().x).max(1.0);
    frame.show(ui, |ui| {
        ui.set_width(content_width);
        ui.horizontal_top(|ui| {
            let checkbox = ui.add_enabled(enabled, egui::Checkbox::new(selected, ""));
            let body = ui.vertical(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                contents(ui)
            });
            (checkbox, body.inner)
        })
        .inner
    })
}

#[cfg(test)]
#[path = "../../../tests/unit/native_ui/components/card_layout.rs"]
mod tests;

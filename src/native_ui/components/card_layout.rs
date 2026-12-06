use super::panel;
use crate::native_ui::cover_art::CoverArt;
use eframe::egui;

pub(in crate::native_ui) fn card_grid<T>(
    ui: &mut egui::Ui,
    items: &[T],
    min_width: f32,
    max_width: f32,
    item_id: impl Fn(&T) -> egui::IdSalt,
    mut render: impl FnMut(&mut egui::Ui, &T, f32),
) -> egui::InnerResponse<()> {
    let spacing = ui.spacing().item_spacing;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(18.0, 18.0);
        let available = ui.available_width();
        let columns = (((available + 18.0) / (min_width + 18.0)).floor() as usize)
            .max(1)
            .min(items.len().max(1));
        let width = ((available - 18.0 * (columns - 1) as f32) / columns as f32).min(max_width);
        let pixels_per_point = ui.ctx().pixels_per_point();
        // Frame rounding must not accumulate beyond the available row width.
        let width = (width * pixels_per_point).floor() / pixels_per_point;
        let mut occurrences = std::collections::HashMap::new();
        for row in items.chunks(columns) {
            ui.horizontal_top(|ui| {
                for item in row {
                    let key = item_id(item);
                    let occurrence = occurrences.entry(key).or_insert(0_usize);
                    ui.push_id((key, *occurrence), |ui| {
                        ui.spacing_mut().item_spacing = spacing;
                        render(ui, item, width);
                    });
                    *occurrence += 1;
                }
            });
        }
    })
}

pub(in crate::native_ui) fn content_column<R>(
    ui: &mut egui::Ui,
    max_width: f32,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let spacing = ui.spacing().item_spacing;
    let width = ui.available_width().min(max_width);
    let inset = (ui.available_width() - width) * 0.5;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(inset);
        let body = ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = spacing;
            ui.set_width(width);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            contents(ui)
        });
        ui.add_space(inset);
        body.inner
    })
}

pub(in crate::native_ui) fn card_cover(
    ui: &mut egui::Ui,
    covers: &mut CoverArt,
    url: Option<&str>,
    width: f32,
    height: f32,
    loading: bool,
) -> egui::InnerResponse<()> {
    ui.add_space(11.0);
    card_body(ui, width, height, |ui| {
        let bounds = egui::vec2(ui.available_width(), height);
        if loading {
            covers.show_pending(ui, bounds);
        } else {
            covers.show(ui, url, bounds);
        }
    })
}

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

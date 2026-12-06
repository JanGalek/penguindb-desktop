use super::{card_grid, column_panel, panel, primary_button};
use crate::native_ui::{paint_page_icon, Page, ACCENT_SURFACE, BORDER, MUTED, PURPLE, TEXT};
use eframe::egui;

pub(in crate::native_ui) fn dashboard_hero(ui: &mut egui::Ui) -> Option<Page> {
    let mut destination = None;
    panel()
        .fill(egui::Color32::from_rgb(33, 30, 49))
        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(67, 55, 91)))
        .inner_margin(egui::Margin::same(28))
        .show(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.set_min_width(ui.available_width());
            ui.label(
                egui::RichText::new("BUILT FOR LINUX")
                    .size(10.0)
                    .strong()
                    .color(PURPLE),
            );
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new("Less setup. More play.")
                        .heading()
                        .size(34.0)
                        .strong()
                        .color(TEXT),
                )
                .wrap(),
            );
            ui.label(
                egui::RichText::new(
                    "Your games, compatibility reports and gaming tools. All in one workspace.",
                )
                .size(14.0)
                .color(MUTED),
            );
            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                if ui.add(primary_button("Open my library")).clicked() {
                    destination = Some(Page::Launchers);
                }
                if ui.button("Explore games").clicked() {
                    destination = Some(Page::Games);
                }
            });
        });
    destination
}

pub(in crate::native_ui) fn dashboard_metrics(ui: &mut egui::Ui, metrics: &[(&str, &str)]) {
    card_grid(
        ui,
        metrics,
        180.0,
        400.0,
        |(_, label)| egui::IdSalt::new(("dashboard-metric", label)),
        |ui, (value, label), width| {
            let frame = panel();
            column_panel(ui, frame, width, |ui| {
                ui.set_min_height(60.0);
                ui.label(egui::RichText::new(*value).size(28.0).strong().color(TEXT));
                ui.label(egui::RichText::new(*label).size(11.0).color(MUTED));
            });
        },
    );
}

pub(in crate::native_ui) fn dashboard_shortcuts(ui: &mut egui::Ui) -> Option<Page> {
    let shortcuts = [
        (
            Page::Launchers,
            "Your library",
            "Launch games and apply environment profiles.",
        ),
        (
            Page::Runners,
            "Compatibility",
            "Manage Proton, Wine and translation layers.",
        ),
        (
            Page::Environment,
            "Launch profiles",
            "Keep per-game tweaks in one place.",
        ),
        (
            Page::MySystem,
            "Your hardware",
            "Review and share your gaming system.",
        ),
    ];
    let mut destination = None;
    card_grid(
        ui,
        &shortcuts,
        230.0,
        400.0,
        |(page, _, _)| egui::IdSalt::new(("dashboard-shortcut", page)),
        |ui, (page, title, description), width| {
            let widget_id = ui.make_persistent_id(("dashboard-shortcut", page));
            let hovered = ui
                .ctx()
                .read_response(widget_id)
                .is_some_and(|r| r.hovered());
            let frame = panel().stroke(egui::Stroke::new(
                1.0,
                if hovered { PURPLE } else { BORDER },
            ));
            let card = column_panel(ui, frame, width, |ui| {
                ui.set_min_height(120.0);
                let (icon, _) =
                    ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(icon, egui::CornerRadius::same(8), ACCENT_SURFACE);
                paint_page_icon(ui.painter(), icon.shrink(7.0), *page, PURPLE);
                ui.add_space(6.0);
                ui.label(egui::RichText::new(*title).size(15.0).strong().color(TEXT));
                ui.label(egui::RichText::new(*description).size(12.0).color(MUTED));
            });
            if ui
                .interact(card.response.rect, widget_id, egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                destination = Some(*page);
            }
        },
    );
    destination
}

#[cfg(test)]
#[path = "../../../tests/unit/native_ui/components/dashboard.rs"]
mod tests;

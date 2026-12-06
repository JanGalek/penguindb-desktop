use super::super::{
    cover_art::CoverArt, Color32, CornerRadius, Frame, RichText, Stroke, BORDER, MUTED, SURFACE,
};
use super::rating_badge;
use eframe::egui;

pub(in crate::native_ui) struct GameCard<'a> {
    pub title: &'a str,
    pub cover: Option<&'a str>,
    pub rating: Option<&'a str>,
    pub report_count: u32,
}

impl GameCard<'_> {
    pub(in crate::native_ui) fn show(
        &self,
        ui: &mut egui::Ui,
        covers: &mut CoverArt,
        id: egui::IdSalt,
        width: f32,
    ) -> egui::Response {
        let card = Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(15))
            .show(ui, |ui| {
                let content_width = (width - 2.0).max(1.0);
                ui.set_min_width(content_width);
                ui.set_max_width(content_width);
                ui.vertical(|ui| {
                    covers.show(ui, self.cover, egui::vec2(content_width, 210.0));
                    let gap = ui.spacing().item_spacing.x;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(11.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(content_width - 22.0, 64.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                ui.add_space(8.0);
                                ui.add_sized(
                                    egui::vec2(ui.available_width(), 20.0),
                                    egui::Label::new(
                                        RichText::new(self.title).strong().color(Color32::WHITE),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(self.title);
                                ui.horizontal(|ui| {
                                    if let Some(rating) = self.rating {
                                        rating_badge(ui, rating);
                                    }
                                    ui.label(
                                        RichText::new(format!("{} reports", self.report_count))
                                            .size(10.0)
                                            .color(MUTED),
                                    );
                                });
                            },
                        );
                        ui.add_space(11.0);
                    });
                });
            });
        ui.interact(
            card.response.rect,
            ui.scope_id().with_salt(id),
            egui::Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("Open {}", self.title))
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/native_ui/components/game_card.rs"]
mod tests;

use super::super::{
    cover_art::CoverArt, Color32, CornerRadius, Frame, RichText, Stroke, BORDER, MUTED, SURFACE,
};
use super::{card_body, card_cover, rating_badge};
use eframe::egui;

pub(in crate::native_ui) struct GameCard<'a> {
    pub title: &'a str,
    pub cover: Option<&'a str>,
    pub rating: Option<&'a str>,
    pub report_count: u32,
    pub kind: Option<&'a str>,
}

impl GameCard<'_> {
    pub(in crate::native_ui) fn show(
        &self,
        ui: &mut egui::Ui,
        covers: &mut CoverArt,
        id: egui::IdSalt,
        width: f32,
    ) -> egui::Response {
        let widget_id = ui.scope_id().with_salt(id);
        let hovered = ui
            .ctx()
            .read_response(widget_id)
            .is_some_and(|r| r.hovered());
        let card = Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(
                1.0,
                if hovered { super::PURPLE } else { BORDER },
            ))
            .corner_radius(CornerRadius::same(14))
            .show(ui, |ui| {
                let content_width = (width - 2.0).max(1.0);
                ui.set_min_width(content_width);
                ui.set_max_width(content_width);
                ui.vertical(|ui| {
                    card_cover(ui, covers, self.cover, content_width, 210.0, false);
                    card_body(ui, content_width, 64.0, |ui| {
                        ui.add_space(8.0);
                        ui.add_sized(
                            egui::vec2(ui.available_width(), 24.0),
                            egui::Label::new(
                                RichText::new(self.title)
                                    .size(16.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .truncate(),
                        )
                        .on_hover_text(self.title);
                        ui.horizontal_wrapped(|ui| {
                            if let Some(rating) = self.rating {
                                rating_badge(ui, rating);
                            }
                            ui.label(
                                RichText::new(format!("{} reports", self.report_count))
                                    .size(13.0)
                                    .color(MUTED),
                            );
                        });
                        if let Some(kind) = self.kind {
                            ui.label(RichText::new(kind).small().color(MUTED));
                        }
                        ui.add_space(11.0);
                    });
                });
            });
        ui.interact(card.response.rect, widget_id, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("Open {}", self.title))
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/native_ui/components/game_card.rs"]
mod tests;

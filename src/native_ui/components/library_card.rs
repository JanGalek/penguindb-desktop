use super::{card_body, card_cover, BORDER, SURFACE};
use crate::native_ui::cover_art::CoverArt;
use eframe::egui;

pub(in crate::native_ui) struct LibraryCard<'a> {
    pub title: &'a str,
    pub game_id: &'a str,
    pub cover: Option<&'a str>,
    pub loading_cover: bool,
    pub cover_error: Option<&'a str>,
    pub details_enabled: bool,
}

impl LibraryCard<'_> {
    pub(in crate::native_ui) fn show<R>(
        &self,
        ui: &mut egui::Ui,
        covers: &mut CoverArt,
        width: f32,
        contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<R> {
        let mut details = None;
        let mut card = egui::Frame::new()
            .fill(SURFACE)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .corner_radius(egui::CornerRadius::same(14))
            .show(ui, |ui| {
                let content_width = (width - 2.0).max(1.0);
                ui.set_width(content_width);
                ui.vertical(|ui| {
                    let artwork = card_cover(
                        ui,
                        covers,
                        self.cover,
                        content_width,
                        188.0,
                        self.loading_cover,
                    );
                    if self.details_enabled {
                        details = Some(
                            ui.interact(
                                artwork.response.rect,
                                ui.make_persistent_id("library-artwork-details"),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Open game details"),
                        );
                    }
                    let body = card_body(ui, content_width, 176.0, |ui| {
                        ui.add_space(8.0);
                        let title = ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new(self.title)
                                        .size(16.0)
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                )
                                .truncate()
                                .sense(if self.details_enabled {
                                    egui::Sense::click()
                                } else {
                                    egui::Sense::hover()
                                }),
                            )
                            .on_hover_text(format!(
                                "{}\nGame ID: {}{}",
                                self.title,
                                self.game_id,
                                if self.details_enabled {
                                    "\nOpen game details"
                                } else {
                                    "\nMatch this game to open its PenguinDB details"
                                }
                            ));
                        if self.details_enabled {
                            let title = title.on_hover_cursor(egui::CursorIcon::PointingHand);
                            details = Some(if let Some(response) = details.take() {
                                response.union(title)
                            } else {
                                title
                            });
                        }
                        ui.add_space(5.0);
                        if let Some(error) = self.cover_error {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!("Cover: {error}"))
                                        .size(12.0)
                                        .color(egui::Color32::LIGHT_RED),
                                )
                                .truncate(),
                            )
                            .on_hover_text(error);
                        }
                        contents(ui)
                    });
                    ui.add_space(11.0);
                    body.inner
                })
                .inner
            });
        if let Some(details) = details {
            card.response = card.response.union(details);
        }
        card
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/native_ui/components/library_card.rs"]
mod tests;

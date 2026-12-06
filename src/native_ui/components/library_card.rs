use super::{card_body, card_cover, BORDER, SURFACE};
use crate::native_ui::cover_art::CoverArt;
use eframe::egui;

pub(in crate::native_ui) struct LibraryCard<'a> {
    pub title: &'a str,
    pub game_id: &'a str,
    pub cover: Option<&'a str>,
    pub loading_cover: bool,
    pub cover_error: Option<&'a str>,
}

impl LibraryCard<'_> {
    pub(in crate::native_ui) fn show<R>(
        &self,
        ui: &mut egui::Ui,
        covers: &mut CoverArt,
        width: f32,
        contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<R> {
        egui::Frame::new()
            .fill(SURFACE)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .corner_radius(egui::CornerRadius::same(14))
            .show(ui, |ui| {
                let content_width = (width - 2.0).max(1.0);
                ui.set_width(content_width);
                ui.vertical(|ui| {
                    card_cover(
                        ui,
                        covers,
                        self.cover,
                        content_width,
                        188.0,
                        self.loading_cover,
                    );
                    let body = card_body(ui, content_width, 176.0, |ui| {
                        ui.add_space(8.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(self.title)
                                    .size(15.0)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .truncate(),
                        )
                        .on_hover_text(format!("{}\nGame ID: {}", self.title, self.game_id));
                        ui.add_space(5.0);
                        if let Some(error) = self.cover_error {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!("Cover: {error}"))
                                        .size(10.0)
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
            })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/native_ui/components/library_card.rs"]
mod tests;

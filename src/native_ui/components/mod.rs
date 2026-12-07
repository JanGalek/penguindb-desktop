mod card_layout;
mod custom_game_fields;
mod dashboard;
mod dialog;
mod form_field;
mod game_card;
mod library_card;
mod library_filters;
mod page_heading;
mod profile_editor;
mod profile_picker;
mod runner_usage;
mod status;
mod web_icons;

pub(super) use card_layout::{card_body, card_cover, card_grid, content_column, selection_card};
pub(super) use custom_game_fields::custom_game_fields;
pub(super) use dashboard::{dashboard_hero, dashboard_metrics, dashboard_shortcuts};
pub(super) use dialog::{confirmation_actions, dialog, result_dialog, ConfirmationAction};
pub(super) use form_field::form_field;
pub(super) use game_card::GameCard;
pub(super) use library_card::LibraryCard;
pub(super) use library_filters::{library_filters, SteamFilter};
pub(super) use page_heading::{page_header, page_heading};
pub(super) use profile_editor::profile_editor;
pub(super) use profile_picker::profile_picker;
pub(super) use runner_usage::{runner_usage, runner_usage_label, steam_default_summary};
pub(super) use status::{loading_message, status_message, StatusKind};
pub(super) use web_icons::{configure_fonts, WebIcon};

use super::{
    Color32, CornerRadius, Frame, Margin, RichText, Stroke, ACCENT_SURFACE, BACKGROUND, BORDER,
    PURPLE, SURFACE,
};
use eframe::egui;

pub(super) fn primary_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).strong().color(BACKGROUND))
        .fill(PURPLE)
        .stroke(Stroke::NONE)
}

pub(super) fn destructive_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(label).fill(Color32::from_rgb(100, 30, 42))
}

pub(super) fn panel() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(18))
}

pub(super) fn column_panel<R>(
    ui: &mut egui::Ui,
    frame: Frame,
    width: f32,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    frame.show(ui, |ui| {
        ui.set_width((width - frame.total_margin().sum().x).max(1.0));
        ui.vertical(contents).inner
    })
}

pub(super) fn tab_group<R>(
    ui: &mut egui::Ui,
    add_tabs: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    Frame::new()
        .fill(BACKGROUND)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| ui.horizontal_wrapped(add_tabs).inner)
}

pub(super) fn tab(selected: bool, label: &str) -> egui::Button<'_> {
    egui::Button::selectable(selected, label).fill(if selected {
        ACCENT_SURFACE
    } else {
        Color32::TRANSPARENT
    })
}

pub(super) fn rating_color(rating: &str) -> Color32 {
    match rating.to_ascii_lowercase().as_str() {
        "platinum" => Color32::from_rgb(192, 132, 252),
        "gold" => Color32::from_rgb(250, 204, 21),
        "silver" => Color32::from_rgb(203, 213, 225),
        "bronze" => Color32::from_rgb(251, 146, 60),
        "native" => Color32::from_rgb(74, 222, 128),
        "broken" | "borked" => Color32::from_rgb(248, 113, 113),
        _ => Color32::from_rgb(167, 139, 250),
    }
}

pub(super) fn rating_badge(ui: &mut egui::Ui, rating: &str) {
    let color = rating_color(rating);
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            28,
        ))
        .stroke(Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 80),
        ))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(rating).size(12.0).strong().color(color));
        });
}

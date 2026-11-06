use iced::widget::{column, pick_list, row, text};
use iced::{Alignment, Element, Theme};
use crate::app::application::Message;
use crate::app::settings::themes;

pub fn view<'a>(current_theme: &'a Theme) -> Element<'a, Message> {
    let theme_picker = pick_list(
        themes::THEMES,
        Some(current_theme),
        Message::ThemeChanged,
    )
    .placeholder("Select theme...");

    column![
        text("Settings Screen").size(28),
        row![
            text("Theme:"),
            theme_picker,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    ]
    .spacing(15)
    .align_x(Alignment::Center)
    .into()
}
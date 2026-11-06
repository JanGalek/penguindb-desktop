use iced::widget::{column, text};
use iced::{Alignment, Element};
use crate::app::application::Message;

pub fn view<'a>() -> Element<'a, Message> {
    column![
        text("About Screen").size(28),
        text("Built with Rust and Iced GUI framework.").size(16),
        text("Version 0.1.0").size(14),
    ]
    .spacing(10)
    .align_x(Alignment::Center)
    .into()
}
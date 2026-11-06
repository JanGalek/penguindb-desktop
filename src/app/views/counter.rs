use iced::widget::{button, column, row, text};
use iced::{Alignment, Element};
use crate::app::application::Message;

pub fn view<'a>(value: i32) -> Element<'a, Message> {
    column![
        text("Counter Screen").size(28),
        text(value).size(60),
        row![
            button(" - Decrement ").on_press(Message::Decrement),
            button(" + Increment ").on_press(Message::Increment),
        ]
        .spacing(15)
        .align_y(Alignment::Center),
        button("Reset").on_press(Message::Reset),
    ]
    .spacing(15)
    .align_x(Alignment::Center)
    .into()
}
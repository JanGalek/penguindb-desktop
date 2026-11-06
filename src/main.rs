mod app;

use app::application;
use iced::window::{icon, Settings as WindowSettings};
use iced::Size;

pub fn main() -> iced::Result {
    let window_icon = image::open("icon.png")
        .ok()
        .and_then(|img| {
            let img = img.to_rgba8();
            let (width, height) = img.dimensions();
            icon::from_rgba(img.into_raw(), width, height).ok()
        });

    application::create(WindowSettings {
        size: Size::new(500.0, 400.0),
        min_size: Some(Size::new(350.0, 300.0)),
        icon: window_icon,
        ..Default::default()
    })
    
}

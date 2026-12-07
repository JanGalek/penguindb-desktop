use super::*;

fn items(kind: Kind) -> Vec<Item> {
    (0..3)
        .map(|index| Item {
            kind,
            url: if kind == Kind::Video {
                "https://youtu.be/abcdefghijk".into()
            } else {
                format!("https://untrusted.example/{index}.jpg")
            },
            preview: Some(format!("https://untrusted.example/{index}.jpg")),
            title: Some(format!("Media {index}")),
        })
        .collect()
}

fn texts(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    output
        .shapes
        .iter()
        .filter_map(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                Some((text.galley.text().to_string(), text.visual_bounding_rect()))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn gallery_keyboard_wraps_both_directions_and_escape_dismisses() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut gallery = State::default();
    gallery.open(items(Kind::Image), 0);
    let mut covers = CoverArt::default();
    let mut video = Player::default();
    for (key, title) in [
        (egui::Key::ArrowLeft, Some("Media 2")),
        (egui::Key::ArrowRight, Some("Media 0")),
        (egui::Key::ArrowRight, Some("Media 1")),
        (egui::Key::Escape, None),
    ] {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 800.0),
                )),
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |_| gallery.render(&context, &mut covers, &mut video, &mut None),
        );
        output.drop_without_applying_deltas();
        assert_eq!(
            gallery.selected().and_then(|item| item.title.as_deref()),
            title
        );
    }
}

#[test]
fn gallery_buttons_and_backdrop_clicks_navigate_or_dismiss() {
    for target in ["\u{f060}", "\u{f061}", "backdrop"] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut gallery = State::default();
        gallery.open(items(Kind::Image), 0);
        let mut covers = CoverArt::default();
        let mut video = Player::default();
        let mut position = egui::Pos2::ZERO;
        for frame in 0..5 {
            let events = if frame < 3 {
                vec![]
            } else {
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 3,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            };
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 800.0),
                    )),
                    events,
                    ..Default::default()
                },
                |_| gallery.render(&context, &mut covers, &mut video, &mut None),
            );
            if frame == 2 {
                position = if target == "backdrop" {
                    egui::pos2(2.0, 2.0)
                } else {
                    texts(&output)
                        .iter()
                        .find(|(text, _)| text == target)
                        .unwrap()
                        .1
                        .center()
                };
            }
            output.drop_without_applying_deltas();
        }
        assert_eq!(
            gallery.selected().and_then(|item| item.title.as_deref()),
            match target {
                "\u{f060}" => Some("Media 2"),
                "\u{f061}" => Some("Media 1"),
                _ => None,
            }
        );
    }
}

#[test]
fn thumbnail_click_selects_media_and_multi_item_gallery_fits_compact_windows() {
    for width in [320.0, 1000.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut gallery = State::default();
        gallery.open(items(Kind::Image), 0);
        let mut covers = CoverArt::default();
        let mut video = Player::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0));
        let mut position = egui::Pos2::ZERO;
        for frame in 0..5 {
            let events = if frame < 3 {
                vec![]
            } else {
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 3,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            };
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |_| {
                    gallery.render(&context, &mut covers, &mut video, &mut None);
                },
            );
            let labels = texts(&output);
            output.drop_without_applying_deltas();
            if frame == 2 {
                let rect = context
                    .memory(|memory| memory.area_rect(egui::Id::unique("game-media-gallery")))
                    .unwrap();
                assert!(screen.contains_rect(rect), "{rect:?}");
                position = labels
                    .iter()
                    .filter(|(text, rect)| {
                        text.contains("Preview unavailable") && rect.center().y > screen.center().y
                    })
                    .nth(1)
                    .unwrap()
                    .1
                    .center();
            }
        }
        assert_eq!(
            gallery.selected().unwrap().title.as_deref(),
            Some("Media 1")
        );
    }
}

#[test]
fn unavailable_video_engine_is_visible_and_does_not_launch_a_browser() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut gallery = State::default();
    gallery.open(items(Kind::Video), 1);
    let mut covers = CoverArt::default();
    let mut video = Player::default();
    let mut error = None;
    let mut rendered = Vec::new();
    for _ in 0..3 {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 800.0),
                )),
                ..Default::default()
            },
            |_| {
                gallery.render(&context, &mut covers, &mut video, &mut error);
            },
        );
        rendered = texts(&output);
        output.drop_without_applying_deltas();
    }
    assert!(rendered
        .iter()
        .any(|(text, _)| text.contains("Embedded playback requires")));
    assert_eq!(gallery.selected().unwrap().kind, Kind::Video);
    assert!(error.is_none());
}

#[test]
fn opening_a_later_item_scrolls_its_active_thumbnail_into_view() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut gallery = State::default();
    let mut media = items(Kind::Image);
    media.extend(items(Kind::Image));
    media.extend(items(Kind::Image));
    gallery.open(media, 8);
    let mut covers = CoverArt::default();
    let mut video = Player::default();
    let mut active_thumbnail = None;
    for frame in 0..6 {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(320.0, 600.0),
                )),
                time: Some(frame as f64 * 0.2),
                ..Default::default()
            },
            |_| gallery.render(&context, &mut covers, &mut video, &mut None),
        );
        active_thumbnail = output.shapes.iter().find_map(|shape| {
            if let egui::Shape::Rect(rect) = &shape.shape {
                if rect.stroke.color == PURPLE {
                    return Some((rect.rect, shape.clip_rect));
                }
            }
            None
        });
        output.drop_without_applying_deltas();
    }
    let (rect, clip) = active_thumbnail.expect("Active thumbnail border");
    assert!(clip.expand(1.0).contains_rect(rect), "{rect:?}, {clip:?}");
}

use super::*;

#[test]
fn youtube_sources_are_canonical_and_do_not_accept_untrusted_urls_or_options() {
    for input in [
        "https://www.youtube.com/watch?v=abcdefghijk&list=playlist",
        "https://youtu.be/abcdefghijk",
        "https://www.youtube-nocookie.com/embed/abcdefghijk",
    ] {
        assert_eq!(
            youtube_url(input).unwrap(),
            "https://www.youtube.com/watch?v=abcdefghijk"
        );
    }
    for input in [
        "http://youtube.com/watch?v=abcdefghijk",
        "https://youtube.com.evil.test/watch?v=abcdefghijk",
        "https://user@youtube.com/watch?v=abcdefghijk",
        "https://youtube.com:1234/watch?v=abcdefghijk",
        "https://youtu.be/abcdefghijk/other",
        "https://youtube.com/watch?v=--script=1",
        "file:///tmp/video.mp4",
    ] {
        assert!(youtube_url(input).is_err(), "{input}");
    }
}

#[test]
#[ignore = "Requires the system libmpv runtime"]
fn native_video_backend_initializes_and_stops_without_user_configuration() {
    let core = Core::new().expect("Install the libmpv runtime and yt-dlp");
    core.command(&["stop"]).unwrap();
}

#[test]
fn long_playback_errors_do_not_push_gallery_controls_outside_compact_windows() {
    use super::super::{cover_art::CoverArt, gallery};

    let context = egui::Context::default();
    super::super::configure_style(&context);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 500.0));
    let mut player = Player::default();
    player.shared.change(|state| {
        state.error = Some(
            "libmpv is unavailable. Install the runtime dependencies and restart PenguinDB. "
                .repeat(8),
        );
    });
    let mut gallery = gallery::State::default();
    gallery.open(
        (0..3)
            .map(|_| gallery::Item {
                kind: gallery::Kind::Video,
                url: "https://youtu.be/abcdefghijk".into(),
                preview: None,
                title: Some("Trailer".into()),
            })
            .collect(),
        1,
    );
    let mut covers = CoverArt::default();
    for _ in 0..3 {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |_| gallery.render(&context, &mut covers, &mut player, &mut None),
        );
        output.drop_without_applying_deltas();
    }
    let rect = context
        .memory(|memory| memory.area_rect(egui::Id::unique("game-media-gallery")))
        .unwrap();
    assert!(screen.contains_rect(rect), "{rect:?}");
}

#[test]
fn modern_controls_have_a_full_width_seek_bar_and_work_in_compact_windows() {
    use super::super::{cover_art::CoverArt, gallery};

    for width in [320.0, 1000.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0));
        let (sender, receiver) = mpsc::channel();
        let mut player = Player::default();
        player.commands = Some(sender);
        let mut gallery = gallery::State::default();
        gallery.open(
            vec![gallery::Item {
                kind: gallery::Kind::Video,
                url: "https://youtu.be/abcdefghijk".into(),
                preview: None,
                title: Some("Trailer".into()),
            }],
            0,
        );
        let mut covers = CoverArt::default();
        let mut seek_bar = None;
        let mut pause = None;
        for _ in 0..4 {
            player.shared.change(|state| {
                *state = Snapshot {
                    position: 30.0,
                    duration: 120.0,
                    ..Default::default()
                }
            });
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |_| gallery.render(&context, &mut covers, &mut player, &mut None),
            );
            seek_bar = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.rect.width() > width * 0.65 && rect.rect.height() <= 12.0 =>
                {
                    Some(rect.rect)
                }
                _ => None,
            });
            pause = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "\u{f04c}" => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            });
            output.drop_without_applying_deltas();
        }
        let modal = context
            .memory(|memory| memory.area_rect(egui::Id::unique("game-media-gallery")))
            .unwrap();
        assert!(screen.contains_rect(modal), "{modal:?}");
        let bar = seek_bar.expect("Timeline must span the player width");
        while receiver.try_recv().is_ok() {}
        for position in [
            pause.expect("Pause icon"),
            egui::pos2(bar.left() + bar.width() * 0.75, bar.center().y),
        ] {
            for pressed in [true, false] {
                let output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events: vec![
                            egui::Event::PointerMoved(position),
                            egui::Event::PointerButton {
                                pos: position,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ],
                        ..Default::default()
                    },
                    |_| gallery.render(&context, &mut covers, &mut player, &mut None),
                );
                output.drop_without_applying_deltas();
            }
        }
        let commands: Vec<_> = receiver.try_iter().collect();
        assert!(commands
            .iter()
            .any(|command| matches!(command, Control::Pause)));
        assert!(commands.iter().any(
            |command| matches!(command, Control::Seek(seconds) if (80.0..100.0).contains(seconds))
        ));
        gallery.close(&mut player);
    }
}

use super::*;

#[test]
fn artwork_and_title_open_details_without_intercepting_footer_actions() {
    for enabled in [false, true] {
        for target in ["artwork", "title", "play"] {
            let context = egui::Context::default();
            crate::native_ui::configure_style(&context);
            let mut covers = CoverArt::default();
            let mut clicked = false;
            let mut played = false;
            let mut card_rect = egui::Rect::NOTHING;
            let mut play_rect = egui::Rect::NOTHING;
            let mut position = egui::Pos2::ZERO;
            for frame in 0..3 {
                let events = if frame == 0 {
                    Vec::new()
                } else {
                    vec![
                        egui::Event::PointerMoved(position),
                        egui::Event::PointerButton {
                            pos: position,
                            button: egui::PointerButton::Primary,
                            pressed: frame == 1,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]
                };
                let output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(300.0, 700.0),
                        )),
                        time: Some(frame as f64 * 0.1),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let response = LibraryCard {
                            title: "Detail fixture",
                            game_id: "fixture",
                            cover: None,
                            loading_cover: false,
                            cover_error: None,
                            details_enabled: enabled,
                        }
                        .show(ui, &mut covers, 300.0, |ui| {
                            let play = ui.button("Play");
                            play_rect = play.rect;
                            played = play.clicked();
                        })
                        .response;
                        card_rect = response.rect;
                        clicked = response.clicked();
                    },
                );
                let title_rect = output.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(label) if label.galley.text() == "Detail fixture" => {
                        Some(label.galley.rect.translate(label.pos.to_vec2()))
                    }
                    _ => None,
                });
                output.drop_without_applying_deltas();
                if frame == 0 {
                    position = match target {
                        "artwork" => egui::pos2(card_rect.center().x, card_rect.top() + 90.0),
                        "title" => title_rect.unwrap().center(),
                        _ => play_rect.center(),
                    };
                }
            }
            assert_eq!(
                clicked,
                enabled && target != "play",
                "{target}, enabled={enabled}"
            );
            assert_eq!(played, target == "play", "{target}, enabled={enabled}");
        }
    }
}

#[test]
fn library_cards_bound_loading_artwork_titles_and_action_rows() {
    for width in [240.0, 300.0] {
        let context = egui::Context::default();
        crate::native_ui::configure_style(&context);
        let mut covers = CoverArt::default();
        let mut rect = egui::Rect::NOTHING;
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 700.0),
                )),
                time: Some(1.0),
                ..Default::default()
            },
            |ui| {
                rect = LibraryCard {
                    title: "A launcher game with a long name",
                    game_id: "fixture",
                    cover: None,
                    loading_cover: true,
                    cover_error: None,
                    details_enabled: true,
                }
                .show(ui, &mut covers, width, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let _ = ui.button("Play");
                        ui.label("Installed");
                    });
                    ui.label("Environment profile");
                    ui.horizontal_wrapped(|ui| {
                        let _ = ui.button("Match");
                        let _ = ui.button("Link manually");
                    });
                })
                .response
                .rect;
            },
        );
        let spinner = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Path(path) if path.points.len() >= 8 => {
                Some(egui::Rect::from_points(&path.points))
            }
            _ => None,
        });
        let title = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(label) if label.galley.text().starts_with("A launcher game") => {
                Some(label.galley.rect.translate(label.pos.to_vec2()))
            }
            _ => None,
        });
        output.drop_without_applying_deltas();
        assert!(rect.width() <= width + 0.1);
        assert!(rect.contains_rect(spinner.expect("API cover lookup must remain visibly loading")));
        let title = title.expect("The title must remain visible");
        assert!(
            (title.left() - rect.left() - 12.0).abs() < 0.1,
            "Titles must align to the body inset"
        );
        assert!(title.right() <= rect.right() - 11.0);
    }
}

use super::*;

#[test]
fn cards_keep_vertical_layout_and_click_only_the_requested_game() {
    for width in [165.0, 260.0] {
        let context = egui::Context::default();
        super::super::super::configure_style(&context);
        let mut covers = CoverArt::default();
        let card = GameCard {
            title: "A very long game title shared by two distinct games",
            cover: None,
            rating: Some("Gold"),
            report_count: 12,
            kind: None,
        };
        let screen =
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width * 2.0 + 60.0, 600.0));
        let mut rects = Vec::new();
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                ui.horizontal(|ui| {
                    for id in ["first-game", "second-game"] {
                        rects.push(
                            card.show(ui, &mut covers, egui::IdSalt::new(id), width)
                                .rect,
                        );
                    }
                });
            },
        );
        output.drop_without_applying_deltas();
        assert_eq!(rects.len(), 2);
        for rect in &rects {
            assert!(
                rect.width() <= width + 0.1,
                "card exceeded its grid width: {rect:?}"
            );
            assert!(
                rect.height() >= 300.0 && rect.height() <= 330.0,
                "redesigned card content must stay vertical and compact: {rect:?}"
            );
        }
        let position = egui::pos2(rects[1].center().x, rects[1].top() + 40.0);
        let mut clicked = Vec::new();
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
                |ui| {
                    ui.horizontal(|ui| {
                        for id in ["first-game", "second-game"] {
                            if card
                                .show(ui, &mut covers, egui::IdSalt::new(id), width)
                                .clicked()
                            {
                                clicked.push(id);
                            }
                        }
                    });
                },
            );
            output.drop_without_applying_deltas();
        }
        assert_eq!(clicked, vec!["second-game"]);
    }
}

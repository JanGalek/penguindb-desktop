use super::*;
use crate::native_ui::cover_art::CoverArt;

#[test]
fn launcher_style_cards_keep_cover_and_controls_inside_their_grid_width() {
    let context = egui::Context::default();
    crate::native_ui::configure_style(&context);
    let mut covers = CoverArt::default();
    let width = 220.0;
    let mut cards = Vec::new();
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(720.0, 700.0),
            )),
            ..Default::default()
        },
        |ui| {
            ui.horizontal_top(|ui| {
                for _ in 0..3 {
                    let response = egui::Frame::new()
                        .stroke(egui::Stroke::new(1.0, egui::Color32::GRAY))
                        .show(ui, |ui| {
                            ui.set_width(width - 2.0);
                            ui.vertical(|ui| {
                                covers.show(ui, None, egui::vec2(width - 2.0, 188.0));
                                card_body(ui, width - 2.0, 176.0, |ui| {
                                    ui.add(
                                        egui::Label::new("A long launcher game title").truncate(),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        let _ = ui.button("Play");
                                        ui.label("Installed");
                                        ui.label("Non-Steam");
                                    });
                                    ui.label("No exact database match for this game");
                                    ui.horizontal_wrapped(|ui| {
                                        let _ = ui.button("Match");
                                        let _ = ui.button("Link manually");
                                        let _ = ui.button("Unlink");
                                    });
                                });
                            });
                        });
                    cards.push(response.response.rect);
                }
            });
        },
    );
    output.drop_without_applying_deltas();
    for card in &cards {
        assert!(
            card.width() <= width + 0.1,
            "Launcher card overflowed: {card:?}"
        );
    }
    for pair in cards.windows(2) {
        assert!(pair[0].right() <= pair[1].left());
    }
    assert!(cards.last().unwrap().right() <= 720.0);
}

#[test]
fn selection_cards_wrap_details_and_preserve_disabled_selection() {
    for width in [240.0, 780.0] {
        for enabled in [false, true] {
            let context = egui::Context::default();
            crate::native_ui::configure_style(&context);
            let screen =
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width + 20.0, 600.0));
            let mut selected = false;
            let mut checkbox = egui::Rect::NOTHING;
            let mut changed = false;
            let mut render = |input| {
                let mut rect = egui::Rect::NOTHING;
                let output = context.run_ui(input, |ui| {
                    let card = selection_card(ui, width, &mut selected, enabled, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Gaming tool");
                            ui.label("Installed package");
                            ui.label("Update available");
                        });
                        ui.label("A detailed description with enough words to wrap on narrow screens.");
                        ui.label("GPU tuning can cause instability. Keep the complete setup warning visible.");
                    });
                    rect = card.response.rect;
                    checkbox = card.inner.0.rect;
                    changed |= card.inner.0.changed();
                });
                output.drop_without_applying_deltas();
                assert!(
                    rect.width() <= width + 0.1,
                    "Tool card overflowed: {rect:?}"
                );
                assert!(screen.contains_rect(rect));
                checkbox.center()
            };
            let position = render(egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            });
            for pressed in [true, false] {
                render(egui::RawInput {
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
                });
            }
            assert_eq!(selected, enabled);
            assert_eq!(changed, enabled);
        }
    }
}

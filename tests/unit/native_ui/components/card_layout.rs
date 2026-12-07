use super::*;
use crate::native_ui::cover_art::CoverArt;

#[test]
fn grid_widgets_have_distinct_ids_even_for_repeated_entries_and_survive_reflow() {
    let context = egui::Context::default();
    crate::native_ui::configure_style(&context);
    let draw = |items: &[u32], viewport| {
        let mut responses = Vec::new();
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(viewport, 800.0),
                )),
                ..Default::default()
            },
            |ui| {
                card_grid(
                    ui,
                    items,
                    240.0,
                    300.0,
                    |item| egui::IdSalt::new(item),
                    |ui, item, width| {
                        egui::Frame::new().show(ui, |ui| {
                            ui.set_width(width);
                            ui.label("Same title");
                            let combo = egui::ComboBox::from_id_salt(("profile-assignment", item))
                                .selected_text("No profile")
                                .show_ui(ui, |ui| {
                                    ui.label("Profile options");
                                });
                            responses.push(combo.response.id);
                        });
                    },
                );
            },
        );
        output.drop_without_applying_deltas();
        responses
    };
    let original = draw(&[1, 2, 1, 3], 720.0);
    assert_eq!(
        original
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        4
    );
    assert_eq!(
        draw(&[1, 2, 1, 3], 1100.0),
        original,
        "Resizing must preserve popup identity"
    );
    let reordered = draw(&[3, 1, 2, 1], 1100.0);
    assert_eq!(reordered[0], original[3]);
    assert_eq!(reordered[2], original[1]);
}

#[test]
fn responsive_grids_keep_gaps_and_do_not_stretch_cards_on_wide_screens() {
    for viewport in [180.0, 500.0, 960.0, 2400.0] {
        let context = egui::Context::default();
        crate::native_ui::configure_style(&context);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(viewport, 3000.0));
        let mut covers = CoverArt::default();
        let items: Vec<_> = (0..13).collect();
        let mut rects = Vec::new();
        let mut clicked = Vec::new();
        let mut render = |input| {
            rects.clear();
            let output = context.run_ui(input, |ui| {
                card_grid(
                    ui,
                    &items,
                    240.0,
                    300.0,
                    |item| egui::IdSalt::new(item),
                    |ui, id, width| {
                        let response = super::super::GameCard {
                            title: "Same title, different game",
                            cover: None,
                            rating: None,
                            report_count: 0,
                            kind: None,
                        }
                        .show(
                            ui,
                            &mut covers,
                            egui::IdSalt::new(("grid-card", id)),
                            width,
                        );
                        rects.push(response.rect);
                        if response.clicked() {
                            clicked.push(*id);
                        }
                    },
                );
            });
            output.drop_without_applying_deltas();
            rects.clone()
        };
        let first = render(egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        });
        assert_eq!(first.len(), items.len());
        for rect in &first {
            assert!(
                rect.width() <= 300.1,
                "Wide-window cards must not stretch: {rect:?}"
            );
            assert!(rect.right() <= viewport + 0.1, "Grid overflowed: {rect:?}");
        }
        for pair in first.windows(2) {
            if (pair[0].top() - pair[1].top()).abs() < 1.0 {
                assert!(pair[1].left() - pair[0].right() >= 17.9);
            } else {
                assert!(pair[1].top() - pair[0].bottom() >= 17.9);
            }
        }
        if viewport == 2400.0 {
            assert!(
                first
                    .iter()
                    .filter(|rect| rect.top() == first[0].top())
                    .count()
                    >= 6
            );
        }
        let position = first[1].center();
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
        assert_eq!(clicked, vec![1]);
    }
}

#[test]
fn content_columns_are_centered_and_bounded_without_widening_small_viewports() {
    for viewport in [360.0, 1440.0, 2400.0] {
        let context = egui::Context::default();
        let mut rect = egui::Rect::NOTHING;
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(viewport, 600.0),
                )),
                ..Default::default()
            },
            |ui| {
                content_column(ui, 1440.0, |ui| {
                    ui.label("Gaming tools");
                    rect = ui.min_rect();
                });
            },
        );
        output.drop_without_applying_deltas();
        assert!((rect.width() - viewport.min(1440.0)).abs() < 0.1);
        assert!((rect.center().x - viewport * 0.5).abs() < 0.1);
    }
}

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
                                card_cover(ui, &mut covers, None, width - 2.0, 188.0, false);
                                card_body(ui, width - 2.0, 176.0, |ui| {
                                    ui.add(
                                        egui::Label::new("A long launcher game title").truncate(),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        let _ = ui.button("Play");
                                        ui.label("Installed");
                                        ui.label("Non-Steam");
                                    });
                                    ui.add_space(11.0);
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

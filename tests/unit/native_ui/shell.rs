use super::*;

#[test]
fn clickable_controls_share_the_hand_cursor_only_when_enabled() {
    for kind in [
        "back",
        "small",
        "primary",
        "destructive",
        "selectable",
        "checkbox",
        "radio",
        "combo",
        "collapsing",
        "custom",
    ] {
        for enabled in [true, false] {
            let context = egui::Context::default();
            super::super::configure_style(&context);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 400.0));
            let mut checked = false;
            let mut rect = egui::Rect::NOTHING;
            for frame in 0..3 {
                let output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events: if frame == 2 {
                            vec![egui::Event::PointerMoved(rect.center())]
                        } else {
                            vec![]
                        },
                        ..Default::default()
                    },
                    |ui| {
                        rect = ui
                            .add_enabled_ui(enabled, |ui| match kind {
                                "back" => ui.button("Back to Launchers"),
                                "small" => ui.small_button("Refresh"),
                                "primary" => ui.add(components::primary_button("Submit report")),
                                "destructive" => ui.add(components::destructive_button("Delete")),
                                "selectable" => ui.selectable_label(true, "Overview"),
                                "checkbox" => ui.checkbox(&mut checked, "Installed only"),
                                "radio" => ui.radio(true, "All games"),
                                "combo" => {
                                    egui::ComboBox::from_id_salt("cursor-test-combo")
                                        .selected_text("Steam")
                                        .show_ui(ui, |_| {})
                                        .response
                                }
                                "collapsing" => {
                                    egui::CollapsingHeader::new("Your system")
                                        .show(ui, |_| {})
                                        .header_response
                                }
                                "custom" => {
                                    ui.allocate_exact_size(
                                        egui::vec2(100.0, 40.0),
                                        egui::Sense::click(),
                                    )
                                    .1
                                }
                                _ => unreachable!(),
                            })
                            .inner
                            .rect;
                    },
                );
                if frame == 2 {
                    assert_eq!(
                        output.platform_output.cursor_icon,
                        if enabled {
                            egui::CursorIcon::PointingHand
                        } else {
                            egui::CursorIcon::Default
                        },
                        "{kind}, enabled: {enabled}",
                    );
                }
                output.drop_without_applying_deltas();
            }
        }
    }
}

#[test]
fn shared_button_cursor_preserves_text_drag_and_explicit_cursors() {
    for (kind, expected) in [
        ("text", egui::CursorIcon::Text),
        ("drag", egui::CursorIcon::Default),
        ("explicit", egui::CursorIcon::Crosshair),
    ] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 400.0));
        let mut value = String::from("Editable text");
        let mut rect = egui::Rect::NOTHING;
        for frame in 0..3 {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events: if frame == 2 {
                        vec![egui::Event::PointerMoved(rect.center())]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                },
                |ui| {
                    rect = match kind {
                        "text" => ui.text_edit_singleline(&mut value).rect,
                        "drag" => {
                            ui.allocate_exact_size(
                                egui::vec2(100.0, 40.0),
                                egui::Sense::click_and_drag(),
                            )
                            .1
                            .rect
                        }
                        "explicit" => {
                            ui.allocate_exact_size(egui::vec2(100.0, 40.0), egui::Sense::click())
                                .1
                                .on_hover_cursor(egui::CursorIcon::Crosshair)
                                .rect
                        }
                        _ => unreachable!(),
                    };
                },
            );
            if frame == 2 {
                assert_eq!(output.platform_output.cursor_icon, expected, "{kind}");
            }
            output.drop_without_applying_deltas();
        }
    }
}

#[test]
fn find_a_game_shows_a_hand_cursor_and_opens_the_catalogue() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0));
    let mut page = Page::Home;
    let mut button = None;
    for _ in 0..3 {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| toolbar(ui, &mut page),
        );
        button = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Find a game" => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        });
        output.drop_without_applying_deltas();
    }
    let position = button.expect("The catalogue button must be visible");
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerMoved(position)],
            ..Default::default()
        },
        |ui| toolbar(ui, &mut page),
    );
    assert_eq!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::PointingHand
    );
    output.drop_without_applying_deltas();
    assert_eq!(page, Page::Home);
    for pressed in [true, false] {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events: vec![egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ui| toolbar(ui, &mut page),
            )
            .drop_without_applying_deltas();
    }
    assert_eq!(page, Page::Games);
}

#[test]
fn the_application_logo_is_drawn_only_in_the_titlebar() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let logo = super::super::load_logo(&context);
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        },
        |ui| {
            super::super::window_chrome::show(ui, "PenguinDB", &logo);
            egui::CentralPanel::default().show(ui, |ui| {
                workspace(ui, Page::Home, |ui, _| {
                    ui.label("Content");
                });
            });
        },
    );
    let logos = output
        .shapes
        .iter()
        .filter(|shape| match &shape.shape {
            egui::Shape::Rect(rect) => rect
                .brush
                .as_ref()
                .is_some_and(|brush| brush.fill_texture_id == logo.id()),
            egui::Shape::Mesh(mesh) => mesh.texture_id == logo.id(),
            _ => false,
        })
        .count();
    output.drop_without_applying_deltas();
    assert_eq!(logos, 1);
}

#[test]
fn zoom_wheel_preserves_default_sensitivity_for_lines_and_pixels() {
    for (unit, source, delta) in [
        (
            egui::MouseWheelUnit::Line,
            egui::MouseWheelSource::Wheel,
            1.0,
        ),
        (
            egui::MouseWheelUnit::Point,
            egui::MouseWheelSource::Trackpad,
            5.0,
        ),
    ] {
        let default = egui::Context::default();
        let styled = egui::Context::default();
        super::super::configure_style(&styled);
        let mut zoom = [1.0, 1.0];
        for (index, context) in [&default, &styled].into_iter().enumerate() {
            for frame in 0..32 {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 600.0),
                    )),
                    time: Some(frame as f64 / 60.0),
                    ..Default::default()
                };
                if frame == 2 {
                    input.events.push(egui::Event::MouseWheel {
                        unit,
                        delta: egui::vec2(0.0, delta),
                        source,
                        phase: egui::TouchPhase::Move,
                        modifiers: egui::Modifiers::COMMAND,
                    });
                }
                if index == 1 {
                    super::super::preserve_zoom_wheel_speed(context, &mut input);
                }
                context
                    .run_ui(input, |ui| {
                        zoom[index] *= ui.input(|input| input.zoom_delta())
                    })
                    .drop_without_applying_deltas();
            }
        }
        assert!(zoom[0] > 1.0, "The fixture must actually zoom");
        assert!(
            (zoom[0] - zoom[1]).abs() < 0.0001,
            "{unit:?}: zoom {} changed to {}",
            zoom[0],
            zoom[1]
        );
    }
}

#[test]
fn wheel_notches_travel_further_without_accelerating_precise_trackpad_input() {
    for (unit, source, delta, frames, expected) in [
        (
            egui::MouseWheelUnit::Line,
            egui::MouseWheelSource::Wheel,
            -1.0,
            32,
            80.0,
        ),
        (
            egui::MouseWheelUnit::Point,
            egui::MouseWheelSource::Trackpad,
            -5.0,
            4,
            5.0,
        ),
    ] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut before = 0.0;
        let mut after = 0.0;
        for frame in 0..frames {
            let mut events = vec![egui::Event::PointerMoved(egui::pos2(400.0, 200.0))];
            if frame == 2 {
                events.push(egui::Event::MouseWheel {
                    unit,
                    delta: egui::vec2(0.0, delta),
                    source,
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 600.0),
                )),
                events,
                time: Some(frame as f64 / 60.0),
                ..Default::default()
            };
            super::super::preserve_zoom_wheel_speed(&context, &mut input);
            let output = context.run_ui(input, |ui| {
                workspace(ui, Page::Games, |ui, _| {
                    after = ui.cursor().top();
                    ui.allocate_space(egui::vec2(ui.available_width(), 2000.0));
                });
            });
            output.drop_without_applying_deltas();
            if frame == 1 {
                before = after;
            }
        }
        assert!(
            (before - after - expected).abs() < 1.0,
            "{unit:?}: moved {} instead of {expected}",
            before - after
        );
    }
}

#[test]
fn workspace_fits_compact_and_wide_windows_and_dispatches_once() {
    for width in [900.0, 1099.0, 1100.0, 1280.0, 1920.0, 2400.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0));
        for (page, _) in Page::ALL {
            let mut calls = 0;
            let mut shell_rect = egui::Rect::NOTHING;
            let mut content_rect = egui::Rect::NOTHING;
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ui, |ui| {
                            shell_rect = workspace(ui, page, |ui, selected| {
                                assert_eq!(selected, page);
                                calls += 1;
                                content_rect = ui.max_rect();
                                ui.label("Content");
                            })
                            .response
                            .rect;
                        });
                },
            );
            output.drop_without_applying_deltas();
            assert_eq!(calls, 1);
            assert!(
                shell_rect.right() <= screen.right() + 0.1,
                "{width}: {shell_rect:?}"
            );
            assert!(
                shell_rect.bottom() <= screen.bottom() + 0.1,
                "{width}: {shell_rect:?}"
            );
            assert!(content_rect.right() <= screen.right() + 0.1);
            assert!(content_rect.width() <= 1600.1);
            let sidebar = if width < 1100.0 { 72.0 } else { 220.0 };
            assert!(content_rect.left() >= sidebar + 24.0);
            if width == 900.0 {
                assert!(
                    content_rect.width() >= 760.0,
                    "compact navigation must release content space"
                );
            }
        }
    }
}

#[test]
fn every_navigation_item_is_clickable_including_icon_only_mode() {
    for compact in [false, true] {
        for (target, label) in Page::ALL {
            let context = egui::Context::default();
            super::super::configure_style(&context);
            let screen = egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(if compact { 48.0 } else { 196.0 }, 100.0),
            );
            let mut rect = egui::Rect::NOTHING;
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| rect = navigation_item(ui, target, label, Page::Home, compact).rect,
            );
            output.drop_without_applying_deltas();
            let mut clicked = 0;
            for pressed in [true, false] {
                let output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events: vec![
                            egui::Event::PointerMoved(rect.center()),
                            egui::Event::PointerButton {
                                pos: rect.center(),
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ],
                        ..Default::default()
                    },
                    |ui| {
                        clicked += usize::from(
                            navigation_item(ui, target, label, Page::Home, compact).clicked(),
                        )
                    },
                );
                output.drop_without_applying_deltas();
            }

            assert_eq!(clicked, 1, "{target:?}, compact: {compact}");
        }
    }
}

#[test]
fn gaming_clients_have_a_distinct_icon_from_launchers_and_games() {
    let render_icon = |page| {
        let context = egui::Context::default();
        let output = context.run_ui(egui::RawInput::default(), |ui| {
            super::super::paint_page_icon(
                ui.painter(),
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(24.0, 24.0)),
                page,
                egui::Color32::WHITE,
            );
        });
        let shapes = format!("{:?}", output.shapes);
        output.drop_without_applying_deltas();
        shapes
    };
    let clients = render_icon(Page::GameClients);
    assert_ne!(clients, render_icon(Page::Launchers));
    assert_ne!(clients, render_icon(Page::Games));
}

#[test]
fn idle_workspace_does_not_schedule_continuous_repaints() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut delay = std::time::Duration::ZERO;
    for frame in 0..8 {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 800.0),
                )),
                time: Some(frame as f64),
                ..Default::default()
            },
            |ui| {
                workspace(ui, Page::Home, |ui, _| {
                    components::dashboard_hero(ui);
                    components::dashboard_shortcuts(ui);
                });
            },
        );
        delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        output.drop_without_applying_deltas();
    }
    assert!(
        delay >= std::time::Duration::from_secs(1),
        "idle repaint delay: {delay:?}"
    );
}

#[test]
fn representative_library_frame_timing() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut covers = super::super::cover_art::CoverArt::default();
    let games: Vec<_> = (0..90).map(|id| format!("Library game {id}")).collect();
    let mut samples = Vec::new();
    for frame in 0..50 {
        let start = std::time::Instant::now();
        let mut cards = 0;
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 800.0),
                )),
                time: Some(frame as f64),
                ..Default::default()
            },
            |ui| {
                workspace(ui, Page::Launchers, |ui, _| {
                    components::page_heading(ui, "Launchers", "Your installed library.");
                    components::card_grid(
                        ui,
                        &games,
                        240.0,
                        300.0,
                        |game| egui::IdSalt::new(game),
                        |ui, game, width| {
                            components::LibraryCard {
                                title: game,
                                game_id: game,
                                cover: None,
                                loading_cover: false,
                                cover_error: None,
                                details_enabled: true,
                            }
                            .show(ui, &mut covers, width, |ui| {
                                ui.horizontal(|ui| {
                                    ui.add(components::primary_button("Play"));
                                    ui.label("Installed");
                                });
                                ui.label("Environment profile");
                                components::profile_picker(
                                    ui,
                                    egui::IdSalt::new("profile"),
                                    &mut None,
                                    &[],
                                    "No profile",
                                );
                                ui.horizontal(|ui| {
                                    let _ = ui.button("Match");
                                    let _ = ui.button("Find manually");
                                });
                            });
                            cards += 1;
                        },
                    );
                });
            },
        );
        let shapes = std::mem::take(&mut output.shapes);
        let primitives = context.tessellate(shapes, output.pixels_per_point);
        output.drop_without_applying_deltas();
        let elapsed = start.elapsed();
        assert_eq!(cards, 90);
        assert!(!primitives.is_empty());
        if frame >= 10 {
            samples.push(elapsed);
        }
    }
    samples.sort();
    eprintln!(
        "90-card UI layout + tessellation: median {:?}, p95 {:?}",
        samples[20], samples[38]
    );
}

use super::*;

#[test]
fn workspace_fits_compact_and_wide_windows_and_dispatches_once() {
    for width in [900.0, 1099.0, 1100.0, 1280.0, 1920.0, 2400.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let logo = super::super::load_logo(&context);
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
                            shell_rect = workspace(ui, page, &logo, |ui, selected| {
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
fn idle_workspace_does_not_schedule_continuous_repaints() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let logo = super::super::load_logo(&context);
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
                workspace(ui, Page::Home, &logo, |ui, _| {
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
    let logo = super::super::load_logo(&context);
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
                workspace(ui, Page::Launchers, &logo, |ui, _| {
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

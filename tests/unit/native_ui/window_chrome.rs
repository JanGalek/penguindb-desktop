use super::*;

fn raw(time: f64, events: Vec<egui::Event>, maximized: bool) -> egui::RawInput {
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(900.0, 600.0),
        )),
        time: Some(time),
        events,
        ..Default::default()
    };
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .maximized = Some(maximized);
    input
}

fn pointer(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

#[test]
fn window_controls_emit_native_commands_and_do_not_drag() {
    for (x, maximized, command) in [
        (804.0, false, egui::ViewportCommand::Minimized(true)),
        (840.0, false, egui::ViewportCommand::Maximized(true)),
        (840.0, true, egui::ViewportCommand::Maximized(false)),
        (876.0, false, egui::ViewportCommand::Close),
    ] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let logo = context.load_texture(
            "chrome-logo",
            egui::ColorImage::filled([1, 1], TEXT),
            egui::TextureOptions::LINEAR,
        );
        let pos = egui::pos2(x, 20.0);
        for (time, events) in [
            (0.0, vec![]),
            (0.05, vec![egui::Event::PointerMoved(pos)]),
            (0.1, pointer(pos, true)),
            (0.2, pointer(pos, false)),
        ] {
            let output = context.run_ui(raw(time, events, maximized), |ui| {
                show(ui, "PenguinDB - Home", &logo)
            });
            let commands = output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .clone();
            if time == 0.05 {
                assert_eq!(
                    output.platform_output.cursor_icon,
                    egui::CursorIcon::PointingHand
                );
                assert!(commands.is_empty());
            }
            output.drop_without_applying_deltas();
            if time == 0.2 {
                assert!(
                    commands.contains(&command),
                    "Expected {command:?}, got {commands:?}"
                );
                assert!(!commands.contains(&egui::ViewportCommand::StartDrag));
            }
        }
    }
}

#[test]
fn edges_request_native_resize_but_maximized_windows_do_not() {
    for (pos, direction, cursor) in [
        (
            egui::pos2(2.0, 2.0),
            egui::ResizeDirection::NorthWest,
            egui::CursorIcon::ResizeNwSe,
        ),
        (
            egui::pos2(898.0, 2.0),
            egui::ResizeDirection::NorthEast,
            egui::CursorIcon::ResizeNeSw,
        ),
        (
            egui::pos2(2.0, 598.0),
            egui::ResizeDirection::SouthWest,
            egui::CursorIcon::ResizeNeSw,
        ),
        (
            egui::pos2(898.0, 598.0),
            egui::ResizeDirection::SouthEast,
            egui::CursorIcon::ResizeNwSe,
        ),
        (
            egui::pos2(450.0, 2.0),
            egui::ResizeDirection::North,
            egui::CursorIcon::ResizeVertical,
        ),
        (
            egui::pos2(450.0, 598.0),
            egui::ResizeDirection::South,
            egui::CursorIcon::ResizeVertical,
        ),
        (
            egui::pos2(2.0, 300.0),
            egui::ResizeDirection::West,
            egui::CursorIcon::ResizeHorizontal,
        ),
        (
            egui::pos2(898.0, 300.0),
            egui::ResizeDirection::East,
            egui::CursorIcon::ResizeHorizontal,
        ),
    ] {
        for maximized in [false, true] {
            let context = egui::Context::default();
            super::super::configure_style(&context);
            let output = context.run_ui(raw(0.0, pointer(pos, true), maximized), |ui| {
                resize_edges(ui.ctx())
            });
            let commands = output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .clone();
            assert_eq!(
                output.platform_output.cursor_icon,
                if maximized {
                    egui::CursorIcon::Default
                } else {
                    cursor
                },
            );
            output.drop_without_applying_deltas();
            assert_eq!(
                commands.contains(&egui::ViewportCommand::BeginResize(direction)),
                !maximized
            );
        }
    }
}

#[test]
fn title_drag_and_double_click_use_native_window_behavior() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let logo = context.load_texture(
        "chrome-logo",
        egui::ColorImage::filled([1, 1], TEXT),
        egui::TextureOptions::LINEAR,
    );
    for (time, events, expected) in [
        (0.0, vec![], None),
        (0.1, pointer(egui::pos2(300.0, 20.0), true), None),
        (
            0.2,
            vec![egui::Event::PointerMoved(egui::pos2(325.0, 20.0))],
            Some(egui::ViewportCommand::StartDrag),
        ),
        (0.3, pointer(egui::pos2(325.0, 20.0), false), None),
        (1.0, pointer(egui::pos2(300.0, 20.0), true), None),
        (1.1, pointer(egui::pos2(300.0, 20.0), false), None),
        (1.2, pointer(egui::pos2(300.0, 20.0), true), None),
        (
            1.3,
            pointer(egui::pos2(300.0, 20.0), false),
            Some(egui::ViewportCommand::Maximized(true)),
        ),
    ] {
        let output = context.run_ui(raw(time, events, false), |ui| {
            show(ui, "PenguinDB - Home", &logo)
        });
        let commands = output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .clone();
        output.drop_without_applying_deltas();
        if let Some(expected) = expected {
            assert!(
                commands.contains(&expected),
                "Expected {expected:?}, got {commands:?}"
            );
        }
    }
}

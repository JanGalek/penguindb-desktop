use super::*;

fn pointer_input(screen: egui::Rect, position: egui::Pos2, pressed: bool) -> egui::RawInput {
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
    }
}

#[test]
fn dialogs_start_centered_and_remain_draggable() {
    for size in [egui::vec2(320.0, 500.0), egui::vec2(1000.0, 700.0)] {
        let context = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::pos2(40.0, 30.0), size);
        let mut rect = egui::Rect::NOTHING;
        let mut render = |input| {
            let output = context.run_ui(input, |_| {
                rect = dialog(&context, "Centered dialog")
                    .collapsible(false)
                    .resizable(false)
                    .default_width(220.0)
                    .show(&context, |ui| {
                        ui.allocate_space(egui::vec2(180.0, 80.0));
                    })
                    .unwrap()
                    .response
                    .rect;
            });
            output.drop_without_applying_deltas();
            rect
        };
        let mut initial = egui::Rect::NOTHING;
        for _ in 0..3 {
            initial = render(egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            });
        }
        assert!(
            initial.center().distance(screen.center()) < 2.0,
            "{initial:?}"
        );
        assert!(screen.contains_rect(initial));
        let start = egui::pos2(initial.center().x, initial.top() + 14.0);
        let delta = egui::vec2(20.0, 35.0);
        render(pointer_input(screen, start, true));
        render(egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerMoved(start + delta)],
            ..Default::default()
        });
        render(pointer_input(screen, start + delta, false));
        let moved = render(egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        });
        assert!(
            moved.center().distance(initial.center() + delta) < 2.0,
            "{moved:?}"
        );
        assert!(screen.contains_rect(moved));
    }
}

#[test]
fn confirmation_actions_respect_disabled_confirm_without_disabling_cancel() {
    fn text_rect(shape: &egui::Shape, text: &str) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Text(label) if label.galley.text() == text => {
                Some(label.galley.rect.translate(label.pos.to_vec2()))
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| text_rect(shape, text)),
            _ => None,
        }
    }
    for (enabled, label) in [(true, "Confirm"), (false, "Confirm"), (false, "Cancel")] {
        let context = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 200.0));
        let mut button = None;
        for _ in 0..3 {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    confirmation_actions(ui, egui::Button::new("Confirm"), enabled);
                },
            );
            button = output
                .shapes
                .iter()
                .find_map(|shape| text_rect(&shape.shape, label));
            output.drop_without_applying_deltas();
        }
        let position = button.expect("Action button must be rendered").center();
        let mut action = None;
        for pressed in [true, false] {
            let output = context.run_ui(pointer_input(screen, position, pressed), |ui| {
                action = confirmation_actions(ui, egui::Button::new("Confirm"), enabled);
            });
            output.drop_without_applying_deltas();
        }
        assert!(matches!(
            (enabled, label, action),
            (true, "Confirm", Some(ConfirmationAction::Confirm))
                | (false, "Confirm", None)
                | (false, "Cancel", Some(ConfirmationAction::Cancel))
        ));
    }
}

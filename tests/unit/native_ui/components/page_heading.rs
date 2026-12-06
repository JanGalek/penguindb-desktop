use super::*;

fn text_rect(shape: &egui::Shape, text: &str) -> Option<egui::Rect> {
    match shape {
        egui::Shape::Text(label) if label.galley.text() == text => {
            Some(label.galley.rect.translate(label.pos.to_vec2()))
        }
        egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| text_rect(shape, text)),
        _ => None,
    }
}

#[test]
fn headers_stack_on_narrow_screens_and_keep_actions_enabled_by_the_caller() {
    let description =
        "Install and manage compatibility tools, libraries and their shared configuration.";
    for width in [280.0, 520.0, 600.0, 1000.0] {
        for enabled in [false, true] {
            let context = egui::Context::default();
            crate::native_ui::configure_style(&context);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0));
            let mut refresh = egui::Rect::NOTHING;
            let mut clicked = false;
            for frame in 0..3 {
                let mut calls = 0;
                let mut header_rect = egui::Rect::NOTHING;
                let mut settings_rect = egui::Rect::NOTHING;
                let events = if frame == 0 {
                    Vec::new()
                } else {
                    vec![
                        egui::Event::PointerMoved(refresh.center()),
                        egui::Event::PointerButton {
                            pos: refresh.center(),
                            button: egui::PointerButton::Primary,
                            pressed: frame == 1,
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
                    |ui| {
                        let header = page_header(ui, "Runners", description, |ui| {
                            calls += 1;
                            let refresh = ui.add_enabled(enabled, egui::Button::new("Refresh"));
                            let settings = ui.button("Shared runner settings");
                            (refresh, settings)
                        });
                        header_rect = header.response.rect;
                        refresh = header.inner.0.rect;
                        settings_rect = header.inner.1.rect;
                        clicked |= header.inner.0.clicked();
                    },
                );
                let description_rect = output
                    .shapes
                    .iter()
                    .find_map(|shape| text_rect(&shape.shape, description));
                let title_rect = output
                    .shapes
                    .iter()
                    .find_map(|shape| text_rect(&shape.shape, "Runners"));
                output.drop_without_applying_deltas();
                assert_eq!(calls, 1, "Actions must never run twice to measure layout");
                assert!(
                    screen.contains_rect(header_rect),
                    "Header overflowed: {header_rect:?}"
                );
                assert!(screen.contains_rect(refresh) && screen.contains_rect(settings_rect));
                let description_rect = description_rect.expect("Description must remain visible");
                if width < 600.0 {
                    assert!(refresh.top() >= description_rect.bottom());
                    assert!(settings_rect.top() >= description_rect.bottom());
                } else {
                    let title_rect = title_rect.expect("Title must remain visible");
                    assert!(title_rect.left() < 1.0, "Heading must remain left aligned");
                    assert!(description_rect.right() <= settings_rect.left());
                }
            }
            assert_eq!(clicked, enabled);
        }
    }
}

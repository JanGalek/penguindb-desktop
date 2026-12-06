use super::*;

#[test]
fn dashboard_reflows_without_overflow_and_shortcuts_click_outside_the_title() {
    for width in [360.0, 780.0, 1020.0, 1600.0] {
        let context = egui::Context::default();
        super::super::super::configure_style(&context);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 1200.0));
        let mut bounds = Vec::new();
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                dashboard_hero(ui);
                bounds.push(("hero", ui.min_rect()));
                ui.add_space(18.0);
                dashboard_metrics(
                    ui,
                    &[
                        ("12", "launchers detected"),
                        ("999", "installed · of 1200"),
                        ("8", "environment profiles"),
                        ("1000000", "games in PenguinDB"),
                    ],
                );
                bounds.push(("metrics", ui.min_rect()));
                ui.add_space(18.0);
                assert_eq!(dashboard_shortcuts(ui), None);
                bounds.push(("shortcuts", ui.min_rect()));
            },
        );
        output.drop_without_applying_deltas();
        for (section, rect) in bounds {
            assert!(
                rect.right() <= screen.right() + 0.1,
                "{section}, {width}: {rect:?}"
            );
        }
    }

    let context = egui::Context::default();
    super::super::super::configure_style(&context);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 1000.0));
    let mut first_card = egui::Rect::NOTHING;
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            dashboard_shortcuts(ui);
        },
    );
    for shape in &output.shapes {
        if let egui::Shape::Rect(rect) = &shape.shape {
            if rect.rect.width() >= 230.0 {
                first_card = rect.rect;
                break;
            }
        }
    }
    output.drop_without_applying_deltas();
    assert!(first_card.is_positive());
    let position = first_card.right_bottom() - egui::vec2(12.0, 12.0);
    let mut destinations = Vec::new();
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
                if let Some(page) = dashboard_shortcuts(ui) {
                    destinations.push(page);
                }
            },
        );
        output.drop_without_applying_deltas();
    }
    assert_eq!(destinations, vec![Page::Launchers]);
}

use super::*;

#[test]
fn profile_panels_keep_vertical_controls_inside_a_horizontal_parent() {
    use super::super::{column_panel, panel};
    let context = egui::Context::default();
    super::super::super::configure_style(&context);
    let mut profile = EnvironmentProfile::default();
    let mut controls = Vec::new();
    let mut panels = Vec::new();
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1020.0, 1000.0),
            )),
            ..Default::default()
        },
        |ui| {
            ui.horizontal_top(|ui| {
                panels.push(
                    column_panel(ui, panel(), 248.0, |ui| {
                        controls.push(ui.label("Profiles").rect);
                        controls.push(ui.button("+ New profile").rect);
                        controls.push(ui.button("Delete profile").rect);
                    })
                    .response
                    .rect,
                );
                panels.push(
                    column_panel(ui, panel(), ui.available_width(), |ui| {
                        ui.label("Profile settings");
                        profile_editor(ui, &mut profile);
                    })
                    .response
                    .rect,
                );
            });
        },
    );
    output.drop_without_applying_deltas();
    assert!(panels[0].width() <= 248.1);
    assert!(panels[1].right() <= 1020.1);
    for pair in controls.windows(2) {
        assert!(pair[1].top() >= pair[0].bottom());
        assert_eq!(pair[1].left(), pair[0].left());
    }
}

#[test]
fn editor_stacks_on_narrow_layouts_and_keeps_profile_values() {
    for width in [360.0, 600.0, 1000.0] {
        let context = egui::Context::default();
        super::super::super::configure_style(&context);
        let mut profile = EnvironmentProfile {
            name: "Gaming".into(),
            arguments: "--fullscreen".into(),
            environment: "MANGOHUD=1".into(),
            wrappers: "gamemoderun".into(),
            ..Default::default()
        };
        let mut bounds = egui::Rect::NOTHING;
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 1000.0),
                )),
                ..Default::default()
            },
            |ui| {
                assert!(!profile_editor(ui, &mut profile));
                bounds = ui.min_rect();
            },
        );
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape {
                    Some((text.galley.text().to_owned(), text.pos))
                } else {
                    None
                }
            })
            .collect();
        output.drop_without_applying_deltas();
        assert!(bounds.right() <= width + 0.1, "{width}: {bounds:?}");
        let name = labels
            .iter()
            .find(|(text, _)| text == "Profile name")
            .unwrap()
            .1;
        let args = labels
            .iter()
            .find(|(text, _)| text == "Extra launch arguments")
            .unwrap()
            .1;
        if width < 620.0 {
            assert_eq!(name.x, args.x);
            assert!(args.y > name.y);
        } else {
            assert!(args.x > name.x);
            assert_eq!(name.y, args.y);
        }
        assert_eq!(profile.name, "Gaming");
        assert_eq!(profile.arguments, "--fullscreen");
        assert_eq!(profile.environment, "MANGOHUD=1");
        assert_eq!(profile.wrappers, "gamemoderun");
    }
}

#[test]
fn editing_a_field_reports_changes_without_mutating_other_settings() {
    let context = egui::Context::default();
    super::super::super::configure_style(&context);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 1000.0));
    let mut profile = EnvironmentProfile {
        name: "Gaming".into(),
        arguments: "--fullscreen".into(),
        environment: "MANGOHUD=1".into(),
        wrappers: "gamemoderun".into(),
        ..Default::default()
    };
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            profile_editor(ui, &mut profile);
        },
    );
    let position = output.shapes.iter().find_map(|shape| {
        if let egui::Shape::Text(text) = &shape.shape {
            if text.galley.text() == "Gaming" {
                return Some(text.galley.rect.translate(text.pos.to_vec2()).center());
            }
        }
        None
    });
    output.drop_without_applying_deltas();
    let position = position.expect("profile name text");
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
                profile_editor(ui, &mut profile);
            },
        );
        output.drop_without_applying_deltas();
    }
    let mut changed = false;
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::Text("NEW".into())],
            ..Default::default()
        },
        |ui| changed = profile_editor(ui, &mut profile),
    );
    output.drop_without_applying_deltas();
    assert!(changed);
    assert!(profile.name.contains("NEW"));
    assert_eq!(profile.arguments, "--fullscreen");
    assert_eq!(profile.environment, "MANGOHUD=1");
    assert_eq!(profile.wrappers, "gamemoderun");
}

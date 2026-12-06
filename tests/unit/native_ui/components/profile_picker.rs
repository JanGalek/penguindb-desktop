use super::*;

#[test]
fn long_names_stay_bounded_and_unknown_assignments_are_not_silently_cleared() {
    let profiles = vec![EnvironmentProfile {
        id: "known".into(),
        name: "A very long environment profile name that cannot fit inside a narrow game card"
            .into(),
        ..Default::default()
    }];
    for width in [180.0, 270.0] {
        for selected in ["known", "missing"] {
            let context = egui::Context::default();
            crate::native_ui::configure_style(&context);
            let mut value = Some(selected.to_string());
            let mut response = None;
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 400.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    response = Some(profile_picker(
                        ui,
                        egui::IdSalt::new("profile"),
                        &mut value,
                        &profiles,
                        "No profile",
                    ));
                },
            );
            output.drop_without_applying_deltas();
            let response = response.unwrap();
            assert!(response.rect.right() <= width + 0.1);
            assert!(!response.changed());
            assert_eq!(value.as_deref(), Some(selected));
        }
    }
}

#[test]
fn repeated_game_cards_open_only_their_own_picker_and_can_assign_and_clear() {
    let context = egui::Context::default();
    crate::native_ui::configure_style(&context);
    let profiles = vec![EnvironmentProfile {
        id: "chosen".into(),
        name: "Test profile".into(),
        ..Default::default()
    }];
    let mut selected = vec![None, None];
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(720.0, 600.0));
    let mut draw = |events: Vec<egui::Event>| {
        let mut buttons = Vec::new();
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                buttons.clear();
                crate::native_ui::components::card_grid(
                    ui,
                    &[1, 1],
                    240.0,
                    300.0,
                    |item| egui::IdSalt::new(item),
                    |ui, _, width| {
                        ui.set_width(width);
                        let index = buttons.len();
                        buttons.push(profile_picker(
                            ui,
                            egui::IdSalt::new("profile"),
                            &mut selected[index],
                            &profiles,
                            "No profile",
                        ));
                    },
                );
            },
        );
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(label) => Some((
                    label.galley.text().to_string(),
                    label.galley.rect.translate(label.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        (buttons, labels, selected.clone())
    };
    let (buttons, _, _) = draw(vec![]);
    assert_ne!(buttons[0].id, buttons[1].id);
    let click = |pos, pressed| {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    };
    let position = buttons[0].rect.center();
    draw(click(position, true));
    draw(click(position, false));
    assert!(egui::ComboBox::is_open(&context, buttons[0].id));
    assert!(!egui::ComboBox::is_open(&context, buttons[1].id));
    let (_, labels, _) = draw(vec![]);
    let option = labels
        .iter()
        .rev()
        .find(|(text, _)| text == "Test profile")
        .expect("The popup must show the profile")
        .1
        .center();
    draw(click(option, true));
    let (_, _, values) = draw(click(option, false));
    assert_eq!(values, vec![Some("chosen".into()), None]);
    draw(click(position, true));
    draw(click(position, false));
    let (_, labels, _) = draw(vec![]);
    let option = labels
        .iter()
        .rev()
        .find(|(text, _)| text == "No profile")
        .expect("The popup must allow clearing the profile")
        .1
        .center();
    draw(click(option, true));
    let (_, _, values) = draw(click(option, false));
    assert_eq!(values, vec![None, None]);
}

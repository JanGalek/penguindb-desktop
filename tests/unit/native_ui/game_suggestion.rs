use super::*;

#[test]
fn pending_submission_cannot_be_replaced_and_failure_and_success_are_visible() {
    let context = egui::Context::default();
    let mut state = State::default();
    state.open(
        "steam".into(),
        "42".into(),
        "First title".into(),
        false,
        check(false, false),
        &context,
    );
    let generation = state.generation;
    state.sending = true;
    state.open(
        "steam".into(),
        "43".into(),
        "Second title".into(),
        false,
        check(false, false),
        &context,
    );
    assert_eq!(state.generation, generation);
    assert_eq!(state.id, "42");
    assert!(state.sending);
    state.finish(Task::Sent(
        generation,
        Err("Server rejected the suggestion".into()),
    ));
    assert!(!state.sending);
    assert!(!state.sent);
    assert_eq!(
        state.error.as_deref(),
        Some("Server rejected the suggestion")
    );
    state.sending = true;
    state.finish(Task::Sent(generation, Ok(())));
    assert!(state.sent);
    assert!(!state.sending);
    assert!(state.error.is_none());
}

#[test]
fn suggestion_dialog_stays_inside_compact_viewports_and_linking_returns_the_target() {
    fn link_rect(shape: &egui::Shape) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Text(text) if text.galley.text() == "Link this game" => {
                Some(text.galley.rect.translate(text.pos.to_vec2()))
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(link_rect),
            _ => None,
        }
    }
    for size in [egui::vec2(900.0, 600.0), egui::vec2(540.0, 500.0)] {
        let context = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        let mut state = State::default();
        state.open(
            "custom:fixture".into(),
            "42".into(),
            "New title".into(),
            false,
            check(false, true),
            &context,
        );
        let mut button = None;
        for _ in 0..3 {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |_| {
                    state.render(&context);
                },
            );
            button = output
                .shapes
                .iter()
                .find_map(|shape| link_rect(&shape.shape));
            output.drop_without_applying_deltas();
        }
        let pos = button
            .expect("Candidate link action must be rendered")
            .center();
        let rect = context.memory(|memory| {
            let layer = memory
                .layer_id_at(pos)
                .expect("Candidate must be in a visible window");
            memory
                .area_rect(layer.id)
                .expect("Candidate must be in the suggestion window")
        });
        assert!(screen.contains_rect(rect), "{rect:?} exceeds {screen:?}");
        let mut action = None;
        for pressed in [true, false] {
            context
                .run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events: vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ],
                        ..Default::default()
                    },
                    |_| {
                        action = state.render(&context);
                    },
                )
                .drop_without_applying_deltas();
        }
        match action.expect("Click must link the selected candidate") {
            Action::Link(launcher, id, game) => {
                assert_eq!(launcher, "custom:fixture");
                assert_eq!(id, "42");
                assert_eq!(game.slug, "existing");
            }
            Action::Settings => panic!("Unexpected settings navigation"),
        }
        assert!(!state.open);
    }
}

fn check(exact: bool, similar: bool) -> TitleCheck {
    serde_json::from_value(serde_json::json!({
        "games": if exact || similar {
            serde_json::json!([{"slug":"existing","title":"Existing title","exact":exact}])
        } else { serde_json::json!([]) },
        "canSuggest": !exact, "requiresConfirmation": !exact && similar,
    }))
    .unwrap()
}

#[test]
fn submission_requires_current_title_check_and_confirmation_but_never_overrides_exact_matches() {
    let mut draft = Draft {
        title: "New title".into(),
        ..Default::default()
    };
    assert!(draft.body(None).is_err());
    assert!(draft
        .body(Some(&("Old title".into(), check(false, false))))
        .is_err());
    let similar = ("New title".into(), check(false, true));
    assert!(draft.body(Some(&similar)).is_err());
    draft.force = true;
    assert_eq!(draft.body(Some(&similar)).unwrap()["force"], true);
    assert!(draft
        .body(Some(&("New title".into(), check(true, false))))
        .is_err());
    assert_eq!(
        draft
            .body(Some(&("New title".into(), check(false, false))))
            .unwrap()["force"],
        false
    );
}

#[test]
fn editing_title_clears_previous_approval_and_stale_results_do_not_replace_a_new_form() {
    let context = egui::Context::default();
    let mut state = State::default();
    state.open(
        "steam".into(),
        "42".into(),
        "New title".into(),
        false,
        check(false, false),
        &context,
    );
    let old_generation = state.generation;
    state.draft.force = true;
    state.title_changed();
    assert!(state.checked.is_none());
    assert!(!state.draft.force);
    state.open(
        "lutris".into(),
        "43".into(),
        "Another title".into(),
        false,
        check(false, false),
        &context,
    );
    state.finish(Task::Checked(
        old_generation,
        "New title".into(),
        Ok(check(true, false)),
    ));
    state.finish(Task::Sent(old_generation, Ok(())));
    assert_eq!(state.checked.as_ref().unwrap().0, "Another title");
    assert!(!state.sent);
}

#[test]
fn steam_link_is_prefilled_only_for_real_steam_app_ids() {
    assert_eq!(
        steam_url("steam", "42", false),
        "https://store.steampowered.com/app/42"
    );
    for (launcher, id, nonsteam) in [
        ("steam", "42", true),
        ("steam", "shortcut-42", false),
        ("lutris", "42", false),
        ("steam", "", false),
    ] {
        assert!(steam_url(launcher, id, nonsteam).is_empty());
    }
}

#[test]
fn request_body_keeps_validation_limits_and_trims_optional_fields() {
    let checked = ("New title".into(), check(false, false));
    let mut draft = Draft {
        title: " New title ".into(),
        url: " https://example.test/game ".into(),
        notes: " Note ".into(),
        ..Default::default()
    };
    let body = draft.body(Some(&checked)).unwrap();
    assert_eq!(body["notes"], "Note");
    assert_eq!(body["url"], "https://example.test/game");
    draft.notes = "x".repeat(1001);
    assert!(draft.body(Some(&checked)).is_err());
}

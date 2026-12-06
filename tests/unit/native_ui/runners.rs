use super::*;

#[test]
fn runner_welcome_is_compact_without_shrinking_the_migration_workspace() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 800.0));
    let mut state = State::default();
    state.migration.open = true;
    for welcome in [true, false] {
        state.migration.welcome = welcome;
        let mut bounds = egui::Rect::NOTHING;
        for frame in 0..3 {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(if welcome {
                        frame as f64
                    } else {
                        3.0 + frame as f64
                    }),
                    ..Default::default()
                },
                |_| migration_dialog(&mut state, &context),
            );
            output.drop_without_applying_deltas();
            let layers = context.memory(|memory| memory.areas().visible_layer_ids());
            bounds = layers
                .into_iter()
                .filter(|layer| layer.order == egui::Order::Middle)
                .filter_map(|layer| egui::AreaState::load(&context, layer.id))
                .map(|area| area.rect())
                .filter(|rect| rect.width() >= 500.0)
                .max_by(|a, b| a.area().total_cmp(&b.area()))
                .unwrap_or(egui::Rect::NOTHING);
        }
        assert!(bounds.is_positive());
        assert!(bounds.center().distance(screen.center()) < 2.0);
        if welcome {
            assert!(
                bounds.height() < 360.0,
                "welcome should not contain a large empty workspace: {bounds:?}"
            );
        } else {
            assert!(
                bounds.height() >= 600.0,
                "the migration workspace must not inherit welcome sizing: {bounds:?}"
            );
        }
    }
}

#[test]
fn latest_results_use_a_dismissible_dialog_instead_of_inline_notices() {
    fn text_rect(shape: &egui::Shape, text: &str) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Text(label) if label.galley.text() == text => {
                Some(label.galley.rect.translate(label.pos.to_vec2()))
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| text_rect(shape, text)),
            _ => None,
        }
    }
    let backup = format!("/shared/{}/backup", "runner-folder/".repeat(20));
    let warning = "Flatpak: Latest requires read access to the shared folder.";
    for (width, success) in [(320.0, true), (800.0, true), (320.0, false)] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut state = State::default();
        state.busy = true;
        let result = if success {
            Ok(crate::runners::LatestUpdate {
                version: "GE-Proton11-17".into(),
                changed: true,
                backup: Some(backup.clone()),
                warnings: vec![warning.into()],
            })
        } else {
            Err("Cannot update Latest: original runner retained.".into())
        };
        state.tx.send(Task::Latest(result)).unwrap();
        assert_eq!(state.poll(), success);
        assert!(!state.busy);
        assert!(state.notice.is_none());
        let expected = state
            .latest_result
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap_or_else(|error| error)
            .clone();
        if success {
            assert!(expected.contains(&backup) && expected.contains(warning));
        }
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0));
        let mut close = None;
        let mut message = None;
        for _ in 0..3 {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |_| latest_result_dialog(&mut state, &context),
            );
            message = output
                .shapes
                .iter()
                .find_map(|shape| text_rect(&shape.shape, &expected));
            close = output
                .shapes
                .iter()
                .find_map(|shape| text_rect(&shape.shape, "Close"));
            output.drop_without_applying_deltas();
        }
        assert!(
            message.expect("Result details must be rendered").width() <= width,
            "Result text must wrap inside the viewport"
        );
        let position = close.expect("Result dialog must offer Close").center();
        assert!(screen.contains(position));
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
                |_| latest_result_dialog(&mut state, &context),
            );
            output.drop_without_applying_deltas();
        }
        assert!(state.latest_result.is_none());
        assert!(state.notice.is_none());
    }
}

#[test]
fn cancelling_latest_update_does_not_start_an_operation_or_change_selection() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut state = State::default();
    state.latest_confirmation = Some("/original/folder".into());
    state.selected_target = "/another/folder".into();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    fn cancel_rect(shape: &egui::Shape) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Text(label) if label.galley.text() == "Cancel" => {
                Some(label.galley.rect.translate(label.pos.to_vec2()))
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(cancel_rect),
            _ => None,
        }
    }
    let mut cancel = None;
    for _ in 0..3 {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |_| latest_dialog(&mut state, &context),
        );
        cancel = output
            .shapes
            .iter()
            .find_map(|shape| cancel_rect(&shape.shape))
            .map(|rect| rect.center());
        output.drop_without_applying_deltas();
    }
    let position = cancel.expect("Latest confirmation must have a Cancel button");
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
            |_| latest_dialog(&mut state, &context),
        );
        output.drop_without_applying_deltas();
    }
    assert!(state.latest_confirmation.is_none());
    assert!(!state.busy);
    assert_eq!(state.selected_target, "/another/folder");
    assert!(matches!(
        state.rx.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    ));
}

#[test]
fn alias_only_release_shows_usage_without_treating_it_as_a_standalone_install() {
    let alias = crate::runners::Runner {
        name: "Proton-GE Latest".into(),
        path: "/shared/Proton-GE Latest".into(),
        size: 0,
        shared_link: false,
    };
    let dir = RunnerDir {
        launcher: "shared",
        label: "Shared Proton",
        path: "/shared".into(),
        flatpak: false,
        installable: true,
        kind: "proton",
        runners: vec![alias.clone()],
    };
    let releases: Vec<_> = ["GE-Proton11-17", "GE-Proton11-12"]
        .into_iter()
        .map(|tag| Release {
            tag: tag.into(),
            url: "https://example.invalid/runner.tar.gz".into(),
            size: 500_000_000,
            published: "2026-11-16".into(),
            notes: None,
        })
        .collect();
    for (width, extra_alias) in [
        (320.0, false),
        (320.0, true),
        (1200.0, false),
        (1200.0, true),
    ] {
        for installed_only in [false, true] {
            let mut dir = dir.clone();
            if extra_alias {
                dir.runners.push(crate::runners::Runner {
                    name: "Another Latest".into(),
                    path: "/shared/Another Latest".into(),
                    ..alias.clone()
                });
            }
            let context = egui::Context::default();
            super::super::configure_style(&context);
            let mut state = State::default();
            state.selected_target = dir.path.clone();
            state.installed_only = installed_only;
            state.usage = Some(Ok(UsageResult {
                runners: dir
                    .runners
                    .iter()
                    .enumerate()
                    .map(|(index, runner)| crate::runner_usage::RunnerCount {
                        path: runner.path.clone(),
                        games: if index == 0 { 49 } else { 7 },
                        bottles: 0,
                        alias_games: 0,
                        alias_for: None,
                        alias_version: Some("GE-Proton11-12".into()),
                        steam_default: index == 0,
                    })
                    .collect(),
                warnings: Vec::new(),
                steam_default: None,
            }));
            state
                .releases
                .insert(state.source.clone(), Ok(releases.clone()));
            let mut other_dir = dir.clone();
            for runner in &mut other_dir.runners {
                runner.path = format!("/other/{}", runner.name);
            }
            assert!(release_aliases(&state.usage, &releases[1], &other_dir).is_empty());
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width + 16.0, 800.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        let available = ui.available_width();
                        release_list(&mut state, ui, Some(std::slice::from_ref(&dir)), &context);
                        assert!(ui.min_rect().width() <= available + 1.0);
                    });
                },
            );
            fn labels(shape: &egui::Shape, result: &mut Vec<String>) {
                match shape {
                    egui::Shape::Text(label) => result.push(label.galley.text().to_owned()),
                    egui::Shape::Vec(shapes) => {
                        for shape in shapes {
                            labels(shape, result);
                        }
                    }
                    _ => {}
                }
            }
            let mut text = Vec::new();
            for shape in &output.shapes {
                labels(&shape.shape, &mut text);
            }
            output.drop_without_applying_deltas();
            assert!(text.iter().any(|label| label == "GE-Proton11-12"));
            assert_eq!(
                text.iter().any(|label| label == "GE-Proton11-17"),
                !installed_only
            );
            assert!(text
                .iter()
                .any(|label| label.contains("Alias: Proton-GE Latest")));
            assert!(text.iter().any(|label| label == "Steam default"));
            assert!(text
                .iter()
                .any(|label| label.starts_with("49 detected games")));
            assert_eq!(
                text.iter()
                    .any(|label| label.starts_with("7 detected games")),
                extra_alias
            );
            assert_eq!(
                text.iter()
                    .filter(|label| *label == "Install separate copy")
                    .count(),
                1
            );
            assert!(!text
                .iter()
                .any(|label| matches!(label.as_str(), "Verify" | "Reinstall" | "Uninstall")));
        }
    }
}

#[test]
fn migration_dialog_stays_inside_viewport_with_long_results() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut state = State::default();
    state.migration.open = true;
    state.migration.welcome = false;
    state.migration.result = Some(crate::runner_migration::MigrationResult {
        copied: 2,
        linked: 4,
        errors: (0..60)
            .map(|index| format!("Migration error {index}"))
            .collect(),
        warnings: (0..60)
            .map(|index| format!("Backup warning {index}"))
            .collect(),
    });
    for size in [egui::vec2(1200.0, 1000.0), egui::vec2(800.0, 600.0)] {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        for _ in 0..4 {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |_| migration_dialog(&mut state, &context),
            );
            output.drop_without_applying_deltas();
        }
        let dialog = context
            .memory(|memory| memory.area_rect(egui::Id::unique(Some("Shared runners"))))
            .unwrap();
        assert!(
            screen.contains_rect(dialog),
            "dialog exceeds viewport: {dialog:?} in {screen:?}"
        );
        let title = egui::pos2(dialog.center().x, dialog.top() + 16.0);
        let outside = egui::pos2(title.x, -400.0);
        for (position, pressed) in [(title, true), (outside, true), (outside, false)] {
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
                |_| migration_dialog(&mut state, &context),
            );
            output.drop_without_applying_deltas();
        }
        let dialog = context
            .memory(|memory| memory.area_rect(egui::Id::unique(Some("Shared runners"))))
            .unwrap();
        assert!(
            dialog.top() >= screen.top(),
            "dialog title escaped above viewport: {dialog:?}"
        );
    }
}

#[test]
fn migration_dialog_has_independent_scroll_areas_during_migration() {
    let context = egui::Context::default();
    context.options_mut(|options| options.warn_on_id_clash = true);
    let mut state = State::default();
    state.migration.open = true;
    state.migration.welcome = false;
    state.migration.busy = true;
    state.migration.plan = Some(crate::runner_migration::MigrationPlan {
        groups: (0..12)
            .map(|index| crate::runner_migration::Group {
                kind: "proton".into(),
                name: format!("Runner {index}"),
                shared_exists: false,
                shared_blocked: false,
                candidates: Vec::new(),
            })
            .collect(),
        warnings: (0..30).map(|index| format!("Warning {index}")).collect(),
    });
    state.migration.log = (0..30).map(|index| format!("Log line {index}")).collect();
    let mut text = Vec::new();
    fn collect(shape: &egui::Shape, text: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(label) => text.push((
                label.galley.text().to_owned(),
                label.galley.rect.translate(label.pos.to_vec2()),
            )),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, text);
                }
            }
            _ => {}
        }
    }
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 800.0),
            )),
            ..Default::default()
        };
        let output = context.run_ui(input, |_| migration_dialog(&mut state, &context));
        for shape in &output.shapes {
            collect(&shape.shape, &mut text);
        }
        output.drop_without_applying_deltas();
    }
    assert!(text
        .iter()
        .any(|(label, _)| label.contains("Migrating runners")));
    assert!(text
        .iter()
        .any(|(label, _)| label.contains("Runner scan warnings · 30")));
    assert!(text.iter().any(|(label, _)| label.contains("Log line")));
    assert!(!text.iter().any(|(label, _)| label.contains("Warning 0")));
    let warning_pos = text
        .iter()
        .rev()
        .find(|(label, _)| label.contains("Runner scan warnings · 30"))
        .unwrap()
        .1
        .center();
    text.clear();
    for pressed in [true, false] {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 800.0),
            )),
            events: vec![
                egui::Event::PointerMoved(warning_pos),
                egui::Event::PointerButton {
                    pos: warning_pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let output = context.run_ui(input, |_| migration_dialog(&mut state, &context));
        for shape in &output.shapes {
            collect(&shape.shape, &mut text);
        }
        output.drop_without_applying_deltas();
    }
    assert!(text.iter().any(|(label, _)| label.contains("Warning 0")));
    assert!(
        !text.iter().any(|(label, _)| label.contains("First use of")
            || label.contains("Second use of")
            || label.contains("ID clashes")),
        "migration dialog must not reuse scroll area or scrollbar IDs: {text:?}"
    );
}

#[test]
fn runner_sharing_preferences_default_to_undecided_and_persist_choices() {
    let directory =
        crate::runner_migration::unique_dir(&std::env::temp_dir(), "runner-sharing-test").unwrap();
    let path = directory.join("runner-sharing.json");

    assert_eq!(
        load_sharing_preferences_at(&path).unwrap(),
        SharingPreferences::default()
    );
    let preferences = SharingPreferences {
        decided: true,
        enabled: true,
    };
    save_sharing_preferences_at(&path, preferences).unwrap();
    assert_eq!(load_sharing_preferences_at(&path).unwrap(), preferences);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn invalid_runner_sharing_preferences_are_reported() {
    let directory =
        crate::runner_migration::unique_dir(&std::env::temp_dir(), "runner-sharing-invalid")
            .unwrap();
    let path = directory.join("runner-sharing.json");
    fs::write(&path, "{").unwrap();

    assert!(load_sharing_preferences_at(&path).is_err());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn matches_only_unambiguous_installed_release_names() {
    let releases = vec![
        Release {
            tag: "GE-Proton10-10".into(),
            url: String::new(),
            size: 0,
            published: String::new(),
            notes: None,
        },
        Release {
            tag: "GE-Proton10".into(),
            url: String::new(),
            size: 0,
            published: String::new(),
            notes: None,
        },
    ];

    assert_eq!(
        matching_release(&releases, "GE-Proton10-10").map(|release| release.tag.as_str()),
        Some("GE-Proton10-10")
    );
    assert!(matching_release(&releases, "GE-Proton10-10-custom").is_none());
    assert!(!is_installed_name("GE-Proton10-10-custom", "10-1"));
}

#[test]
fn release_rows_match_only_unambiguous_versions_in_selected_folder() {
    let releases = vec![
        Release {
            tag: "GE-Proton10-10".into(),
            url: String::new(),
            size: 0,
            published: String::new(),
            notes: None,
        },
        Release {
            tag: "GE-Proton10".into(),
            url: String::new(),
            size: 0,
            published: String::new(),
            notes: None,
        },
    ];
    let dir = RunnerDir {
        launcher: "steam",
        label: "Steam",
        path: "/steam".into(),
        flatpak: false,
        installable: true,
        kind: "proton",
        runners: ["GE-Proton10-10", "GE-Proton10-10-custom", "unrelated"]
            .iter()
            .map(|name| crate::runners::Runner {
                name: (*name).into(),
                path: format!("/steam/{name}"),
                size: 0,
                shared_link: false,
            })
            .collect(),
    };
    let installed = release_runners(&releases, &releases[0], &dir);
    assert_eq!(installed.len(), 1);
    assert_eq!(installed[0].name, "GE-Proton10-10");
    assert!(release_runners(&releases, &releases[1], &dir).is_empty());
}

#[test]
fn release_rows_fit_wide_and_narrow_panels() {
    let release = Release {
        tag: "GE-Proton11-17".into(),
        url: String::new(),
        size: 540 * (1 << 20),
        published: "2026-12-06".into(),
        notes: Some("Release notes".into()),
    };
    let dir = RunnerDir {
        launcher: "steam",
        label: "Steam",
        path: "/steam".into(),
        flatpak: false,
        installable: true,
        kind: "proton",
        runners: vec![crate::runners::Runner {
            name: "GE-Proton11-17".into(),
            path: "/steam/GE-Proton11-17".into(),
            size: 0,
            shared_link: false,
        }],
    };
    for (width, height) in [
        (320.0, 800.0),
        (800.0, 800.0),
        (900.0, 2000.0),
        (1200.0, 800.0),
    ] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut state = State::default();
        state.selected_target = dir.path.clone();
        state.usage = Some(Ok(UsageResult {
            runners: vec![crate::runner_usage::RunnerCount {
                path: dir.runners[0].path.clone(),
                games: 12,
                bottles: 2,
                alias_games: 0,
                alias_for: Some("a-very-long-runner-alias-name".into()),
                alias_version: None,
                steam_default: true,
            }],
            warnings: Vec::new(),
            steam_default: Some(crate::runner_usage::SteamDefault {
                name: "Proton-GE Latest".into(),
                version: Some("GE-Proton11-17".into()),
            }),
        }));
        state
            .releases
            .insert(state.source.clone(), Ok(vec![release.clone()]));
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width + 16.0, height),
            )),
            ..Default::default()
        };
        let output = context.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let available = ui.available_width();
                let default = state
                    .usage
                    .as_ref()
                    .unwrap()
                    .as_ref()
                    .unwrap()
                    .steam_default
                    .as_ref()
                    .unwrap();
                components::steam_default_summary(ui, default);
                release_list(&mut state, ui, Some(std::slice::from_ref(&dir)), &context);
                assert!(
                    ui.min_rect().width() <= available + 1.0,
                    "release list overflowed at width {width}: {} > {available}",
                    ui.min_rect().width()
                );
            });
        });
        let mut labels = Vec::new();
        let mut latest_cards = Vec::new();
        fn collect_shapes(
            shape: &egui::Shape,
            labels: &mut Vec<(String, egui::Rect)>,
            latest_cards: &mut Vec<egui::Rect>,
        ) {
            match shape {
                egui::Shape::Text(text) => {
                    labels.push((
                        text.galley.text().to_owned(),
                        text.galley.rect.translate(text.pos.to_vec2()),
                    ));
                }
                egui::Shape::Rect(rect) if rect.fill == super::super::ACCENT_SURFACE => {
                    latest_cards.push(rect.rect);
                }
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        collect_shapes(shape, labels, latest_cards);
                    }
                }
                _ => {}
            }
        }
        for shape in &output.shapes {
            collect_shapes(&shape.shape, &mut labels, &mut latest_cards);
        }
        output.drop_without_applying_deltas();
        assert_eq!(latest_cards.len(), 1);
        assert!(labels.iter().any(|(text, _)| text == "Newest release"));
        assert!(labels
            .iter()
            .any(|(text, _)| text == "Steam default: Proton-GE Latest · GE-Proton11-17"));
        let marker = labels
            .iter()
            .find(|(text, _)| text == "Steam default")
            .expect("default runner and its count must be visible");
        let count = labels
            .iter()
            .find(|(text, _)| text.starts_with("12 detected games"))
            .expect("game count must be visible below the default marker");
        let usage = marker.1.union(count.1);
        assert!(count.1.top() >= marker.1.bottom());
        assert!(
            usage.height() >= 24.0 && usage.height() <= 36.0,
            "default marker and count must fit two compact lines: {:?}",
            usage
        );
        if width >= 800.0 {
            assert!(
                latest_cards[0].height() <= 120.0,
                "latest release row must remain compact in a {height}-point window: {:?}",
                latest_cards[0]
            );
        }
        for label in ["Changelog", "Verify", "Reinstall", "Uninstall"] {
            let positions: Vec<_> = labels.iter().filter(|(text, _)| text == label).collect();
            assert_eq!(positions.len(), 1, "{label} must be visible once");
            assert!(positions[0].1.left() >= 0.0 && positions[0].1.right() <= width + 16.0);
        }
        if width >= 800.0 {
            let uninstall = labels
                .iter()
                .find(|(text, _)| text == "Uninstall")
                .unwrap()
                .1;
            let changelog = labels
                .iter()
                .find(|(text, _)| text == "Changelog")
                .unwrap()
                .1;
            assert!(
                uninstall.left() > width * 0.8,
                "actions should align right: {uninstall:?}"
            );
            assert!(
                changelog.left() < uninstall.left(),
                "actions should follow reading order"
            );
            let title = labels
                .iter()
                .find(|(text, _)| text == "GE-Proton11-17")
                .unwrap()
                .1;
            assert!(
                title.right() < changelog.left(),
                "release title overlaps actions at width {width}: {title:?} and {changelog:?}"
            );
        }
    }
}

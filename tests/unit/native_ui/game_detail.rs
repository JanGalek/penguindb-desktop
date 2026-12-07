use super::*;

fn detail_fixture() -> GameDetail {
    serde_json::from_value(serde_json::json!({
        "title": "An Adventure with a Long Name and an Unexpected Journey",
        "cover": null, "rating": "gold", "score": 7.4, "reportCount": 12,
        "developers": ["Example Studio"], "publishers": ["Example Publisher"],
        "genres": ["Adventure", "RPG"], "platforms": ["windows", "linux"],
        "summary": "A detailed description of the game and its world.",
        "releaseDate": "2024-01-01", "themes": ["Fantasy"], "modes": ["Single player"],
        "engines": ["Example Engine"], "protonTier": "gold", "protonReports": 24,
        "website": "https://example.test", "url": "https://example.test/game"
    }))
    .unwrap()
}

#[test]
fn direct_clients_are_authoritative_and_work_without_launchers() {
    let mut game = detail_fixture();
    game.clients = Some(vec![ClientRequirement {
        code: "ea_app".into(),
        product_id: Some("verified".into()),
    }]);
    assert_eq!(
        game.client_connections(),
        vec![("ea_app".into(), "ea_app".into(), Some("verified".into()))]
    );
    game.launchers = vec![GameLauncher {
        kind: "steam".into(),
        app_id: "123".into(),
        clients: vec![ClientRequirement {
            code: "old".into(),
            product_id: None,
        }],
    }];
    game.clients = Some(vec![]);
    assert!(game.client_connections().is_empty());
}

#[test]
fn old_cached_clients_are_deduplicated_without_guessing_conflicting_ids() {
    let mut game = detail_fixture();
    game.launchers = ["one", "two"]
        .map(|id| GameLauncher {
            kind: "lutris".into(),
            app_id: id.into(),
            clients: vec![ClientRequirement {
                code: "battle_net".into(),
                product_id: Some(id.into()),
            }],
        })
        .into();
    assert_eq!(
        game.client_connections(),
        vec![("battle_net".into(), "battle_net".into(), None)]
    );
}

fn install_targets_fixture() -> Vec<crate::apply::GameInstallTarget> {
    use crate::apply::GameInstallTarget;
    vec![
        GameInstallTarget::Steam("10".into()),
        GameInstallTarget::Lutris("example-game".into()),
        GameInstallTarget::Heroic {
            id: "EpicGame".into(),
            runner: "legendary".into(),
        },
        GameInstallTarget::Heroic {
            id: "1234".into(),
            runner: "gog".into(),
        },
        GameInstallTarget::Heroic {
            id: "amazon-id".into(),
            runner: "nile".into(),
        },
    ]
}

fn detail_text(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(label) => Some((
                label.galley.text().to_string(),
                label.visual_bounding_rect(),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn requirement_focus_lifts_scales_and_dims_without_reflow_and_returns_to_idle() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut game = detail_fixture();
    game.requirements = Some(serde_json::from_value(serde_json::json!({
        "platforms":{"linux":{"minimum":{"os":"Linux","cpu":"Example CPU","ram":"8 GB","gpu":"Example GPU","storage":"128 GB"}}}
    })).unwrap());
    let mut selection = RequirementSelection::default();
    let mut position = egui::Pos2::ZERO;
    let mut baseline = Vec::new();
    let mut link = egui::Rect::NOTHING;
    for frame in 0..20 {
        let output = context.run_ui(
            egui::RawInput {
                time: Some(frame as f64 * 0.1),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 900.0),
                )),
                events: match frame {
                    3 => vec![egui::Event::PointerMoved(position)],
                    10 => vec![egui::Event::PointerGone],
                    _ => vec![],
                },
                ..Default::default()
            },
            |ui| render_requirements(ui, &game, &mut selection, &mut None, None),
        );
        let texts = detail_text(&output);
        let background = egui::Color32::from_rgb(17, 24, 39);
        let tiles: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.rect.height() > 100.0
                        && (rect.fill == background
                            || rect.fill == background.gamma_multiply(0.45)) =>
                {
                    Some(rect.clone())
                }
                _ => None,
            })
            .collect();
        let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        output.drop_without_applying_deltas();
        if frame == 2 {
            baseline = tiles.iter().map(|tile| tile.rect).collect();
            position = texts
                .iter()
                .find(|(text, _)| text == "CPU")
                .unwrap()
                .1
                .center();
            link = texts
                .iter()
                .find(|(text, _)| text == "Suggest requirements")
                .unwrap()
                .1;
            assert_eq!(baseline.len(), 5);
        }
        if frame == 8 {
            assert_eq!(tiles.len(), 5);
            assert_eq!(
                tiles
                    .iter()
                    .filter(|tile| tile.fill == background.gamma_multiply(0.45))
                    .count(),
                4
            );
            let focused = tiles
                .iter()
                .find(|tile| tile.fill == background)
                .unwrap()
                .rect;
            assert!((focused.width() - baseline[1].width() * 1.03).abs() < 0.1);
            assert!((focused.center().y - baseline[1].center().y + 4.0).abs() < 0.1);
            assert_eq!(
                texts
                    .iter()
                    .find(|(text, _)| text == "Suggest requirements")
                    .unwrap()
                    .1,
                link
            );
        }
        if frame == 19 {
            assert_eq!(
                tiles.iter().map(|tile| tile.rect).collect::<Vec<_>>(),
                baseline
            );
            assert!(tiles.iter().all(|tile| tile.fill == background));
            assert!(
                delay >= std::time::Duration::from_secs(1),
                "Idle repaint: {delay:?}"
            );
        }
    }
}

#[test]
fn related_game_types_stay_inside_their_cards_and_click_the_correct_game_after_wrapping() {
    let kinds = [
        "expansion",
        "mod",
        "dlc",
        "standalone_expansion",
        "remaster",
        "remake",
        "",
        "expanded_game",
        "port",
    ];
    let games: Vec<_> = kinds
        .iter()
        .enumerate()
        .map(|(index, kind)| ExtraGame {
            slug: format!("related-{index}"),
            title: format!("Related game {index}"),
            kind: (*kind).into(),
            rating: None,
            cover: None,
            report_count: 0,
        })
        .collect();
    for width in [320.0, 700.0, 1500.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut covers = super::super::cover_art::CoverArt::default();
        let mut open_game = None;
        let mut position = egui::Pos2::ZERO;
        for frame in 0..5 {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 5000.0),
                    )),
                    events: if frame < 3 {
                        vec![]
                    } else {
                        vec![
                            egui::Event::PointerMoved(position),
                            egui::Event::PointerButton {
                                pos: position,
                                button: egui::PointerButton::Primary,
                                pressed: frame == 3,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ]
                    },
                    ..Default::default()
                },
                |ui| render_related(ui, &games, &mut covers, &mut open_game),
            );
            let labels = detail_text(&output);
            let cards: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect)
                        if rect.fill == super::super::SURFACE && rect.rect.height() > 290.0 =>
                    {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .collect();
            output.drop_without_applying_deltas();
            if frame == 2 {
                assert_eq!(cards.len(), games.len());
                assert!(
                    cards.iter().all(|rect| rect.width() <= 230.1
                        && rect.left() >= 0.0
                        && rect.right() <= width + 1.0),
                    "{cards:?}"
                );
                assert!(
                    cards.last().unwrap().top() > cards[0].top(),
                    "Cards must wrap at {width}"
                );
                for (index, kind) in kinds
                    .iter()
                    .enumerate()
                    .filter(|(_, kind)| !kind.is_empty())
                {
                    let rect = labels.iter().find(|(text, _)| text == kind).unwrap().1;
                    assert!(
                        cards[index].contains_rect(rect),
                        "{kind} escaped its card: {rect:?}, {:?}",
                        cards[index]
                    );
                    let title = labels
                        .iter()
                        .find(|(text, _)| text == &format!("Related game {index}"))
                        .unwrap()
                        .1;
                    assert!(
                        rect.top() > title.bottom(),
                        "{kind} must be below the title"
                    );
                }
                position = labels
                    .iter()
                    .find(|(text, _)| text == "mod")
                    .unwrap()
                    .1
                    .center();
            }
        }
        assert_eq!(open_game.as_deref(), Some("related-1"));
    }
}

#[test]
fn requirements_use_web_style_tiles_and_switch_platforms_and_tiers_without_overflow() {
    let mut game = detail_fixture();
    game.requirements = Some(serde_json::from_value(serde_json::json!({
        "source": "community",
        "platforms": {
            "linux": {
                "minimum": {"os": "Ubuntu 24.04", "cpu": "Example CPU with a very long model name and many supported processor families", "ram": "8 GB", "gpu": "Example GPU", "storage": "128 GB"},
                "recommended": {"os": "Ubuntu 26.04", "ram": "16 GB"}
            },
            "windows": {
                "minimum": {"os": "Windows 10", "ram": "8 GB"},
                "recommended": {"os": "Windows 11", "ram": "32 GB"}
            }
        }
    })).unwrap());
    for width in [320.0, 700.0, 1200.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut selection = RequirementSelection::default();
        for target in ["Recommended", "Windows"] {
            let mut position = egui::Pos2::ZERO;
            for frame in 0..5 {
                let events = if frame < 3 {
                    vec![]
                } else {
                    vec![
                        egui::Event::PointerMoved(position),
                        egui::Event::PointerButton {
                            pos: position,
                            button: egui::PointerButton::Primary,
                            pressed: frame == 3,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]
                };
                let output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 2000.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| render_requirements(ui, &game, &mut selection, &mut None, None),
                );
                let labels = detail_text(&output);
                let tiles: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Rect(rect)
                            if rect.fill == egui::Color32::from_rgb(17, 24, 39)
                                && rect.rect.height() > 100.0 =>
                        {
                            Some(rect.rect)
                        }
                        _ => None,
                    })
                    .collect();
                output.drop_without_applying_deltas();
                if frame == 2 {
                    if target == "Recommended" {
                        assert_eq!(tiles.len(), 5);
                        assert!(
                            tiles
                                .iter()
                                .all(|rect| (rect.height() - tiles[0].height()).abs() <= 1.0),
                            "{tiles:?}"
                        );
                        assert_eq!(selection.platform, "linux");
                        assert!(labels.iter().any(|(text, _)| text == "Ubuntu 24.04"));
                        assert!(labels.iter().any(|(text, _)| text == "CPU"));
                        assert!(labels.iter().any(|(text, _)| text == "\u{f538}"));
                        assert!(!labels.iter().any(|(text, _)| text == "Ubuntu 26.04"));
                    } else {
                        assert!(labels.iter().any(|(text, _)| text == "Ubuntu 26.04"));
                        assert!(!labels.iter().any(|(text, _)| text == "Ubuntu 24.04"));
                    }
                    assert!(labels
                        .iter()
                        .any(|(text, _)| text == "Requirements entered by the community"));
                    position = labels
                        .iter()
                        .find(|(text, _)| text.ends_with(target))
                        .unwrap()
                        .1
                        .center();
                    for (text, rect) in &labels {
                        assert!(
                            rect.left() >= 0.0 && rect.right() <= width + 1.0,
                            "{text}: {rect:?} at {width}"
                        );
                    }
                }
            }
        }
        assert_eq!(selection.platform, "windows");
        assert_eq!(selection.tier, "recommended");
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 2000.0),
                )),
                ..Default::default()
            },
            |ui| render_requirements(ui, &game, &mut selection, &mut None, None),
        );
        let labels = detail_text(&output);
        output.drop_without_applying_deltas();
        assert!(labels.iter().any(|(text, _)| text == "Windows 11"));
        assert!(!labels.iter().any(|(text, _)| text == "Ubuntu 26.04"));
    }
}

#[test]
fn missing_requirements_keep_the_suggestion_action_and_stale_selection_recovers() {
    let context = egui::Context::default();
    let mut game = detail_fixture();
    let mut selection = RequirementSelection {
        platform: "linux".into(),
        tier: "recommended".into(),
    };
    let output = context.run_ui(egui::RawInput::default(), |ui| {
        render_requirements(ui, &game, &mut selection, &mut None, None)
    });
    let labels = detail_text(&output);
    output.drop_without_applying_deltas();
    assert!(labels
        .iter()
        .any(|(text, _)| text == "No system requirements are available yet."));
    assert!(labels
        .iter()
        .any(|(text, _)| text == "Suggest requirements"));
    game.requirements = Some(
        serde_json::from_value(serde_json::json!({
            "platforms": {"mac": {"minimum": {"os": "macOS"}}}
        }))
        .unwrap(),
    );
    let output = context.run_ui(egui::RawInput::default(), |ui| {
        render_requirements(ui, &game, &mut selection, &mut None, None)
    });
    output.drop_without_applying_deltas();
    assert_eq!(selection.platform, "mac");
    assert_eq!(selection.tier, "minimum");
}

#[test]
fn platforms_use_the_web_brand_glyphs_without_replacing_their_labels() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let output = context.run_ui(egui::RawInput::default(), |ui| {
        ui.horizontal_wrapped(|ui| {
            for platform in ["windows", "linux", "mac"] {
                platform_chip(ui, platform);
            }
        });
    });
    let labels = detail_text(&output);
    output.drop_without_applying_deltas();
    for (name, glyph) in [
        ("Windows", "\u{f17a}"),
        ("Linux", "\u{f17c}"),
        ("macOS", "\u{f179}"),
    ] {
        let label = labels
            .iter()
            .find(|(text, _)| text.starts_with(glyph) && text.ends_with(name))
            .unwrap()
            .1;
        assert!(label.width() > 0.0 && label.height() > 0.0);
    }
}

#[test]
fn report_panels_bound_long_metadata_and_separate_readable_notes_from_launch_options() {
    for width in [320.0, 450.0, 1200.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let report = Report {
            rating: "gold".into(),
            launcher: Some("steam".into()),
            runner: Some("GE-Proton with a long descriptive runner version".into()),
            notes: Some("The game works well with these settings.\nThe launcher needs a separate configuration.".into()),
            launch_args: Some("PROTON_ENABLE_NVAPI=1 DXVK_ASYNC=1 %command% --skip-launcher".into()),
            distro: Some("A Linux distribution with a long release name".into()),
            gpu: Some(Value::String("A graphics card with a long model name".into())),
            driver: Some(Value::String("A detailed graphics driver version".into())),
            ..Report::default()
        };
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 1000.0),
                )),
                ..Default::default()
            },
            |ui| {
                super::super::components::column_panel(
                    ui,
                    super::super::components::panel(),
                    ui.available_width(),
                    |ui| report_metadata(ui, &report, egui::IdSalt::new("report")),
                );
            },
        );
        for (label, rect) in detail_text(&output) {
            assert!(
                rect.left() >= 0.0 && rect.right() <= width,
                "{label}: {rect:?}"
            );
        }
        let texts: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape {
                    Some(text)
                } else {
                    None
                }
            })
            .collect();
        let notes = texts
            .iter()
            .find(|text| Some(text.galley.text()) == report.notes.as_deref())
            .unwrap();
        let args = texts
            .iter()
            .find(|text| Some(text.galley.text()) == report.launch_args.as_deref())
            .unwrap();
        assert!(notes.visual_bounding_rect().bottom() < args.visual_bounding_rect().top());
        assert!(notes.galley.rows.len() >= 2);
        for rows in notes.galley.rows.windows(2) {
            assert!(rows[1].pos.y - rows[0].pos.y >= 22.0);
        }
        output.drop_without_applying_deltas();
    }
}

#[test]
fn report_status_matches_web_survey_and_legacy_rules() {
    let mut report = Report {
        rating: "broken".into(),
        ..Report::default()
    };
    assert_eq!(report_status(&report), ReportStatus::Broken);
    report.launch_args = Some("  ".into());
    assert_eq!(report_status(&report), ReportStatus::Broken);
    report.winetricks = Some("dxvk".into());
    assert_eq!(report_status(&report), ReportStatus::TweaksRequired);
    report.survey = Some(ReportSurvey {
        starts: "no".into(),
        tweaks: None,
        impact: None,
        performance: None,
        issues: vec![],
    });
    assert_eq!(report_status(&report), ReportStatus::Broken);
    report.survey.as_mut().unwrap().tweaks = Some("needed".into());
    assert_eq!(report_status(&report), ReportStatus::TweaksRequired);
    let survey = report.survey.as_mut().unwrap();
    survey.starts = "yes".into();
    survey.tweaks = Some("none".into());
    assert_eq!(report_status(&report), ReportStatus::OutOfTheBox);
}

#[test]
fn launch_explanations_expand_per_report_and_handle_old_responses() {
    let reports: Vec<Report> = vec![
        serde_json::from_value(serde_json::json!({
            "rating": "gold", "launchArgs": "MANGOHUD=1 %command% -novid",
            "launchExplanation": [
                {"token": "MANGOHUD=1", "kind": "env", "text": "Enables the overlay."},
                {"token": "%command%", "kind": "placeholder", "text": "Starts the game."},
                {"token": "-novid", "kind": "argument", "text": "Skips intro videos."}
            ]
        }))
        .unwrap(),
        serde_json::from_value(serde_json::json!({
            "rating": "silver", "launchArgs": "gamemoderun %command%"
        }))
        .unwrap(),
    ];
    for width in [320.0, 900.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let time = std::cell::Cell::new(0.0);
        let render = |events: Vec<egui::Event>, filtered: bool| {
            time.set(time.get() + 0.1);
            let output = context.run_ui(
                egui::RawInput {
                    time: Some(time.get()),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 2000.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    for (index, report) in reports.iter().enumerate() {
                        if filtered && index == 0 {
                            continue;
                        }
                        super::super::components::column_panel(
                            ui,
                            super::super::components::panel(),
                            ui.available_width(),
                            |ui| report_metadata(ui, report, egui::IdSalt::new(("game", index))),
                        );
                    }
                },
            );
            let texts = detail_text(&output);
            for (text, rect) in &texts {
                assert!(
                    rect.left() >= 0.0 && rect.right() <= width,
                    "{width}: {text}: {rect:?}"
                );
            }
            output.drop_without_applying_deltas();
            texts
        };
        let mut texts = Vec::new();
        for _ in 0..5 {
            texts = render(vec![], false);
        }
        assert!(!texts.iter().any(|(text, _)| text == "Enables the overlay."));
        let position = texts
            .iter()
            .find(|(text, _)| text == "Explain these options")
            .unwrap()
            .1
            .center();
        for pressed in [true, false] {
            render(
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                false,
            );
        }
        let mut texts = Vec::new();
        for _ in 0..5 {
            texts = render(vec![], false);
        }
        for required in [
            "MANGOHUD=1",
            "Environment variable",
            "Enables the overlay.",
            "Starts the game.",
            "Skips intro videos.",
        ] {
            assert!(
                texts.iter().any(|(text, _)| text == required),
                "Missing {required}"
            );
        }
        let position = texts
            .iter()
            .filter(|(text, _)| text == "Explain these options")
            .nth(1)
            .unwrap()
            .1
            .center();
        for pressed in [true, false] {
            render(
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                false,
            );
        }
        let mut texts = Vec::new();
        for _ in 0..5 {
            texts = render(vec![], true);
        }
        assert!(texts
            .iter()
            .any(|(text, _)| text.contains("Explanation is unavailable")));
        assert!(!texts.iter().any(|(text, _)| text == "Enables the overlay."));
    }
}

#[test]
fn report_system_specs_prefer_detailed_data_and_support_legacy_reports() {
    let report: Report = serde_json::from_value(serde_json::json!({
        "rating": "gold", "distro": "Legacy OS", "gpu": "Legacy GPU", "driver": "Legacy driver",
        "system": {"distro": "", "cpu": "Example CPU", "gpuModel": "New GPU", "ramGb": 32, "displayServer": "wayland"}
    })).unwrap();
    let specs = report_system_specs(&report);
    let values: Vec<_> = specs
        .iter()
        .map(|(label, value, _)| (*label, value.as_str()))
        .collect();
    assert_eq!(
        values,
        vec![
            ("OS", "Legacy OS"),
            ("CPU", "Example CPU"),
            ("GPU", "New GPU"),
            ("Driver", "Legacy driver"),
            ("RAM", "32 GB"),
            ("Session", "Wayland"),
        ]
    );
    let legacy: Report = serde_json::from_value(serde_json::json!({
        "rating": "silver", "distro": "Linux", "gpu": "GPU", "driver": "Driver"
    }))
    .unwrap();
    assert_eq!(report_system_specs(&legacy).len(), 3);
}

#[test]
fn report_cards_and_system_tiles_reflow_without_overflow() {
    let reports: Vec<Report> = (0..2)
        .map(|index| serde_json::from_value(serde_json::json!({
            "rating": if index == 0 { "broken" } else { "gold" },
            "author": {"name": format!("Reporter {index} {}", "Unbroken".repeat(12))},
            "createdAt": "2026-12-06T12:30:00+00:00",
            "notes": "A note before the system information.",
            "launchArgs": "gamemoderun %command%",
            "system": {"distro": "A long Linux distribution name", "kernel": "6.12", "cpu": "Example CPU", "gpuModel": "Example GPU", "ramGb": 32, "desktop": "KDE", "displayServer": "Wayland"}
        })).unwrap())
        .collect();
    for width in [320.0, 800.0, 1500.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let indexed: Vec<_> = reports.iter().enumerate().collect();
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 3000.0),
                )),
                ..Default::default()
            },
            |ui| {
                super::super::components::card_grid(
                    ui,
                    &indexed,
                    REPORT_CARD_MIN_WIDTH,
                    f32::INFINITY,
                    |(index, _)| egui::IdSalt::new(*index),
                    |ui, (index, report), card_width| {
                        super::super::components::column_panel(
                            ui,
                            super::super::components::panel(),
                            card_width,
                            |ui| report_metadata(ui, report, egui::IdSalt::new(*index)),
                        );
                    },
                );
            },
        );
        let texts = detail_text(&output);
        for (text, rect) in &texts {
            assert!(
                rect.left() >= 0.0 && rect.right() <= width,
                "{width}: {text}: {rect:?}"
            );
        }
        let author = |index| {
            texts
                .iter()
                .find(|(text, _)| text.starts_with(&format!("Reporter {index}")))
                .unwrap()
                .1
        };
        if width == 1500.0 {
            assert!(author(1).left() > author(0).right());
        } else {
            assert!(author(1).top() > author(0).bottom());
        }
        for text in [
            "Example CPU",
            "Example GPU",
            "32 GB",
            "Wayland",
            "BROKEN",
            "Tweaks required",
        ] {
            assert!(
                texts.iter().any(|(label, _)| label.contains(text)),
                "Missing {text} at {width}"
            );
        }
        output.drop_without_applying_deltas();
    }
}

#[test]
fn web_style_header_reflows_score_panel_and_keeps_long_titles_and_controls_inside_width() {
    for width in [450.0, 780.0, 1200.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut covers = super::super::cover_art::CoverArt::default();
        let game = detail_fixture();
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 1000.0),
                )),
                ..Default::default()
            },
            |ui| {
                game_header(ui, &game, &mut covers, &install_targets_fixture());
            },
        );
        let labels = detail_text(&output);
        output.drop_without_applying_deltas();
        for (label, rect) in &labels {
            assert!(
                rect.left() >= 0.0 && rect.right() <= width,
                "{label}: {rect:?} at {width}"
            );
        }
        let title = labels
            .iter()
            .find(|(label, _)| label == &game.title)
            .unwrap()
            .1;
        let score = labels
            .iter()
            .find(|(label, _)| label == "Overall score")
            .unwrap()
            .1;
        if width == 1200.0 {
            assert!(score.left() > title.right());
        } else {
            assert!(score.top() > title.bottom());
        }
        assert!(labels.iter().any(|(label, _)| label == "7.4"));
        assert!(labels.iter().any(|(label, _)| label.ends_with("Windows")));
    }
}

#[test]
fn header_actions_remain_independent_and_missing_scores_are_not_fabricated() {
    for (label, expected) in [
        ("Install via Steam", HeaderAction::InstallGame(0)),
        ("Install via Lutris", HeaderAction::InstallGame(1)),
        (
            "Install via Heroic (Epic Games)",
            HeaderAction::InstallGame(2),
        ),
        ("Install via Heroic (GOG)", HeaderAction::InstallGame(3)),
        (
            "Install via Heroic (Amazon Games)",
            HeaderAction::InstallGame(4),
        ),
        ("Add compatibility report", HeaderAction::AddReport),
        ("View reports", HeaderAction::Reports),
        ("Open on PenguinDB", HeaderAction::Web),
        ("Official website", HeaderAction::Website),
    ] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut game = detail_fixture();
        game.score = None;
        game.rating = None;
        game.report_count = 0;
        let mut covers = super::super::cover_art::CoverArt::default();
        let mut pos = egui::Pos2::ZERO;
        let mut action = None;
        for frame in 0..4 {
            let events = if frame < 2 {
                vec![]
            } else {
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 2,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            };
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 1000.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    action = game_header(ui, &game, &mut covers, &install_targets_fixture());
                },
            );
            let labels = detail_text(&output);
            output.drop_without_applying_deltas();
            if frame == 1 {
                pos = labels
                    .iter()
                    .find(|(text, _)| text == label)
                    .unwrap()
                    .1
                    .center();
                assert!(labels.iter().any(|(text, _)| text == "Not rated yet"));
                assert!(!labels.iter().any(|(text, _)| text == "/ 10"));
            }
        }
        assert_eq!(action, Some(expected));
    }
}

#[test]
fn detail_installation_uses_real_uninstalled_steam_ids_from_catalogue_or_library_context() {
    let mut game = detail_fixture();
    assert!(steam_install_target(&game, None, None).is_none());
    let context = ("steam".to_string(), "10".to_string(), false);
    assert_eq!(
        steam_install_target(&game, None, Some(&context)),
        Some("10")
    );
    let installed_context = ("steam".to_string(), "10".to_string(), true);
    assert!(steam_install_target(&game, None, Some(&installed_context)).is_none());
    let shortcut_context = ("steam".to_string(), "2147483649".to_string(), false);
    assert!(steam_install_target(&game, None, Some(&shortcut_context)).is_none());

    game.launchers = vec![GameLauncher {
        kind: "steam".into(),
        app_id: "10".into(),
        clients: Vec::new(),
    }];
    assert_eq!(steam_install_target(&game, None, None), Some("10"));
    assert!(steam_install_target(&game, None, Some(&installed_context)).is_none());
    let mut local = vec![crate::launchers::LauncherInfo {
        kind: "steam".into(),
        name: "Steam".into(),
        root: None,
        flatpak: false,
        error: None,
        games: vec![crate::launchers::LibraryGame::new(
            "10".into(),
            "Installed".into(),
            true,
            None,
        )],
    }];
    assert!(steam_install_target(&game, Some(&local), None).is_none());
    local[0].games[0].installed = false;
    assert_eq!(steam_install_target(&game, Some(&local), None), Some("10"));

    game.launchers[0].kind = "gog".into();
    assert!(steam_install_target(&game, None, None).is_none());
    game.launchers[0].kind = "steam".into();
    for id in ["2147483649", "10?foo=bar", "0"] {
        game.launchers[0].app_id = id.into();
        assert!(steam_install_target(&game, None, None).is_none());
    }
}

#[test]
fn detail_installs_offer_detected_lutris_and_owned_heroic_stores_without_guessing() {
    let mut game = detail_fixture();
    game.launchers = [
        ("steam", "10"),
        ("lutris_standalone", "example-game"),
        ("epic", "EpicGame"),
        ("gog", "1234"),
        ("amazon", "amazon-id"),
    ]
    .into_iter()
    .map(|(kind, id)| GameLauncher {
        kind: kind.into(),
        app_id: id.into(),
        clients: Vec::new(),
    })
    .collect();
    let mut local = vec![
        crate::launchers::LauncherInfo {
            kind: "lutris".into(),
            name: "Lutris".into(),
            root: Some("/fixture/lutris".into()),
            flatpak: false,
            error: None,
            games: vec![crate::launchers::LibraryGame::new(
                "example-game".into(),
                "Game".into(),
                false,
                None,
            )],
        },
        crate::launchers::LauncherInfo {
            kind: "heroic".into(),
            name: "Heroic".into(),
            root: Some("/fixture/heroic".into()),
            flatpak: false,
            error: None,
            games: [
                ("EpicGame", "legendary"),
                ("1234", "gog"),
                ("amazon-id", "nile"),
            ]
            .into_iter()
            .map(|(id, runner)| {
                let mut game =
                    crate::launchers::LibraryGame::new(id.into(), "Owned".into(), false, None);
                game.heroic_runner = Some(runner.into());
                game
            })
            .collect(),
        },
    ];
    assert_eq!(
        game_install_targets(&game, Some(&local), None),
        install_targets_fixture()
    );
    assert_eq!(
        game_install_targets(&game, None, None),
        vec![crate::apply::GameInstallTarget::Steam("10".into())]
    );
    for launcher in &mut local {
        for game in &mut launcher.games {
            game.installed = true;
        }
    }
    assert_eq!(
        game_install_targets(&game, Some(&local), None),
        vec![crate::apply::GameInstallTarget::Steam("10".into())]
    );
    game.launchers.clear();
    local[1].games[0].installed = false;
    let context = ("heroic".into(), "EpicGame".into(), false);
    assert_eq!(
        game_install_targets(&game, Some(&local), Some(&context)),
        vec![install_targets_fixture()[2].clone()]
    );
    let installed_context = ("heroic".into(), "EpicGame".into(), true);
    assert!(game_install_targets(&game, Some(&local), Some(&installed_context)).is_empty());
    game.launchers.push(GameLauncher {
        kind: "gog".into(),
        app_id: "EpicGame".into(),
        clients: Vec::new(),
    });
    assert!(game_install_targets(&game, Some(&local), None).is_empty());
}

#[test]
fn overview_facts_move_beside_description_only_when_there_is_room() {
    for width in [600.0, 1100.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 700.0),
                )),
                ..Default::default()
            },
            |ui| game_overview(ui, &detail_fixture()),
        );
        let labels = detail_text(&output);
        output.drop_without_applying_deltas();
        let about = labels
            .iter()
            .find(|(label, _)| label == "About this game")
            .unwrap()
            .1;
        let facts = labels
            .iter()
            .find(|(label, _)| label == "Game facts")
            .unwrap()
            .1;
        if width == 1100.0 {
            assert!(facts.left() > about.right());
        } else {
            assert!(facts.top() > about.bottom());
        }
        for (label, rect) in labels {
            assert!(rect.right() <= width, "{label}: {rect:?}");
        }
    }
}

#[test]
fn short_detail_sections_use_the_available_width_and_keep_vertical_layout() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(780.0, 600.0),
            )),
            ..Default::default()
        },
        |ui| {
            section(ui, "Game facts", |ui| {
                fact(ui, "Genres", Some("Adventure".into()));
            });
        },
    );
    let panel_rect = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Rect(panel) if panel.fill == super::super::SURFACE => Some(panel.rect),
        _ => None,
    });
    let text: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(label) => Some((label.galley.text().to_string(), label.pos)),
            _ => None,
        })
        .collect();
    output.drop_without_applying_deltas();
    assert!((panel_rect.unwrap().width() - 780.0).abs() < 0.1);
    let heading = text
        .iter()
        .find(|(label, _)| label == "Game facts")
        .unwrap()
        .1;
    let genre = text.iter().find(|(label, _)| label == "Genres:").unwrap().1;
    assert!(genre.y > heading.y + 15.0);
}

#[test]
fn detail_tabs_wrap_and_open_reports_without_triggering_other_actions() {
    for width in [450.0, 1000.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut selected = DetailTab::Overview;
        let mut position = egui::Pos2::ZERO;
        for frame in 0..3 {
            let events = if frame == 0 {
                Vec::new()
            } else {
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 1,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            };
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 600.0),
                    )),
                    events,
                    time: Some(frame as f64 * 0.1),
                    ..Default::default()
                },
                |ui| detail_tabs(ui, &mut selected, 3),
            );
            let tabs: Vec<_> = output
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
            for (_, rect) in &tabs {
                assert!(rect.right() <= width, "{rect:?} at width {width}");
            }
            if frame == 0 {
                position = tabs
                    .iter()
                    .find(|(label, _)| label == "Reports (3)")
                    .unwrap()
                    .1
                    .center();
                let overview = tabs
                    .iter()
                    .find(|(label, _)| label == "Overview")
                    .unwrap()
                    .1;
                let media = tabs
                    .iter()
                    .find(|(label, _)| label == "Related & media")
                    .unwrap()
                    .1;
                assert_eq!(media.top() > overview.top() + 10.0, width == 450.0);
            }
        }
        assert!(selected == DetailTab::Reports);
    }
}

#[test]
fn enriched_details_render_prices_links_metadata_and_public_report_information() {
    let mut game = detail_fixture();
    game.game_status = Some("Released".into());
    game.age_ratings = vec!["PEGI 16".into()];
    game.localizations = vec!["Czech".into(), "English".into()];
    game.multiplayer = Some(Multiplayer {
        features: vec![MultiplayerFeature {
            label: "Online co-op".into(),
        }],
        online: Some(4),
        offline: None,
    });
    let extras: Extras = serde_json::from_value(serde_json::json!({
        "links": [{"title": "Community wiki", "url": "https://example.test/wiki", "description": "Guides and reference"}],
        "commerce": {
            "stores": [{"store": "steam", "label": "Steam", "url": "https://store.steampowered.com/app/123"}],
            "buyLinks": [{"name": "Shop", "url": "https://example.test/shop", "affiliate": true}],
            "prices": [{"store": "steam", "url": null, "formattedPrice": "19.99 EUR", "formattedLowestPrice": "9.99 EUR", "discountPercent": 20}],
            "deals": [{"store": "steam", "url": null, "formattedSalePrice": "14.99 EUR", "formattedOriginalPrice": "24.99 EUR", "affiliate": true}],
            "yuplayOffer": {"name": "Game offer", "url": "https://example.test/offer", "formattedPrice": "12.99 EUR", "checkedAt": 1790000000}
        }
    })).unwrap();
    let report: Report = serde_json::from_value(serde_json::json!({
        "rating": "gold", "launcher": "steam", "author": {"name": "Example reporter"},
        "createdAt": "2026-12-06T12:30:00+00:00", "votes": {"up": 3, "down": 1},
        "survey": {"starts": "yes", "tweaks": "needed", "impact": "minor", "performance": "ok", "issues": ["audio"]},
        "system": {"cpu": "Example CPU", "gpuModel": "Example GPU", "ramGb": 32, "cpuFeatures": "avx2 sse4_2"}
    })).unwrap();
    for width in [450.0, 1200.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut covers = super::super::cover_art::CoverArt::default();
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 2400.0),
                )),
                ..Default::default()
            },
            |ui| {
                game_overview(ui, &game);
                render_supplementary(ui, &game, &extras, &mut covers, &mut None, &mut None);
                report_metadata(ui, &report, egui::IdSalt::new("report"));
            },
        );
        let texts = detail_text(&output);
        assert!(texts.iter().any(|(text, _)| text == "Shop"));
        assert!(texts.iter().all(|(text, _)| !text.contains("affiliate")));
        for required in [
            "PEGI 16",
            "Czech, English",
            "Online co-op",
            "19.99 EUR",
            "9.99 EUR",
            "14.99 EUR",
            "Community wiki",
            "Example reporter",
            "Helpful: 3 · Not helpful: 1",
            "Tweaks needed",
        ] {
            assert!(
                texts.iter().any(|(text, _)| text.contains(required)),
                "Missing {required} at width {width}"
            );
        }
        for (label, rect) in texts {
            assert!(
                rect.left() >= 0.0 && rect.right() <= width,
                "{label}: {rect:?}"
            );
        }
        output.drop_without_applying_deltas();
    }
    assert!(!ReportFilters {
        rating: "silver".into(),
        ..Default::default()
    }
    .matches(&report));
    assert!(ReportFilters {
        rating: "Gold".into(),
        launcher: "steam".into(),
        ..Default::default()
    }
    .matches(&report));
}

#[test]
fn media_cards_show_safe_fallbacks_and_keep_screenshot_actions() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let extras: Extras = serde_json::from_value(serde_json::json!({
        "screenshots": [{"url": "https://untrusted.example/image.jpg", "title": "In-game screenshot"}]
    })).unwrap();
    let mut covers = super::super::cover_art::CoverArt::default();
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(450.0, 600.0),
            )),
            ..Default::default()
        },
        |ui| {
            render_extras(
                ui,
                &extras,
                &mut ExtrasTab::Screenshots,
                &mut None,
                &mut None,
                &mut covers,
                &mut super::super::gallery::State::default(),
            )
        },
    );
    let texts = detail_text(&output);
    assert!(texts
        .iter()
        .any(|(text, _)| text.contains("Preview unavailable")));
    assert!(texts.iter().any(|(text, _)| text == "In-game screenshot"));
    for (label, rect) in texts {
        assert!(rect.right() <= 450.0, "{label}: {rect:?}");
    }
    output.drop_without_applying_deltas();
}

#[test]
fn report_system_sections_have_independent_ids_and_keep_state_when_filtered() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    context.options_mut(|options| options.warn_on_id_clash = true);
    let reports: Vec<Report> = (0..2)
        .map(|index| {
            serde_json::from_value(serde_json::json!({
                "rating": "gold",
                "system": {"cpuFeatures": format!("Report {index} features")}
            }))
            .unwrap()
        })
        .collect();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 900.0));
    let render = |events, filtered: bool| {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                for (index, report) in reports.iter().enumerate() {
                    if filtered && index == 0 {
                        continue;
                    }
                    super::super::components::column_panel(
                        ui,
                        super::super::components::panel(),
                        ui.available_width(),
                        |ui| report_metadata(ui, report, egui::IdSalt::new(("game", index))),
                    );
                    ui.add_space(12.0);
                }
            },
        );
        let texts = detail_text(&output);
        assert!(
            !texts.iter().any(|(text, _)| text.contains("widget ID")),
            "{texts:?}"
        );
        output.drop_without_applying_deltas();
        texts
    };
    let mut texts = Vec::new();
    for _ in 0..3 {
        texts = render(vec![], false);
    }
    let position = texts
        .iter()
        .filter(|(text, _)| text == "System details")
        .nth(1)
        .unwrap()
        .1
        .center();
    for pressed in [true, false] {
        render(
            vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            false,
        );
    }
    for filtered in [false, true] {
        for _ in 0..3 {
            texts = render(vec![], filtered);
        }
        assert!(texts.iter().any(|(text, _)| text == "Report 1 features"));
        assert!(!texts.iter().any(|(text, _)| text == "Report 0 features"));
    }
}

#[test]
fn screenshot_preview_and_title_open_the_selected_image_in_app() {
    for (tab, target, expected) in [
        (
            ExtrasTab::Screenshots,
            "Preview unavailable",
            "https://untrusted.example/two.jpg",
        ),
        (
            ExtrasTab::Screenshots,
            "Second screenshot",
            "https://untrusted.example/two.jpg",
        ),
        (
            ExtrasTab::Videos,
            "Second video",
            "https://youtu.be/abcdefghijk",
        ),
    ] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let extras: Extras = serde_json::from_value(serde_json::json!({
            "screenshots": [
                {"url": "https://untrusted.example/one.jpg", "title": "First screenshot"},
                {"url": "https://untrusted.example/two.jpg", "title": "Second screenshot"}
            ],
            "videos": [
                {"url": "https://youtu.be/zyxwvutsrqp", "title": "First video"},
                {"url": "https://youtu.be/abcdefghijk", "title": "Second video"}
            ]
        }))
        .unwrap();
        let mut covers = super::super::cover_art::CoverArt::default();
        let mut selected = super::super::gallery::State::default();
        let mut error = None;
        let mut position = egui::Pos2::ZERO;
        for frame in 0..5 {
            let events = if frame < 3 {
                vec![]
            } else {
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 3,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            };
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 700.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    render_extras(
                        ui,
                        &extras,
                        &mut tab.clone(),
                        &mut None,
                        &mut error,
                        &mut covers,
                        &mut selected,
                    );
                },
            );
            if frame == 2 {
                let texts = detail_text(&output);
                let mut matches = texts.iter().filter(|(text, _)| text.contains(target));
                let rect = if target == "Preview unavailable" {
                    matches.nth(1)
                } else {
                    matches.next()
                }
                .unwrap()
                .1;
                position = rect.center();
            }
            output.drop_without_applying_deltas();
        }
        assert_eq!(selected.selected().unwrap().url, expected);
        assert!(error.is_none());
    }
}

#[test]
fn screenshot_gallery_stays_in_viewport_and_closes_with_button_x_or_escape() {
    for (size, dismissal) in [
        (egui::vec2(320.0, 500.0), "Close"),
        (egui::vec2(450.0, 600.0), "Close"),
        (egui::vec2(1200.0, 900.0), "X"),
        (egui::vec2(450.0, 600.0), "Escape"),
    ] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        let mut selected = super::super::gallery::State::default();
        selected.open(
            vec![super::super::gallery::Item {
                kind: super::super::gallery::Kind::Image,
                url: "https://untrusted.example/image.jpg".into(),
                preview: Some("https://untrusted.example/image.jpg".into()),
                title: Some("A screenshot with an intentionally long descriptive title".into()),
            }],
            0,
        );
        let mut video = super::super::video::Player::default();
        let mut covers = super::super::cover_art::CoverArt::default();
        let mut error = None;
        let mut position = egui::Pos2::ZERO;
        for frame in 0..5 {
            let events = if frame < 3 {
                vec![]
            } else if dismissal == "Escape" {
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]
            } else {
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 3,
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
                |_| selected.render(&context, &mut covers, &mut video, &mut error),
            );
            if frame == 2 {
                let rect = context
                    .memory(|memory| memory.area_rect(egui::Id::unique("game-media-gallery")))
                    .unwrap();
                let texts = detail_text(&output);
                assert!(
                    screen.contains_rect(rect),
                    "{rect:?} at {size:?}: {texts:?}"
                );
                assert!(texts
                    .iter()
                    .any(|(text, _)| text.contains("Preview unavailable")));
                assert!(texts
                    .iter()
                    .any(|(text, _)| text == "Open original in browser"));
                position = texts
                    .iter()
                    .find(|(text, _)| text == if dismissal == "X" { "X" } else { "Close" })
                    .unwrap()
                    .1
                    .center();
            }
            output.drop_without_applying_deltas();
        }
        assert!(
            selected.selected().is_none(),
            "Failed to dismiss using {dismissal}"
        );
        assert!(error.is_none());
    }
}

#[test]
fn decodes_game_and_report_api_shapes() {
    let game: GameDetail = serde_json::from_value(serde_json::json!({
        "title": "Example",
        "cover": "https://images.igdb.com/igdb/image/upload/t_cover_small_2x/co1.webp",
        "rating": "gold",
        "reportCount": 2,
        "launchers": [{"type": "steam", "appId": "123"}],
        "releaseDate": "2024-01-01",
        "requirements": {
            "platforms": {
                "linux": {
                    "minimum": {"ram": "8 GB"}
                }
            }
        },
        "url": "https://penguindb.jangalek.dev/en/game/example"
    }))
    .unwrap();
    assert_eq!(
        game.cover.as_deref(),
        Some("https://images.igdb.com/igdb/image/upload/t_cover_small_2x/co1.webp")
    );
    assert_eq!(game.launchers[0].kind, "steam");
    assert_eq!(game.launchers[0].app_id, "123");
    assert_eq!(game.report_count, 2);
    assert_eq!(
        game.requirements.unwrap().platforms["linux"]["minimum"]["ram"],
        "8 GB"
    );

    let reports: ReportsResponse = serde_json::from_value(serde_json::json!({
        "reports": [{
            "rating": "Platinum",
            "launcher": "Steam",
            "runner": "GE-Proton",
            "launchArgs": "gamemoderun %command%",
            "distro": "Fedora"
        }]
    }))
    .unwrap();
    assert_eq!(
        reports.reports[0].launch_args.as_deref(),
        Some("gamemoderun %command%")
    );
}

#[test]
fn report_runner_matches_installed_runner_and_launcher_kind() {
    let dirs = vec![
        crate::runners::RunnerDir {
            launcher: "steam",
            label: "Steam",
            path: "/steam/compatibilitytools.d".into(),
            flatpak: false,
            installable: true,
            kind: "proton",
            runners: vec![crate::runners::Runner {
                name: "GE-Proton10-1".into(),
                path: "/steam/compatibilitytools.d/GE-Proton10-1".into(),
                size: 0,
                shared_link: false,
            }],
        },
        crate::runners::RunnerDir {
            launcher: "steam",
            label: "Steam Wine",
            path: "/steam/wine".into(),
            flatpak: false,
            installable: true,
            kind: "wine",
            runners: vec![crate::runners::Runner {
                name: "GE-Proton10-1".into(),
                path: "/steam/wine/GE-Proton10-1".into(),
                size: 0,
                shared_link: false,
            }],
        },
    ];

    let (dir, runner) = find_installed_runner(&dirs, "steam", "ge proton 10.1").unwrap();
    assert_eq!(dir.kind, "proton");
    assert_eq!(runner.name, "GE-Proton10-1");
    assert!(find_installed_runner(&dirs, "lutris", "GE-Proton10-1").is_none());
    assert!(find_installed_runner(&dirs, "steam", "GE-Proton10").is_none());
}

#[test]
fn report_prefill_uses_the_originating_game_and_does_not_guess_between_launchers() {
    let game: GameDetail = serde_json::from_value(serde_json::json!({
        "title": "Example", "reportCount": 0, "url": "https://example.test",
        "launchers": [{"type": "steam", "appId": "123"}, {"type": "heroic", "appId": "456"}]
    }))
    .unwrap();
    let launcher = |kind: &str, id: &str| crate::launchers::LauncherInfo {
        kind: kind.into(),
        name: kind.into(),
        root: None,
        flatpak: false,
        error: None,
        games: vec![crate::launchers::LibraryGame::new(
            id.into(),
            "Example".into(),
            true,
            None,
        )],
    };
    let mut local = vec![launcher("steam", "123")];
    assert_eq!(
        report_launcher_target(&game, Some(&local), None),
        Some(("steam".into(), "123".into()))
    );
    local.push(launcher("heroic", "456"));
    assert!(report_launcher_target(&game, Some(&local), None).is_none());
    assert_eq!(
        report_launcher_target(
            &game,
            Some(&local),
            Some(&("heroic".into(), "456".into(), true))
        ),
        Some(("heroic".into(), "456".into()))
    );
    local[0].games[0].installed = false;
    local[1].games[0].installed = false;
    assert!(report_launcher_target(&game, Some(&local), None).is_none());
}

#[test]
fn decodes_game_extras_and_media_api_shape() {
    let extras: Extras = serde_json::from_value(serde_json::json!({
            "variants": [{"slug": "example-remaster", "title": "Example Remaster", "kind": "remaster"}],
            "mods": [{"slug": "example-mod", "title": "Example Mod", "kind": "mod", "rating": "gold"}],
            "videos": [{"url": "https://example.test/video", "title": "Trailer"}],
            "screenshots": [{"url": "https://example.test/image", "title": "Screenshot"}],
            "guides": [{
                "title": "Guide",
                "excerpt": "A walkthrough",
                "language": "en",
                "category": "Gameplay",
                "url": "https://example.test/guide"
            }],
            "articles": [{"title": "Article", "excerpt": "Details", "url": "https://example.test/article"}]
        }))
        .unwrap();

    assert_eq!(extras.variants[0].slug, "example-remaster");
    assert_eq!(extras.mods[0].rating.as_deref(), Some("gold"));
    assert_eq!(extras.videos[0].title.as_deref(), Some("Trailer"));
    assert_eq!(extras.screenshots[0].title.as_deref(), Some("Screenshot"));
    assert_eq!(extras.guides[0].category, "Gameplay");
    assert_eq!(extras.articles[0].excerpt.as_deref(), Some("Details"));
    assert!(extras.guides[0].cover.is_none());
    assert!(extras.articles[0].cover.is_none());
}

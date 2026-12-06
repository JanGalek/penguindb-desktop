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
    for width in [450.0, 1200.0] {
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
                    |ui| report_metadata(ui, &report),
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
        assert!(notes.visual_bounding_rect().top() > args.visual_bounding_rect().bottom());
        assert!(notes.galley.rows.len() >= 2);
        for rows in notes.galley.rows.windows(2) {
            assert!(rows[1].pos.y - rows[0].pos.y >= 22.0);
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
                game_header(ui, &game, &mut covers);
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
                    action = game_header(ui, &game, &mut covers);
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
}

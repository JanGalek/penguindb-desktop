use super::*;

fn checks(cpu: Option<bool>, gpu: Option<bool>, ram: Option<bool>) -> ChecksResponse {
    serde_json::from_value(json!({"checks":{"windows":{"minimum":{
        "cpu":cpu, "gpu":gpu, "ram":ram, "gpuDetail":null,
        "grades":{"cpu":if cpu == Some(false) { Some(-1) } else { None },
            "gpu":null,"ram":if ram == Some(true) { Some(4) } else { None },"overall":-1}
    }}}}))
    .unwrap()
}

fn row(id: &str, name: &str, result: Result<ChecksResponse, String>) -> Comparison {
    Comparison {
        id: id.into(),
        name: name.into(),
        kind: "desktop".into(),
        specs: json!({"cpu":"Example CPU","gpuVendor":"AMD","gpuModel":"Example GPU","ramGb":32}),
        result,
    }
}

fn texts(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => {
                Some((text.galley.text().to_string(), text.visual_bounding_rect()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn unknown_parts_are_not_reported_as_meeting_and_invalid_grades_are_errors() {
    for (cpu, gpu, ram, expected) in [
        (Some(true), Some(true), Some(true), "Meets"),
        (Some(true), None, Some(true), "Unknown"),
        (None, None, None, "Unknown"),
        (Some(false), None, Some(true), "Below"),
    ] {
        assert_eq!(
            checks(cpu, gpu, ram).checks["windows"]["minimum"].verdict(),
            expected
        );
    }
    for value in [0, -4, 5] {
        let mut response = serde_json::to_value(json!({"checks":{"windows":{"minimum":{
            "cpu":null,"gpu":null,"ram":null,"grades":{"overall":value}
        }}}}))
        .unwrap();
        assert!(serde_json::from_value::<ChecksResponse>(response.clone()).is_err());
        response["checks"]["windows"]["minimum"]["grades"]["overall"] = Value::Null;
        assert!(serde_json::from_value::<ChecksResponse>(response).is_ok());
    }
}

#[test]
fn comparison_payload_preserves_needed_hardware_but_missing_ram_is_not_zero() {
    let mut info = crate::system::SystemInfo {
        cpu: "Example CPU".into(),
        gpu_vendor: "AMD".into(),
        gpu_model: "Example GPU".into(),
        architecture: "x86_64".into(),
        ..Default::default()
    };
    info.gear
        .insert("privatePeripheral".into(), "not needed".into());
    let body = comparison_specs(
        &info,
        Some(&json!({"cpuFeatures":"avx2", "token":"not needed"})),
    );
    assert!(body.get("ramGb").is_none());
    assert!(body.get("gear").is_none());
    assert!(body.get("token").is_none());
    assert_eq!(body["cpuFeatures"], "avx2");
    info.ram_gb = 32;
    assert_eq!(comparison_specs(&info, None)["ramGb"], 32);
}

#[test]
fn changing_games_discards_stale_checks_and_refresh_keeps_selected_profile_by_id() {
    let mut state = State::default();
    let old_sequence = state.sequence;
    state.reset();
    state.started = true;
    state
        .tx
        .send(Loaded {
            sequence: old_sequence,
            result: Ok((
                vec![row(
                    "old",
                    "Old",
                    Ok(checks(Some(true), Some(true), Some(true))),
                )],
                None,
            )),
        })
        .unwrap();
    state.poll("new-game", &egui::Context::default());
    assert!(state.rows.is_empty());
    state.rows = vec![
        row("current", "Current computer", Err("Offline".into())),
        row("saved:one", "Saved", Ok(checks(None, None, None))),
    ];
    state.selected = 1;
    state
        .tx
        .send(Loaded {
            sequence: state.sequence,
            result: Ok((
                vec![
                    row(
                        "saved:one",
                        "Saved",
                        Ok(checks(Some(true), Some(true), Some(true))),
                    ),
                    row("current", "Current computer", Err("Offline".into())),
                ],
                None,
            )),
        })
        .unwrap();
    state.poll("new-game", &egui::Context::default());
    assert_eq!(state.active().unwrap().id, "saved:one");
    assert_eq!(
        state
            .active()
            .unwrap()
            .tier("windows", "minimum")
            .unwrap()
            .verdict(),
        "Meets"
    );
}

#[test]
fn summary_text_and_grade_badges_can_be_drag_selected_and_copied_without_selecting_the_system() {
    for suffix in ["Saved laptop", "Example CPU", "Slightly below"] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut state = State::default();
        state.rows = vec![
            row(
                "current",
                "Current computer",
                Ok(checks(Some(false), None, Some(true))),
            ),
            row(
                "saved:one",
                "Saved laptop",
                Ok(checks(Some(false), None, Some(true))),
            ),
        ];
        let mut start = egui::Pos2::ZERO;
        let mut end = egui::Pos2::ZERO;
        let mut expected = String::new();
        let mut copied = Vec::new();
        for frame in 0..7 {
            let events = match frame {
                3 => vec![
                    egui::Event::PointerMoved(start),
                    egui::Event::PointerButton {
                        pos: start,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                4 => vec![egui::Event::PointerMoved(end)],
                5 => vec![egui::Event::PointerButton {
                    pos: end,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                6 => vec![egui::Event::Copy],
                _ => vec![],
            };
            let output = context.run_ui(
                egui::RawInput {
                    time: Some(frame as f64 * 0.1),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 900.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| state.summaries(ui, "windows", "minimum", &mut None),
            );
            let labels = texts(&output);
            copied.extend(output.platform_output.commands.iter().filter_map(
                |command| match command {
                    egui::OutputCommand::CopyText(text) => Some(text.clone()),
                    _ => None,
                },
            ));
            output.drop_without_applying_deltas();
            if frame == 2 {
                let (text, rect) = labels
                    .iter()
                    .rev()
                    .find(|(text, _)| text.ends_with(suffix))
                    .unwrap();
                expected = text.clone();
                start = egui::pos2(rect.left() + 0.1, rect.center().y);
                end = egui::pos2(rect.right() - 0.1, rect.center().y);
            }
        }
        assert_eq!(copied, vec![expected], "{suffix}");
        assert_eq!(
            state.selected, 0,
            "Dragging {suffix} must not select another system"
        );
    }
}

#[test]
fn summary_text_keeps_the_text_cursor_and_status_hints_are_not_replaced_by_card_tooltips() {
    for (suffix, expected_cursor) in [
        ("Example CPU", egui::CursorIcon::Text),
        ("Below", egui::CursorIcon::Help),
    ] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut state = State::default();
        state.rows = vec![row(
            "current",
            "Current computer",
            Ok(checks(Some(false), None, Some(true))),
        )];
        let mut position = egui::Pos2::ZERO;
        let mut cursor = egui::CursorIcon::Default;
        let mut hints = Vec::new();
        for frame in 0..12 {
            let output = context.run_ui(
                egui::RawInput {
                    time: Some(frame as f64 * 0.1),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(600.0, 900.0),
                    )),
                    events: if frame == 3 {
                        vec![egui::Event::PointerMoved(position)]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                },
                |ui| state.summaries(ui, "windows", "minimum", &mut None),
            );
            hints = texts(&output);
            cursor = output.platform_output.cursor_icon;
            output.drop_without_applying_deltas();
            if frame == 2 {
                position = hints
                    .iter()
                    .find(|(text, _)| text.ends_with(suffix))
                    .unwrap()
                    .1
                    .center();
            }
        }
        assert_eq!(cursor, expected_cursor, "{suffix}");
        if suffix == "Below" {
            assert!(
                hints
                    .iter()
                    .any(|(text, _)| text == "Your system is below this"),
                "{hints:?}"
            );
            assert!(!hints
                .iter()
                .any(|(text, _)| text == "Use this system for comparison"));
        }
    }
}

#[test]
fn hovering_system_parts_highlights_matching_requirement_tiles_and_all_systems() {
    use super::super::game_detail::{render_requirements, GameDetail, RequirementSelection};
    let game: GameDetail = serde_json::from_value(json!({
        "title":"Example game","reportCount":0,"url":"https://example.test/game",
        "requirements":{"platforms":{"windows":{"minimum":{
            "os":"Windows 10","cpu":"Required CPU","ram":"8 GB","gpu":"Required GPU","storage":"128 GB"
        }}}}
    })).unwrap();
    for source in ["tile", "row", "segment"] {
        for (part, tile_index, segment_index, value, requirement) in [
            ("cpu", 1, 0, "Example CPU", "Required CPU"),
            ("gpu", 3, 1, "AMD Example GPU", "Required GPU"),
            ("ram", 2, 2, "32 GB", "8 GB"),
        ] {
            let context = egui::Context::default();
            super::super::configure_style(&context);
            let mut state = State::default();
            state.rows = vec![
                row(
                    "current",
                    "Current computer",
                    Ok(checks(Some(false), None, Some(true))),
                ),
                row(
                    "saved:one",
                    "Saved laptop",
                    Ok(checks(Some(false), None, Some(true))),
                ),
            ];
            let mut selected = RequirementSelection::default();
            let mut position = egui::Pos2::ZERO;
            let mut baseline = Vec::new();
            for frame in 0..20 {
                let output = context.run_ui(
                    egui::RawInput {
                        time: Some(frame as f64 * 0.1),
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1500.0, 2400.0),
                        )),
                        events: match frame {
                            3 => vec![egui::Event::PointerMoved(position)],
                            10 => vec![egui::Event::PointerGone],
                            _ => vec![],
                        },
                        ..Default::default()
                    },
                    |ui| render_requirements(ui, &game, &mut selected, &mut None, Some(&mut state)),
                );
                let labels = texts(&output);
                let background = egui::Color32::from_rgb(17, 24, 39);
                let cards: Vec<_> = output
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
                let segments: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Rect(rect) if (rect.rect.height() - 6.0).abs() < 0.1 => {
                            Some(rect.clone())
                        }
                        _ => None,
                    })
                    .collect();
                let highlighted_rows = output.shapes.iter().filter(|shape|matches!(&shape.shape,
                    egui::Shape::Rect(rect) if rect.fill==SPEC_HIGHLIGHT.gamma_multiply(0.12) && rect.rect.height()<40.0)).count();
                let highlighted_segments = output.shapes.iter().filter(|shape|matches!(&shape.shape,
                    egui::Shape::Rect(rect) if (rect.rect.height()-10.0).abs()<0.1 && rect.stroke.color==SPEC_HIGHLIGHT)).count();
                let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
                output.drop_without_applying_deltas();
                if frame == 2 {
                    baseline = cards.iter().map(|card| card.rect).collect();
                    assert_eq!(baseline.len(), 7);
                    assert_eq!(segments.len(), 6);
                    position = match source {
                        "segment" => segments[segment_index + 3].rect.center(),
                        "row" => labels
                            .iter()
                            .rev()
                            .find(|(text, _)| text == value)
                            .unwrap_or_else(|| panic!("Missing {value} for {part}: {labels:?}"))
                            .1
                            .center(),
                        _ => labels
                            .iter()
                            .find(|(text, _)| text == requirement)
                            .unwrap()
                            .1
                            .center(),
                    };
                }
                if frame == 8 {
                    let focused = cards
                        .iter()
                        .find(|card| card.rect.top() < baseline[5].top() && card.fill == background)
                        .unwrap()
                        .rect;
                    assert!(
                        (focused.center().y - baseline[tile_index].center().y + 4.0).abs() < 0.1,
                        "{part}, source={source}"
                    );
                    assert!((focused.width() - baseline[tile_index].width() * 1.03).abs() < 0.1);
                    assert_eq!(
                        cards
                            .iter()
                            .filter(|card| card.fill == background.gamma_multiply(0.45))
                            .count(),
                        4
                    );
                    assert_eq!(highlighted_rows, 2);
                    assert_eq!(highlighted_segments, 2);
                    assert_eq!(
                        segments[1].fill,
                        super::super::BORDER,
                        "Unknown GPU must remain neutral"
                    );
                    assert_eq!(segments[4].fill, super::super::BORDER);
                }
                if frame == 19 {
                    assert_eq!(
                        cards.iter().map(|card| card.rect).collect::<Vec<_>>(),
                        baseline
                    );
                    assert_eq!(highlighted_rows, 0);
                    assert_eq!(highlighted_segments, 0);
                    assert!(
                        delay >= std::time::Duration::from_secs(1),
                        "Idle repaint: {delay:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn system_cards_and_grades_fit_compact_windows_and_select_the_requested_profile() {
    for width in [320.0, 1000.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut state = State::default();
        state.rows = vec![
            row(
                "current",
                "Current computer",
                Ok(checks(Some(false), None, Some(true))),
            ),
            row(
                "saved:one",
                "Saved laptop",
                Ok(checks(Some(true), Some(true), Some(true))),
            ),
        ];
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
                        egui::vec2(width, 2400.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    state.summaries(ui, "windows", "minimum", &mut None);
                    tile(ui, state.active().unwrap(), "windows", "minimum", "gpu");
                },
            );
            let labels = texts(&output);
            let segments: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect) if (rect.rect.height() - 6.0).abs() < 0.1 => {
                        Some(rect.fill)
                    }
                    _ => None,
                })
                .collect();
            let cards: Vec<_> = output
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
                position = labels
                    .iter()
                    .find(|(text, _)| text.ends_with("Saved laptop"))
                    .unwrap()
                    .1
                    .center();
                assert!(labels
                    .iter()
                    .any(|(text, _)| text.contains("Cannot compare")));
                assert_eq!(segments.len(), 6);
                assert_eq!(segments[0], Grade(-1).color());
                assert_eq!(segments[1], super::super::BORDER);
                assert_eq!(segments[2], Grade(4).color());
                assert_eq!(cards.len(), 2);
                assert!(cards.iter().all(|card| card.width() <= 421.0));
                assert!(labels
                    .iter()
                    .any(|(text, _)| text.contains("Your system: AMD Example GPU")));
                for (text, rect) in &labels {
                    assert!(
                        rect.left() >= 0.0 && rect.right() <= width + 1.0,
                        "{text}: {rect:?}"
                    );
                }
            }
        }
        assert_eq!(state.active().unwrap().id, "saved:one");
    }
}

#[test]
fn integrated_graphics_details_and_errors_remain_explicit() {
    let response: ChecksResponse = serde_json::from_value(json!({"checks":{"windows":{"minimum":{
        "cpu":true,"gpu":true,"ram":null,"grades":{"gpu":2},
        "gpuDetail":{"dedicated":false,"integrated":true,"igpu":"Example iGPU"}
    }}}}))
    .unwrap();
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut state = State::default();
    state.rows = vec![
        row("current", "Current computer", Ok(response)),
        row("saved", "Saved", Err("Server unavailable".into())),
    ];
    let output = context.run_ui(egui::RawInput::default(), |ui| {
        tile(ui, state.active().unwrap(), "windows", "minimum", "gpu");
        state.summaries(ui, "windows", "minimum", &mut None);
    });
    let labels = texts(&output);
    output.drop_without_applying_deltas();
    for text in [
        "Integrated graphics (Example iGPU)",
        "Dedicated graphics",
        "Medium",
        "Server unavailable",
    ] {
        assert!(
            labels.iter().any(|(label, _)| label.contains(text)),
            "Missing {text}"
        );
    }
}

#[test]
#[ignore = "Requires the local API with World of Warcraft's 8 GB minimum requirement"]
fn real_api_uses_web_ram_grades_and_keeps_unspecified_hardware_unknown() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        for (ram, meets, grade) in [(32, true, 4), (4, false, -2)] {
            let response = compare("world-of-warcraft", &json!({"ramGb":ram}))
                .await
                .unwrap();
            let minimum = &response.checks["windows"]["minimum"];
            assert_eq!(minimum.ram, Some(meets));
            assert_eq!(minimum.grades["ram"], Some(Grade(grade)));
            assert_eq!(minimum.cpu, None);
            assert_eq!(minimum.gpu, None);
            assert_eq!(minimum.verdict(), if meets { "Unknown" } else { "Below" });
        }
    });
}

#[test]
fn requirement_tile_system_footers_align_with_different_content_lengths() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let current = row(
        "current",
        "Current computer",
        Ok(checks(Some(true), None, Some(true))),
    );
    let selected = super::super::game_detail::RequirementSelection::default();
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 600.0),
            )),
            ..Default::default()
        },
        |ui| {
            ui.horizontal_top(|ui| {
                for (field, value) in [
                    (
                        "cpu",
                        "A long required processor description that wraps across several lines",
                    ),
                    ("gpu", "Example GPU"),
                    ("ram", "8 GB"),
                ] {
                    ui.push_id(field, |ui| {
                        super::super::game_detail::requirement_tile(
                            ui,
                            field,
                            &json!(value),
                            220.0,
                            260.0,
                            &selected,
                            Some(&current),
                        );
                    });
                }
            });
        },
    );
    let footers: Vec<_> = texts(&output)
        .into_iter()
        .filter(|(text, _)| text.starts_with("Your system:"))
        .map(|(_, rect)| rect)
        .collect();
    output.drop_without_applying_deltas();
    assert_eq!(footers.len(), 3);
    assert!(
        footers
            .iter()
            .all(|rect| (rect.bottom() - footers[0].bottom()).abs() <= 1.0),
        "{footers:?}"
    );
}

#[test]
fn status_icons_distinguish_meeting_slightly_below_far_below_and_unknown() {
    for (check, grade, expected) in [
        (Some(true), Some(Grade(4)), "check"),
        (Some(false), Some(Grade(-1)), "warning"),
        (Some(false), Some(Grade(-2)), "warning"),
        (Some(false), Some(Grade(-3)), "cross"),
        (None, None, "question"),
    ] {
        let (icon, color, _) = status_icon(check, grade);
        let icon = match icon {
            WebIcon::CircleCheck => "check",
            WebIcon::CircleExclamation => "warning",
            WebIcon::CircleXmark => "cross",
            WebIcon::CircleQuestion => "question",
            _ => panic!("Unexpected status icon"),
        };
        assert_eq!(icon, expected);
        if check.is_none() {
            assert_eq!(color, MUTED);
        }
    }
}

#[test]
fn status_icons_use_help_cursors_in_tiles_and_clickable_system_summaries() {
    for summary in [false, true] {
        for (field, glyph) in [("cpu", "\u{f06a}"), ("gpu", "\u{f058}")] {
            let context = egui::Context::default();
            super::super::configure_style(&context);
            let mut state = State::default();
            state.rows = vec![row(
                "current",
                "Current computer",
                Ok(checks(Some(false), Some(true), Some(true))),
            )];
            let mut position = egui::Pos2::ZERO;
            let mut cursor = egui::CursorIcon::Default;
            for frame in 0..5 {
                let output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(600.0, 900.0),
                        )),
                        events: if frame == 3 {
                            vec![egui::Event::PointerMoved(position)]
                        } else {
                            vec![]
                        },
                        ..Default::default()
                    },
                    |ui| {
                        if summary {
                            state.summaries(ui, "windows", "minimum", &mut None);
                        } else {
                            super::super::game_detail::requirement_tile(
                                ui,
                                field,
                                &json!("Example component"),
                                220.0,
                                260.0,
                                &super::super::game_detail::RequirementSelection {
                                    platform: "windows".into(),
                                    tier: "minimum".into(),
                                },
                                state.active(),
                            );
                        }
                    },
                );
                let labels = texts(&output);
                cursor = output.platform_output.cursor_icon;
                output.drop_without_applying_deltas();
                if frame == 2 {
                    position = labels
                        .iter()
                        .find(|(text, _)| {
                            if summary {
                                text.contains(glyph) && text.ends_with(&field.to_uppercase())
                            } else {
                                text == glyph
                            }
                        })
                        .expect("Status icon")
                        .1
                        .center();
                }
            }
            assert_eq!(cursor, egui::CursorIcon::Help, "{field}, summary={summary}");
        }
    }
}

#[test]
fn unknown_summary_glow_does_not_imply_that_known_positive_grades_are_a_pass() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut state = State::default();
    state.rows = vec![row(
        "current",
        "Current computer",
        Ok(checks(None, Some(true), Some(true))),
    )];
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 900.0),
            )),
            ..Default::default()
        },
        |ui| state.summaries(ui, "windows", "minimum", &mut None),
    );
    let color = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Mesh(mesh) => Some(mesh.vertices[0].color),
        _ => None,
    });
    output.drop_without_applying_deltas();
    assert_eq!(
        color,
        Some(egui::Color32::from_rgba_unmultiplied(
            MUTED.r(),
            MUTED.g(),
            MUTED.b(),
            18
        ))
    );
}

#[test]
fn hover_glow_stays_inside_the_card_and_stops_repainting_when_settled() {
    for size in [egui::vec2(240.0, 220.0), egui::vec2(160.0, 72.0)] {
        let context = egui::Context::default();
        let mut alphas = Vec::new();
        let mut delay = std::time::Duration::ZERO;
        for frame in 0..18 {
            let mut bounds = egui::Rect::NOTHING;
            let output = context.run_ui(
                egui::RawInput {
                    time: Some(frame as f64 * 0.1),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(500.0, 500.0),
                    )),
                    events: match frame {
                        3 => vec![egui::Event::PointerMoved(egui::pos2(100.0, 60.0))],
                        0 | 9 => vec![egui::Event::PointerMoved(egui::pos2(400.0, 400.0))],
                        _ => vec![],
                    },
                    ..Default::default()
                },
                |ui| {
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    bounds = rect;
                    let slot = ui.painter().add(egui::Shape::Noop);
                    card_effect(ui, rect, Grade(-1).color(), Some(slot), "test-card-glow");
                },
            );
            let mesh = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Mesh(mesh) => Some(mesh.clone()),
                    _ => None,
                })
                .expect("Gradient glow");
            delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            output.drop_without_applying_deltas();
            alphas.push(mesh.vertices[0].color.a());
            assert_eq!(mesh.indices.len(), 96);
            assert!(mesh
                .vertices
                .iter()
                .all(|vertex| bounds.expand(0.001).contains(vertex.pos)));
        }
        assert!(alphas[8] > alphas[2]);
        assert_eq!(alphas[17], alphas[2]);
        assert!(
            delay >= std::time::Duration::from_secs(1),
            "idle repaint: {delay:?}"
        );
    }
}

#[test]
fn linked_part_highlights_preserve_unknown_status_and_settle_without_repaints() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut state = State::default();
    state.rows = vec![row(
        "current",
        "Current computer",
        Ok(checks(Some(false), None, Some(true))),
    )];
    let mut highlighted = false;
    let mut delay = std::time::Duration::ZERO;
    for frame in 0..10 {
        let output = context.run_ui(
            egui::RawInput {
                time: Some(frame as f64 * 0.1),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(600.0, 900.0),
                )),
                ..Default::default()
            },
            |ui| state.summaries(ui, "windows", "minimum", &mut Some("cpu")),
        );
        highlighted = output.shapes.iter().any(|shape| match &shape.shape {
            egui::Shape::Rect(rect) => {
                rect.rect.height() > 14.0
                    && rect.rect.height() < 40.0
                    && rect.fill == SPEC_HIGHLIGHT.gamma_multiply(0.12)
            }
            _ => false,
        });
        delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        output.drop_without_applying_deltas();
    }
    assert!(highlighted);
    assert_eq!(
        state
            .active()
            .unwrap()
            .tier("windows", "minimum")
            .unwrap()
            .gpu,
        None
    );
    assert!(
        delay >= std::time::Duration::from_secs(1),
        "idle repaint: {delay:?}"
    );
}

use super::*;

fn report_options() -> ReportOptions {
    serde_json::from_value(json!({
        "launchers": [
            {"value": "steam", "label": "Steam"},
            {"value": "native", "label": "Native"}
        ],
        "runners": [
            {"name": "GE-Proton", "versions": ["10-10"], "recommended": true},
            {"name": "Proton", "versions": ["9.0"], "recommended": true}
        ],
        "survey": {
            "starts": {"yes": "Yes", "no": "No"},
            "tweaks": {"none": "None", "needed": "Needed"},
            "impact": {"none": "None", "minor": "Minor"},
            "performance": {"smooth": "Smooth", "poor": "Poor"},
            "issues": {"crashes": "Crashes"}
        },
        "system": {
            "cpuVendors": {"unknown": "Unknown", "intel": "Intel"},
            "gpuVendors": {"unknown": "Unknown", "amd": "AMD"},
            "architectures": {"x86_64": "x86_64"},
            "displayServers": {"wayland": "Wayland"}
        }
    }))
    .unwrap()
}

#[test]
fn decodes_report_options_from_the_api_shape() {
    let options = report_options();
    assert_eq!(options.runners[0].versions, ["10-10"]);
    assert_eq!(
        values_as_options(&options.system.cpu_vendors)["Intel"],
        "Intel"
    );
    assert_eq!(options.survey.issues["crashes"], "Crashes");
}

#[test]
fn component_capability_and_validation() {
    let mut options = report_options();
    assert!(!supports_components(&options));
    let mut value = serde_json::to_value(json!({
        "launchers": [], "runners": [],
        "survey": {"starts": {}, "tweaks": {}, "impact": {}, "performance": {}, "issues": {}},
        "system": {"cpuVendors": {}, "gpuVendors": {}, "architectures": {}, "displayServers": {}},
        "installedComponents": ["winetricks", "protontricks", "manual", "package"]
    }))
    .unwrap();
    options = serde_json::from_value(value.clone()).unwrap();
    assert!(supports_components(&options));
    value["installedComponents"] = json!(["winetricks"]);
    assert!(!supports_components(
        &serde_json::from_value(value).unwrap()
    ));
    let mut fields = [String::new(), String::new(), String::new(), String::new()];
    fields[0] = "corefonts | required".into();
    fields[2] = "Installer.exe | manual".into();
    let items = parse_components(&fields).unwrap();
    assert_eq!(items[0].note.as_deref(), Some("required"));
    assert_eq!(items[1].method, "manual");
    fields[0] = "corefonts --force".into();
    assert!(parse_components(&fields).is_err());
    fields[0] = (0..41).map(|_| "corefonts").collect::<Vec<_>>().join("\n");
    assert!(parse_components(&fields).is_err());
}

#[test]
fn submission_rejects_components_when_server_has_no_capability() {
    let mut state = report_state();
    state.step = Step::Result;
    state.draft.components[0] = "corefonts".into();
    state.submit(&egui::Context::default());
    assert!(!state.saving);
    assert!(state
        .error
        .as_deref()
        .unwrap()
        .contains("does not support installed components"));
}

#[test]
fn installed_versions_merge_with_releases_and_preserve_canonical_runner_names() {
    let mut state = report_state();
    let setup = state.setup.as_mut().unwrap();
    setup.options.runners.insert(
        0,
        RunnerOption {
            name: "Proton-CachyOS".into(),
            versions: vec![],
            recommended: false,
        },
    );
    setup
        .options
        .runners
        .iter_mut()
        .find(|runner| runner.name == "GE-Proton")
        .unwrap()
        .versions = vec!["11-17".into(), "10-10".into()];
    setup.installed_runners = vec![
        "GE-Proton10-10".into(),
        "ge proton 11-18".into(),
        "GE-Proton-11-18".into(),
        "Proton-CachyOS-11.0-20261015-slr".into(),
    ];
    let setup = setup.clone();
    let versions = version_options(&setup, "GE-Proton");
    assert_eq!(
        versions
            .iter()
            .map(|(value, _)| value.as_str())
            .collect::<Vec<_>>(),
        ["", "11-18", "11-17", "10-10", OTHER]
    );
    assert_eq!(versions[1].1, "11-18 · Installed");
    assert_eq!(versions[3].1, "10-10 · Installed");
    state.select_installed_runner("GE-Proton11-18", &setup.options.runners);
    assert_eq!(state.runner_name(), "GE-Proton");
    assert_eq!(state.runner_version(), "11-18");
    assert_eq!(state.draft.version_choice, "11-18");
    state.select_installed_runner("Proton-CachyOS-11.0-20261015-slr", &setup.options.runners);
    assert_eq!(state.runner_name(), "Proton-CachyOS");
    assert_eq!(state.runner_version(), "11.0-20261015-slr");
    state.select_installed_runner("Proton-UnrecognizedFork", &setup.options.runners);
    assert_eq!(state.draft.runner_choice, OTHER);
    assert!(state.runner_version().is_empty());
}

#[test]
fn loaded_options_prefill_the_configured_game_without_defaulting_to_the_latest_release() {
    let mut state = report_state();
    let mut setup = state.setup.clone().unwrap();
    setup.options.runners[0].versions.insert(0, "11-17".into());
    setup.configured_runner = Some(("steam".into(), "GE-Proton10-10".into()));
    state
        .tx
        .send(Task::Loaded(state.generation, Ok(setup)))
        .unwrap();
    state.poll();
    assert_eq!(state.draft.launcher, "steam");
    assert_eq!(state.runner_name(), "GE-Proton");
    assert_eq!(state.runner_version(), "10-10");
    assert!(state.draft.starts.is_empty());
    let mut setup = state.setup.clone().unwrap();
    setup.installed_runners = vec!["GE-Proton10-10".into()];
    assert_eq!(version_options(&setup, "GE-Proton")[1].0, "11-17");
    let context = egui::Context::default();
    super::super::configure_style(&context);
    for frame in 0..3 {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 1200.0),
                )),
                ..Default::default()
            },
            |ui| state.render_setup(ui, &setup),
        );
        if frame == 2 {
            assert!(output.shapes.iter().any(|shape| matches!(
                &shape.shape, egui::Shape::Text(text) if text.galley.text() == "10-10 · Installed")));
        }
        output.drop_without_applying_deltas();
    }
}

fn report_state() -> State {
    let system = ReportSystem {
        distro: "Linux".into(),
        kernel: String::new(),
        cpu: String::new(),
        cpu_vendor: String::new(),
        gpu_model: String::new(),
        gpu_vendor: String::new(),
        driver_version: String::new(),
        desktop: String::new(),
        architecture: String::new(),
        display_server: String::new(),
        ram_gb: String::new(),
    };
    let setup = Setup {
        options: report_options(),
        system,
        installed_runners: (10..28)
            .map(|version| format!("GE-Proton-10-{version}"))
            .collect(),
        runner_warning: None,
        configured_runner: None,
    };
    let mut state = State::default();
    state.draft = Draft::from_setup(&setup);
    state.draft.runner_choice = "Proton".into();
    state.draft.version_custom = "preview-version".into();
    state.draft.launch_args = "DXVK_ASYNC=1 %command%".into();
    state.draft.starts = "no".into();
    state.setup = Some(setup);
    state.open = true;
    state.title = "Report preview".into();
    state
}

#[test]
fn setup_fields_stack_or_form_columns_and_render_recommendations_with_the_icon_font() {
    for width in [450.0, 900.0] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut state = report_state();
        let setup = state.setup.clone().unwrap();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 1200.0));
        let mut labels = Vec::new();
        for _ in 0..3 {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| state.render_setup(ui, &setup),
            );
            labels = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => {
                        Some((text.galley.text().to_owned(), text.visual_bounding_rect()))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            output.drop_without_applying_deltas();
        }
        for (label, rect) in &labels {
            assert!(
                rect.left() >= 0.0 && rect.right() <= width,
                "{label}: {rect:?}"
            );
        }
        let rect = |label: &str| labels.iter().find(|(text, _)| text == label).unwrap().1;
        assert!(rect("Launcher").bottom() < rect("Steam").top());
        assert!(rect("Runner").bottom() < rect("\u{f005} Proton").top());
        assert!(rect("Custom version").bottom() < rect("preview-version").top());
        if width == 450.0 {
            assert!(rect("Runner").top() > rect("Steam").bottom());
        } else {
            assert!(rect("Runner").left() > rect("Launcher").right());
        }
        assert_eq!(state.runner_name(), "Proton");
        assert_eq!(state.runner_version(), "preview-version");
        let position = rect("GE-Proton-10-10").center();
        for pressed in [true, false] {
            context
                .run_ui(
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
                    |ui| state.render_setup(ui, &setup),
                )
                .drop_without_applying_deltas();
        }
        assert_eq!(state.runner_name(), "GE-Proton");
        assert_eq!(state.runner_version(), "10-10");
    }
}

#[test]
fn wizard_navigation_stays_visible_at_each_step_in_compact_windows() {
    for (width, height) in [(450.0, 600.0), (900.0, 600.0), (450.0, 400.0)] {
        for step in [
            Step::Setup,
            Step::Starts,
            Step::Tweaks,
            Step::Performance,
            Step::System,
            Step::Result,
        ] {
            let context = egui::Context::default();
            super::super::configure_style(&context);
            let mut state = report_state();
            state.draft.starts = "yes".into();
            state.step = step;
            let action = if step == Step::Result {
                "Submit report"
            } else {
                "Next"
            };
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
            let mut submit = None;
            for _ in 0..3 {
                let output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |_| state.render(&context),
                );
                submit = output.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text().ends_with(action) => {
                        Some(text.visual_bounding_rect())
                    }
                    _ => None,
                });
                if step != Step::Result {
                    assert!(!output.shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == "Submit report")
                }));
                }
                output.drop_without_applying_deltas();
            }
            let submit = submit.expect("Navigation must remain outside the scrolled content");
            let button = context
                .interactive_rects_last_pass()
                .into_iter()
                .filter(|rect| rect.contains_rect(submit))
                .min_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())))
                .expect("The submit button must be interactive");
            assert!(
                screen.contains_rect(button),
                "Submit button {button:?} outside {screen:?}"
            );
            assert!(state.open && !state.saving);
        }
    }
}

#[test]
fn wizard_requires_answers_and_skips_irrelevant_steps_without_losing_the_draft() {
    let mut state = report_state();
    state.draft.starts.clear();
    state.draft.notes = "Keep these notes".into();
    state.next();
    assert_eq!(state.step, Step::Starts);
    state.next();
    assert_eq!(state.step, Step::Starts);
    assert!(state.error.is_some());
    state.draft.starts = "yes".into();
    state.next();
    assert_eq!(state.step, Step::Tweaks);
    state.next();
    assert_eq!(state.step, Step::Tweaks);
    state.draft.tweaks = "needed".into();
    state.next();
    assert_eq!(state.step, Step::Tweaks);
    state.draft.impact = "minor".into();
    state.next();
    assert_eq!(state.step, Step::Performance);
    state.next();
    assert_eq!(state.step, Step::Performance);
    state.draft.performance = "poor".into();
    state.next();
    assert_eq!(state.step, Step::System);
    state.draft.system.as_mut().unwrap().distro = "Edited Linux".into();
    state.next();
    assert_eq!(state.step, Step::Result);
    assert_eq!(state.draft.rating, "silver");
    state.back();
    state.back();
    state.back();
    state.back();
    assert_eq!(state.step, Step::Starts);
    state.draft.starts = "no".into();
    state.next();
    assert_eq!(state.step, Step::System);
    state.next();
    assert_eq!(state.step, Step::Result);
    assert_eq!(state.draft.rating, "broken");
    assert_eq!(state.draft.notes, "Keep these notes");
    assert_eq!(state.draft.launch_args, "DXVK_ASYNC=1 %command%");
    assert_eq!(state.draft.tweaks, "needed");
    assert_eq!(state.draft.performance, "poor");
    assert_eq!(state.draft.system.as_ref().unwrap().distro, "Edited Linux");
    let body = report_body(
        &state.draft,
        state.draft.system.clone().unwrap(),
        false,
        state.runner_name(),
        state.runner_version(),
    );
    assert_eq!(body["survey"], json!({"starts":"no"}));
    assert_eq!(body["runnerName"], "Proton");
    assert_eq!(body["runnerVersion"], "preview-version");
    assert_eq!(body["notes"], "Keep these notes");
    state.back();
    state.back();
    assert_eq!(state.step, Step::Starts);
    state.draft.starts = "yes".into();
    state.next();
    assert_eq!(state.step, Step::Tweaks);
    assert_eq!(state.draft.impact, "minor");
}

#[test]
fn wizard_choice_navigation_and_cancel_work_without_submitting() {
    for (answer, value, next_step, total) in [
        ("Yes", "yes", Step::Tweaks, 6),
        ("No", "no", Step::System, 4),
    ] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0));
        let mut state = report_state();
        state.step = Step::Starts;
        state.draft.starts.clear();
        state.draft.notes = "Keep these notes".into();
        state.next();
        assert!(state.error.is_some());
        for label in [answer, "Next", "Back", "Cancel"] {
            let mut position = None;
            for frame in 0..3 {
                let output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |_| state.render(&context),
                );
                position = output.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text)
                        if text.galley.text() == label
                            || text.galley.text().ends_with(&format!(" {label}")) =>
                    {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                });
                if frame == 2 {
                    let texts: Vec<_> = output
                        .shapes
                        .iter()
                        .filter_map(|shape| match &shape.shape {
                            egui::Shape::Text(text) => {
                                Some((text.galley.text(), text.visual_bounding_rect()))
                            }
                            _ => None,
                        })
                        .collect();
                    if label == answer {
                        let yes = texts
                            .iter()
                            .find(|(text, _)| text.ends_with(" Yes"))
                            .unwrap()
                            .1;
                        let no = texts
                            .iter()
                            .find(|(text, _)| text.ends_with(" No"))
                            .unwrap()
                            .1;
                        assert!(yes.bottom() < no.top());
                    } else {
                        let counter = format!("{} / {total}", if label == "Back" { 3 } else { 2 });
                        assert!(texts.iter().any(|(text, _)| *text == counter));
                    }
                }
                output.drop_without_applying_deltas();
            }
            let position = position.unwrap_or_else(|| panic!("Missing wizard control: {label}"));
            for pressed in [true, false] {
                context
                    .run_ui(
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
                        |_| state.render(&context),
                    )
                    .drop_without_applying_deltas();
            }
            assert!(!state.saving);
            assert_eq!(state.draft.notes, "Keep these notes");
            match label {
                "Yes" | "No" => {
                    assert_eq!(state.draft.starts, value);
                    assert_eq!(state.step, Step::Starts);
                    assert!(state.error.is_none());
                }
                "Next" => assert_eq!(state.step, next_step),
                "Back" => {
                    assert_eq!(state.step, Step::Starts);
                    assert_eq!(state.draft.starts, value);
                }
                "Cancel" => assert!(!state.open),
                _ => unreachable!(),
            }
        }
    }
}

#[test]
fn setup_validation_blocks_missing_runner_versions_but_native_reports_can_continue() {
    let mut state = report_state();
    state.draft.version_custom.clear();
    state.next();
    assert_eq!(state.step, Step::Setup);
    assert_eq!(
        state.error.as_deref(),
        Some("Choose a runner and its version.")
    );
    state.draft.launcher = "native".into();
    state.next();
    assert_eq!(state.step, Step::Starts);
    assert!(state.error.is_none());
}

#[test]
fn report_client_checkboxes_update_the_payload_without_changing_the_manager() {
    let context = egui::Context::default();
    super::super::configure_style(&context);
    let mut state = report_state();
    state.setup.as_mut().unwrap().options.clients = vec![LauncherOption {
        value: "ea_app".into(),
        label: "EA App".into(),
    }];
    state.draft.storefront = "steam".into();
    let setup = state.setup.clone().unwrap();
    let manager = state.draft.launcher.clone();
    let mut target = egui::Pos2::ZERO;
    for frame in 0..5 {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 1000.0),
                )),
                events: if frame < 3 {
                    vec![]
                } else {
                    vec![
                        egui::Event::PointerMoved(target),
                        egui::Event::PointerButton {
                            pos: target,
                            button: egui::PointerButton::Primary,
                            pressed: frame == 3,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]
                },
                ..Default::default()
            },
            |ui| state.render_setup(ui, &setup),
        );
        let label = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "EA App" => {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        });
        output.drop_without_applying_deltas();
        if frame == 2 {
            target = label.unwrap().center();
        }
    }
    assert_eq!(state.draft.client_types, ["ea_app"]);
    assert_eq!(state.draft.launcher, manager);
    let body = report_body(
        &state.draft,
        setup.system,
        false,
        "Wine".into(),
        "10".into(),
    );
    assert_eq!(body["clientTypes"], json!(["ea_app"]));
    assert_eq!(body["storefront"], "steam");
}

#[test]
fn questionnaire_icons_use_web_fonts_without_replacing_answer_text() {
    for (step, label, glyph) in [
        (Step::Starts, "Yes", '\u{f058}'),
        (Step::Performance, "Poor", '\u{f254}'),
        (Step::Tweaks, "Audio", '\u{f028}'),
        (Step::System, "System information", '\u{e4e5}'),
    ] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut state = report_state();
        state.step = step;
        state.draft.starts = "yes".into();
        state.setup.as_mut().unwrap().options.survey.issues =
            BTreeMap::from([("audio".into(), "Audio".into())]);
        for frame in 0..3 {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 900.0),
                    )),
                    ..Default::default()
                },
                |_| state.render(&context),
            );
            if frame == 2 {
                let job = output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text)
                            if text.galley.text() == format!("{glyph} {label}") =>
                        {
                            Some(&text.galley.job)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("Missing icon-labelled answer: {label}"));
                assert_eq!(
                    job.sections[0].format.font_id.family,
                    egui::FontFamily::Name("web-solid".into())
                );
                assert_eq!(
                    job.sections[1].format.font_id.family,
                    egui::FontFamily::Proportional
                );
            }
            output.drop_without_applying_deltas();
        }
    }
}

#[test]
fn rating_suggestion_matches_web_questionnaire_rules() {
    let mut draft = Draft {
        starts: "yes".into(),
        tweaks: "none".into(),
        impact: "none".into(),
        performance: "smooth".into(),
        ..Draft::default()
    };
    assert_eq!(suggested_rating(&draft), "platinum");
    draft.impact = "significant".into();
    assert_eq!(suggested_rating(&draft), "silver");
    draft.impact = "none".into();
    draft.performance = "poor".into();
    assert_eq!(suggested_rating(&draft), "silver");
    draft.starts = "no".into();
    assert_eq!(suggested_rating(&draft), "broken");
}

#[test]
fn native_report_omits_runner_and_unset_optional_fields() {
    let draft = Draft {
        launcher: "native".into(),
        starts: "no".into(),
        rating: "broken".into(),
        ..Draft::default()
    };
    let body = report_body(
        &draft,
        ReportSystem {
            distro: "Linux".into(),
            kernel: String::new(),
            cpu: String::new(),
            cpu_vendor: String::new(),
            gpu_model: String::new(),
            gpu_vendor: String::new(),
            driver_version: String::new(),
            desktop: String::new(),
            architecture: String::new(),
            display_server: String::new(),
            ram_gb: String::new(),
        },
        true,
        "ignored".into(),
        "ignored".into(),
    );
    assert_eq!(body["runnerName"], "");
    assert_eq!(body["runnerVersion"], "");
    assert_eq!(body["survey"], json!({ "starts": "no" }));
    assert!(body.get("notes").is_none());
    assert!(body.get("launchArgs").is_none());
    assert!(body.get("storefront").is_none());
    assert!(body.get("clientTypes").is_none());
}

#[test]
fn report_keeps_storefront_and_required_clients_separate_from_installation_manager() {
    let original = report_options();
    let options: ReportOptions = serde_json::from_value(json!({
        "launchers":[{"value":"lutris","label":"Lutris"}],
        "runners":[], "survey": {"starts":{},"tweaks":{},"impact":{},"performance":{},"issues":{}},
        "system":{"cpuVendors":{},"gpuVendors":{},"architectures":{},"displayServers":{}},
        "storefronts": [{"value":"steam","label":"Steam"}],
        "clients": [{"value":"ea_app","label":"EA App"}]
    }))
    .unwrap();
    assert_eq!(options.clients[0].value, "ea_app");
    assert!(original.clients.is_empty());
    let draft = Draft {
        launcher: "lutris".into(),
        storefront: "steam".into(),
        client_types: vec!["ea_app".into()],
        starts: "yes".into(),
        rating: "gold".into(),
        ..Draft::default()
    };
    let system = ReportSystem::from(crate::system::SystemInfo::default());
    let body = report_body(&draft, system, false, "Wine".into(), "10".into());
    assert_eq!(body["launcher"], "lutris");
    assert_eq!(body["storefront"], "steam");
    assert_eq!(body["clientTypes"], json!(["ea_app"]));
}

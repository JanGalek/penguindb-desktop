use super::*;

fn report_options() -> ReportOptions {
    serde_json::from_value(json!({
        "launchers": [{"value": "steam", "label": "Steam"}],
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
fn compact_report_dialog_keeps_the_submit_action_visible_with_a_long_runner_list() {
    for (width, height) in [(450.0, 600.0), (900.0, 600.0), (450.0, 400.0)] {
        let context = egui::Context::default();
        super::super::configure_style(&context);
        let mut state = report_state();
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
                egui::Shape::Text(text) if text.galley.text() == "Submit report" => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            });
            output.drop_without_applying_deltas();
        }
        let submit = submit.expect("Submit must remain outside the scrolled content");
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
}

use super::*;

#[test]
fn tool_page_keeps_refresh_and_all_categories_inside_the_available_width() {
    for width in [360.0, 800.0, 1200.0, 2400.0] {
        for category in [Category::Gaming, Category::Monitoring, Category::Other] {
            let context = egui::Context::default();
            crate::native_ui::configure_style(&context);
            let mut state = State::default();
            state.category = category;
            state.status = Some(Ok(PerformanceStatus {
                distro: "Fedora Linux".into(),
                manager: Some(Manager::Dnf),
                tools: TOOLS
                    .iter()
                    .map(|info| crate::performance::ToolStatus {
                        id: info.id,
                        installed: Some(false),
                        command_available: Some(false),
                    })
                    .collect(),
            }));
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 1600.0));
            let mut right = 0.0;
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    render(&mut state, ui);
                    right = ui.min_rect().right();
                },
            );
            fn text_rect(shape: &egui::Shape, text: &str) -> Option<egui::Rect> {
                match shape {
                    egui::Shape::Text(label) if label.galley.text() == text => {
                        Some(label.galley.rect.translate(label.pos.to_vec2()))
                    }
                    egui::Shape::Vec(shapes) => {
                        shapes.iter().find_map(|shape| text_rect(shape, text))
                    }
                    _ => None,
                }
            }
            let refresh = output
                .shapes
                .iter()
                .find_map(|shape| text_rect(&shape.shape, "Refresh"));
            let tool_rects: Vec<_> = TOOLS
                .iter()
                .filter(|info| info.category == category)
                .map(|info| {
                    (
                        info.group,
                        output
                            .shapes
                            .iter()
                            .find_map(|shape| text_rect(&shape.shape, info.name))
                            .expect("Every tool must remain visible"),
                    )
                })
                .collect();
            output.drop_without_applying_deltas();
            assert!(
                right <= width + 0.1,
                "Tool page exceeded {width} points: {right}"
            );
            assert!(screen.contains_rect(refresh.expect("Refresh must remain visible")));
            if width > 1440.0 {
                let refresh = refresh.unwrap();
                assert!(
                    refresh.right() < screen.right() - 400.0,
                    "The tool column must be centered"
                );
            }
            for group in groups(category) {
                let rects: Vec<_> = tool_rects
                    .iter()
                    .filter_map(|(name, rect)| (name == group).then_some(*rect))
                    .collect();
                if let [first, second, ..] = rects.as_slice() {
                    if width >= 900.0 {
                        assert!((first.top() - second.top()).abs() < 0.1);
                        assert!(second.left() > first.right());
                    } else {
                        assert!(second.top() > first.bottom());
                    }
                }
            }
            assert!(!state.loading && !state.busy);
        }
    }
}

#[test]
fn pending_package_checks_animate_then_show_the_result_without_a_spinner() {
    let context = egui::Context::default();
    crate::native_ui::configure_style(&context);
    let mut state = State::default();
    state.loading = true;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 600.0));
    let draw = |time, state: &mut State| {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                ..Default::default()
            },
            |ui| render(state, ui),
        );
        let points: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Path(path) if path.points.len() >= 8 => Some(path.points.clone()),
                _ => None,
            })
            .collect();
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(label) => Some(label.galley.text().to_string()),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        (points, labels)
    };
    let (first, labels) = draw(1.0, &mut state);
    assert_eq!(first.len(), 1);
    assert!(labels
        .iter()
        .any(|label| label == "Checking installed packages…"));
    let (second, _) = draw(1.2, &mut state);
    assert_ne!(first, second, "The loading indicator must animate");
    state
        .tx
        .send(Task::Status(Err("Package status request failed".into())))
        .unwrap();
    let (finished, labels) = draw(1.4, &mut state);
    assert!(finished.is_empty());
    assert!(labels
        .iter()
        .any(|label| label == "Package status request failed"));
    assert!(!state.loading);
}

#[test]
fn update_selection_defaults_only_to_recommended_eligible_tools() {
    let status = PerformanceStatus {
        distro: "Fedora".into(),
        manager: Some(Manager::Dnf),
        tools: vec![
            crate::performance::ToolStatus {
                id: Tool::Gamemode,
                installed: Some(true),
                command_available: Some(true),
            },
            crate::performance::ToolStatus {
                id: Tool::Mangohud,
                installed: Some(true),
                command_available: Some(true),
            },
            crate::performance::ToolStatus {
                id: Tool::Corectrl,
                installed: Some(true),
                command_available: Some(true),
            },
        ],
    };
    let mut state = State::default();
    state.action = Action::Update;
    state.updates = Some(Ok(vec![
        ToolUpdate {
            id: Tool::Gamemode,
            available: Some(true),
        },
        ToolUpdate {
            id: Tool::Mangohud,
            available: Some(false),
        },
        ToolUpdate {
            id: Tool::Corectrl,
            available: Some(true),
        },
    ]));
    state.update_selection_defaults(&status);
    assert_eq!(state.selected, vec![Tool::Gamemode]);
}

#[test]
fn update_requires_installed_package_and_available_candidate() {
    let status = PerformanceStatus {
        distro: "Ubuntu".into(),
        manager: Some(Manager::Apt),
        tools: vec![
            crate::performance::ToolStatus {
                id: Tool::Gamemode,
                installed: Some(true),
                command_available: Some(true),
            },
            crate::performance::ToolStatus {
                id: Tool::Mangohud,
                installed: Some(false),
                command_available: Some(false),
            },
        ],
    };
    let updates = vec![ToolUpdate {
        id: Tool::Gamemode,
        available: Some(true),
    }];
    assert!(eligible(
        Tool::Gamemode,
        &status,
        Action::Update,
        Some(&updates)
    ));
    assert!(!eligible(
        Tool::Mangohud,
        &status,
        Action::Update,
        Some(&updates)
    ));
}

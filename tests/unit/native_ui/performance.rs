use super::*;

#[test]
fn tool_page_keeps_refresh_and_all_categories_inside_the_available_width() {
    for width in [360.0, 800.0, 1200.0] {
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
            fn refresh_rect(shape: &egui::Shape) -> Option<egui::Rect> {
                match shape {
                    egui::Shape::Text(label) if label.galley.text() == "Refresh" => {
                        Some(label.galley.rect.translate(label.pos.to_vec2()))
                    }
                    egui::Shape::Vec(shapes) => shapes.iter().find_map(refresh_rect),
                    _ => None,
                }
            }
            let refresh = output
                .shapes
                .iter()
                .find_map(|shape| refresh_rect(&shape.shape));
            output.drop_without_applying_deltas();
            assert!(
                right <= width + 0.1,
                "Tool page exceeded {width} points: {right}"
            );
            assert!(screen.contains_rect(refresh.expect("Refresh must remain visible")));
            assert!(!state.loading && !state.busy);
        }
    }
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

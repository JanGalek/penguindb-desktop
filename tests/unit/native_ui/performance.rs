use super::*;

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

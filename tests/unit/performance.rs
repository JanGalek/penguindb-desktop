use super::*;

#[test]
fn detects_supported_families_but_not_immutable_systems() {
    assert_eq!(manager("ID=fedora\n", false, false), Some(Manager::Dnf));
    assert_eq!(
        manager("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n", false, false),
        Some(Manager::Apt)
    );
    assert_eq!(
        manager("ID=endeavouros\nID_LIKE=arch\n", false, false),
        Some(Manager::Pacman)
    );
    assert_eq!(
        manager("ID=cachyos\nID_LIKE=arch\n", false, false),
        Some(Manager::Pacman)
    );
    assert_eq!(manager("ID=cachyos\n", false, false), Some(Manager::Pacman));
    assert_eq!(manager("ID=steamos\nID_LIKE=arch\n", false, false), None);
    assert_eq!(manager("ID=bazzite\nID_LIKE=fedora\n", false, false), None);
    assert_eq!(manager("ID=fedora\n", true, false), None);
    assert_eq!(manager("ID=arch\n", false, true), None);
    assert_eq!(manager("ID=unknown\n", false, false), None);
}

#[test]
fn builds_fixed_commands_for_actions_and_package_names() {
    assert_eq!(
        install_args(Manager::Dnf, Action::Install, &[Tool::Vkbasalt]).unwrap(),
        ("/usr/bin/dnf", vec!["-y", "install", "vkBasalt"])
    );
    assert_eq!(
        install_args(Manager::Dnf, Action::Reinstall, &[Tool::Gamemode]).unwrap(),
        ("/usr/bin/dnf", vec!["-y", "reinstall", "gamemode"])
    );
    assert_eq!(
        install_args(Manager::Apt, Action::Reinstall, &[Tool::Vkbasalt]).unwrap(),
        (
            "/usr/bin/apt-get",
            vec!["-y", "install", "--reinstall", "vkbasalt"]
        )
    );
    assert_eq!(
        install_args(Manager::Apt, Action::Update, &[Tool::Mangohud]).unwrap(),
        (
            "/usr/bin/apt-get",
            vec!["-y", "install", "--only-upgrade", "mangohud"]
        )
    );
    assert_eq!(
        install_args(Manager::Pacman, Action::Reinstall, &[Tool::Gamescope]).unwrap(),
        ("/usr/bin/pacman", vec!["-S", "--noconfirm", "gamescope"])
    );
    assert!(install_args(Manager::Pacman, Action::Update, &[Tool::Gamemode]).is_err());
    assert!(install_args(Manager::Dnf, Action::Install, &[]).is_err());
    assert!(install_args(
        Manager::Dnf,
        Action::Install,
        &[Tool::Gamemode, Tool::Gamemode]
    )
    .is_err());
}

#[test]
fn new_tools_use_host_packages_and_serialize_for_the_ui() {
    let new_tools = [
        Tool::Nvtop,
        Tool::Corectrl,
        Tool::Lact,
        Tool::Protontricks,
        Tool::Obsvkcapture,
    ];
    for manager in [Manager::Dnf, Manager::Apt, Manager::Pacman] {
        assert_eq!(
            install_args(manager, Action::Install, &new_tools)
                .unwrap()
                .1
                .iter()
                .rev()
                .take(5)
                .rev()
                .copied()
                .collect::<Vec<_>>(),
            vec!["nvtop", "corectrl", "lact", "protontricks", "obs-vkcapture"]
        );
    }
    assert_eq!(
        serde_json::to_string(&Tool::Obsvkcapture).unwrap(),
        "\"obsvkcapture\""
    );
    assert_eq!(Tool::Obsvkcapture.executable(), Some("obs-gamecapture"));
}

#[test]
fn parses_apt_versions_and_rejects_missing_candidates() {
    assert_eq!(
        apt_versions("gamemode:\n  Installed: 1.7-1\n  Candidate: 1.8-1\n").unwrap(),
        ("1.7-1", Some("1.8-1"))
    );
    assert_eq!(
        apt_versions("  Installed: 1.7\n  Candidate: (none)\n").unwrap(),
        ("1.7", None)
    );
    assert!(apt_versions("  Installed: 1.7\n").is_err());
}

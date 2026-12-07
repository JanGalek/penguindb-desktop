use super::*;

#[test]
fn native_game_launch_rejects_invalid_ids_and_unsupported_launchers() {
    assert!(launch_game_native("steam", "../game", false).is_err());
    assert!(launch_game_native("unknown", "123", false).is_err());
}

#[test]
fn steam_install_urls_use_only_valid_numeric_app_ids() {
    assert_eq!(steam_install_url("10").unwrap(), "steam://install/10");
    for id in [
        "",
        "0",
        "../10",
        "10?x=1",
        "10;command",
        "shortcut-1",
        "2165983259",
        "2147483648",
        "4294967295",
        "4294967296",
    ] {
        assert!(steam_install_url(id).is_err(), "{id}");
        assert!(
            install_game_native(&GameInstallTarget::Steam(id.into())).is_err(),
            "{id}"
        );
    }
}

#[test]
fn install_and_launch_urls_keep_the_detected_native_or_flatpak_handler() {
    let url = steam_install_url("10180").unwrap();
    for (found, sandbox, program, args) in [
        (
            Some((PathBuf::from("/fixture/steam"), false)),
            false,
            "steam",
            vec![url.as_str()],
        ),
        (
            Some((PathBuf::from("/fixture/steam"), true)),
            false,
            "flatpak",
            vec!["run", "com.valvesoftware.Steam", url.as_str()],
        ),
        (
            Some((PathBuf::from("/fixture/steam"), false)),
            true,
            "xdg-open",
            vec![url.as_str()],
        ),
        (None, false, "xdg-open", vec![url.as_str()]),
    ] {
        let command =
            launcher_url_command(&url, found, "steam", "com.valvesoftware.Steam", sandbox);
        assert_eq!(command.get_program(), program);
        assert_eq!(command.get_args().collect::<Vec<_>>(), args);
    }
}

#[test]
fn other_launcher_install_links_use_real_installer_protocols_and_reject_unsafe_ids() {
    for (target, expected, native, app_id) in [
        (
            GameInstallTarget::Lutris("example-game".into()),
            "lutris:install/example-game",
            "lutris",
            "net.lutris.Lutris",
        ),
        (
            GameInstallTarget::Heroic {
                id: "EpicGame".into(),
                runner: "legendary".into(),
            },
            "heroic://launch/legendary/EpicGame",
            "heroic",
            "com.heroicgameslauncher.hgl",
        ),
        (
            GameInstallTarget::Heroic {
                id: "1234".into(),
                runner: "gog".into(),
            },
            "heroic://launch/gog/1234",
            "heroic",
            "com.heroicgameslauncher.hgl",
        ),
        (
            GameInstallTarget::Heroic {
                id: "amazon-id".into(),
                runner: "nile".into(),
            },
            "heroic://launch/nile/amazon-id",
            "heroic",
            "com.heroicgameslauncher.hgl",
        ),
    ] {
        let url = target.url().unwrap();
        assert_eq!(url, expected);
        for (flatpak, sandbox, program) in [
            (false, false, native),
            (true, false, "flatpak"),
            (true, true, "xdg-open"),
        ] {
            let command = launcher_url_command(
                &url,
                Some((PathBuf::from("/fixture"), flatpak)),
                native,
                app_id,
                sandbox,
            );
            assert_eq!(command.get_program(), program);
            let args: Vec<_> = command.get_args().collect();
            if flatpak && !sandbox {
                assert_eq!(args, vec!["run", app_id, &url]);
            } else {
                assert_eq!(args, vec![url.as_str()]);
            }
        }
    }
    for id in [
        "",
        "../game",
        "game?runner=gog",
        "game#fragment",
        "game;command",
        "gog:123",
    ] {
        assert!(GameInstallTarget::Lutris(id.into()).url().is_err());
        assert!(GameInstallTarget::Heroic {
            id: id.into(),
            runner: "gog".into()
        }
        .url()
        .is_err());
    }
    let mut game = crate::launchers::LibraryGame::new("game".into(), "Game".into(), false, None);
    assert!(library_install_target("lutris", &game).is_some());
    assert!(library_install_target("heroic", &game).is_none());
    game.heroic_runner = Some("sideload".into());
    assert!(library_install_target("heroic", &game).is_none());
    game.heroic_runner = Some("legendary".into());
    assert!(library_install_target("heroic", &game).is_some());
    game.installed = true;
    assert!(library_install_target("heroic", &game).is_none());
    assert!(library_install_target("lutris", &game).is_none());
    game.installed = false;
    assert!(library_install_target("bottles", &game).is_none());
    assert!(library_install_target("custom:fixture", &game).is_none());
}

#[test]
fn heroic_installation_rechecks_the_store_and_refuses_installed_games_or_scan_errors() {
    let mut game =
        crate::launchers::LibraryGame::new("owned".into(), "Owned game".into(), false, None);
    game.heroic_runner = Some("gog".into());
    let mut library = crate::launchers::LauncherInfo {
        kind: "heroic".into(),
        name: "Heroic".into(),
        root: Some("/fixture".into()),
        flatpak: false,
        games: vec![game],
        error: None,
    };
    assert!(check_heroic_install_target("owned", "gog", &library).is_ok());
    assert!(check_heroic_install_target("owned", "legendary", &library).is_err());
    assert!(check_heroic_install_target("not-owned", "gog", &library).is_err());
    library.games[0].installed = true;
    assert!(check_heroic_install_target("owned", "gog", &library)
        .unwrap_err()
        .contains("already installed"));
    library.games[0].installed = false;
    library.error = Some("Corrupt installed metadata".into());
    assert!(check_heroic_install_target("owned", "gog", &library)
        .unwrap_err()
        .contains("Corrupt installed metadata"));
}

#[test]
fn writes_compat_tool_mapping() {
    let root = std::env::temp_dir().join(format!("penguindb-compat-{}", std::process::id()));
    fs::create_dir_all(root.join("config")).unwrap();
    fs::write(root.join("config/config.vdf"), "\"InstallConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"Other\"\t\t\"1\"\n\t\t\t}\n\t\t}\n\t}\n}\n").unwrap();
    let change = SteamChange {
        appid: "242920".into(),
        options: None,
        tool: Some("GE-Proton10-1".into()),
    };
    set_compat_tools(&root, &[change]).unwrap();
    let out = fs::read_to_string(root.join("config/config.vdf")).unwrap();
    assert!(
        out.contains("\"CompatToolMapping\"")
            && out.contains("\"242920\"")
            && out.contains("\"GE-Proton10-1\"")
            && out.contains("\"Other\"")
    );
    let bad = SteamChange {
        appid: "1".into(),
        options: None,
        tool: Some("../x".into()),
    };
    assert!(set_compat_tools(&root, &[bad]).is_err());
    fs::remove_dir_all(&root).unwrap();
}

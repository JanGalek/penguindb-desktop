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
        assert!(install_steam_game_native(id).is_err(), "{id}");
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

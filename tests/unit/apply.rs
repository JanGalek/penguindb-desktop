use super::*;

#[test]
fn native_game_launch_rejects_invalid_ids_and_unsupported_launchers() {
    assert!(launch_game_native("steam", "../game", false).is_err());
    assert!(launch_game_native("unknown", "123", false).is_err());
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

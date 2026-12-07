use super::*;

#[test]
fn account_backup_can_be_read_from_the_web_version() {
    let snapshot: BackupSnapshot = serde_json::from_value(serde_json::json!({
        "version": 1,
        "local": {"penguindb.profiles": "[]"},
        "customLaunchers": []
    }))
    .unwrap();
    assert_eq!(snapshot.version, 1);
    assert!(snapshot.native_profiles.is_none());
    assert!(snapshot.native_matches.is_none());
    assert_eq!(snapshot.custom_launchers.unwrap().len(), 0);
}

#[test]
fn account_backup_updates_preserve_web_data_and_future_fields() {
    let previous = serde_json::json!({
        "version": 1,
        "local": {"penguindb.profiles": "[{\"id\":\"web-profile\"}]"},
        "webExtension": {"keep": true}
    });
    let data = merge_native_backup_data(
        Some(previous),
        &crate::profiles::ProfileStore::default(),
        &crate::matching::ManualLinks::default(),
        &[],
    )
    .unwrap();
    assert_eq!(
        data["local"]["penguindb.profiles"],
        "[{\"id\":\"web-profile\"}]"
    );
    assert_eq!(data["webExtension"]["keep"], true);
    assert_eq!(data["version"], 1);
    assert!(data["nativeProfiles"].is_object());
    assert!(data["nativeMatches"].is_object());
}

#[test]
fn account_backup_rejects_invalid_native_profiles() {
    let profiles: crate::profiles::ProfileStore = serde_json::from_value(serde_json::json!({
        "profiles": [{
            "id": "../unsafe",
            "name": "Bad profile",
            "environment": "",
            "wrappers": "",
            "arguments": ""
        }],
        "assignments": {}
    }))
    .unwrap();
    assert!(validate_backup_profiles(&profiles).is_err());
}

#[test]
fn maps_runner_folder_names_to_account_presets() {
    assert_eq!(
        runner_preset("GE-Proton10-10"),
        Some(("GE-Proton".into(), "10-10".into()))
    );
    assert_eq!(
        runner_preset("wine-ge-custom-8-26"),
        Some(("Wine-GE".into(), "8-26".into()))
    );
    assert_eq!(
        runner_preset("wine-10.0"),
        Some(("Wine".into(), "10.0".into()))
    );
    assert_eq!(runner_preset("wine-lutris"), None);
    assert_eq!(runner_preset("unrecognized-runner"), None);
}

#[test]
fn sync_library_items_match_web_providers_and_deduplicate_other_titles() {
    let launchers = vec![
        crate::launchers::LauncherInfo {
            kind: "steam".into(),
            name: "Steam".into(),
            root: None,
            flatpak: false,
            games: vec![
                library_game("42", "Steam title", false, 20, 10),
                library_game("shortcut", "Common game", true, 30, 20),
            ],
            error: None,
        },
        crate::launchers::LauncherInfo {
            kind: "lutris".into(),
            name: "Lutris".into(),
            root: None,
            flatpak: false,
            games: vec![
                library_game("lutris-id", "COMMON GAME", false, 55, 50),
                library_game("blank", "", false, 100, 100),
            ],
            error: None,
        },
    ];

    let (steam, other) = collect_library_sync_items(&launchers);
    assert_eq!(steam.len(), 1);
    assert_eq!(steam[0].reference, "42");
    assert_eq!(other.len(), 1);
    assert_eq!(other[0].reference, "lutris:lutris-id");
    assert_eq!(other[0].minutes, 55);
    assert_eq!(other[0].last_played, 50);
    let serialized = serde_json::to_value(&other[0]).unwrap();
    assert_eq!(serialized["ref"], "lutris:lutris-id");
    assert_eq!(serialized["lastPlayed"], 50);
}

fn library_game(
    id: &str,
    title: &str,
    nonsteam: bool,
    playtime: u32,
    last_played: i64,
) -> crate::launchers::LibraryGame {
    crate::launchers::LibraryGame {
        id: id.into(),
        title: title.into(),
        installed: false,
        cover: None,
        nonsteam,
        heroic_runner: None,
        playtime,
        last_played,
    }
}

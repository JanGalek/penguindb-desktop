use super::{data_home_for, vdf_values};
use std::path::{Path, PathBuf};

#[test]
fn reads_vdf_values() {
    let text = "\"AppState\"\n{\n\t\"appid\"\t\t\"480\"\n\t\"name\"\t\t\"Spacewar\"\n}";
    assert_eq!(vdf_values(text, "appid").next().as_deref(), Some("480"));
    assert_eq!(vdf_values(text, "name").next().as_deref(), Some("Spacewar"));
    assert!(vdf_values(text, "missing").next().is_none());
}

#[test]
fn flatpak_uses_host_data_home_for_native_steam_and_shared_runners() {
    assert_eq!(
        data_home_for(
            Path::new("/home/deck"),
            Some(PathBuf::from("/app/data")),
            true
        ),
        PathBuf::from("/home/deck/.local/share")
    );
    assert_eq!(
        data_home_for(
            Path::new("/home/deck"),
            Some(PathBuf::from("/custom/data")),
            false
        ),
        PathBuf::from("/custom/data")
    );
}

#[test]
fn converts_iso_dates() {
    assert_eq!(super::iso_to_epoch("1970-01-02T00:00:01.5Z"), Some(86_401));
    assert_eq!(
        super::iso_to_epoch("2026-04-29T05:16:53.676Z"),
        Some(1_777_439_813)
    );
    assert_eq!(super::iso_to_epoch("nonsense"), None);
}

#[test]
fn parses_shortcuts() {
    let mut d = b"\0shortcuts\0\x000\0\x02appid\0".to_vec();
    d.extend_from_slice(&0x8000_0001u32.to_le_bytes());
    d.extend_from_slice(b"\x01AppName\0My Game\0\x08\x08");
    assert_eq!(
        super::parse_shortcuts(&d),
        vec![(0x8000_0001, "My Game".to_string())]
    );
}

#[test]
fn owned_steam_titles_come_from_the_local_appinfo_cache_and_report_corruption() {
    let root = std::env::temp_dir().join(format!("penguindb-owned-titles-{}", std::process::id()));
    std::fs::create_dir_all(root.join("appcache")).unwrap();
    let owned = ["10".into(), "10180".into()].into();
    let path = root.join("appcache/appinfo.vdf");
    assert!(super::steam_owned_titles(&root, &owned).unwrap().is_empty());
    std::fs::write(
        &path,
        crate::steam_appinfo::tests::title_cache(
            &[
                (10, "Half-Life"),
                (10180, "Call of Duty"),
                (999, "Not owned"),
            ],
            0x07564429,
        ),
    )
    .unwrap();
    assert_eq!(
        super::steam_owned_titles(&root, &owned).unwrap(),
        [
            ("10".into(), "Half-Life".into()),
            ("10180".into(), "Call of Duty".into())
        ]
        .into()
    );
    std::fs::write(&path, b"corrupt").unwrap();
    assert!(super::steam_owned_titles(&root, &owned)
        .unwrap_err()
        .contains("Cannot read Steam game titles"));
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
#[ignore = "Reads the local Steam library and app-info cache"]
fn owned_steam_title_resolution_on_this_machine() {
    let info = super::scan_steam();
    assert!(info.root.is_some(), "Steam was not found");
    assert!(info.error.is_none(), "Steam scan reported an error");
    let available: Vec<_> = info
        .games
        .iter()
        .filter(|game| !game.installed && !game.nonsteam)
        .collect();
    let named = available
        .iter()
        .filter(|game| !game.title.trim().is_empty())
        .count();
    eprintln!(
        "Available Steam games with local titles: {named}/{}",
        available.len()
    );
    assert!(available.iter().all(|game| {
        game.id
            .parse::<u32>()
            .is_ok_and(|id| id > 0 && id & 0x8000_0000 == 0)
    }));
    let installed: std::collections::HashSet<_> = info
        .games
        .iter()
        .filter(|game| game.installed)
        .map(|game| &game.id)
        .collect();
    assert!(available.iter().all(|game| !installed.contains(&game.id)));
    assert!(named > 0);
}

#[test]
fn steam_cache_shortcuts_never_become_uninstalled_steam_games() {
    let root = std::env::temp_dir().join(format!(
        "penguindb-steam-shortcut-cache-{}",
        std::process::id()
    ));
    let cache = root.join("userdata/fixture/config/librarycache");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::create_dir_all(root.join("steamapps")).unwrap();
    std::fs::create_dir_all(root.join("appcache")).unwrap();
    std::fs::write(
        root.join("steamapps/appmanifest_10.acf"),
        "\"AppState\"\n{\n\"appid\" \"10\"\n\"name\" \"Installed Steam game\"\n}",
    )
    .unwrap();
    std::fs::write(
        root.join("appcache/appinfo.vdf"),
        crate::steam_appinfo::tests::title_cache(&[(20, "Available Steam game")], 0x07564429),
    )
    .unwrap();
    let shortcut_id = 0x8000_0001u32;
    let mut shortcut = b"\0shortcuts\0\x000\0\x02appid\0".to_vec();
    shortcut.extend_from_slice(&shortcut_id.to_le_bytes());
    shortcut.extend_from_slice(b"\x01AppName\0Installed shortcut\0\x08\x08");
    std::fs::write(root.join("userdata/fixture/config/shortcuts.vdf"), shortcut).unwrap();
    for id in [
        "10",
        "20",
        "2147483649",
        "2147483650",
        "4294967296",
        "0",
        "+20",
        "unknown",
    ] {
        std::fs::write(cache.join(format!("{id}.json")), b"[]").unwrap();
    }

    let info = super::scan_steam_at(Some((root.clone(), false)));
    assert!(info.error.is_none(), "{:?}", info.error);
    assert_eq!(info.games.len(), 3);
    let available: Vec<_> = info.games.iter().filter(|game| !game.installed).collect();
    assert_eq!(available.len(), 1);
    assert_eq!(available[0].id, "20");
    assert_eq!(available[0].title, "Available Steam game");
    assert!(!available[0].nonsteam);
    let shortcut = info
        .games
        .iter()
        .find(|game| game.id == shortcut_id.to_string())
        .unwrap();
    assert!(shortcut.installed && shortcut.nonsteam);
    assert_eq!(shortcut.title, "Installed shortcut");
    assert!(
        info.games
            .iter()
            .find(|game| game.id == "10")
            .unwrap()
            .installed
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
#[ignore = "reads the launchers installed on this machine"]
fn scans_this_machine() {
    for l in [
        super::scan_steam(),
        super::scan_lutris(),
        super::scan_heroic(),
        super::scan_bottles(),
    ] {
        println!(
            "{}: root={:?} games={} installed={} nonsteam={} err={:?} first={:?}",
            l.kind,
            l.root,
            l.games.len(),
            l.games.iter().filter(|g| g.installed).count(),
            l.games.iter().filter(|g| g.nonsteam).count(),
            l.error,
            l.games.first().map(|g| &g.title)
        );
    }
}

#[test]
fn heroic_scan_keeps_store_identity_and_reads_amazon_installation_state() {
    let root =
        std::env::temp_dir().join(format!("penguindb-heroic-installs-{}", std::process::id()));
    for (rel, data) in [
        (
            "store_cache/legendary_library.json",
            serde_json::json!({"library":[{"app_name":"epic-owned","title":"Epic game"},{"app_name":"epic-installed","title":"Installed Epic game"}]}),
        ),
        (
            "store_cache/gog_library.json",
            serde_json::json!({"games":[{"app_name":"gog-owned","title":"GOG game"},{"app_name":"gog-installed","title":"Installed GOG game"}]}),
        ),
        (
            "store_cache/nile_library.json",
            serde_json::json!({"library":[{"app_name":"amazon-owned","title":"Amazon game"},{"app_name":"amazon-installed","title":"Installed Amazon game","is_installed":false}]}),
        ),
        (
            "legendaryConfig/legendary/installed.json",
            serde_json::json!({"epic-installed":{}}),
        ),
        (
            "gog_store/installed.json",
            serde_json::json!({"installed":[{"appName":"gog-installed"}]}),
        ),
        (
            "nile_config/nile/installed.json",
            serde_json::json!([{"id":"amazon-installed","path":"/fixture/game"}]),
        ),
    ] {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, serde_json::to_vec(&data).unwrap()).unwrap();
    }
    let info = super::scan_heroic_at(Some((root.clone(), false)));
    assert!(info.error.is_none(), "{:?}", info.error);
    assert_eq!(info.games.len(), 6);
    for (id, runner, installed) in [
        ("epic-owned", "legendary", false),
        ("epic-installed", "legendary", true),
        ("gog-owned", "gog", false),
        ("gog-installed", "gog", true),
        ("amazon-owned", "nile", false),
        ("amazon-installed", "nile", true),
    ] {
        let game = info.games.iter().find(|game| game.id == id).unwrap();
        assert_eq!(game.heroic_runner.as_deref(), Some(runner));
        assert_eq!(game.installed, installed);
        assert_eq!(
            crate::apply::library_install_target("heroic", game).is_some(),
            !installed
        );
    }
    std::fs::write(root.join("nile_config/nile/installed.json"), b"{").unwrap();
    assert!(super::scan_heroic_at(Some((root.clone(), false)))
        .error
        .unwrap()
        .contains("Cannot parse"));
    std::fs::remove_dir_all(&root).unwrap();
}

use super::*;
use crate::custom::CustomGame;
use std::os::unix::fs::symlink;

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        Self(
            crate::runner_migration::unique_dir(&std::env::temp_dir(), "runner-usage-test")
                .unwrap(),
        )
    }
    fn path(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }
    fn dir(&self, path: &str) -> PathBuf {
        let path = self.path(path);
        fs::create_dir_all(&path).unwrap();
        path
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn candidate(launcher: &'static str, kind: &'static str, path: PathBuf) -> Candidate {
    Candidate {
        launcher,
        kind,
        flatpak: false,
        name: path.file_name().unwrap().to_str().unwrap().into(),
        identity: fs::canonicalize(&path).unwrap(),
        path,
    }
}
fn collector(candidates: Vec<Candidate>) -> Collector {
    let mut collector = Collector {
        candidates,
        binaries: HashMap::new(),
        counts: HashMap::new(),
        steam_defaults: HashSet::new(),
        warnings: Vec::new(),
    };
    collector.index_binaries();
    collector
}

#[test]
fn report_prefill_resolves_steam_tool_identifiers_and_latest_metadata() {
    let fixture = Fixture::new();
    let alias = fixture.dir("tools/Proton-GE Latest");
    fs::write(alias.join("version"), "123 GE-Proton10-34\n").unwrap();
    fs::write(
        alias.join("compatibilitytool.vdf"),
        r#""compatibilitytools" { "compat_tools" { "preserved-tool-id" {} } }"#,
    )
    .unwrap();
    fixture.dir("steam/config");
    fs::write(
        fixture.path("steam/config/config.vdf"),
        r#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" {
            "123" { "name" "preserved-tool-id" }
        } } } } }"#,
    )
    .unwrap();
    let mut collector = collector(vec![candidate("steam", "proton", alias)]);
    collect_steam_at(
        &mut collector,
        &fixture.path("steam"),
        false,
        &HashSet::from(["123".into()]),
    )
    .unwrap();
    assert_eq!(
        collector.game_runner("steam", "123").unwrap().as_deref(),
        Some("GE-Proton10-34")
    );
    assert!(collector.game_runner("steam", "456").unwrap().is_none());
    assert!(
        report_runner_name(&fixture.dir("empty/Proton-GE Latest"), "Proton-GE Latest").is_err()
    );
}

#[test]
fn report_detection_includes_stock_proton_and_refuses_conflicting_assignments() {
    let fixture = Fixture::new();
    let proton = fixture.dir("steam/steamapps/common/Proton 11.0");
    fs::write(proton.join("proton"), "binary").unwrap();
    fs::write(proton.join("version"), "123 proton-11.0-3").unwrap();
    fs::write(
        proton.join("compatibilitytool.vdf"),
        r#""compatibilitytools" { "compat_tools" { "proton_11" {} } }"#,
    )
    .unwrap();
    let mut collector = collector(Vec::new());
    include_steam_tools(&mut collector, &fixture.path("steam"), false).unwrap();
    collector.record(fs::canonicalize(&proton).unwrap(), "steam:123", false);
    assert_eq!(
        collector.game_runner("steam", "123").unwrap().as_deref(),
        Some("proton-11.0-3")
    );
    let other = fixture.dir("other/GE-Proton11-17");
    collector.record(other, "steam:123", false);
    assert!(collector.game_runner("steam", "123").is_err());
}

#[test]
fn counts_installed_assignments_and_shared_aliases_without_guessing_native_games() {
    let fixture = Fixture::new();
    let shared = fixture.dir("shared/GE-Proton");
    fs::write(shared.join("proton"), b"binary").unwrap();
    fixture.dir("steam/config");
    fixture.dir("Steam library/compatibilitytools.d");
    let steam = fixture.path("Steam library/compatibilitytools.d/GE-Proton");
    symlink(&shared, &steam).unwrap();
    let other = fixture.dir("other/GE-Proton");
    let mut collector = collector(vec![
        candidate("shared", "proton", shared.clone()),
        candidate("steam", "proton", steam.clone()),
        candidate("heroic", "proton", other.clone()),
    ]);
    fs::write(
        fixture.path("steam/config/config.vdf"),
        r#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" {
                        "0" { "name" "GE-Proton" }
                        "100" { "name" "GE-Proton" }
                        "200" { "name" "GE-Proton" }
                    } } } } }"#,
    )
    .unwrap();
    fixture.dir("steam/appcache");
    fs::write(
        fixture.path("steam/appcache/appinfo.vdf"),
        steam_appinfo::tests::cache(&[(100, "windows"), (300, "linux")], 0x07564429),
    )
    .unwrap();
    collect_steam_at(
        &mut collector,
        &fixture.path("steam"),
        false,
        &["100".into(), "300".into()].into(),
    )
    .unwrap();

    fixture.dir("heroic/GamesConfig");
    let configured = serde_json::json!({"game": {"wineVersion": {"type":"proton", "bin": shared.join("proton")}}});
    let native = serde_json::json!({"native": {"wineVersion": {"type":"linux", "bin": shared.join("proton")}}});
    fs::write(
        fixture.path("heroic/GamesConfig/game.json"),
        configured.to_string(),
    )
    .unwrap();
    fs::write(
        fixture.path("heroic/GamesConfig/native.json"),
        native.to_string(),
    )
    .unwrap();
    fs::write(fixture.path("heroic/GamesConfig/bad.json"), "{").unwrap();
    collect_heroic_at(
        &mut collector,
        &fixture.path("heroic"),
        ["bad".into(), "game".into(), "native".into()],
    );
    let game = CustomGame {
        id: "installed".into(),
        command: format!(
            "{} run game.exe",
            quote(&steam.join("proton").display().to_string())
        ),
        ..Default::default()
    };
    collect_custom_games(
        &mut collector,
        vec![CustomLauncher {
            id: "test".into(),
            games: vec![game],
            ..Default::default()
        }],
    );
    let result = collector.finish();
    assert_eq!(
        result
            .runners
            .iter()
            .find(|r| r.path == shared.to_str().unwrap())
            .unwrap()
            .games,
        3
    );
    assert_eq!(
        result
            .runners
            .iter()
            .find(|r| r.path == steam.to_str().unwrap())
            .unwrap()
            .games,
        3
    );
    assert_eq!(
        result
            .runners
            .iter()
            .find(|r| r.path == other.to_str().unwrap())
            .unwrap()
            .games,
        0
    );
    assert_eq!(result.warnings.len(), 1);
}

#[test]
fn steam_default_counts_inherited_windows_games_and_respects_overrides() {
    let fixture = Fixture::new();
    let version = fixture.dir("shared/GE-Proton11-17-x86_64");
    let alias = fixture.dir("shared/Proton-GE Latest");
    for path in [&version, &alias] {
        fs::write(path.join("version"), "123 GE-Proton11-17\n").unwrap();
    }
    fs::write(
        version.join("compatibilitytool.vdf"),
        r#""compatibilitytools" { "compat_tools" { "version-id" {} } }"#,
    )
    .unwrap();
    fs::write(
        alias.join("compatibilitytool.vdf"),
        r#""compatibilitytools" { "compat_tools" { "latest-id" {} } }"#,
    )
    .unwrap();
    fixture.dir("steam/compatibilitytools.d");
    let link = fixture.path("steam/compatibilitytools.d/Proton-GE Latest");
    symlink(&alias, &link).unwrap();
    let steam_version = fixture.path("steam/compatibilitytools.d/GE-Proton11-17-x86_64");
    symlink(&version, &steam_version).unwrap();
    fixture.dir("steam/config");
    fs::write(
        fixture.path("steam/config/config.vdf"),
        r#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" {
                "0" { "name" "latest-id" }
                "2" { "name" "version-id" }
                "4" { "name" "" }
            } } } } }"#,
    )
    .unwrap();
    fixture.dir("steam/appcache");
    fs::write(
        fixture.path("steam/appcache/appinfo.vdf"),
        steam_appinfo::tests::cache(
            &[
                (1, "windows"),
                (2, "windows"),
                (3, "windows,linux"),
                (4, "windows"),
                (5, "windows"),
                (6, "windows,linux"),
            ],
            0x07564429,
        ),
    )
    .unwrap();
    let external = fixture.dir("other-library/steamapps");
    fixture.dir("steam/steamapps");
    fs::write(
        fixture.path("steam/steamapps/libraryfolders.vdf"),
        format!(
            r#""libraryfolders" {{ "1" {{ "path" "{}" }} }}"#,
            external.parent().unwrap().display()
        ),
    )
    .unwrap();
    fs::write(external.join("appmanifest_6.acf"),
            r#""AppState" { "appid" "6" "UserConfig" { "platform_override_source" "windows" "platform_override_dest" "linux" } }"#).unwrap();
    let mut collector = collector(vec![
        candidate("shared", "proton", version.clone()),
        candidate("shared", "proton", alias.clone()),
        candidate("steam", "proton", link.clone()),
        candidate("steam", "proton", steam_version),
    ]);
    collect_steam_at(
        &mut collector,
        &fixture.path("steam"),
        false,
        &[
            "1".into(),
            "2".into(),
            "3".into(),
            "4".into(),
            "6".into(),
            "7".into(),
        ]
        .into(),
    )
    .unwrap();
    let result = collector.finish();
    let default = result.steam_default.as_ref().unwrap();
    assert_eq!(default.name, "Proton-GE Latest");
    assert_eq!(default.version.as_deref(), Some("GE-Proton11-17"));
    for path in [&alias, &link] {
        let count = result
            .runners
            .iter()
            .find(|r| r.path == path.to_str().unwrap())
            .unwrap();
        assert_eq!(
            (count.games, count.alias_games, count.steam_default),
            (2, 0, true)
        );
    }
    let count = result
        .runners
        .iter()
        .find(|r| r.path == version.to_str().unwrap())
        .unwrap();
    assert_eq!(
        (count.games, count.alias_games, count.steam_default),
        (1, 2, true)
    );
    assert_eq!(result.warnings.len(), 1);
    assert!(result.warnings[0].contains("1 installed games with unknown platform metadata"));
}

#[test]
fn default_alias_keeps_its_version_when_only_a_newer_release_is_installed() {
    let fixture = Fixture::new();
    let alias = fixture.dir("shared/Proton-GE Latest");
    let newer = fixture.dir("shared/GE-Proton11-17-x86_64");
    fs::write(alias.join("version"), "1793687165 GE-Proton11-12\n").unwrap();
    fs::write(newer.join("version"), "1796543759 GE-Proton11-17\n").unwrap();
    fixture.dir("steam/tools");
    let steam_alias = fixture.path("steam/tools/Proton-GE Latest");
    symlink(&alias, &steam_alias).unwrap();
    let identity = fs::canonicalize(&alias).unwrap();
    let mut collector = collector(vec![
        candidate("shared", "proton", alias),
        candidate("steam", "proton", steam_alias),
        candidate("shared", "proton", newer.clone()),
    ]);
    collector.steam_defaults.insert(identity.clone());
    collector.record(identity, "steam:1", false);
    let result = collector.finish();
    let alias = result
        .runners
        .iter()
        .find(|runner| runner.steam_default)
        .unwrap();
    assert_eq!(alias.alias_version.as_deref(), Some("GE-Proton11-12"));
    let default = result.steam_default.unwrap();
    assert_eq!(default.name, "Proton-GE Latest");
    assert_eq!(default.version.as_deref(), Some("GE-Proton11-12"));
    let newer = result
        .runners
        .iter()
        .find(|r| r.path == newer.to_str().unwrap())
        .unwrap();
    assert_eq!(
        (newer.games, newer.alias_games, newer.steam_default),
        (0, 0, false)
    );
    assert!(result.runners.iter().all(|r| r.alias_for.is_none()));
    assert!(result.warnings.is_empty());
}

#[test]
fn malformed_appinfo_does_not_guess_default_games_or_drop_explicit_assignments() {
    let fixture = Fixture::new();
    let runner = fixture.dir("steam/GE-Proton");
    fixture.dir("steam/config");
    fixture.dir("steam/appcache");
    fs::write(fixture.path("steam/appcache/appinfo.vdf"), b"invalid").unwrap();
    fs::write(
        fixture.path("steam/config/config.vdf"),
        r#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" {
                "0" { "name" "GE-Proton" } "1" { "name" "GE-Proton" }
            } } } } }"#,
    )
    .unwrap();
    let mut collector = collector(vec![candidate("steam", "proton", runner)]);
    collect_steam_at(
        &mut collector,
        &fixture.path("steam"),
        false,
        &["1".into(), "2".into()].into(),
    )
    .unwrap();
    let result = collector.finish();
    assert_eq!(
        (result.runners[0].games, result.runners[0].steam_default),
        (1, true)
    );
    assert_eq!(result.warnings.len(), 2);
    assert!(result.warnings[0].contains("Cannot parse"));
}

#[test]
fn steam_alias_usage_is_shown_separately_for_matching_version() {
    let fixture = Fixture::new();
    let shared = fixture.dir("shared/GE-Proton11-12");
    let alias = fixture.dir("shared/Proton-GE Latest");
    let mismatch = fixture.dir("shared/Other Latest");
    for path in [&shared, &alias] {
        fs::write(path.join("version"), "123 GE-Proton11-12\n").unwrap();
    }
    fs::write(mismatch.join("version"), "456 GE-Proton11-12\n").unwrap();
    fixture.dir("steam/config");
    fixture.dir("steam/tools");
    let steam_version = fixture.path("steam/tools/GE-Proton11-12");
    let steam_alias = fixture.path("steam/tools/Proton-GE Latest");
    let steam_mismatch = fixture.path("steam/tools/Other Latest");
    let backup = fixture.dir("steam/tools/.penguindb-backup-1");
    for (target, link) in [
        (&shared, &steam_version),
        (&alias, &steam_alias),
        (&mismatch, &steam_mismatch),
    ] {
        symlink(target, link).unwrap();
    }
    fs::write(
        alias.join("compatibilitytool.vdf"),
        r#""compatibilitytools" { "compat_tools" { "steam-alias-id" { "install_path" "." } } }"#,
    )
    .unwrap();
    fs::copy(
        alias.join("compatibilitytool.vdf"),
        backup.join("compatibilitytool.vdf"),
    )
    .unwrap();
    fs::write(
        shared.join("compatibilitytool.vdf"),
        r#""compatibilitytools" { "compat_tools" { "GE-Proton11-12" { "install_path" "." } } }"#,
    )
    .unwrap();
    fs::write(
        fixture.path("steam/config/config.vdf"),
        r#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" {
                "1" { "name" "steam-alias-id" }
                "2" { "name" "GE-Proton11-12" }
                "3" { "name" "Other Latest" }
                "4" { "name" "steam-alias-id" }
            } } } } }"#,
    )
    .unwrap();
    let mut collector = collector(vec![
        candidate("shared", "proton", shared.clone()),
        candidate("shared", "proton", alias.clone()),
        candidate("steam", "proton", steam_version.clone()),
        candidate("steam", "proton", steam_alias.clone()),
        candidate("steam", "proton", steam_mismatch.clone()),
        candidate("steam", "proton", backup),
    ]);
    collect_steam_at(
        &mut collector,
        &fixture.path("steam"),
        false,
        &["1".into(), "2".into(), "3".into()].into(),
    )
    .unwrap();
    let result = collector.finish();
    let version = result
        .runners
        .iter()
        .find(|r| r.path == shared.to_str().unwrap())
        .unwrap();
    assert_eq!((version.games, version.alias_games), (1, 1));
    let link = result
        .runners
        .iter()
        .find(|r| r.path == steam_version.to_str().unwrap())
        .unwrap();
    assert_eq!((link.games, link.alias_games), (1, 1));
    let alias = result
        .runners
        .iter()
        .find(|r| r.path == steam_alias.to_str().unwrap())
        .unwrap();
    assert_eq!(alias.games, 1);
    assert_eq!(alias.alias_for.as_deref(), Some("GE-Proton11-12"));
    let mismatch = result
        .runners
        .iter()
        .find(|r| r.path == steam_mismatch.to_str().unwrap())
        .unwrap();
    assert_eq!(mismatch.games, 1);
    assert_eq!(mismatch.alias_for, None);
    assert!(result.warnings.is_empty());
}

#[test]
fn ambiguous_steam_tool_identifier_is_not_assigned() {
    let fixture = Fixture::new();
    let first = fixture.dir("steam/first");
    let second = fixture.dir("steam/second");
    fixture.dir("steam/config");
    let manifest =
        r#""compatibilitytools" { "compat_tools" { "same-tool" { "install_path" "." } } }"#;
    fs::write(first.join("compatibilitytool.vdf"), manifest).unwrap();
    fs::write(second.join("compatibilitytool.vdf"), manifest).unwrap();
    fs::write(fixture.path("steam/config/config.vdf"),
            r#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" { "1" { "name" "same-tool" } } } } } }"#).unwrap();
    let mut collector = collector(vec![
        candidate("steam", "proton", first),
        candidate("steam", "proton", second),
    ]);
    collect_steam_at(
        &mut collector,
        &fixture.path("steam"),
        false,
        &["1".into()].into(),
    )
    .unwrap();
    let result = collector.finish();
    assert!(result.runners.iter().all(|runner| runner.games == 0));
    assert_eq!(result.warnings.len(), 1);
}

#[test]
fn alias_symlink_does_not_relabel_or_double_count_its_target() {
    let fixture = Fixture::new();
    let version = fixture.dir("shared/GE-Proton11-12");
    fs::write(version.join("version"), "123 GE-Proton11-12\n").unwrap();
    fixture.dir("steam/tools");
    let alias = fixture.path("steam/tools/Proton-GE Latest");
    symlink(&version, &alias).unwrap();
    let mut collector = collector(vec![
        candidate("shared", "proton", version.clone()),
        candidate("steam", "proton", alias.clone()),
    ]);
    collector.record(fs::canonicalize(&version).unwrap(), "steam:1", false);
    let result = collector.finish();
    let target = result
        .runners
        .iter()
        .find(|r| r.path == version.to_str().unwrap())
        .unwrap();
    assert_eq!(
        (
            target.games,
            target.alias_games,
            target.alias_for.as_deref()
        ),
        (1, 0, None)
    );
    let alias = result
        .runners
        .iter()
        .find(|r| r.path == alias.to_str().unwrap())
        .unwrap();
    assert_eq!(alias.alias_for.as_deref(), Some("GE-Proton11-12"));
    assert_eq!((alias.games, alias.alias_games), (1, 0));
}

#[test]
fn lutris_defaults_and_bottles_exclude_native_and_disabled_components() {
    let fixture = Fixture::new();
    let shared = fixture.dir("shared/GE-Wine");
    let lutris_parent = fixture.dir("lutris/wine");
    let bottles_parent = fixture.dir("bottles/runners");
    let lutris = lutris_parent.join("GE-Wine");
    let bottles = bottles_parent.join("GE-Wine");
    symlink(&shared, &lutris).unwrap();
    symlink(&shared, &bottles).unwrap();
    let dxvk = fixture.dir("bottles/dxvk/dxvk-1");
    let mut collector = collector(vec![
        candidate("shared", "wine", shared.clone()),
        candidate("lutris", "wine", lutris),
        candidate("bottles", "wine", bottles),
        candidate("bottles", "dxvk", dxvk.clone()),
    ]);
    let data = fixture.dir("lutris/data");
    let config = fixture.dir("lutris/config");
    fixture.dir("lutris/config/runners");
    fixture.dir("lutris/config/games");
    fs::write(
        config.join("runners/wine.yml"),
        "wine:\n  version: GE-Wine\n",
    )
    .unwrap();
    fs::write(config.join("games/windows.yml"), "wine: {}\n").unwrap();
    fs::write(
        config.join("games/native.yml"),
        "wine:\n  version: GE-Wine\n",
    )
    .unwrap();
    let db = Connection::open(data.join("pga.db")).unwrap();
    db.execute_batch("CREATE TABLE games (slug TEXT, configpath TEXT, runner TEXT, installed INTEGER);
                    INSERT INTO games VALUES ('windows', 'windows', 'wine', 1), ('native', 'native', 'linux', 1), ('removed', 'windows', 'wine', 0);").unwrap();
    collect_lutris_at(&mut collector, &data, &config, false).unwrap();
    let bottle = fixture.dir("bottles/bottles/one");
    fs::write(
        bottle.join("bottle.yml"),
        "Runner: GE-Wine\nDXVK: dxvk-1\nParameters:\n  dxvk: false\n",
    )
    .unwrap();
    let enabled = fixture.dir("bottles/bottles/two");
    fs::write(
        enabled.join("bottle.yml"),
        "Runner: GE-Wine\nDXVK: dxvk-1\nParameters:\n  dxvk: true\n",
    )
    .unwrap();
    collect_bottles_at(&mut collector, &fixture.path("bottles/bottles"), false).unwrap();
    let result = collector.finish();
    let wine = result
        .runners
        .iter()
        .find(|r| r.path == shared.to_str().unwrap())
        .unwrap();
    assert_eq!((wine.games, wine.bottles), (1, 2));
    assert_eq!(
        result
            .runners
            .iter()
            .find(|r| r.path == dxvk.to_str().unwrap())
            .unwrap()
            .bottles,
        1
    );
    assert!(result.warnings.is_empty());
}

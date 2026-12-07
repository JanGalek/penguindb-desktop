use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "client-test-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn installation(prefix: &Path) -> ClientInstallation {
    ClientInstallation {
        id: "first".into(),
        kind: ClientKind::BattleNet,
        name: "Battle.net".into(),
        prefix: prefix.display().to_string(),
        executable: prefix
            .join("drive_c/Program Files (x86)/Battle.net/Battle.net.exe")
            .display()
            .to_string(),
        runner_dir: "".into(),
        proton: false,
        profile_id: None,
        client_code: None,
        native: false,
        steam_shortcut: None,
    }
}
fn binding(id: &str) -> ClientGameBinding {
    ClientGameBinding {
        installation_id: id.into(),
        slug: "world-of-warcraft".into(),
        title: "World of Warcraft".into(),
        distribution: "battle_net".into(),
        product_id: Some("WoW".into()),
        game_executable: None,
        launch: Some(ClientLaunch {
            executable: "Battle.net.exe".into(),
            arguments: vec!["--exec=launch {productId}".into()],
            source_url: "https://lutris.net/api/installers/world-of-warcraft?format=json".into(),
        }),
    }
}
fn make_exe(i: &ClientInstallation) {
    let p = Path::new(&i.executable);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, "").unwrap();
}
#[test]
fn registry_multiple_shared_prefixes_and_edits() {
    let f = Fixture::new();
    let path = f.0.join("registry.json");
    let one = installation(&f.0.join("prefix"));
    let mut two = one.clone();
    two.id = "second".into();
    let mut store = ClientStore::default();
    store.upsert_installation(one.clone());
    store.upsert_installation(two);
    store.upsert_binding(binding("first"));
    store.upsert_binding(binding("second"));
    store.save_to(&path).unwrap();
    let mut loaded = ClientStore::load_from(&path).unwrap();
    assert_eq!(loaded.installations.len(), 2);
    assert_eq!(loaded.affected_bindings(&one).len(), 2);
    let mut changed = binding("second");
    changed.title = "Edited".into();
    loaded.upsert_binding(changed);
    assert_eq!(loaded.bindings.len(), 2);
    loaded.remove_installation("first");
    assert_eq!(loaded.bindings[0].title, "Edited");
    loaded.save_to(&path).unwrap();
    assert_eq!(ClientStore::load_from(&path).unwrap().bindings.len(), 1);
}
#[test]
fn plans_use_isolated_prefix_and_safe_arguments() {
    let f = Fixture::new();
    let i = installation(&f.0.join("prefix with spaces"));
    make_exe(&i);
    let profile = EnvironmentProfile {
        environment: "WINEPREFIX=/wrong\nCUSTOM=hello world".into(),
        wrappers: "gamemoderun\nmangohud".into(),
        arguments: "--arg 'value with spaces'".into(),
        ..Default::default()
    };
    let plan = command_plan(&i, &["--exec=launch WoW".into()], Some(&profile)).unwrap();
    assert_eq!(plan.program, "gamemoderun");
    assert_eq!(plan.args[0], "mangohud");
    assert_eq!(plan.args[1], "wine");
    assert_eq!(plan.args[3], "--exec=launch WoW");
    assert_eq!(plan.args[5], "value with spaces");
    assert!(plan.env.contains(&("WINEPREFIX".into(), i.prefix.clone())));
    assert!(!plan
        .env
        .iter()
        .any(|(k, v)| k == "WINEPREFIX" && v == "/wrong"));
    let mut other = i.clone();
    other.prefix = f.0.join("other").display().to_string();
    fs::create_dir_all(Path::new(&other.prefix).join("drive_c")).unwrap();
    assert!(command_plan(&other, &[], None).is_err());
}
#[test]
fn approved_recipes_require_matching_installations_and_safe_product_ids_not_game_slugs() {
    let i = installation(Path::new("/prefix"));
    let mut b = binding("first");
    assert!(can_play(&i, &b));
    b.product_id = Some("launch other".into());
    assert!(!can_play(&i, &b));
    b = binding("other");
    assert!(!can_play(&i, &b));
    b = binding("first");
    b.slug = "some-other-game".into();
    b.product_id = Some("D3".into());
    assert!(can_play(&i, &b));
    b.launch = None;
    assert!(!can_play(&i, &b));
}

#[test]
fn launch_recipe_resolves_single_arguments_and_cannot_change_the_selected_program() {
    let f = Fixture::new();
    let i = installation(&f.0.join("prefix with spaces"));
    make_exe(&i);
    let b = binding("first");
    let launch = b.launch.as_ref().unwrap();
    let args = launch.resolve(Some("D3")).unwrap();
    let plan = command_plan(&i, &args, None).unwrap();
    assert_eq!(plan.program, "wine");
    assert_eq!(
        plan.args,
        vec![i.executable.clone(), "--exec=launch D3".into()]
    );
    for product in [
        None,
        Some(""),
        Some("--exec=other"),
        Some("D3&other=1"),
        Some("../D3"),
        Some("D3 launch other"),
    ] {
        assert!(launch.resolve(product).is_err(), "{product:?}");
    }
    let mut wrong_executable = i.clone();
    wrong_executable.executable = "/prefix/Other.exe".into();
    assert!(!can_play(&wrong_executable, &b));
    let mut steam_managed = i.clone();
    steam_managed.steam_shortcut = Some("2147483648".into());
    assert!(!can_play(&steam_managed, &b));
    let mut invalid = launch.clone();
    invalid.arguments = vec!["{other}".into()];
    assert!(invalid.validate().is_err());
    invalid.arguments = vec!["{productId}\0".into()];
    assert!(invalid.validate().is_err());
    invalid.arguments = vec!["{productId}".into(); 17];
    assert!(invalid.validate().is_err());
    invalid.arguments = vec!["{productId}".into()];
    invalid.executable = "/bin/sh".into();
    assert!(invalid.validate().is_err());
    invalid.executable = "Client.exe".into();
    invalid.source_url = "file:///recipe".into();
    assert!(invalid.validate().is_err());
}

#[test]
fn saved_recipes_round_trip_and_old_bindings_do_not_gain_unreviewed_launch_arguments() {
    let f = Fixture::new();
    let path = f.0.join("registry.json");
    let store = ClientStore {
        installations: vec![installation(&f.0.join("prefix"))],
        bindings: vec![binding("first")],
    };
    store.save_to(&path).unwrap();
    let loaded = ClientStore::load_from(&path).unwrap();
    assert_eq!(loaded.bindings[0].launch, store.bindings[0].launch);
    let mut old = serde_json::to_value(&store).unwrap();
    old["bindings"][0].as_object_mut().unwrap().remove("launch");
    fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
    let loaded = ClientStore::load_from(&path).unwrap();
    assert!(loaded.bindings[0].launch.is_none());
    assert!(!can_play(&loaded.installations[0], &loaded.bindings[0]));
}
#[test]
fn discovers_only_existing_configured_client() {
    let f = Fixture::new();
    let config = f.0.join("config");
    let data = f.0.join("lutris");
    let bottles = f.0.join("bottles");
    let i = installation(&f.0.join("prefix"));
    make_exe(&i);
    fs::create_dir_all(config.join("games")).unwrap();
    fs::write(
        config.join("games/game.yml"),
        format!(
            "game:\n  prefix: '{}'\nwine:\n  version: system\n",
            i.prefix
        ),
    )
    .unwrap();
    let mut found = vec![];
    discover_at(&config, &data, &bottles, &mut found).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, ClientKind::BattleNet);
    assert_eq!(found[0].prefix, i.prefix);
    fs::remove_file(&i.executable).unwrap();
    let mut found = vec![];
    discover_at(&config, &data, &bottles, &mut found).unwrap();
    assert!(found.is_empty());
}

fn steam_shortcut(root: &Path, id: u32, executable: &Path) -> PathBuf {
    let path = root.join("userdata/123/config/shortcuts.vdf");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut data = b"\0shortcuts\0\0".to_vec();
    data.extend_from_slice(b"0\0\x02appid\0");
    data.extend_from_slice(&id.to_le_bytes());
    data.extend_from_slice(b"\x01AppName\0Battle.net Launcher.exe\0\x01Exe\0");
    data.extend_from_slice(format!("\"{}\"", executable.display()).as_bytes());
    data.extend_from_slice(b"\0\x01LaunchOptions\0gamemoderun %command%\0\x08\x08");
    fs::write(&path, data).unwrap();
    path
}

#[test]
fn steam_nonsteam_client_keeps_steam_prefix_and_external_executable_without_wine_guess() {
    let fixture = Fixture::new();
    let root = fixture.0.join("Steam");
    let id = 0x8000_0123;
    let external = installation(&fixture.0.join("Games/battlenet"));
    make_exe(&external);
    let prefix = root.join(format!("steamapps/compatdata/{id}/pfx"));
    fs::create_dir_all(prefix.join("drive_c")).unwrap();
    let shortcut = steam_shortcut(&root, id, Path::new(&external.executable));
    let mut found = Vec::new();
    discover_steam_at(&root, &mut found).unwrap();
    assert_eq!(found.len(), 1);
    let client = &found[0];
    assert_eq!(client.kind, ClientKind::BattleNet);
    assert_eq!(
        client.steam_shortcut.as_deref(),
        Some(id.to_string().as_str())
    );
    assert_eq!(
        Path::new(&client.prefix),
        fs::canonicalize(&prefix).unwrap()
    );
    assert_eq!(
        Path::new(&client.executable),
        fs::canonicalize(&external.executable).unwrap()
    );
    assert!(client.proton);
    assert!(client.runner_dir.is_empty());
    validate_steam_client_at(client, &root).unwrap();
    assert!(command_plan(client, &[], None).is_err());
    assert!(!can_play(client, &binding(&client.id)));
    let registry = fixture.0.join("clients.json");
    let store = ClientStore {
        installations: found.clone(),
        bindings: vec![],
    };
    store.save_to(&registry).unwrap();
    assert_eq!(
        ClientStore::load_from(&registry).unwrap().installations[0].steam_shortcut,
        client.steam_shortcut
    );
    let mut changed = client.clone();
    changed.executable = client.prefix.clone();
    assert!(validate_steam_client_at(&changed, &root).is_err());
    fs::remove_file(shortcut).unwrap();
    assert!(validate_steam_client_at(client, &root).is_err());
}

#[test]
fn steam_client_requires_existing_executable_and_unique_installed_prefix() {
    let fixture = Fixture::new();
    let root = fixture.0.join("Steam");
    let id = 0x8000_0123;
    let external = installation(&fixture.0.join("external"));
    make_exe(&external);
    steam_shortcut(&root, id, Path::new(&external.executable));
    let mut found = Vec::new();
    discover_steam_at(&root, &mut found).unwrap();
    assert!(found.is_empty());
    fs::create_dir_all(root.join(format!("steamapps/compatdata/{id}/pfx/drive_c"))).unwrap();
    let library = fixture.0.join("Library with spaces");
    fs::create_dir_all(library.join(format!("steamapps/compatdata/{id}/pfx/drive_c"))).unwrap();
    fs::write(
        root.join("steamapps/libraryfolders.vdf"),
        format!(
            "\"libraryfolders\" {{ \"1\" {{ \"path\" \"{}\" }} }}",
            library.display()
        ),
    )
    .unwrap();
    assert!(discover_steam_at(&root, &mut found).is_err());
    fs::remove_file(root.join("steamapps/libraryfolders.vdf")).unwrap();
    fs::remove_file(external.executable).unwrap();
    discover_steam_at(&root, &mut found).unwrap();
    assert!(found.is_empty());
}

#[test]
#[ignore = "Reads local Steam shortcuts and client installations without launching or modifying them"]
fn local_steam_client_discovery() {
    let clients = discover().unwrap();
    for client in clients
        .iter()
        .filter(|client| client.steam_shortcut.is_some())
    {
        println!(
            "Detected {} · Steam shortcut {} · managed by Steam",
            client.kind.label(),
            client.steam_shortcut.as_deref().unwrap()
        );
    }
    assert!(clients
        .iter()
        .any(|client| client.kind == ClientKind::BattleNet && client.steam_shortcut.is_some()));
}

#[test]
fn epic_manifests_require_real_executable_in_same_prefix() {
    let f = Fixture::new();
    let prefix = f.0.join("prefix");
    let mut i = installation(&prefix);
    i.kind = ClientKind::EpicGames;
    let manifests = prefix.join("drive_c/ProgramData/Epic/EpicGamesLauncher/Data/Manifests");
    let game = prefix.join("drive_c/Games/Example");
    fs::create_dir_all(&manifests).unwrap();
    fs::create_dir_all(&game).unwrap();
    fs::write(game.join("Game.exe"), "").unwrap();
    fs::write(manifests.join("good.item"), r#"{"DisplayName":"Example","CatalogItemId":"catalog123","InstallLocation":"C:\\Games\\Example","LaunchExecutable":"Game.exe","bIsIncompleteInstall":false}"#).unwrap();
    fs::write(manifests.join("pending.item"), r#"{"DisplayName":"Pending","InstallLocation":"C:\\Games\\Example","LaunchExecutable":"Game.exe","bIsIncompleteInstall":true}"#).unwrap();
    let found = discover_games(&i).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "Example");
    assert_eq!(found[0].catalog_item_id.as_deref(), Some("catalog123"));
    assert_eq!(found[0].install_path, game.display().to_string());
}

#[test]
fn malformed_epic_manifests_are_reported_with_filename() {
    let f = Fixture::new();
    let prefix = f.0.join("prefix");
    let mut i = installation(&prefix);
    i.kind = ClientKind::EpicGames;
    let manifests = prefix.join("drive_c/ProgramData/Epic/EpicGamesLauncher/Data/Manifests");
    let game = prefix.join("drive_c/Games/Example");
    fs::create_dir_all(&manifests).unwrap();
    fs::create_dir_all(&game).unwrap();
    let bad = manifests.join("bad.item");
    for (json, reason) in [
        ("{", "EOF"),
        ("[]", "JSON object"),
        (r#"{"bIsIncompleteInstall":"yes"}"#, "boolean"),
        (
            r#"{"InstallLocation":"C:\\Games\\Example","LaunchExecutable":"Game.exe"}"#,
            "DisplayName",
        ),
        (
            r#"{"DisplayName":"Escape","InstallLocation":"C:\\Games\\..\\outside","LaunchExecutable":"Game.exe"}"#,
            "InstallLocation",
        ),
        (
            r#"{"DisplayName":"Missing","InstallLocation":"C:\\Games\\Example","LaunchExecutable":"missing.exe"}"#,
            "executable",
        ),
    ] {
        fs::write(&bad, json).unwrap();
        let error = discover_games(&i).unwrap_err();
        assert!(
            error.contains("bad.item") && error.contains(reason),
            "{error}"
        );
    }
    fs::write(&bad, vec![b' '; 1024 * 1024 + 1]).unwrap();
    assert!(discover_games(&i).unwrap_err().contains("1 MiB"));
    fs::remove_file(bad).unwrap();
    assert!(discover_games(&i).unwrap().is_empty());
}

#[test]
fn absent_epic_manifests_and_other_clients_are_empty() {
    let f = Fixture::new();
    let mut i = installation(&f.0.join("prefix"));
    assert!(discover_games(&i).unwrap().is_empty());
    i.kind = ClientKind::EpicGames;
    fs::create_dir_all(Path::new(&i.prefix).join("drive_c")).unwrap();
    assert!(discover_games(&i).unwrap().is_empty());
}

#[test]
fn nonzero_client_exit_is_reported() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let mut i = installation(&f.0.join("prefix"));
    make_exe(&i);
    let runner = f.0.join("runner");
    fs::create_dir_all(runner.join("bin")).unwrap();
    let wine = runner.join("bin/wine");
    fs::write(&wine, "#!/bin/sh\nexit 7\n").unwrap();
    fs::set_permissions(&wine, fs::Permissions::from_mode(0o700)).unwrap();
    i.runner_dir = runner.display().to_string();
    let error = open_client(&i, None).unwrap_err();
    assert!(error.contains('7'), "{error}");
}

#[tokio::test]
async fn installer_never_reuses_existing_prefix() {
    let f = Fixture::new();
    let folder = f.0.join("install");
    let prefix = folder.join("prefix");
    fs::create_dir_all(&prefix).unwrap();
    fs::write(prefix.join("keep"), "untouched").unwrap();
    let installer = f.0.join("setup.exe");
    fs::write(&installer, "").unwrap();
    let result = install_client(
        ClientKind::EaApp,
        installer.display().to_string(),
        String::new(),
        false,
        false,
        folder.display().to_string(),
        None,
    )
    .await;
    assert!(matches!(result, Err(error) if error.contains("existing prefix")));
    assert_eq!(
        fs::read_to_string(prefix.join("keep")).unwrap(),
        "untouched"
    );
}

#[test]
fn discovers_bottle_using_its_configured_runner() {
    let f = Fixture::new();
    let bottles = f.0.join("bottles");
    let prefix = bottles.join("bottles/work");
    let i = installation(&prefix);
    make_exe(&i);
    fs::write(prefix.join("bottle.yml"), "Name: Work\nRunner: soda-1\n").unwrap();
    fs::create_dir_all(bottles.join("runners/soda-1/bin")).unwrap();
    fs::write(bottles.join("runners/soda-1/bin/wine"), "").unwrap();
    let mut found = Vec::new();
    discover_at(
        &f.0.join("config"),
        &f.0.join("lutris"),
        &bottles,
        &mut found,
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].runner_dir,
        bottles.join("runners/soda-1").display().to_string()
    );
}

#[test]
fn proton_plan_uses_only_registered_compatibility_data() {
    let f = Fixture::new();
    let prefix = f.0.join("compat/pfx");
    let mut i = installation(&prefix);
    make_exe(&i);
    let runner = f.0.join("proton-build");
    fs::create_dir_all(&runner).unwrap();
    fs::write(runner.join("proton"), "").unwrap();
    i.proton = true;
    i.runner_dir = runner.display().to_string();
    let profile = EnvironmentProfile {
        environment: "WINEPREFIX=/wrong\nSTEAM_COMPAT_DATA_PATH=/wrong".into(),
        ..Default::default()
    };
    let steam = f.0.join("steam");
    let plan = command_plan_with_steam(&i, &[], Some(&profile), || Some(steam.clone())).unwrap();
    assert_eq!(plan.program, runner.join("proton").display().to_string());
    assert_eq!(plan.args[0], "run");
    assert!(plan.env.contains(&(
        "STEAM_COMPAT_DATA_PATH".into(),
        f.0.join("compat").display().to_string()
    )));
    assert!(plan.env.contains(&(
        "STEAM_COMPAT_CLIENT_INSTALL_PATH".into(),
        steam.display().to_string()
    )));
    assert!(!plan
        .env
        .iter()
        .any(|(key, value)| key == "WINEPREFIX" || value == "/wrong"));
}

#[test]
fn custom_catalogue_and_legacy_registry_round_trip() {
    let f = Fixture::new();
    let path = f.0.join("registry.json");
    let mut custom = installation(&f.0.join("prefix"));
    custom.kind = ClientKind::Custom;
    custom.client_code = Some("example_store".into());
    let store = ClientStore {
        installations: vec![custom],
        bindings: vec![],
    };
    store.save_to(&path).unwrap();
    let read = ClientStore::load_from(&path).unwrap();
    assert_eq!(read.installations[0].catalogue_code(), "example_store");
    assert_eq!(ClientKind::parse("gog_galaxy"), Some(ClientKind::GogGalaxy));
    assert_eq!(ClientKind::parse("itch"), Some(ClientKind::Itch));
    let mut bad = read.clone();
    bad.installations[0].client_code = Some("bad;command".into());
    assert!(bad.save_to(&path).is_err());
    let old = installation(&f.0.join("old-prefix"));
    let mut json = serde_json::to_value(ClientStore {
        installations: vec![old],
        bindings: vec![],
    })
    .unwrap();
    let fields = json["installations"][0].as_object_mut().unwrap();
    fields.remove("clientCode");
    fields.remove("native");
    fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
    let old = ClientStore::load_from(&path).unwrap();
    assert_eq!(old.installations[0].catalogue_code(), "battle_net");
    assert!(!old.installations[0].native);
}

#[test]
fn native_client_launch_is_structured_and_does_not_use_wine() {
    let f = Fixture::new();
    let executable = f.0.join("native app");
    fs::write(&executable, "#!/bin/sh\nprintf '%s' \"$1\" > result\n").unwrap();
    let mut i = installation(&f.0.join("unused"));
    i.kind = ClientKind::Custom;
    i.client_code = Some("example_store".into());
    i.native = true;
    i.prefix.clear();
    i.executable = executable.display().to_string();
    let profile = EnvironmentProfile {
        wrappers: "env".into(),
        arguments: "'literal ; $(touch injected)'".into(),
        ..Default::default()
    };
    assert!(command_plan(&i, &[], Some(&profile)).is_err());
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let plan = command_plan(&i, &[], Some(&profile)).unwrap();
    assert_eq!(plan.program, "env");
    assert_eq!(
        plan.args,
        vec![i.executable.clone(), "literal ; $(touch injected)".into()]
    );
    assert!(!plan
        .env
        .iter()
        .any(|(key, _)| key == "WINEPREFIX" || key.starts_with("STEAM_COMPAT_")));
    open_client(&i, Some(&profile)).unwrap();
    assert_eq!(
        fs::read_to_string(f.0.join("result")).unwrap(),
        "literal ; $(touch injected)"
    );
    assert!(!f.0.join("injected").exists());
    i.proton = true;
    assert!(command_plan(&i, &[], None).is_err());
    i.proton = false;
    i.runner_dir = f.0.display().to_string();
    assert!(command_plan(&i, &[], None).is_err());
    i.runner_dir.clear();
    i.kind = ClientKind::BattleNet;
    i.client_code = None;
    assert!(command_plan(&i, &[], None).is_err());
}

#[tokio::test]
async fn native_installation_is_not_run_as_a_windows_installer() {
    let error = match install_client(
        ClientKind::Itch,
        String::new(),
        String::new(),
        false,
        true,
        String::new(),
        None,
    )
    .await
    {
        Err(error) => error,
        Ok(_) => panic!("native installation unexpectedly succeeded"),
    };
    assert!(error.contains("native"));
}

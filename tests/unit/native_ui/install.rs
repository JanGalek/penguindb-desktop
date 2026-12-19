use super::*;

#[test]
fn limits_installer_and_program_paths_to_supported_file_types() {
    assert!(supported_windows_file("/tmp/setup.EXE"));
    assert!(supported_windows_file("/tmp/game.msi"));
    assert!(supported_windows_file("/tmp/game.bat"));
    assert!(supported_windows_file("/tmp/game.lnk"));
    assert!(!supported_windows_file("/tmp/script.sh"));
    assert!(!supported_windows_file("/tmp/game"));
}

#[test]
fn folder_and_launcher_ids_do_not_contain_path_separators() {
    assert_eq!(folder_name("../A: Game"), ".. A Game");
    assert_eq!(game_id("My Cool Game"), "my-cool-game");
    assert_eq!(game_id("!!!"), "installed-game");
    assert!(game_id(&"long ".repeat(20)).len() <= 40);
}

#[test]
fn prefixnest_install_and_registration_use_cli_and_allow_retry() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().unwrap();
    let cli = temp.path().join("prefixnest");
    let calls = temp.path().join("calls");
    let app = temp.path().join("registered");
    std::fs::write(
        &cli,
        r#"#!/bin/sh
printf '%s\n' "$*" >> "$CALLS"
if [ "$1" = quickstart ]; then
    printf '{"prefix":"my-game","path":"/tmp/my-game","candidates":["Game Dir/game.exe"]}'
elif [ "$1 $2" = "app list" ]; then
    if [ -f "$APP" ]; then
        printf '[{"name":"my-game","prefix":"my-game","exe":"Game Dir/game.exe"}]'
    else
        printf '[]'
    fi
elif [ "$1 $2" = "app add" ]; then
    touch "$APP"
    printf '{}'
else
    exit 1
fi
"#,
    )
    .unwrap();
    std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
    let env = vec![
        ("CALLS".to_owned(), calls.display().to_string()),
        ("APP".to_owned(), app.display().to_string()),
    ];
    let run = |args| super::super::prefixnest::run_json_binary(&cli, args, &env);
    let result =
        prefixnest_quickstart("my-game", "my-wine", Path::new("/tmp/setup file.exe"), run).unwrap();
    assert_eq!(result.prefix, "my-game");
    assert_eq!(result.candidates, ["Game Dir/game.exe"]);
    register_prefixnest_app_using(&result.prefix, Path::new(&result.candidates[0]), run).unwrap();
    register_prefixnest_app_using(&result.prefix, Path::new(&result.candidates[0]), run).unwrap();
    assert!(register_prefixnest_app_using(&result.prefix, Path::new("other.exe"), run).is_err());
    let calls = std::fs::read_to_string(calls).unwrap();
    assert!(calls.contains("quickstart my-game --source my-wine --installer /tmp/setup file.exe"));
    assert_eq!(
        calls
            .lines()
            .filter(|line| line.starts_with("app add "))
            .count(),
        1
    );
}

#[test]
fn prefixnest_rejects_mismatched_results_and_data_directory_profile_changes() {
    let result = prefixnest_quickstart("game", "wine", Path::new("setup.exe"), |_| {
        Ok(serde_json::json!({"prefix":"other", "path":"/tmp/prefix", "candidates":[]}))
    });
    assert!(result.err().unwrap().contains("different prefix"));
    assert!(validate_prefixnest_profile(&[("XDG_DATA_HOME".into(), "/other".into())]).is_err());
    assert!(validate_prefixnest_profile(&[("DXVK_HUD".into(), "1".into())]).is_ok());
    assert!(!valid_prefixnest_name("../game"));
    assert!(valid_prefixnest_name("game-1"));
}

#[test]
fn failed_prefixnest_install_marks_snapshot_stale_for_recovery() {
    let mut state = State::default();
    state.running = true;
    state
        .tx
        .send(Task::PrefixNestInstaller(Err("installer failed".into())))
        .unwrap();
    assert!(state.poll());
    assert!(!state.running);
    assert!(state.notice.unwrap().is_err());
}

#[test]
fn prefixnest_launch_preserves_executable_path_and_game_arguments() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let cli = temp.path().join("prefix nest");
    let result = temp.path().join("args");
    std::fs::write(&cli, "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$RESULT\"\n").unwrap();
    std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
    let command = format!("{} --windowed", prefixnest_launch_command(&cli, "game-1"));
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(command)
        .env("RESULT", &result)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(
        std::fs::read_to_string(result).unwrap(),
        "app\nrun\ngame-1\n--\n--windowed\n"
    );
}

fn recommendation() -> ReportRecommendation {
    ReportRecommendation {
        game: crate::matching::MatchedGame {
            slug: "my-game".into(),
            title: "My Game".into(),
            cover: None,
            report_count: 1,
            rating: None,
        },
        runner: "GE-Proton9".into(),
        launch_options: "DXVK_HUD=1 mangohud %command% -windowed".into(),
        winetricks: "corefonts vcrun2022".into(),
        components: vec![],
    }
}

#[test]
fn structured_report_only_selects_verbs_and_ignores_legacy_duplicates() {
    let mut recommendation = recommendation();
    recommendation.components = vec![
        super::super::report::InstalledComponent {
            method: "winetricks".into(),
            name: "d3dx9".into(),
            note: None,
        },
        super::super::report::InstalledComponent {
            method: "protontricks".into(),
            name: "vcrun2022".into(),
            note: Some("needed".into()),
        },
        super::super::report::InstalledComponent {
            method: "manual".into(),
            name: "manual.exe".into(),
            note: None,
        },
        super::super::report::InstalledComponent {
            method: "package".into(),
            name: "mesa".into(),
            note: None,
        },
    ];
    let mut state = State::default();
    state
        .prepare_report("My Game".into(), recommendation)
        .unwrap();
    let draft = state.report.as_ref().unwrap();
    assert!(!draft.use_winetricks);
    assert_eq!(draft.verbs, "d3dx9 vcrun2022");
    let sources = Ok(vec![super::super::prefixnest::InstallSource {
        name: "wine".into(),
        kind: "wine".into(),
    }]);
    assert_eq!(
        component_install(draft, Some(&sources), "wine")
            .unwrap()
            .verbs,
        ["d3dx9", "vcrun2022"]
    );
}

#[test]
fn report_install_requires_review_and_does_not_replace_active_work() {
    let mut state = State::default();
    state
        .prepare_report("My Game".into(), recommendation())
        .unwrap();
    let draft = state.report.as_ref().unwrap();
    assert!(!draft.use_profile);
    assert!(!draft.use_winetricks);
    assert_eq!(draft.profile.as_ref().unwrap().environment, "DXVK_HUD=1");
    assert!(state.prefixnest_source.is_empty());
    state.running = true;
    assert!(state
        .prepare_report("Other".into(), recommendation())
        .is_err());
    assert_eq!(state.title, "My Game");
}

#[test]
fn installed_report_game_is_queued_for_catalogue_linking() {
    let mut state = State::default();
    state
        .prepare_report("My Game".into(), recommendation())
        .unwrap();
    state.installed_report_game = Some(recommendation().game);
    state
        .tx
        .send(Task::Added(Ok(AddResult {
            message: "Added".into(),
            assignment: None,
            id: "installed-game".into(),
        })))
        .unwrap();
    state.poll();
    assert!(state.report.is_none());
    let (id, game) = state.pending_match.unwrap();
    assert_eq!(id, "installed-game");
    assert_eq!(game.slug, "my-game");
}

#[test]
fn report_components_require_safe_verbs_and_proton_details() {
    let mut state = State::default();
    state
        .prepare_report("My Game".into(), recommendation())
        .unwrap();
    let mut draft = state.report.take().unwrap();
    let sources = Ok(vec![super::super::prefixnest::InstallSource {
        name: "proton".into(),
        kind: "proton".into(),
    }]);
    assert!(component_install(&draft, Some(&sources), "proton").is_err());
    draft.steam_app_id = "123".into();
    draft.proton_version = "GE-Proton9".into();
    let selection = component_install(&draft, Some(&sources), "proton").unwrap();
    assert_eq!(selection.verbs, ["corefonts", "vcrun2022"]);
    assert_eq!(selection.proton, Some((123, "GE-Proton9".into())));
    draft.verbs = "corefonts --force".into();
    assert!(component_install(&draft, Some(&sources), "proton").is_err());
    draft.verbs = "corefonts; rm".into();
    assert!(component_install(&draft, Some(&sources), "proton").is_err());
}

#[test]
fn report_components_are_installed_before_game_and_failures_stop_flow() {
    let components = ComponentInstall {
        verbs: vec!["corefonts".into(), "vcrun2022".into()],
        proton: Some((123, "GE-Proton9".into())),
    };
    let mut calls = Vec::new();
    let result = prefixnest_install_with_components(
        "game",
        "source",
        Path::new("/tmp/setup.exe"),
        &components,
        |args| {
            calls.push(args);
            match calls.len() {
                1 => Ok(serde_json::json!({"prefix":"game", "path":"/tmp/game"})),
                2 => Ok(serde_json::json!({"target":"game"})),
                3 => Ok(serde_json::json!({"prefix":"game", "candidates":["Game/game.exe"]})),
                _ => panic!("unexpected command"),
            }
        },
    )
    .unwrap();
    assert_eq!(result.candidates, ["Game/game.exe"]);
    assert_eq!(
        calls[0],
        ["quickstart", "game", "--source", "source", "--prefix-only"].map(OsString::from)
    );
    assert_eq!(
        calls[1],
        [
            "prefix",
            "install",
            "game",
            "--steam-app-id",
            "123",
            "--proton-version",
            "GE-Proton9",
            "corefonts",
            "vcrun2022"
        ]
        .map(OsString::from)
    );
    assert_eq!(
        calls[2],
        ["app", "install", "game", "/tmp/setup.exe"].map(OsString::from)
    );

    let mut count = 0;
    let result = prefixnest_install_with_components(
        "game",
        "source",
        Path::new("/tmp/setup.exe"),
        &components,
        |_| {
            count += 1;
            if count == 1 {
                Ok(serde_json::json!({"prefix":"game", "path":"/tmp/game"}))
            } else {
                Err("tool failed".into())
            }
        },
    );
    assert_eq!(count, 2);
    assert!(result
        .err()
        .unwrap()
        .contains("game installer was not started"));
}

use super::*;

#[test]
fn parses_profile_setup_and_rejects_bad_variables() {
    let profile = EnvironmentProfile {
        environment: "DXVK_HUD=fps,gpuload\nCUSTOM=value=with=equals".into(),
        wrappers: "gamemoderun\nmangohud".into(),
        arguments: "-windowed".into(),
        ..Default::default()
    };
    let setup = ProfileStore::setup(&profile, "123").unwrap();
    assert_eq!(
        setup.env,
        [
            ("DXVK_HUD".into(), "fps,gpuload".into()),
            ("CUSTOM".into(), "value=with=equals".into())
        ]
    );
    assert_eq!(setup.wrappers, ["gamemoderun", "mangohud"]);
    assert_eq!(setup.args, "-windowed");

    let invalid = EnvironmentProfile {
        environment: "9INVALID=value".into(),
        ..Default::default()
    };
    assert!(ProfileStore::setup(&invalid, "123").is_err());
}

#[test]
fn rejects_duplicate_variables_and_reserved_command_marker() {
    let duplicate = EnvironmentProfile {
        environment: "A=1\nA=2".into(),
        ..Default::default()
    };
    assert!(ProfileStore::setup(&duplicate, "123").is_err());
    let reserved = EnvironmentProfile {
        arguments: "%command% -windowed".into(),
        ..Default::default()
    };
    assert!(ProfileStore::setup(&reserved, "123").is_err());
}

#[test]
fn imports_report_launch_options_as_a_native_profile() {
    let profile = ProfileStore::from_launch_options(
        "DXVK_ASYNC=1 gamescope -f -- gamemoderun %command% -launch 'two words'",
        "report-1".into(),
        "Example (GE-Proton)".into(),
    )
    .unwrap();

    assert_eq!(profile.environment, "DXVK_ASYNC=1");
    assert_eq!(profile.wrappers, "gamescope -f --\ngamemoderun");
    assert_eq!(profile.arguments, "-launch 'two words'");
}

#[test]
fn parses_quoted_environment_values_and_keeps_nonleading_assignments_as_args() {
    let profile = ProfileStore::from_launch_options(
        "APP_NAME=\"Example Game\" gamemoderun EXTRA=value %command%",
        "report-2".into(),
        "Example".into(),
    )
    .unwrap();

    assert_eq!(profile.environment, "APP_NAME=Example Game");
    assert_eq!(profile.wrappers, "gamemoderun");
    assert_eq!(profile.arguments, "EXTRA=value");
}

use super::*;

#[test]
fn steam_profile_overrides_environment_and_preserves_existing_options() {
    let setup = crate::apply::Setup {
        id: "123".into(),
        env: vec![
            ("DXVK_HUD".into(), "fps,gpuload".into()),
            ("MODE".into(), "new".into()),
        ],
        wrappers: vec!["mangohud".into()],
        args: "-windowed".into(),
    };
    assert_eq!(
        steam_options("MODE=old gamemoderun %command% -old", &setup),
        "DXVK_HUD=fps,gpuload MODE=new gamemoderun mangohud %command% -old -windowed"
    );
}

#[test]
fn steam_profile_quotes_values_and_does_not_duplicate_existing_entries() {
    let setup = crate::apply::Setup {
        id: "123".into(),
        env: vec![("CUSTOM".into(), "two words".into())],
        wrappers: vec!["gamemoderun".into()],
        args: "-safe".into(),
    };
    assert_eq!(
        steam_options("CUSTOM='two words' gamemoderun %command% -safe", &setup),
        "CUSTOM='two words' gamemoderun %command% -safe"
    );
}

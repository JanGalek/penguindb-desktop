use super::*;

fn request(runner_dir: &str, proton: bool) -> InstallRequest {
    InstallRequest {
        installer: String::new(),
        runner_dir: runner_dir.into(),
        proton,
        folder: "/tmp/penguin test/game".into(),
        env: vec![
            ("WINEPREFIX".into(), "/old".into()),
            ("A".into(), "1".into()),
        ],
    }
}

#[test]
fn system_wine_gets_its_own_prefix() {
    let p = plan(&request("", false)).unwrap();
    assert_eq!(p.runner_command, "wine");
    assert_eq!(p.drive_c, "/tmp/penguin test/game/prefix/drive_c");
    assert!(p
        .env
        .contains(&("WINEPREFIX".into(), "/tmp/penguin test/game/prefix".into())));
    assert_eq!(p.env.iter().filter(|(k, _)| k == "WINEPREFIX").count(), 1);
    assert!(p.env.contains(&("A".into(), "1".into())));
}

#[test]
fn missing_proton_is_reported() {
    assert!(plan(&request("/nonexistent", true)).is_err());
    assert!(plan(&InstallRequest {
        folder: " ".into(),
        ..request("", false)
    })
    .is_err());
}

#[test]
fn quotes_paths() {
    assert_eq!(quote("/a b/c"), "'/a b/c'");
    assert_eq!(quote("it's"), r"'it'\''s'");
}

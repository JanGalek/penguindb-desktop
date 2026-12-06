use super::*;

#[test]
fn game_editor_parses_environment_and_wrapper_lines() {
    let editor = GameEditor {
        game: CustomGame::default(),
        env: "WINEPREFIX=/games/prefix\nAPP_ARGS=one=two".into(),
        wrappers: "gamemoderun\n mangohud ".into(),
        index: None,
        error: None,
    };

    let game = parse_game(&editor).unwrap();
    assert_eq!(
        game.env,
        vec![
            ("WINEPREFIX".into(), "/games/prefix".into()),
            ("APP_ARGS".into(), "one=two".into())
        ]
    );
    assert_eq!(game.wrappers, vec!["gamemoderun", "mangohud"]);
}

#[test]
fn game_editor_rejects_malformed_environment_lines() {
    let editor = GameEditor {
        game: CustomGame::default(),
        env: "WINEPREFIX=/games/prefix\nNOT_AN_ASSIGNMENT".into(),
        wrappers: String::new(),
        index: None,
        error: None,
    };

    assert!(parse_game(&editor)
        .err()
        .is_some_and(|error| error.contains("KEY=VALUE")));
}

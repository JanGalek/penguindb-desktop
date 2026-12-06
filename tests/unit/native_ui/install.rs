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

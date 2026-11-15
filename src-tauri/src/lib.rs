mod api;
mod apply;
mod vdf;
mod launchers;
mod runners;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![api::api_get, api::api_post, launchers::scan_launchers,
            apply::steam_status,
            apply::apply_steam,
            apply::apply_lutris,
            apply::apply_heroic,
            apply::launch_game,
            apply::read_setup,
            runners::list_runners,
            runners::install_runner,
            runners::remove_runner
        ])
        .run(tauri::generate_context!())
        .expect("error while running PenguinDB");
}

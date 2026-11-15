mod api;
mod apply;
mod custom;
mod installer;
mod system;
mod vdf;
mod launchers;
mod runners;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![api::api_get, api::api_post, api::api_put, api::api_delete, launchers::scan_launchers,
            apply::steam_status,
            apply::apply_steam,
            apply::apply_lutris,
            apply::set_lutris_runner,
            apply::set_heroic_runner,
            apply::apply_heroic,
            apply::launch_game,
            custom::custom_list,
            installer::run_installer,
            installer::prefix_tool,
            custom::custom_save,
            custom::custom_delete,
            custom::apply_custom,
            apply::read_setup,
            system::system_info,
            system::open_url,
            runners::list_runners,
            runners::install_runner,
            runners::remove_runner
        ])
        .run(tauri::generate_context!())
        .expect("error while running PenguinDB");
}

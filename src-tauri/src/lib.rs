mod api;
mod apply;
#[cfg(feature = "native-ui")]
mod credentials;
mod custom;
mod folder_picker;
mod installer;
mod launchers;
mod matching;
mod performance;
mod profiles;
mod runner_migration;
mod runner_usage;
mod runners;
mod system;
mod vdf;

#[cfg(feature = "native-ui")]
pub mod native_ui;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![
            api::api_get,
            api::api_post,
            api::api_put,
            api::api_delete,
            launchers::scan_launchers,
            apply::steam_status,
            apply::apply_steam,
            apply::apply_lutris,
            apply::set_lutris_runner,
            apply::set_heroic_runner,
            apply::apply_heroic,
            apply::launch_game,
            apply::stop_flatpak_steam,
            custom::custom_list,
            installer::run_installer,
            installer::prefix_tool,
            custom::custom_save,
            custom::custom_delete,
            custom::apply_custom,
            apply::read_setup,
            system::system_info,
            system::open_url,
            system::is_flatpak,
            system::is_copr_build,
            performance::performance_status,
            performance::performance_plan,
            performance::check_performance_updates,
            performance::install_performance_tools,
            runners::list_runners,
            runner_usage::runner_usage,
            runners::install_runner,
            runners::inspect_runner,
            runners::remove_runner,
            runner_migration::scan_runner_migration,
            runner_migration::separate_shared_runners,
            runner_migration::runner_storage_path,
            runner_migration::change_runner_storage,
            runner_migration::migrate_runners,
            folder_picker::browse_runner_folders,
            folder_picker::create_runner_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running PenguinDB");
}

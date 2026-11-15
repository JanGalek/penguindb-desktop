mod api;
mod launchers;
mod runners;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![api::api_get, launchers::scan_launchers,
            runners::list_runners,
            runners::ge_proton_releases,
            runners::install_runner,
            runners::remove_runner
        ])
        .run(tauri::generate_context!())
        .expect("error while running PenguinDB");
}

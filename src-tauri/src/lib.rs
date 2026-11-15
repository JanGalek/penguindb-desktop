mod api;
mod launchers;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![api::api_get, launchers::scan_launchers])
        .run(tauri::generate_context!())
        .expect("error while running PenguinDB");
}

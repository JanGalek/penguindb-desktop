fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "PenguinDB",
        options,
        Box::new(|context| {
            Ok(Box::new(penguindb_desktop_lib::native_ui::NativeApp::new(
                context,
            )))
        }),
    )
}

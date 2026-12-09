fn main() -> eframe::Result {
    let links = match penguindb_desktop_lib::desktop_protocol::start(std::env::args()) {
        Ok(Some(links)) => links,
        Ok(None) => return Ok(()),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../icons/icon.png"))
                    .expect("the bundled application icon must be a valid PNG"),
            )
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "PenguinDB",
        options,
        Box::new(move |context| {
            links.attach_repaint(&context.egui_ctx);
            let mut app = penguindb_desktop_lib::native_ui::NativeApp::new(context);
            app.set_desktop_links(links);
            Ok(Box::new(app))
        }),
    )
}

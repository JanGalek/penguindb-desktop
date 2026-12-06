use super::*;

#[test]
fn library_cards_bound_loading_artwork_titles_and_action_rows() {
    for width in [240.0, 300.0] {
        let context = egui::Context::default();
        crate::native_ui::configure_style(&context);
        let mut covers = CoverArt::default();
        let mut rect = egui::Rect::NOTHING;
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 700.0),
                )),
                time: Some(1.0),
                ..Default::default()
            },
            |ui| {
                rect = LibraryCard {
                    title: "A launcher game with a long name",
                    game_id: "fixture",
                    cover: None,
                    loading_cover: true,
                    cover_error: None,
                }
                .show(ui, &mut covers, width, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let _ = ui.button("Play");
                        ui.label("Installed");
                    });
                    ui.label("Environment profile");
                    ui.horizontal_wrapped(|ui| {
                        let _ = ui.button("Match");
                        let _ = ui.button("Link manually");
                    });
                })
                .response
                .rect;
            },
        );
        let spinner = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Path(path) if path.points.len() >= 8 => {
                Some(egui::Rect::from_points(&path.points))
            }
            _ => None,
        });
        let title = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(label) if label.galley.text().starts_with("A launcher game") => {
                Some(label.galley.rect.translate(label.pos.to_vec2()))
            }
            _ => None,
        });
        output.drop_without_applying_deltas();
        assert!(rect.width() <= width + 0.1);
        assert!(rect.contains_rect(spinner.expect("API cover lookup must remain visibly loading")));
        let title = title.expect("The title must remain visible");
        assert!(
            (title.left() - rect.left() - 12.0).abs() < 0.1,
            "Titles must align to the body inset"
        );
        assert!(title.right() <= rect.right() - 11.0);
    }
}

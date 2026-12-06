use super::*;

fn games() -> Vec<LibraryGame> {
    [(true, false), (true, true), (false, false)]
        .into_iter()
        .enumerate()
        .map(|(index, (installed, nonsteam))| {
            let mut game = LibraryGame::new(index.to_string(), "Game".into(), installed, None);
            game.nonsteam = nonsteam;
            game
        })
        .collect()
}

fn labels(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(label) => Some((
                label.galley.text().to_string(),
                label.galley.rect.translate(label.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn filters_stay_bounded_and_steam_controls_are_hidden_for_other_launchers() {
    for width in [280.0, 360.0, 600.0, 1000.0] {
        for steam in [false, true] {
            let context = egui::Context::default();
            crate::native_ui::configure_style(&context);
            let mut installed = true;
            let mut source = SteamFilter::NonSteam;
            let mut query = String::new();
            let mut rect = egui::Rect::NOTHING;
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 600.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    rect = library_filters(
                        ui,
                        &games(),
                        steam,
                        &mut installed,
                        &mut source,
                        &mut query,
                    )
                    .response
                    .rect;
                },
            );
            let labels = labels(&output);
            output.drop_without_applying_deltas();
            assert!(rect.right() <= width + 0.1, "Filters overflowed: {rect:?}");
            assert_eq!(labels.iter().any(|(text, _)| text == "Non-Steam"), steam);
            let installed = if steam {
                "Installed · 1"
            } else {
                "Installed · 2"
            };
            assert!(labels.iter().any(|(text, _)| text == installed));
            assert!(labels.iter().any(|(text, _)| text == "Search games…"));
            let status = labels.iter().find(|(text, _)| text == installed).unwrap().1;
            let search = labels
                .iter()
                .find(|(text, _)| text == "Search games…")
                .unwrap()
                .1;
            if width >= 1000.0 {
                assert!(search.left() > status.right());
                assert!((search.top() - status.top()).abs() < 16.0);
            } else {
                assert!(search.top() > status.bottom());
            }
        }
    }
}

#[test]
fn changing_source_updates_counts_and_search_and_installation_still_work() {
    let context = egui::Context::default();
    crate::native_ui::configure_style(&context);
    let mut installed = true;
    let mut source = SteamFilter::All;
    let mut query = String::new();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 600.0));
    let mut draw = |events| {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                library_filters(ui, &games(), true, &mut installed, &mut source, &mut query);
            },
        );
        let labels = labels(&output);
        output.drop_without_applying_deltas();
        (labels, installed, source, query.clone())
    };
    let click = |pos, pressed| {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    };
    let (labels, _, _, _) = draw(vec![]);
    let pos = labels
        .iter()
        .find(|(text, _)| text == "Non-Steam")
        .unwrap()
        .1
        .center();
    draw(click(pos, true));
    let (labels, _, source, _) = draw(click(pos, false));
    assert!(source == SteamFilter::NonSteam);
    assert!(labels.iter().any(|(text, _)| text == "Installed · 1"));
    assert!(labels.iter().any(|(text, _)| text == "Not installed · 0"));
    let pos = labels
        .iter()
        .find(|(text, _)| text == "Not installed · 0")
        .unwrap()
        .1
        .center();
    draw(click(pos, true));
    let (labels, installed, _, _) = draw(click(pos, false));
    assert!(!installed);
    let pos = labels
        .iter()
        .find(|(text, _)| text == "Search games…")
        .unwrap()
        .1
        .center();
    draw(click(pos, true));
    draw(click(pos, false));
    let (_, _, source, query) = draw(vec![egui::Event::Text("shortcut".into())]);
    assert_eq!(query, "shortcut");
    assert!(source == SteamFilter::NonSteam);
}

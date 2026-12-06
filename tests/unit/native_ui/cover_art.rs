use super::{fit_size, validate_cover_url, validate_local_cover_path};
use eframe::egui::{self, vec2};

#[test]
fn decoded_artwork_provides_a_small_blurred_backdrop_without_another_request() {
    let source = image::RgbaImage::from_fn(128, 192, |x, _| {
        if x % 2 == 0 {
            image::Rgba([255, 0, 0, 255])
        } else {
            image::Rgba([0, 0, 255, 255])
        }
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(source)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let decoded = super::decode_cover(bytes.into_inner()).unwrap();
    let [width, height] = decoded.backdrop.resolution();
    assert!(width <= 96 && height <= 96);
    let pixel = decoded.backdrop[(width / 2, height / 2)];
    assert!(pixel.r() > 0 && pixel.r() < 255 && pixel.b() > 0 && pixel.b() < 255);
    let context = egui::Context::default();
    let mut covers = super::CoverArt::default();
    covers
        .tx
        .send(super::LoadedCover {
            url: "fixture".into(),
            result: Ok(decoded),
        })
        .unwrap();
    covers.poll(&context);
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 300.0));
    let egui::Shape::Rect(shape) = covers.backdrop_shape(Some("fixture"), bounds).unwrap() else {
        panic!("Backdrop must be a rounded textured rectangle");
    };
    assert_eq!(shape.rect, bounds);
    assert_eq!(
        shape.brush.unwrap().fill_texture_id,
        covers.textures["fixture"].backdrop.as_ref().unwrap().id()
    );
    assert!(covers.pending.is_empty());
    assert!(covers.backdrop_shape(None, bounds).is_none());
}

#[test]
fn missing_artwork_renders_a_local_gradient_and_gamepad_without_becoming_a_real_cover() {
    let context = egui::Context::default();
    let mut covers = super::CoverArt::default();
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(280.0, 300.0),
            )),
            ..Default::default()
        },
        |ui| covers.show(ui, None, vec2(240.0, 210.0)),
    );
    let texture = covers.placeholder.as_ref().unwrap().id();
    let gradient = output.textures_delta.set.iter().find_map(|(id, deltas)| {
        if *id == texture {
            let delta = deltas.first()?;
            let egui::ImageData::Color(image) = &delta.image;
            Some(image.clone())
        } else {
            None
        }
    });
    let buttons = output
        .shapes
        .iter()
        .filter(|shape| matches!(&shape.shape, egui::Shape::Circle(_)))
        .count();
    output.drop_without_applying_deltas();
    let gradient = gradient.expect("Fallback artwork must be generated locally");
    let [width, height] = gradient.resolution();
    assert_ne!(gradient[(0, 0)], gradient[(width - 1, height - 1)]);
    assert_ne!(gradient[(width / 2, height / 2)], gradient[(0, 0)]);
    assert_eq!(
        buttons, 2,
        "The controller icon must be painted over the gradient"
    );
    assert!(covers.textures.is_empty() && covers.pending.is_empty());
    assert!(
        covers.needs_fallback(None),
        "The decorative placeholder must not stop API fallback"
    );
}

#[test]
fn library_sources_use_the_correct_loader_without_bypassing_validation() {
    let context = egui::Context::default();
    let mut covers = super::CoverArt::default();
    let remote = "http://cdn.cloudflare.steamstatic.com/steam/apps/1/library_600x900.jpg";
    let local = "/fixture/invalid-cover.txt";
    covers.request_library_many(&context, [remote.to_string(), local.to_string()]);
    assert!(covers.failures[remote].contains("HTTPS"));
    assert!(covers.failures[local].contains("JPEG, PNG or WebP"));
    assert!(covers.pending.is_empty());
}

#[test]
fn failed_launcher_artwork_switches_to_a_renderable_api_cover() {
    let context = egui::Context::default();
    let mut covers = super::CoverArt::default();
    let primary = "/fixture/local-cover.jpg";
    let fallback = "https://images.igdb.com/igdb/image/upload/t_cover_small/co-fixture.webp";
    let size = [264, 374];
    let handle = context.load_texture(
        "api-cover-fixture",
        egui::ColorImage::filled(size, egui::Color32::WHITE),
        egui::TextureOptions::LINEAR,
    );
    let texture = handle.id();
    covers.textures.insert(
        fallback.into(),
        super::CachedTexture {
            handle,
            size,
            backdrop: None,
        },
    );
    assert!(
        !covers.needs_fallback(Some(primary)),
        "Do not abandon a pending local image"
    );
    assert_eq!(
        covers.preferred_url(Some(primary), Some(fallback)),
        Some(primary)
    );
    covers.remember_failure(primary.into(), "Cannot decode local image".into());
    assert!(covers.needs_fallback(Some(primary)));
    let selected = covers.preferred_url(Some(primary), Some(fallback));
    assert_eq!(selected, Some(fallback));
    let output = context.run_ui(egui::RawInput::default(), |ui| {
        covers.show(ui, selected, vec2(240.0, 210.0))
    });
    let painted = output.shapes.iter().any(|shape| match &shape.shape {
        egui::Shape::Rect(rect) => rect
            .brush
            .as_ref()
            .is_some_and(|brush| brush.fill_texture_id == texture),
        egui::Shape::Mesh(mesh) => mesh.texture_id == texture,
        _ => false,
    });
    output.drop_without_applying_deltas();
    assert!(
        painted,
        "The API cover must actually replace the failed launcher image"
    );
    assert_eq!(
        covers.failures.get(primary).map(String::as_str),
        Some("Cannot decode local image")
    );
    assert_eq!(covers.preferred_url(Some(primary), None), Some(primary));
    assert_eq!(covers.preferred_url(None, Some(fallback)), Some(fallback));
}

#[test]
fn covers_animate_only_while_waiting_not_when_missing_failed_or_loaded() {
    let context = egui::Context::default();
    crate::native_ui::configure_style(&context);
    let mut covers = super::CoverArt::default();
    covers.pending.insert("fixture".into());
    let draw = |covers: &mut super::CoverArt, url, time| {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(280.0, 300.0),
                )),
                time: Some(time),
                ..Default::default()
            },
            |ui| covers.show(ui, url, vec2(240.0, 210.0)),
        );
        let points: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Path(path) if path.points.len() >= 8 => Some(path.points.clone()),
                _ => None,
            })
            .collect();
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(label) => Some(label.galley.text().to_string()),
                _ => None,
            })
            .collect();
        let placeholder = covers.placeholder.as_ref().map(|texture| texture.id());
        let painted_placeholder = output.shapes.iter().any(|shape| match &shape.shape {
            egui::Shape::Rect(rect) => rect
                .brush
                .as_ref()
                .is_some_and(|brush| Some(brush.fill_texture_id) == placeholder),
            egui::Shape::Mesh(mesh) => Some(mesh.texture_id) == placeholder,
            _ => false,
        });
        output.drop_without_applying_deltas();
        (points, labels, painted_placeholder)
    };
    let (first, labels, placeholder) = draw(&mut covers, Some("fixture"), 1.0);
    assert_eq!(first.len(), 1);
    assert!(labels.iter().any(|label| label == "Loading cover"));
    assert!(!placeholder, "Do not replace artwork while still loading");
    let (second, _, _) = draw(&mut covers, Some("fixture"), 1.2);
    assert_ne!(first, second);
    let (missing, _, placeholder) = draw(&mut covers, None, 1.4);
    assert!(missing.is_empty());
    assert!(
        placeholder,
        "Missing covers must show the web-style artwork"
    );
    let placeholder_texture = covers.placeholder.as_ref().unwrap().id();
    covers.pending.remove("fixture");
    covers.remember_failure("fixture".into(), "Cover request failed".into());
    let (failed, _, placeholder) = draw(&mut covers, Some("fixture"), 1.6);
    assert!(failed.is_empty());
    assert!(placeholder, "Failed covers must use the same artwork");
    assert_eq!(
        covers.placeholder.as_ref().unwrap().id(),
        placeholder_texture
    );
    assert_eq!(
        covers.failures.get("fixture").map(String::as_str),
        Some("Cover request failed")
    );
    let size = [264, 374];
    let handle = context.load_texture(
        "cover-fixture",
        egui::ColorImage::filled(size, egui::Color32::WHITE),
        egui::TextureOptions::LINEAR,
    );
    covers.failures.remove("fixture");
    covers.textures.insert(
        "fixture".into(),
        super::CachedTexture {
            handle,
            size,
            backdrop: None,
        },
    );
    let (loaded, labels, placeholder) = draw(&mut covers, Some("fixture"), 1.8);
    assert!(loaded.is_empty());
    assert!(!labels.iter().any(|label| label == "Loading cover"));
    assert!(!placeholder, "A loaded image must replace the placeholder");
}

#[test]
fn card_covers_have_inset_spacing_without_distorting_loaded_images() {
    fn cover_rect(shape: &egui::Shape, texture: Option<egui::TextureId>) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Rect(rect)
                if texture.is_some_and(|id| {
                    rect.brush
                        .as_ref()
                        .is_some_and(|brush| brush.fill_texture_id == id)
                }) || (texture.is_none() && rect.fill == super::PANEL) =>
            {
                Some(rect.rect)
            }
            egui::Shape::Mesh(mesh) if texture == Some(mesh.texture_id) => {
                Some(egui::Rect::from_points(
                    &mesh
                        .vertices
                        .iter()
                        .map(|vertex| vertex.pos)
                        .collect::<Vec<_>>(),
                ))
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| cover_rect(shape, texture)),
            _ => None,
        }
    }
    for width in [165.0, 260.0] {
        for size in [None, Some([264, 374]), Some([460, 215])] {
            for launcher in [false, true] {
                let context = egui::Context::default();
                crate::native_ui::configure_style(&context);
                let mut covers = super::CoverArt::default();
                let texture = size.map(|size| {
                    let handle = context.load_texture(
                        "cover-fixture",
                        egui::ColorImage::filled(size, egui::Color32::WHITE),
                        egui::TextureOptions::LINEAR,
                    );
                    let id = handle.id();
                    covers.textures.insert(
                        "fixture".into(),
                        super::CachedTexture {
                            handle,
                            size,
                            backdrop: None,
                        },
                    );
                    id
                });
                let mut card_rect = egui::Rect::NOTHING;
                let output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(width + 20.0, 700.0),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        let url = size.map(|_| "fixture");
                        if launcher {
                            card_rect = egui::Frame::new()
                                .stroke(egui::Stroke::new(1.0, egui::Color32::GRAY))
                                .show(ui, |ui| {
                                    ui.set_width(width - 2.0);
                                    ui.vertical(|ui| {
                                        crate::native_ui::components::card_cover(
                                            ui,
                                            &mut covers,
                                            url,
                                            width - 2.0,
                                            188.0,
                                            false,
                                        );
                                        crate::native_ui::components::card_body(
                                            ui,
                                            width - 2.0,
                                            176.0,
                                            |ui| {
                                                ui.label("Example launcher game");
                                            },
                                        );
                                        ui.add_space(11.0);
                                    });
                                })
                                .response
                                .rect;
                        } else {
                            card_rect = crate::native_ui::components::GameCard {
                                title: "Example game with a long name",
                                cover: url,
                                rating: Some("Platinum"),
                                report_count: u32::MAX,
                            }
                            .show(ui, &mut covers, egui::IdSalt::new("fixture-game"), width)
                            .rect;
                        }
                    },
                );
                let texture =
                    texture.or_else(|| covers.placeholder.as_ref().map(|texture| texture.id()));
                let artwork = output
                    .shapes
                    .iter()
                    .find_map(|shape| cover_rect(&shape.shape, texture));
                output.drop_without_applying_deltas();
                let artwork = artwork.expect("Cover artwork or placeholder must be rendered");
                assert!(artwork.top() - card_rect.top() >= 11.0);
                assert!(artwork.left() - card_rect.left() >= 11.0);
                assert!(card_rect.right() - artwork.right() >= 11.0);
                assert!(card_rect.bottom() - artwork.bottom() >= 11.0);
                assert!(
                    card_rect.width() <= width + 0.1,
                    "Card overflowed: {card_rect:?}"
                );
                let size = size.unwrap_or([128, 192]);
                let ratio = size[0] as f32 / size[1] as f32;
                assert!((artwork.width() / artwork.height() - ratio).abs() < 0.01);
            }
        }
    }
}

#[test]
fn accepts_https_igdb_and_steam_cover_urls() {
    assert!(validate_cover_url(
        "https://images.igdb.com/igdb/image/upload/t_cover_small_2x/co1.webp"
    )
    .is_ok());
    assert!(validate_cover_url(
        "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1/header.jpg"
    )
    .is_ok());
    assert!(validate_cover_url(
        "https://cdn.cloudflare.steamstatic.com/steam/apps/1/library_600x900.jpg"
    )
    .is_ok());
}

#[test]
fn rejects_non_https_and_untrusted_cover_urls() {
    assert!(validate_cover_url("http://images.igdb.com/igdb/image/upload/cover.webp").is_err());
    assert!(validate_cover_url("https://example.com/cover.jpg").is_err());
    assert!(validate_cover_url("https://127.0.0.1/cover.jpg").is_err());
}

#[test]
fn validates_local_cover_paths_without_allowing_relative_or_other_files() {
    assert!(validate_local_cover_path("/home/user/Steam/grid/cover.png").is_ok());
    assert!(validate_local_cover_path("cover.png").is_err());
    assert!(validate_local_cover_path("/home/user/.ssh/id_rsa").is_err());
}

#[test]
fn fits_landscape_and_portrait_covers_without_distortion() {
    let landscape = fit_size([460, 215], vec2(88.0, 104.0));
    assert!((landscape.x - 88.0).abs() < 0.01);
    assert!((landscape.y - 41.13).abs() < 0.01);

    let portrait = fit_size([264, 374], vec2(88.0, 104.0));
    assert!((portrait.x - 73.41).abs() < 0.01);
    assert!((portrait.y - 104.0).abs() < 0.01);
}

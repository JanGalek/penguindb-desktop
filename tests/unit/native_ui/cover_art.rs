use super::{fit_size, validate_cover_url, validate_local_cover_path};
use eframe::egui::{self, vec2};

#[test]
fn expanding_a_library_past_texture_capacity_loads_only_the_viewport_and_stays_settled() {
    let root =
        std::env::temp_dir().join(format!("penguindb-visible-covers-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::new(2, 3))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let sources: Vec<_> = (0..180)
        .map(|index| {
            let path = root.join(format!("{index}.png"));
            std::fs::write(&path, png.get_ref()).unwrap();
            path.to_string_lossy().into_owned()
        })
        .collect();
    let context = egui::Context::default();
    crate::native_ui::configure_style(&context);
    let mut covers = super::CoverArt::default();
    let mut requests = std::collections::HashMap::<String, usize>::new();
    let mut initial_textures = std::collections::HashMap::new();
    let mut time = 0.0;
    for (phase, count, offset) in [
        (0, 90, 0.0),
        (1, 180, 0.0),
        (2, 180, 10_000.0),
        (3, 180, 0.0),
    ] {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut frames = 0;
        loop {
            covers.poll(&context);
            time += 0.1;
            let output = context.run_ui(
                egui::RawInput {
                    time: Some(time),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1200.0, 800.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("cover-library")
                        .vertical_scroll_offset(offset)
                        .max_height(650.0)
                        .show(ui, |ui| {
                            crate::native_ui::components::card_grid(
                                ui,
                                &sources[..count],
                                240.0,
                                300.0,
                                |source| egui::IdSalt::new(source),
                                |ui, source, width| {
                                    crate::native_ui::components::LibraryCard {
                                        title: "Fixture game",
                                        game_id: source,
                                        cover: Some(source),
                                        loading_cover: false,
                                        cover_error: None,
                                        details_enabled: false,
                                    }
                                    .show(
                                        ui,
                                        &mut covers,
                                        width,
                                        |ui| {
                                            ui.label("Available");
                                        },
                                    );
                                },
                            );
                        });
                },
            );
            output.drop_without_applying_deltas();
            for source in &covers.visible_requests {
                *requests.entry(source.clone()).or_default() += 1;
            }
            covers.load_visible(&context);
            frames += 1;
            if frames >= 6 && covers.pending.is_empty() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "Cover loading did not settle"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!covers.textures.is_empty());
        assert!(covers.textures.len() < super::MAX_CACHED_TEXTURES);
        assert!(
            requests.values().all(|count| *count == 1),
            "Covers were loaded repeatedly: {requests:?}"
        );
        if phase == 0 {
            initial_textures = covers
                .textures
                .iter()
                .map(|(url, texture)| (url.clone(), texture.handle.id()))
                .collect();
        }
        if phase == 1 {
            assert_eq!(
                covers.textures.len(),
                initial_textures.len(),
                "Show more must not request the off-screen appended cards"
            );
        }
        for (url, id) in &initial_textures {
            assert_eq!(covers.textures[url].handle.id(), *id);
        }
    }
    assert!(
        covers.textures.len() > initial_textures.len(),
        "Scrolling must load newly visible cards"
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
#[ignore = "Reads the existing local image cache to measure actual disk and decoding costs"]
fn cached_image_decode_timing() {
    let paths = crate::native_ui::image_cache::Paths::resolve().unwrap();
    let connection = rusqlite::Connection::open_with_flags(
        &paths.database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    connection.execute_batch("BEGIN").unwrap();
    let started = std::time::Instant::now();
    let mut statement = connection
        .prepare(
            "SELECT url, data FROM images WHERE full_resolution = 0 AND length(data) <= 4194304
         ORDER BY length(data) DESC LIMIT 24",
        )
        .unwrap();
    let samples: Vec<(String, Vec<u8>)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let disk = started.elapsed();
    assert!(!samples.is_empty(), "No cached card images to measure");
    let root = std::env::temp_dir().join(format!("penguindb-cache-timing-{}", std::process::id()));
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&root).unwrap();
    let copied = crate::native_ui::image_cache::Paths {
        database: root.join("images.sqlite3"),
        preferences: root.join("preferences.json"),
    };
    std::fs::copy(&paths.database, &copied.database).unwrap();
    connection.execute_batch("COMMIT").unwrap();
    let count = samples.len();
    let mut decode = std::time::Duration::ZERO;
    let mut prepare = std::time::Duration::ZERO;
    for (_, bytes) in &samples {
        let started = std::time::Instant::now();
        let pixels = super::decode_pixels(bytes.as_slice(), false).unwrap();
        decode += started.elapsed();
        let started = std::time::Instant::now();
        super::prepare_cover(pixels);
        prepare += started.elapsed();
    }
    eprintln!("Cached images: {count}; disk read: {:.1} ms; decode/resize: {:.1} ms; texture/backdrop preparation: {:.1} ms",
        disk.as_secs_f64() * 1000.0, decode.as_secs_f64() * 1000.0, prepare.as_secs_f64() * 1000.0);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let client = reqwest::Client::builder()
        .proxy(reqwest::Proxy::all("http://127.0.0.1:0").unwrap())
        .timeout(std::time::Duration::from_secs(1))
        .build()
        .unwrap();
    let started = std::time::Instant::now();
    let results = runtime.block_on(async {
        use futures_util::StreamExt;
        futures_util::stream::iter(samples.into_iter().map(|(url, _)| {
            let client = &client;
            let copied = &copied;
            async move { super::download_cover_cached(client, &url, false, copied).await }
        }))
        .buffer_unordered(6)
        .collect::<Vec<_>>()
        .await
    });
    let total = started.elapsed();
    std::fs::remove_dir_all(&root).unwrap();
    assert!(results.iter().all(Result::is_ok));
    eprintln!(
        "Actual cached loader, 6 workers: {:.1} ms",
        total.as_secs_f64() * 1000.0
    );
    assert!(
        total < std::time::Duration::from_secs(1),
        "Cached batch took {total:?}"
    );
}

#[test]
fn cached_image_processing_yields_to_the_async_runtime() {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    let root = std::env::temp_dir().join(format!("penguindb-cache-worker-{}", std::process::id()));
    let paths = crate::native_ui::image_cache::Paths {
        database: root.join("images.sqlite3"),
        preferences: root.join("preferences.json"),
    };
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(320, 400)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let generation = paths
        .lookup("fixture", false, 4 * 1024 * 1024)
        .unwrap()
        .generation;
    paths
        .store("fixture", false, png.get_ref(), generation)
        .unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    let client = reqwest::Client::new();
    let ran = Arc::new(AtomicBool::new(false));
    let (release, wait) = std::sync::mpsc::channel();
    let yielded = runtime.block_on(async {
        let blocker = tokio::task::spawn_blocking(move || {
            wait.recv_timeout(std::time::Duration::from_secs(10))
                .unwrap()
        });
        let heartbeat_flag = ran.clone();
        let heartbeat = tokio::spawn(async move {
            heartbeat_flag.store(true, Ordering::SeqCst);
            release.send(()).unwrap();
        });
        let result = super::download_cover_cached(&client, "fixture", false, &paths).await;
        let yielded = ran.load(Ordering::SeqCst);
        heartbeat.await.unwrap();
        blocker.await.unwrap();
        assert!(result.is_ok());
        yielded
    });
    std::fs::remove_dir_all(root).unwrap();
    assert!(yielded, "Cached decoding blocked the async request queue");
}

#[test]
fn local_cover_batch_loads_images_and_reports_read_errors_without_a_network_fallback() {
    let root = std::env::temp_dir().join(format!(
        "penguindb-local-cover-batch-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("cover.png");
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(320, 400)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    std::fs::write(&path, png.get_ref()).unwrap();
    let missing = root.join("missing.png");
    let context = egui::Context::default();
    let mut covers = super::CoverArt::default();
    covers.request_local_many(
        &context,
        [
            path.to_string_lossy().into_owned(),
            missing.to_string_lossy().into_owned(),
        ],
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !covers.pending.is_empty() && std::time::Instant::now() < deadline {
        covers.poll(&context);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    std::fs::remove_dir_all(&root).unwrap();
    assert!(covers.pending.is_empty());
    assert!(covers.textures.contains_key(path.to_str().unwrap()));
    assert!(covers.failures[missing.to_str().unwrap()].contains("Cannot open local cover image"));
}

#[test]
fn remote_images_cache_only_valid_downloads_and_survive_reopen_without_network() {
    use std::io::{Read, Write};
    let root = std::env::temp_dir().join(format!("penguindb-cover-cache-{}", std::process::id()));
    let paths = || crate::native_ui::image_cache::Paths {
        database: root.join("images.sqlite3"),
        preferences: root.join("preferences.json"),
    };
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(320, 160)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let url = format!("http://{address}/cover?v=1");
    let server = std::thread::spawn(move || {
        for body in [b"invalid image".to_vec(), png.into_inner()] {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .unwrap();
            let mut request = [0; 4096];
            stream.read(&mut request).unwrap();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(&body).unwrap();
        }
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .no_proxy()
        .build()
        .unwrap();
    runtime.block_on(async {
        assert!(super::download_cover_cached(&client, &url, false, &paths())
            .await
            .is_err());
        assert!(paths()
            .lookup(&url, false, 4 * 1024 * 1024)
            .unwrap()
            .bytes
            .is_none());
        let first = super::download_cover_cached(&client, &url, false, &paths())
            .await
            .unwrap();
        assert_eq!(first.size, [320, 160]);
        server.join().unwrap();
        let reopened = paths();
        let second = super::download_cover_cached(&client, &url, false, &reopened)
            .await
            .unwrap();
        assert_eq!(second.size, first.size);
        assert!(super::download_cover_cached(
            &client,
            &url.replace("v=1", "v=2"),
            false,
            &reopened
        )
        .await
        .is_err());
        assert!(super::download_cover_cached(&client, &url, true, &reopened)
            .await
            .is_err());
        let generation = reopened.lookup("corrupt", false, 1024).unwrap().generation;
        reopened
            .store("corrupt", false, b"not an image", generation)
            .unwrap();
        let error = super::download_cover_cached(&client, "corrupt", false, &reopened)
            .await
            .err()
            .unwrap();
        assert!(error.contains("Cached image is invalid"), "{error}");
    });
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn credential_bearing_cdn_image_urls_are_rejected_before_caching() {
    for url in [
        "https://user:secret@images.igdb.com/igdb/image/upload/t_cover_big/cover.jpg",
        "https://user:secret@i.ytimg.com/vi/fixture/hqdefault.jpg",
        "https://user:secret@wow.zamimg.com/uploads/blog/images/cover.png",
    ] {
        assert!(validate_cover_url(url).is_err());
    }
}

#[test]
#[ignore = "Requires the local PenguinDB API with the World of Warcraft article and network access"]
fn real_api_article_cover_downloads_and_decodes() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(12))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let extras: serde_json::Value = client
            .get(format!(
                "{}/api/v1/games/world-of-warcraft/extras",
                crate::api::BASE_URL
            ))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let cover = extras["articles"][0]["cover"]
            .as_str()
            .expect("Article cover URL");
        validate_cover_url(cover).unwrap();
        let image = super::download_cover(&client, cover, false).await.unwrap();
        assert!(image.size[0] > 0 && image.size[0] <= 320);
        assert!(image.size[1] > 0 && image.size[1] <= 400);
    });
}

#[test]
fn web_covers_allow_only_supported_image_origins_and_routes() {
    for prefix in ["post-cover", "guide-cover", "game-client-covers"] {
        assert!(
            validate_cover_url(&format!("{}/{prefix}/fixture?v=123", crate::api::BASE_URL)).is_ok()
        );
        assert!(validate_cover_url(&format!(
            "https://penguindb.jangalek.dev/{prefix}/fixture?v=123"
        ))
        .is_ok());
        for url in [
            format!("https://penguindb.jangalek.dev.attacker.example/{prefix}/fixture"),
            format!("https://attacker.example/{prefix}/fixture"),
            format!("https://user:password@penguindb.jangalek.dev/{prefix}/fixture"),
            format!("https://penguindb.jangalek.dev/{prefix}/"),
            format!("https://penguindb.jangalek.dev/{prefix}/../api/v1/me"),
        ] {
            assert!(validate_cover_url(&url).is_err(), "{url}");
        }
    }
    assert!(validate_cover_url("https://wow.zamimg.com/uploads/blog/images/article.png").is_ok());
    for url in [
        "http://wow.zamimg.com/uploads/blog/images/article.png",
        "https://wow.zamimg.com/other/image.png",
        "https://wow.zamimg.com.attacker.example/uploads/blog/images/article.png",
    ] {
        assert!(validate_cover_url(url).is_err(), "{url}");
    }
}

#[test]
fn client_covers_are_queued_once_instead_of_being_rejected_by_the_loader() {
    let url = format!(
        "{}/game-client-covers/f5c1a884-c7c9-5ded-9776-f78d49fc4e91",
        crate::api::BASE_URL
    );
    let context = egui::Context::default();
    let mut covers = super::CoverArt::default();
    for _ in 0..2 {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(800.0, 600.0),
                    )),
                    ..Default::default()
                },
                |ui| covers.show(ui, Some(&url), vec2(160.0, 90.0)),
            )
            .drop_without_applying_deltas();
    }
    assert!(covers.failures.is_empty(), "{:?}", covers.failures);
    assert_eq!(covers.visible_requests, vec![url]);
}

#[test]
#[ignore = "Requires a running PenguinDB API with published client covers"]
fn live_client_covers_validate_download_and_decode() {
    let root =
        crate::runner_migration::unique_dir(&std::env::temp_dir(), "client-cover-smoke").unwrap();
    let paths = crate::native_ui::image_cache::Paths {
        database: root.join("images.sqlite"),
        preferences: root.join("preferences.json"),
    };
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(12))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap();
            let base = reqwest::Url::parse(crate::api::BASE_URL).unwrap();
            let catalogue: serde_json::Value = client
                .get(base.join("/api/v1/clients").unwrap())
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json()
                .await
                .unwrap();
            let mut loaded = 0;
            for definition in catalogue["clients"].as_array().unwrap() {
                if let Some(cover) = definition["coverUrl"].as_str() {
                    let url = base.join(cover).unwrap().to_string();
                    validate_cover_url(&url)?;
                    let image = super::download_cover_cached(&client, &url, false, &paths).await?;
                    if image.size[0] == 0 || image.size[1] == 0 {
                        return Err(format!("Empty client cover: {url}"));
                    }
                    loaded += 1;
                }
            }
            println!("Downloaded and decoded {loaded} client covers.");
            Ok::<_, String>(loaded)
        });
    std::fs::remove_dir_all(root).unwrap();
    assert!(result.unwrap() > 0);
}

#[test]
fn article_and_guide_cards_render_loaded_covers_with_their_text_inside_compact_layouts() {
    use crate::native_ui::game_detail::{render_extras, Extras, ExtrasTab};
    let cover = "https://wow.zamimg.com/uploads/blog/images/fixture.png";
    let extras: Extras = serde_json::from_value(serde_json::json!({
        "articles":[{"title":"Article title","excerpt":"Article summary","url":"https://example.test/article","cover":cover}],
        "guides":[{"title":"Guide title","excerpt":"Guide summary","category":"Gameplay","language":"en","url":"https://example.test/guide","cover":cover}]
    })).unwrap();
    for width in [320.0, 1000.0] {
        for mut tab in [ExtrasTab::Articles, ExtrasTab::Guides] {
            let context = egui::Context::default();
            crate::native_ui::configure_style(&context);
            let mut covers = super::CoverArt::default();
            covers
                .tx
                .send(super::LoadedCover {
                    url: cover.into(),
                    result: Ok(super::DecodedCover {
                        image: egui::ColorImage::filled([80, 45], egui::Color32::LIGHT_BLUE),
                        backdrop: egui::ColorImage::filled([1, 1], egui::Color32::LIGHT_BLUE),
                        size: [80, 45],
                    }),
                })
                .unwrap();
            covers.poll(&context);
            let texture_id = covers.textures[cover].handle.id();
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(width, 800.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    render_extras(
                        ui,
                        &extras,
                        &mut tab,
                        &mut None,
                        &mut None,
                        &mut covers,
                        &mut crate::native_ui::gallery::State::default(),
                    )
                },
            );
            let has_image = output.shapes.iter().any(|shape| match &shape.shape {
                egui::Shape::Rect(rect) => rect
                    .brush
                    .as_ref()
                    .is_some_and(|brush| brush.fill_texture_id == texture_id),
                egui::Shape::Mesh(mesh) => mesh.texture_id == texture_id,
                _ => false,
            });
            let labels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => {
                        Some((text.galley.text().to_string(), text.visual_bounding_rect()))
                    }
                    _ => None,
                })
                .collect();
            output.drop_without_applying_deltas();
            assert!(has_image, "Article/guide cover must be drawn");
            assert!(labels.iter().any(|(text, _)| text.ends_with("summary")));
            assert!(
                labels
                    .iter()
                    .all(|(_, rect)| rect.left() >= 0.0 && rect.right() <= width + 1.0),
                "{labels:?}"
            );
        }
    }
}

#[test]
fn gallery_preserves_screenshot_resolution_without_enlarging_the_card_cache() {
    let source = image::RgbaImage::from_pixel(3840, 2160, image::Rgba([30, 60, 90, 255]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(source)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let full = super::decode_image(bytes.into_inner(), true).unwrap();
    assert_eq!(full.size, [3840, 2160]);
    drop(full);
    let oversized = image::RgbaImage::new(4097, 1);
    let mut oversized_bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(oversized)
        .write_to(&mut oversized_bytes, image::ImageFormat::Png)
        .unwrap();
    assert!(super::decode_image(oversized_bytes.into_inner(), true).is_err());
    let context = egui::Context::default();
    let mut gallery = super::CoverArt::gallery();
    for index in 0..3 {
        gallery
            .tx
            .send(super::LoadedCover {
                url: format!("screenshot-{index}"),
                result: Ok(super::DecodedCover {
                    image: egui::ColorImage::filled([2, 2], egui::Color32::WHITE),
                    backdrop: egui::ColorImage::filled([1, 1], egui::Color32::WHITE),
                    size: [2, 2],
                }),
            })
            .unwrap();
        gallery.poll(&context);
    }
    assert_eq!(gallery.textures.len(), 2);
    assert!(!gallery.textures.contains_key("screenshot-0"));
    let card = image::RgbaImage::new(1920, 1080);
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(card)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    assert_eq!(
        super::decode_cover(bytes.into_inner()).unwrap().size,
        [320, 180]
    );
}

#[test]
fn youtube_previews_only_allow_https_thumbnail_paths_on_the_image_host() {
    for url in [
        "https://i.ytimg.com/vi/example/hqdefault.jpg",
        "https://i.ytimg.com/vi_webp/example/maxresdefault.webp",
    ] {
        assert!(validate_cover_url(url).is_ok());
    }
    for url in [
        "http://i.ytimg.com/vi/example/hqdefault.jpg",
        "https://i.ytimg.com/watch?v=example",
        "https://i.ytimg.com.attacker.example/vi/example/hqdefault.jpg",
    ] {
        assert!(validate_cover_url(url).is_err());
    }
}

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
                                kind: None,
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

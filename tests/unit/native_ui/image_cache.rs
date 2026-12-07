use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!(
            "penguindb-image-cache-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )))
    }

    fn paths(&self) -> Paths {
        Paths {
            database: self.0.join("cache/images.sqlite3"),
            preferences: self.0.join("config/image-cache.json"),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.0.exists() {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }
}

#[test]
fn images_survive_reopen_with_separate_url_versions_and_decode_profiles() {
    let fixture = Fixture::new();
    let paths = fixture.paths();
    let generation = paths.lookup("cover?v=1", false, 1024).unwrap().generation;
    paths
        .store("cover?v=1", false, b"thumbnail", generation)
        .unwrap();
    paths
        .store("cover?v=1", true, b"full-resolution", generation)
        .unwrap();
    paths
        .store("cover?v=2", false, b"new-version", generation)
        .unwrap();
    let reopened = fixture.paths();
    for (url, profile, expected) in [
        ("cover?v=1", false, b"thumbnail".as_slice()),
        ("cover?v=1", true, b"full-resolution".as_slice()),
        ("cover?v=2", false, b"new-version".as_slice()),
    ] {
        assert_eq!(
            reopened.lookup(url, profile, 1024).unwrap().bytes.unwrap(),
            expected
        );
    }
    assert!(reopened
        .lookup("cover?v=3", false, 1024)
        .unwrap()
        .bytes
        .is_none());
}

#[test]
fn lru_eviction_respects_the_actual_file_size_and_keeps_recently_read_images() {
    let fixture = Fixture::new();
    let paths = fixture.paths();
    let mut cache = DiskCache::open(&paths.database, Some(MIB)).unwrap();
    let bytes = vec![7; 300 * 1024];
    let generation = cache.lookup("a", false, MIB).unwrap().generation;
    for url in ["a", "b", "c"] {
        cache.store(url, false, &bytes, generation).unwrap();
    }
    assert!(cache.lookup("a", false, MIB).unwrap().bytes.is_some());
    cache.store("d", false, &bytes, generation).unwrap();
    assert!(cache.lookup("b", false, MIB).unwrap().bytes.is_none());
    for url in ["a", "c", "d"] {
        assert!(
            cache.lookup(url, false, MIB).unwrap().bytes.is_some(),
            "{url}"
        );
    }
    let stats = cache.stats(&paths.database).unwrap();
    assert_eq!(stats.entries, 3);
    assert!(stats.bytes <= MIB);
    assert!(std::fs::metadata(&paths.database).unwrap().len() <= MIB);
}

#[test]
fn resizing_prunes_existing_data_and_persists_the_limit_outside_the_cache() {
    let fixture = Fixture::new();
    let paths = fixture.paths();
    let generation = paths.lookup("a", false, MIB).unwrap().generation;
    for url in ["a", "b", "c", "d"] {
        paths
            .store(url, false, &vec![7; 300 * 1024], generation)
            .unwrap();
    }
    assert!(std::fs::metadata(&paths.database).unwrap().len() > MIB);
    let cache = DiskCache::open(&paths.database, Some(MIB)).unwrap();
    let stats = cache.stats(&paths.database).unwrap();
    assert_eq!(stats.entries, 3);
    assert!(std::fs::metadata(&paths.database).unwrap().len() <= MIB);
    drop(cache);
    paths.act(Action::Resize(Some(256))).unwrap();
    assert_eq!(
        Preferences::load(&paths.preferences).unwrap().limit_mib,
        Some(256)
    );
    assert_eq!(
        fixture.paths().act(Action::Read).unwrap().limit_mib,
        Some(256)
    );
    paths.act(Action::Clear).unwrap();
    assert_eq!(
        fixture.paths().act(Action::Read).unwrap().limit_mib,
        Some(256)
    );
}

#[test]
fn clearing_prevents_old_inflight_downloads_from_repopulating_the_cache() {
    let fixture = Fixture::new();
    let paths = fixture.paths();
    let old = paths.lookup("image", false, MIB).unwrap().generation;
    paths.store("image", false, b"old", old).unwrap();
    assert_eq!(paths.act(Action::Clear).unwrap().entries, 0);
    paths.store("image", false, b"inflight", old).unwrap();
    let new = paths.lookup("image", false, MIB).unwrap();
    assert!(new.bytes.is_none());
    assert_ne!(old, new.generation);
    paths.store("image", false, b"new", new.generation).unwrap();
    assert_eq!(
        paths.lookup("image", false, MIB).unwrap().bytes.unwrap(),
        b"new"
    );
}

#[test]
fn invalid_settings_and_oversized_cache_reads_report_errors() {
    let fixture = Fixture::new();
    let paths = fixture.paths();
    let generation = paths.lookup("image", false, MIB).unwrap().generation;
    paths.store("image", false, &[1; 100], generation).unwrap();
    assert!(paths
        .lookup("image", false, 10)
        .unwrap_err()
        .contains("download limit"));
    for invalid in [0, 255, 65537] {
        assert!(paths.act(Action::Resize(Some(invalid))).is_err());
    }
    std::fs::create_dir_all(paths.preferences.parent().unwrap()).unwrap();
    std::fs::write(&paths.preferences, b"{invalid json").unwrap();
    assert!(paths
        .act(Action::Read)
        .unwrap_err()
        .contains("Invalid image cache settings"));
    assert_eq!(
        paths.act(Action::Resize(Some(256))).unwrap().limit_mib,
        Some(256)
    );
}

#[test]
fn an_image_larger_than_the_budget_is_displayable_but_not_retained() {
    let fixture = Fixture::new();
    let paths = fixture.paths();
    let mut cache = DiskCache::open(&paths.database, Some(MIB)).unwrap();
    let generation = cache.lookup("image", false, 2 * MIB).unwrap().generation;
    cache
        .store("existing", false, b"keep me", generation)
        .unwrap();
    for size in [MIB, 2 * MIB] {
        cache
            .store("image", false, &vec![1; size as usize], generation)
            .unwrap();
        assert_eq!(
            cache.lookup("existing", false, MIB).unwrap().bytes.unwrap(),
            b"keep me"
        );
    }
    assert!(cache
        .lookup("image", false, 2 * MIB)
        .unwrap()
        .bytes
        .is_none());
    assert!(std::fs::metadata(&paths.database).unwrap().len() <= MIB);
}

#[test]
fn concurrent_writers_keep_the_database_consistent_and_within_its_limit() {
    let fixture = Fixture::new();
    let paths = fixture.paths();
    paths.act(Action::Resize(Some(256))).unwrap();
    thread::scope(|scope| {
        for index in 0..6 {
            let paths = &paths;
            scope.spawn(move || {
                let url = format!("image-{index}");
                let generation = paths.lookup(&url, false, MIB).unwrap().generation;
                paths
                    .store(&url, false, &vec![7; 200 * 1024], generation)
                    .unwrap();
            });
        }
    });
    let stats = paths.act(Action::Read).unwrap();
    assert_eq!(stats.entries, 6);
    assert!(std::fs::metadata(&paths.database).unwrap().len() <= 256 * MIB);
}

#[test]
fn unlimited_disables_eviction_survives_reopen_and_can_be_replaced_by_a_finite_limit() {
    let fixture = Fixture::new();
    let paths = fixture.paths();
    let bytes = vec![7; 300 * 1024];
    {
        let mut cache = DiskCache::open(&paths.database, Some(MIB)).unwrap();
        let generation = cache.lookup("a", false, MIB).unwrap().generation;
        for url in ["a", "b", "c"] {
            cache.store(url, false, &bytes, generation).unwrap();
        }
    }
    {
        let mut cache = DiskCache::open(&paths.database, None).unwrap();
        let generation = cache.lookup("d", false, MIB).unwrap().generation;
        cache.store("d", false, &bytes, generation).unwrap();
    }
    let cache = DiskCache::open(&paths.database, None).unwrap();
    assert_eq!(cache.stats(&paths.database).unwrap().entries, 4);
    assert!(std::fs::metadata(&paths.database).unwrap().len() > MIB);
    drop(cache);
    let cache = DiskCache::open(&paths.database, Some(MIB)).unwrap();
    assert_eq!(cache.stats(&paths.database).unwrap().entries, 3);
    assert!(std::fs::metadata(&paths.database).unwrap().len() <= MIB);
    drop(cache);
    assert_eq!(paths.act(Action::Resize(None)).unwrap().limit_mib, None);
    assert_eq!(fixture.paths().act(Action::Read).unwrap().limit_mib, None);
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&paths.preferences).unwrap()).unwrap();
    assert!(saved["limitMib"].is_null());
    assert_eq!(paths.act(Action::Clear).unwrap().limit_mib, None);
}

#[test]
fn older_small_limits_are_upgraded_to_the_minimum_without_changing_other_saved_sizes() {
    let fixture = Fixture::new();
    let paths = fixture.paths();
    std::fs::create_dir_all(paths.preferences.parent().unwrap()).unwrap();
    std::fs::write(&paths.preferences, br#"{"limitMib":128}"#).unwrap();
    assert_eq!(
        Preferences::load(&paths.preferences).unwrap().limit_mib,
        Some(256)
    );
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&paths.preferences).unwrap()).unwrap();
    assert_eq!(saved["limitMib"], 256);
    std::fs::write(&paths.preferences, br#"{"limitMib":1000}"#).unwrap();
    assert_eq!(
        Preferences::load(&paths.preferences).unwrap().limit_mib,
        Some(1000)
    );
}

#[test]
fn slider_endpoints_select_256_mib_and_unlimited_in_compact_and_wide_windows() {
    fn draw(
        context: &egui::Context,
        limit: &mut Option<u64>,
        width: f32,
        events: Vec<egui::Event>,
    ) -> egui::Rect {
        let mut rect = egui::Rect::NOTHING;
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 200.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                rect = size_slider(ui, limit).rect;
            },
        );
        output.drop_without_applying_deltas();
        rect
    }
    for width in [320.0, 700.0] {
        let context = egui::Context::default();
        crate::native_ui::configure_style(&context);
        let mut limit = Some(1000);
        let mut rect = egui::Rect::NOTHING;
        for _ in 0..3 {
            rect = draw(&context, &mut limit, width, Vec::new());
        }
        assert_eq!(limit, Some(1000));
        assert!(rect.left() >= 0.0 && rect.right() <= width);
        for (x, expected) in [(rect.left() + 1.0, Some(256)), (rect.right() - 1.0, None)] {
            let position = egui::pos2(x, rect.center().y);
            draw(
                &context,
                &mut limit,
                width,
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            draw(
                &context,
                &mut limit,
                width,
                vec![egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            assert_eq!(limit, expected, "width {width}");
        }
    }
}

fn render_settings(
    context: &egui::Context,
    settings: &mut Settings,
    covers: &mut crate::native_ui::cover_art::CoverArt,
) -> String {
    let output = context.run_ui(egui::RawInput::default(), |ui| {
        settings.show(ui, covers);
        covers.show_preview(ui, Some("unsupported-image"), egui::vec2(100.0, 50.0));
    });
    let text = output
        .shapes
        .iter()
        .filter_map(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                Some(text.galley.job.text.as_str())
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    output.drop_without_applying_deltas();
    text
}

#[test]
fn clear_completion_revalidates_invalid_previews_and_reports_errors_without_a_spinner() {
    let context = egui::Context::default();
    crate::native_ui::configure_style(&context);
    let mut settings = Settings {
        started: true,
        ..Settings::default()
    };
    let mut covers = crate::native_ui::cover_art::CoverArt::default();
    covers.request_many(&context, ["unsupported-image".into()]);
    assert!(render_settings(&context, &mut settings, &mut covers).contains("Preview unavailable"));
    settings
        .tx
        .send((
            Action::Clear,
            Ok(Stats {
                entries: 0,
                bytes: 20480,
                limit_mib: Some(512),
                path: PathBuf::from("fixture/images.sqlite3"),
            }),
        ))
        .unwrap();
    settings.poll(&mut covers);
    let text = render_settings(&context, &mut settings, &mut covers);
    assert!(text.contains("Image cache cleared."));
    // Visible invalid URLs are rejected again immediately after the cache is cleared.
    assert!(text.contains("Preview unavailable"));
    assert!(!text.contains("Loading preview"));
    settings.busy = true;
    settings.notice = None;
    settings
        .tx
        .send((
            Action::Read,
            Err("Cannot read image cache: read-only disk".into()),
        ))
        .unwrap();
    let text = render_settings(&context, &mut settings, &mut covers);
    assert!(text.contains("Cannot read image cache: read-only disk"));
    assert!(!text.contains("Updating image cache"));
    assert!(!settings.busy);
}

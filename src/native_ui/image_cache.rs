use eframe::egui;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Mutex};
use std::thread;
use std::time::Duration;

const MIB: u64 = 1024 * 1024;
const FINITE_LIMITS: [u64; 9] = [256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536];
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct Preferences {
    limit_mib: Option<u64>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            limit_mib: Some(512),
        }
    }
}

impl Preferences {
    fn load(path: &Path) -> Result<Self, String> {
        let mut preferences: Self = match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|error| format!("Invalid image cache settings: {error}"))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(error) => return Err(format!("Cannot read image cache settings: {error}")),
        };
        if preferences
            .limit_mib
            .is_some_and(|limit| (1..256).contains(&limit))
        {
            preferences.limit_mib = Some(256);
            preferences.save(path)?;
        }
        preferences.limit_bytes()?;
        Ok(preferences)
    }

    fn limit_bytes(&self) -> Result<Option<u64>, String> {
        if self
            .limit_mib
            .is_some_and(|limit| !(256..=65536).contains(&limit))
        {
            return Err("Image cache size must be between 256 and 65536 MiB, or Unlimited".into());
        }
        Ok(self.limit_mib.map(|limit| limit * MIB))
    }

    fn save(&self, path: &Path) -> Result<(), String> {
        self.limit_bytes()?;
        let parent = path.parent().ok_or("Invalid image cache settings path")?;
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
        let bytes = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
        std::fs::write(&temporary, bytes).map_err(|error| error.to_string())?;
        std::fs::rename(&temporary, path).map_err(|error| error.to_string())
    }
}

#[derive(Clone)]
pub(super) struct Paths {
    pub database: PathBuf,
    pub preferences: PathBuf,
}

#[derive(Debug)]
pub(super) struct Lookup {
    pub bytes: Option<Vec<u8>>,
    pub generation: i64,
}

struct DiskCache {
    connection: Connection,
    limit_bytes: Option<u64>,
}

fn disk_bytes(connection: &Connection) -> rusqlite::Result<u64> {
    let pages: u32 = connection.query_row("PRAGMA page_count", [], |row| row.get(0))?;
    let free: u32 = connection.query_row("PRAGMA freelist_count", [], |row| row.get(0))?;
    let page_size: u32 = connection.query_row("PRAGMA page_size", [], |row| row.get(0))?;
    Ok(u64::from(pages - free) * u64::from(page_size))
}

fn prune(connection: &Connection, limit: Option<u64>) -> rusqlite::Result<()> {
    let Some(limit) = limit else {
        return Ok(());
    };
    while disk_bytes(connection)? > limit {
        if connection.execute(
            "DELETE FROM images WHERE (url, full_resolution) = (
                SELECT url, full_resolution FROM images ORDER BY last_used LIMIT 1
            )",
            [],
        )? == 0
        {
            return Err(rusqlite::Error::InvalidParameterName(
                "Image cache limit is smaller than its database metadata".into(),
            ));
        }
    }
    Ok(())
}

impl DiskCache {
    fn open(path: &Path, limit_bytes: Option<u64>) -> Result<Self, String> {
        std::fs::create_dir_all(path.parent().ok_or("Invalid image cache path")?)
            .map_err(|error| format!("Cannot create image cache directory: {error}"))?;
        let mut connection = Connection::open(path).map_err(|error| error.to_string())?;
        connection
            .busy_timeout(Duration::from_secs(3))
            .map_err(|error| error.to_string())?;
        connection.execute_batch(
            "PRAGMA auto_vacuum = FULL;
             CREATE TABLE IF NOT EXISTS images (
                url TEXT NOT NULL,
                full_resolution INTEGER NOT NULL CHECK(full_resolution IN (0, 1)),
                data BLOB NOT NULL CHECK(length(data) BETWEEN 1 AND 16777216),
                last_used INTEGER NOT NULL,
                PRIMARY KEY(url, full_resolution)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS image_lru ON images(last_used);
             CREATE TABLE IF NOT EXISTS cache_generation (id INTEGER PRIMARY KEY CHECK(id = 1), value INTEGER NOT NULL);
             INSERT OR IGNORE INTO cache_generation VALUES (1, 0);",
        ).map_err(|error| format!("Cannot open image cache: {error}"))?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| error.to_string())?;
        prune(&transaction, limit_bytes).map_err(|error| error.to_string())?;
        transaction.commit().map_err(|error| error.to_string())?;
        Ok(Self {
            connection,
            limit_bytes,
        })
    }

    fn lookup(
        &mut self,
        url: &str,
        full_resolution: bool,
        max_bytes: u64,
    ) -> Result<Lookup, String> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| error.to_string())?;
        let generation = transaction
            .query_row(
                "SELECT value FROM cache_generation WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())?;
        let length: Option<u32> = transaction
            .query_row(
                "SELECT length(data) FROM images WHERE url = ?1 AND full_resolution = ?2",
                params![url, full_resolution],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        if length.is_some_and(|length| u64::from(length) > max_bytes) {
            return Err(
                "Cached image exceeds the image download limit; clear the image cache".into(),
            );
        }
        let bytes = if length.is_some() {
            let bytes = transaction
                .query_row(
                    "SELECT data FROM images WHERE url = ?1 AND full_resolution = ?2",
                    params![url, full_resolution],
                    |row| row.get(0),
                )
                .map_err(|error| error.to_string())?;
            transaction.execute(
                "UPDATE images SET last_used = (SELECT COALESCE(MAX(last_used), 0) + 1 FROM images)
                 WHERE url = ?1 AND full_resolution = ?2", params![url, full_resolution],
            ).map_err(|error| error.to_string())?;
            Some(bytes)
        } else {
            None
        };
        transaction.commit().map_err(|error| error.to_string())?;
        Ok(Lookup { bytes, generation })
    }

    fn store(
        &mut self,
        url: &str,
        full_resolution: bool,
        bytes: &[u8],
        generation: i64,
    ) -> Result<(), String> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| error.to_string())?;
        let current: i64 = transaction
            .query_row(
                "SELECT value FROM cache_generation WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())?;
        // A download started before Clear must not repopulate the cleared cache.
        if current != generation
            || self
                .limit_bytes
                .is_some_and(|limit| bytes.len() as u64 > limit)
        {
            return Ok(());
        }
        transaction
            .execute(
                "INSERT OR REPLACE INTO images (url, full_resolution, data, last_used)
             VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(last_used), 0) + 1 FROM images))",
                params![url, full_resolution, bytes],
            )
            .map_err(|error| error.to_string())?;
        prune(&transaction, self.limit_bytes).map_err(|error| error.to_string())?;
        let retained: bool = transaction
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM images WHERE url = ?1 AND full_resolution = ?2)",
                params![url, full_resolution],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())?;
        if retained {
            transaction.commit().map_err(|error| error.to_string())
        } else {
            // An image that cannot fit by itself must not evict the existing cache.
            transaction.rollback().map_err(|error| error.to_string())
        }
    }

    fn clear(&mut self) -> Result<(), String> {
        self.connection
            .execute_batch(
                "BEGIN IMMEDIATE;
             DELETE FROM images;
             UPDATE cache_generation SET value = value + 1 WHERE id = 1;
             COMMIT;",
            )
            .map_err(|error| error.to_string())
    }

    fn stats(&self, path: &Path) -> Result<Stats, String> {
        let entries = self
            .connection
            .query_row("SELECT COUNT(*) FROM images", [], |row| row.get(0))
            .map_err(|error| error.to_string())?;
        Ok(Stats {
            entries,
            bytes: disk_bytes(&self.connection).map_err(|error| error.to_string())?,
            limit_mib: self.limit_bytes.map(|limit| limit / MIB),
            path: path.to_path_buf(),
        })
    }
}

impl Paths {
    pub fn resolve() -> Result<Self, String> {
        Ok(Self {
            database: crate::api::cache_path()?.with_file_name("images.sqlite3"),
            preferences: crate::launchers::config_home()
                .join("penguindb-desktop")
                .join("image-cache.json"),
        })
    }

    fn with_cache<T>(
        &self,
        action: impl FnOnce(&mut DiskCache) -> Result<T, String>,
    ) -> Result<T, String> {
        let _guard = LOCK
            .lock()
            .map_err(|error| format!("Image cache lock failed: {error}"))?;
        let preferences = Preferences::load(&self.preferences)?;
        let mut cache = DiskCache::open(&self.database, preferences.limit_bytes()?)?;
        action(&mut cache)
    }

    pub fn lookup(
        &self,
        url: &str,
        full_resolution: bool,
        max_bytes: u64,
    ) -> Result<Lookup, String> {
        self.with_cache(|cache| cache.lookup(url, full_resolution, max_bytes))
    }

    pub fn store(
        &self,
        url: &str,
        full_resolution: bool,
        bytes: &[u8],
        generation: i64,
    ) -> Result<(), String> {
        self.with_cache(|cache| cache.store(url, full_resolution, bytes, generation))
    }

    fn act(&self, action: Action) -> Result<Stats, String> {
        if let Action::Resize(limit_mib) = action {
            let _guard = LOCK.lock().map_err(|error| error.to_string())?;
            let preferences = Preferences { limit_mib };
            let cache = DiskCache::open(&self.database, preferences.limit_bytes()?)?;
            preferences.save(&self.preferences)?;
            return cache.stats(&self.database);
        }
        self.with_cache(|cache| {
            if matches!(action, Action::Clear) {
                cache.clear()?;
            }
            cache.stats(&self.database)
        })
    }
}

#[derive(Debug)]
struct Stats {
    entries: i64,
    bytes: u64,
    limit_mib: Option<u64>,
    path: PathBuf,
}

#[derive(Clone, Copy)]
enum Action {
    Read,
    Resize(Option<u64>),
    Clear,
}

pub(super) struct Settings {
    started: bool,
    busy: bool,
    limit_mib: Option<u64>,
    stats: Option<Stats>,
    error: Option<String>,
    notice: Option<String>,
    tx: mpsc::Sender<(Action, Result<Stats, String>)>,
    rx: mpsc::Receiver<(Action, Result<Stats, String>)>,
}

impl Default for Settings {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            started: false,
            busy: false,
            limit_mib: Some(512),
            stats: None,
            error: None,
            notice: None,
            tx,
            rx,
        }
    }
}

impl Settings {
    fn start(&mut self, context: &egui::Context, action: Action) {
        self.started = true;
        self.busy = true;
        self.error = None;
        self.notice = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = Paths::resolve().and_then(|paths| paths.act(action));
            let _ = sender.send((action, result));
            context.request_repaint();
        });
    }

    pub fn poll(&mut self, covers: &mut super::cover_art::CoverArt) {
        while let Ok((action, result)) = self.rx.try_recv() {
            self.busy = false;
            match result {
                Ok(stats) => {
                    self.limit_mib = stats.limit_mib;
                    self.stats = Some(stats);
                    match action {
                        Action::Clear => {
                            *covers = super::cover_art::CoverArt::default();
                            self.notice = Some("Image cache cleared.".into());
                        }
                        Action::Resize(_) => self.notice = Some("Image cache size saved.".into()),
                        Action::Read => {}
                    }
                }
                Err(error) => self.error = Some(error),
            }
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, covers: &mut super::cover_art::CoverArt) {
        self.poll(covers);
        if !self.started {
            self.start(ui.ctx(), Action::Read);
        }
        ui.add_space(10.0);
        super::components::panel().show(ui, |ui| {
            ui.label(egui::RichText::new("Image cache").strong());
            ui.label(egui::RichText::new("Covers, previews and screenshots are kept on disk without time expiration. Changed URLs or versions download a new image; the least recently used images are removed when the cache is full.").small().color(super::MUTED));
            if let Some(stats) = &self.stats {
                ui.label(format!("{} images · {:.1} MiB / {}", stats.entries, stats.bytes as f64 / MIB as f64, format_limit(stats.limit_mib)));
                ui.label(egui::RichText::new(stats.path.display().to_string()).small().color(super::MUTED));
            }
            ui.add_enabled_ui(!self.busy, |ui| {
                ui.label("Maximum size");
                size_slider(ui, &mut self.limit_mib);
                if self.limit_mib.is_none() {
                    ui.label(egui::RichText::new("Unlimited disables automatic eviction and can use all available disk space.").small().color(super::MUTED));
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Save size").clicked() { self.start(ui.ctx(), Action::Resize(self.limit_mib)); }
                    if ui.button("Refresh usage").clicked() { self.start(ui.ctx(), Action::Read); }
                    if ui.button("Clear image cache").clicked() { self.start(ui.ctx(), Action::Clear); }
                });
            });
            if self.busy { super::components::loading_message(ui, "Updating image cache…"); }
            if let Some(error) = &self.error { super::components::status_message(ui, error, super::components::StatusKind::Error); }
            if let Some(notice) = &self.notice { super::components::status_message(ui, notice, super::components::StatusKind::Success); }
        });
    }
}

fn format_limit(limit: Option<u64>) -> String {
    match limit {
        None => "Unlimited".into(),
        Some(limit) if limit >= 1024 && limit % 1024 == 0 => format!("{} GiB", limit / 1024),
        Some(limit) => format!("{limit} MiB"),
    }
}

fn size_slider(ui: &mut egui::Ui, limit: &mut Option<u64>) -> egui::Response {
    let mut step = limit.map_or(FINITE_LIMITS.len(), |limit| {
        ((limit as f64 / 256.0).log2().round() as usize).min(FINITE_LIMITS.len() - 1)
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 110.0).clamp(80.0, 420.0);
        let response = ui
            .add(egui::Slider::new(&mut step, 0..=FINITE_LIMITS.len()).show_value(false))
            .on_hover_text("256 MiB, 512 MiB, 1–64 GiB, Unlimited");
        if response.changed() {
            *limit = FINITE_LIMITS.get(step).copied();
        }
        ui.label(egui::RichText::new(format_limit(*limit)).strong());
        response
    })
    .inner
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/image_cache.rs"]
mod tests;

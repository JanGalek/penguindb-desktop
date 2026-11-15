use crate::launchers::{config_home, data_home, flatpak, home};
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};

const USER_AGENT: &str = concat!("PenguinDB-Desktop/", env!("CARGO_PKG_VERSION"));
const GE_RELEASES: &str = "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases?per_page=12";
const GE_DOWNLOAD_PREFIX: &str = "https://github.com/GloriousEggroll/proton-ge-custom/releases/download/";

#[derive(Serialize)]
pub struct Runner {
    pub name: String,
    pub path: String,
    pub size: u64,
}

#[derive(Serialize)]
pub struct RunnerDir {
    pub launcher: &'static str,
    pub label: &'static str,
    pub path: String,
    pub flatpak: bool,
    pub installable: bool,
    pub runners: Vec<Runner>,
}

#[derive(Serialize)]
pub struct Release {
    pub tag: String,
    pub url: String,
    pub size: u64,
    pub published: String,
}

#[derive(Serialize, Clone)]
struct Progress {
    tag: String,
    stage: &'static str,
    downloaded: u64,
    total: u64,
}

struct Location {
    launcher: &'static str,
    label: &'static str,
    path: PathBuf,
    flatpak: bool,
    installable: bool,
    /// Directory that must exist for the location to be considered present.
    anchor: PathBuf,
}

fn locations() -> Vec<Location> {
    let loc = |launcher, label, anchor: PathBuf, rel: &str, flatpak, installable| Location { launcher, label, path: anchor.join(rel), anchor, flatpak, installable };
    let steam_flatpak = flatpak("com.valvesoftware.Steam").join(".local/share/Steam");
    let heroic_flatpak = flatpak("com.heroicgameslauncher.hgl").join("config/heroic");
    vec![
        loc("steam", "Steam compatibility tools", data_home().join("Steam"), "compatibilitytools.d", false, true),
        loc("steam", "Steam compatibility tools", steam_flatpak, "compatibilitytools.d", true, true),
        loc("heroic", "Heroic Proton", config_home().join("heroic"), "tools/proton", false, true),
        loc("heroic", "Heroic Proton", heroic_flatpak.clone(), "tools/proton", true, true),
        loc("heroic", "Heroic Wine", config_home().join("heroic"), "tools/wine", false, false),
        loc("heroic", "Heroic Wine", heroic_flatpak, "tools/wine", true, false),
        loc("lutris", "Lutris Wine runners", data_home().join("lutris"), "runners/wine", false, false),
        loc("lutris", "Lutris Wine runners", flatpak("net.lutris.Lutris").join("data/lutris"), "runners/wine", true, false),
        loc("bottles", "Bottles runners", data_home().join("bottles"), "runners", false, false),
        loc("bottles", "Bottles runners", flatpak("com.usebottles.bottles").join("data/bottles"), "runners", true, false),
    ]
    .into_iter()
    .filter(|l| l.anchor.is_dir())
    .collect()
}

fn dir_size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if meta.is_dir() {
        fs::read_dir(path).into_iter().flatten().flatten().map(|e| dir_size(&e.path())).sum()
    } else {
        meta.len()
    }
}

#[tauri::command]
pub async fn list_runners() -> Result<Vec<RunnerDir>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        locations()
            .into_iter()
            .map(|l| {
                let mut runners: Vec<Runner> = fs::read_dir(&l.path)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|e| e.path().is_dir())
                    .map(|e| Runner { name: e.file_name().to_string_lossy().into_owned(), path: e.path().display().to_string(), size: dir_size(&e.path()) })
                    .collect();
                runners.sort_by_key(|r| std::cmp::Reverse(r.name.to_lowercase()));
                RunnerDir { launcher: l.launcher, label: l.label, path: l.path.display().to_string(), flatpak: l.flatpak, installable: l.installable, runners }
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().user_agent(USER_AGENT).build().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ge_proton_releases() -> Result<Vec<Release>, String> {
    let response = client()?.get(GE_RELEASES).header("Accept", "application/vnd.github+json").send().await.map_err(|e| format!("Cannot reach GitHub: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("GitHub responded with {}", response.status()));
    }
    let releases: Vec<serde_json::Value> = response.json().await.map_err(|e| e.to_string())?;
    Ok(releases
        .iter()
        .filter_map(|r| {
            let asset = r.get("assets")?.as_array()?.iter().find(|a| a.get("name").and_then(|n| n.as_str()).is_some_and(|n| n.ends_with(".tar.gz") && !n.contains("aarch64")))?;
            Some(Release {
                tag: r.get("tag_name")?.as_str()?.to_string(),
                url: asset.get("browser_download_url")?.as_str()?.to_string(),
                size: asset.get("size").and_then(|s| s.as_u64()).unwrap_or(0),
                published: r.get("published_at").and_then(|p| p.as_str()).unwrap_or_default().chars().take(10).collect(),
            })
        })
        .collect())
}

fn is_managed_dir(path: &Path) -> bool {
    locations().iter().any(|l| l.installable && l.path == path)
}

#[tauri::command]
pub async fn install_runner(app: AppHandle, tag: String, url: String, target: String) -> Result<(), String> {
    let target = PathBuf::from(target);
    if !url.starts_with(GE_DOWNLOAD_PREFIX) || !url.ends_with(".tar.gz") {
        return Err("Only GE-Proton releases from GitHub can be installed".into());
    }
    if !is_managed_dir(&target) {
        return Err("Unknown install location".into());
    }
    fs::create_dir_all(&target).map_err(|e| e.to_string())?;

    let emit = |stage: &'static str, downloaded: u64, total: u64| {
        let _ = app.emit("runner-progress", Progress { tag: tag.clone(), stage, downloaded, total });
    };

    let archive = target.join(format!(".{tag}.download"));
    let result = async {
        let mut response = client()?.get(&url).send().await.map_err(|e| format!("Download failed: {e}"))?;
        if !response.status().is_success() {
            return Err(format!("Download failed: {}", response.status()));
        }
        let total = response.content_length().unwrap_or(0);
        let mut file = fs::File::create(&archive).map_err(|e| e.to_string())?;
        let mut downloaded = 0;
        let mut last_emit = 0;
        while let Some(chunk) = response.chunk().await.map_err(|e| format!("Download failed: {e}"))? {
            file.write_all(&chunk).map_err(|e| e.to_string())?;
            downloaded += chunk.len() as u64;
            if downloaded - last_emit > 512 * 1024 {
                last_emit = downloaded;
                emit("download", downloaded, total);
            }
        }
        file.flush().map_err(|e| e.to_string())?;
        emit("extract", downloaded, total);

        let (archive, target) = (archive.clone(), target.clone());
        tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
            let file = fs::File::open(&archive).map_err(|e| e.to_string())?;
            tar::Archive::new(flate2::read::GzDecoder::new(file)).unpack(&target).map_err(|e| format!("Extraction failed: {e}"))
        })
        .await
        .map_err(|e| e.to_string())?
    }
    .await;

    let _ = fs::remove_file(&archive);
    emit(if result.is_ok() { "done" } else { "failed" }, 0, 0);
    result
}

#[tauri::command]
pub async fn remove_runner(path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    let parent = path.parent().ok_or("Invalid path")?;
    let managed = locations().iter().any(|l| l.path == parent) && !path.is_symlink() && path.is_dir();
    if !managed || parent == home() {
        return Err("This folder is not a managed runner".into());
    }
    tauri::async_runtime::spawn_blocking(move || fs::remove_dir_all(&path).map_err(|e| e.to_string())).await.map_err(|e| e.to_string())?
}

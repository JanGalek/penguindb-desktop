use crate::launchers::{config_home, data_home, flatpak, home};
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};

const USER_AGENT: &str = concat!("PenguinDB-Desktop/", env!("CARGO_PKG_VERSION"));

/// Release sources the app may download from: (source id, kind of runner, GitHub download prefix).
const SOURCES: [(&str, &str, &str); 10] = [
    ("ge-proton", "proton", "https://github.com/GloriousEggroll/proton-ge-custom/releases/download/"),
    ("proton-cachyos", "proton", "https://github.com/CachyOS/proton-cachyos/releases/download/"),
    ("umu-proton", "proton", "https://github.com/Open-Wine-Components/umu-proton/releases/download/"),
    ("proton-sarek", "proton", "https://github.com/pythonlover02/Proton-Sarek/releases/download/"),
    ("wine-ge", "wine", "https://github.com/GloriousEggroll/wine-ge-custom/releases/download/"),
    ("wine-lutris", "wine", "https://github.com/lutris/wine/releases/download/"),
    ("wine-builds-kron4ek", "wine", "https://github.com/Kron4ek/Wine-Builds/releases/download/"),
    ("wine-bottles", "wine", "https://github.com/bottlesdevs/wine/releases/download/"),
    ("dxvk", "dxvk", "https://github.com/doitsujin/dxvk/releases/download/"),
    ("vkd3d-proton", "vkd3d", "https://github.com/HansKristian-Work/vkd3d-proton/releases/download/"),
];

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
    pub kind: &'static str,
    pub runners: Vec<Runner>,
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
    /// Runner kind this directory accepts (empty when the app does not manage it).
    kind: &'static str,
    /// Lutris names DXVK/VKD3D folders after the release tag.
    rename_to_tag: bool,
    /// Directory that must exist for the location to be considered present.
    anchor: PathBuf,
}

fn locations() -> Vec<Location> {
    let loc = |launcher, label, anchor: PathBuf, rel: &str, flatpak, kind| Location { launcher, label, path: anchor.join(rel), anchor, flatpak, kind, rename_to_tag: false };
    let lutris = |label, rel: &str, kind, flatpak, anchor: PathBuf| Location { rename_to_tag: true, ..loc("lutris", label, anchor, rel, flatpak, kind) };
    let steam_flatpak = flatpak("com.valvesoftware.Steam").join(".local/share/Steam");
    let heroic_flatpak = flatpak("com.heroicgameslauncher.hgl").join("config/heroic");
    let lutris_native = data_home().join("lutris");
    let lutris_flatpak = flatpak("net.lutris.Lutris").join("data/lutris");
    let bottles_native = data_home().join("bottles");
    let bottles_flatpak = flatpak("com.usebottles.bottles").join("data/bottles");
    vec![
        loc("steam", "Steam compatibility tools", data_home().join("Steam"), "compatibilitytools.d", false, "proton"),
        loc("steam", "Steam compatibility tools", steam_flatpak, "compatibilitytools.d", true, "proton"),
        loc("heroic", "Heroic Proton", config_home().join("heroic"), "tools/proton", false, "proton"),
        loc("heroic", "Heroic Proton", heroic_flatpak.clone(), "tools/proton", true, "proton"),
        loc("heroic", "Heroic Wine", config_home().join("heroic"), "tools/wine", false, "wine"),
        loc("heroic", "Heroic Wine", heroic_flatpak, "tools/wine", true, "wine"),
        loc("lutris", "Lutris Wine runners", lutris_native.clone(), "runners/wine", false, "wine"),
        loc("lutris", "Lutris Wine runners", lutris_flatpak.clone(), "runners/wine", true, "wine"),
        lutris("Lutris DXVK", "runtimes/dxvk", "dxvk", false, lutris_native.clone()),
        lutris("Lutris DXVK", "runtimes/dxvk", "dxvk", true, lutris_flatpak.clone()),
        lutris("Lutris VKD3D", "runtimes/vkd3d", "vkd3d", false, lutris_native),
        lutris("Lutris VKD3D", "runtimes/vkd3d", "vkd3d", true, lutris_flatpak),
        loc("bottles", "Bottles runners", bottles_native.clone(), "runners", false, "wine"),
        loc("bottles", "Bottles runners", bottles_flatpak.clone(), "runners", true, "wine"),
        loc("bottles", "Bottles DXVK", bottles_native.clone(), "dxvk", false, "dxvk"),
        loc("bottles", "Bottles DXVK", bottles_flatpak.clone(), "dxvk", true, "dxvk"),
        loc("bottles", "Bottles VKD3D", bottles_native, "vkd3d", false, "vkd3d"),
        loc("bottles", "Bottles VKD3D", bottles_flatpak, "vkd3d", true, "vkd3d"),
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
                RunnerDir { launcher: l.launcher, label: l.label, path: l.path.display().to_string(), flatpak: l.flatpak, installable: !l.kind.is_empty(), kind: l.kind, runners }
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().user_agent(USER_AGENT).build().map_err(|e| e.to_string())
}

fn managed_location(path: &Path) -> Option<Location> {
    locations().into_iter().find(|l| !l.kind.is_empty() && l.path == path)
}

/// Reads a tar archive compressed with gzip, xz or zstd, chosen by the file name.
fn open_archive(archive: &Path, url: &str) -> Result<tar::Archive<Box<dyn std::io::Read>>, String> {
    let file = fs::File::open(archive).map_err(|e| e.to_string())?;
    let reader: Box<dyn std::io::Read> = if url.ends_with(".tar.gz") {
        Box::new(flate2::read::GzDecoder::new(file))
    } else if url.ends_with(".tar.xz") {
        Box::new(xz2::read::XzDecoder::new(file))
    } else {
        Box::new(zstd::stream::read::Decoder::new(file).map_err(|e| e.to_string())?)
    };
    Ok(tar::Archive::new(reader))
}

/// Unpacks into a scratch folder first so a failed extraction never leaves a half-installed runner.
fn extract(archive: &Path, url: &str, target: &Path, tag: &str, rename_to_tag: bool) -> Result<(), String> {
    let scratch = target.join(format!(".{tag}.extract"));
    let _ = fs::remove_dir_all(&scratch);
    fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    let result = (|| {
        open_archive(archive, url)?.unpack(&scratch).map_err(|e| format!("Extraction failed: {e}"))?;
        let entries: Vec<_> = fs::read_dir(&scratch).map_err(|e| e.to_string())?.flatten().collect();
        let single = entries.len() == 1;
        for entry in entries {
            let name = if rename_to_tag && single { tag.to_string() } else { entry.file_name().to_string_lossy().into_owned() };
            let dest = target.join(&name);
            if dest.exists() {
                return Err(format!("{name} is already installed"));
            }
            fs::rename(entry.path(), dest).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&scratch);
    result
}

#[tauri::command]
pub async fn install_runner(app: AppHandle, source: String, tag: String, url: String, target: String) -> Result<(), String> {
    let target = PathBuf::from(target);
    let (_, kind, prefix) = SOURCES.iter().find(|(id, _, _)| *id == source).ok_or("Unknown release source")?;
    if !url.starts_with(prefix) || ![".tar.gz", ".tar.xz", ".tar.zst"].iter().any(|e| url.ends_with(e)) {
        return Err("This download is not allowed".into());
    }
    if tag.is_empty() || tag.contains(['/', '\\']) || tag.starts_with('.') {
        return Err("Invalid release tag".into());
    }
    let location = managed_location(&target).filter(|l| l.kind == *kind).ok_or("This release cannot be installed to that location")?;
    let rename_to_tag = location.rename_to_tag;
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

        let (archive, target, url, tag) = (archive.clone(), target.clone(), url.clone(), tag.clone());
        tauri::async_runtime::spawn_blocking(move || extract(&archive, &url, &target, &tag, rename_to_tag)).await.map_err(|e| e.to_string())?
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
    let managed = locations().iter().any(|l| !l.kind.is_empty() && l.path == parent) && !path.is_symlink() && path.is_dir();
    if !managed || parent == home() {
        return Err("This folder is not a managed runner".into());
    }
    tauri::async_runtime::spawn_blocking(move || fs::remove_dir_all(&path).map_err(|e| e.to_string())).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tar_bytes() -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        let data = b"hello";
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, "dxvk-9.9/x64/d3d11.dll", &data[..]).unwrap();
        builder.into_inner().unwrap()
    }

    fn roundtrip(ext: &str, compressed: Vec<u8>, rename: bool, expected: &str) {
        let dir = std::env::temp_dir().join(format!("pdb-extract-{}-{}", ext.replace('.', ""), rename));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("a.download");
        fs::write(&archive, compressed).unwrap();
        extract(&archive, &format!("https://x/y{ext}"), &dir, "v9.9", rename).unwrap();
        assert!(dir.join(expected).join("x64/d3d11.dll").is_file(), "{ext}");
        assert!(!dir.join(".v9.9.extract").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn extracts_all_formats() {
        let tar = tar_bytes();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&tar).unwrap();
        roundtrip(".tar.gz", gz.finish().unwrap(), false, "dxvk-9.9");
        let mut xz = xz2::write::XzEncoder::new(Vec::new(), 1);
        xz.write_all(&tar).unwrap();
        roundtrip(".tar.xz", xz.finish().unwrap(), true, "v9.9");
        roundtrip(".tar.zst", zstd::encode_all(&tar[..], 1).unwrap(), false, "dxvk-9.9");
    }
}

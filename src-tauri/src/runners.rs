use crate::launchers::{config_home, data_home, flatpak, home};
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::os::unix::fs::{symlink, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(feature = "tauri-app")]
use tauri::{AppHandle, Emitter};

const USER_AGENT: &str = concat!("PenguinDB-Desktop/", env!("CARGO_PKG_VERSION"));
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// Release sources the app may download from: (source id, kind of runner, GitHub download prefix).
const SOURCES: [(&str, &str, &str); 10] = [
    (
        "ge-proton",
        "proton",
        "https://github.com/GloriousEggroll/proton-ge-custom/releases/download/",
    ),
    (
        "proton-cachyos",
        "proton",
        "https://github.com/CachyOS/proton-cachyos/releases/download/",
    ),
    (
        "umu-proton",
        "proton",
        "https://github.com/Open-Wine-Components/umu-proton/releases/download/",
    ),
    (
        "proton-sarek",
        "proton",
        "https://github.com/pythonlover02/Proton-Sarek/releases/download/",
    ),
    (
        "wine-ge",
        "wine",
        "https://github.com/GloriousEggroll/wine-ge-custom/releases/download/",
    ),
    (
        "wine-lutris",
        "wine",
        "https://github.com/lutris/wine/releases/download/",
    ),
    (
        "wine-builds-kron4ek",
        "wine",
        "https://github.com/Kron4ek/Wine-Builds/releases/download/",
    ),
    (
        "wine-bottles",
        "wine",
        "https://github.com/bottlesdevs/wine/releases/download/",
    ),
    (
        "dxvk",
        "dxvk",
        "https://github.com/doitsujin/dxvk/releases/download/",
    ),
    (
        "vkd3d-proton",
        "vkd3d",
        "https://github.com/HansKristian-Work/vkd3d-proton/releases/download/",
    ),
];

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Runner {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub shared_link: bool,
}

#[derive(Clone, Serialize)]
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
pub(crate) struct Progress {
    pub(crate) tag: String,
    pub(crate) stage: &'static str,
    pub(crate) downloaded: u64,
    pub(crate) total: u64,
}

pub(crate) struct Location {
    pub(crate) launcher: &'static str,
    pub(crate) label: &'static str,
    pub(crate) path: PathBuf,
    pub(crate) flatpak: bool,
    /// Runner kind this directory accepts (empty when the app does not manage it).
    pub(crate) kind: &'static str,
    /// Lutris names DXVK/VKD3D folders after the release tag.
    pub(crate) rename_to_tag: bool,
    /// Directory that must exist for the location to be considered present.
    anchor: PathBuf,
}

pub(crate) fn locations() -> Vec<Location> {
    let loc = |launcher, label, anchor: PathBuf, rel: &str, flatpak, kind| Location {
        launcher,
        label,
        path: anchor.join(rel),
        anchor,
        flatpak,
        kind,
        rename_to_tag: false,
    };
    let lutris = |label, rel: &str, kind, flatpak, anchor: PathBuf| Location {
        rename_to_tag: true,
        ..loc("lutris", label, anchor, rel, flatpak, kind)
    };
    let steam_flatpak = flatpak("com.valvesoftware.Steam").join(".local/share/Steam");
    let heroic_flatpak = flatpak("com.heroicgameslauncher.hgl").join("config/heroic");
    let lutris_native = data_home().join("lutris");
    let lutris_flatpak = flatpak("net.lutris.Lutris").join("data/lutris");
    let bottles_native = data_home().join("bottles");
    let bottles_flatpak = flatpak("com.usebottles.bottles").join("data/bottles");
    vec![
        loc(
            "steam",
            "Steam compatibility tools",
            data_home().join("Steam"),
            "compatibilitytools.d",
            false,
            "proton",
        ),
        loc(
            "steam",
            "Steam compatibility tools",
            steam_flatpak,
            "compatibilitytools.d",
            true,
            "proton",
        ),
        loc(
            "heroic",
            "Heroic Proton",
            config_home().join("heroic"),
            "tools/proton",
            false,
            "proton",
        ),
        loc(
            "heroic",
            "Heroic Proton",
            heroic_flatpak.clone(),
            "tools/proton",
            true,
            "proton",
        ),
        loc(
            "heroic",
            "Heroic Wine",
            config_home().join("heroic"),
            "tools/wine",
            false,
            "wine",
        ),
        loc(
            "heroic",
            "Heroic Wine",
            heroic_flatpak,
            "tools/wine",
            true,
            "wine",
        ),
        loc(
            "lutris",
            "Lutris Wine runners",
            lutris_native.clone(),
            "runners/wine",
            false,
            "wine",
        ),
        loc(
            "lutris",
            "Lutris Wine runners",
            lutris_flatpak.clone(),
            "runners/wine",
            true,
            "wine",
        ),
        lutris(
            "Lutris DXVK",
            "runtimes/dxvk",
            "dxvk",
            false,
            lutris_native.clone(),
        ),
        lutris(
            "Lutris DXVK",
            "runtimes/dxvk",
            "dxvk",
            true,
            lutris_flatpak.clone(),
        ),
        lutris(
            "Lutris VKD3D",
            "runtimes/vkd3d",
            "vkd3d",
            false,
            lutris_native,
        ),
        lutris(
            "Lutris VKD3D",
            "runtimes/vkd3d",
            "vkd3d",
            true,
            lutris_flatpak,
        ),
        loc(
            "bottles",
            "Bottles runners",
            bottles_native.clone(),
            "runners",
            false,
            "wine",
        ),
        loc(
            "bottles",
            "Bottles runners",
            bottles_flatpak.clone(),
            "runners",
            true,
            "wine",
        ),
        loc(
            "bottles",
            "Bottles DXVK",
            bottles_native.clone(),
            "dxvk",
            false,
            "dxvk",
        ),
        loc(
            "bottles",
            "Bottles DXVK",
            bottles_flatpak.clone(),
            "dxvk",
            true,
            "dxvk",
        ),
        loc(
            "bottles",
            "Bottles VKD3D",
            bottles_native,
            "vkd3d",
            false,
            "vkd3d",
        ),
        loc(
            "bottles",
            "Bottles VKD3D",
            bottles_flatpak,
            "vkd3d",
            true,
            "vkd3d",
        ),
    ]
    .into_iter()
    .filter(|l| l.anchor.is_dir())
    .collect()
}

pub(crate) fn shared_root() -> Result<PathBuf, String> {
    let path = config_home().join("penguindb-desktop/runner-storage.json");
    match fs::read_to_string(&path) {
        Ok(text) => {
            let root: PathBuf = serde_json::from_str(&text).map_err(|e| {
                format!(
                    "Cannot read runner storage configuration {}: {e}",
                    path.display()
                )
            })?;
            if !root.is_absolute() {
                return Err("Configured runner storage path must be absolute.".into());
            }
            Ok(root)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(data_home().join("penguindb/runners"))
        }
        Err(e) => Err(format!(
            "Cannot read runner storage configuration {}: {e}",
            path.display()
        )),
    }
}

pub(crate) fn shared_locations() -> Result<Vec<Location>, String> {
    let root = shared_root()?;
    Ok([
        ("proton", "Shared Proton"),
        ("wine", "Shared Wine"),
        ("dxvk", "Shared DXVK"),
        ("vkd3d", "Shared VKD3D"),
    ]
    .into_iter()
    .map(|(kind, label)| Location {
        launcher: "shared",
        label,
        path: root.join(kind),
        anchor: root.clone(),
        flatpak: false,
        kind,
        rename_to_tag: false,
    })
    .collect())
}

pub(crate) fn all_locations() -> Result<Vec<Location>, String> {
    Ok(locations().into_iter().chain(shared_locations()?).collect())
}

fn dir_size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_dir() {
        fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| dir_size(&e.path()))
            .sum()
    } else {
        meta.len()
    }
}

pub(crate) fn shared_link_in(path: &Path, shared: &[Location]) -> bool {
    let Ok(target) = fs::read_link(path) else {
        return false;
    };
    target.is_absolute()
        && target.parent().is_some_and(|parent| {
            shared.iter().any(|l| {
                l.path == parent
                    || fs::canonicalize(&l.path)
                        .ok()
                        .zip(fs::canonicalize(parent).ok())
                        .is_some_and(|(a, b)| a == b)
            })
        })
}

fn shared_link(path: &Path) -> Result<bool, String> {
    Ok(shared_link_in(path, &shared_locations()?))
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn list_runners() -> Result<Vec<RunnerDir>, String> {
    tokio::task::spawn_blocking(|| {
        all_locations()?
            .into_iter()
            .map(|l| -> Result<RunnerDir, String> {
                let mut runners = Vec::new();
                let entries = match fs::read_dir(&l.path) {
                    Ok(entries) => Some(entries),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                    Err(e) => return Err(format!("Cannot list {}: {e}", l.path.display())),
                };
                for entry in entries.into_iter().flatten() {
                    let entry =
                        entry.map_err(|e| format!("Cannot list {}: {e}", l.path.display()))?;
                    if entry.file_name().to_string_lossy().starts_with('.') {
                        continue;
                    }
                    let path = entry.path();
                    let is_link = shared_link(&path)?;
                    if path.is_dir() || is_link {
                        runners.push(Runner {
                            name: entry.file_name().to_string_lossy().into_owned(),
                            path: path.display().to_string(),
                            size: dir_size(&path),
                            shared_link: is_link,
                        });
                    }
                }
                runners.sort_by_key(|r| std::cmp::Reverse(r.name.to_lowercase()));
                Ok(RunnerDir {
                    launcher: l.launcher,
                    label: l.label,
                    path: l.path.display().to_string(),
                    flatpak: l.flatpak,
                    installable: !l.kind.is_empty(),
                    kind: l.kind,
                    runners,
                })
            })
            .collect::<Result<Vec<_>, String>>()
    })
    .await
    .map_err(|e| e.to_string())?
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| e.to_string())
}

fn managed_location(path: &Path) -> Result<Option<Location>, String> {
    Ok(all_locations()?
        .into_iter()
        .find(|l| !l.kind.is_empty() && l.path == path))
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
fn extract(
    archive: &Path,
    url: &str,
    target: &Path,
    tag: &str,
    rename_to_tag: bool,
    shared: bool,
) -> Result<Vec<PathBuf>, String> {
    let scratch = target.join(format!(
        ".{tag}.{}.{}.extract",
        std::process::id(),
        TEMP_ID.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&scratch).map_err(|e| e.to_string())?;
    let mut scratch_moved = false;
    let result = (|| {
        open_archive(archive, url)?
            .unpack(&scratch)
            .map_err(|e| format!("Extraction failed: {e}"))?;
        let entries: Vec<_> = fs::read_dir(&scratch)
            .map_err(|e| e.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        let single = entries.len() == 1;
        if shared && entries.is_empty() {
            return Err("The runner archive is empty.".into());
        }
        if shared && single && !entries[0].file_type().map_err(|e| e.to_string())?.is_dir() {
            return Err("The runner archive does not contain a runner directory.".into());
        }
        if shared && !single {
            let dest = target.join(tag);
            if fs::symlink_metadata(&dest).is_ok() {
                return Err(format!("{tag} is already installed"));
            }
            fs::rename(&scratch, &dest).map_err(|e| e.to_string())?;
            scratch_moved = true;
            return Ok(vec![dest]);
        }
        let mut installed = Vec::new();
        for entry in entries {
            let name = if rename_to_tag && single {
                tag.to_string()
            } else {
                entry.file_name().to_string_lossy().into_owned()
            };
            let dest = target.join(&name);
            if fs::symlink_metadata(&dest).is_ok() {
                return Err(format!("{name} is already installed"));
            }
            fs::rename(entry.path(), &dest).map_err(|e| e.to_string())?;
            installed.push(dest);
        }
        Ok(installed)
    })();
    let cleanup = if scratch_moved {
        Ok(())
    } else {
        fs::remove_dir_all(&scratch).map_err(|e| {
            format!(
                "Cannot remove temporary extraction directory {}: {e}",
                scratch.display()
            )
        })
    };
    match (result, cleanup) {
        (Ok(installed), Ok(())) => Ok(installed),
        (Err(e), Ok(())) => Err(e),
        (Ok(_), Err(e)) => Err(e),
        (Err(e), Err(cleanup)) => Err(format!("{e}; {cleanup}")),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub linked: usize,
    pub warnings: Vec<String>,
}

pub(crate) fn flatpak_id(launcher: &str) -> Option<&'static str> {
    match launcher {
        "steam" => Some("com.valvesoftware.Steam"),
        "heroic" => Some("com.heroicgameslauncher.hgl"),
        "lutris" => Some("net.lutris.Lutris"),
        "bottles" => Some("com.usebottles.bottles"),
        _ => None,
    }
}

fn link_runner(runner: &Path, tag: &str, locations: &[Location]) -> InstallResult {
    let mut result = InstallResult {
        linked: 0,
        warnings: Vec::new(),
    };
    for location in locations {
        let Some(name) = (if location.rename_to_tag {
            Some(std::ffi::OsStr::new(tag))
        } else {
            runner.file_name()
        }) else {
            result.warnings.push(format!(
                "{}: shared runner has no directory name.",
                location.label
            ));
            continue;
        };
        let link = location.path.join(name);
        if let Err(e) = fs::create_dir_all(&location.path).and_then(|_| symlink(runner, &link)) {
            result.warnings.push(format!(
                "{}{}: could not link {}: {e}",
                location.label,
                if location.flatpak { " (Flatpak)" } else { "" },
                link.display()
            ));
        } else {
            result.linked += 1;
        }
    }
    result
}

fn remove_shared_links(target: &Path, locations: &[Location]) -> Result<(), String> {
    for dest in locations {
        let entries = match fs::read_dir(&dest.path) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("Cannot inspect {}: {e}", dest.path.display())),
        };
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            if entry.file_type().map_err(|e| e.to_string())?.is_symlink() {
                match fs::canonicalize(entry.path()) {
                    Ok(path) if path == target => {
                        fs::remove_file(entry.path()).map_err(|e| e.to_string())?
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => {
                        return Err(format!(
                            "Cannot inspect link {}: {e}",
                            entry.path().display()
                        ))
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
#[cfg(feature = "tauri-app")]
pub async fn install_runner(
    app: AppHandle,
    source: String,
    tag: String,
    url: String,
    target: String,
    share: bool,
    allow_flatpak: bool,
) -> Result<InstallResult, String> {
    install_runner_with_progress(
        source,
        tag,
        url,
        target,
        share,
        allow_flatpak,
        move |progress| {
            let _ = app.emit("runner-progress", progress);
        },
    )
    .await
}

pub(crate) async fn install_runner_with_progress(
    source: String,
    tag: String,
    url: String,
    target: String,
    share: bool,
    allow_flatpak: bool,
    report: impl Fn(Progress) + Send + Sync,
) -> Result<InstallResult, String> {
    let _guard = crate::runner_migration::begin_runner_operation()?;
    let target = PathBuf::from(target);
    let (_, kind, prefix) = SOURCES
        .iter()
        .find(|(id, _, _)| *id == source)
        .ok_or("Unknown release source")?;
    if !url.starts_with(prefix)
        || ![".tar.gz", ".tar.xz", ".tar.zst"]
            .iter()
            .any(|e| url.ends_with(e))
    {
        return Err("This download is not allowed".into());
    }
    if tag.is_empty() || tag.contains(['/', '\\']) || tag.starts_with('.') {
        return Err("Invalid release tag".into());
    }
    let location = managed_location(&target)?
        .filter(|l| l.kind == *kind)
        .ok_or("This release cannot be installed to that location")?;
    if share != (location.launcher == "shared") {
        return Err("The selected installation location does not match the sharing option.".into());
    }
    if !target.is_absolute() {
        return Err("Runner installation paths must be absolute.".into());
    }
    let rename_to_tag = location.rename_to_tag;
    fs::create_dir_all(&target).map_err(|e| e.to_string())?;

    let emit = |stage: &'static str, downloaded: u64, total: u64| {
        report(Progress {
            tag: tag.clone(),
            stage,
            downloaded,
            total,
        });
    };

    let archive = target.join(format!(
        ".{tag}.{}.{}.download",
        std::process::id(),
        TEMP_ID.fetch_add(1, Ordering::Relaxed)
    ));
    let mut created = false;
    let result = async {
        let mut response = client()?
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("Download failed: {e}"))?;
        if !response.status().is_success() {
            return Err(format!("Download failed: {}", response.status()));
        }
        let total = response.content_length().unwrap_or(0);
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&archive)
            .map_err(|e| e.to_string())?;
        created = true;
        let mut downloaded = 0;
        let mut last_emit = 0;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| format!("Download failed: {e}"))?
        {
            file.write_all(&chunk).map_err(|e| e.to_string())?;
            downloaded += chunk.len() as u64;
            if downloaded - last_emit > 512 * 1024 {
                last_emit = downloaded;
                emit("download", downloaded, total);
            }
        }
        file.flush().map_err(|e| e.to_string())?;
        emit("extract", downloaded, total);

        let (archive, target, url, tag) =
            (archive.clone(), target.clone(), url.clone(), tag.clone());
        tokio::task::spawn_blocking(move || {
            extract(&archive, &url, &target, &tag, rename_to_tag, share)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    .await;

    let cleanup = if created {
        fs::remove_file(&archive).map_err(|e| {
            format!(
                "Cannot remove temporary download {}: {e}",
                archive.display()
            )
        })
    } else {
        Ok(())
    };
    emit(
        if result.is_ok() && cleanup.is_ok() {
            "done"
        } else {
            "failed"
        },
        0,
        0,
    );
    let installed = match (result, cleanup) {
        (Ok(installed), Ok(())) => installed,
        (Err(e), Ok(())) => return Err(e),
        (Ok(_), Err(e)) => return Err(e),
        (Err(e), Err(cleanup)) => return Err(format!("{e}; {cleanup}")),
    };
    if !share {
        return Ok(InstallResult {
            linked: 0,
            warnings: Vec::new(),
        });
    }
    let runner = &installed[0];
    let mut compatible = Vec::new();
    let mut warnings = Vec::new();
    let shared_root = shared_root()?;
    for location in locations().into_iter().filter(|l| l.kind == *kind) {
        if location.flatpak {
            let Some(id) = flatpak_id(location.launcher) else {
                warnings.push(format!("{}: unknown Flatpak application.", location.label));
                continue;
            };
            if allow_flatpak {
                let permission = format!("--filesystem={}:ro", shared_root.display());
                match std::process::Command::new("flatpak")
                    .args(["override", "--user", &permission, id])
                    .output()
                {
                    Ok(output) if output.status.success() => {}
                    Ok(output) => {
                        warnings.push(format!(
                            "{}: cannot grant Flatpak access: {}",
                            location.label,
                            String::from_utf8_lossy(&output.stderr).trim()
                        ));
                        continue;
                    }
                    Err(e) => {
                        warnings.push(format!(
                            "{}: cannot grant Flatpak access: {e}",
                            location.label
                        ));
                        continue;
                    }
                }
            } else {
                warnings.push(format!("{} ({id}, Flatpak): the link requires read access to {}; grant it with Flatseal or flatpak override if not already allowed.", location.label, shared_root.display()));
            }
        }
        compatible.push(location);
    }
    let mut outcome = link_runner(runner, &tag, &compatible);
    outcome.warnings.extend(warnings);
    if outcome.linked == 0 && outcome.warnings.is_empty() {
        outcome.warnings.push(
            "No compatible launchers were detected; the runner remains in the shared store.".into(),
        );
    }
    Ok(outcome)
}

#[derive(Serialize)]
pub struct InspectionResult {
    pub matches: bool,
    pub detail: String,
    pub backup: Option<String>,
}

fn check_or_replace_runner(
    original: &Path,
    reference: &Path,
    meta: &fs::Metadata,
    reinstall: bool,
    preserve_scratch: &mut bool,
) -> Result<InspectionResult, String> {
    if !reinstall {
        return Ok(
            match crate::runner_migration::verify_tree(original, reference, &mut |_| {}) {
                Ok(()) => InspectionResult {
                    matches: true,
                    detail: "Files match the downloaded release archive.".into(),
                    backup: None,
                },
                Err(e) => InspectionResult {
                    matches: false,
                    detail: format!("Could not verify an exact match: {e}"),
                    backup: None,
                },
            },
        );
    }
    let current = fs::symlink_metadata(original).map_err(|e| e.to_string())?;
    if !current.is_dir()
        || current.file_type().is_symlink()
        || current.dev() != meta.dev()
        || current.ino() != meta.ino()
    {
        return Err("The runner changed during download; it was not replaced.".into());
    }
    let target = original.parent().ok_or("Invalid runner path")?;
    let backup = target.join(format!(
        ".penguindb-reinstall-backup-{}-{}",
        std::process::id(),
        TEMP_ID.fetch_add(1, Ordering::Relaxed)
    ));
    crate::runner_migration::rename_atomic(original, reference, libc::RENAME_EXCHANGE)?;
    if let Err(e) =
        crate::runner_migration::rename_atomic(reference, &backup, libc::RENAME_NOREPLACE)
    {
        *preserve_scratch = true;
        return Err(format!(
            "Runner was reinstalled; its original remains at {}: {e}",
            reference.display()
        ));
    }
    Ok(InspectionResult {
        matches: true,
        detail: "Reinstalled from the downloaded release archive.".into(),
        backup: Some(backup.display().to_string()),
    })
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
#[cfg(feature = "tauri-app")]
pub async fn inspect_runner(
    app: AppHandle,
    source: String,
    tag: String,
    url: String,
    target: String,
    name: String,
    reinstall: bool,
) -> Result<InspectionResult, String> {
    inspect_runner_with_progress(source, tag, url, target, name, reinstall, move |progress| {
        if let Err(error) = app.emit("runner-progress", progress) {
            eprintln!("Cannot report runner progress: {error}");
        }
    })
    .await
}

pub(crate) async fn inspect_runner_with_progress(
    source: String,
    tag: String,
    url: String,
    target: String,
    name: String,
    reinstall: bool,
    report: impl Fn(Progress) + Send + Sync,
) -> Result<InspectionResult, String> {
    let _guard = crate::runner_migration::begin_runner_operation()?;
    let target = PathBuf::from(target);
    let (_, kind, prefix) = SOURCES
        .iter()
        .find(|(id, _, _)| *id == source)
        .ok_or("Unknown release source")?;
    if !url.starts_with(prefix)
        || ![".tar.gz", ".tar.xz", ".tar.zst"]
            .iter()
            .any(|e| url.ends_with(e))
    {
        return Err("This download is not allowed".into());
    }
    if tag.is_empty()
        || tag.contains(['/', '\\'])
        || tag.starts_with('.')
        || name.is_empty()
        || name.contains(['/', '\\'])
        || name.starts_with('.')
    {
        return Err("Invalid release tag or runner name.".into());
    }
    let location = managed_location(&target)?
        .filter(|l| l.kind == *kind)
        .ok_or("This release cannot be managed at that location")?;
    let original = target.join(&name);
    let meta = fs::symlink_metadata(&original)
        .map_err(|e| format!("Cannot inspect {}: {e}", original.display()))?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err("Choose an actual runner folder, not a link.".into());
    }
    let scratch = crate::runner_migration::unique_dir(&target, "inspect")?;
    let archive = scratch.join(".archive");
    let emit = |stage: &'static str, downloaded: u64, total: u64| {
        report(Progress {
            tag: tag.clone(),
            stage,
            downloaded,
            total,
        });
    };
    let mut preserve_scratch = false;
    let result = async {
        let mut response = client()?.get(&url).send().await.map_err(|e| format!("Download failed: {e}"))?;
        if !response.status().is_success() { return Err(format!("Download failed: {}", response.status())); }
        let total = response.content_length().unwrap_or(0);
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&archive).map_err(|e| e.to_string())?;
        let mut downloaded = 0;
        let mut last_emit = 0;
        while let Some(chunk) = response.chunk().await.map_err(|e| format!("Download failed: {e}"))? {
            file.write_all(&chunk).map_err(|e| e.to_string())?;
            downloaded += chunk.len() as u64;
            if downloaded - last_emit > 512 * 1024 { last_emit = downloaded; emit("download", downloaded, total); }
        }
        file.flush().map_err(|e| e.to_string())?;
        drop(file);
        emit("extract", downloaded, total);
        let extract_dir = scratch.join("unpacked");
        fs::create_dir(&extract_dir).map_err(|e| e.to_string())?;
        let (archive_copy, url_copy, tag_copy, extract_copy) = (archive.clone(), url.clone(), tag.clone(), extract_dir.clone());
        let rename = location.rename_to_tag;
        let shared = location.launcher == "shared";
        let extracted = tokio::task::spawn_blocking(move || extract(&archive_copy, &url_copy, &extract_copy, &tag_copy, rename, shared))
            .await.map_err(|e| e.to_string())??;
        if extracted.len() != 1 || extracted[0].file_name() != Some(std::ffi::OsStr::new(&name)) {
            return Err(format!("The downloaded release does not match runner folder {name}; it cannot be verified or replaced safely."));
        }
        let reference = extracted[0].clone();
        let actual = original.clone();
        preserve_scratch = reinstall;
        let (inspection, preserve) = tokio::task::spawn_blocking(move || {
            let mut preserve = false;
            let result = check_or_replace_runner(&actual, &reference, &meta, reinstall, &mut preserve);
            (result, preserve)
        }).await.map_err(|e| e.to_string())?;
        preserve_scratch = preserve;
        inspection
    }.await;
    let cleanup = if preserve_scratch {
        Ok(())
    } else {
        fs::remove_dir_all(&scratch).map_err(|e| {
            format!(
                "Cannot remove temporary download {}: {e}",
                scratch.display()
            )
        })
    };
    emit(
        if result.is_ok() && cleanup.is_ok() {
            "done"
        } else {
            "failed"
        },
        0,
        0,
    );
    match (result, cleanup) {
        (Ok(result), Ok(())) => Ok(result),
        (Err(e), Ok(())) => Err(e),
        (Ok(_), Err(e)) => Err(e),
        (Err(e), Err(cleanup)) => Err(format!("{e}; {cleanup}")),
    }
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn remove_runner(path: String) -> Result<(), String> {
    let _guard = crate::runner_migration::begin_runner_operation()?;
    let path = PathBuf::from(path);
    let parent = path.parent().ok_or("Invalid path")?;
    let location = managed_location(parent)?.ok_or("This folder is not a managed runner")?;
    let metadata = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
    if parent == home() {
        return Err("This folder is not a managed runner".into());
    }
    tokio::task::spawn_blocking(move || {
        if metadata.file_type().is_symlink() {
            if location.launcher == "shared" {
                return Err("Shared runners cannot be symbolic links.".into());
            }
            if !shared_link(&path)? {
                return Err("This link does not point to a shared runner.".into());
            }
            return fs::remove_file(&path).map_err(|e| e.to_string());
        }
        if !metadata.is_dir() {
            return Err("This folder is not a managed runner".into());
        }
        if location.launcher == "shared" {
            let target = fs::canonicalize(&path).map_err(|e| e.to_string())?;
            let destinations: Vec<_> = locations()
                .into_iter()
                .filter(|l| l.kind == location.kind)
                .collect();
            remove_shared_links(&target, &destinations)?;
        }
        fs::remove_dir_all(&path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn verification_and_reinstall_preserve_the_original_backup() {
        let dir =
            crate::runner_migration::unique_dir(&std::env::temp_dir(), "inspection-test").unwrap();
        let original = dir.join("runner");
        let reference = dir.join("downloaded");
        fs::create_dir(&original).unwrap();
        fs::create_dir(&reference).unwrap();
        fs::write(original.join("file"), b"original").unwrap();
        fs::write(reference.join("file"), b"original").unwrap();
        let meta = fs::symlink_metadata(&original).unwrap();
        let mut preserve = false;
        assert!(
            check_or_replace_runner(&original, &reference, &meta, false, &mut preserve)
                .unwrap()
                .matches
        );
        fs::write(reference.join("file"), b"new").unwrap();
        assert!(
            !check_or_replace_runner(&original, &reference, &meta, false, &mut preserve)
                .unwrap()
                .matches
        );
        let outcome =
            check_or_replace_runner(&original, &reference, &meta, true, &mut preserve).unwrap();
        assert_eq!(fs::read(original.join("file")).unwrap(), b"new");
        assert_eq!(
            fs::read(PathBuf::from(outcome.backup.unwrap()).join("file")).unwrap(),
            b"original"
        );
        assert!(!preserve);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reinstall_rejects_replaced_runner_after_download() {
        let dir =
            crate::runner_migration::unique_dir(&std::env::temp_dir(), "inspection-race").unwrap();
        let original = dir.join("runner");
        let reference = dir.join("downloaded");
        fs::create_dir(&original).unwrap();
        fs::create_dir(&reference).unwrap();
        let meta = fs::symlink_metadata(&original).unwrap();
        fs::rename(&original, dir.join("old")).unwrap();
        fs::create_dir(&original).unwrap();
        assert!(check_or_replace_runner(&original, &reference, &meta, true, &mut false).is_err());
        assert!(original.is_dir() && reference.is_dir() && dir.join("old").is_dir());
        fs::remove_dir_all(&dir).unwrap();
    }

    fn tar_bytes() -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        let data = b"hello";
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, "dxvk-9.9/x64/d3d11.dll", &data[..])
            .unwrap();
        builder.into_inner().unwrap()
    }

    fn roundtrip(ext: &str, compressed: Vec<u8>, rename: bool, expected: &str) {
        let dir =
            std::env::temp_dir().join(format!("pdb-extract-{}-{}", ext.replace('.', ""), rename));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("a.download");
        fs::write(&archive, compressed).unwrap();
        extract(
            &archive,
            &format!("https://x/y{ext}"),
            &dir,
            "v9.9",
            rename,
            false,
        )
        .unwrap();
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
        roundtrip(
            ".tar.zst",
            zstd::encode_all(&tar[..], 1).unwrap(),
            false,
            "dxvk-9.9",
        );
    }

    fn location(path: PathBuf, rename_to_tag: bool) -> Location {
        Location {
            launcher: "test",
            label: "Test",
            anchor: path.clone(),
            path,
            flatpak: false,
            kind: "dxvk",
            rename_to_tag,
        }
    }

    #[test]
    fn shared_links_preserve_existing_files_and_remove_only_matching_links() {
        let dir = std::env::temp_dir().join(format!(
            "pdb-links-{}-{}",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let store = dir.join("shared");
        let runner = store.join("dxvk-9.9");
        fs::create_dir_all(&runner).unwrap();
        let first = dir.join("first");
        let second = dir.join("second");
        let conflict = dir.join("conflict");
        fs::create_dir_all(conflict.join("dxvk-9.9")).unwrap();
        let destinations = vec![
            location(first.clone(), false),
            location(second.clone(), true),
            location(conflict.clone(), false),
        ];
        let result = link_runner(&runner, "v9.9", &destinations);
        assert_eq!(result.linked, 2);
        assert_eq!(result.warnings.len(), 1);
        assert_eq!(fs::read_link(first.join("dxvk-9.9")).unwrap(), runner);
        assert_eq!(fs::read_link(second.join("v9.9")).unwrap(), runner);
        assert!(conflict.join("dxvk-9.9").is_dir());
        assert!(shared_link_in(
            &first.join("dxvk-9.9"),
            &[location(store, false)]
        ));
        fs::remove_file(first.join("dxvk-9.9")).unwrap();
        assert!(runner.is_dir());
        assert!(second.join("v9.9").is_dir());
        remove_shared_links(&fs::canonicalize(&runner).unwrap(), &destinations).unwrap();
        assert!(!second.join("v9.9").exists());
        assert!(runner.is_dir());
        assert!(conflict.join("dxvk-9.9").is_dir());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn shared_link_is_recognized_through_old_storage_alias() {
        let dir = crate::runner_migration::unique_dir(&std::env::temp_dir(), "storage-alias-test")
            .unwrap();
        let current = dir.join("new/proton");
        fs::create_dir_all(current.join("GE")).unwrap();
        symlink(dir.join("new"), dir.join("old")).unwrap();
        let link = dir.join("launcher-link");
        symlink(dir.join("old/proton/GE"), &link).unwrap();
        assert!(shared_link_in(&link, &[location(current, false)]));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn shared_extraction_wraps_multiple_top_level_entries() {
        let dir = std::env::temp_dir().join(format!(
            "pdb-archive-{}-{}",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let mut builder = tar::Builder::new(Vec::new());
        for name in ["one/file", "two/file"] {
            let mut header = tar::Header::new_gnu();
            header.set_size(1);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, name, &b"x"[..]).unwrap();
        }
        let tar = builder.into_inner().unwrap();
        let archive = dir.join("download");
        fs::write(&archive, zstd::encode_all(&tar[..], 1).unwrap()).unwrap();
        let installed = extract(
            &archive,
            "https://example.test/a.tar.zst",
            &dir,
            "v1",
            false,
            true,
        )
        .unwrap();
        assert_eq!(installed, vec![dir.join("v1")]);
        assert!(dir.join("v1/one/file").is_file());
        assert!(dir.join("v1/two/file").is_file());
        assert!(!dir.join("one").exists());
        assert!(!dir.join("two").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}

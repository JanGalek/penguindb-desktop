//! Writes environment profiles into the configuration of Steam, Lutris and Heroic.

use crate::launchers::{config_home, find_heroic, find_lutris, find_steam, flatpak};
use crate::vdf;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub id: String,
    pub env: Vec<(String, String)>,
    pub wrappers: Vec<String>,
    pub args: String,
}

#[derive(Deserialize)]
pub struct SteamChange {
    pub appid: String,
    pub options: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamStatus {
    pub installed: bool,
    pub running: bool,
    pub flatpak: bool,
}

/// Keeps the first untouched copy of a file so an unwanted change can always be undone.
fn backup(path: &Path) {
    let mut name = path.as_os_str().to_owned();
    name.push(".penguindb.bak");
    let bak = PathBuf::from(name);
    if !bak.exists() {
        let _ = fs::copy(path, bak);
    }
}

fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    let mut name = path.as_os_str().to_owned();
    name.push(".penguindb.tmp");
    let tmp = PathBuf::from(name);
    fs::write(&tmp, content).map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("Cannot replace {}: {e}", path.display()))
}

// ---- Steam ----

fn steam_running() -> bool {
    fs::read_dir("/proc").into_iter().flatten().flatten().any(|e| {
        e.file_name().to_string_lossy().chars().all(|c| c.is_ascii_digit()) && fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim() == "steam")
    })
}

fn steam_command(is_flatpak: bool, args: &[&str]) -> Command {
    let mut cmd = if is_flatpak {
        let mut c = Command::new("flatpak");
        c.args(["run", "com.valvesoftware.Steam"]);
        c
    } else {
        Command::new("steam")
    };
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd
}

fn set_launch_options(root: &Path, changes: &[SteamChange]) -> Result<usize, String> {
    let mut written = 0;
    for user in fs::read_dir(root.join("userdata")).into_iter().flatten().flatten() {
        let path = user.path().join("config/localconfig.vdf");
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let mut tree = vdf::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let store = vdf::child(&mut tree, "UserLocalConfigStore")?;
        let software = vdf::child(store, "Software")?;
        let valve = vdf::child(software, "Valve")?;
        let steam = vdf::child(valve, "Steam")?;
        let apps = vdf::child(steam, "apps")?;
        for change in changes {
            if !change.appid.chars().all(|c| c.is_ascii_digit()) || change.appid.is_empty() {
                return Err(format!("Invalid Steam app id: {}", change.appid));
            }
            vdf::set_value(vdf::child(apps, &change.appid)?, "LaunchOptions", &change.options);
        }
        backup(&path);
        write_atomic(&path, &vdf::serialize(&tree))?;
        written += 1;
    }
    if written == 0 {
        return Err("No Steam user profile found".into());
    }
    Ok(written)
}

#[tauri::command]
pub async fn steam_status() -> SteamStatus {
    tauri::async_runtime::spawn_blocking(|| {
        let found = find_steam();
        SteamStatus { installed: found.is_some(), running: steam_running(), flatpak: found.is_some_and(|(_, f)| f) }
    })
    .await
    .unwrap_or(SteamStatus { installed: false, running: false, flatpak: false })
}

/// Writes launch options. Steam rewrites localconfig.vdf on exit, so while it runs the change is
/// refused unless `restart` is set, in which case Steam is closed, patched and started again.
#[tauri::command]
pub async fn apply_steam(changes: Vec<SteamChange>, restart: bool) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (root, is_flatpak) = find_steam().ok_or("Steam was not found")?;
        let running = steam_running();
        if running && !restart {
            return Err("steam_running".to_string());
        }
        if running {
            steam_command(is_flatpak, &["-shutdown"]).status().map_err(|e| format!("Cannot ask Steam to quit: {e}"))?;
            let deadline = Instant::now() + Duration::from_secs(45);
            while steam_running() {
                if Instant::now() > deadline {
                    return Err("Steam did not close in time. Close it manually and try again.".into());
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        let written = if changes.is_empty() { 0 } else { set_launch_options(&root, &changes)? };
        if running {
            steam_command(is_flatpak, &[]).spawn().map_err(|e| format!("Cannot start Steam: {e}"))?;
        }
        Ok(format!("{written}:{running}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---- Lutris ----

fn lutris_config_file(root: &Path, is_flatpak: bool, slug: &str) -> Result<PathBuf, String> {
    let conn = Connection::open_with_flags(root.join("pga.db"), OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let configpath: String = conn
        .query_row("SELECT configpath FROM games WHERE slug = ?1 ORDER BY installed DESC LIMIT 1", [slug], |r| r.get(0))
        .map_err(|_| "Game not found in the Lutris database".to_string())?;
    if configpath.is_empty() || configpath.contains(['/', '\\']) || configpath.starts_with('.') {
        return Err("This Lutris game has no configuration file".into());
    }
    let dir = if is_flatpak { flatpak("net.lutris.Lutris").join("config/lutris/games") } else { config_home().join("lutris/games") };
    Ok(dir.join(format!("{configpath}.yml")))
}

fn yaml_map<'a>(value: &'a mut serde_yaml::Value, key: &str) -> Result<&'a mut serde_yaml::Mapping, String> {
    if value.is_null() {
        *value = serde_yaml::Value::Mapping(Default::default());
    }
    let map = value.as_mapping_mut().ok_or("Unexpected Lutris configuration layout")?;
    let entry = map.entry(key.into()).or_insert(serde_yaml::Value::Mapping(Default::default()));
    if entry.is_null() {
        *entry = serde_yaml::Value::Mapping(Default::default());
    }
    entry.as_mapping_mut().ok_or_else(|| format!("Unexpected Lutris value for \"{key}\""))
}

#[tauri::command]
pub async fn apply_lutris(setup: Setup) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (root, is_flatpak) = find_lutris().ok_or("Lutris was not found")?;
        let path = lutris_config_file(&root, is_flatpak, &setup.id)?;
        let text = fs::read_to_string(&path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        let mut doc: serde_yaml::Value = serde_yaml::from_str(&text).map_err(|e| format!("Invalid YAML in {}: {e}", path.display()))?;

        let system = yaml_map(&mut doc, "system")?;
        if !setup.env.is_empty() {
            let env = system.entry("env".into()).or_insert(serde_yaml::Value::Mapping(Default::default()));
            if env.is_null() {
                *env = serde_yaml::Value::Mapping(Default::default());
            }
            let env = env.as_mapping_mut().ok_or("Unexpected Lutris env layout")?;
            for (k, v) in &setup.env {
                env.insert(k.as_str().into(), v.as_str().into());
            }
        }
        if !setup.wrappers.is_empty() {
            system.insert("prefix_command".into(), setup.wrappers.join(" ").into());
        }
        if !setup.args.trim().is_empty() {
            yaml_map(&mut doc, "game")?.insert("args".into(), setup.args.trim().into());
        }

        backup(&path);
        write_atomic(&path, &serde_yaml::to_string(&doc).map_err(|e| e.to_string())?)?;
        Ok(path.display().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---- Heroic ----

#[tauri::command]
pub async fn apply_heroic(setup: Setup) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use serde_json::{json, Value};
        let (root, _) = find_heroic().ok_or("Heroic was not found")?;
        if setup.id.is_empty() || setup.id.contains(['/', '\\']) || setup.id.starts_with('.') {
            return Err("Invalid Heroic game id".into());
        }
        let dir = root.join("GamesConfig");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{}.json", setup.id));
        let mut doc: Value = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| format!("Invalid JSON in {}: {e}", path.display()))?,
            Err(_) => json!({}),
        };
        let top = doc.as_object_mut().ok_or("Unexpected Heroic configuration layout")?;
        let game = top.entry(setup.id.clone()).or_insert_with(|| json!({}));
        let game = game.as_object_mut().ok_or("Unexpected Heroic configuration layout")?;

        if !setup.env.is_empty() {
            // Heroic's own spelling of the key.
            let list = game.entry("enviromentOptions").or_insert_with(|| json!([]));
            let list = list.as_array_mut().ok_or("Unexpected Heroic environment layout")?;
            for (k, v) in &setup.env {
                match list.iter_mut().find(|e| e.get("key").and_then(Value::as_str) == Some(k)) {
                    Some(entry) => entry["value"] = json!(v),
                    None => list.push(json!({ "key": k, "value": v })),
                }
            }
        }
        if !setup.wrappers.is_empty() {
            let list = game.entry("wrapperOptions").or_insert_with(|| json!([]));
            let list = list.as_array_mut().ok_or("Unexpected Heroic wrapper layout")?;
            for wrapper in &setup.wrappers {
                let (exe, args) = wrapper.split_once(' ').unwrap_or((wrapper, ""));
                match list.iter_mut().find(|e| e.get("exe").and_then(Value::as_str) == Some(exe)) {
                    Some(entry) => entry["args"] = json!(args),
                    None => list.push(json!({ "exe": exe, "args": args })),
                }
            }
        }
        if !setup.args.trim().is_empty() {
            game.insert("launcherArgs".into(), json!(setup.args.trim()));
        }

        if path.exists() {
            backup(&path);
        }
        write_atomic(&path, &serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?)?;
        Ok(path.display().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
/// Starts a game through its launcher's URL handler (the launcher opens itself if needed).
#[tauri::command]
pub fn launch_game(launcher: String, id: String, nonsteam: bool) -> Result<(), String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) {
        return Err("Invalid game id".into());
    }
    let url = match launcher.as_str() {
        "steam" if nonsteam => {
            let appid: u64 = id.parse().map_err(|_| "Invalid shortcut id")?;
            format!("steam://rungameid/{}", (appid << 32) | 0x0200_0000)
        }
        "steam" => format!("steam://rungameid/{id}"),
        "lutris" => format!("lutris:rungame/{id}"),
        "heroic" => format!("heroic://launch/{id}"),
        _ => return Err("This launcher cannot start games from here".into()),
    };
    Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Cannot start the game: {e}"))
}


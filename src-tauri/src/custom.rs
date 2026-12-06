//! User-defined launchers: a named list of games started by a shell command, with their own environment.

use crate::apply::{CurrentSetup, Setup};
use crate::launchers::{config_home, LauncherInfo, LibraryGame};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[cfg(feature = "tauri-app")]
const PREFIX_VARS: [&str; 3] = [
    "WINEPREFIX",
    "STEAM_COMPAT_DATA_PATH",
    "STEAM_COMPAT_CLIENT_INSTALL_PATH",
];

pub const PREFIX: &str = "custom-";

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomGame {
    pub id: String,
    pub title: String,
    /// Shell command that starts the game, for example `wine ~/Games/foo/foo.exe`.
    pub command: String,
    pub cwd: String,
    pub cover: String,
    pub env: Vec<(String, String)>,
    pub wrappers: Vec<String>,
    pub args: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomLauncher {
    pub id: String,
    pub name: String,
    pub games: Vec<CustomGame>,
}

fn store_path() -> PathBuf {
    config_home()
        .join("penguindb-desktop")
        .join("custom-launchers.json")
}

fn load() -> Vec<CustomLauncher> {
    fs::read_to_string(store_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn store(list: &[CustomLauncher]) -> Result<(), String> {
    let path = store_path();
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(
        &tmp,
        serde_json::to_string_pretty(list).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// Time measured while a custom game runs, kept apart from the launchers file so that saving a launcher never resets it.
#[derive(Serialize, Deserialize, Clone, Default)]
struct Played {
    seconds: u64,
    last: i64,
}

fn played_path() -> PathBuf {
    config_home()
        .join("penguindb-desktop")
        .join("playtime.json")
}

fn load_played() -> std::collections::HashMap<String, Played> {
    fs::read_to_string(played_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn add_played(key: &str, seconds: u64, last: i64) {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = load_played();
    let entry = all.entry(key.to_string()).or_default();
    entry.seconds += seconds;
    entry.last = last;
    let path = played_path();
    if let (Some(dir), Ok(text)) = (path.parent(), serde_json::to_string(&all)) {
        let _ = fs::create_dir_all(dir);
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

fn validate(l: &CustomLauncher) -> Result<(), String> {
    if !valid_id(&l.id) {
        return Err("Invalid launcher id".into());
    }
    if l.name.trim().is_empty() {
        return Err("The launcher needs a name".into());
    }
    let mut seen = std::collections::HashSet::new();
    for g in &l.games {
        if !valid_id(&g.id) || !seen.insert(g.id.as_str()) {
            return Err(format!("Invalid or duplicate game id “{}”", g.id));
        }
        if g.title.trim().is_empty() || g.command.trim().is_empty() {
            return Err(format!("“{}” needs a title and a command", g.id));
        }
        if g.env
            .iter()
            .any(|(k, v)| k.is_empty() || k.contains(['=', '\0']) || v.contains('\0'))
        {
            return Err(format!("“{}” has an invalid environment variable", g.title));
        }
    }
    Ok(())
}

pub(crate) fn validate_custom_launcher(launcher: &CustomLauncher) -> Result<(), String> {
    validate(launcher)
}

pub fn scan() -> Vec<LauncherInfo> {
    let played = load_played();
    load()
        .into_iter()
        .map(|l| LauncherInfo {
            kind: format!("{PREFIX}{}", l.id),
            name: l.name,
            root: Some(store_path().display().to_string()),
            flatpak: false,
            games: l
                .games
                .into_iter()
                .map(|g| {
                    let p = played
                        .get(&format!("{PREFIX}{}/{}", l.id, g.id))
                        .cloned()
                        .unwrap_or_default();
                    let cover = (!g.cover.trim().is_empty()).then_some(g.cover);
                    LibraryGame {
                        id: g.id,
                        title: g.title,
                        installed: true,
                        cover,
                        nonsteam: false,
                        playtime: (p.seconds / 60) as u32,
                        last_played: p.last,
                    }
                })
                .collect(),
            error: None,
        })
        .collect()
}

fn game_of<'a>(
    list: &'a mut [CustomLauncher],
    kind: &str,
    id: &str,
) -> Result<&'a mut CustomGame, String> {
    let launcher = kind.strip_prefix(PREFIX).ok_or("Not a custom launcher")?;
    list.iter_mut()
        .find(|l| l.id == launcher)
        .and_then(|l| l.games.iter_mut().find(|g| g.id == id))
        .ok_or_else(|| "The game was not found".to_string())
}

pub fn read_setup(kind: &str, id: &str) -> Result<CurrentSetup, String> {
    let mut list = load();
    let g = game_of(&mut list, kind, id)?;
    Ok(CurrentSetup {
        raw: None,
        env: g.env.clone(),
        wrappers: g.wrappers.clone(),
        args: g.args.clone(),
    })
}

pub fn apply_setup(kind: &str, id: &str, setup: &Setup) -> Result<(), String> {
    let mut list = load();
    let game = game_of(&mut list, kind, id)?;
    let keys: std::collections::HashSet<_> =
        setup.env.iter().map(|(key, _)| key.as_str()).collect();
    game.env.retain(|(key, _)| !keys.contains(key.as_str()));
    game.env.extend(setup.env.iter().cloned());
    for wrapper in &setup.wrappers {
        if !game.wrappers.contains(wrapper) {
            game.wrappers.push(wrapper.clone());
        }
    }
    if !setup.args.trim().is_empty() && !game.args.contains(setup.args.trim()) {
        game.args = [game.args.trim(), setup.args.trim()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
    }
    let launcher_id = kind.strip_prefix(PREFIX).ok_or("Not a custom launcher")?;
    let launcher = list
        .iter()
        .find(|launcher| launcher.id == launcher_id)
        .ok_or("The custom launcher was not found")?;
    validate(launcher)?;
    store(&list)
}

#[cfg(feature = "tauri-app")]
pub fn launch(app: tauri::AppHandle, kind: &str, id: &str) -> Result<(), String> {
    launch_inner(
        kind,
        id,
        Some(Box::new(move || {
            let _ = tauri::Emitter::emit(&app, "game-ended", ());
        })),
    )
}

pub fn launch_native(kind: &str, id: &str) -> Result<(), String> {
    launch_inner(kind, id, None)
}

fn launch_inner(
    kind: &str,
    id: &str,
    on_ended: Option<Box<dyn FnOnce() + Send + 'static>>,
) -> Result<(), String> {
    let mut list = load();
    let g = game_of(&mut list, kind, id)?.clone();
    let mut line = String::from("exec ");
    for w in &g.wrappers {
        line.push_str(w);
        line.push(' ');
    }
    line.push_str(g.command.trim());
    if !g.args.trim().is_empty() {
        line.push(' ');
        line.push_str(g.args.trim());
    }
    let mut cmd = Command::new("sh");
    cmd.args(["-c", &line])
        .envs(g.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let cwd = g.cwd.trim();
    if !cwd.is_empty() {
        let dir = match cwd.strip_prefix("~/") {
            Some(rest) => crate::launchers::home().join(rest),
            None => PathBuf::from(cwd),
        };
        if !dir.is_dir() {
            return Err(format!(
                "The working directory {} does not exist",
                dir.display()
            ));
        }
        cmd.current_dir(dir);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Cannot start the game: {e}"))?;
    let key = format!("{kind}/{id}");
    let started = std::time::Instant::now();
    std::thread::spawn(move || {
        let _ = child.wait();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        add_played(&key, started.elapsed().as_secs(), now);
        if let Some(on_ended) = on_ended {
            on_ended();
        }
    });
    Ok(())
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn custom_list() -> Result<Vec<CustomLauncher>, String> {
    tokio::task::spawn_blocking(load)
        .await
        .map_err(|e| e.to_string())
}

/// Adds or replaces a launcher together with its games.
#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn custom_save(launcher: CustomLauncher) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        validate(&launcher)?;
        let mut list = load();
        match list.iter_mut().find(|l| l.id == launcher.id) {
            Some(existing) => *existing = launcher,
            None => list.push(launcher),
        }
        store(&list)
    })
    .await
    .map_err(|e| e.to_string())?
}

pub async fn restore_custom_launchers(restore: Vec<CustomLauncher>) -> Result<(), String> {
    tokio::task::spawn_blocking(move || store(&merge_restored_launchers(load(), restore)?))
        .await
        .map_err(|error| error.to_string())?
}

fn merge_restored_launchers(
    mut launchers: Vec<CustomLauncher>,
    restore: Vec<CustomLauncher>,
) -> Result<Vec<CustomLauncher>, String> {
    let mut restored_ids = std::collections::HashSet::new();
    for launcher in &restore {
        validate(launcher)?;
        if !restored_ids.insert(launcher.id.as_str()) {
            return Err(format!("Duplicate custom launcher ID “{}”", launcher.id));
        }
    }
    for launcher in restore {
        match launchers
            .iter_mut()
            .find(|existing| existing.id == launcher.id)
        {
            Some(existing) => *existing = launcher,
            None => launchers.push(launcher),
        }
    }
    Ok(launchers)
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn custom_delete(id: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let mut list = load();
        list.retain(|l| l.id != id);
        store(&list)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Saves a profile's variables, wrappers and arguments into a custom game.
#[cfg_attr(feature = "tauri-app", tauri::command)]
#[cfg(feature = "tauri-app")]
pub async fn apply_custom(launcher: String, setup: Setup) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let mut list = load();
        let g = game_of(&mut list, &launcher, &setup.id)?;
        let title = g.title.clone();
        // The prefix variables make the game start at all, so a profile never drops them.
        let mut env: Vec<(String, String)> = g
            .env
            .iter()
            .filter(|(k, _)| {
                PREFIX_VARS.contains(&k.as_str()) && !setup.env.iter().any(|(n, _)| n == k)
            })
            .cloned()
            .collect();
        env.extend(setup.env);
        g.env = env;
        g.wrappers = setup.wrappers;
        g.args = setup.args;
        store(&list)?;
        Ok(title)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_launchers() {
        let mut l = CustomLauncher {
            id: "mine".into(),
            name: "Mine".into(),
            games: vec![CustomGame {
                id: "a".into(),
                title: "A".into(),
                command: "true".into(),
                ..Default::default()
            }],
        };
        assert!(validate(&l).is_ok());
        l.games.push(l.games[0].clone());
        assert!(validate(&l).is_err());
        l.id = "../x".into();
        assert!(validate(&l).is_err());
    }

    #[test]
    fn backup_restore_replaces_matching_launchers_and_keeps_other_ones() {
        let current = vec![
            CustomLauncher {
                id: "shared".into(),
                name: "Old name".into(),
                ..Default::default()
            },
            CustomLauncher {
                id: "local".into(),
                name: "Keep me".into(),
                ..Default::default()
            },
        ];
        let restored = vec![CustomLauncher {
            id: "shared".into(),
            name: "Backup name".into(),
            ..Default::default()
        }];

        let merged = merge_restored_launchers(current, restored).unwrap();
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].name, "Backup name");
        assert_eq!(merged[1].name, "Keep me");
    }
}

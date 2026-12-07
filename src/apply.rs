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
    #[serde(default)]
    pub options: Option<String>,
    /// Name of a folder in compatibilitytools.d to run the game with.
    #[serde(default)]
    pub tool: Option<String>,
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

/// Appends `addition` to what a game already has unless it is already part of it.
fn merge_words(current: &str, addition: &str) -> String {
    let (current, addition) = (current.trim(), addition.trim());
    if current.is_empty() || addition.is_empty() {
        return format!("{current}{addition}");
    }
    if current.contains(addition) {
        current.to_string()
    } else {
        format!("{current} {addition}")
    }
}

#[derive(Serialize, Default)]
pub struct CurrentSetup {
    /// Steam stores everything in one launch-options string.
    pub raw: Option<String>,
    pub env: Vec<(String, String)>,
    pub wrappers: Vec<String>,
    pub args: String,
}

fn read_steam(id: &str) -> Result<CurrentSetup, String> {
    let (root, _) = find_steam().ok_or("Steam was not found")?;
    for user in fs::read_dir(root.join("userdata"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let Ok(text) = fs::read_to_string(user.path().join("config/localconfig.vdf")) else {
            continue;
        };
        let Ok(mut tree) = vdf::parse(&text) else {
            continue;
        };
        let found = (|| -> Result<Option<String>, String> {
            let store = vdf::child(&mut tree, "UserLocalConfigStore")?;
            let software = vdf::child(store, "Software")?;
            let valve = vdf::child(software, "Valve")?;
            let steam = vdf::child(valve, "Steam")?;
            let apps = vdf::child(steam, "apps")?;
            let app = vdf::child(apps, id)?;
            Ok(app.iter().find_map(|(k, n)| match n {
                vdf::Node::Value(v)
                    if k.eq_ignore_ascii_case("LaunchOptions") && !v.trim().is_empty() =>
                {
                    Some(v.clone())
                }
                _ => None,
            }))
        })()?;
        if found.is_some() {
            return Ok(CurrentSetup {
                raw: found,
                ..Default::default()
            });
        }
    }
    Ok(CurrentSetup::default())
}

fn read_lutris(id: &str) -> Result<CurrentSetup, String> {
    let (root, is_flatpak) = find_lutris().ok_or("Lutris was not found")?;
    let path = lutris_config_file(&root, is_flatpak, id)?;
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(CurrentSetup::default());
    };
    let doc: serde_yaml::Value = serde_yaml::from_str(&text)
        .map_err(|e| format!("Invalid YAML in {}: {e}", path.display()))?;
    let text_of = |v: Option<&serde_yaml::Value>| match v {
        Some(serde_yaml::Value::String(s)) => s.clone(),
        Some(serde_yaml::Value::Number(n)) => n.to_string(),
        Some(serde_yaml::Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    };
    let env = doc["system"]["env"]
        .as_mapping()
        .map(|m| {
            m.iter()
                .map(|(k, v)| (text_of(Some(k)), text_of(Some(v))))
                .collect()
        })
        .unwrap_or_default();
    let prefix = text_of(doc["system"].get("prefix_command"));
    Ok(CurrentSetup {
        raw: None,
        env,
        wrappers: if prefix.trim().is_empty() {
            vec![]
        } else {
            vec![prefix.trim().to_string()]
        },
        args: text_of(doc["game"].get("args")),
    })
}

fn read_heroic(id: &str) -> Result<CurrentSetup, String> {
    use serde_json::Value;
    let (root, _) = find_heroic().ok_or("Heroic was not found")?;
    if id.is_empty() || id.contains(['/', '\\']) || id.starts_with('.') {
        return Err("Invalid Heroic game id".into());
    }
    let Ok(text) = fs::read_to_string(root.join("GamesConfig").join(format!("{id}.json"))) else {
        return Ok(CurrentSetup::default());
    };
    let doc: Value =
        serde_json::from_str(&text).map_err(|e| format!("Invalid Heroic configuration: {e}"))?;
    let game = &doc[id];
    let str_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let env = game["enviromentOptions"]
        .as_array()
        .map(|l| {
            l.iter()
                .map(|e| (str_of(e, "key"), str_of(e, "value")))
                .collect()
        })
        .unwrap_or_default();
    let wrappers = game["wrapperOptions"]
        .as_array()
        .map(|l| {
            l.iter()
                .map(|e| {
                    format!("{} {}", str_of(e, "exe"), str_of(e, "args"))
                        .trim()
                        .to_string()
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(CurrentSetup {
        raw: None,
        env,
        wrappers,
        args: str_of(game, "launcherArgs"),
    })
}

/// Reads what a game is already configured with, so applying a profile can keep it.
pub async fn read_setup(launcher: String, id: String) -> Result<CurrentSetup, String> {
    tokio::task::spawn_blocking(move || match launcher.as_str() {
        "steam" if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) => read_steam(&id),
        "steam" => Ok(CurrentSetup::default()),
        "lutris" => read_lutris(&id),
        "heroic" => read_heroic(&id),
        k if k.starts_with(crate::custom::PREFIX) => crate::custom::read_setup(k, &id),
        _ => Ok(CurrentSetup::default()),
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---- Steam ----

/// Which Steam clients are running: (native, Flatpak). Flatpak processes are told apart by their cgroup.
fn steam_clients() -> (bool, bool) {
    let (mut native, mut flatpak) = (false, false);
    for e in fs::read_dir("/proc").into_iter().flatten().flatten() {
        if !e
            .file_name()
            .to_string_lossy()
            .chars()
            .all(|c| c.is_ascii_digit())
            || !fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim() == "steam")
        {
            continue;
        }
        if fs::read_to_string(e.path().join("cgroup"))
            .is_ok_and(|c| c.contains("com.valvesoftware.Steam"))
        {
            flatpak = true;
        } else {
            native = true;
        }
    }
    (native, flatpak)
}

/// Stops the Flatpak Steam so the native one is the only client left.
pub fn stop_flatpak_steam() -> Result<(), String> {
    if crate::system::running_in_flatpak() {
        return Err("Stop Flatpak Steam manually from Desktop Mode.".into());
    }
    let status = Command::new("flatpak")
        .args(["kill", "com.valvesoftware.Steam"])
        .status()
        .map_err(|e| format!("Cannot run flatpak: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("Flatpak could not stop Steam".into())
    }
}

fn steam_running() -> bool {
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            e.file_name()
                .to_string_lossy()
                .chars()
                .all(|c| c.is_ascii_digit())
                && fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim() == "steam")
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
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

fn set_compat_tools(root: &Path, changes: &[SteamChange]) -> Result<(), String> {
    let path = root.join("config/config.vdf");
    let text =
        fs::read_to_string(&path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let mut tree = vdf::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let store = vdf::child(&mut tree, "InstallConfigStore")?;
    let software = vdf::child(store, "Software")?;
    let valve = vdf::child(software, "Valve")?;
    let steam = vdf::child(valve, "Steam")?;
    let mapping = vdf::child(steam, "CompatToolMapping")?;
    for change in changes {
        let Some(tool) = change.tool.as_deref().filter(|t| !t.is_empty()) else {
            continue;
        };
        if change.appid.is_empty() || !change.appid.chars().all(|c| c.is_ascii_digit()) {
            return Err(format!("Invalid Steam app id: {}", change.appid));
        }
        if tool.contains(['/', '\\', '"']) || tool.starts_with('.') {
            return Err("Invalid compatibility tool name".into());
        }
        let entry = vdf::child(mapping, &change.appid)?;
        vdf::set_value(entry, "name", tool);
        vdf::set_value(entry, "config", "");
        vdf::set_value(entry, "priority", "250");
    }
    backup(&path);
    write_atomic(&path, &vdf::serialize(&tree))
}

fn set_launch_options(root: &Path, changes: &[SteamChange]) -> Result<usize, String> {
    let mut written = 0;
    for user in fs::read_dir(root.join("userdata"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = user.path().join("config/localconfig.vdf");
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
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
            if let Some(options) = &change.options {
                vdf::set_value(vdf::child(apps, &change.appid)?, "LaunchOptions", options);
            }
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

/// Writes launch options. Steam rewrites localconfig.vdf on exit, so while it runs the change is
/// refused unless `restart` is set, in which case Steam is closed, patched and started again.
pub async fn apply_steam(
    changes: Vec<SteamChange>,
    restart: bool,
    steam_closed: bool,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let (root, is_flatpak) = find_steam().ok_or("Steam was not found")?;
        let manual_close_required = crate::system::running_in_flatpak();
        if manual_close_required && !steam_closed {
            return Err("steam_closed_required".into());
        }
        if manual_close_required && restart {
            return Err("The Flatpak app cannot restart host Steam. Start it manually after applying changes.".into());
        }
        let running = !manual_close_required && steam_running();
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
        let written = if changes.iter().all(|c| c.options.is_none()) { 0 } else { set_launch_options(&root, &changes)? };
        if changes.iter().any(|c| c.tool.is_some()) {
            set_compat_tools(&root, &changes)?;
        }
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
    let conn = Connection::open_with_flags(root.join("pga.db"), OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let configpath: String = conn
        .query_row(
            "SELECT configpath FROM games WHERE slug = ?1 ORDER BY installed DESC LIMIT 1",
            [slug],
            |r| r.get(0),
        )
        .map_err(|_| "Game not found in the Lutris database".to_string())?;
    if configpath.is_empty() || configpath.contains(['/', '\\']) || configpath.starts_with('.') {
        return Err("This Lutris game has no configuration file".into());
    }
    let dir = if is_flatpak {
        flatpak("net.lutris.Lutris").join("config/lutris/games")
    } else {
        config_home().join("lutris/games")
    };
    Ok(dir.join(format!("{configpath}.yml")))
}

fn yaml_map<'a>(
    value: &'a mut serde_yaml::Value,
    key: &str,
) -> Result<&'a mut serde_yaml::Mapping, String> {
    if value.is_null() {
        *value = serde_yaml::Value::Mapping(Default::default());
    }
    let map = value
        .as_mapping_mut()
        .ok_or("Unexpected Lutris configuration layout")?;
    let entry = map
        .entry(key.into())
        .or_insert(serde_yaml::Value::Mapping(Default::default()));
    if entry.is_null() {
        *entry = serde_yaml::Value::Mapping(Default::default());
    }
    entry
        .as_mapping_mut()
        .ok_or_else(|| format!("Unexpected Lutris value for \"{key}\""))
}

pub async fn apply_lutris(setup: Setup) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let (root, is_flatpak) = find_lutris().ok_or("Lutris was not found")?;
        let path = lutris_config_file(&root, is_flatpak, &setup.id)?;
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        let mut doc: serde_yaml::Value = serde_yaml::from_str(&text)
            .map_err(|e| format!("Invalid YAML in {}: {e}", path.display()))?;

        let system = yaml_map(&mut doc, "system")?;
        if !setup.env.is_empty() {
            let env = system
                .entry("env".into())
                .or_insert(serde_yaml::Value::Mapping(Default::default()));
            if env.is_null() {
                *env = serde_yaml::Value::Mapping(Default::default());
            }
            let env = env.as_mapping_mut().ok_or("Unexpected Lutris env layout")?;
            for (k, v) in &setup.env {
                env.insert(k.as_str().into(), v.as_str().into());
            }
        }
        if !setup.wrappers.is_empty() {
            let current = system
                .get("prefix_command")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            system.insert(
                "prefix_command".into(),
                setup
                    .wrappers
                    .iter()
                    .fold(current, |acc, w| merge_words(&acc, w))
                    .into(),
            );
        }
        if !setup.args.trim().is_empty() {
            let game = yaml_map(&mut doc, "game")?;
            let current = game
                .get("args")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            game.insert(
                "args".into(),
                merge_words(&current, setup.args.trim()).into(),
            );
        }

        backup(&path);
        write_atomic(
            &path,
            &serde_yaml::to_string(&doc).map_err(|e| e.to_string())?,
        )?;
        Ok(path.display().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Selects the Wine build a Lutris game runs with; `runner` must be a folder name from Lutris' runners/wine.
pub async fn set_lutris_runner(id: String, runner: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        if runner.is_empty() || runner.contains(['/', '\\']) || runner.starts_with('.') {
            return Err("Invalid runner name".to_string());
        }
        let (root, is_flatpak) = find_lutris().ok_or("Lutris was not found")?;
        let path = lutris_config_file(&root, is_flatpak, &id)?;
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        let mut doc: serde_yaml::Value = serde_yaml::from_str(&text)
            .map_err(|e| format!("Invalid YAML in {}: {e}", path.display()))?;
        yaml_map(&mut doc, "wine")?.insert("version".into(), runner.into());
        backup(&path);
        write_atomic(
            &path,
            &serde_yaml::to_string(&doc).map_err(|e| e.to_string())?,
        )?;
        Ok(path.display().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---- Heroic ----

pub async fn apply_heroic(setup: Setup) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        use serde_json::{json, Value};
        let (root, _) = find_heroic().ok_or("Heroic was not found")?;
        if setup.id.is_empty() || setup.id.contains(['/', '\\']) || setup.id.starts_with('.') {
            return Err("Invalid Heroic game id".into());
        }
        let dir = root.join("GamesConfig");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{}.json", setup.id));
        let mut doc: Value = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| format!("Invalid JSON in {}: {e}", path.display()))?,
            Err(_) => json!({}),
        };
        let top = doc
            .as_object_mut()
            .ok_or("Unexpected Heroic configuration layout")?;
        let game = top.entry(setup.id.clone()).or_insert_with(|| json!({}));
        let game = game
            .as_object_mut()
            .ok_or("Unexpected Heroic configuration layout")?;

        if !setup.env.is_empty() {
            // Heroic's own spelling of the key.
            let list = game.entry("enviromentOptions").or_insert_with(|| json!([]));
            let list = list
                .as_array_mut()
                .ok_or("Unexpected Heroic environment layout")?;
            for (k, v) in &setup.env {
                match list
                    .iter_mut()
                    .find(|e| e.get("key").and_then(Value::as_str) == Some(k))
                {
                    Some(entry) => entry["value"] = json!(v),
                    None => list.push(json!({ "key": k, "value": v })),
                }
            }
        }
        if !setup.wrappers.is_empty() {
            let list = game.entry("wrapperOptions").or_insert_with(|| json!([]));
            let list = list
                .as_array_mut()
                .ok_or("Unexpected Heroic wrapper layout")?;
            for wrapper in &setup.wrappers {
                let (exe, args) = wrapper.split_once(' ').unwrap_or((wrapper, ""));
                match list
                    .iter_mut()
                    .find(|e| e.get("exe").and_then(Value::as_str) == Some(exe))
                {
                    Some(entry) => entry["args"] = json!(args),
                    None => list.push(json!({ "exe": exe, "args": args })),
                }
            }
        }
        if !setup.args.trim().is_empty() {
            let current = game
                .get("launcherArgs")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            game.insert(
                "launcherArgs".into(),
                json!(merge_words(&current, setup.args.trim())),
            );
        }

        if path.exists() {
            backup(&path);
        }
        write_atomic(
            &path,
            &serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?,
        )?;
        Ok(path.display().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
pub fn open_steam_native() -> Result<(), String> {
    let found = find_steam().ok_or("Steam was not detected. Rescan after installing it.")?;
    launcher_url_command(
        "steam://open/main",
        Some(found),
        "steam",
        "com.valvesoftware.Steam",
        crate::system::running_in_flatpak(),
    )
    .spawn()
    .map(|_| ())
    .map_err(|error| format!("Cannot open Steam: {error}"))
}

/// Starts a game through its launcher's URL handler (the launcher opens itself if needed).
pub fn launch_game_native(launcher: &str, id: &str, nonsteam: bool) -> Result<(), String> {
    if launcher.starts_with(crate::custom::PREFIX) {
        return crate::custom::launch_native(launcher, id);
    }
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err("Invalid game id".into());
    }
    if launcher == "steam"
        && matches!(find_steam(), Some((_, false)))
        && steam_clients() == (true, true)
    {
        return Err("steam_conflict".into());
    }
    let (url, found, native, app_id) = match launcher {
        "steam" if nonsteam => {
            let appid: u64 = id.parse().map_err(|_| "Invalid shortcut id")?;
            (
                format!("steam://rungameid/{}", (appid << 32) | 0x0200_0000),
                find_steam(),
                "steam",
                "com.valvesoftware.Steam",
            )
        }
        "steam" => (
            format!("steam://rungameid/{id}"),
            find_steam(),
            "steam",
            "com.valvesoftware.Steam",
        ),
        "lutris" => (
            format!("lutris:rungame/{id}"),
            find_lutris(),
            "lutris",
            "net.lutris.Lutris",
        ),
        "heroic" => (
            format!("heroic://launch/{id}"),
            find_heroic(),
            "heroic",
            "com.heroicgameslauncher.hgl",
        ),
        _ => return Err("This launcher cannot start games from here".into()),
    };
    launcher_url_command(
        &url,
        found,
        native,
        app_id,
        crate::system::running_in_flatpak(),
    )
    .spawn()
    .map(|_| ())
    .map_err(|error| format!("Cannot start the game: {error}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum GameInstallTarget {
    Steam(String),
    Lutris(String),
    Heroic { id: String, runner: String },
}

impl GameInstallTarget {
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Steam(_) => "Steam",
            Self::Lutris(_) => "Lutris",
            Self::Heroic { runner, .. } => match runner.as_str() {
                "legendary" => "Heroic (Epic Games)",
                "gog" => "Heroic (GOG)",
                "nile" => "Heroic (Amazon Games)",
                _ => "Heroic",
            },
        }
    }

    pub(crate) fn url(&self) -> Result<String, String> {
        let (id, prefix) = match self {
            Self::Steam(id) => return steam_install_url(id),
            Self::Lutris(id) => (id, "lutris:install/".to_string()),
            Self::Heroic { id, runner }
                if matches!(runner.as_str(), "legendary" | "gog" | "nile") =>
            {
                (id, format!("heroic://launch/{runner}/"))
            }
            Self::Heroic { .. } => {
                return Err("This Heroic source does not support game installation".into())
            }
        };
        if !id
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        {
            return Err("Invalid installer game id".into());
        }
        Ok(format!("{prefix}{id}"))
    }
}

pub(crate) fn library_install_target(
    launcher: &str,
    game: &crate::launchers::LibraryGame,
) -> Option<GameInstallTarget> {
    if game.installed || game.nonsteam {
        return None;
    }
    let target = match launcher {
        "steam" => GameInstallTarget::Steam(game.id.clone()),
        "lutris" => GameInstallTarget::Lutris(game.id.clone()),
        "heroic" => GameInstallTarget::Heroic {
            id: game.id.clone(),
            runner: game.heroic_runner.clone()?,
        },
        _ => return None,
    };
    target.url().ok().map(|_| target)
}

fn check_heroic_install_target(
    id: &str,
    runner: &str,
    library: &crate::launchers::LauncherInfo,
) -> Result<(), String> {
    if let Some(error) = &library.error {
        return Err(format!("Cannot verify Heroic installation state: {error}"));
    }
    let game = library
        .games
        .iter()
        .find(|game| game.id == id && game.heroic_runner.as_deref() == Some(runner))
        .ok_or(
            "This game is not in the detected Heroic store library. Refresh Heroic and rescan.",
        )?;
    if game.installed {
        return Err(
            "This Heroic game is already installed. Rescan the library before continuing.".into(),
        );
    }
    Ok(())
}

pub(crate) fn install_game_native(target: &GameInstallTarget) -> Result<(), String> {
    let url = target.url()?;
    let (found, native, app_id) = match target {
        GameInstallTarget::Steam(_) => (find_steam(), "steam", "com.valvesoftware.Steam"),
        GameInstallTarget::Lutris(_) => (find_lutris(), "lutris", "net.lutris.Lutris"),
        GameInstallTarget::Heroic { id, runner } => {
            let library = crate::launchers::scan_heroic();
            check_heroic_install_target(id, runner, &library)?;
            (find_heroic(), "heroic", "com.heroicgameslauncher.hgl")
        }
    };
    if matches!(target, GameInstallTarget::Steam(_))
        && matches!(found, Some((_, false)))
        && steam_clients() == (true, true)
    {
        return Err(
            "Native and Flatpak Steam are both running. Close one before installing a game.".into(),
        );
    }
    launcher_url_command(
        &url,
        found,
        native,
        app_id,
        crate::system::running_in_flatpak(),
    )
    .spawn()
    .map(|_| ())
    .map_err(|error| format!("Cannot open the {} installer: {error}", target.label()))
}

pub(crate) fn steam_install_url(id: &str) -> Result<String, String> {
    if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("Invalid Steam app id".into());
    }
    let id: u32 = id.parse().map_err(|_| "Invalid Steam app id")?;
    if id == 0 || id & 0x8000_0000 != 0 {
        return Err("Invalid Steam app id".into());
    }
    Ok(format!("steam://install/{id}"))
}

fn launcher_url_command(
    url: &str,
    found: Option<(PathBuf, bool)>,
    native: &str,
    app_id: &str,
    in_flatpak: bool,
) -> Command {
    // Keep URLs on the detected installation instead of whichever handler the system prefers.
    let mut cmd = match found {
        _ if in_flatpak => Command::new("xdg-open"),
        Some((_, true)) => {
            let mut c = Command::new("flatpak");
            c.args(["run", app_id]);
            c
        }
        Some((_, false)) => Command::new(native),
        None => Command::new("xdg-open"),
    };
    cmd.arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

/// Selects the Wine or Proton build a Heroic game runs with; `dir` is the runner's folder, `proton` tells the two apart.
pub async fn set_heroic_runner(id: String, dir: String, proton: bool) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        use serde_json::{json, Value};
        let (root, _) = find_heroic().ok_or("Heroic was not found")?;
        if id.is_empty() || id.contains(['/', '\\']) || id.starts_with('.') {
            return Err("Invalid Heroic game id".into());
        }
        let dir = PathBuf::from(dir);
        let name = dir.file_name().and_then(|n| n.to_str()).ok_or("Invalid runner folder")?.to_string();
        let bin = if proton { dir.join("proton") } else { ["bin/wine64", "bin/wine"].iter().map(|b| dir.join(b)).find(|b| b.exists()).unwrap_or_else(|| dir.join("bin/wine")) };
        if !bin.exists() {
            return Err(format!("{} was not found", bin.display()));
        }
        let path = root.join("GamesConfig").join(format!("{id}.json"));
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let mut doc: Value = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| format!("Invalid JSON in {}: {e}", path.display()))?,
            Err(_) => json!({}),
        };
        let game = doc.as_object_mut().ok_or("Unexpected Heroic configuration layout")?.entry(id.clone()).or_insert_with(|| json!({}));
        game.as_object_mut().ok_or("Unexpected Heroic configuration layout")?.insert(
            "wineVersion".into(),
            json!({ "bin": bin.display().to_string(), "name": format!("{} - {name}", if proton { "Proton" } else { "Wine" }), "type": if proton { "proton" } else { "wine" } }),
        );
        if path.exists() {
            backup(&path);
        }
        write_atomic(&path, &serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?)?;
        Ok(path.display().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
#[path = "../tests/unit/apply.rs"]
mod tests;

use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone)]
pub struct LibraryGame {
    pub id: String,
    pub title: String,
}

#[derive(Serialize)]
pub struct LauncherInfo {
    pub kind: &'static str,
    pub name: &'static str,
    pub root: Option<String>,
    pub flatpak: bool,
    pub games: Vec<LibraryGame>,
    pub error: Option<String>,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/share"))
}

fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config"))
}

fn flatpak(app: &str) -> PathBuf {
    home().join(".var/app").join(app)
}

/// Returns the value of a `"key" "value"` line from Valve's KeyValues text format.
fn vdf_values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = String> + 'a {
    text.lines().filter_map(move |line| {
        let mut parts = line.split('"').skip(1).step_by(2);
        (parts.next()? == key).then(|| parts.next().map(|v| v.replace("\\\\", "\\")))?
    })
}

fn first_existing(candidates: Vec<(PathBuf, bool)>) -> Option<(PathBuf, bool)> {
    candidates.into_iter().find(|(p, _)| p.is_dir())
}

const STEAM_TOOLS: [&str; 4] = ["Proton", "Steam Linux Runtime", "Steamworks Common", "Steam Controller"];

fn scan_steam() -> LauncherInfo {
    let mut info = LauncherInfo { kind: "steam", name: "Steam", root: None, flatpak: false, games: vec![], error: None };
    let found = first_existing(vec![
        (data_home().join("Steam"), false),
        (home().join(".steam/steam"), false),
        (flatpak("com.valvesoftware.Steam").join(".local/share/Steam"), true),
    ]);
    let Some((root, is_flatpak)) = found else { return info };
    info.root = Some(root.display().to_string());
    info.flatpak = is_flatpak;

    let mut libraries = vec![root.join("steamapps")];
    if let Ok(text) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
        for path in vdf_values(&text, "path") {
            let dir = Path::new(&path).join("steamapps");
            if !libraries.contains(&dir) {
                libraries.push(dir);
            }
        }
    }

    for dir in libraries {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
                continue;
            }
            let Ok(text) = fs::read_to_string(entry.path()) else { continue };
            let (Some(id), Some(title)) = (vdf_values(&text, "appid").next(), vdf_values(&text, "name").next()) else { continue };
            if STEAM_TOOLS.iter().any(|t| title.starts_with(t)) {
                continue;
            }
            info.games.push(LibraryGame { id, title });
        }
    }
    info
}

fn scan_lutris() -> LauncherInfo {
    let mut info = LauncherInfo { kind: "lutris", name: "Lutris", root: None, flatpak: false, games: vec![], error: None };
    let found = first_existing(vec![
        (data_home().join("lutris"), false),
        (flatpak("net.lutris.Lutris").join("data/lutris"), true),
    ]);
    let Some((root, is_flatpak)) = found else { return info };
    info.root = Some(root.display().to_string());
    info.flatpak = is_flatpak;

    let db = root.join("pga.db");
    let result = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).and_then(|conn| {
        let mut stmt = conn.prepare("SELECT slug, name FROM games WHERE installed = 1 ORDER BY name")?;
        let rows = stmt.query_map([], |r| Ok(LibraryGame { id: r.get(0)?, title: r.get(1)? }))?;
        rows.collect::<Result<Vec<_>, _>>()
    });
    match result {
        Ok(games) => info.games = games,
        Err(e) => info.error = Some(format!("Cannot read {}: {e}", db.display())),
    }
    info
}

fn scan_heroic() -> LauncherInfo {
    let mut info = LauncherInfo { kind: "heroic", name: "Heroic", root: None, flatpak: false, games: vec![], error: None };
    let found = first_existing(vec![
        (config_home().join("heroic"), false),
        (flatpak("com.heroicgameslauncher.hgl").join("config/heroic"), true),
    ]);
    let Some((root, is_flatpak)) = found else { return info };
    info.root = Some(root.display().to_string());
    info.flatpak = is_flatpak;

    let read = |rel: &str| -> Option<serde_json::Value> { serde_json::from_str(&fs::read_to_string(root.join(rel)).ok()?).ok() };
    let titles = |rel: &str| -> std::collections::HashMap<String, String> {
        read(rel)
            .and_then(|v| v.get("games").and_then(|g| g.as_array().cloned()))
            .unwrap_or_default()
            .iter()
            .filter_map(|g| Some((g.get("app_name")?.as_str()?.to_string(), g.get("title")?.as_str()?.to_string())))
            .collect()
    };

    if let Some(epic) = read("legendaryConfig/legendary/installed.json").and_then(|v| v.as_object().cloned()) {
        for (id, game) in epic {
            let title = game.get("title").and_then(|t| t.as_str()).unwrap_or(&id).to_string();
            info.games.push(LibraryGame { id, title });
        }
    }
    let gog_titles = titles("gog_store/library.json");
    if let Some(gog) = read("gog_store/installed.json").and_then(|v| v.get("installed").and_then(|i| i.as_array().cloned())) {
        for game in gog {
            let Some(id) = game.get("appName").and_then(|a| a.as_str()) else { continue };
            info.games.push(LibraryGame { id: id.to_string(), title: gog_titles.get(id).cloned().unwrap_or_else(|| id.to_string()) });
        }
    }
    for (id, title) in titles("sideload_apps/library.json") {
        info.games.push(LibraryGame { id, title });
    }
    info.games.sort_by_key(|a| a.title.to_lowercase());
    info
}

/// Bottles are prefixes rather than games; each bottle is listed with its runner.
fn scan_bottles() -> LauncherInfo {
    let mut info = LauncherInfo { kind: "bottles", name: "Bottles", root: None, flatpak: false, games: vec![], error: None };
    let found = first_existing(vec![
        (data_home().join("bottles"), false),
        (flatpak("com.usebottles.bottles").join("data/bottles"), true),
    ]);
    let Some((root, is_flatpak)) = found else { return info };
    info.root = Some(root.display().to_string());
    info.flatpak = is_flatpak;

    let Ok(entries) = fs::read_dir(root.join("bottles")) else { return info };
    for entry in entries.flatten() {
        let Ok(text) = fs::read_to_string(entry.path().join("bottle.yml")) else { continue };
        let field = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)).map(|v| v.trim().trim_matches('"').to_string());
        let id = entry.file_name().to_string_lossy().into_owned();
        let name = field("Name:").unwrap_or_else(|| id.clone());
        let title = match field("Runner:") {
            Some(runner) => format!("{name} · {runner}"),
            None => name,
        };
        info.games.push(LibraryGame { id, title });
    }
    info.games.sort_by_key(|a| a.title.to_lowercase());
    info
}

#[tauri::command]
pub async fn scan_launchers() -> Result<Vec<LauncherInfo>, String> {
    tauri::async_runtime::spawn_blocking(|| vec![scan_steam(), scan_lutris(), scan_heroic(), scan_bottles()])
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::vdf_values;

    #[test]
    fn reads_vdf_values() {
        let text = "\"AppState\"\n{\n\t\"appid\"\t\t\"480\"\n\t\"name\"\t\t\"Spacewar\"\n}";
        assert_eq!(vdf_values(text, "appid").next().as_deref(), Some("480"));
        assert_eq!(vdf_values(text, "name").next().as_deref(), Some("Spacewar"));
        assert!(vdf_values(text, "missing").next().is_none());
    }

    #[test]
    #[ignore = "reads the launchers installed on this machine"]
    fn scans_this_machine() {
        for l in [super::scan_steam(), super::scan_lutris(), super::scan_heroic(), super::scan_bottles()] {
            println!("{}: root={:?} games={} err={:?} first={:?}", l.kind, l.root, l.games.len(), l.error, l.games.first().map(|g| &g.title));
        }
    }
}

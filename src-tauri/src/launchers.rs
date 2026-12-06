use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone)]
pub struct LibraryGame {
    pub id: String,
    pub title: String,
    pub installed: bool,
    pub cover: Option<String>,
    pub nonsteam: bool,
    /// Total time played in minutes, as the launcher or this app recorded it.
    pub playtime: u32,
    /// Unix time of the last session, 0 when unknown.
    #[serde(rename = "lastPlayed")]
    pub last_played: i64,
}

impl LibraryGame {
    pub(crate) fn new(id: String, title: String, installed: bool, cover: Option<String>) -> Self {
        Self {
            id,
            title,
            installed,
            cover,
            nonsteam: false,
            playtime: 0,
            last_played: 0,
        }
    }
}

/// Converts `2026-04-29T05:16:53.676Z` (UTC) to Unix seconds.
fn iso_to_epoch(text: &str) -> Option<i64> {
    let (date, time) = text.split_once('T')?;
    let mut d = date.split('-').map(|n| n.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.trim_end_matches('Z').split(':');
    let (h, min) = (
        t.next()?.parse::<i64>().ok()?,
        t.next()?.parse::<i64>().ok()?,
    );
    let sec = t
        .next()
        .and_then(|s| s.split('.').next()?.parse::<i64>().ok())
        .unwrap_or(0);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400 + h * 3600 + min * 60 + sec)
}

/// Playtime and last session per appid from every Steam user's localconfig.vdf.
fn steam_playtimes(users: &[PathBuf]) -> std::collections::HashMap<String, (u32, i64)> {
    use crate::vdf::Node;
    let mut out: std::collections::HashMap<String, (u32, i64)> = Default::default();
    let find = |items: &[(String, Node)], key: &str| -> Option<Vec<(String, Node)>> {
        items
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .and_then(|(_, n)| {
                if let Node::Object(c) = n {
                    Some(c.clone())
                } else {
                    None
                }
            })
    };
    for user in users {
        let Ok(text) = fs::read_to_string(user.join("config/localconfig.vdf")) else {
            continue;
        };
        let Ok(root) = crate::vdf::parse(&text) else {
            continue;
        };
        let apps = find(&root, "UserLocalConfigStore")
            .and_then(|n| find(&n, "Software"))
            .and_then(|n| find(&n, "Valve"))
            .and_then(|n| find(&n, "Steam"))
            .and_then(|n| find(&n, "apps"));
        for (id, node) in apps.into_iter().flatten() {
            let Node::Object(fields) = node else { continue };
            let num = |key: &str| {
                fields
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(key))
                    .and_then(|(_, v)| {
                        if let Node::Value(v) = v {
                            v.parse::<i64>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0)
            };
            let (minutes, last) = (num("Playtime").max(0) as u32, num("LastPlayed").max(0));
            let entry = out.entry(id).or_insert((0, 0));
            entry.0 = entry.0.max(minutes);
            entry.1 = entry.1.max(last);
        }
    }
    out
}

fn existing(candidates: impl IntoIterator<Item = PathBuf>) -> Option<String> {
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .map(|p| p.display().to_string())
}

#[derive(Serialize)]
pub struct LauncherInfo {
    pub kind: String,
    pub name: String,
    pub root: Option<String>,
    pub flatpak: bool,
    pub games: Vec<LibraryGame>,
    pub error: Option<String>,
}

pub(crate) fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

pub(crate) fn data_home() -> PathBuf {
    data_home_for(
        &home(),
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from),
        std::env::var_os("FLATPAK_ID").is_some(),
    )
}

fn data_home_for(home: &Path, xdg_data_home: Option<PathBuf>, flatpak: bool) -> PathBuf {
    if flatpak {
        home.join(".local/share")
    } else {
        xdg_data_home.unwrap_or_else(|| home.join(".local/share"))
    }
}

pub(crate) fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".config"))
}

pub(crate) fn flatpak(app: &str) -> PathBuf {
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

pub(crate) fn find_steam() -> Option<(PathBuf, bool)> {
    first_existing(vec![
        (data_home().join("Steam"), false),
        (home().join(".steam/steam"), false),
        (
            flatpak("com.valvesoftware.Steam").join(".local/share/Steam"),
            true,
        ),
    ])
}

pub(crate) fn find_lutris() -> Option<(PathBuf, bool)> {
    first_existing(vec![
        (data_home().join("lutris"), false),
        (flatpak("net.lutris.Lutris").join("data/lutris"), true),
    ])
}

pub(crate) fn find_heroic() -> Option<(PathBuf, bool)> {
    first_existing(vec![
        (config_home().join("heroic"), false),
        (
            flatpak("com.heroicgameslauncher.hgl").join("config/heroic"),
            true,
        ),
    ])
}

const STEAM_TOOLS: [&str; 4] = [
    "Proton",
    "Steam Linux Runtime",
    "Steamworks Common",
    "Steam Controller",
];

pub(crate) fn scan_steam() -> LauncherInfo {
    let mut info = LauncherInfo {
        kind: "steam".into(),
        name: "Steam".into(),
        root: None,
        flatpak: false,
        games: vec![],
        error: None,
    };
    let Some((root, is_flatpak)) = find_steam() else {
        return info;
    };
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

    let mut installed = std::collections::HashSet::new();
    for dir in libraries {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
                continue;
            }
            let Ok(text) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let (Some(id), Some(title)) = (
                vdf_values(&text, "appid").next(),
                vdf_values(&text, "name").next(),
            ) else {
                continue;
            };
            if STEAM_TOOLS.iter().any(|t| title.starts_with(t)) {
                continue;
            }
            installed.insert(id.clone());
            info.games.push(LibraryGame::new(
                id.clone(),
                title,
                true,
                steam_cover(&root, &id),
            ));
        }
    }

    // Owned but not installed games are known only by id; the UI resolves their titles through the API.
    let users = fs::read_dir(root.join("userdata"))
        .map(|d| d.flatten().map(|e| e.path()).collect::<Vec<_>>())
        .unwrap_or_default();
    let mut owned = std::collections::BTreeSet::new();
    for user in &users {
        for entry in fs::read_dir(user.join("config/librarycache"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(id) = name
                .strip_suffix(".json")
                .filter(|i| i.chars().all(|c| c.is_ascii_digit()))
            {
                owned.insert(id.to_string());
            }
        }
    }
    for id in owned.iter().filter(|id| !installed.contains(*id)) {
        info.games.push(LibraryGame::new(
            id.clone(),
            String::new(),
            false,
            steam_cover(&root, id),
        ));
    }

    for user in &users {
        let Ok(data) = fs::read(user.join("config/shortcuts.vdf")) else {
            continue;
        };
        for (appid, title) in parse_shortcuts(&data) {
            let cover = existing(
                ["png", "jpg", "jpeg", "webp"]
                    .map(|e| user.join(format!("config/grid/{appid}p.{e}"))),
            );
            let mut game = LibraryGame::new(appid.to_string(), title, true, cover);
            game.nonsteam = true;
            info.games.push(game);
        }
    }
    let times = steam_playtimes(&users);
    for game in info.games.iter_mut().filter(|g| !g.nonsteam) {
        if let Some((minutes, last)) = times.get(&game.id) {
            game.playtime = *minutes;
            game.last_played = *last;
        }
    }
    info.games.sort_by_key(|a| a.title.to_lowercase());
    info
}

fn steam_cover(root: &Path, id: &str) -> Option<String> {
    let dir = root.join("appcache/librarycache").join(id);
    let mut candidates = vec![dir.join("library_600x900.jpg")];
    for sub in fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
    {
        candidates.push(sub.path().join("library_600x900.jpg"));
    }
    candidates.push(dir.join("header.jpg"));
    Some(existing(candidates).unwrap_or_else(|| {
        format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{id}/library_600x900.jpg")
    }))
}

/// Extracts `(appid, AppName)` pairs from Steam's binary `shortcuts.vdf`.
fn parse_shortcuts(data: &[u8]) -> Vec<(u32, String)> {
    let find = |needle: &[u8], from: usize| {
        data.get(from..)
            .and_then(|d| {
                d.windows(needle.len())
                    .position(|w| w.eq_ignore_ascii_case(needle))
            })
            .map(|i| i + from)
    };
    let mut out = vec![];
    let mut pos = 0;
    while let Some(i) = find(b"\x02appid\0", pos) {
        let start = i + 7;
        let Some(bytes) = data.get(start..start + 4) else {
            break;
        };
        let appid = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let next = find(b"\x02appid\0", start + 4).unwrap_or(data.len());
        if let Some(n) = find(b"\x01appname\0", start).filter(|n| *n < next) {
            let from = n + 9;
            let end = data[from..]
                .iter()
                .position(|b| *b == 0)
                .map_or(data.len(), |e| from + e);
            out.push((
                appid,
                String::from_utf8_lossy(&data[from..end]).into_owned(),
            ));
        }
        pos = next;
    }
    out
}

fn scan_lutris() -> LauncherInfo {
    let mut info = LauncherInfo {
        kind: "lutris".into(),
        name: "Lutris".into(),
        root: None,
        flatpak: false,
        games: vec![],
        error: None,
    };
    let found = first_existing(vec![
        (data_home().join("lutris"), false),
        (flatpak("net.lutris.Lutris").join("data/lutris"), true),
    ]);
    let Some((root, is_flatpak)) = found else {
        return info;
    };
    info.root = Some(root.display().to_string());
    info.flatpak = is_flatpak;

    let db = root.join("pga.db");
    let result =
        Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).and_then(|conn| {
            let mut stmt = conn.prepare(
                "SELECT slug, name, installed, playtime, lastplayed FROM games ORDER BY name",
            )?;
            let rows = stmt.query_map([], |r| {
                let slug: String = r.get(0)?;
                let cover =
                    existing(["jpg", "png"].map(|e| root.join(format!("coverart/{slug}.{e}"))))
                        .or_else(|| {
                            existing(
                                ["jpg", "png"].map(|e| root.join(format!("banners/{slug}.{e}"))),
                            )
                        });
                let mut game = LibraryGame::new(
                    slug,
                    r.get(1)?,
                    r.get::<_, Option<i64>>(2)?.unwrap_or(0) == 1,
                    cover,
                );
                game.playtime = (r.get::<_, Option<f64>>(3)?.unwrap_or(0.0) * 60.0)
                    .round()
                    .max(0.0) as u32;
                game.last_played = r.get::<_, Option<i64>>(4)?.unwrap_or(0);
                Ok(game)
            })?;
            rows.collect::<Result<Vec<_>, _>>()
        });
    match result {
        Ok(games) => info.games = games,
        Err(e) => info.error = Some(format!("Cannot read {}: {e}", db.display())),
    }
    info
}

pub(crate) fn scan_heroic() -> LauncherInfo {
    let mut info = LauncherInfo {
        kind: "heroic".into(),
        name: "Heroic".into(),
        root: None,
        flatpak: false,
        games: vec![],
        error: None,
    };
    let found = first_existing(vec![
        (config_home().join("heroic"), false),
        (
            flatpak("com.heroicgameslauncher.hgl").join("config/heroic"),
            true,
        ),
    ]);
    let Some((root, is_flatpak)) = found else {
        return info;
    };
    info.root = Some(root.display().to_string());
    info.flatpak = is_flatpak;

    let read = |rel: &str| -> Option<serde_json::Value> {
        serde_json::from_str(&fs::read_to_string(root.join(rel)).ok()?).ok()
    };
    let str_of =
        |g: &serde_json::Value, key: &str| g.get(key).and_then(|v| v.as_str()).map(str::to_string);

    let mut installed = std::collections::HashSet::new();
    if let Some(epic) =
        read("legendaryConfig/legendary/installed.json").and_then(|v| v.as_object().cloned())
    {
        installed.extend(epic.keys().cloned());
    }
    if let Some(gog) = read("gog_store/installed.json")
        .and_then(|v| v.get("installed").and_then(|i| i.as_array().cloned()))
    {
        installed.extend(gog.iter().filter_map(|g| str_of(g, "appName")));
    }

    let mut seen = std::collections::HashSet::new();
    for rel in [
        "store_cache/legendary_library.json",
        "store_cache/gog_library.json",
        "store_cache/nile_library.json",
        "gog_store/library.json",
        "sideload_apps/library.json",
    ] {
        let Some(value) = read(rel) else { continue };
        let list = match &value {
            serde_json::Value::Array(a) => a.clone(),
            v => v
                .get("library")
                .or_else(|| v.get("games"))
                .and_then(|g| g.as_array().cloned())
                .unwrap_or_default(),
        };
        for g in list {
            let (Some(id), Some(title)) = (str_of(&g, "app_name"), str_of(&g, "title")) else {
                continue;
            };
            if !seen.insert(id.clone()) {
                continue;
            }
            let is_installed = installed.contains(&id)
                || g.get("is_installed")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
            let cover = str_of(&g, "art_cover")
                .or_else(|| str_of(&g, "art_square"))
                .filter(|c| c.starts_with("http"));
            info.games
                .push(LibraryGame::new(id, title, is_installed, cover));
        }
    }
    // Installed games missing from the library cache are still listed.
    if let Some(epic) =
        read("legendaryConfig/legendary/installed.json").and_then(|v| v.as_object().cloned())
    {
        for (id, game) in epic {
            if seen.insert(id.clone()) {
                let title = str_of(&game, "title").unwrap_or_else(|| id.clone());
                info.games.push(LibraryGame::new(id, title, true, None));
            }
        }
    }
    if let Some(times) = read("store/timestamp.json").and_then(|v| v.as_object().cloned()) {
        for game in info.games.iter_mut() {
            if let Some(t) = times.get(&game.id) {
                game.playtime = t
                    .get("totalPlayed")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
                    .max(0.0) as u32;
                game.last_played = t
                    .get("lastPlayed")
                    .and_then(|v| v.as_str())
                    .and_then(iso_to_epoch)
                    .unwrap_or(0);
            }
        }
    }
    info.games.sort_by_key(|a| a.title.to_lowercase());
    info
}

/// Bottles are prefixes rather than games; each bottle is listed with its runner.
fn scan_bottles() -> LauncherInfo {
    let mut info = LauncherInfo {
        kind: "bottles".into(),
        name: "Bottles".into(),
        root: None,
        flatpak: false,
        games: vec![],
        error: None,
    };
    let found = first_existing(vec![
        (data_home().join("bottles"), false),
        (flatpak("com.usebottles.bottles").join("data/bottles"), true),
    ]);
    let Some((root, is_flatpak)) = found else {
        return info;
    };
    info.root = Some(root.display().to_string());
    info.flatpak = is_flatpak;

    let Ok(entries) = fs::read_dir(root.join("bottles")) else {
        return info;
    };
    for entry in entries.flatten() {
        let Ok(text) = fs::read_to_string(entry.path().join("bottle.yml")) else {
            continue;
        };
        let field = |key: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(key))
                .map(|v| v.trim().trim_matches('"').to_string())
        };
        let id = entry.file_name().to_string_lossy().into_owned();
        let name = field("Name:").unwrap_or_else(|| id.clone());
        let title = match field("Runner:") {
            Some(runner) => format!("{name} · {runner}"),
            None => name,
        };
        info.games.push(LibraryGame::new(id, title, true, None));
    }
    info.games.sort_by_key(|a| a.title.to_lowercase());
    info
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
#[cfg(feature = "tauri-app")]
pub async fn scan_launchers() -> Result<Vec<LauncherInfo>, String> {
    tokio::task::spawn_blocking(scan_all)
        .await
        .map_err(|e| e.to_string())
}

pub(crate) fn scan_all() -> Vec<LauncherInfo> {
    let mut all = vec![scan_steam(), scan_lutris(), scan_heroic(), scan_bottles()];
    all.extend(crate::custom::scan());
    all
}

#[cfg(test)]
mod tests {
    use super::{data_home_for, vdf_values};
    use std::path::{Path, PathBuf};

    #[test]
    fn reads_vdf_values() {
        let text = "\"AppState\"\n{\n\t\"appid\"\t\t\"480\"\n\t\"name\"\t\t\"Spacewar\"\n}";
        assert_eq!(vdf_values(text, "appid").next().as_deref(), Some("480"));
        assert_eq!(vdf_values(text, "name").next().as_deref(), Some("Spacewar"));
        assert!(vdf_values(text, "missing").next().is_none());
    }

    #[test]
    fn flatpak_uses_host_data_home_for_native_steam_and_shared_runners() {
        assert_eq!(
            data_home_for(
                Path::new("/home/deck"),
                Some(PathBuf::from("/app/data")),
                true
            ),
            PathBuf::from("/home/deck/.local/share")
        );
        assert_eq!(
            data_home_for(
                Path::new("/home/deck"),
                Some(PathBuf::from("/custom/data")),
                false
            ),
            PathBuf::from("/custom/data")
        );
    }

    #[test]
    fn converts_iso_dates() {
        assert_eq!(super::iso_to_epoch("1970-01-02T00:00:01.5Z"), Some(86_401));
        assert_eq!(
            super::iso_to_epoch("2026-04-29T05:16:53.676Z"),
            Some(1_777_439_813)
        );
        assert_eq!(super::iso_to_epoch("nonsense"), None);
    }

    #[test]
    fn parses_shortcuts() {
        let mut d = b"\0shortcuts\0\x000\0\x02appid\0".to_vec();
        d.extend_from_slice(&0x8000_0001u32.to_le_bytes());
        d.extend_from_slice(b"\x01AppName\0My Game\0\x08\x08");
        assert_eq!(
            super::parse_shortcuts(&d),
            vec![(0x8000_0001, "My Game".to_string())]
        );
    }

    #[test]
    #[ignore = "reads the launchers installed on this machine"]
    fn scans_this_machine() {
        for l in [
            super::scan_steam(),
            super::scan_lutris(),
            super::scan_heroic(),
            super::scan_bottles(),
        ] {
            println!(
                "{}: root={:?} games={} installed={} nonsteam={} err={:?} first={:?}",
                l.kind,
                l.root,
                l.games.len(),
                l.games.iter().filter(|g| g.installed).count(),
                l.games.iter().filter(|g| g.nonsteam).count(),
                l.error,
                l.games.first().map(|g| &g.title)
            );
        }
    }
}

use crate::custom::CustomLauncher;
use crate::launchers::{
    config_home, find_heroic, find_lutris, find_steam, flatpak, scan_heroic, scan_steam,
};
use crate::runners::all_locations;
use crate::vdf::{self, Node};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

struct Candidate {
    launcher: &'static str,
    kind: &'static str,
    flatpak: bool,
    name: String,
    path: PathBuf,
    identity: PathBuf,
}

#[derive(Default)]
struct Counts {
    games: HashSet<String>,
    bottles: HashSet<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunnerCount {
    pub path: String,
    pub games: usize,
    pub bottles: usize,
    pub alias_games: usize,
    pub alias_for: Option<String>,
}

#[derive(Serialize)]
pub struct UsageResult {
    pub runners: Vec<RunnerCount>,
    pub warnings: Vec<String>,
}

struct Collector {
    candidates: Vec<Candidate>,
    binaries: HashMap<PathBuf, HashSet<PathBuf>>,
    counts: HashMap<PathBuf, Counts>,
    warnings: Vec<String>,
}

impl Collector {
    fn new() -> Result<Self, String> {
        let mut collector = Self {
            candidates: Vec::new(),
            binaries: HashMap::new(),
            counts: HashMap::new(),
            warnings: Vec::new(),
        };
        for location in all_locations()? {
            let entries = match fs::read_dir(&location.path) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    collector
                        .warnings
                        .push(format!("Cannot inspect {}: {e}", location.path.display()));
                    continue;
                }
            };
            for entry in entries {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(e) => {
                        collector
                            .warnings
                            .push(format!("Cannot list {}: {e}", location.path.display()));
                        continue;
                    }
                };
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                    collector.warnings.push(format!(
                        "Non-UTF-8 runner name in {}.",
                        location.path.display()
                    ));
                    continue;
                };
                if name.starts_with('.') {
                    continue;
                }
                match fs::canonicalize(&path) {
                    Ok(identity) => collector.candidates.push(Candidate {
                        launcher: location.launcher,
                        kind: location.kind,
                        flatpak: location.flatpak,
                        name,
                        path,
                        identity,
                    }),
                    Err(e) => collector
                        .warnings
                        .push(format!("Cannot resolve {}: {e}", path.display())),
                }
            }
        }
        collector.index_binaries();
        Ok(collector)
    }

    fn index_binaries(&mut self) {
        for candidate in &self.candidates {
            for name in [
                "proton",
                "bin/wine",
                "bin/wine64",
                "files/bin/wine",
                "files/bin/wine64",
                "dist/bin/wine",
                "dist/bin/wine64",
            ] {
                let path = candidate.path.join(name);
                self.binaries
                    .entry(path.clone())
                    .or_default()
                    .insert(candidate.identity.clone());
                if let Ok(path) = fs::canonicalize(path) {
                    self.binaries
                        .entry(path)
                        .or_default()
                        .insert(candidate.identity.clone());
                }
            }
        }
    }

    fn record_name(
        &mut self,
        launcher: &str,
        kind: &str,
        is_flatpak: bool,
        name: &str,
        key: &str,
        bottle: bool,
    ) {
        let identities: HashSet<_> = self
            .candidates
            .iter()
            .filter(|c| {
                c.launcher == launcher
                    && c.kind == kind
                    && c.flatpak == is_flatpak
                    && c.name == name
            })
            .map(|c| c.identity.clone())
            .collect();
        if identities.len() == 1 {
            self.record(identities.into_iter().next().unwrap(), key, bottle);
        }
    }

    fn record(&mut self, identity: PathBuf, key: &str, bottle: bool) {
        let counts = self.counts.entry(identity).or_default();
        if bottle {
            counts.bottles.insert(key.to_string());
        } else {
            counts.games.insert(key.to_string());
        }
    }

    fn record_executable(&mut self, executable: &Path, key: &str) {
        let mut identities = self.binaries.get(executable).cloned().unwrap_or_default();
        if let Ok(path) = fs::canonicalize(executable) {
            if let Some(matches) = self.binaries.get(&path) {
                identities.extend(matches.iter().cloned());
            }
        }
        if identities.len() == 1 {
            self.record(identities.into_iter().next().unwrap(), key, false);
        }
    }

    fn finish(mut self) -> UsageResult {
        let mut versions = HashMap::new();
        for candidate in &self.candidates {
            if candidate.kind != "proton" || versions.contains_key(&candidate.identity) {
                continue;
            }
            match read_optional(&candidate.path.join("version")) {
                Ok(version) => {
                    versions.insert(candidate.identity.clone(), version);
                }
                Err(error) => {
                    self.warnings.push(error);
                    versions.insert(candidate.identity.clone(), None);
                }
            }
        }
        let mut alias_for = HashMap::new();
        let mut alias_games: HashMap<PathBuf, HashSet<String>> = HashMap::new();
        for alias in self
            .candidates
            .iter()
            .filter(|candidate| candidate.kind == "proton" && is_latest_alias(&candidate.name))
        {
            let Some(Some(version)) = versions.get(&alias.identity) else {
                continue;
            };
            let Some(name) = version.split_whitespace().last() else {
                continue;
            };
            let targets: HashSet<_> = self
                .candidates
                .iter()
                .filter(|candidate| {
                    candidate.kind == alias.kind
                        && candidate.name == name
                        && !is_latest_alias(&candidate.name)
                        && versions.get(&candidate.identity).and_then(Option::as_ref)
                            == Some(version)
                })
                .map(|candidate| candidate.identity.clone())
                .collect();
            if targets.is_empty() {
                continue;
            }
            alias_for.insert(alias.path.clone(), name.to_string());
            if let Some(count) = self.counts.get(&alias.identity) {
                for target in targets
                    .into_iter()
                    .filter(|target| *target != alias.identity)
                {
                    alias_games
                        .entry(target)
                        .or_default()
                        .extend(count.games.iter().cloned());
                }
            }
        }
        let runners = self
            .candidates
            .into_iter()
            .map(|candidate| {
                let count = self.counts.get(&candidate.identity);
                let aliases = alias_games.get(&candidate.identity);
                RunnerCount {
                    path: candidate.path.display().to_string(),
                    games: count.map_or(0, |c| c.games.len()),
                    bottles: count.map_or(0, |c| c.bottles.len()),
                    alias_games: aliases.map_or(0, |games| {
                        games
                            .iter()
                            .filter(|game| !count.is_some_and(|c| c.games.contains(*game)))
                            .count()
                    }),
                    alias_for: alias_for.get(&candidate.path).cloned(),
                }
            })
            .collect();
        UsageResult {
            runners,
            warnings: self.warnings,
        }
    }
}

fn is_latest_alias(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(" latest") || name.ends_with("-latest")
}

fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Cannot read {}: {e}", path.display())),
    }
}

fn object<'a>(items: &'a [(String, Node)], name: &str) -> Option<&'a [(String, Node)]> {
    items.iter().find_map(|(key, value)| match value {
        Node::Object(items) if key.eq_ignore_ascii_case(name) => Some(items.as_slice()),
        _ => None,
    })
}

fn steam_assignments(text: &str) -> Result<Vec<(String, String)>, String> {
    let tree = vdf::parse(text)?;
    let mut node = tree.as_slice();
    for key in [
        "InstallConfigStore",
        "Software",
        "Valve",
        "Steam",
        "CompatToolMapping",
    ] {
        let Some(next) = object(node, key) else {
            return Ok(Vec::new());
        };
        node = next;
    }
    Ok(node
        .iter()
        .filter_map(|(id, value)| {
            let Node::Object(fields) = value else {
                return None;
            };
            let name = fields.iter().find_map(|(key, value)| match value {
                Node::Value(name) if key.eq_ignore_ascii_case("name") && !name.is_empty() => {
                    Some(name.clone())
                }
                _ => None,
            })?;
            Some((id.clone(), name))
        })
        .collect())
}

fn collect_steam(collector: &mut Collector) -> Result<(), String> {
    let Some((root, is_flatpak)) = find_steam() else {
        return Ok(());
    };
    let installed: HashSet<_> = scan_steam()
        .games
        .into_iter()
        .filter(|g| g.installed)
        .map(|g| g.id)
        .collect();
    collect_steam_at(collector, &root, is_flatpak, &installed)
}

fn collect_steam_at(
    collector: &mut Collector,
    root: &Path,
    is_flatpak: bool,
    installed: &HashSet<String>,
) -> Result<(), String> {
    let path = root.join("config/config.vdf");
    let Some(text) = read_optional(&path)? else {
        return Ok(());
    };
    let mut tools: HashMap<String, HashSet<PathBuf>> = HashMap::new();
    for candidate in collector.candidates.iter().filter(|c| {
        c.launcher == "steam"
            && c.kind == "proton"
            && c.flatpak == is_flatpak
            && !c.name.starts_with('.')
    }) {
        let manifest = candidate.path.join("compatibilitytool.vdf");
        let identifiers = match read_optional(&manifest) {
            Ok(Some(text)) => match steam_tool_identifiers(&text) {
                Ok(identifiers) if !identifiers.is_empty() => identifiers,
                Ok(_) => {
                    collector
                        .warnings
                        .push(format!("No Steam tools found in {}.", manifest.display()));
                    continue;
                }
                Err(error) => {
                    collector
                        .warnings
                        .push(format!("Cannot parse {}: {error}", manifest.display()));
                    continue;
                }
            },
            Ok(None) => vec![candidate.name.clone()],
            Err(error) => {
                collector.warnings.push(error);
                continue;
            }
        };
        for identifier in identifiers {
            tools
                .entry(identifier)
                .or_default()
                .insert(candidate.identity.clone());
        }
    }
    let mut ambiguous = HashSet::new();
    for (id, name) in
        steam_assignments(&text).map_err(|e| format!("Cannot parse {}: {e}", path.display()))?
    {
        if id != "0" && installed.contains(&id) {
            if let Some(identities) = tools.get(&name) {
                if identities.len() == 1 {
                    collector.record(
                        identities.iter().next().unwrap().clone(),
                        &format!("steam:{id}"),
                        false,
                    );
                } else if ambiguous.insert(name.clone()) {
                    collector.warnings.push(format!("Steam tool {name} has multiple installed copies; usage cannot be assigned reliably."));
                }
            }
        }
    }
    Ok(())
}

fn steam_tool_identifiers(text: &str) -> Result<Vec<String>, String> {
    let tree = vdf::parse(text)?;
    let Some(tools) =
        object(&tree, "compatibilitytools").and_then(|root| object(root, "compat_tools"))
    else {
        return Ok(Vec::new());
    };
    Ok(tools
        .iter()
        .filter_map(|(name, value)| matches!(value, Node::Object(_)).then_some(name.clone()))
        .collect())
}

fn yaml_file(path: &Path) -> Result<Option<serde_yaml::Value>, String> {
    read_optional(path)?
        .map(|text| {
            serde_yaml::from_str(&text).map_err(|e| format!("Cannot parse {}: {e}", path.display()))
        })
        .transpose()
}

fn collect_lutris(collector: &mut Collector) -> Result<(), String> {
    let Some((root, is_flatpak)) = find_lutris() else {
        return Ok(());
    };
    let config = if is_flatpak {
        flatpak("net.lutris.Lutris").join("config/lutris")
    } else {
        config_home().join("lutris")
    };
    collect_lutris_at(collector, &root, &config, is_flatpak)
}

fn collect_lutris_at(
    collector: &mut Collector,
    root: &Path,
    config: &Path,
    is_flatpak: bool,
) -> Result<(), String> {
    let default = yaml_file(&config.join("runners/wine.yml"))?;
    let conn = Connection::open_with_flags(root.join("pga.db"), OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Cannot read Lutris database: {e}"))?;
    let mut stmt = conn
        .prepare("SELECT slug, configpath, runner FROM games WHERE installed = 1")
        .map_err(|e| format!("Cannot read Lutris games: {e}"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })
        .map_err(|e| format!("Cannot read Lutris games: {e}"))?;
    for row in rows {
        let (slug, configpath, runner) =
            row.map_err(|e| format!("Cannot read Lutris game: {e}"))?;
        if runner.as_deref() != Some("wine") {
            continue;
        }
        let Some(configpath) =
            configpath.filter(|p| !p.is_empty() && !p.contains(['/', '\\']) && !p.starts_with('.'))
        else {
            collector.warnings.push(format!(
                "Lutris game {slug} has no readable configuration path."
            ));
            continue;
        };
        let path = config.join("games").join(format!("{configpath}.yml"));
        let game = match yaml_file(&path) {
            Ok(Some(game)) => game,
            Ok(None) => {
                collector.warnings.push(format!(
                    "Lutris configuration {} is missing.",
                    path.display()
                ));
                continue;
            }
            Err(e) => {
                collector.warnings.push(e);
                continue;
            }
        };
        for (field, kind) in [
            ("version", "wine"),
            ("dxvk_version", "dxvk"),
            ("vkd3d_version", "vkd3d"),
        ] {
            if kind != "wine" {
                let enabled = game["wine"][kind]
                    .as_bool()
                    .or_else(|| default.as_ref().and_then(|d| d["wine"][kind].as_bool()));
                if enabled != Some(true) {
                    continue;
                }
            }
            let name = game["wine"][field]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    default
                        .as_ref()
                        .and_then(|d| d["wine"][field].as_str())
                        .filter(|s| !s.is_empty())
                });
            if let Some(name) = name {
                collector.record_name(
                    "lutris",
                    kind,
                    is_flatpak,
                    name,
                    &format!("lutris:{slug}"),
                    false,
                );
            }
        }
    }
    Ok(())
}

fn collect_heroic(collector: &mut Collector) -> Result<(), String> {
    let Some((root, _)) = find_heroic() else {
        return Ok(());
    };
    let ids = scan_heroic()
        .games
        .into_iter()
        .filter(|g| g.installed)
        .map(|g| g.id);
    collect_heroic_at(collector, &root, ids);
    Ok(())
}

fn collect_heroic_at(
    collector: &mut Collector,
    root: &Path,
    ids: impl IntoIterator<Item = String>,
) {
    for id in ids {
        if id.contains(['/', '\\']) || id.starts_with('.') {
            continue;
        }
        let path = root.join("GamesConfig").join(format!("{id}.json"));
        let text = match read_optional(&path) {
            Ok(Some(text)) => text,
            Ok(None) => continue,
            Err(error) => {
                collector.warnings.push(error);
                continue;
            }
        };
        let doc: serde_json::Value = match serde_json::from_str(&text) {
            Ok(doc) => doc,
            Err(e) => {
                collector
                    .warnings
                    .push(format!("Cannot parse {}: {e}", path.display()));
                continue;
            }
        };
        let wine = &doc[&id]["wineVersion"];
        if matches!(wine["type"].as_str(), Some("wine" | "proton")) {
            if let Some(bin) = wine["bin"].as_str() {
                collector.record_executable(Path::new(bin), &format!("heroic:{id}"));
            }
        }
    }
}

fn collect_bottles(collector: &mut Collector) -> Result<(), String> {
    for location in all_locations()?
        .into_iter()
        .filter(|l| l.launcher == "bottles" && l.kind == "wine")
    {
        let Some(root) = location.path.parent() else {
            continue;
        };
        collect_bottles_at(collector, &root.join("bottles"), location.flatpak)?;
    }
    Ok(())
}

fn collect_bottles_at(
    collector: &mut Collector,
    dir: &Path,
    is_flatpak: bool,
) -> Result<(), String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("Cannot read {}: {e}", dir.display())),
    };
    for entry in entries {
        let entry = entry.map_err(|e| format!("Cannot list {}: {e}", dir.display()))?;
        let path = entry.path().join("bottle.yml");
        let doc = match yaml_file(&path) {
            Ok(Some(doc)) => doc,
            Ok(None) => continue,
            Err(e) => {
                collector.warnings.push(e);
                continue;
            }
        };
        let key = format!("bottle:{}", entry.path().display());
        for (field, kind, enabled) in [
            ("Runner", "wine", true),
            (
                "DXVK",
                "dxvk",
                doc["Parameters"]["dxvk"].as_bool() == Some(true),
            ),
            (
                "VKD3D",
                "vkd3d",
                doc["Parameters"]["vkd3d"].as_bool() == Some(true),
            ),
        ] {
            if enabled {
                if let Some(name) = doc[field].as_str() {
                    collector.record_name("bottles", kind, is_flatpak, name, &key, true);
                }
            }
        }
    }
    Ok(())
}

fn quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_./:@%+=,-".contains(c))
    {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', r"'\''"))
    }
}

fn collect_custom(collector: &mut Collector) -> Result<(), String> {
    let path = config_home().join("penguindb-desktop/custom-launchers.json");
    let Some(text) = read_optional(&path)? else {
        return Ok(());
    };
    let launchers: Vec<CustomLauncher> =
        serde_json::from_str(&text).map_err(|e| format!("Cannot parse {}: {e}", path.display()))?;
    collect_custom_games(collector, launchers);
    Ok(())
}

fn collect_custom_games(collector: &mut Collector, launchers: Vec<CustomLauncher>) {
    let binaries: Vec<_> = collector
        .candidates
        .iter()
        .flat_map(|candidate| {
            ["proton", "bin/wine", "bin/wine64"].map(|bin| candidate.path.join(bin))
        })
        .collect();
    for launcher in launchers {
        for game in launcher.games {
            let command = game.command.trim_start();
            for bin in &binaries {
                let word = quote(&bin.display().to_string());
                if command
                    .strip_prefix(&word)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
                {
                    collector
                        .record_executable(bin, &format!("custom:{}:{}", launcher.id, game.id));
                    break;
                }
            }
        }
    }
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn runner_usage() -> Result<UsageResult, String> {
    tokio::task::spawn_blocking(|| {
        let mut collector = Collector::new()?;
        for scan in [
            collect_steam,
            collect_lutris,
            collect_heroic,
            collect_bottles,
            collect_custom,
        ] {
            if let Err(error) = scan(&mut collector) {
                collector.warnings.push(error);
            }
        }
        Ok(collector.finish())
    })
    .await
    .map_err(|e| format!("Cannot scan runner usage: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::custom::CustomGame;
    use std::os::unix::fs::symlink;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            Self(
                crate::runner_migration::unique_dir(&std::env::temp_dir(), "runner-usage-test")
                    .unwrap(),
            )
        }
        fn path(&self, path: &str) -> PathBuf {
            self.0.join(path)
        }
        fn dir(&self, path: &str) -> PathBuf {
            let path = self.path(path);
            fs::create_dir_all(&path).unwrap();
            path
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn candidate(launcher: &'static str, kind: &'static str, path: PathBuf) -> Candidate {
        Candidate {
            launcher,
            kind,
            flatpak: false,
            name: path.file_name().unwrap().to_str().unwrap().into(),
            identity: fs::canonicalize(&path).unwrap(),
            path,
        }
    }
    fn collector(candidates: Vec<Candidate>) -> Collector {
        let mut collector = Collector {
            candidates,
            binaries: HashMap::new(),
            counts: HashMap::new(),
            warnings: Vec::new(),
        };
        collector.index_binaries();
        collector
    }

    #[test]
    fn counts_installed_assignments_and_shared_aliases_without_guessing_native_games() {
        let fixture = Fixture::new();
        let shared = fixture.dir("shared/GE-Proton");
        fs::write(shared.join("proton"), b"binary").unwrap();
        fixture.dir("steam/config");
        fixture.dir("Steam library/compatibilitytools.d");
        let steam = fixture.path("Steam library/compatibilitytools.d/GE-Proton");
        symlink(&shared, &steam).unwrap();
        let other = fixture.dir("other/GE-Proton");
        let mut collector = collector(vec![
            candidate("shared", "proton", shared.clone()),
            candidate("steam", "proton", steam.clone()),
            candidate("heroic", "proton", other.clone()),
        ]);
        fs::write(
            fixture.path("steam/config/config.vdf"),
            r#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" {
                        "0" { "name" "GE-Proton" }
                        "100" { "name" "GE-Proton" }
                        "200" { "name" "GE-Proton" }
                    } } } } }"#,
        )
        .unwrap();
        collect_steam_at(
            &mut collector,
            &fixture.path("steam"),
            false,
            &["100".into(), "300".into()].into(),
        )
        .unwrap();

        fixture.dir("heroic/GamesConfig");
        let configured = serde_json::json!({"game": {"wineVersion": {"type":"proton", "bin": shared.join("proton")}}});
        let native = serde_json::json!({"native": {"wineVersion": {"type":"linux", "bin": shared.join("proton")}}});
        fs::write(
            fixture.path("heroic/GamesConfig/game.json"),
            configured.to_string(),
        )
        .unwrap();
        fs::write(
            fixture.path("heroic/GamesConfig/native.json"),
            native.to_string(),
        )
        .unwrap();
        fs::write(fixture.path("heroic/GamesConfig/bad.json"), "{").unwrap();
        collect_heroic_at(
            &mut collector,
            &fixture.path("heroic"),
            ["bad".into(), "game".into(), "native".into()],
        );
        let game = CustomGame {
            id: "installed".into(),
            command: format!(
                "{} run game.exe",
                quote(&steam.join("proton").display().to_string())
            ),
            ..Default::default()
        };
        collect_custom_games(
            &mut collector,
            vec![CustomLauncher {
                id: "test".into(),
                games: vec![game],
                ..Default::default()
            }],
        );
        let result = collector.finish();
        assert_eq!(
            result
                .runners
                .iter()
                .find(|r| r.path == shared.to_str().unwrap())
                .unwrap()
                .games,
            3
        );
        assert_eq!(
            result
                .runners
                .iter()
                .find(|r| r.path == steam.to_str().unwrap())
                .unwrap()
                .games,
            3
        );
        assert_eq!(
            result
                .runners
                .iter()
                .find(|r| r.path == other.to_str().unwrap())
                .unwrap()
                .games,
            0
        );
        assert_eq!(result.warnings.len(), 1);
    }

    #[test]
    fn steam_alias_usage_is_shown_separately_for_matching_version() {
        let fixture = Fixture::new();
        let shared = fixture.dir("shared/GE-Proton11-12");
        let alias = fixture.dir("shared/Proton-GE Latest");
        let mismatch = fixture.dir("shared/Other Latest");
        for path in [&shared, &alias] {
            fs::write(path.join("version"), "123 GE-Proton11-12\n").unwrap();
        }
        fs::write(mismatch.join("version"), "456 GE-Proton11-12\n").unwrap();
        fixture.dir("steam/config");
        fixture.dir("steam/tools");
        let steam_version = fixture.path("steam/tools/GE-Proton11-12");
        let steam_alias = fixture.path("steam/tools/Proton-GE Latest");
        let steam_mismatch = fixture.path("steam/tools/Other Latest");
        let backup = fixture.dir("steam/tools/.penguindb-backup-1");
        for (target, link) in [
            (&shared, &steam_version),
            (&alias, &steam_alias),
            (&mismatch, &steam_mismatch),
        ] {
            symlink(target, link).unwrap();
        }
        fs::write(alias.join("compatibilitytool.vdf"), r#""compatibilitytools" { "compat_tools" { "steam-alias-id" { "install_path" "." } } }"#).unwrap();
        fs::copy(
            alias.join("compatibilitytool.vdf"),
            backup.join("compatibilitytool.vdf"),
        )
        .unwrap();
        fs::write(shared.join("compatibilitytool.vdf"), r#""compatibilitytools" { "compat_tools" { "GE-Proton11-12" { "install_path" "." } } }"#).unwrap();
        fs::write(
            fixture.path("steam/config/config.vdf"),
            r#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" {
                "1" { "name" "steam-alias-id" }
                "2" { "name" "GE-Proton11-12" }
                "3" { "name" "Other Latest" }
                "4" { "name" "steam-alias-id" }
            } } } } }"#,
        )
        .unwrap();
        let mut collector = collector(vec![
            candidate("shared", "proton", shared.clone()),
            candidate("shared", "proton", alias.clone()),
            candidate("steam", "proton", steam_version.clone()),
            candidate("steam", "proton", steam_alias.clone()),
            candidate("steam", "proton", steam_mismatch.clone()),
            candidate("steam", "proton", backup),
        ]);
        collect_steam_at(
            &mut collector,
            &fixture.path("steam"),
            false,
            &["1".into(), "2".into(), "3".into()].into(),
        )
        .unwrap();
        let result = collector.finish();
        let version = result
            .runners
            .iter()
            .find(|r| r.path == shared.to_str().unwrap())
            .unwrap();
        assert_eq!((version.games, version.alias_games), (1, 1));
        let link = result
            .runners
            .iter()
            .find(|r| r.path == steam_version.to_str().unwrap())
            .unwrap();
        assert_eq!((link.games, link.alias_games), (1, 1));
        let alias = result
            .runners
            .iter()
            .find(|r| r.path == steam_alias.to_str().unwrap())
            .unwrap();
        assert_eq!(alias.games, 1);
        assert_eq!(alias.alias_for.as_deref(), Some("GE-Proton11-12"));
        let mismatch = result
            .runners
            .iter()
            .find(|r| r.path == steam_mismatch.to_str().unwrap())
            .unwrap();
        assert_eq!(mismatch.games, 1);
        assert_eq!(mismatch.alias_for, None);
        assert!(result.warnings.is_empty());
    }

    #[test]
    fn ambiguous_steam_tool_identifier_is_not_assigned() {
        let fixture = Fixture::new();
        let first = fixture.dir("steam/first");
        let second = fixture.dir("steam/second");
        fixture.dir("steam/config");
        let manifest =
            r#""compatibilitytools" { "compat_tools" { "same-tool" { "install_path" "." } } }"#;
        fs::write(first.join("compatibilitytool.vdf"), manifest).unwrap();
        fs::write(second.join("compatibilitytool.vdf"), manifest).unwrap();
        fs::write(fixture.path("steam/config/config.vdf"),
            r#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" { "1" { "name" "same-tool" } } } } } }"#).unwrap();
        let mut collector = collector(vec![
            candidate("steam", "proton", first),
            candidate("steam", "proton", second),
        ]);
        collect_steam_at(
            &mut collector,
            &fixture.path("steam"),
            false,
            &["1".into()].into(),
        )
        .unwrap();
        let result = collector.finish();
        assert!(result.runners.iter().all(|runner| runner.games == 0));
        assert_eq!(result.warnings.len(), 1);
    }

    #[test]
    fn alias_symlink_does_not_relabel_or_double_count_its_target() {
        let fixture = Fixture::new();
        let version = fixture.dir("shared/GE-Proton11-12");
        fs::write(version.join("version"), "123 GE-Proton11-12\n").unwrap();
        fixture.dir("steam/tools");
        let alias = fixture.path("steam/tools/Proton-GE Latest");
        symlink(&version, &alias).unwrap();
        let mut collector = collector(vec![
            candidate("shared", "proton", version.clone()),
            candidate("steam", "proton", alias.clone()),
        ]);
        collector.record(fs::canonicalize(&version).unwrap(), "steam:1", false);
        let result = collector.finish();
        let target = result
            .runners
            .iter()
            .find(|r| r.path == version.to_str().unwrap())
            .unwrap();
        assert_eq!(
            (
                target.games,
                target.alias_games,
                target.alias_for.as_deref()
            ),
            (1, 0, None)
        );
        let alias = result
            .runners
            .iter()
            .find(|r| r.path == alias.to_str().unwrap())
            .unwrap();
        assert_eq!(alias.alias_for.as_deref(), Some("GE-Proton11-12"));
        assert_eq!((alias.games, alias.alias_games), (1, 0));
    }

    #[test]
    fn lutris_defaults_and_bottles_exclude_native_and_disabled_components() {
        let fixture = Fixture::new();
        let shared = fixture.dir("shared/GE-Wine");
        let lutris_parent = fixture.dir("lutris/wine");
        let bottles_parent = fixture.dir("bottles/runners");
        let lutris = lutris_parent.join("GE-Wine");
        let bottles = bottles_parent.join("GE-Wine");
        symlink(&shared, &lutris).unwrap();
        symlink(&shared, &bottles).unwrap();
        let dxvk = fixture.dir("bottles/dxvk/dxvk-1");
        let mut collector = collector(vec![
            candidate("shared", "wine", shared.clone()),
            candidate("lutris", "wine", lutris),
            candidate("bottles", "wine", bottles),
            candidate("bottles", "dxvk", dxvk.clone()),
        ]);
        let data = fixture.dir("lutris/data");
        let config = fixture.dir("lutris/config");
        fixture.dir("lutris/config/runners");
        fixture.dir("lutris/config/games");
        fs::write(
            config.join("runners/wine.yml"),
            "wine:\n  version: GE-Wine\n",
        )
        .unwrap();
        fs::write(config.join("games/windows.yml"), "wine: {}\n").unwrap();
        fs::write(
            config.join("games/native.yml"),
            "wine:\n  version: GE-Wine\n",
        )
        .unwrap();
        let db = Connection::open(data.join("pga.db")).unwrap();
        db.execute_batch("CREATE TABLE games (slug TEXT, configpath TEXT, runner TEXT, installed INTEGER);
                    INSERT INTO games VALUES ('windows', 'windows', 'wine', 1), ('native', 'native', 'linux', 1), ('removed', 'windows', 'wine', 0);").unwrap();
        collect_lutris_at(&mut collector, &data, &config, false).unwrap();
        let bottle = fixture.dir("bottles/bottles/one");
        fs::write(
            bottle.join("bottle.yml"),
            "Runner: GE-Wine\nDXVK: dxvk-1\nParameters:\n  dxvk: false\n",
        )
        .unwrap();
        let enabled = fixture.dir("bottles/bottles/two");
        fs::write(
            enabled.join("bottle.yml"),
            "Runner: GE-Wine\nDXVK: dxvk-1\nParameters:\n  dxvk: true\n",
        )
        .unwrap();
        collect_bottles_at(&mut collector, &fixture.path("bottles/bottles"), false).unwrap();
        let result = collector.finish();
        let wine = result
            .runners
            .iter()
            .find(|r| r.path == shared.to_str().unwrap())
            .unwrap();
        assert_eq!((wine.games, wine.bottles), (1, 2));
        assert_eq!(
            result
                .runners
                .iter()
                .find(|r| r.path == dxvk.to_str().unwrap())
                .unwrap()
                .bottles,
            1
        );
        assert!(result.warnings.is_empty());
    }
}

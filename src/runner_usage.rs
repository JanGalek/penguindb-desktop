use crate::steam_appinfo;

use crate::custom::CustomLauncher;
use crate::launchers::{
    config_home, find_heroic, find_lutris, find_steam, flatpak, scan_heroic, scan_steam,
    steam_libraries,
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
    pub alias_version: Option<String>,
    pub steam_default: bool,
}

#[derive(Serialize)]
pub struct SteamDefault {
    pub name: String,
    pub version: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageResult {
    pub runners: Vec<RunnerCount>,
    pub warnings: Vec<String>,
    pub steam_default: Option<SteamDefault>,
}

struct Collector {
    candidates: Vec<Candidate>,
    binaries: HashMap<PathBuf, HashSet<PathBuf>>,
    counts: HashMap<PathBuf, Counts>,
    steam_defaults: HashSet<PathBuf>,
    warnings: Vec<String>,
}

impl Collector {
    fn new() -> Result<Self, String> {
        let mut collector = Self {
            candidates: Vec::new(),
            binaries: HashMap::new(),
            counts: HashMap::new(),
            steam_defaults: HashSet::new(),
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
        let steam_default = self
            .candidates
            .iter()
            .find(|candidate| {
                candidate.launcher == "steam" && self.steam_defaults.contains(&candidate.identity)
            })
            .map(|candidate| SteamDefault {
                name: candidate.name.clone(),
                version: versions
                    .get(&candidate.identity)
                    .and_then(Option::as_ref)
                    .and_then(|version| version.split_whitespace().last())
                    .map(str::to_owned),
            });
        let mut alias_for = HashMap::new();
        let mut alias_games: HashMap<PathBuf, HashSet<String>> = HashMap::new();
        let mut steam_defaults = self.steam_defaults.clone();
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
            if self.steam_defaults.contains(&alias.identity) {
                steam_defaults.extend(targets.iter().cloned());
            }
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
                    alias_version: if is_latest_alias(&candidate.name) {
                        versions
                            .get(&candidate.identity)
                            .and_then(Option::as_ref)
                            .and_then(|version| version.split_whitespace().last())
                            .map(str::to_owned)
                    } else {
                        None
                    },
                    steam_default: steam_defaults.contains(&candidate.identity),
                }
            })
            .collect();
        UsageResult {
            runners,
            warnings: self.warnings,
            steam_default,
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

pub(crate) fn report_runner_name(path: &Path, name: &str) -> Result<String, String> {
    if name.eq_ignore_ascii_case("Proton Experimental") {
        return Ok("Proton-Experimental".into());
    }
    if let Some(metadata) = read_optional(&path.join("version"))? {
        if let Some(version) = metadata.split_whitespace().last() {
            if version.starts_with(|c: char| c.is_ascii_digit()) && !is_latest_alias(name) {
                let prefix = name
                    .split(|c: char| c.is_ascii_digit())
                    .next()
                    .unwrap_or(name);
                return Ok(format!("{prefix}{version}"));
            }
            return Ok(version.to_string());
        }
    }
    if is_latest_alias(name) {
        return Err(format!("Cannot determine the actual version of {name}."));
    }
    Ok(name.to_string())
}

impl Collector {
    fn game_runner(&self, launcher: &str, id: &str) -> Result<Option<String>, String> {
        let key = format!("{launcher}:{id}");
        let identities: HashSet<_> = self
            .counts
            .iter()
            .filter(|(_, counts)| counts.games.contains(&key))
            .map(|(identity, _)| identity)
            .collect();
        if identities.len() > 1 {
            return Err(
                "Multiple runner assignments were found for this game; choose one manually.".into(),
            );
        }
        let Some(identity) = identities.into_iter().next() else {
            return Ok(None);
        };
        let candidate = self
            .candidates
            .iter()
            .find(|candidate| &candidate.identity == identity)
            .ok_or("The configured runner could not be resolved.")?;
        report_runner_name(&candidate.path, &candidate.name).map(Some)
    }
}

pub(crate) struct ReportRunners {
    pub installed: Vec<String>,
    pub configured: Option<(String, String)>,
    pub warnings: Vec<String>,
}

fn include_steam_tools(
    collector: &mut Collector,
    root: &Path,
    flatpak: bool,
) -> Result<(), String> {
    for library in steam_libraries(root)? {
        let common = library.join("common");
        let entries = match fs::read_dir(&common) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("Cannot list {}: {error}", common.display())),
        };
        for entry in entries {
            let entry =
                entry.map_err(|error| format!("Cannot list {}: {error}", common.display()))?;
            let path = entry.path();
            if !path.join("proton").is_file() || !path.join("compatibilitytool.vdf").is_file() {
                continue;
            }
            let identity = fs::canonicalize(&path)
                .map_err(|error| format!("Cannot resolve {}: {error}", path.display()))?;
            collector.candidates.push(Candidate {
                launcher: "steam",
                kind: "proton",
                flatpak,
                name: entry.file_name().to_string_lossy().into_owned(),
                path,
                identity,
            });
        }
    }
    Ok(())
}

pub(crate) async fn report_runners(
    target: Option<(String, String)>,
) -> Result<ReportRunners, String> {
    tokio::task::spawn_blocking(move || {
        let mut collector = Collector::new()?;
        if let Some((root, flatpak)) = find_steam() {
            if let Err(error) = include_steam_tools(&mut collector, &root, flatpak) {
                collector.warnings.push(error);
            }
        }
        let mut installed = Vec::new();
        for candidate in &collector.candidates {
            match report_runner_name(&candidate.path, &candidate.name) {
                Ok(name) => installed.push(name),
                Err(error) => collector.warnings.push(error),
            }
        }
        installed.sort();
        installed.dedup();
        let mut configured = None;
        if let Some((launcher, id)) = target {
            let detection = (|| -> Result<Option<String>, String> {
                match launcher.as_str() {
                    "steam" => {
                        let (root, flatpak) = find_steam().ok_or("Steam was not found.")?;
                        collect_steam_at(
                            &mut collector,
                            &root,
                            flatpak,
                            &HashSet::from([id.clone()]),
                        )?;
                    }
                    "lutris" => collect_lutris(&mut collector)?,
                    "heroic" => collect_heroic(&mut collector)?,
                    _ => {
                        return Err(format!(
                            "Cannot detect the configured runner for launcher {launcher}."
                        ))
                    }
                }
                let runner = collector.game_runner(&launcher, &id)?;
                Ok(runner)
            })();
            match detection {
                Ok(runner) => configured = runner.map(|name| (launcher, name)),
                Err(error) => collector.warnings.push(error),
            }
        }
        Ok(ReportRunners {
            installed,
            configured,
            warnings: collector.warnings,
        })
    })
    .await
    .map_err(|error| format!("Cannot read the game's runner: {error}"))?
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
                Node::Value(name) if key.eq_ignore_ascii_case("name") => Some(name.clone()),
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
    let scan = scan_steam();
    if let Some(error) = scan.error {
        collector.warnings.push(error);
    }
    let installed: HashSet<_> = scan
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
    let assignments: HashMap<_, _> = steam_assignments(&text)
        .map_err(|e| format!("Cannot parse {}: {e}", path.display()))?
        .into_iter()
        .collect();
    let default = assignments
        .get("0")
        .filter(|name| tools.contains_key(*name));
    let mut ambiguous = HashSet::new();
    if let Some(name) = default {
        let identities = &tools[name];
        if identities.len() == 1 {
            collector.steam_defaults.extend(identities.iter().cloned());
        } else {
            ambiguous.insert(name.clone());
            collector.warnings.push(format!("Steam tool {name} has multiple installed copies; usage cannot be assigned reliably."));
        }
    }
    let inherited = if default.is_some() {
        inherited_steam_games(collector, root, installed, &assignments)
    } else {
        HashSet::new()
    };
    for id in installed {
        let name = assignments
            .get(id)
            .or_else(|| default.filter(|_| inherited.contains(id)));
        if let Some(name) = name {
            if let Some(identities) = tools.get(name) {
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

fn inherited_steam_games(
    collector: &mut Collector,
    root: &Path,
    installed: &HashSet<String>,
    assignments: &HashMap<String, String>,
) -> HashSet<String> {
    let pending: HashSet<_> = installed
        .iter()
        .filter(|id| !assignments.contains_key(*id))
        .cloned()
        .collect();
    if pending.is_empty() {
        return HashSet::new();
    }
    let path = root.join("appcache/appinfo.vdf");
    let platforms = match fs::read(&path) {
        Ok(bytes) => steam_appinfo::platforms(&bytes, &pending)
            .map_err(|error| format!("Cannot parse {}: {error}", path.display())),
        Err(error) => Err(format!("Cannot read {}: {error}", path.display())),
    };
    let platforms = match platforms {
        Ok(platforms) => platforms,
        Err(error) => {
            collector.warnings.push(error);
            HashMap::new()
        }
    };
    let mut inherited: HashSet<_> = platforms
        .iter()
        .filter(|(_, oslist)| {
            let platforms: Vec<_> = oslist.split(',').map(str::trim).collect();
            platforms
                .iter()
                .any(|os| os.eq_ignore_ascii_case("windows"))
                && !platforms.iter().any(|os| os.eq_ignore_ascii_case("linux"))
        })
        .map(|(id, _)| id.clone())
        .collect();
    let libraries = match steam_libraries(root) {
        Ok(libraries) => libraries,
        Err(error) => {
            collector.warnings.push(error);
            vec![root.join("steamapps")]
        }
    };
    for id in &pending {
        for library in &libraries {
            let path = library.join(format!("appmanifest_{id}.acf"));
            let tree = match read_optional(&path) {
                Ok(Some(text)) => vdf::parse(&text)
                    .map_err(|error| format!("Cannot parse {}: {error}", path.display())),
                Ok(None) => continue,
                Err(error) => Err(error),
            };
            match tree {
                Ok(tree) => {
                    if object(&tree, "AppState").and_then(|app| object(app, "UserConfig"))
                        .is_some_and(|config| config.iter().any(|(key, value)| {
                            key.eq_ignore_ascii_case("platform_override_source")
                                && matches!(value, Node::Value(os) if os.eq_ignore_ascii_case("windows"))
                        }))
                    {
                        inherited.insert(id.clone());
                    }
                }
                Err(error) => collector.warnings.push(error),
            }
            break;
        }
    }
    let unknown = pending
        .iter()
        .filter(|id| !platforms.contains_key(*id) && !inherited.contains(*id))
        .count();
    if unknown > 0 {
        collector.warnings.push(format!(
            "Steam default usage excludes {unknown} installed games with unknown platform metadata."
        ));
    }
    inherited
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
#[path = "../tests/unit/runner_usage.rs"]
mod tests;

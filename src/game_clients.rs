//! Locally registered gaming clients. No accounts or ownership are inferred.
use crate::installer::{self, InstallOutcome, InstallRequest};
use crate::launchers::{config_home, data_home, find_steam, flatpak};
use crate::profiles::{EnvironmentProfile, ProfileStore};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientKind {
    BattleNet,
    EaApp,
    UbisoftConnect,
    EpicGames,
    Origin,
    GogGalaxy,
    Itch,
    Custom,
}
impl ClientKind {
    pub fn all() -> &'static [Self] {
        &[
            Self::BattleNet,
            Self::EaApp,
            Self::UbisoftConnect,
            Self::EpicGames,
            Self::Origin,
            Self::GogGalaxy,
            Self::Itch,
            Self::Custom,
        ]
    }
    pub fn code(self) -> &'static str {
        match self {
            Self::BattleNet => "battle_net",
            Self::EaApp => "ea_app",
            Self::UbisoftConnect => "ubisoft_connect",
            Self::EpicGames => "epic_games",
            Self::Origin => "origin",
            Self::GogGalaxy => "gog_galaxy",
            Self::Itch => "itch",
            Self::Custom => "custom",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::BattleNet => "Battle.net",
            Self::EaApp => "EA app",
            Self::UbisoftConnect => "Ubisoft Connect",
            Self::EpicGames => "Epic Games",
            Self::Origin => "Origin",
            Self::GogGalaxy => "GOG Galaxy",
            Self::Itch => "itch.io",
            Self::Custom => "Custom",
        }
    }
    pub fn parse(code: &str) -> Option<Self> {
        Self::all().iter().copied().find(|k| k.code() == code)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientInstallation {
    pub id: String,
    pub kind: ClientKind,
    pub name: String,
    pub prefix: String,
    pub executable: String,
    pub runner_dir: String,
    pub proton: bool,
    pub profile_id: Option<String>,
    #[serde(default)]
    pub client_code: Option<String>,
    #[serde(default)]
    pub native: bool,
    #[serde(default)]
    pub steam_shortcut: Option<String>,
}
impl ClientInstallation {
    pub fn catalogue_code(&self) -> &str {
        self.client_code
            .as_deref()
            .unwrap_or_else(|| self.kind.code())
    }

    fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty()
            || self.name.trim().is_empty()
            || !Path::new(&self.executable).is_absolute()
            || (!self.prefix.is_empty() && !Path::new(&self.prefix).is_absolute())
            || (!self.runner_dir.is_empty() && !Path::new(&self.runner_dir).is_absolute())
            || [
                &self.id,
                &self.name,
                &self.prefix,
                &self.executable,
                &self.runner_dir,
            ]
            .iter()
            .any(|s| s.contains('\0'))
        {
            return Err("Invalid client installation fields (paths must be absolute)".into());
        }
        if self.native {
            if !matches!(self.kind, ClientKind::Itch | ClientKind::Custom)
                || !self.runner_dir.is_empty()
                || self.proton
            {
                return Err(
                    "Native clients must be itch.io or custom and cannot use a Wine/Proton runner"
                        .into(),
                );
            }
        } else if self.prefix.trim().is_empty() {
            return Err("Windows client installations require an absolute Wine prefix".into());
        }
        if let Some(id) = &self.steam_shortcut {
            if self.native
                || !self.proton
                || !self.runner_dir.is_empty()
                || !id.parse::<u32>().is_ok_and(|id| id & 0x8000_0000 != 0)
            {
                return Err("Invalid Steam-managed client registration".into());
            }
        }
        if let Some(code) = self.client_code.as_deref() {
            let valid = !code.is_empty()
                && code.len() <= 64
                && code.as_bytes()[0].is_ascii_alphanumeric()
                && code.bytes().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-'
                });
            if !valid {
                return Err("Invalid client catalogue code".into());
            }
            if self.kind != ClientKind::Custom && code != self.kind.code() {
                return Err("Catalogue code does not match the client kind".into());
            }
        } else if self.kind == ClientKind::Custom {
            return Err("Custom clients require a catalogue code".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientGameBinding {
    pub installation_id: String,
    pub slug: String,
    pub title: String,
    pub distribution: String,
    pub product_id: Option<String>,
    pub game_executable: Option<String>,
    #[serde(default)]
    pub launch: Option<ClientLaunch>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClientLaunch {
    pub executable: String,
    pub arguments: Vec<String>,
    pub source_url: String,
}

impl ClientLaunch {
    pub fn validate(&self) -> Result<(), String> {
        let valid_executable = !self.executable.is_empty()
            && self.executable.len() <= 100
            && self.executable.as_bytes()[0].is_ascii_alphanumeric()
            && self
                .executable
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._ -".contains(&c));
        let valid_source = reqwest::Url::parse(&self.source_url)
            .is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some())
            && self.source_url.len() <= 500;
        if !valid_executable
            || !valid_source
            || self.arguments.is_empty()
            || self.arguments.len() > 16
        {
            return Err("Invalid client launch recipe: executable name, arguments and HTTPS source are required.".into());
        }
        let mut has_product = false;
        for argument in &self.arguments {
            let remainder = argument.replace("{productId}", "");
            if argument.trim().is_empty()
                || argument.len() > 512
                || argument.chars().any(|c| c.is_ascii_control())
                || remainder.contains(['{', '}'])
            {
                return Err("Invalid client launch argument or placeholder.".into());
            }
            has_product |= argument.contains("{productId}");
        }
        if !has_product {
            return Err("Client launch arguments must contain {productId}.".into());
        }
        Ok(())
    }

    pub fn resolve(&self, product_id: Option<&str>) -> Result<Vec<String>, String> {
        self.validate()?;
        let product_id =
            product_id.ok_or("A verified product ID is required to launch this game.")?;
        if product_id.is_empty()
            || product_id.len() > 255
            || !product_id.as_bytes()[0].is_ascii_alphanumeric()
            || !product_id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._:-".contains(&c))
        {
            return Err("The product ID contains unsupported characters.".into());
        }
        Ok(self
            .arguments
            .iter()
            .map(|argument| argument.replace("{productId}", product_id))
            .collect())
    }
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ClientStore {
    pub installations: Vec<ClientInstallation>,
    pub bindings: Vec<ClientGameBinding>,
}
impl ClientStore {
    fn path() -> PathBuf {
        config_home()
            .join("penguindb-desktop")
            .join("game-clients.json")
    }
    pub fn load() -> Result<Self, String> {
        Self::load_from(&Self::path())
    }
    pub fn save(&self) -> Result<(), String> {
        self.save_to(&Self::path())
    }
    pub fn load_from(path: &Path) -> Result<Self, String> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("Cannot read {}: {e}", path.display())),
        };
        let store: Self = serde_json::from_str(&text)
            .map_err(|e| format!("Invalid client registry {}: {e}", path.display()))?;
        store.validate()?;
        Ok(store)
    }
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let parent = path.parent().ok_or("Invalid client registry path")?;
        fs::create_dir_all(parent)
            .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let temp = parent.join(format!(
            ".game-clients-{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let result = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&temp)
                .map_err(|e| format!("Cannot create registry temporary file: {e}"))?;
            let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
            file.write_all(&json)
                .and_then(|_| file.sync_all())
                .map_err(|e| format!("Cannot write registry: {e}"))?;
            fs::rename(&temp, path)
                .map_err(|e| format!("Cannot replace {}: {e}", path.display()))?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        for i in &self.installations {
            i.validate()?;
            if !ids.insert(&i.id) {
                return Err(format!("Duplicate client installation ID: {}", i.id));
            }
        }
        let mut bindings = HashSet::new();
        for b in &self.bindings {
            if let Some(launch) = &b.launch {
                launch.validate()?;
            }
            if !ids.contains(&b.installation_id)
                || b.slug.trim().is_empty()
                || b.title.trim().is_empty()
                || b.distribution.trim().is_empty()
                || [&b.slug, &b.title, &b.distribution]
                    .iter()
                    .any(|s| s.contains('\0'))
                || !bindings.insert((&b.installation_id, &b.slug))
            {
                return Err("Invalid, duplicate, or orphaned client game binding".into());
            }
        }
        Ok(())
    }
    pub fn upsert_installation(&mut self, installation: ClientInstallation) {
        if let Some(old) = self
            .installations
            .iter_mut()
            .find(|i| i.id == installation.id)
        {
            *old = installation;
        } else {
            self.installations.push(installation);
        }
    }
    pub fn upsert_binding(&mut self, binding: ClientGameBinding) {
        if let Some(old) = self
            .bindings
            .iter_mut()
            .find(|b| b.installation_id == binding.installation_id && b.slug == binding.slug)
        {
            *old = binding;
        } else {
            self.bindings.push(binding);
        }
    }
    pub fn remove_installation(&mut self, id: &str) {
        self.installations.retain(|i| i.id != id);
        self.bindings.retain(|b| b.installation_id != id);
    }
    pub fn remove_binding(&mut self, installation_id: &str, slug: &str) {
        self.bindings
            .retain(|b| b.installation_id != installation_id || b.slug != slug);
    }
    pub fn affected_bindings(&self, installation: &ClientInstallation) -> Vec<&ClientGameBinding> {
        let ids: HashSet<_> = self
            .installations
            .iter()
            .filter(|i| {
                i.id == installation.id
                    || (!installation.prefix.is_empty() && i.prefix == installation.prefix)
            })
            .map(|i| i.id.as_str())
            .collect();
        self.bindings
            .iter()
            .filter(|b| ids.contains(b.installation_id.as_str()))
            .collect()
    }
}

pub fn can_play(i: &ClientInstallation, b: &ClientGameBinding) -> bool {
    i.id == b.installation_id
        && i.steam_shortcut.is_none()
        && b.launch.as_ref().is_some_and(|launch| {
            Path::new(&i.executable)
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case(&launch.executable))
                && launch.resolve(b.product_id.as_deref()).is_ok()
        })
}

fn words(input: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut escaped = false;
    let mut started = false;
    for c in input.chars() {
        if escaped {
            word.push(c);
            escaped = false;
            started = true;
            continue;
        }
        if c == '\\' && quote != Some('\'') {
            escaped = true;
            started = true;
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else {
                word.push(c);
            }
            started = true;
            continue;
        }
        if c == '\'' || c == '"' {
            quote = Some(c);
            started = true;
        } else if c.is_whitespace() {
            if started {
                out.push(std::mem::take(&mut word));
                started = false;
            }
        } else {
            word.push(c);
            started = true;
        }
    }
    if escaped || quote.is_some() {
        return Err("Unclosed quote or escape in profile".into());
    }
    if started {
        out.push(word);
    }
    Ok(out)
}
#[derive(Debug)]
struct CommandPlan {
    program: String,
    args: Vec<String>,
    env: Vec<(String, String)>,
    cwd: PathBuf,
}
fn command_plan(
    i: &ClientInstallation,
    extra: &[String],
    profile: Option<&EnvironmentProfile>,
) -> Result<CommandPlan, String> {
    command_plan_with_steam(i, extra, profile, || find_steam().map(|(path, _)| path))
}
fn command_plan_with_steam(
    i: &ClientInstallation,
    extra: &[String],
    profile: Option<&EnvironmentProfile>,
    steam_path: impl FnOnce() -> Option<PathBuf>,
) -> Result<CommandPlan, String> {
    i.validate()?;
    if i.steam_shortcut.is_some() {
        return Err("This client must be opened through its Steam shortcut".into());
    }
    let exe = fs::canonicalize(&i.executable)
        .map_err(|e| format!("Cannot access client executable: {e}"))?;
    let prefix = if i.native {
        let metadata =
            fs::metadata(&exe).map_err(|e| format!("Cannot inspect client executable: {e}"))?;
        if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
            return Err("Native client must be an executable file".into());
        }
        None
    } else {
        let prefix =
            fs::canonicalize(&i.prefix).map_err(|e| format!("Cannot access prefix: {e}"))?;
        if !prefix.join("drive_c").is_dir() {
            return Err("Wine prefix has no drive_c".into());
        }
        if !exe.is_file() || !exe.starts_with(&prefix) {
            return Err("Client executable must be a file inside its prefix".into());
        }
        Some(prefix)
    };
    let mut env = Vec::new();
    let mut wrappers = Vec::new();
    let mut arguments = Vec::new();
    if let Some(p) = profile {
        let setup = ProfileStore::setup(p, &i.id)?;
        env = setup.env;
        for wrapper in setup.wrappers {
            let tokens = words(&wrapper)?;
            if tokens.is_empty() {
                return Err("Empty profile wrapper".into());
            }
            wrappers.extend(tokens);
        }
        arguments = words(&setup.args)?;
    }
    env.retain(|(key, _)| {
        ![
            "WINEPREFIX",
            "STEAM_COMPAT_DATA_PATH",
            "STEAM_COMPAT_CLIENT_INSTALL_PATH",
            "WINE",
        ]
        .contains(&key.as_str())
    });
    let (runner, mut args) = if i.native {
        (exe.display().to_string(), Vec::new())
    } else if i.proton {
        let prefix = prefix.as_ref().expect("Windows client has a prefix");
        let proton = Path::new(&i.runner_dir).join("proton");
        if !proton.is_file() {
            return Err(format!("Proton not found: {}", proton.display()));
        }
        if prefix.file_name().and_then(|n| n.to_str()) != Some("pfx") {
            return Err(
                "Proton prefix must be named pfx inside its compatibility data directory".into(),
            );
        }
        let data = prefix.parent().ok_or("Invalid Proton prefix")?;
        let steam = steam_path().ok_or("Proton requires Steam")?;
        env.push(("STEAM_COMPAT_DATA_PATH".into(), data.display().to_string()));
        env.push((
            "STEAM_COMPAT_CLIENT_INSTALL_PATH".into(),
            steam.display().to_string(),
        ));
        (proton.display().to_string(), vec!["run".into()])
    } else {
        let prefix = prefix.as_ref().expect("Windows client has a prefix");
        env.push(("WINEPREFIX".into(), prefix.display().to_string()));
        let runner = if i.runner_dir.is_empty() {
            "wine".into()
        } else {
            ["bin/wine64", "bin/wine"]
                .iter()
                .map(|p| Path::new(&i.runner_dir).join(p))
                .find(|p| p.is_file())
                .ok_or("Wine runner not found")?
                .display()
                .to_string()
        };
        (runner, Vec::new())
    };
    if !i.native {
        args.push(exe.display().to_string());
    }
    args.extend_from_slice(extra);
    args.extend(arguments);
    let (program, args) = if wrappers.is_empty() {
        (runner, args)
    } else {
        let program = wrappers.remove(0);
        wrappers.push(runner);
        wrappers.extend(args);
        (program, wrappers)
    };
    Ok(CommandPlan {
        program,
        args,
        env,
        cwd: exe.parent().ok_or("Invalid executable path")?.to_path_buf(),
    })
}
fn run(plan: CommandPlan) -> Result<(), String> {
    let status = Command::new(&plan.program)
        .args(&plan.args)
        .env_remove("WINEPREFIX")
        .env_remove("WINE")
        .env_remove("STEAM_COMPAT_DATA_PATH")
        .env_remove("STEAM_COMPAT_CLIENT_INSTALL_PATH")
        .envs(plan.env)
        .current_dir(plan.cwd)
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("Cannot start client: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Client exited unsuccessfully: {status}"))
    }
}
pub fn open_client(
    i: &ClientInstallation,
    profile: Option<&EnvironmentProfile>,
) -> Result<(), String> {
    if let Some(id) = &i.steam_shortcut {
        if profile.is_some() {
            return Err("Steam manages this client's environment. Configure its launch options in Steam instead of assigning a native profile.".into());
        }
        let (root, _) = find_steam().ok_or("Steam was not found")?;
        validate_steam_client_at(i, &root)?;
        return crate::apply::launch_game_native("steam", id, true);
    }
    run(command_plan(i, &[], profile)?)
}
pub fn play_game(
    i: &ClientInstallation,
    b: &ClientGameBinding,
    profile: Option<&EnvironmentProfile>,
) -> Result<(), String> {
    if !can_play(i, b) {
        return Err(
            "No verified client launch option for this game; open the client instead".into(),
        );
    }
    let launch = b
        .launch
        .as_ref()
        .ok_or("Review and save a verified client launch recipe first.")?;
    let arguments = launch.resolve(b.product_id.as_deref())?;
    run(command_plan(i, &arguments, profile)?)
}
pub async fn install_client(
    _kind: ClientKind,
    installer_path: String,
    runner_dir: String,
    proton: bool,
    native: bool,
    folder: String,
    profile: Option<&EnvironmentProfile>,
) -> Result<InstallOutcome, String> {
    if native {
        return Err("Install native clients using their official installer or package".into());
    }
    if !Path::new(&installer_path).is_absolute()
        || !Path::new(&folder).is_absolute()
        || (!runner_dir.is_empty() && !Path::new(&runner_dir).is_absolute())
    {
        return Err("Installer, installation folder and runner paths must be absolute".into());
    }
    let target_prefix = if proton {
        Path::new(&folder).join("proton-data/pfx")
    } else {
        Path::new(&folder).join("prefix")
    };
    if target_prefix.exists() {
        return Err(format!(
            "Refusing to install into existing prefix {}",
            target_prefix.display()
        ));
    }
    let env = if let Some(profile) = profile {
        let setup = ProfileStore::setup(profile, "client-installer")?;
        if !setup.wrappers.is_empty() || !setup.args.is_empty() {
            return Err("Installer profiles with wrappers or arguments are not supported".into());
        }
        setup.env
    } else {
        vec![]
    };
    let ext = Path::new(&installer_path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if !ext.eq_ignore_ascii_case("exe") && !ext.eq_ignore_ascii_case("msi") {
        return Err("Choose an EXE or MSI installer".into());
    }
    let outcome = installer::run_installer(InstallRequest {
        installer: installer_path,
        runner_dir,
        proton,
        folder,
        env,
    })
    .await?;
    if outcome.exit_code != Some(0) {
        return Err(format!(
            "Installer exited unsuccessfully: {:?}",
            outcome.exit_code
        ));
    }
    Ok(outcome)
}

const CLIENT_PATHS: &[(ClientKind, &[&str])] = &[
    (
        ClientKind::BattleNet,
        &[
            "Program Files (x86)/Battle.net/Battle.net.exe",
            "Program Files (x86)/Battle.net/Battle.net Launcher.exe",
        ],
    ),
    (
        ClientKind::EaApp,
        &[
            "Program Files/Electronic Arts/EA Desktop/EA Desktop/EALauncher.exe",
            "Program Files/Electronic Arts/EA Desktop/EA Desktop/EADesktop.exe",
        ],
    ),
    (
        ClientKind::UbisoftConnect,
        &[
            "Program Files (x86)/Ubisoft/Ubisoft Game Launcher/UbisoftConnect.exe",
            "Program Files (x86)/Ubisoft/Ubisoft Game Launcher/UbisoftGameLauncher.exe",
        ],
    ),
    (
        ClientKind::EpicGames,
        &[
            "Program Files (x86)/Epic Games/Launcher/Portal/Binaries/Win32/EpicGamesLauncher.exe",
            "Program Files (x86)/Epic Games/Launcher/Portal/Binaries/Win64/EpicGamesLauncher.exe",
        ],
    ),
    (
        ClientKind::Origin,
        &["Program Files (x86)/Origin/Origin.exe"],
    ),
    (
        ClientKind::GogGalaxy,
        &["Program Files (x86)/GOG Galaxy/GalaxyClient.exe"],
    ),
];
fn discover_prefix(prefix: &Path, runner: &str, found: &mut Vec<ClientInstallation>) {
    let Ok(prefix) = fs::canonicalize(prefix) else {
        return;
    };
    for (kind, paths) in CLIENT_PATHS {
        if let Some(exe) = paths
            .iter()
            .map(|p| prefix.join("drive_c").join(p))
            .find(|p| p.is_file() && fs::canonicalize(p).is_ok_and(|p| p.starts_with(&prefix)))
        {
            if found
                .iter()
                .any(|i| i.kind == *kind && i.prefix == prefix.to_string_lossy())
            {
                continue;
            }
            // Stable FNV-1a ID for this client/prefix; no installation files are modified.
            let mut hash = 0xcbf29ce484222325u64;
            for b in format!("{}:{}", kind.code(), prefix.display()).bytes() {
                hash = (hash ^ u64::from(b)).wrapping_mul(0x100000001b3);
            }
            found.push(ClientInstallation {
                id: format!("discovered-{hash:016x}"),
                kind: *kind,
                name: kind.label().into(),
                prefix: prefix.display().to_string(),
                executable: exe.display().to_string(),
                runner_dir: runner.into(),
                proton: false,
                profile_id: None,
                client_code: None,
                native: false,
                steam_shortcut: None,
            });
        }
    }
}
fn read_small_yaml(path: &Path) -> Option<serde_yaml::Value> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 1024 * 1024 {
        return None;
    }
    serde_yaml::from_slice(&fs::read(path).ok()?).ok()
}
fn directory_entries(path: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = match fs::read_dir(path) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(format!("Cannot read {}: {e}", path.display())),
    };
    let mut result = Vec::new();
    for entry in entries.take(4097) {
        let entry = entry.map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        result.push(entry.path());
    }
    if result.len() > 4096 {
        return Err(format!("Too many entries in {}", path.display()));
    }
    result.sort();
    Ok(result)
}
fn discover_at(
    lutris_config: &Path,
    lutris_data: &Path,
    bottles_data: &Path,
    found: &mut Vec<ClientInstallation>,
) -> Result<(), String> {
    for path in directory_entries(&lutris_config.join("games"))? {
        if path.extension().and_then(|s| s.to_str()) != Some("yml") {
            continue;
        }
        let Some(config) = read_small_yaml(&path) else {
            continue;
        };
        let Some(prefix) = config["game"]["prefix"].as_str() else {
            continue;
        };
        if !Path::new(prefix).is_absolute() {
            continue;
        }
        let version = config["wine"]["version"].as_str().unwrap_or("system");
        let runner = if version == "system" || version.is_empty() {
            String::new()
        } else {
            if version.contains('/') || version == "." || version == ".." {
                continue;
            }
            let path = lutris_data.join("runners/wine").join(version);
            if !path.join("bin/wine").is_file() && !path.join("bin/wine64").is_file() {
                continue;
            }
            path.display().to_string()
        };
        discover_prefix(Path::new(prefix), &runner, found);
    }
    for path in directory_entries(&bottles_data.join("bottles"))? {
        let Some(config) = read_small_yaml(&path.join("bottle.yml")) else {
            continue;
        };
        let Some(version) = config["Runner"].as_str() else {
            continue;
        };
        if version.contains('/') || version == "." || version == ".." {
            continue;
        }
        let runner = bottles_data.join("runners").join(version);
        if !runner.join("bin/wine").is_file() && !runner.join("bin/wine64").is_file() {
            continue;
        }
        discover_prefix(&path, &runner.display().to_string(), found);
    }
    Ok(())
}
pub fn discover() -> Result<Vec<ClientInstallation>, String> {
    let mut found = Vec::new();
    discover_at(
        &config_home().join("lutris"),
        &data_home().join("lutris"),
        &data_home().join("bottles"),
        &mut found,
    )?;
    let lutris = flatpak("net.lutris.Lutris");
    let bottles = flatpak("com.usebottles.bottles");
    discover_at(
        &lutris.join("config/lutris"),
        &lutris.join("data/lutris"),
        &bottles.join("data/bottles"),
        &mut found,
    )?;
    if let Some((root, _)) = find_steam() {
        discover_steam_at(&root, &mut found)?;
    }
    Ok(found)
}

fn discover_steam_at(root: &Path, found: &mut Vec<ClientInstallation>) -> Result<(), String> {
    let libraries = crate::launchers::steam_libraries(root)?;
    for shortcut in crate::launchers::steam_shortcuts_at(root)? {
        if shortcut.appid & 0x8000_0000 == 0 {
            continue;
        }
        let Some(executable) = shortcut.executable else {
            continue;
        };
        let executable = executable
            .strip_prefix('"')
            .and_then(|path| path.strip_suffix('"'))
            .unwrap_or(&executable);
        let path = Path::new(executable);
        let Some((kind, _)) = CLIENT_PATHS.iter().find(|(_, paths)| {
            paths.iter().any(|known| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        known
                            .rsplit('/')
                            .next()
                            .is_some_and(|known| name.eq_ignore_ascii_case(known))
                    })
            })
        }) else {
            continue;
        };
        if !path.is_absolute() || !path.is_file() {
            continue;
        }
        let executable = fs::canonicalize(path)
            .map_err(|error| format!("Cannot resolve Steam client executable: {error}"))?;
        let mut prefixes = Vec::new();
        for library in &libraries {
            let prefix = library.join(format!("compatdata/{}/pfx", shortcut.appid));
            if prefix.join("drive_c").is_dir() {
                let prefix = fs::canonicalize(&prefix)
                    .map_err(|error| format!("Cannot resolve Steam client prefix: {error}"))?;
                if !prefixes.contains(&prefix) {
                    prefixes.push(prefix);
                }
            }
        }
        if prefixes.len() > 1 {
            return Err(format!(
                "Steam shortcut {} has multiple prefixes; register it manually.",
                shortcut.appid
            ));
        }
        let Some(prefix) = prefixes.pop() else {
            continue;
        };
        let id = shortcut.appid.to_string();
        if let Some(known) = found
            .iter()
            .find(|installation| installation.steam_shortcut.as_deref() == Some(&id))
        {
            if Path::new(&known.executable) != executable {
                return Err(format!(
                    "Steam shortcut {id} has conflicting executables across user accounts."
                ));
            }
            continue;
        }
        found.push(ClientInstallation {
            id: format!("steam-client-{id}"),
            kind: *kind,
            name: format!("{} (Steam Non-Steam)", kind.label()),
            prefix: prefix.display().to_string(),
            executable: executable.display().to_string(),
            runner_dir: String::new(),
            proton: true,
            profile_id: None,
            client_code: None,
            native: false,
            steam_shortcut: Some(id),
        });
    }
    Ok(())
}

fn validate_steam_client_at(installation: &ClientInstallation, root: &Path) -> Result<(), String> {
    installation.validate()?;
    let mut detected = Vec::new();
    discover_steam_at(root, &mut detected)?;
    let matched = detected.iter().any(|current| {
        current.steam_shortcut == installation.steam_shortcut
            && current.kind == installation.kind
            && Path::new(&current.executable) == Path::new(&installation.executable)
            && Path::new(&current.prefix) == Path::new(&installation.prefix)
    });
    if matched {
        Ok(())
    } else {
        Err("The Steam client shortcut was removed or its executable/prefix changed. Import detected clients again and review the registration.".into())
    }
}

#[cfg(test)]
#[path = "../tests/unit/game_clients.rs"]
mod tests;

/// An installed item described by Epic's local manifest; this does not assert account ownership.
#[derive(Clone, Debug)]
pub struct DetectedClientGame {
    pub title: String,
    pub catalog_item_id: Option<String>,
    /// Canonical installed game directory, not an executable.
    pub install_path: String,
}

/// Reads Epic `.item` files only; other clients have no supported metadata reader yet.
/// See https://github.com/derrod/legendary/blob/master/legendary/models/egl.py
pub fn discover_games(
    installation: &ClientInstallation,
) -> Result<Vec<DetectedClientGame>, String> {
    if installation.kind != ClientKind::EpicGames {
        return Ok(Vec::new());
    }
    let prefix = fs::canonicalize(&installation.prefix)
        .map_err(|e| format!("Cannot access client prefix: {e}"))?;
    let drive = fs::canonicalize(prefix.join("drive_c"))
        .map_err(|e| format!("Cannot access client C: drive: {e}"))?;
    if !drive.starts_with(&prefix) {
        return Err("Client C: drive is outside its prefix".into());
    }
    let manifests = drive.join("ProgramData/Epic/EpicGamesLauncher/Data/Manifests");
    match fs::symlink_metadata(&manifests) {
        Ok(_) => {
            if !fs::canonicalize(&manifests)
                .map_err(|e| format!("Cannot access {}: {e}", manifests.display()))?
                .starts_with(&prefix)
            {
                return Err("Client manifests are outside its prefix".into());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Cannot access {}: {e}", manifests.display())),
    }
    let mut found = Vec::new();
    for path in directory_entries(&manifests)? {
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("item"))
        {
            continue;
        }
        let error = |message: &str| format!("Invalid Epic manifest {}: {message}", path.display());
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)
            .map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
        let meta = file
            .metadata()
            .map_err(|e| format!("Cannot inspect {}: {e}", path.display()))?;
        if !meta.is_file() {
            return Err(error("expected a regular file"));
        }
        if meta.len() > 1024 * 1024 {
            return Err(error("file exceeds the 1 MiB limit"));
        }
        let mut data = Vec::new();
        file.take(1024 * 1024 + 1)
            .read_to_end(&mut data)
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        if data.len() > 1024 * 1024 {
            return Err(error("file exceeds the 1 MiB limit"));
        }
        let value: serde_json::Value = serde_json::from_slice(&data)
            .map_err(|e| format!("Invalid Epic manifest {}: {e}", path.display()))?;
        let object = value
            .as_object()
            .ok_or_else(|| error("expected a JSON object"))?;
        let incomplete = match object.get("bIsIncompleteInstall") {
            None => false,
            Some(value) => value
                .as_bool()
                .ok_or_else(|| error("bIsIncompleteInstall must be boolean"))?,
        };
        if incomplete {
            continue;
        }
        let title = value["DisplayName"]
            .as_str()
            .filter(|s| !s.trim().is_empty() && s.len() <= 512 && !s.contains('\0'))
            .ok_or_else(|| error("missing or invalid DisplayName"))?;
        let location = value["InstallLocation"]
            .as_str()
            .ok_or_else(|| error("missing or invalid InstallLocation"))?;
        let location = location.replace('\\', "/");
        let location = location
            .strip_prefix("C:/")
            .or_else(|| location.strip_prefix("c:/"))
            .ok_or_else(|| error("InstallLocation is not on this prefix's C: drive"))?;
        let relative =
            safe_relative(location).ok_or_else(|| error("invalid InstallLocation path"))?;
        let install_path = fs::canonicalize(drive.join(relative))
            .map_err(|e| error(&format!("cannot access installed directory: {e}")))?;
        if !install_path.is_dir() || !install_path.starts_with(&drive) {
            return Err(error(
                "installed directory is outside this prefix's C: drive",
            ));
        }
        let executable = value["LaunchExecutable"]
            .as_str()
            .ok_or_else(|| error("missing or invalid LaunchExecutable"))?;
        let executable = executable.replace('\\', "/");
        let relative =
            safe_relative(&executable).ok_or_else(|| error("invalid LaunchExecutable path"))?;
        let exe = fs::canonicalize(install_path.join(relative))
            .map_err(|e| error(&format!("cannot access installed executable: {e}")))?;
        if !exe.is_file() || !exe.starts_with(&install_path) {
            return Err(error("installed executable is outside the game directory"));
        }
        let catalog_item_id = match object.get("CatalogItemId") {
            None | Some(serde_json::Value::Null) => None,
            Some(serde_json::Value::String(id)) if id.is_empty() => None,
            Some(serde_json::Value::String(id))
                if id.len() <= 256
                    && id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') =>
            {
                Some(id.clone())
            }
            Some(_) => return Err(error("invalid CatalogItemId")),
        };
        found.push(DetectedClientGame {
            title: title.into(),
            catalog_item_id,
            install_path: install_path.display().to_string(),
        });
    }
    found.sort_by(|a, b| {
        a.title
            .cmp(&b.title)
            .then(a.install_path.cmp(&b.install_path))
    });
    found.dedup_by(|a, b| a.title == b.title && a.install_path == b.install_path);
    Ok(found)
}
fn safe_relative(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    Some(path.to_path_buf())
}

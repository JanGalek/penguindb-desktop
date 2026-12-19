use super::{components, Color32, RichText, MUTED};
use eframe::egui;
use flate2::read::GzDecoder;
use semver::Version;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

const INSTALL_URL: &str = "https://github.com/Penguin-DB/prefixnest/blob/main/docs/installation.md";
const RELEASE_API: &str = "https://api.github.com/repos/Penguin-DB/prefixnest/releases/latest";
const MAX_STDOUT_BYTES: usize = 4 * 1024 * 1024;
const MAX_STDERR_BYTES: usize = 64 * 1024;
const MAX_RELEASE_METADATA_BYTES: u64 = 8 * 1024 * 1024;
const MAX_ARCHIVE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_BINARY_BYTES: u64 = 128 * 1024 * 1024;
const MAX_UNPACKED_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Clone, Deserialize)]
struct Source {
    kind: String,
    path: Option<PathBuf>,
    url: Option<String>,
}

#[derive(Clone, Deserialize)]
struct Base {
    name: String,
    kind: String,
    source: String,
    runner: PathBuf,
}

#[derive(Clone, Deserialize)]
struct Prefix {
    name: String,
    base: String,
    kind: String,
    path: PathBuf,
}

#[derive(Clone, Deserialize)]
struct App {
    name: String,
    prefix: String,
    exe: PathBuf,
}

#[derive(Clone)]
struct Snapshot {
    version: String,
    managed_install: bool,
    sources: Result<BTreeMap<String, Source>, String>,
    bases: Result<Vec<Base>, String>,
    prefixes: Result<Vec<Prefix>, String>,
    apps: Result<Vec<App>, String>,
}

#[derive(Clone)]
struct DetectedRunner {
    name: String,
    kind: &'static str,
    executable: PathBuf,
}

#[derive(Clone, Default)]
struct Detections {
    steam_path: Option<PathBuf>,
    runners: Vec<DetectedRunner>,
    warnings: Vec<String>,
}

#[derive(Clone, Debug)]
struct ReleaseInfo {
    tag: String,
    version: Version,
    asset_url: String,
    asset_size: u64,
    sha256: String,
}

enum Task {
    Snapshot(Result<Snapshot, String>),
    Detected(Result<Detections, String>),
    Operation(String, Result<Value, String>),
    ReleaseChecked(Result<ReleaseInfo, String>),
    ReleaseInstalled(Result<String, String>),
}

pub(super) struct State {
    tx: Sender<Task>,
    rx: Receiver<Task>,
    snapshot: Option<Result<Snapshot, String>>,
    loading: bool,
    refresh_after_load: bool,
    detection_started: bool,
    detecting: bool,
    autofill_detection: bool,
    detections: Option<Result<Detections, String>>,
    selected_detection: Option<usize>,
    busy: bool,
    checking_release: bool,
    installing_release: bool,
    release_info: Option<Result<ReleaseInfo, String>>,
    notice: Option<(String, bool)>,
    source_name: String,
    source_kind: usize,
    source_path: String,
    steam_path: String,
    base_name: String,
    base_source: String,
    prefix_name: String,
    prefix_base: String,
    installer_path: String,
    candidate_prefix: String,
    candidates: Vec<String>,
    selected_candidate: String,
    register_prefix: String,
    register_exe: String,
    app_name: String,
    confirm_remove: Option<(String, bool)>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            snapshot: None,
            loading: false,
            refresh_after_load: false,
            detection_started: false,
            detecting: false,
            autofill_detection: false,
            detections: None,
            selected_detection: None,
            busy: false,
            checking_release: false,
            installing_release: false,
            release_info: None,
            notice: None,
            source_name: "system-wine".into(),
            source_kind: 0,
            source_path: String::new(),
            steam_path: String::new(),
            base_name: "gaming-base".into(),
            base_source: String::new(),
            prefix_name: "my-game".into(),
            prefix_base: String::new(),
            installer_path: String::new(),
            candidate_prefix: String::new(),
            candidates: Vec::new(),
            selected_candidate: String::new(),
            register_prefix: String::new(),
            register_exe: String::new(),
            app_name: String::new(),
            confirm_remove: None,
        }
    }
}

impl State {
    pub(super) fn invalidate_snapshot(&mut self) {
        if self.loading {
            self.refresh_after_load = true;
        } else {
            self.snapshot = None;
        }
    }

    fn refresh(&mut self, context: &egui::Context) {
        if self.loading || self.busy {
            return;
        }
        self.loading = true;
        let tx = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = load_snapshot();
            let _ = tx.send(Task::Snapshot(result));
            context.request_repaint();
        });
    }

    fn detect_sources(&mut self, context: &egui::Context) {
        if self.detecting {
            return;
        }
        self.autofill_detection = !self.detection_started;
        self.detection_started = true;
        self.detecting = true;
        self.detections = None;
        self.selected_detection = None;
        let tx = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = detect_installed_sources();
            let _ = tx.send(Task::Detected(result));
            context.request_repaint();
        });
    }

    fn select_detected_runner(&mut self, index: usize) {
        let detected = self
            .detections
            .as_ref()
            .and_then(|result| result.as_ref().ok())
            .and_then(|detections| detections.runners.get(index))
            .cloned();
        let Some(detected) = detected else {
            return;
        };
        self.source_name = suggested_source_name(&detected);
        self.source_kind = if detected.kind == "proton" { 1 } else { 0 };
        self.source_path = detected.executable.display().to_string();
        self.selected_detection = Some(index);
    }

    fn execute(&mut self, label: &'static str, args: Vec<OsString>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.notice = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = run_json(args);
            let _ = tx.send(Task::Operation(label.to_owned(), result));
        });
    }

    fn check_latest_release(&mut self) {
        if self.checking_release || self.installing_release {
            return;
        }
        self.checking_release = true;
        self.release_info = None;
        self.notice = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = latest_release();
            let _ = tx.send(Task::ReleaseChecked(result));
        });
    }

    fn install_latest_release(&mut self) {
        if self.installing_release {
            return;
        }
        let Some(Ok(release)) = self.release_info.clone() else {
            return;
        };
        self.installing_release = true;
        self.notice = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = install_release(&release).map(|()| release.version.to_string());
            let _ = tx.send(Task::ReleaseInstalled(result));
        });
    }

    fn install_app(&mut self, prefix: String, installer: String) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.notice = None;
        self.candidates.clear();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = run_json(vec![
                "app".into(),
                "install".into(),
                prefix.clone().into(),
                installer.into(),
            ])
            .and_then(|value| {
                serde_json::from_value::<InstallResult>(value)
                    .map_err(|error| format!("Invalid PrefixNest installer response: {error}"))
            });
            let result = result.map(|response| (prefix, response.candidates));
            let result = result.map(|(prefix, candidates)| {
                serde_json::json!({ "prefix": prefix, "candidates": candidates })
            });
            let _ = tx.send(Task::Operation("Installer".into(), result));
        });
    }

    fn poll(&mut self, context: &egui::Context) {
        while let Ok(task) = self.rx.try_recv() {
            match task {
                Task::Snapshot(result) => {
                    self.loading = false;
                    if let Ok(snapshot) = &result {
                        if let Ok(sources) = &snapshot.sources {
                            if self.base_source.is_empty() {
                                self.base_source =
                                    sources.keys().next().cloned().unwrap_or_default();
                            }
                        }
                        if let Ok(bases) = &snapshot.bases {
                            if self.prefix_base.is_empty() {
                                self.prefix_base = bases
                                    .first()
                                    .map(|base| base.name.clone())
                                    .unwrap_or_default();
                            }
                        }
                        if let Ok(prefixes) = &snapshot.prefixes {
                            if self.register_prefix.is_empty() {
                                self.register_prefix = prefixes
                                    .first()
                                    .map(|prefix| prefix.name.clone())
                                    .unwrap_or_default();
                            }
                        }
                    }
                    if self.refresh_after_load {
                        self.refresh_after_load = false;
                        self.snapshot = None;
                    } else {
                        self.snapshot = Some(result);
                    }
                }
                Task::Detected(result) => {
                    self.detecting = false;
                    if self.autofill_detection {
                        if let Ok(detections) = &result {
                            if let Some(path) = &detections.steam_path {
                                self.steam_path = path.display().to_string();
                            }
                        }
                    }
                    self.detections = Some(result);
                    if self.selected_detection.is_none() {
                        let first = self
                            .detections
                            .as_ref()
                            .and_then(|result| result.as_ref().ok())
                            .and_then(|detections| (!detections.runners.is_empty()).then_some(0));
                        if let Some(index) = first {
                            if self.autofill_detection {
                                self.select_detected_runner(index);
                            } else {
                                self.selected_detection = Some(index);
                            }
                        }
                    }
                }
                Task::Operation(label, result) => {
                    self.busy = false;
                    match result {
                        Ok(value) if label == "Installer" => {
                            if let Some(candidates) =
                                value.get("candidates").and_then(Value::as_array)
                            {
                                self.candidates = candidates
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect();
                                self.selected_candidate =
                                    self.candidates.first().cloned().unwrap_or_default();
                                self.register_prefix = value
                                    .get("prefix")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_owned();
                                self.register_exe = self.selected_candidate.clone();
                                self.candidate_prefix = value
                                    .get("prefix")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_owned();
                                self.notice = Some((
                                    format!(
                                        "Installer completed. Found {} executable(s).",
                                        self.candidates.len()
                                    ),
                                    true,
                                ));
                                self.refresh(context);
                            } else {
                                self.notice =
                                    Some(("PrefixNest returned no executable list.".into(), false));
                            }
                        }
                        Ok(_) => {
                            self.notice = Some((format!("{label} completed."), true));
                            self.refresh(context);
                        }
                        Err(error) => self.notice = Some((format!("{label}: {error}"), false)),
                    }
                }
                Task::ReleaseChecked(result) => {
                    self.checking_release = false;
                    self.release_info = Some(result);
                }
                Task::ReleaseInstalled(result) => {
                    self.installing_release = false;
                    match result {
                        Ok(version) => {
                            self.notice = Some((
                                format!("PrefixNest {version} installed for PenguinDB Desktop."),
                                true,
                            ));
                            self.release_info = None;
                            self.snapshot = None;
                            self.refresh(context);
                        }
                        Err(error) => self.notice = Some((error, false)),
                    }
                }
            }
        }
        if self.snapshot.is_none() && !self.loading {
            self.refresh(context);
        }
        if self.loading
            || self.detecting
            || self.busy
            || self.checking_release
            || self.installing_release
        {
            context.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

#[derive(Deserialize)]
struct InstallResult {
    candidates: Vec<String>,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

fn latest_release() -> Result<ReleaseInfo, String> {
    let response = github_client(Duration::from_secs(60))?
        .get(RELEASE_API)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .map_err(|error| {
            format!(
                "Could not check PrefixNest releases: {}",
                error.without_url()
            )
        })?
        .error_for_status()
        .map_err(|error| {
            format!(
                "Could not check PrefixNest releases: {}",
                error.without_url()
            )
        })?;
    let mut bytes = Vec::new();
    response
        .take(MAX_RELEASE_METADATA_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read PrefixNest release details: {error}"))?;
    if bytes.len() as u64 > MAX_RELEASE_METADATA_BYTES {
        return Err("PrefixNest release details exceed the size limit.".into());
    }
    let release: GitHubRelease = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Could not parse PrefixNest release details: {error}"))?;
    release_info(release)
}

fn release_info(release: GitHubRelease) -> Result<ReleaseInfo, String> {
    if release.draft || release.prerelease {
        return Err("GitHub returned a draft or prerelease instead of a stable release.".into());
    }
    let version = release
        .tag_name
        .strip_prefix('v')
        .ok_or("PrefixNest release tag must start with v")?;
    let version = Version::parse(version)
        .map_err(|error| format!("Invalid PrefixNest release version: {error}"))?;
    if !version.pre.is_empty()
        || !version.build.is_empty()
        || release.tag_name != format!("v{version}")
    {
        return Err("PrefixNest release tag is not a canonical stable version.".into());
    }
    let target = release_target()?;
    let asset_name = format!("prefixnest-{}-{target}.tar.gz", release.tag_name);
    let mut matches = release
        .assets
        .iter()
        .filter(|asset| asset.name == asset_name);
    let asset = matches
        .next()
        .ok_or("PrefixNest release has no archive for this platform.")?;
    if matches.next().is_some() {
        return Err("PrefixNest release contains duplicate platform archives.".into());
    }
    let asset_url = format!(
        "https://github.com/Penguin-DB/prefixnest/releases/download/{}/{asset_name}",
        release.tag_name
    );
    if asset.browser_download_url != asset_url {
        return Err("PrefixNest release archive URL is unexpected.".into());
    }
    if asset.size == 0 || asset.size > MAX_ARCHIVE_BYTES {
        return Err("PrefixNest release archive size is invalid or too large.".into());
    }
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .filter(|digest| digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or("PrefixNest release archive has no valid SHA-256 digest.")?
        .to_ascii_lowercase();
    Ok(ReleaseInfo {
        tag: release.tag_name,
        version,
        asset_url,
        asset_size: asset.size,
        sha256,
    })
}

fn release_target() -> Result<&'static str, String> {
    if !cfg!(target_env = "gnu") {
        return Err("PrefixNest binaries are available only for glibc Linux.".into());
    }
    match std::env::consts::ARCH {
        "x86_64" => Ok("x86_64-unknown-linux-gnu"),
        "aarch64" => Ok("aarch64-unknown-linux-gnu"),
        _ => Err("No PrefixNest binary release is available for this architecture.".into()),
    }
}

fn github_client(timeout: Duration) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("PenguinDB-Desktop/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 10 || attempt.url().scheme() != "https" {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|error| format!("Could not prepare GitHub connection: {error}"))
}

fn download_release(release: &ReleaseInfo) -> Result<Vec<u8>, String> {
    let response = github_client(Duration::from_secs(300))?
        .get(&release.asset_url)
        .send()
        .map_err(|error| format!("Could not download PrefixNest: {}", error.without_url()))?
        .error_for_status()
        .map_err(|error| format!("Could not download PrefixNest: {}", error.without_url()))?;
    let mut archive = Vec::with_capacity(release.asset_size as usize);
    response
        .take(MAX_ARCHIVE_BYTES + 1)
        .read_to_end(&mut archive)
        .map_err(|error| format!("Could not read PrefixNest download: {error}"))?;
    if archive.len() as u64 != release.asset_size {
        return Err("Downloaded PrefixNest archive size does not match GitHub metadata.".into());
    }
    let digest = format!("{:x}", Sha256::digest(&archive));
    if digest != release.sha256 {
        return Err("Downloaded PrefixNest archive failed its SHA-256 check.".into());
    }
    Ok(archive)
}

fn extract_release_binary(
    archive_bytes: Vec<u8>,
    release: &ReleaseInfo,
) -> Result<Vec<u8>, String> {
    let target = release_target()?;
    let expected_path = PathBuf::from(format!(
        "prefixnest-{}-{target}/bin/prefixnest",
        release.tag
    ));
    let decoder = GzDecoder::new(Cursor::new(archive_bytes));
    let limited_decoder = decoder.take(MAX_UNPACKED_ARCHIVE_BYTES + 1);
    let mut archive = tar::Archive::new(limited_decoder);
    let mut binary = None;
    let mut total_size = 0u64;
    let mut entries = 0u64;
    for entry in archive
        .entries()
        .map_err(|error| format!("Could not read PrefixNest archive: {error}"))?
    {
        let entry =
            entry.map_err(|error| format!("Invalid entry in PrefixNest archive: {error}"))?;
        entries += 1;
        total_size = total_size
            .checked_add(entry.size())
            .ok_or("PrefixNest archive size overflow.")?;
        if entries > 10_000 || total_size > MAX_UNPACKED_ARCHIVE_BYTES {
            return Err("PrefixNest archive exceeds extraction limits.".into());
        }
        let archive_entry_path = entry
            .path()
            .map_err(|error| format!("Invalid path in PrefixNest archive: {error}"))?;
        if archive_entry_path.as_ref() != expected_path.as_path() {
            continue;
        }
        let entry_size = entry.size();
        if binary.is_some()
            || !entry.header().entry_type().is_file()
            || entry_size == 0
            || entry_size > MAX_BINARY_BYTES
        {
            return Err("PrefixNest archive has an invalid or duplicate executable.".into());
        }
        let mut bytes = Vec::with_capacity(entry_size as usize);
        entry
            .take(MAX_BINARY_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("Could not extract PrefixNest executable: {error}"))?;
        if bytes.len() as u64 != entry_size {
            return Err("PrefixNest executable size does not match its archive entry.".into());
        }
        binary = Some(bytes);
    }
    let mut remaining = archive.into_inner();
    std::io::copy(&mut remaining, &mut std::io::sink())
        .map_err(|error| format!("Could not validate PrefixNest archive: {error}"))?;
    if remaining.limit() == 0 {
        return Err("PrefixNest archive exceeds the decompression limit.".into());
    }
    binary.ok_or_else(|| "PrefixNest archive is missing its expected executable.".into())
}

fn install_release(release: &ReleaseInfo) -> Result<(), String> {
    if let Some((path, true)) = find_binary()? {
        if path == managed_binary_path()? {
            let current = installed_version(&path)?;
            if release.version <= current {
                return Err(format!(
                    "Managed PrefixNest {current} is already up to date."
                ));
            }
        }
    }
    let archive = download_release(release)?;
    let binary = extract_release_binary(archive, release)?;
    let destination = managed_binary_path()?;
    let parent = destination
        .parent()
        .ok_or("Managed PrefixNest path has no parent directory.")?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    match fs::symlink_metadata(&destination) {
        Ok(metadata) if !metadata.file_type().is_file() => {
            return Err(format!(
                "Refusing to replace non-regular managed executable {}.",
                destination.display()
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "Could not inspect managed executable {}: {error}",
                destination.display()
            ));
        }
    }
    let mut temporary = tempfile::NamedTempFile::new_in(parent)
        .map_err(|error| format!("Could not prepare PrefixNest installation: {error}"))?;
    temporary
        .write_all(&binary)
        .map_err(|error| format!("Could not write PrefixNest executable: {error}"))?;
    temporary
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o755))
        .map_err(|error| format!("Could not make PrefixNest executable: {error}"))?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| format!("Could not sync PrefixNest executable: {error}"))?;
    let temporary = temporary.into_temp_path();
    verify_executable(&temporary, &release.version)?;
    temporary
        .persist(&destination)
        .map_err(|error| format!("Could not install PrefixNest: {}", error.error))?;
    Ok(())
}

fn verify_executable(path: &Path, version: &Version) -> Result<(), String> {
    let check = Command::new(path)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Could not verify downloaded PrefixNest: {error}"))?;
    if !check.status.success()
        || String::from_utf8_lossy(&check.stdout).trim() != format!("prefixnest {version}")
    {
        return Err("PrefixNest executable reported an unexpected version.".into());
    }
    Ok(())
}

fn installed_version(binary: &Path) -> Result<Version, String> {
    let output = Command::new(binary)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Could not check managed PrefixNest: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "Managed PrefixNest version check failed: {}",
            output.status
        ));
    }
    parse_installed_version(&String::from_utf8_lossy(&output.stdout))
}

fn parse_installed_version(output: &str) -> Result<Version, String> {
    let version = output
        .trim()
        .strip_prefix("prefixnest ")
        .ok_or("PrefixNest returned an invalid version string.")?;
    Version::parse(version).map_err(|error| format!("Invalid PrefixNest version: {error}"))
}

fn managed_binary_path() -> Result<PathBuf, String> {
    let data_home = match std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        Some(path) => {
            let path = PathBuf::from(path);
            if !path.is_absolute() {
                return Err("XDG_DATA_HOME must be absolute to install PrefixNest.".into());
            }
            path
        }
        None => {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or_else(|| "HOME is not set; PrefixNest cannot be installed.".to_owned())?;
            if !home.is_absolute() {
                return Err("HOME must be absolute to install PrefixNest.".into());
            }
            home.join(".local/share")
        }
    };
    Ok(data_home.join("penguindb-desktop/prefixnest/bin/prefixnest"))
}

pub(super) fn find_binary() -> Result<Option<(PathBuf, bool)>, String> {
    let managed = managed_binary_path()?;
    match fs::symlink_metadata(&managed) {
        Ok(metadata) if !metadata.file_type().is_file() => {
            return Err(format!(
                "Managed PrefixNest path {} is not a regular file.",
                managed.display()
            ));
        }
        Ok(metadata) if metadata.permissions().mode() & 0o111 == 0 => {
            return Err(format!(
                "Managed PrefixNest executable {} is not executable.",
                managed.display()
            ));
        }
        Ok(_) => return Ok(Some((managed, true))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "Could not inspect managed PrefixNest path {}: {error}",
                managed.display()
            ));
        }
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    for directory in std::env::split_paths(&path) {
        let candidate = directory.join("prefixnest");
        if is_executable(&candidate) {
            return Ok(Some((candidate, false)));
        }
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set; PrefixNest cannot be located.".to_owned())?;
    for candidate in [
        home.join(".local/bin/prefixnest"),
        home.join(".cargo/bin/prefixnest"),
    ] {
        if is_executable(&candidate) {
            return Ok(Some((candidate, false)));
        }
    }
    Ok(None)
}

fn is_executable(path: &Path) -> bool {
    fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

fn detect_installed_sources() -> Result<Detections, String> {
    let mut detections = Detections::default();
    let mut seen = HashSet::new();

    if let Some(wine) = executable_in_path(&["wine", "wine64"]) {
        add_detected_runner(&mut detections, &mut seen, "System Wine", "wine", wine);
    }

    if let Some((steam_path, _)) = crate::launchers::find_steam() {
        detections.steam_path = Some(steam_path.clone());
        match crate::launchers::steam_libraries(&steam_path) {
            Ok(libraries) => {
                for library in libraries {
                    scan_runner_directory(
                        &library.join("common"),
                        "proton",
                        &mut detections,
                        &mut seen,
                    );
                }
            }
            Err(error) => {
                detections.warnings.push(format!(
                    "Could not read Steam library folders; checking the primary library only: {error}"
                ));
                scan_runner_directory(
                    &steam_path.join("steamapps/common"),
                    "proton",
                    &mut detections,
                    &mut seen,
                );
            }
        }
        scan_runner_directory(
            &steam_path.join("compatibilitytools.d"),
            "proton",
            &mut detections,
            &mut seen,
        );
    }

    for location in crate::runners::locations() {
        if matches!(location.kind, "wine" | "proton") {
            scan_runner_directory(&location.path, location.kind, &mut detections, &mut seen);
        }
    }
    match crate::runners::shared_locations() {
        Ok(locations) => {
            for location in locations {
                if matches!(location.kind, "wine" | "proton") {
                    scan_runner_directory(
                        &location.path,
                        location.kind,
                        &mut detections,
                        &mut seen,
                    );
                }
            }
        }
        Err(error) => detections
            .warnings
            .push(format!("Could not scan shared runner locations: {error}")),
    }
    Ok(detections)
}

fn executable_in_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .flat_map(|directory| names.iter().map(move |name| directory.join(name)))
        .find(|candidate| is_executable(candidate))
}

fn scan_runner_directory(
    root: &Path,
    kind: &'static str,
    detections: &mut Detections,
    seen: &mut HashSet<PathBuf>,
) {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            detections
                .warnings
                .push(format!("Could not scan {}: {error}", root.display()));
            return;
        }
    };
    let mut directories = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) if entry.path().is_dir() => directories.push(entry.path()),
            Ok(_) => {}
            Err(error) => detections.warnings.push(format!(
                "Could not read an entry in {}: {error}",
                root.display()
            )),
        }
    }
    directories.sort();
    for directory in directories {
        let executable = if kind == "proton" {
            let candidate = directory.join("proton");
            is_executable(&candidate).then_some(candidate)
        } else {
            wine_executable(&directory)
        };
        if let Some(executable) = executable {
            let name = directory
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| directory.display().to_string());
            add_detected_runner(detections, seen, &name, kind, executable);
        }
    }
}

fn wine_executable(directory: &Path) -> Option<PathBuf> {
    [
        "bin/wine64",
        "bin/wine",
        "files/bin/wine64",
        "files/bin/wine",
        "dist/bin/wine64",
        "dist/bin/wine",
    ]
    .into_iter()
    .map(|relative| directory.join(relative))
    .find(|candidate| is_executable(candidate))
}

fn add_detected_runner(
    detections: &mut Detections,
    seen: &mut HashSet<PathBuf>,
    name: &str,
    kind: &'static str,
    executable: PathBuf,
) {
    if seen.insert(executable.clone()) {
        detections.runners.push(DetectedRunner {
            name: name.to_owned(),
            kind,
            executable,
        });
    }
}

fn suggested_source_name(runner: &DetectedRunner) -> String {
    if runner.name == "System Wine" {
        return "system-wine".into();
    }
    let lowercase = runner.name.to_ascii_lowercase();
    let name = lowercase
        .trim_start_matches("proton")
        .trim_start_matches("wine")
        .trim_matches(|character: char| !character.is_ascii_alphanumeric());
    let mut slug = String::new();
    let mut separator = false;
    for character in name.chars().take(48) {
        if character.is_ascii_alphanumeric() {
            if separator && !slug.is_empty() {
                slug.push('-');
            }
            slug.push(character);
            separator = false;
        } else {
            separator = true;
        }
    }
    if slug.is_empty() {
        format!("{}-runner", runner.kind)
    } else {
        format!("{}-{slug}", runner.kind)
    }
}

pub(super) fn run_json(args: Vec<OsString>) -> Result<Value, String> {
    run_json_with_env(args, &[])
}

pub(super) fn run_json_with_env(
    args: Vec<OsString>,
    env: &[(String, String)],
) -> Result<Value, String> {
    let binary = find_binary()?
        .map(|(path, _)| path)
        .ok_or_else(|| "PrefixNest is not installed. Use the install option below.".to_owned())?;
    run_json_binary(&binary, args, env)
}

pub(super) fn run_json_binary(
    binary: &Path,
    args: Vec<OsString>,
    env: &[(String, String)],
) -> Result<Value, String> {
    let mut child = Command::new(binary)
        .args(args)
        .envs(env.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not start PrefixNest: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Could not capture PrefixNest output.".to_owned())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Could not capture PrefixNest errors.".to_owned())?;
    let stdout_reader = thread::spawn(move || read_tail(stdout, MAX_STDOUT_BYTES));
    let stderr_reader = thread::spawn(move || read_tail(stderr, MAX_STDERR_BYTES));
    let status = child
        .wait()
        .map_err(|error| format!("Could not wait for PrefixNest: {error}"))?;
    let stdout = stdout_reader
        .join()
        .map_err(|_| "Could not read PrefixNest output.".to_owned())?
        .map_err(|error| format!("Could not read PrefixNest output: {error}"))?;
    let stderr = stderr_reader
        .join()
        .map_err(|_| "Could not read PrefixNest errors.".to_owned())?
        .map_err(|error| format!("Could not read PrefixNest errors: {error}"))?;
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("PrefixNest exited with {status}.")
        } else {
            stderr
        });
    }
    serde_json::from_slice(&stdout)
        .map_err(|error| format!("Could not read PrefixNest's JSON response: {error}"))
}

#[derive(Clone)]
pub(super) struct InstallSource {
    pub(super) name: String,
    pub(super) kind: String,
}

pub(super) fn install_sources() -> Result<Vec<InstallSource>, String> {
    find_binary()?
        .ok_or_else(|| "PrefixNest is not installed. Open PrefixNest to install it.".to_owned())?;
    let path = config_path()?;
    match path.try_exists() {
        Ok(false) => return Ok(Vec::new()),
        Ok(true) => {}
        Err(error) => return Err(format!("Could not check {}: {error}", path.display())),
    }
    let sources: BTreeMap<String, Source> =
        parse(run_json(vec!["source".into(), "list".into()])?, "sources")?;
    Ok(sources
        .into_iter()
        .filter_map(|(name, source)| {
            matches!(
                source.kind.as_str(),
                "wine" | "proton" | "wine-base" | "proton-base"
            )
            .then_some(InstallSource {
                name,
                kind: source.kind,
            })
        })
        .collect())
}

fn read_tail<R: Read>(mut reader: R, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut tail = VecDeque::with_capacity(limit);
    let mut buffer = [0; 8192];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            return Ok(tail.into_iter().collect());
        }
        for byte in &buffer[..count] {
            if tail.len() == limit {
                tail.pop_front();
            }
            tail.push_back(*byte);
        }
    }
}

fn load_snapshot() -> Result<Snapshot, String> {
    let (binary, managed_install) = find_binary()?
        .ok_or_else(|| "PrefixNest is not installed. Use the install option below.".to_owned())?;
    let version = Command::new(&binary)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Could not check PrefixNest: {error}"))?;
    if !version.status.success() {
        return Err(format!(
            "PrefixNest version check failed: {}",
            version.status
        ));
    }
    let version = String::from_utf8_lossy(&version.stdout).trim().to_owned();
    let config_file = config_path()?;
    let sources = match config_file.try_exists() {
        Ok(false) => Ok(BTreeMap::new()),
        Ok(true) => {
            run_json(vec!["source".into(), "list".into()]).and_then(|value| parse(value, "sources"))
        }
        Err(error) => Err(format!(
            "Could not check PrefixNest configuration {}: {error}",
            config_file.display()
        )),
    };
    Ok(Snapshot {
        version,
        managed_install,
        sources,
        bases: run_json(vec!["base".into(), "list".into()]).and_then(|value| parse(value, "bases")),
        prefixes: run_json(vec!["prefix".into(), "list".into()])
            .and_then(|value| parse(value, "prefixes")),
        apps: run_json(vec!["app".into(), "list".into()])
            .and_then(|value| parse(value, "applications")),
    })
}

fn config_path() -> Result<PathBuf, String> {
    config_path_from(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    )
}

fn config_path_from(
    xdg_config_home: Option<OsString>,
    home: Option<OsString>,
) -> Result<PathBuf, String> {
    if let Some(directory) = xdg_config_home.filter(|value| !value.is_empty()) {
        let directory = PathBuf::from(directory);
        if !directory.is_absolute() {
            return Err("XDG_CONFIG_HOME must be absolute to use PrefixNest.".into());
        }
        return Ok(directory.join("prefixnest/config.json"));
    }
    let home = home
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set; PrefixNest configuration cannot be located.".to_owned())?;
    if !home.is_absolute() {
        return Err("HOME must be absolute to use PrefixNest.".into());
    }
    Ok(home.join(".config/prefixnest/config.json"))
}

fn parse<T: for<'de> Deserialize<'de>>(value: Value, label: &str) -> Result<T, String> {
    serde_json::from_value(value)
        .map_err(|error| format!("Could not read PrefixNest {label}: {error}"))
}

fn arg(value: impl Into<OsString>) -> OsString {
    value.into()
}

pub(super) fn page(state: &mut State, ui: &mut egui::Ui) {
    let context = ui.ctx().clone();
    state.poll(&context);
    if !state.detection_started {
        state.detect_sources(&context);
    }

    ui.add_space(16.0);
    components::page_header(
        ui,
        "PrefixNest",
        "Create isolated Wine and Proton environments from reusable bases.",
        |ui| {
            if ui
                .add_enabled(
                    !state.loading
                        && !state.detecting
                        && !state.busy
                        && !state.checking_release
                        && !state.installing_release,
                    egui::Button::new("Refresh"),
                )
                .clicked()
            {
                state.snapshot = None;
                state.refresh(&context);
                state.detect_sources(&context);
            }
        },
    );

    if state.loading
        || state.detecting
        || state.busy
        || state.checking_release
        || state.installing_release
    {
        components::loading_message(
            ui,
            if state.installing_release {
                "Installing or updating PrefixNest…"
            } else if state.checking_release {
                "Checking the latest PrefixNest release…"
            } else if state.detecting {
                "Detecting Steam and installed runners…"
            } else if state.busy {
                "Running PrefixNest operation…"
            } else {
                "Checking PrefixNest…"
            },
        );
    }
    if let Some((notice, success)) = &state.notice {
        ui.add_space(8.0);
        ui.label(RichText::new(notice).color(if *success {
            Color32::from_rgb(110, 231, 183)
        } else {
            Color32::LIGHT_RED
        }));
    }

    match state.snapshot.clone() {
        Some(Err(error)) if error.contains("not installed") => {
            missing_tool(ui, state);
            version_controls(ui, state, None);
        }
        Some(Err(error)) => {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        None => {}
        Some(Ok(snapshot)) => {
            ui.add_space(8.0);
            ui.label(RichText::new(&snapshot.version).small().color(MUTED));
            version_controls(
                ui,
                state,
                Some((&snapshot.version, snapshot.managed_install)),
            );
            sources_section(state, ui, &snapshot);
            bases_section(state, ui, &snapshot);
            prefixes_section(state, ui, &snapshot);
            apps_section(state, ui, &snapshot);
        }
    }

    if let Some((name, is_prefix)) = state.confirm_remove.clone() {
        let title = if is_prefix {
            "Delete PrefixNest prefix?"
        } else {
            "Remove PrefixNest base?"
        };
        let mut open = true;
        components::dialog(&context, title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(&context, |ui| {
                if is_prefix {
                    ui.label(format!(
                        "This deletes the managed prefix data and its saved games: {name}"
                    ));
                } else {
                    ui.label(format!(
                        "This removes the base. PrefixNest will refuse if a prefix still uses it: {name}"
                    ));
                }
                match components::confirmation_actions(
                    ui,
                    components::destructive_button(if is_prefix {
                        "Delete prefix data"
                    } else {
                        "Remove base"
                    }),
                    !state.busy,
                ) {
                    Some(components::ConfirmationAction::Confirm) => {
                        let args = if is_prefix {
                            vec![
                                arg("prefix"),
                                arg("remove"),
                                arg(name.clone()),
                                arg("--yes"),
                            ]
                        } else {
                            vec![arg("base"), arg("remove"), arg(name.clone()), arg("--yes")]
                        };
                        state.confirm_remove = None;
                        state.execute(
                            if is_prefix {
                                "Prefix removal"
                            } else {
                                "Base removal"
                            },
                            args,
                        );
                    }
                    Some(components::ConfirmationAction::Cancel) => state.confirm_remove = None,
                    None => {}
                }
            });
        if !open {
            state.confirm_remove = None;
        }
    }
}

fn missing_tool(ui: &mut egui::Ui, state: &mut State) {
    components::panel().show(ui, |ui| {
        ui.heading("PrefixNest is not installed");
        ui.label(
            "Install a desktop-managed copy to manage sources, bases, prefixes and applications here.",
        );
        ui.add_space(8.0);
        if ui
            .add(components::primary_button("Open official installation instructions"))
            .clicked()
        {
            state.notice = Some(match crate::system::open_url(INSTALL_URL.to_owned()) {
                Ok(()) => ("Opened the official PrefixNest installation guide.".into(), true),
                Err(error) => (format!("Could not open the installation guide: {error}"), false),
            });
        }
        ui.label(
            RichText::new("Installation downloads only from the official GitHub release and verifies its SHA-256 digest.")
                .small()
                .color(MUTED),
        );
        ui.label(
            RichText::new("The digest detects corruption; it is not a publisher signature.")
                .small()
                .color(MUTED),
        );
    });
}

fn version_controls(ui: &mut egui::Ui, state: &mut State, current: Option<(&str, bool)>) {
    components::panel().show(ui, |ui| {
        if let Some((version, managed)) = current {
            ui.label(RichText::new(if managed {
                "Desktop-managed PrefixNest"
            } else {
                "Detected external PrefixNest"
            })
            .strong());
            if !managed {
                ui.label(
                    RichText::new(
                        "Updating here installs a private desktop copy and leaves the existing installation untouched.",
                    )
                    .small()
                    .color(MUTED),
                );
            }
            ui.label(RichText::new(version).small().color(MUTED));
        }
        if ui
            .add_enabled(
                !state.busy && !state.checking_release && !state.installing_release,
                egui::Button::new(if current.is_some() {
                    "Check for updates"
                } else {
                    "Check latest release"
                }),
            )
            .clicked()
        {
            state.check_latest_release();
        }
        if let Some(result) = &state.release_info {
            match result {
                Err(error) => {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                Ok(release) => {
                    ui.label(format!("Latest stable release: {}", release.version));
                    let installed = current
                        .map(|(value, _)| parse_installed_version(value))
                        .transpose();
                    match installed {
                        Ok(None) => {
                            if ui
                                .add_enabled(
                                    !state.installing_release,
                                    components::primary_button(&format!(
                                        "Install PrefixNest {}",
                                        release.version
                                    )),
                                )
                                .clicked()
                            {
                                state.install_latest_release();
                            }
                        }
                        Err(error) => {
                            ui.colored_label(Color32::LIGHT_RED, error);
                        }
                        Ok(Some(installed)) if release.version > installed => {
                            let label = if current.is_some_and(|(_, managed)| managed) {
                                format!("Update to {}", release.version)
                            } else {
                                format!("Install desktop copy {}", release.version)
                            };
                            if ui
                                .add_enabled(
                                    !state.installing_release,
                                    components::primary_button(&label),
                                )
                                .clicked()
                            {
                                state.install_latest_release();
                            }
                        }
                        Ok(Some(_)) => {
                            ui.label(RichText::new("PrefixNest is up to date.").color(MUTED));
                        }
                    }
                }
            }
        }
    });
}

fn sources_section(state: &mut State, ui: &mut egui::Ui, snapshot: &Snapshot) {
    section_heading(
        ui,
        "Sources",
        "Local Wine/Proton runners registered for base creation.",
    );
    detected_sources_ui(state, ui);
    match &snapshot.sources {
        Ok(sources) if sources.is_empty() => {
            ui.label(RichText::new("No sources configured yet.").color(MUTED));
        }
        Ok(sources) => {
            for (name, source) in sources {
                components::panel().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(name).strong());
                        ui.label(RichText::new(&source.kind).small().color(MUTED));
                        if ui
                            .add_enabled(!state.busy, components::destructive_button("Remove"))
                            .clicked()
                        {
                            state.execute(
                                "Source removal",
                                vec![arg("source"), arg("remove"), arg(name)],
                            );
                        }
                    });
                    ui.label(
                        RichText::new(
                            source
                                .path
                                .as_ref()
                                .map(|path| path.display().to_string())
                                .or_else(|| source.url.clone())
                                .unwrap_or_else(|| "No source location".into()),
                        )
                        .small()
                        .color(MUTED),
                    );
                });
            }
        }
        Err(error) => {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
    }

    ui.collapsing("Add a local runner source", |ui| {
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut state.source_name);
            egui::ComboBox::from_id_salt("prefixnest-source-kind")
                .selected_text(if state.source_kind == 0 {
                    "Wine"
                } else {
                    "Proton"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut state.source_kind, 0, "Wine");
                    ui.selectable_value(&mut state.source_kind, 1, "Proton");
                });
        });
        ui.horizontal(|ui| {
            ui.label("Runner executable");
            ui.text_edit_singleline(&mut state.source_path);
        });
        if state.source_kind == 1 {
            ui.horizontal(|ui| {
                ui.label("Steam directory");
                ui.text_edit_singleline(&mut state.steam_path);
            });
        }
        let mut args = vec![
            arg("source"),
            arg("add"),
            arg(state.source_name.trim()),
            arg("--kind"),
            arg(if state.source_kind == 0 {
                "wine"
            } else {
                "proton"
            }),
            arg("--path"),
            arg(state.source_path.trim()),
        ];
        if state.source_kind == 1 {
            args.push(arg("--steam-path"));
            args.push(arg(state.steam_path.trim()));
        }
        if ui
            .add_enabled(
                !state.busy
                    && !state.source_name.trim().is_empty()
                    && !state.source_path.trim().is_empty()
                    && (state.source_kind == 0 || !state.steam_path.trim().is_empty()),
                components::primary_button("Add source"),
            )
            .clicked()
        {
            state.execute("Source registration", args);
        }
    });
}

fn detected_sources_ui(state: &mut State, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                !state.detecting && !state.busy,
                egui::Button::new("Scan for installed runners"),
            )
            .clicked()
        {
            state.detect_sources(ui.ctx());
        }
        if state.detecting {
            ui.label(RichText::new("Scanning…").color(MUTED));
        }
    });

    match state.detections.clone() {
        Some(Ok(detections)) => {
            if let Some(path) = detections.steam_path {
                ui.label(
                    RichText::new(format!("Steam detected: {}", path.display()))
                        .small()
                        .color(MUTED),
                );
            } else {
                ui.label(
                    RichText::new("Steam was not detected; enter its path manually for Proton.")
                        .small()
                        .color(MUTED),
                );
            }
            if detections.runners.is_empty() {
                ui.label(
                    RichText::new("No installed Wine or Proton runners found.")
                        .small()
                        .color(MUTED),
                );
            } else {
                let selected_text = state
                    .selected_detection
                    .and_then(|index| detections.runners.get(index))
                    .map(|runner| format!("{} · {}", runner.kind, runner.name))
                    .unwrap_or_else(|| "Choose a detected runner".into());
                let mut changed = false;
                egui::ComboBox::from_id_salt("prefixnest-detected-runner")
                    .selected_text(selected_text)
                    .show_ui(ui, |ui| {
                        for (index, runner) in detections.runners.iter().enumerate() {
                            let label = format!(
                                "{} · {} ({})",
                                runner.kind,
                                runner.name,
                                runner.executable.display()
                            );
                            changed |= ui
                                .selectable_value(&mut state.selected_detection, Some(index), label)
                                .changed();
                        }
                    });
                if changed {
                    if let Some(index) = state.selected_detection {
                        state.select_detected_runner(index);
                    }
                }
            }
            for warning in detections.warnings {
                ui.colored_label(Color32::LIGHT_RED, warning);
            }
        }
        Some(Err(error)) => {
            ui.colored_label(
                Color32::LIGHT_RED,
                format!("Runner detection failed: {error}"),
            );
        }
        None => {}
    }
}

fn bases_section(state: &mut State, ui: &mut egui::Ui, snapshot: &Snapshot) {
    section_heading(
        ui,
        "Bases",
        "Reusable starting points cloned into isolated prefixes.",
    );
    match &snapshot.bases {
        Ok(bases) if bases.is_empty() => {
            ui.label(RichText::new("No bases yet. Create one from a source below.").color(MUTED));
        }
        Ok(bases) => {
            for base in bases {
                components::panel().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&base.name).strong());
                            ui.label(
                                RichText::new(format!(
                                    "{} · source {} · {}",
                                    base.kind,
                                    base.source,
                                    base.runner.display()
                                ))
                                .small()
                                .color(MUTED),
                            );
                        });
                        if ui
                            .add_enabled(!state.busy, egui::Button::new("Configure"))
                            .clicked()
                        {
                            state.execute(
                                "Base configuration",
                                vec![arg("base"), arg("configure"), arg(&base.name)],
                            );
                        }
                        if ui
                            .add_enabled(!state.busy, components::destructive_button("Remove"))
                            .clicked()
                        {
                            state.confirm_remove = Some((base.name.clone(), false));
                        }
                    });
                });
            }
        }
        Err(error) => {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
    }
    ui.collapsing("Create a base", |ui| {
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut state.base_name);
            ui.label("Source");
            let source_names = snapshot
                .sources
                .as_ref()
                .map(|sources| sources.keys().cloned().collect::<Vec<_>>())
                .unwrap_or_default();
            egui::ComboBox::from_id_salt("prefixnest-base-source")
                .selected_text(if state.base_source.is_empty() {
                    "Select source"
                } else {
                    &state.base_source
                })
                .show_ui(ui, |ui| {
                    for name in source_names {
                        ui.selectable_value(&mut state.base_source, name.clone(), name);
                    }
                });
        });
        if ui
            .add_enabled(
                !state.busy && !state.base_name.trim().is_empty() && !state.base_source.is_empty(),
                components::primary_button("Create base"),
            )
            .clicked()
        {
            state.execute(
                "Base creation",
                vec![
                    arg("base"),
                    arg("create"),
                    arg(state.base_name.trim()),
                    arg("--source"),
                    arg(&state.base_source),
                ],
            );
        }
    });
}

fn prefixes_section(state: &mut State, ui: &mut egui::Ui, snapshot: &Snapshot) {
    section_heading(
        ui,
        "Prefixes",
        "Independent Wine prefixes or Proton compatibility data.",
    );
    match &snapshot.prefixes {
        Ok(prefixes) if prefixes.is_empty() => {
            ui.label(RichText::new("No prefixes yet. Create one from a base below.").color(MUTED));
        }
        Ok(prefixes) => {
            for prefix in prefixes {
                components::panel().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&prefix.name).strong());
                            ui.label(
                                RichText::new(format!(
                                    "{} · base {} · {}",
                                    prefix.kind,
                                    prefix.base,
                                    prefix.path.display()
                                ))
                                .small()
                                .color(MUTED),
                            );
                        });
                        if ui
                            .add_enabled(!state.busy, egui::Button::new("Configure"))
                            .clicked()
                        {
                            state.execute(
                                "Prefix configuration",
                                vec![arg("prefix"), arg("configure"), arg(&prefix.name)],
                            );
                        }
                        if ui
                            .add_enabled(!state.busy, components::destructive_button("Delete"))
                            .clicked()
                        {
                            state.confirm_remove = Some((prefix.name.clone(), true));
                        }
                    });
                });
            }
        }
        Err(error) => {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
    }
    ui.collapsing("Create a prefix", |ui| {
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut state.prefix_name);
            ui.label("Base");
            let base_names = snapshot
                .bases
                .as_ref()
                .map(|bases| {
                    bases
                        .iter()
                        .map(|base| base.name.clone())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            egui::ComboBox::from_id_salt("prefixnest-prefix-base")
                .selected_text(if state.prefix_base.is_empty() {
                    "Select base"
                } else {
                    &state.prefix_base
                })
                .show_ui(ui, |ui| {
                    for name in base_names {
                        ui.selectable_value(&mut state.prefix_base, name.clone(), name);
                    }
                });
        });
        if ui
            .add_enabled(
                !state.busy
                    && !state.prefix_name.trim().is_empty()
                    && !state.prefix_base.is_empty(),
                components::primary_button("Create prefix"),
            )
            .clicked()
        {
            state.execute(
                "Prefix creation",
                vec![
                    arg("prefix"),
                    arg("create"),
                    arg(state.prefix_name.trim()),
                    arg("--base"),
                    arg(&state.prefix_base),
                ],
            );
        }
    });
    ui.collapsing("Install a Windows application", |ui| {
        ui.label("PrefixNest runs the installer with the selected prefix's recorded runner.");
        ui.horizontal(|ui| {
            ui.label("Prefix");
            let prefix_names = snapshot
                .prefixes
                .as_ref()
                .map(|prefixes| {
                    prefixes
                        .iter()
                        .map(|prefix| prefix.name.clone())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            egui::ComboBox::from_id_salt("prefixnest-installer-prefix")
                .selected_text(if state.candidate_prefix.is_empty() {
                    "Select prefix"
                } else {
                    &state.candidate_prefix
                })
                .show_ui(ui, |ui| {
                    for name in prefix_names {
                        ui.selectable_value(&mut state.candidate_prefix, name.clone(), name);
                    }
                });
            ui.label("Installer file");
            ui.text_edit_singleline(&mut state.installer_path);
        });
        if ui
            .add_enabled(
                !state.busy
                    && !state.candidate_prefix.is_empty()
                    && !state.installer_path.trim().is_empty(),
                components::primary_button("Run installer"),
            )
            .clicked()
        {
            state.install_app(
                state.candidate_prefix.clone(),
                state.installer_path.trim().into(),
            );
        }
        if !state.candidates.is_empty() {
            ui.label("Choose a discovered executable or enter a path below:");
            ui.horizontal(|ui| {
                let response = egui::ComboBox::from_id_salt("prefixnest-app-candidate")
                    .selected_text(if state.selected_candidate.is_empty() {
                        "Select executable"
                    } else {
                        &state.selected_candidate
                    })
                    .show_ui(ui, |ui| {
                        for candidate in &state.candidates {
                            ui.selectable_value(
                                &mut state.selected_candidate,
                                candidate.clone(),
                                candidate,
                            );
                        }
                    });
                if response.response.changed() {
                    state.register_exe = state.selected_candidate.clone();
                }
            });
        }
        ui.separator();
        ui.label("Register an executable in an existing prefix:");
        ui.horizontal(|ui| {
            ui.label("Prefix");
            let prefix_names = snapshot
                .prefixes
                .as_ref()
                .map(|prefixes| {
                    prefixes
                        .iter()
                        .map(|prefix| prefix.name.clone())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            egui::ComboBox::from_id_salt("prefixnest-register-prefix")
                .selected_text(if state.register_prefix.is_empty() {
                    "Select prefix"
                } else {
                    &state.register_prefix
                })
                .show_ui(ui, |ui| {
                    for name in prefix_names {
                        ui.selectable_value(&mut state.register_prefix, name.clone(), name);
                    }
                });
            ui.label("App name");
            ui.text_edit_singleline(&mut state.app_name);
        });
        ui.horizontal(|ui| {
            ui.label("Executable path inside drive_c");
            ui.text_edit_singleline(&mut state.register_exe);
        });
        if ui
            .add_enabled(
                !state.busy
                    && !state.app_name.trim().is_empty()
                    && !state.register_prefix.is_empty()
                    && !state.register_exe.trim().is_empty(),
                components::primary_button("Register application"),
            )
            .clicked()
        {
            state.execute(
                "Application registration",
                vec![
                    arg("app"),
                    arg("add"),
                    arg(state.app_name.trim()),
                    arg("--prefix"),
                    arg(&state.register_prefix),
                    arg("--exe"),
                    arg(state.register_exe.trim()),
                ],
            );
        }
    });
}

fn apps_section(state: &mut State, ui: &mut egui::Ui, snapshot: &Snapshot) {
    section_heading(
        ui,
        "Applications",
        "Launch applications using the runner recorded by PrefixNest.",
    );
    match &snapshot.apps {
        Ok(apps) if apps.is_empty() => {
            ui.label(RichText::new("No applications registered yet.").color(MUTED));
        }
        Ok(apps) => {
            for app in apps {
                components::panel().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&app.name).strong());
                            ui.label(
                                RichText::new(format!("{} · {}", app.prefix, app.exe.display()))
                                    .small()
                                    .color(MUTED),
                            );
                        });
                        if ui
                            .add_enabled(!state.busy, components::primary_button("Launch"))
                            .clicked()
                        {
                            state.execute(
                                "Application launch",
                                vec![arg("app"), arg("run"), arg(&app.name)],
                            );
                        }
                        if ui
                            .add_enabled(!state.busy, components::destructive_button("Unregister"))
                            .clicked()
                        {
                            state.execute(
                                "Application unregistration",
                                vec![arg("app"), arg("remove"), arg(&app.name)],
                            );
                        }
                    });
                });
            }
        }
        Err(error) => {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
    }
}

fn section_heading(ui: &mut egui::Ui, title: &str, description: &str) {
    ui.add_space(18.0);
    ui.heading(title);
    ui.label(RichText::new(description).small().color(MUTED));
    ui.add_space(8.0);
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/prefixnest.rs"]
mod tests;

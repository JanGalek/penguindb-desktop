use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};

static INSTALLING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Manager {
    Dnf,
    Apt,
    Pacman,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Gamemode,
    Mangohud,
    Gamescope,
    Goverlay,
    Vkbasalt,
    Nvtop,
    Corectrl,
    Lact,
    Protontricks,
    Obsvkcapture,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Install,
    Reinstall,
    Update,
}

const TOOLS: [Tool; 10] = [
    Tool::Gamemode,
    Tool::Mangohud,
    Tool::Gamescope,
    Tool::Goverlay,
    Tool::Vkbasalt,
    Tool::Nvtop,
    Tool::Corectrl,
    Tool::Lact,
    Tool::Protontricks,
    Tool::Obsvkcapture,
];

impl Tool {
    fn package(self, manager: Manager) -> &'static str {
        match self {
            Self::Gamemode => "gamemode",
            Self::Mangohud => "mangohud",
            Self::Gamescope => "gamescope",
            Self::Goverlay => "goverlay",
            Self::Vkbasalt if manager == Manager::Dnf => "vkBasalt",
            Self::Vkbasalt => "vkbasalt",
            Self::Nvtop => "nvtop",
            Self::Corectrl => "corectrl",
            Self::Lact => "lact",
            Self::Protontricks => "protontricks",
            Self::Obsvkcapture => "obs-vkcapture",
        }
    }

    fn executable(self) -> Option<&'static str> {
        match self {
            Self::Gamemode => Some("gamemoderun"),
            Self::Mangohud => Some("mangohud"),
            Self::Gamescope => Some("gamescope"),
            Self::Goverlay => Some("goverlay"),
            Self::Vkbasalt => None,
            Self::Nvtop => Some("nvtop"),
            Self::Corectrl => Some("corectrl"),
            Self::Lact => Some("lact"),
            Self::Protontricks => Some("protontricks"),
            Self::Obsvkcapture => Some("obs-gamecapture"),
        }
    }
}

fn release_field<'a>(release: &'a str, key: &str) -> Option<&'a str> {
    release.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name == key).then(|| value.trim().trim_matches('"').trim_matches('\''))
    })
}

fn manager(release: &str, immutable: bool, flatpak: bool) -> Option<Manager> {
    let id = release_field(release, "ID")?;
    if immutable || flatpak || matches!(id, "steamos" | "nixos" | "bazzite") {
        return None;
    }
    let family = |value: &str| match value {
        "fedora" => Some(Manager::Dnf),
        "debian" | "ubuntu" => Some(Manager::Apt),
        "arch" | "cachyos" => Some(Manager::Pacman),
        _ => None,
    };
    family(id).or_else(|| {
        release_field(release, "ID_LIKE")
            .unwrap_or("")
            .split_whitespace()
            .find_map(family)
    })
}

fn detected_manager() -> Result<(String, Option<Manager>), String> {
    let release = crate::system::os_release_text()?;
    let distro = release_field(&release, "PRETTY_NAME")
        .or_else(|| release_field(&release, "ID"))
        .ok_or("Distribution is missing from /etc/os-release")?;
    Ok((
        distro.to_string(),
        manager(
            &release,
            Path::new("/run/ostree-booted").exists(),
            crate::system::running_in_flatpak(),
        ),
    ))
}

fn executable_exists(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| {
            fs::metadata(dir.join(name))
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
    })
}

fn run(binary: &str, args: &[&str]) -> Result<Output, String> {
    Command::new(binary)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("Cannot run {binary}: {e}"))
}

fn failure(binary: &str, output: &Output) -> String {
    format!(
        "{binary} failed ({}):\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout).trim(),
        String::from_utf8_lossy(&output.stderr).trim()
    )
}

fn installed(manager: Manager, tool: Tool) -> Result<bool, String> {
    let package = tool.package(manager);
    let (binary, args) = match manager {
        Manager::Dnf => ("/usr/bin/rpm", vec!["-q", "--quiet", package]),
        Manager::Apt => (
            "/usr/bin/dpkg-query",
            vec!["-W", "-f=${db:Status-Status}", package],
        ),
        Manager::Pacman => ("/usr/bin/pacman", vec!["-Q", "-q", package]),
    };
    let output = run(binary, &args)?;
    if output.status.success() {
        return Ok(manager != Manager::Apt
            || String::from_utf8_lossy(&output.stdout).trim() == "installed");
    }
    let err = String::from_utf8_lossy(&output.stderr);
    if output.status.code() == Some(1)
        && (err.trim().is_empty()
            || manager == Manager::Apt && err.contains("no packages found matching")
            || manager == Manager::Pacman && err.contains("was not found"))
    {
        return Ok(false);
    }
    Err(failure(binary, &output))
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub id: Tool,
    pub installed: Option<bool>,
    pub command_available: Option<bool>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PerformanceStatus {
    pub distro: String,
    pub manager: Option<Manager>,
    pub tools: Vec<ToolStatus>,
}

fn status() -> Result<PerformanceStatus, String> {
    let (distro, manager) = detected_manager()?;
    let tools = TOOLS
        .iter()
        .map(|&tool| {
            Ok(ToolStatus {
                id: tool,
                installed: manager.map(|m| installed(m, tool)).transpose()?,
                command_available: tool.executable().map(executable_exists),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(PerformanceStatus {
        distro,
        manager,
        tools,
    })
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn performance_status() -> Result<PerformanceStatus, String> {
    tokio::task::spawn_blocking(status)
        .await
        .map_err(|e| format!("Status task failed: {e}"))?
}

fn validate_tools(tools: &[Tool]) -> Result<(), String> {
    if tools.is_empty()
        || tools.len() > TOOLS.len()
        || tools
            .iter()
            .enumerate()
            .any(|(i, t)| tools[..i].contains(t))
    {
        return Err("Select one or more distinct tools.".into());
    }
    Ok(())
}

fn install_args(
    manager: Manager,
    action: Action,
    tools: &[Tool],
) -> Result<(&'static str, Vec<&'static str>), String> {
    validate_tools(tools)?;
    let (binary, mut args) = match (manager, action) {
        (Manager::Dnf, Action::Install) => ("/usr/bin/dnf", vec!["-y", "install"]),
        (Manager::Dnf, Action::Reinstall) => ("/usr/bin/dnf", vec!["-y", "reinstall"]),
        (Manager::Dnf, Action::Update) => ("/usr/bin/dnf", vec!["-y", "upgrade"]),
        (Manager::Apt, Action::Install) => ("/usr/bin/apt-get", vec!["-y", "install"]),
        (Manager::Apt, Action::Reinstall) => {
            ("/usr/bin/apt-get", vec!["-y", "install", "--reinstall"])
        }
        (Manager::Apt, Action::Update) => {
            ("/usr/bin/apt-get", vec!["-y", "install", "--only-upgrade"])
        }
        (Manager::Pacman, Action::Install) => {
            ("/usr/bin/pacman", vec!["-S", "--needed", "--noconfirm"])
        }
        (Manager::Pacman, Action::Reinstall) => ("/usr/bin/pacman", vec!["-S", "--noconfirm"]),
        (Manager::Pacman, Action::Update) => {
            return Err("Update the entire Arch system with your system package manager.".into())
        }
    };
    args.extend(tools.iter().map(|t| t.package(manager)));
    Ok((binary, args))
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub fn performance_plan(
    manager: Manager,
    action: Action,
    tools: Vec<Tool>,
) -> Result<String, String> {
    if detected_manager()?.1 != Some(manager) {
        return Err("The distribution or package manager changed; refresh the wizard.".into());
    }
    let (binary, args) = install_args(manager, action, &tools)?;
    Ok(format!("pkexec {binary} {}", args.join(" ")))
}

struct InstallGuard;
impl Drop for InstallGuard {
    fn drop(&mut self) {
        INSTALLING.store(false, Ordering::Release);
    }
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn install_performance_tools(
    manager: Manager,
    action: Action,
    tools: Vec<Tool>,
) -> Result<(), String> {
    if INSTALLING
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        return Err("An installation is already running.".into());
    }
    tokio::task::spawn_blocking(move || {
        let _guard = InstallGuard;
        if detected_manager()?.1 != Some(manager) { return Err("The distribution or package manager changed; refresh the wizard.".into()); }
        let (binary, args) = install_args(manager, action, &tools)?;
        for &tool in &tools {
            if installed(manager, tool)? != (action != Action::Install) {
                return Err(format!("Package {} changed state; refresh the wizard.", tool.package(manager)));
            }
        }
        if manager == Manager::Pacman && action == Action::Reinstall && updates(manager, &tools)?.iter().any(|update| update.available != Some(false)) {
            return Err("A selected package has an update or is not in the configured repositories. Upgrade the whole system or reinstall that package outside PenguinDB.".into());
        }
        let output = run("/usr/bin/pkexec", &[&[binary], args.as_slice()].concat())?;
        if !output.status.success() { return Err(failure("Package manager", &output)); }
        for &tool in &tools {
            if !installed(manager, tool)? { return Err(format!("Package {} was not installed.", tool.package(manager))); }
        }
        Ok(())
    }).await.map_err(|e| format!("Installation task failed: {e}"))?
}

#[derive(Clone, Serialize)]
pub struct ToolUpdate {
    pub id: Tool,
    pub available: Option<bool>,
}

fn apt_versions(output: &str) -> Result<(&str, Option<&str>), String> {
    let value = |key| {
        output
            .lines()
            .find_map(|line| line.trim().strip_prefix(key))
            .map(str::trim)
            .filter(|v| !v.is_empty())
    };
    let installed = value("Installed:")
        .filter(|v| *v != "(none)")
        .ok_or("Installed version missing from apt-cache output")?;
    let candidate = value("Candidate:").ok_or("Candidate version missing from apt-cache output")?;
    Ok((installed, (candidate != "(none)").then_some(candidate)))
}

fn pacman_repository_package(package: &str) -> Result<bool, String> {
    let out = run("/usr/bin/pacman", &["-Si", package])?;
    if out.status.success() {
        return Ok(true);
    }
    if out.status.code() == Some(1)
        && String::from_utf8_lossy(&out.stderr).contains("was not found")
    {
        return Ok(false);
    }
    Err(failure("pacman", &out))
}

fn updates(manager: Manager, tools: &[Tool]) -> Result<Vec<ToolUpdate>, String> {
    validate_tools(tools)?;
    for &tool in tools {
        if !installed(manager, tool)? {
            return Err(format!(
                "Package {} is no longer installed; refresh the wizard.",
                tool.package(manager)
            ));
        }
    }
    let pacman_updates = if manager == Manager::Pacman {
        let out = run("/usr/bin/pacman", &["-Qu"])?;
        if !out.status.success()
            && !(out.status.code() == Some(1) && out.stderr.is_empty() && out.stdout.is_empty())
        {
            return Err(failure("pacman", &out));
        }
        String::from_utf8_lossy(&out.stdout).into_owned()
    } else {
        String::new()
    };
    let mut result = Vec::new();
    for (index, &tool) in tools.iter().enumerate() {
        let package = tool.package(manager);
        let available = match manager {
            Manager::Dnf => {
                let mut args = vec!["check-update"];
                if index == 0 {
                    args.push("--refresh");
                }
                args.push(package);
                let out = run("/usr/bin/dnf", &args)?;
                let available = match out.status.code() {
                    Some(0) => false,
                    Some(100) => true,
                    _ => return Err(failure("dnf", &out)),
                };
                let candidate = run(
                    "/usr/bin/dnf",
                    &[
                        "repoquery",
                        "--available",
                        "--latest-limit=1",
                        "--queryformat",
                        "%{name}",
                        package,
                    ],
                )?;
                if !candidate.status.success() {
                    return Err(failure("dnf", &candidate));
                }
                String::from_utf8_lossy(&candidate.stdout)
                    .lines()
                    .any(|line| line.trim() == package)
                    .then_some(available)
            }
            Manager::Apt => {
                let out = run("/usr/bin/apt-cache", &["policy", package])?;
                if !out.status.success() {
                    return Err(failure("apt-cache", &out));
                }
                let text = String::from_utf8_lossy(&out.stdout);
                let (installed_version, candidate) = apt_versions(&text)?;
                if let Some(candidate) = candidate {
                    let comparison = run(
                        "/usr/bin/dpkg",
                        &["--compare-versions", candidate, "gt", installed_version],
                    )?;
                    match comparison.status.code() {
                        Some(0) => Some(true),
                        Some(1) => Some(false),
                        _ => return Err(failure("dpkg", &comparison)),
                    }
                } else {
                    None
                }
            }
            Manager::Pacman => {
                if pacman_repository_package(package)? {
                    Some(
                        pacman_updates
                            .lines()
                            .any(|line| line.split_whitespace().next() == Some(package)),
                    )
                } else {
                    None
                }
            }
        };
        result.push(ToolUpdate {
            id: tool,
            available,
        });
    }
    Ok(result)
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn check_performance_updates(
    manager: Manager,
    tools: Vec<Tool>,
) -> Result<Vec<ToolUpdate>, String> {
    tokio::task::spawn_blocking(move || {
        if detected_manager()?.1 != Some(manager) {
            return Err("The distribution or package manager changed; refresh the wizard.".into());
        }
        updates(manager, &tools)
    })
    .await
    .map_err(|e| format!("Update check failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_supported_families_but_not_immutable_systems() {
        assert_eq!(manager("ID=fedora\n", false, false), Some(Manager::Dnf));
        assert_eq!(
            manager("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n", false, false),
            Some(Manager::Apt)
        );
        assert_eq!(
            manager("ID=endeavouros\nID_LIKE=arch\n", false, false),
            Some(Manager::Pacman)
        );
        assert_eq!(
            manager("ID=cachyos\nID_LIKE=arch\n", false, false),
            Some(Manager::Pacman)
        );
        assert_eq!(manager("ID=cachyos\n", false, false), Some(Manager::Pacman));
        assert_eq!(manager("ID=steamos\nID_LIKE=arch\n", false, false), None);
        assert_eq!(manager("ID=bazzite\nID_LIKE=fedora\n", false, false), None);
        assert_eq!(manager("ID=fedora\n", true, false), None);
        assert_eq!(manager("ID=arch\n", false, true), None);
        assert_eq!(manager("ID=unknown\n", false, false), None);
    }

    #[test]
    fn builds_fixed_commands_for_actions_and_package_names() {
        assert_eq!(
            install_args(Manager::Dnf, Action::Install, &[Tool::Vkbasalt]).unwrap(),
            ("/usr/bin/dnf", vec!["-y", "install", "vkBasalt"])
        );
        assert_eq!(
            install_args(Manager::Dnf, Action::Reinstall, &[Tool::Gamemode]).unwrap(),
            ("/usr/bin/dnf", vec!["-y", "reinstall", "gamemode"])
        );
        assert_eq!(
            install_args(Manager::Apt, Action::Reinstall, &[Tool::Vkbasalt]).unwrap(),
            (
                "/usr/bin/apt-get",
                vec!["-y", "install", "--reinstall", "vkbasalt"]
            )
        );
        assert_eq!(
            install_args(Manager::Apt, Action::Update, &[Tool::Mangohud]).unwrap(),
            (
                "/usr/bin/apt-get",
                vec!["-y", "install", "--only-upgrade", "mangohud"]
            )
        );
        assert_eq!(
            install_args(Manager::Pacman, Action::Reinstall, &[Tool::Gamescope]).unwrap(),
            ("/usr/bin/pacman", vec!["-S", "--noconfirm", "gamescope"])
        );
        assert!(install_args(Manager::Pacman, Action::Update, &[Tool::Gamemode]).is_err());
        assert!(install_args(Manager::Dnf, Action::Install, &[]).is_err());
        assert!(install_args(
            Manager::Dnf,
            Action::Install,
            &[Tool::Gamemode, Tool::Gamemode]
        )
        .is_err());
    }

    #[test]
    fn new_tools_use_host_packages_and_serialize_for_the_ui() {
        let new_tools = [
            Tool::Nvtop,
            Tool::Corectrl,
            Tool::Lact,
            Tool::Protontricks,
            Tool::Obsvkcapture,
        ];
        for manager in [Manager::Dnf, Manager::Apt, Manager::Pacman] {
            assert_eq!(
                install_args(manager, Action::Install, &new_tools)
                    .unwrap()
                    .1
                    .iter()
                    .rev()
                    .take(5)
                    .rev()
                    .copied()
                    .collect::<Vec<_>>(),
                vec!["nvtop", "corectrl", "lact", "protontricks", "obs-vkcapture"]
            );
        }
        assert_eq!(
            serde_json::to_string(&Tool::Obsvkcapture).unwrap(),
            "\"obsvkcapture\""
        );
        assert_eq!(Tool::Obsvkcapture.executable(), Some("obs-gamecapture"));
    }

    #[test]
    fn parses_apt_versions_and_rejects_missing_candidates() {
        assert_eq!(
            apt_versions("gamemode:\n  Installed: 1.7-1\n  Candidate: 1.8-1\n").unwrap(),
            ("1.7-1", Some("1.8-1"))
        );
        assert_eq!(
            apt_versions("  Installed: 1.7\n  Candidate: (none)\n").unwrap(),
            ("1.7", None)
        );
        assert!(apt_versions("  Installed: 1.7\n").is_err());
    }
}

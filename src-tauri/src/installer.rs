//! Runs Windows installers inside a dedicated Wine or Proton prefix, so games land in a folder of the user's choice.

use crate::launchers::{find_steam, home};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallRequest {
    pub installer: String,
    /// Folder of the Wine or Proton build; empty means the system `wine`.
    #[serde(default)]
    pub runner_dir: String,
    pub proton: bool,
    /// Game folder; the prefix lives inside it.
    pub folder: String,
    #[serde(default)]
    pub env: Vec<(String, String)>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallPlan {
    /// Shell words that start a Windows program, e.g. `/opt/GE-Proton/proton run`.
    pub runner_command: String,
    pub env: Vec<(String, String)>,
    /// The Windows `C:` drive, a good place to look for the installed game.
    pub drive_c: String,
    pub folder: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOutcome {
    pub plan: InstallPlan,
    pub exit_code: Option<i32>,
}

fn expand(path: &str) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None if path == "~" => home(),
        None => PathBuf::from(path),
    }
}

pub(crate) fn quote(value: &str) -> String {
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

fn plan(req: &InstallRequest) -> Result<InstallPlan, String> {
    if req.folder.trim().is_empty() {
        return Err("Choose where to install the game".into());
    }
    let folder = expand(req.folder.trim());
    let mut env: Vec<(String, String)> = req.env.clone();
    let (runner_command, drive_c) = if req.proton {
        let dir = PathBuf::from(&req.runner_dir);
        let proton = dir.join("proton");
        if !proton.exists() {
            return Err(format!("{} was not found", proton.display()));
        }
        let (steam, _) = find_steam().ok_or("Proton needs Steam to be installed")?;
        let data = folder.join("proton-data");
        env.retain(|(k, _)| {
            k != "STEAM_COMPAT_DATA_PATH" && k != "STEAM_COMPAT_CLIENT_INSTALL_PATH"
        });
        env.push(("STEAM_COMPAT_DATA_PATH".into(), data.display().to_string()));
        env.push((
            "STEAM_COMPAT_CLIENT_INSTALL_PATH".into(),
            steam.display().to_string(),
        ));
        env.retain(|(k, _)| k != "WINE");
        if let Some(w) = ["files/bin/wine64", "dist/bin/wine64"]
            .iter()
            .map(|b| dir.join(b))
            .find(|b| b.exists())
        {
            env.push(("WINE".into(), w.display().to_string()));
        }
        (
            format!("{} run", quote(&proton.display().to_string())),
            data.join("pfx/drive_c"),
        )
    } else {
        let bin = if req.runner_dir.is_empty() {
            "wine".to_string()
        } else {
            let dir = PathBuf::from(&req.runner_dir);
            ["bin/wine64", "bin/wine"]
                .iter()
                .map(|b| dir.join(b))
                .find(|b| b.exists())
                .ok_or_else(|| format!("No wine binary in {}", dir.display()))?
                .display()
                .to_string()
        };
        let prefix = folder.join("prefix");
        env.retain(|(k, _)| k != "WINEPREFIX");
        env.push(("WINEPREFIX".into(), prefix.display().to_string()));
        env.retain(|(k, _)| k != "WINE");
        if !req.runner_dir.is_empty() {
            env.push(("WINE".into(), bin.clone()));
        }
        (quote(&bin), prefix.join("drive_c"))
    };
    Ok(InstallPlan {
        runner_command,
        env,
        drive_c: drive_c.display().to_string(),
        folder: folder.display().to_string(),
    })
}

/// Runs the installer and waits until it exits.
#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn run_installer(request: InstallRequest) -> Result<InstallOutcome, String> {
    tokio::task::spawn_blocking(move || {
        let installer = expand(request.installer.trim());
        if !installer.is_file() {
            return Err(format!("{} is not a file", installer.display()));
        }
        let plan = plan(&request)?;
        fs::create_dir_all(&plan.folder)
            .map_err(|e| format!("Cannot create {}: {e}", plan.folder))?;
        let is_msi = installer
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("msi"));
        let target = quote(&installer.display().to_string());
        let line = format!(
            "exec {} {}",
            plan.runner_command,
            if is_msi {
                format!("msiexec /i {target}")
            } else {
                target
            }
        );
        let dir = installer
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(home);
        let status = Command::new("sh")
            .args(["-c", &line])
            .envs(plan.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("Cannot start the installer: {e}"))?;
        Ok(InstallOutcome {
            plan,
            exit_code: status.code(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

fn prefix_of(env: &[(String, String)]) -> Option<String> {
    let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    get("WINEPREFIX").or_else(|| {
        get("STEAM_COMPAT_DATA_PATH").map(|d| format!("{}/pfx", d.trim_end_matches('/')))
    })
}

/// Runs winecfg, wineboot or winetricks verbs inside the prefix of a game's environment.
#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn prefix_tool(
    env: Vec<(String, String)>,
    tool: String,
    verbs: Vec<String>,
) -> Result<Option<i32>, String> {
    tokio::task::spawn_blocking(move || {
        let prefix = prefix_of(&env).ok_or("This game has no Wine prefix")?;
        let wine = env
            .iter()
            .find(|(k, _)| k == "WINE")
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| "wine".into());
        let line = match tool.as_str() {
            "winecfg" => format!("exec {} winecfg", quote(&wine)),
            "wineboot" => format!("exec {} wineboot -u", quote(&wine)),
            "winetricks" => {
                if verbs.is_empty()
                    || verbs.iter().any(|v| {
                        !v.chars()
                            .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
                    })
                {
                    return Err("Enter valid winetricks verbs".into());
                }
                format!("exec winetricks -q {}", verbs.join(" "))
            }
            _ => return Err("Unknown tool".into()),
        };
        let status = Command::new("sh")
            .args(["-c", &line])
            .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .env("WINEPREFIX", &prefix)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("Cannot start {}: {e}", tool))?;
        Ok(status.code())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(runner_dir: &str, proton: bool) -> InstallRequest {
        InstallRequest {
            installer: String::new(),
            runner_dir: runner_dir.into(),
            proton,
            folder: "/tmp/penguin test/game".into(),
            env: vec![
                ("WINEPREFIX".into(), "/old".into()),
                ("A".into(), "1".into()),
            ],
        }
    }

    #[test]
    fn system_wine_gets_its_own_prefix() {
        let p = plan(&request("", false)).unwrap();
        assert_eq!(p.runner_command, "wine");
        assert_eq!(p.drive_c, "/tmp/penguin test/game/prefix/drive_c");
        assert!(p
            .env
            .contains(&("WINEPREFIX".into(), "/tmp/penguin test/game/prefix".into())));
        assert_eq!(p.env.iter().filter(|(k, _)| k == "WINEPREFIX").count(), 1);
        assert!(p.env.contains(&("A".into(), "1".into())));
    }

    #[test]
    fn missing_proton_is_reported() {
        assert!(plan(&request("/nonexistent", true)).is_err());
        assert!(plan(&InstallRequest {
            folder: " ".into(),
            ..request("", false)
        })
        .is_err());
    }

    #[test]
    fn quotes_paths() {
        assert_eq!(quote("/a b/c"), "'/a b/c'");
        assert_eq!(quote("it's"), r"'it'\''s'");
    }
}

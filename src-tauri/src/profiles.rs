use crate::apply::Setup;
use crate::launchers::config_home;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EnvironmentProfile {
    pub id: String,
    pub name: String,
    /// One KEY=VALUE pair per line.
    pub environment: String,
    /// One wrapper command per line.
    pub wrappers: String,
    pub arguments: String,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProfileStore {
    pub profiles: Vec<EnvironmentProfile>,
    pub assignments: std::collections::HashMap<String, String>,
}

impl ProfileStore {
    fn path() -> std::path::PathBuf {
        config_home()
            .join("penguindb-desktop")
            .join("native-profiles.json")
    }

    pub fn load() -> Result<Self, String> {
        let path = Self::path();
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|error| format!("Invalid native profiles in {}: {error}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("Cannot read {}: {error}", path.display())),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path();
        let parent = path
            .parent()
            .ok_or_else(|| "Invalid native profiles path".to_string())?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("Cannot create {}: {error}", parent.display()))?;
        let temporary = path.with_extension("json.tmp");
        let contents = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        fs::write(&temporary, contents)
            .map_err(|error| format!("Cannot write {}: {error}", temporary.display()))?;
        fs::rename(&temporary, &path)
            .map_err(|error| format!("Cannot replace {}: {error}", path.display()))
    }

    pub fn profile(&self, id: &str) -> Option<&EnvironmentProfile> {
        self.profiles.iter().find(|profile| profile.id == id)
    }

    pub fn from_launch_options(
        input: &str,
        id: String,
        name: String,
    ) -> Result<EnvironmentProfile, String> {
        let tokens = tokenize(input);
        let command = tokens.iter().position(|token| token == "%command%");
        let before = command.map_or(tokens.as_slice(), |index| &tokens[..index]);
        let after = command.map_or(&[][..], |index| &tokens[index + 1..]);

        let mut variables = Vec::new();
        let mut prefix = Vec::new();
        for token in before {
            if prefix.is_empty() {
                if let Some((key, value)) = token.split_once('=').filter(|(key, _)| valid_key(key))
                {
                    variables.push(format!("{key}={value}"));
                    continue;
                }
            }
            prefix.push(token.clone());
        }

        let known_wrappers: &[(&str, &[&str], i8)] = &[
            ("gamemoderun", &["gamemoderun"], 0),
            ("mangohud", &["mangohud"], 0),
            ("gamescope -f --", &["gamescope", "-f", "--"], -1),
            ("obs-gamecapture", &["obs-gamecapture"], 0),
        ];
        let mut used = vec![false; prefix.len()];
        let mut wrappers = Vec::new();
        for (wrapper, parts, order) in known_wrappers {
            let found = (0..prefix.len()).find(|start| {
                let end = start + parts.len();
                end <= prefix.len()
                    && !used[*start..end].iter().any(|part| *part)
                    && prefix[*start..end]
                        .iter()
                        .map(String::as_str)
                        .eq(parts.iter().copied())
            });
            if let Some(start) = found {
                let end = start + parts.len();
                used[start..end].fill(true);
                wrappers.push((*order, (*wrapper).to_string()));
            }
        }
        wrappers.sort_by_key(|(order, _)| *order);

        let arguments = prefix
            .iter()
            .enumerate()
            .filter(|(index, _)| !used[*index])
            .map(|(_, token)| token)
            .chain(after.iter())
            .map(|token| shell_quote_if_needed(token))
            .collect::<Vec<_>>()
            .join(" ");
        let profile = EnvironmentProfile {
            id,
            name,
            environment: variables.join("\n"),
            wrappers: wrappers
                .into_iter()
                .map(|(_, wrapper)| wrapper)
                .collect::<Vec<_>>()
                .join("\n"),
            arguments,
        };
        Self::setup(&profile, "profile-import")?;
        Ok(profile)
    }

    pub fn setup(profile: &EnvironmentProfile, game_id: &str) -> Result<Setup, String> {
        let mut env = Vec::new();
        let mut keys = HashSet::new();
        for (index, line) in profile.environment.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("Environment line {} must use KEY=VALUE", index + 1))?;
            if !valid_key(key) {
                return Err(format!("Invalid environment variable name “{key}”"));
            }
            if !keys.insert(key) {
                return Err(format!(
                    "Environment variable “{key}” is defined more than once"
                ));
            }
            if value.contains(['\r', '\n', '\0']) {
                return Err(format!(
                    "Environment variable “{key}” contains an invalid character"
                ));
            }
            env.push((key.to_string(), value.to_string()));
        }

        let wrappers: Vec<_> = profile
            .wrappers
            .lines()
            .map(str::trim)
            .filter(|wrapper| !wrapper.is_empty())
            .map(str::to_string)
            .collect();
        if wrappers.iter().any(|wrapper| wrapper.contains('\0')) {
            return Err("Wrapper commands cannot contain null characters".into());
        }
        if profile.arguments.contains(['\0', '\r', '\n']) {
            return Err("Arguments cannot contain line breaks or null characters".into());
        }
        if profile.arguments.contains("%command%") {
            return Err("Arguments must not contain %command%; it is added automatically".into());
        }

        Ok(Setup {
            id: game_id.to_string(),
            env,
            wrappers,
            args: profile.arguments.trim().to_string(),
        })
    }
}

fn tokenize(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut has_content = false;
    let mut chars = input.chars();
    while let Some(character) = chars.next() {
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            } else if character == '\\' && active_quote == '"' {
                if let Some(next) = chars.next() {
                    current.push(next);
                } else {
                    current.push(character);
                }
            } else {
                current.push(character);
            }
        } else if character == '"' || character == '\'' {
            quote = Some(character);
            has_content = true;
        } else if character.is_whitespace() {
            if !current.is_empty() || has_content {
                tokens.push(std::mem::take(&mut current));
                has_content = false;
            }
        } else {
            current.push(character);
        }
    }
    if !current.is_empty() || has_content {
        tokens.push(current);
    }
    tokens
}

fn shell_quote_if_needed(value: &str) -> String {
    if value
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || "_./:,=+@%-".contains(character))
    {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

fn valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_profile_setup_and_rejects_bad_variables() {
        let profile = EnvironmentProfile {
            environment: "DXVK_HUD=fps,gpuload\nCUSTOM=value=with=equals".into(),
            wrappers: "gamemoderun\nmangohud".into(),
            arguments: "-windowed".into(),
            ..Default::default()
        };
        let setup = ProfileStore::setup(&profile, "123").unwrap();
        assert_eq!(
            setup.env,
            [
                ("DXVK_HUD".into(), "fps,gpuload".into()),
                ("CUSTOM".into(), "value=with=equals".into())
            ]
        );
        assert_eq!(setup.wrappers, ["gamemoderun", "mangohud"]);
        assert_eq!(setup.args, "-windowed");

        let invalid = EnvironmentProfile {
            environment: "9INVALID=value".into(),
            ..Default::default()
        };
        assert!(ProfileStore::setup(&invalid, "123").is_err());
    }

    #[test]
    fn rejects_duplicate_variables_and_reserved_command_marker() {
        let duplicate = EnvironmentProfile {
            environment: "A=1\nA=2".into(),
            ..Default::default()
        };
        assert!(ProfileStore::setup(&duplicate, "123").is_err());
        let reserved = EnvironmentProfile {
            arguments: "%command% -windowed".into(),
            ..Default::default()
        };
        assert!(ProfileStore::setup(&reserved, "123").is_err());
    }

    #[test]
    fn imports_report_launch_options_as_a_native_profile() {
        let profile = ProfileStore::from_launch_options(
            "DXVK_ASYNC=1 gamescope -f -- gamemoderun %command% -launch 'two words'",
            "report-1".into(),
            "Example (GE-Proton)".into(),
        )
        .unwrap();

        assert_eq!(profile.environment, "DXVK_ASYNC=1");
        assert_eq!(profile.wrappers, "gamescope -f --\ngamemoderun");
        assert_eq!(profile.arguments, "-launch 'two words'");
    }

    #[test]
    fn parses_quoted_environment_values_and_keeps_nonleading_assignments_as_args() {
        let profile = ProfileStore::from_launch_options(
            "APP_NAME=\"Example Game\" gamemoderun EXTRA=value %command%",
            "report-2".into(),
            "Example".into(),
        )
        .unwrap();

        assert_eq!(profile.environment, "APP_NAME=Example Game");
        assert_eq!(profile.wrappers, "gamemoderun");
        assert_eq!(profile.arguments, "EXTRA=value");
    }
}

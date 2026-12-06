use super::{
    Color32, CornerRadius, Frame, Margin, NativeApp, RichText, Stroke, BORDER, MUTED, PURPLE,
    SURFACE,
};
use crate::runner_migration::StorageChange;
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

enum Task {
    Loaded(Result<String, String>),
    Changed(Result<StorageChange, String>),
    AccountLoaded(Result<Option<AccountSnapshot>, String>),
    Login(Result<LoginOutcome, String>),
    Logout(Result<String, String>),
    Feedback(Result<(), String>),
    RunnerSync(Result<Option<String>, String>),
    LibrarySync(Result<String, String>),
    BackupStatus(Result<(bool, Option<i64>), String>),
    BackupSaved(Result<i64, String>),
    BackupRestored(Result<String, String>),
    BackupDeleted(Result<(), String>),
}

#[derive(Clone, Copy)]
enum BackupAction {
    Restore,
    Delete,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupResponse {
    data: Option<Value>,
    updated_at: Option<i64>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct BackupSnapshot {
    version: u8,
    #[serde(default)]
    native_profiles: Option<crate::profiles::ProfileStore>,
    #[serde(default)]
    native_matches: Option<crate::matching::ManualLinks>,
    #[serde(default)]
    custom_launchers: Option<Vec<crate::custom::CustomLauncher>>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct RunnerSyncPreferences {
    enabled: bool,
}

impl RunnerSyncPreferences {
    fn path() -> std::path::PathBuf {
        crate::launchers::config_home()
            .join("penguindb-desktop")
            .join("runner-sync.json")
    }

    fn load() -> Result<Self, String> {
        let path = Self::path();
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(|error| {
                format!(
                    "Invalid runner sync settings in {}: {error}",
                    path.display()
                )
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("Cannot read {}: {error}", path.display())),
        }
    }

    fn save(&self) -> Result<(), String> {
        let path = Self::path();
        let parent = path
            .parent()
            .ok_or_else(|| "Invalid runner sync settings path".to_string())?;
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Cannot create {}: {error}", parent.display()))?;
        let temporary = path.with_extension("json.tmp");
        let contents = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        std::fs::write(&temporary, contents)
            .map_err(|error| format!("Cannot write {}: {error}", temporary.display()))?;
        std::fs::rename(&temporary, &path)
            .map_err(|error| format!("Cannot replace {}: {error}", path.display()))
    }
}

fn merge_native_backup_data(
    existing: Option<Value>,
    profiles: &crate::profiles::ProfileStore,
    matches: &crate::matching::ManualLinks,
    custom_launchers: &[crate::custom::CustomLauncher],
) -> Result<Value, String> {
    let mut data = existing
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    let local = data
        .get("local")
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    data.insert("version".into(), serde_json::json!(1));
    data.insert("local".into(), local);
    data.insert(
        "nativeProfiles".into(),
        serde_json::to_value(profiles).map_err(|error| error.to_string())?,
    );
    data.insert(
        "nativeMatches".into(),
        serde_json::to_value(matches).map_err(|error| error.to_string())?,
    );
    data.insert(
        "customLaunchers".into(),
        serde_json::to_value(custom_launchers).map_err(|error| error.to_string())?,
    );
    Ok(Value::Object(data))
}

fn validate_backup_profiles(profiles: &crate::profiles::ProfileStore) -> Result<(), String> {
    let mut ids = HashSet::new();
    for profile in &profiles.profiles {
        if profile.id.is_empty()
            || profile.id.len() > 64
            || !profile
                .id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            || !ids.insert(profile.id.as_str())
        {
            return Err(format!("Invalid or duplicate profile ID “{}”.", profile.id));
        }
        if profile.name.trim().is_empty() {
            return Err(format!("Profile “{}” needs a name.", profile.id));
        }
        crate::profiles::ProfileStore::setup(profile, "backup-validation")?;
    }
    Ok(())
}

struct AccountSnapshot {
    token: String,
    username: Option<String>,
    profile_error: Option<String>,
}

struct LoginOutcome {
    token: String,
    username: String,
    keyring_warning: Option<String>,
}

#[derive(Default)]
struct AccountState {
    loaded: bool,
    loading: bool,
    token: Option<String>,
    username: Option<String>,
    profile_error: Option<String>,
    email: String,
    password: String,
    totp: String,
    two_factor_required: bool,
    busy: bool,
    error: Option<String>,
    notice: Option<String>,
    keyring_warning: Option<String>,
    feedback_type: String,
    feedback_message: String,
    feedback_busy: bool,
    feedback_error: Option<String>,
    feedback_notice: Option<String>,
    runner_sync_busy: bool,
    runner_sync_error: Option<String>,
    runner_sync_notice: Option<String>,
    library_sync_busy: bool,
    library_sync_error: Option<String>,
    library_sync_notice: Option<String>,
    backup_loaded: bool,
    backup_loading: bool,
    backup_exists: bool,
    backup_updated_at: Option<i64>,
    backup_busy: bool,
    backup_confirmation: Option<BackupAction>,
    backup_error: Option<String>,
    backup_notice: Option<String>,
    backup_restored: bool,
}

pub(super) struct State {
    path: String,
    move_contents: bool,
    allow_flatpak: bool,
    loading: bool,
    busy: bool,
    confirmation: bool,
    error: Option<String>,
    notice: Option<String>,
    runner_sync_enabled: bool,
    runner_sync_settings_error: Option<String>,
    runner_sync_started: bool,
    account: AccountState,
    tx: Sender<Task>,
    rx: Receiver<Task>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        let (runner_sync_enabled, runner_sync_settings_error) = match RunnerSyncPreferences::load()
        {
            Ok(settings) => (settings.enabled, None),
            Err(error) => (false, Some(error)),
        };
        Self {
            path: String::new(),
            move_contents: true,
            allow_flatpak: false,
            loading: false,
            busy: false,
            confirmation: false,
            error: None,
            notice: None,
            runner_sync_enabled,
            runner_sync_settings_error,
            runner_sync_started: false,
            account: AccountState::default(),
            tx,
            rx,
        }
    }
}

impl State {
    fn load_account(&mut self, context: &egui::Context) {
        self.account.loading = true;
        self.account.error = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = crate::credentials::load_token().map(|token| {
                token.map(|token| {
                    let profile = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|error| error.to_string())
                        .and_then(|runtime| {
                            runtime.block_on(crate::api::request(
                                reqwest::Method::GET,
                                super::API_BASE.to_string(),
                                "/me".into(),
                                Some(token.clone()),
                                None,
                            ))
                        });
                    match profile {
                        Ok(profile) => {
                            match profile.get("username").and_then(serde_json::Value::as_str) {
                                Some(username) => AccountSnapshot {
                                    token,
                                    username: Some(username.to_string()),
                                    profile_error: None,
                                },
                                None => AccountSnapshot {
                                    token,
                                    username: None,
                                    profile_error: Some(
                                        "Account response did not contain a username.".into(),
                                    ),
                                },
                            }
                        }
                        Err(error) => AccountSnapshot {
                            token,
                            username: None,
                            profile_error: Some(error),
                        },
                    }
                })
            });
            let _ = sender.send(Task::AccountLoaded(result));
            context.request_repaint();
        });
    }

    fn login(&mut self, context: &egui::Context) {
        self.account.busy = true;
        self.account.error = None;
        self.account.notice = None;
        let email = self.account.email.trim().to_string();
        let password = self.account.password.clone();
        let totp = self.account.totp.trim().to_string();
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(async {
                        let mut body = serde_json::json!({
                            "email": email,
                            "password": password,
                            "device": "PenguinDB Desktop"
                        });
                        if !totp.is_empty() {
                            body["totp"] = serde_json::json!(totp);
                        }
                        let response = crate::api::request(
                            reqwest::Method::POST,
                            super::API_BASE.to_string(),
                            "/auth/login".into(),
                            None,
                            Some(body),
                        )
                        .await?;
                        let token = response
                            .get("token")
                            .and_then(serde_json::Value::as_str)
                            .filter(|token| !token.is_empty())
                            .ok_or("Login response did not contain a token")?
                            .to_string();
                        let username = response
                            .get("user")
                            .and_then(|user| user.get("name"))
                            .and_then(serde_json::Value::as_str)
                            .filter(|name| !name.is_empty())
                            .ok_or("Login response did not contain a username")?
                            .to_string();
                        let keyring_warning = crate::credentials::store_token(&token).err();
                        Ok(LoginOutcome {
                            token,
                            username,
                            keyring_warning,
                        })
                    })
                });
            let _ = sender.send(Task::Login(result));
            context.request_repaint();
        });
    }

    fn logout(&mut self, context: &egui::Context) {
        let Some(token) = self.account.token.clone() else {
            return;
        };
        self.account.busy = true;
        self.account.error = None;
        self.account.notice = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let revoke = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime
                        .block_on(crate::api::request(
                            reqwest::Method::POST,
                            super::API_BASE.to_string(),
                            "/auth/logout".into(),
                            Some(token),
                            Some(serde_json::json!({})),
                        ))
                        .map(|_| ())
                });
            let result = crate::credentials::delete_token().map(|()| match revoke {
                Ok(()) => "Signed out.".to_string(),
                Err(error) => format!(
                    "Signed out on this device, but the server could not revoke the session: {error}"
                ),
            });
            let _ = sender.send(Task::Logout(result));
            context.request_repaint();
        });
    }

    fn send_feedback(&mut self, context: &egui::Context) {
        let Some(token) = self.account.token.clone() else {
            return;
        };
        let message = self.account.feedback_message.trim().to_string();
        let length = message.chars().count();
        if !(10..=1500).contains(&length) {
            self.account.feedback_error =
                Some("The report must contain between 10 and 1500 characters.".into());
            return;
        }
        let report_type = if self.account.feedback_type == "other" {
            "other"
        } else {
            "bug"
        };
        self.account.feedback_busy = true;
        self.account.feedback_error = None;
        self.account.feedback_notice = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime
                        .block_on(crate::api::request(
                            reqwest::Method::POST,
                            super::API_BASE.to_string(),
                            "/me/issues".into(),
                            Some(token),
                            Some(serde_json::json!({
                                "type": report_type,
                                "message": message
                            })),
                        ))
                        .map(|_| ())
                });
            let _ = sender.send(Task::Feedback(result));
            context.request_repaint();
        });
    }

    fn sync_runners(&mut self, context: &egui::Context) {
        let Some(token) = self.account.token.clone() else {
            return;
        };
        self.start_runner_sync(token, context);
    }

    fn start_runner_sync(&mut self, token: String, context: &egui::Context) {
        self.account.runner_sync_busy = true;
        self.account.runner_sync_error = None;
        self.account.runner_sync_notice = None;
        self.runner_sync_started = true;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| runtime.block_on(sync_runner_presets(&token)))
                .map(Some);
            let _ = sender.send(Task::RunnerSync(result));
            context.request_repaint();
        });
    }

    fn auto_sync_runners(&mut self, context: &egui::Context) {
        if !self.runner_sync_enabled
            || self.runner_sync_settings_error.is_some()
            || self.account.runner_sync_busy
        {
            return;
        }
        self.account.runner_sync_busy = true;
        self.account.runner_sync_error = None;
        self.account.runner_sync_notice = None;
        self.runner_sync_started = true;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = crate::credentials::load_token().and_then(|token| match token {
                None => Ok(None),
                Some(token) => {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|error| error.to_string())?;
                    runtime.block_on(sync_runner_presets(&token)).map(Some)
                }
            });
            let _ = sender.send(Task::RunnerSync(result));
            context.request_repaint();
        });
    }

    pub(super) fn startup_sync(&mut self, context: &egui::Context) {
        self.auto_sync_runners(context);
    }

    pub(super) fn sync_runners_after_change(&mut self, context: &egui::Context) {
        self.auto_sync_runners(context);
    }

    fn set_runner_sync_enabled(&mut self, enabled: bool, context: &egui::Context) {
        match (RunnerSyncPreferences { enabled }).save() {
            Ok(()) => {
                self.runner_sync_enabled = enabled;
                self.runner_sync_settings_error = None;
                if enabled {
                    self.auto_sync_runners(context);
                } else {
                    self.account.runner_sync_notice =
                        Some("Automatic runner sync disabled.".into());
                }
            }
            Err(error) => self.account.runner_sync_error = Some(error),
        }
    }

    fn sync_library(&mut self, context: &egui::Context) {
        let Some(token) = self.account.token.clone() else {
            return;
        };
        self.account.library_sync_busy = true;
        self.account.library_sync_error = None;
        self.account.library_sync_notice = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(async {
                        let launchers = crate::launchers::scan_all();
                        let warnings = launchers
                            .iter()
                            .filter_map(|launcher| launcher.error.as_deref())
                            .collect::<Vec<_>>();
                        let (steam, other) = collect_library_sync_items(&launchers);
                        let mut synced = 0;
                        for (provider, items) in [("steam", steam), ("other", other)] {
                            if items.is_empty() {
                                continue;
                            }
                            let count = items.len();
                            let body = serde_json::json!({
                                "provider": provider,
                                "items": items,
                                "replace": false
                            });
                            if let Err(error) = crate::api::request(
                                reqwest::Method::PUT,
                                super::API_BASE.to_string(),
                                "/me/library".into(),
                                Some(token.clone()),
                                Some(body),
                            )
                            .await
                            {
                                return Err(if synced == 0 {
                                    error
                                } else {
                                    format!(
                                        "Synced {synced} games before another library failed: {error}"
                                    )
                                });
                            }
                            synced += count;
                        }
                        let warning = if warnings.is_empty() {
                            String::new()
                        } else {
                            format!(
                                " Some libraries could not be fully scanned: {}",
                                warnings.join("; ")
                            )
                        };
                        Ok(format!("Synced {synced} games to your account.{warning}"))
                    })
                });
            let _ = sender.send(Task::LibrarySync(result));
            context.request_repaint();
        });
    }

    fn load_backup(&mut self, token: &str, context: &egui::Context) {
        self.account.backup_loading = true;
        self.account.backup_error = None;
        let token = token.to_string();
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime
                        .block_on(crate::api::request(
                            reqwest::Method::GET,
                            super::API_BASE.to_string(),
                            "/me/backup".into(),
                            Some(token),
                            None,
                        ))
                        .and_then(|response| {
                            serde_json::from_value::<BackupResponse>(response)
                                .map_err(|error| format!("Invalid backup response: {error}"))
                        })
                        .map(|response| (response.data.is_some(), response.updated_at))
                });
            let _ = sender.send(Task::BackupStatus(result));
            context.request_repaint();
        });
    }

    fn save_backup(&mut self, context: &egui::Context) {
        let Some(token) = self.account.token.clone() else {
            return;
        };
        self.account.backup_busy = true;
        self.account.backup_error = None;
        self.account.backup_notice = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(async {
                        let profiles = crate::profiles::ProfileStore::load()?;
                        let matches = crate::matching::ManualLinks::load()?;
                        let custom_launchers = crate::custom::custom_list().await?;
                        let previous = crate::api::request(
                            reqwest::Method::GET,
                            super::API_BASE.to_string(),
                            "/me/backup".into(),
                            Some(token.clone()),
                            None,
                        )
                        .await?;
                        let previous: BackupResponse = serde_json::from_value(previous)
                            .map_err(|error| format!("Invalid backup response: {error}"))?;
                        let data = merge_native_backup_data(
                            previous.data,
                            &profiles,
                            &matches,
                            &custom_launchers,
                        )?;
                        crate::api::request(
                            reqwest::Method::PUT,
                            super::API_BASE.to_string(),
                            "/me/backup".into(),
                            Some(token),
                            Some(serde_json::json!({ "data": data })),
                        )
                        .await?;
                        let seconds = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_err(|error| error.to_string())?
                            .as_secs();
                        i64::try_from(seconds).map_err(|error| error.to_string())
                    })
                });
            let _ = sender.send(Task::BackupSaved(result));
            context.request_repaint();
        });
    }

    fn restore_backup(&mut self, context: &egui::Context) {
        let Some(token) = self.account.token.clone() else {
            return;
        };
        self.account.backup_busy = true;
        self.account.backup_error = None;
        self.account.backup_notice = None;
        self.account.backup_confirmation = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(async {
                        let response = crate::api::request(
                            reqwest::Method::GET,
                            super::API_BASE.to_string(),
                            "/me/backup".into(),
                            Some(token),
                            None,
                        )
                        .await?;
                        let response: BackupResponse = serde_json::from_value(response)
                            .map_err(|error| format!("Invalid backup response: {error}"))?;
                        let data = response
                            .data
                            .ok_or("There is no backup on your account.")?;
                        let snapshot: BackupSnapshot = serde_json::from_value(data)
                            .map_err(|error| format!("Invalid account backup: {error}"))?;
                        if snapshot.version != 1 {
                            return Err("This account backup version is not supported.".into());
                        }
                        if let Some(profiles) = &snapshot.native_profiles {
                            validate_backup_profiles(profiles)?;
                        }
                        let previous_profiles = snapshot
                            .native_profiles
                            .as_ref()
                            .map(|_| crate::profiles::ProfileStore::load())
                            .transpose()?;
                        let previous_matches = snapshot
                            .native_matches
                            .as_ref()
                            .map(|_| crate::matching::ManualLinks::load())
                            .transpose()?;
                        let mut profiles_saved = false;
                        if let Some(profiles) = &snapshot.native_profiles {
                            profiles.save()?;
                            profiles_saved = true;
                        }
                        if let Some(matches) = &snapshot.native_matches {
                            if let Err(error) = matches.save() {
                                return Err(if profiles_saved {
                                    match previous_profiles
                                        .as_ref()
                                        .ok_or("Missing profile rollback data.")?
                                        .save()
                                    {
                                        Ok(()) => error,
                                        Err(restore) => {
                                            format!("{error}; profile rollback failed: {restore}")
                                        }
                                    }
                                } else {
                                    error
                                });
                            }
                        }
                        if let Some(launchers) = snapshot.custom_launchers {
                            if let Err(error) =
                                crate::custom::restore_custom_launchers(launchers).await
                            {
                                let mut rollback_errors = Vec::new();
                                if profiles_saved {
                                    if let Err(restore) = previous_profiles
                                        .as_ref()
                                        .ok_or("Missing profile rollback data.")?
                                        .save()
                                    {
                                        rollback_errors.push(format!("profiles: {restore}"));
                                    }
                                }
                                if snapshot.native_matches.is_some() {
                                    if let Err(restore) = previous_matches
                                        .as_ref()
                                        .ok_or("Missing match rollback data.")?
                                        .save()
                                    {
                                        rollback_errors.push(format!("matches: {restore}"));
                                    }
                                }
                                return Err(if rollback_errors.is_empty() {
                                    error
                                } else {
                                    format!("{error}; rollback failed for {}", rollback_errors.join(", "))
                                });
                            }
                        }
                        let message = if snapshot.native_profiles.is_none()
                            && snapshot.native_matches.is_none()
                        {
                            "Backup restored. It contains no native profiles or matches, so those remain unchanged.".to_string()
                        } else {
                            "Backup restored.".to_string()
                        };
                        Ok(message)
                    })
                });
            let _ = sender.send(Task::BackupRestored(result));
            context.request_repaint();
        });
    }

    fn delete_backup(&mut self, context: &egui::Context) {
        let Some(token) = self.account.token.clone() else {
            return;
        };
        self.account.backup_busy = true;
        self.account.backup_error = None;
        self.account.backup_notice = None;
        self.account.backup_confirmation = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime
                        .block_on(crate::api::request(
                            reqwest::Method::DELETE,
                            super::API_BASE.to_string(),
                            "/me/backup".into(),
                            Some(token),
                            None,
                        ))
                        .map(|_| ())
                });
            let _ = sender.send(Task::BackupDeleted(result));
            context.request_repaint();
        });
    }

    fn load(&mut self, context: &egui::Context) {
        self.loading = true;
        self.error = None;
        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let result = crate::runner_migration::runner_storage_path();
            let _ = sender.send(Task::Loaded(result));
            context.request_repaint();
        });
    }

    fn change(&mut self, context: &egui::Context) {
        let path = self.path.trim().to_string();
        let move_contents = self.move_contents;
        let allow_flatpak = self.allow_flatpak;
        let sender = self.tx.clone();
        let context = context.clone();
        self.busy = true;
        self.confirmation = false;
        self.error = None;
        self.notice = None;
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime.block_on(crate::runner_migration::change_runner_storage(
                        path,
                        move_contents,
                        allow_flatpak,
                    ))
                });
            let _ = sender.send(Task::Changed(result));
            context.request_repaint();
        });
    }

    fn poll(&mut self) {
        while let Ok(task) = self.rx.try_recv() {
            match task {
                Task::Loaded(Ok(path)) => {
                    self.path = path;
                    self.loading = false;
                }
                Task::Loaded(Err(error)) => {
                    self.error = Some(error);
                    self.loading = false;
                }
                Task::Changed(Ok(result)) => {
                    self.path = result.path;
                    self.notice = Some(match result.backup {
                        Some(backup) => format!(
                            "Runner folder changed. Original backup: {backup}. Keep the old path link for existing launcher links."
                        ),
                        None => "Runner folder changed.".into(),
                    });
                    self.busy = false;
                }
                Task::Changed(Err(error)) => {
                    self.error = Some(error);
                    self.busy = false;
                }
                Task::AccountLoaded(result) => {
                    self.account.loaded = true;
                    self.account.loading = false;
                    match result {
                        Ok(Some(snapshot)) => {
                            self.account.token = Some(snapshot.token);
                            self.account.username = snapshot.username;
                            self.account.profile_error = snapshot.profile_error;
                        }
                        Ok(None) => {
                            self.account.token = None;
                            self.account.username = None;
                            self.account.profile_error = None;
                        }
                        Err(error) => self.account.error = Some(error),
                    }
                }
                Task::Login(result) => {
                    self.account.busy = false;
                    match result {
                        Ok(outcome) => {
                            self.runner_sync_started = false;
                            self.account.token = Some(outcome.token);
                            self.account.username = Some(outcome.username.clone());
                            self.account.email.clear();
                            self.account.password.clear();
                            self.account.totp.clear();
                            self.account.two_factor_required = false;
                            self.account.profile_error = None;
                            self.account.keyring_warning = outcome.keyring_warning;
                            self.account.notice =
                                Some(format!("Signed in as {}.", outcome.username));
                        }
                        Err(error) if error == "two_factor_required" => {
                            self.account.two_factor_required = true;
                            self.account.error =
                                Some("Enter your two-factor authentication code.".into());
                        }
                        Err(error) => self.account.error = Some(error),
                    }
                }
                Task::Logout(result) => {
                    self.account.busy = false;
                    match result {
                        Ok(notice) => {
                            self.runner_sync_started = false;
                            self.account.token = None;
                            self.account.username = None;
                            self.account.profile_error = None;
                            self.account.keyring_warning = None;
                            self.account.library_sync_error = None;
                            self.account.library_sync_notice = None;
                            self.account.backup_loaded = false;
                            self.account.backup_exists = false;
                            self.account.backup_updated_at = None;
                            self.account.backup_error = None;
                            self.account.backup_notice = None;
                            self.account.notice = Some(notice);
                        }
                        Err(error) => self.account.error = Some(error),
                    }
                }
                Task::Feedback(result) => {
                    self.account.feedback_busy = false;
                    match result {
                        Ok(()) => {
                            self.account.feedback_message.clear();
                            self.account.feedback_notice = Some("Report sent. Thank you.".into());
                        }
                        Err(error) => self.account.feedback_error = Some(error),
                    }
                }
                Task::RunnerSync(result) => {
                    self.account.runner_sync_busy = false;
                    match result {
                        Ok(Some(notice)) => self.account.runner_sync_notice = Some(notice),
                        Ok(None) => self.runner_sync_started = false,
                        Err(error) => self.account.runner_sync_error = Some(error),
                    }
                }
                Task::LibrarySync(result) => {
                    self.account.library_sync_busy = false;
                    match result {
                        Ok(notice) => self.account.library_sync_notice = Some(notice),
                        Err(error) => self.account.library_sync_error = Some(error),
                    }
                }
                Task::BackupStatus(result) => {
                    self.account.backup_loading = false;
                    self.account.backup_loaded = true;
                    match result {
                        Ok((exists, updated_at)) => {
                            self.account.backup_exists = exists;
                            self.account.backup_updated_at = updated_at;
                        }
                        Err(error) => self.account.backup_error = Some(error),
                    }
                }
                Task::BackupSaved(result) => {
                    self.account.backup_busy = false;
                    match result {
                        Ok(updated_at) => {
                            self.account.backup_loaded = true;
                            self.account.backup_exists = true;
                            self.account.backup_updated_at = Some(updated_at);
                            self.account.backup_notice =
                                Some("Backup saved to your account.".into());
                        }
                        Err(error) => self.account.backup_error = Some(error),
                    }
                }
                Task::BackupRestored(result) => {
                    self.account.backup_busy = false;
                    match result {
                        Ok(notice) => {
                            self.account.backup_restored = true;
                            self.account.backup_notice = Some(notice);
                        }
                        Err(error) => self.account.backup_error = Some(error),
                    }
                }
                Task::BackupDeleted(result) => {
                    self.account.backup_busy = false;
                    match result {
                        Ok(()) => {
                            self.account.backup_exists = false;
                            self.account.backup_updated_at = None;
                            self.account.backup_notice = Some("Account backup deleted.".into());
                        }
                        Err(error) => self.account.backup_error = Some(error),
                    }
                }
            }
        }
    }
}

fn runner_preset(name: &str) -> Option<(String, String)> {
    const SOURCES: &[(&[&str], &str)] = &[
        (&["ge-proton"], "GE-Proton"),
        (&["proton-cachyos", "protoncachyos"], "Proton-CachyOS"),
        (&["umu-proton"], "UMU-Proton"),
        (&["proton-sarek", "protonsarek"], "Proton-Sarek"),
        (&["wine-ge-custom", "wine-ge"], "Wine-GE"),
        (&["wine-lutris", "lutris"], "Wine-Lutris"),
        (&["wine-bottles"], "Wine-Bottles"),
        (&["soda"], "Wine-Bottles"),
        (&["wine-"], "Wine"),
        (&["dxvk"], "DXVK"),
        (&["vkd3d-proton"], "VKD3D-Proton"),
    ];
    let lower = name.to_ascii_lowercase();
    for (prefixes, source) in SOURCES {
        let Some(prefix) = prefixes.iter().find(|prefix| lower.starts_with(**prefix)) else {
            continue;
        };
        if *source == "Wine"
            && !lower
                .as_bytes()
                .get(prefix.len())
                .is_some_and(u8::is_ascii_digit)
        {
            continue;
        }
        let version = name
            .get(prefix.len()..)?
            .trim_start_matches(|character| matches!(character, '-' | '_' | ' '))
            .trim();
        if !version.is_empty() {
            return Some(((*source).into(), version.into()));
        }
    }
    None
}

async fn sync_runner_presets(token: &str) -> Result<String, String> {
    let dirs = crate::runners::list_runners().await?;
    let mut seen = HashSet::new();
    let mut presets = Vec::new();
    for dir in dirs {
        for runner in dir.runners {
            if let Some((source, version)) = runner_preset(&runner.name) {
                if seen.insert((source.clone(), version.clone())) {
                    presets.push(serde_json::json!({
                        "runner": source,
                        "version": version
                    }));
                }
            }
        }
    }
    let count = presets.len();
    crate::api::request(
        reqwest::Method::PUT,
        super::API_BASE.to_string(),
        "/me/runners".into(),
        Some(token.to_string()),
        Some(serde_json::json!({ "runners": presets })),
    )
    .await?;
    Ok(format!("Synced {count} installed runner versions."))
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LibrarySyncItem {
    #[serde(rename = "ref")]
    reference: String,
    title: String,
    minutes: u32,
    last_played: i64,
}

fn collect_library_sync_items(
    launchers: &[crate::launchers::LauncherInfo],
) -> (Vec<LibrarySyncItem>, Vec<LibrarySyncItem>) {
    let mut steam = Vec::new();
    let mut other: BTreeMap<String, LibrarySyncItem> = BTreeMap::new();
    for launcher in launchers {
        for game in &launcher.games {
            if launcher.kind == "steam" && !game.nonsteam {
                steam.push(LibrarySyncItem {
                    reference: game.id.clone(),
                    title: game.title.clone(),
                    minutes: game.playtime,
                    last_played: game.last_played,
                });
            }

            let include_as_other = if launcher.kind == "steam" {
                game.nonsteam && !game.title.is_empty()
            } else {
                !game.nonsteam && !game.title.is_empty()
            };
            if !include_as_other {
                continue;
            }
            let key = game.title.to_lowercase();
            let item = LibrarySyncItem {
                reference: format!("{}:{}", launcher.kind, game.id),
                title: game.title.clone(),
                minutes: game.playtime,
                last_played: game.last_played,
            };
            if let Some(previous) = other.get_mut(&key) {
                let minutes = previous.minutes.max(item.minutes);
                let last_played = previous.last_played.max(item.last_played);
                *previous = item;
                previous.minutes = minutes;
                previous.last_played = last_played;
            } else {
                other.insert(key, item);
            }
        }
    }
    (steam, other.into_values().collect())
}

pub(super) fn page(app: &mut NativeApp, ui: &mut egui::Ui) {
    let context = ui.ctx().clone();
    app.settings.poll();
    if let Some(token) = app.settings.account.token.clone() {
        if !app.settings.account.backup_loaded && !app.settings.account.backup_loading {
            app.settings.load_backup(&token, &context);
        }
    }
    if app.settings.account.backup_restored {
        app.settings.account.backup_restored = false;
        match crate::profiles::ProfileStore::load() {
            Ok(profiles) => {
                app.profiles = profiles;
                app.profile_error = None;
                if app
                    .selected_profile
                    .as_ref()
                    .is_some_and(|id| app.profiles.profile(id).is_none())
                {
                    app.selected_profile = None;
                }
            }
            Err(error) => app.settings.account.backup_error = Some(error),
        }
        match crate::matching::ManualLinks::load() {
            Ok(links) => {
                app.manual_links = links;
                app.matching_error = None;
            }
            Err(error) => app.settings.account.backup_error = Some(error),
        }
        app.match_results.clear();
        app.reload_home();
    }
    let state = &mut app.settings;
    if !state.account.loaded && !state.account.loading {
        state.load_account(&context);
    }
    if state.account.token.is_some() && state.runner_sync_enabled && !state.runner_sync_started {
        state.auto_sync_runners(&context);
    }
    if state.path.is_empty() && !state.loading && !state.busy && state.error.is_none() {
        state.load(&context);
    }

    ui.add_space(16.0);
    ui.heading(
        RichText::new("Settings")
            .size(28.0)
            .strong()
            .color(Color32::WHITE),
    );
    ui.label(
        RichText::new("Configure where PenguinDB stores shared runners.")
            .size(13.0)
            .color(MUTED),
    );
    ui.add_space(14.0);
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.label(RichText::new("PenguinDB account").strong().color(Color32::WHITE));
            ui.label(
                RichText::new("The session token is kept in the Linux system keyring, not in an app settings file.")
                    .size(11.0)
                    .color(MUTED),
            );
            let mut runner_sync_enabled = state.runner_sync_enabled;
            if ui
                .checkbox(
                    &mut runner_sync_enabled,
                    "Automatically sync installed runners to my account",
                )
                .changed()
            {
                state.set_runner_sync_enabled(runner_sync_enabled, &context);
            }
            if let Some(error) = &state.runner_sync_settings_error {
                ui.label(RichText::new(error).color(Color32::LIGHT_RED));
            }
            if state.account.loading {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Checking saved account…");
                });
            } else if state.account.token.is_some() {
                ui.add_space(6.0);
                ui.label(format!(
                    "Signed in{}.",
                    state
                        .account
                        .username
                        .as_deref()
                        .map_or_else(String::new, |name| format!(" as {name}"))
                ));
                if let Some(error) = &state.account.profile_error {
                    ui.label(
                        RichText::new(format!("Could not verify the saved session: {error}"))
                            .color(Color32::LIGHT_RED),
                    );
                }
                if let Some(warning) = &state.account.keyring_warning {
                    ui.label(
                        RichText::new(format!(
                            "This session will not persist after closing the app: {warning}"
                        ))
                        .color(Color32::from_rgb(252, 211, 77)),
                    );
                }
                if ui
                    .add_enabled(
                        !state.account.busy
                            && !state.account.runner_sync_busy
                            && !state.account.library_sync_busy,
                        egui::Button::new("Sync installed runners to my account"),
                    )
                    .clicked()
                {
                    state.sync_runners(&context);
                }
                if state.account.runner_sync_busy {
                    ui.label(RichText::new("Syncing runners…").color(MUTED));
                }
                if let Some(error) = &state.account.runner_sync_error {
                    ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                }
                if let Some(notice) = &state.account.runner_sync_notice {
                    ui.label(RichText::new(notice).color(Color32::from_rgb(110, 231, 183)));
                }
                ui.label(
                    RichText::new("Library sync sends game IDs, titles, playtime and last-played times to your account, not game files.")
                        .size(11.0)
                        .color(MUTED),
                );
                if ui
                    .add_enabled(
                        !state.account.busy
                            && !state.account.runner_sync_busy
                            && !state.account.library_sync_busy,
                        egui::Button::new("Sync local game libraries to my account"),
                    )
                    .clicked()
                {
                    state.sync_library(&context);
                }
                if state.account.library_sync_busy {
                    ui.label(RichText::new("Scanning and syncing game libraries…").color(MUTED));
                }
                if let Some(error) = &state.account.library_sync_error {
                    ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                }
                if let Some(notice) = &state.account.library_sync_notice {
                    ui.label(RichText::new(notice).color(Color32::from_rgb(110, 231, 183)));
                }
                if ui
                    .add_enabled(
                        !state.account.busy
                            && !state.account.runner_sync_busy
                            && !state.account.library_sync_busy,
                        egui::Button::new("Sign out"),
                    )
                    .clicked()
                {
                    state.logout(&context);
                }
            } else {
                ui.add_space(6.0);
                ui.label(RichText::new("Sign in").strong().color(Color32::WHITE));
                ui.add_enabled_ui(!state.account.busy, |ui| {
                    ui.label(RichText::new("E-mail").color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.account.email)
                            .desired_width(f32::INFINITY)
                            .hint_text("name@example.com"),
                    );
                    ui.label(RichText::new("Password").color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.account.password)
                            .desired_width(f32::INFINITY)
                            .password(true),
                    );
                    if state.account.two_factor_required {
                        ui.label(RichText::new("Two-factor code").color(MUTED));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.account.totp)
                                .desired_width(f32::INFINITY)
                                .hint_text("123456"),
                        );
                    }
                });
                if state.account.busy {
                    ui.add_space(5.0);
                    ui.label(RichText::new("Signing in…").color(MUTED));
                }
                if ui
                    .add_enabled(
                        !state.account.busy && !state.account.email.trim().is_empty(),
                        egui::Button::new("Sign in").fill(PURPLE),
                    )
                    .clicked()
                {
                    state.login(&context);
                }
            }
            if let Some(error) = &state.account.error {
                ui.add_space(5.0);
                ui.label(RichText::new(error).color(Color32::LIGHT_RED));
            }
            if let Some(notice) = &state.account.notice {
                ui.add_space(5.0);
                ui.label(RichText::new(notice).color(Color32::from_rgb(110, 231, 183)));
            }
        });

    if state.account.token.is_some() {
        ui.add_space(10.0);
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.label(RichText::new("Backup to your account").strong().color(Color32::WHITE));
                ui.label(
                    RichText::new("Backs up native environment profiles, including their variables and wrappers, game assignments, manual matches and custom launchers. Updated webview backups also import web profiles and multiple manual matches; first use Settings > Back up now in the webview app. Session tokens and playtime are not included.")
                        .size(11.0)
                        .color(MUTED),
                );
                if state.account.backup_loading {
                    ui.label(RichText::new("Checking account backup…").color(MUTED));
                } else if state.account.backup_exists {
                    ui.label(
                        RichText::new(format!(
                            "Backup available{}.",
                            state.account.backup_updated_at.map_or_else(
                                String::new,
                                |timestamp| format!(" (updated at Unix time {timestamp})")
                            )
                        ))
                        .color(MUTED),
                    );
                } else if state.account.backup_loaded {
                    ui.label(RichText::new("No account backup yet.").color(MUTED));
                }
                if let Some(error) = &state.account.backup_error {
                    ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                }
                if let Some(notice) = &state.account.backup_notice {
                    ui.label(RichText::new(notice).color(Color32::from_rgb(110, 231, 183)));
                }
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !state.account.backup_busy,
                            egui::Button::new("Back up now").fill(PURPLE),
                        )
                        .clicked()
                    {
                        state.save_backup(&context);
                    }
                    if ui
                        .add_enabled(
                            state.account.backup_exists && !state.account.backup_busy,
                            egui::Button::new("Restore from backup"),
                        )
                        .clicked()
                    {
                        state.account.backup_confirmation = Some(BackupAction::Restore);
                    }
                    if ui
                        .add_enabled(
                            state.account.backup_exists && !state.account.backup_busy,
                            egui::Button::new("Delete backup"),
                        )
                        .clicked()
                    {
                        state.account.backup_confirmation = Some(BackupAction::Delete);
                    }
                    if state.account.backup_busy {
                        ui.spinner();
                    }
                });
            });

        if let Some(action) = state.account.backup_confirmation {
            let mut confirm = false;
            let mut cancel = false;
            egui::Window::new(match action {
                BackupAction::Restore => "Restore account backup?",
                BackupAction::Delete => "Delete account backup?",
            })
            .collapsible(false)
            .resizable(false)
            .show(&context, |ui| {
                ui.label(match action {
                    BackupAction::Restore => "Replace native profiles and manual matches from the backup. Custom launchers with matching IDs are replaced; other launchers are kept.",
                    BackupAction::Delete => "Delete the saved backup from your PenguinDB account?",
                });
                ui.horizontal(|ui| {
                    if ui.button("Confirm").clicked() {
                        confirm = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
            if confirm {
                match action {
                    BackupAction::Restore => state.restore_backup(&context),
                    BackupAction::Delete => state.delete_backup(&context),
                }
            } else if cancel {
                state.account.backup_confirmation = None;
            }
        }

        ui.add_space(10.0);
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.label(RichText::new("Report a problem").strong().color(Color32::WHITE));
                ui.label(
                    RichText::new("Send feedback to the PenguinDB team. The message is sent with your signed-in account.")
                        .size(11.0)
                        .color(MUTED),
                );
                egui::ComboBox::from_id_salt("native-feedback-type")
                    .selected_text(if state.account.feedback_type == "other" {
                        "Other"
                    } else {
                        "Bug in the app"
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut state.account.feedback_type,
                            "bug".into(),
                            "Bug in the app",
                        );
                        ui.selectable_value(
                            &mut state.account.feedback_type,
                            "other".into(),
                            "Other",
                        );
                    });
                ui.add(
                    egui::TextEdit::multiline(&mut state.account.feedback_message)
                        .desired_width(f32::INFINITY)
                        .desired_rows(4)
                        .hint_text("What happened? What did you expect?"),
                );
                if let Some(error) = &state.account.feedback_error {
                    ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                }
                if let Some(notice) = &state.account.feedback_notice {
                    ui.label(RichText::new(notice).color(Color32::from_rgb(110, 231, 183)));
                }
                if state.account.feedback_busy {
                    ui.label(RichText::new("Sending report…").color(MUTED));
                }
                if ui
                    .add_enabled(
                        !state.account.feedback_busy
                            && !state.account.busy
                            && !state.account.feedback_message.trim().is_empty(),
                        egui::Button::new("Send report").fill(PURPLE),
                    )
                    .clicked()
                {
                    state.send_feedback(&context);
                }
            });
    }

    ui.add_space(10.0);
    let cache_stats = crate::api::cache_stats();
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new("API cache").strong().color(Color32::WHITE));
            ui.label(
                RichText::new("Public game, report and runner data is cached for one hour. Expired entries can be used when the API is offline; signed-in account requests are not cached.")
                    .size(11.0)
                    .color(MUTED),
            );
            match &cache_stats {
                Ok(stats) => {
                    ui.label(
                        RichText::new(format!(
                            "{} entries · {} KB",
                            stats.entries,
                            stats.bytes / 1024
                        ))
                        .color(MUTED),
                    );
                    if let Some(error) = &stats.error {
                        ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                    }
                }
                Err(error) => {
                    ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                }
            }
            if ui.button("Clear API cache").clicked() {
                match crate::api::clear_cache() {
                    Ok(()) => {
                        ui.label(
                            RichText::new("API cache cleared.").color(Color32::from_rgb(110, 231, 183)),
                        );
                    }
                    Err(error) => {
                        ui.label(RichText::new(error).color(Color32::LIGHT_RED));
                    }
                }
            }
        });

    ui.add_space(10.0);
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.label(RichText::new("Shared runner folder").strong().color(Color32::WHITE));
            ui.label(
                RichText::new("Choose an absolute path. Moving keeps a backup and replaces the old path with a link for existing launchers.")
                    .size(11.0)
                    .color(MUTED),
            );
            ui.add_space(8.0);
            ui.add_enabled_ui(!state.busy && !state.loading, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.path)
                        .desired_width(f32::INFINITY)
                        .hint_text("/home/user/.local/share/penguindb/runners"),
                );
                ui.checkbox(&mut state.move_contents, "Move existing contents");
                ui.checkbox(
                    &mut state.allow_flatpak,
                    "Grant detected Flatpak launchers read-only access",
                );
            });
            if state.loading {
                ui.add_space(6.0);
                ui.label(RichText::new("Loading current folder…").color(MUTED));
            }
            if state.busy {
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Changing the runner folder. Keep PenguinDB open…")
                        .color(MUTED),
                );
            }
            if let Some(error) = &state.error {
                ui.add_space(6.0);
                ui.label(RichText::new(error).color(Color32::LIGHT_RED));
            }
            if let Some(notice) = &state.notice {
                ui.add_space(6.0);
                ui.label(RichText::new(notice).color(Color32::from_rgb(110, 231, 183)));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !state.path.trim().is_empty()
                            && !state.loading
                            && !state.busy,
                        egui::Button::new("Change folder").fill(PURPLE),
                    )
                    .clicked()
                {
                    state.confirmation = true;
                }
                if ui
                    .add_enabled(!state.loading && !state.busy, egui::Button::new("Reload"))
                    .clicked()
                {
                    state.load(&context);
                }
            });
        });

    if state.confirmation {
        egui::Window::new("Confirm runner folder change")
            .collapsible(false)
            .resizable(false)
            .show(&context, |ui| {
                ui.label(format!("Change the shared runner folder to {}?", state.path.trim()));
                ui.add_space(6.0);
                ui.label(
                    RichText::new(if state.move_contents {
                        "Existing runners will be copied and verified; the original folder will be kept as a backup."
                    } else {
                        "This works only if the current folder contains no runners."
                    })
                    .size(11.0)
                    .color(MUTED),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Confirm").clicked() {
                        state.change(&context);
                    }
                    if ui.button("Cancel").clicked() {
                        state.confirmation = false;
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_backup_can_be_read_from_the_web_version() {
        let snapshot: BackupSnapshot = serde_json::from_value(serde_json::json!({
            "version": 1,
            "local": {"penguindb.profiles": "[]"},
            "customLaunchers": []
        }))
        .unwrap();
        assert_eq!(snapshot.version, 1);
        assert!(snapshot.native_profiles.is_none());
        assert!(snapshot.native_matches.is_none());
        assert_eq!(snapshot.custom_launchers.unwrap().len(), 0);
    }

    #[test]
    fn account_backup_updates_preserve_web_data_and_future_fields() {
        let previous = serde_json::json!({
            "version": 1,
            "local": {"penguindb.profiles": "[{\"id\":\"web-profile\"}]"},
            "webExtension": {"keep": true}
        });
        let data = merge_native_backup_data(
            Some(previous),
            &crate::profiles::ProfileStore::default(),
            &crate::matching::ManualLinks::default(),
            &[],
        )
        .unwrap();
        assert_eq!(
            data["local"]["penguindb.profiles"],
            "[{\"id\":\"web-profile\"}]"
        );
        assert_eq!(data["webExtension"]["keep"], true);
        assert_eq!(data["version"], 1);
        assert!(data["nativeProfiles"].is_object());
        assert!(data["nativeMatches"].is_object());
    }

    #[test]
    fn account_backup_rejects_invalid_native_profiles() {
        let profiles: crate::profiles::ProfileStore = serde_json::from_value(serde_json::json!({
            "profiles": [{
                "id": "../unsafe",
                "name": "Bad profile",
                "environment": "",
                "wrappers": "",
                "arguments": ""
            }],
            "assignments": {}
        }))
        .unwrap();
        assert!(validate_backup_profiles(&profiles).is_err());
    }

    #[test]
    fn maps_runner_folder_names_to_account_presets() {
        assert_eq!(
            runner_preset("GE-Proton10-10"),
            Some(("GE-Proton".into(), "10-10".into()))
        );
        assert_eq!(
            runner_preset("wine-ge-custom-8-26"),
            Some(("Wine-GE".into(), "8-26".into()))
        );
        assert_eq!(
            runner_preset("wine-10.0"),
            Some(("Wine".into(), "10.0".into()))
        );
        assert_eq!(runner_preset("wine-lutris"), None);
        assert_eq!(runner_preset("unrecognized-runner"), None);
    }

    #[test]
    fn sync_library_items_match_web_providers_and_deduplicate_other_titles() {
        let launchers = vec![
            crate::launchers::LauncherInfo {
                kind: "steam".into(),
                name: "Steam".into(),
                root: None,
                flatpak: false,
                games: vec![
                    library_game("42", "Steam title", false, 20, 10),
                    library_game("shortcut", "Common game", true, 30, 20),
                ],
                error: None,
            },
            crate::launchers::LauncherInfo {
                kind: "lutris".into(),
                name: "Lutris".into(),
                root: None,
                flatpak: false,
                games: vec![
                    library_game("lutris-id", "COMMON GAME", false, 55, 50),
                    library_game("blank", "", false, 100, 100),
                ],
                error: None,
            },
        ];

        let (steam, other) = collect_library_sync_items(&launchers);
        assert_eq!(steam.len(), 1);
        assert_eq!(steam[0].reference, "42");
        assert_eq!(other.len(), 1);
        assert_eq!(other[0].reference, "lutris:lutris-id");
        assert_eq!(other[0].minutes, 55);
        assert_eq!(other[0].last_played, 50);
        let serialized = serde_json::to_value(&other[0]).unwrap();
        assert_eq!(serialized["ref"], "lutris:lutris-id");
        assert_eq!(serialized["lastPlayed"], 50);
    }

    fn library_game(
        id: &str,
        title: &str,
        nonsteam: bool,
        playtime: u32,
        last_played: i64,
    ) -> crate::launchers::LibraryGame {
        crate::launchers::LibraryGame {
            id: id.into(),
            title: title.into(),
            installed: false,
            cover: None,
            nonsteam,
            playtime,
            last_played,
        }
    }
}

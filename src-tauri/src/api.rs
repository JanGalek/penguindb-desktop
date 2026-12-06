use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const USER_AGENT: &str = concat!("PenguinDB-Desktop/", env!("CARGO_PKG_VERSION"));
const CACHE_TTL_MS: u64 = 60 * 60 * 1000;

#[derive(Deserialize, Serialize)]
struct CacheEntry {
    saved_at_ms: u64,
    value: Value,
}

#[derive(Deserialize, Serialize)]
struct CacheFile {
    version: u8,
    entries: BTreeMap<String, CacheEntry>,
}

#[derive(Serialize)]
struct CacheFileRef<'a> {
    version: u8,
    entries: &'a BTreeMap<String, CacheEntry>,
}

#[derive(Default)]
struct ApiCache {
    entries: BTreeMap<String, CacheEntry>,
    path: Option<PathBuf>,
    error: Option<String>,
}

#[cfg(feature = "native-ui")]
pub(crate) struct CacheStats {
    pub entries: usize,
    pub bytes: usize,
    pub error: Option<String>,
}

static API_CACHE: OnceLock<Mutex<ApiCache>> = OnceLock::new();

fn cache_path() -> Result<PathBuf, String> {
    let xdg_cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute());
    let home_cache = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|home| home.join(".cache"));
    let root = xdg_cache
        .or(home_cache)
        .ok_or("Could not resolve a cache directory from XDG_CACHE_HOME or HOME")?;
    Ok(root.join("penguindb-desktop").join("api-cache.json"))
}

impl ApiCache {
    fn load() -> Self {
        let path = match cache_path() {
            Ok(path) => path,
            Err(error) => {
                return Self {
                    error: Some(error),
                    ..Self::default()
                };
            }
        };
        Self::load_from(path)
    }

    fn load_from(path: PathBuf) -> Self {
        match std::fs::read(&path) {
            Ok(data) => match serde_json::from_slice::<CacheFile>(&data) {
                Ok(file) if file.version == 1 => Self {
                    entries: file.entries,
                    path: Some(path),
                    error: None,
                },
                Ok(file) => Self {
                    path: Some(path.clone()),
                    error: Some(format!(
                        "Unsupported API cache version {} in {}",
                        file.version,
                        path.display()
                    )),
                    ..Self::default()
                },
                Err(error) => Self {
                    path: Some(path.clone()),
                    error: Some(format!("Cannot read API cache {}: {error}", path.display())),
                    ..Self::default()
                },
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self {
                path: Some(path),
                ..Self::default()
            },
            Err(error) => Self {
                path: Some(path.clone()),
                error: Some(format!("Cannot read API cache {}: {error}", path.display())),
                ..Self::default()
            },
        }
    }

    fn get(&self, key: &str, now_ms: u64, stale: bool) -> Option<Value> {
        let entry = self.entries.get(key)?;
        (stale || now_ms.saturating_sub(entry.saved_at_ms) < CACHE_TTL_MS)
            .then(|| entry.value.clone())
    }

    fn insert(&mut self, key: String, value: Value, now_ms: u64) -> Result<(), String> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        self.entries.insert(
            key,
            CacheEntry {
                saved_at_ms: now_ms,
                value,
            },
        );
        self.persist()
    }

    fn persist(&mut self) -> Result<(), String> {
        let result = (|| {
            let path = self
                .path
                .as_ref()
                .ok_or_else(|| "API cache path is unavailable".to_string())?;
            let parent = path
                .parent()
                .ok_or_else(|| "Invalid API cache path".to_string())?;
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("Cannot create API cache directory: {error}"))?;
            let data = serde_json::to_vec(&CacheFileRef {
                version: 1,
                entries: &self.entries,
            })
            .map_err(|error| format!("Cannot encode API cache: {error}"))?;
            let temporary = path.with_extension("json.tmp");
            std::fs::write(&temporary, data).map_err(|error| {
                format!("Cannot write API cache {}: {error}", temporary.display())
            })?;
            std::fs::rename(&temporary, path)
                .map_err(|error| format!("Cannot replace API cache {}: {error}", path.display()))
        })();
        if let Err(error) = &result {
            self.error = Some(error.clone());
        }
        result
    }

    #[cfg(feature = "native-ui")]
    fn stats(&self) -> Result<CacheStats, String> {
        let bytes = serde_json::to_vec(&CacheFileRef {
            version: 1,
            entries: &self.entries,
        })
        .map_err(|error| format!("Cannot measure API cache: {error}"))?
        .len();
        Ok(CacheStats {
            entries: self.entries.len(),
            bytes,
            error: self.error.clone(),
        })
    }

    #[cfg(feature = "native-ui")]
    fn clear(&mut self) -> Result<(), String> {
        let path = self
            .path
            .as_ref()
            .ok_or_else(|| "API cache path is unavailable".to_string())?;
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                let message = format!("Cannot remove API cache {}: {error}", path.display());
                self.error = Some(message.clone());
                return Err(message);
            }
        }
        self.entries.clear();
        self.error = None;
        Ok(())
    }
}

fn cache_lock() -> Result<MutexGuard<'static, ApiCache>, String> {
    API_CACHE
        .get_or_init(|| Mutex::new(ApiCache::load()))
        .lock()
        .map_err(|error| format!("API cache is unavailable: {error}"))
}

fn now_ms() -> Result<u64, String> {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("System clock is before UNIX epoch: {error}"))?
        .as_millis();
    u64::try_from(millis).map_err(|error| format!("System clock value is out of range: {error}"))
}

fn cache_key(
    method: &reqwest::Method,
    token: Option<&str>,
    base: &str,
    path: &str,
) -> Option<String> {
    (method == reqwest::Method::GET && token.is_none_or(str::is_empty))
        .then(|| format!("{base}{path}"))
}

fn cached_value(key: &str, stale: bool) -> Result<Option<Value>, String> {
    let now = now_ms()?;
    Ok(cache_lock()?.get(key, now, stale))
}

#[cfg(feature = "native-ui")]
pub(crate) fn cache_stats() -> Result<CacheStats, String> {
    cache_lock()?.stats()
}

#[cfg(feature = "native-ui")]
pub(crate) fn clear_cache() -> Result<(), String> {
    cache_lock()?.clear()
}

/// Sends a request to `<base>/api/v1<path>` and returns the decoded JSON.
/// Only public GET responses are cached; expired responses remain available offline.
pub(crate) async fn request(
    method: reqwest::Method,
    base: String,
    path: String,
    token: Option<String>,
    body: Option<Value>,
) -> Result<Value, String> {
    let base = base.trim().trim_end_matches('/').to_string();
    if !(base.starts_with("https://") || base.starts_with("http://")) {
        return Err("The API address must start with http:// or https://".into());
    }
    if !path.starts_with('/') {
        return Err("Invalid API path".into());
    }

    let key = cache_key(&method, token.as_deref(), &base, &path);
    if let Some(key) = &key {
        if let Some(value) = cached_value(key, false)? {
            return Ok(value);
        }
    }

    let result = request_uncached(method, base, path, token, body).await;
    match result {
        Ok(value) => {
            if let Some(key) = key {
                let timestamp = now_ms()?;
                let _ = cache_lock()?.insert(key, value.clone(), timestamp);
            }
            Ok(value)
        }
        Err(error) => {
            if let Some(key) = key {
                if let Some(value) = cached_value(&key, true)? {
                    return Ok(value);
                }
            }
            Err(error)
        }
    }
}

async fn request_uncached(
    method: reqwest::Method,
    base: String,
    path: String,
    token: Option<String>,
    body: Option<Value>,
) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    let mut request = client
        .request(method, format!("{base}/api/v1{path}"))
        .header("Accept", "application/json");
    if let Some(token) = token.filter(|t| !t.is_empty()) {
        request = request.bearer_auth(token);
    }
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request
        .send()
        .await
        .map_err(|e| format!("Cannot reach the API: {e}"))?;

    let status = response.status();
    let body: Value = response
        .json()
        .await
        .map_err(|e| format!("Invalid API response: {e}"))?;
    if !status.is_success() {
        if body.get("twoFactorRequired").and_then(Value::as_bool) == Some(true) {
            return Err("two_factor_required".into());
        }
        let message = body
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Request failed");
        return Err(format!("{message} ({})", status.as_u16()));
    }
    Ok(body)
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
#[cfg(feature = "tauri-app")]
pub async fn api_get(base: String, path: String, token: Option<String>) -> Result<Value, String> {
    request(reqwest::Method::GET, base, path, token, None).await
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
#[cfg(feature = "tauri-app")]
pub async fn api_put(
    base: String,
    path: String,
    token: Option<String>,
    body: Option<Value>,
) -> Result<Value, String> {
    request(reqwest::Method::PUT, base, path, token, body).await
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
#[cfg(feature = "tauri-app")]
pub async fn api_post(
    base: String,
    path: String,
    token: Option<String>,
    body: Option<Value>,
) -> Result<Value, String> {
    request(reqwest::Method::POST, base, path, token, body).await
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
#[cfg(feature = "tauri-app")]
pub async fn api_delete(
    base: String,
    path: String,
    token: Option<String>,
) -> Result<Value, String> {
    request(reqwest::Method::DELETE, base, path, token, None).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_serves_fresh_values_and_keeps_expired_values_for_offline_use() {
        let key = "https://example.test/api/v1/games";
        let cache = ApiCache {
            entries: BTreeMap::from([(
                key.into(),
                CacheEntry {
                    saved_at_ms: 10,
                    value: serde_json::json!({"games": []}),
                },
            )]),
            ..ApiCache::default()
        };
        assert_eq!(
            cache.get(key, 10 + CACHE_TTL_MS - 1, false),
            Some(serde_json::json!({"games": []}))
        );
        assert_eq!(cache.get(key, 10 + CACHE_TTL_MS, false), None);
        assert_eq!(
            cache.get(key, 10 + CACHE_TTL_MS, true),
            Some(serde_json::json!({"games": []}))
        );
    }

    #[test]
    fn only_unauthenticated_get_requests_are_cached() {
        assert!(cache_key(
            &reqwest::Method::GET,
            None,
            "https://example.test",
            "/games"
        )
        .is_some());
        assert!(cache_key(
            &reqwest::Method::GET,
            Some("token"),
            "https://example.test",
            "/me"
        )
        .is_none());
        assert!(cache_key(
            &reqwest::Method::POST,
            None,
            "https://example.test",
            "/games"
        )
        .is_none());
    }

    #[test]
    fn cache_entries_persist_and_can_be_cleared() {
        let folder = std::env::temp_dir().join(format!(
            "penguindb-api-cache-test-{}-{}",
            std::process::id(),
            now_ms().unwrap()
        ));
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("api-cache.json");
        let key = "https://example.test/api/v1/games";
        let value = serde_json::json!({"games": []});
        let mut cache = ApiCache {
            path: Some(path.clone()),
            ..ApiCache::default()
        };
        cache
            .insert(key.into(), value.clone(), now_ms().unwrap())
            .unwrap();

        let mut loaded = ApiCache::load_from(path);
        assert_eq!(loaded.get(key, now_ms().unwrap(), false), Some(value));
        loaded.clear().unwrap();
        assert_eq!(loaded.entries.len(), 0);
        std::fs::remove_dir(folder).unwrap();
    }
}

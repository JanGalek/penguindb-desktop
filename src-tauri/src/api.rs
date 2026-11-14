use serde_json::Value;

const USER_AGENT: &str = concat!("PenguinDB-Desktop/", env!("CARGO_PKG_VERSION"));

/// Performs a GET request against `<base>/api/v1<path>` and returns the decoded JSON.
/// Requests go through Rust so the webview is not bound by CORS.
#[tauri::command]
pub async fn api_get(base: String, path: String) -> Result<Value, String> {
    let base = base.trim().trim_end_matches('/');
    if !(base.starts_with("https://") || base.starts_with("http://")) {
        return Err("The API address must start with http:// or https://".into());
    }
    if !path.starts_with('/') {
        return Err("Invalid API path".into());
    }

    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    let response = client
        .get(format!("{base}/api/v1{path}"))
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("Cannot reach the API: {e}"))?;

    let status = response.status();
    let body: Value = response.json().await.map_err(|e| format!("Invalid API response: {e}"))?;
    if !status.is_success() {
        let message = body.get("error").and_then(Value::as_str).unwrap_or("Request failed");
        return Err(format!("{message} ({})", status.as_u16()));
    }
    Ok(body)
}

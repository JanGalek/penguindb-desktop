use serde_json::Value;

const USER_AGENT: &str = concat!("PenguinDB-Desktop/", env!("CARGO_PKG_VERSION"));

/// Sends a request to `<base>/api/v1<path>` and returns the decoded JSON.
/// Requests go through Rust so the webview is not bound by CORS.
pub(crate) async fn request(
    method: reqwest::Method,
    base: String,
    path: String,
    token: Option<String>,
    body: Option<Value>,
) -> Result<Value, String> {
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

#[tauri::command]
pub async fn api_get(base: String, path: String, token: Option<String>) -> Result<Value, String> {
    request(reqwest::Method::GET, base, path, token, None).await
}

#[tauri::command]
pub async fn api_put(
    base: String,
    path: String,
    token: Option<String>,
    body: Option<Value>,
) -> Result<Value, String> {
    request(reqwest::Method::PUT, base, path, token, body).await
}

#[tauri::command]
pub async fn api_post(
    base: String,
    path: String,
    token: Option<String>,
    body: Option<Value>,
) -> Result<Value, String> {
    request(reqwest::Method::POST, base, path, token, body).await
}

#[tauri::command]
pub async fn api_delete(
    base: String,
    path: String,
    token: Option<String>,
) -> Result<Value, String> {
    request(reqwest::Method::DELETE, base, path, token, None).await
}

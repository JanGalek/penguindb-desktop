const SERVICE: &str = "PenguinDB Desktop";
const USER: &str = "api-token";

fn token_account(base: &str) -> String {
    let base = base.trim().trim_end_matches('/');
    if base == crate::api::PRODUCTION_BASE {
        USER.to_string()
    } else {
        format!("{USER}:{base}")
    }
}

#[cfg(target_os = "linux")]
pub fn load_token() -> Result<Option<String>, String> {
    let entry = keyring::Entry::new(SERVICE, &token_account(crate::api::BASE_URL))
        .map_err(|error| error.to_string())?;
    match entry.get_password() {
        Ok(token) => Ok(Some(token)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(format!("Cannot read the system keyring: {error}")),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn load_token() -> Result<Option<String>, String> {
    Err("Secure credential storage is not configured for this platform.".into())
}

#[cfg(target_os = "linux")]
pub fn store_token(token: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE, &token_account(crate::api::BASE_URL))
        .map_err(|error| error.to_string())?;
    entry
        .set_password(token)
        .map_err(|error| format!("Cannot save the token in the system keyring: {error}"))
}

#[cfg(not(target_os = "linux"))]
pub fn store_token(_token: &str) -> Result<(), String> {
    Err("Secure credential storage is not configured for this platform.".into())
}

#[cfg(target_os = "linux")]
pub fn delete_token() -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE, &token_account(crate::api::BASE_URL))
        .map_err(|error| error.to_string())?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(format!(
            "Cannot remove the token from the system keyring: {error}"
        )),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn delete_token() -> Result<(), String> {
    Err("Secure credential storage is not configured for this platform.".into())
}

#[cfg(test)]
#[path = "../tests/unit/credentials.rs"]
mod tests;

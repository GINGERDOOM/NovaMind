//! Secrets live in the operating system credential store, never in the database,
//! never in a config file and never in the repository.

use crate::error::{AppError, AppResult};

const SERVICE: &str = "NovaMind";
const CLOUD_ACCOUNT: &str = "cloud-api-key";

fn entry() -> AppResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, CLOUD_ACCOUNT)
        .map_err(|e| AppError::internal(format!("Credential store unavailable: {e}")))
}

pub fn set_cloud_key(key: &str) -> AppResult<()> {
    let key = key.trim();
    if key.is_empty() {
        return clear_cloud_key();
    }
    entry()?.set_password(key).map_err(|e| {
        AppError::permission(format!(
            "Could not save the key in the OS credential store: {e}"
        ))
    })
}

pub fn get_cloud_key() -> Option<String> {
    entry()
        .ok()?
        .get_password()
        .ok()
        .filter(|k| !k.trim().is_empty())
}

pub fn clear_cloud_key() -> AppResult<()> {
    match entry()?.delete_credential() {
        Ok(()) => Ok(()),
        // Deleting a key that is not there is not an error.
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(AppError::permission(format!(
            "Could not remove the stored key: {e}"
        ))),
    }
}

/// Human-readable name of the store actually in use, shown in Settings.
pub fn store_label() -> String {
    if cfg!(windows) {
        "Windows Credential Manager".to_string()
    } else if cfg!(target_os = "macos") {
        "macOS Keychain".to_string()
    } else {
        "Secret Service".to_string()
    }
}

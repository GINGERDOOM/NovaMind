//! Secrets live in the operating system credential store, never in the database,
//! never in a config file and never in the repository.

use crate::error::{AppError, AppResult};

const SERVICE: &str = "NovaMind";
const CLOUD_ACCOUNT: &str = "cloud-api-key";
const BACKUP_ACCOUNT: &str = "backup-passphrase";

fn entry(account: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, account)
        .map_err(|e| AppError::internal(format!("Credential store unavailable: {e}")))
}

fn set(account: &str, value: &str) -> AppResult<()> {
    let value = value.trim();
    if value.is_empty() {
        return clear(account);
    }
    entry(account)?.set_password(value).map_err(|e| {
        AppError::permission(format!(
            "Could not save the secret in the OS credential store: {e}"
        ))
    })
}

fn get(account: &str) -> Option<String> {
    entry(account)
        .ok()?
        .get_password()
        .ok()
        .filter(|value| !value.trim().is_empty())
}

fn clear(account: &str) -> AppResult<()> {
    match entry(account)?.delete_credential() {
        Ok(()) => Ok(()),
        // Deleting a key that is not there is not an error.
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(AppError::permission(format!(
            "Could not remove the stored secret: {e}"
        ))),
    }
}

pub fn set_cloud_key(key: &str) -> AppResult<()> {
    set(CLOUD_ACCOUNT, key)
}

pub fn get_cloud_key() -> Option<String> {
    get(CLOUD_ACCOUNT)
}

pub fn clear_cloud_key() -> AppResult<()> {
    clear(CLOUD_ACCOUNT)
}

/// Passphrase used by scheduled backups. Stored in the credential store because a
/// backup that can be decrypted from a plaintext config would be pointless.
pub fn set_backup_passphrase(passphrase: &str) -> AppResult<()> {
    set(BACKUP_ACCOUNT, passphrase)
}

pub fn get_backup_passphrase() -> Option<String> {
    get(BACKUP_ACCOUNT)
}

pub fn clear_backup_passphrase() -> AppResult<()> {
    clear(BACKUP_ACCOUNT)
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

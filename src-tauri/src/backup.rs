//! Backup, restore and data deletion.
//!
//! Backups are a single JSON document, optionally encrypted with
//! ChaCha20-Poly1305 using a key derived from the user's passphrase with
//! Argon2id. The passphrase never leaves the device and is never stored.
//!
//! File layout for encrypted backups:
//! `"NMB1" | salt(16) | nonce(12) | ciphertext`

use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::{audit, db};
use argon2::Argon2;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;

const MAGIC: &[u8; 4] = b"NMB1";
const FORMAT: &str = "novamind-backup";
const VERSION: u64 = 1;

/// Order matters: parents before children on insert, the reverse on delete.
const TABLES: &[&str] = &[
    "projects",
    "conversations",
    "messages",
    "documents",
    "chunks",
    "terms",
    "tasks",
    "automations",
    "runs",
    "approvals",
    "research",
    "notes",
    "scripts",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
    pub path: String,
    pub bytes: u64,
    pub conversations: usize,
    pub documents: usize,
    pub tasks: usize,
    pub automations: usize,
    pub encrypted: bool,
    pub created_at: String,
}

fn random_bytes(len: usize) -> AppResult<Vec<u8>> {
    let mut buffer = vec![0u8; len];
    getrandom::fill(&mut buffer)
        .map_err(|e| AppError::internal(format!("Random number generator failed: {e}")))?;
    Ok(buffer)
}

fn derive_key(passphrase: &str, salt: &[u8]) -> AppResult<[u8; 32]> {
    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|e| AppError::internal(format!("Key derivation failed: {e}")))?;
    Ok(key)
}

fn encrypt(payload: &[u8], passphrase: &str) -> AppResult<Vec<u8>> {
    let salt = random_bytes(16)?;
    let nonce_bytes = random_bytes(12)?;
    let key = derive_key(passphrase, &salt)?;
    let cipher = ChaCha20Poly1305::new_from_slice(&key)
        .map_err(|e| AppError::internal(format!("Cipher initialisation failed: {e}")))?;
    let nonce = Nonce::try_from(nonce_bytes.as_slice())
        .map_err(|e| AppError::internal(format!("Nonce error: {e}")))?;
    let ciphertext = cipher
        .encrypt(&nonce, payload)
        .map_err(|e| AppError::internal(format!("Encryption failed: {e}")))?;

    let mut out = Vec::with_capacity(4 + 16 + 12 + ciphertext.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

fn decrypt(bytes: &[u8], passphrase: &str) -> AppResult<Vec<u8>> {
    if bytes.len() < 4 + 16 + 12 + 16 {
        return Err(AppError::validation(
            "That backup file is truncated or not a NovaMind backup.",
        ));
    }
    let salt = &bytes[4..20];
    let nonce_bytes = &bytes[20..32];
    let ciphertext = &bytes[32..];
    let key = derive_key(passphrase, salt)?;
    let cipher = ChaCha20Poly1305::new_from_slice(&key)
        .map_err(|e| AppError::internal(format!("Cipher initialisation failed: {e}")))?;
    let nonce = Nonce::try_from(nonce_bytes)
        .map_err(|e| AppError::internal(format!("Nonce error: {e}")))?;
    cipher.decrypt(&nonce, ciphertext).map_err(|_| {
        AppError::permission(
            "Could not decrypt the backup. Check the passphrase — it must match exactly.",
        )
    })
}

fn validate_identifier(name: &str) -> AppResult<()> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(AppError::validation(format!(
            "Invalid column name in backup: {name}"
        )));
    }
    Ok(())
}

fn dump_table(conn: &Connection, table: &str) -> AppResult<Vec<Value>> {
    let mut stmt = conn.prepare(&format!("SELECT * FROM {table}"))?;
    let columns: Vec<String> = stmt.column_names().map(|c| c.to_string()).collect();
    let rows = stmt.query_map([], |row| {
        let mut map = Map::new();
        for (index, name) in columns.iter().enumerate() {
            let value = match row.get_ref(index)? {
                rusqlite::types::ValueRef::Null => Value::Null,
                rusqlite::types::ValueRef::Integer(v) => json!(v),
                rusqlite::types::ValueRef::Real(v) => json!(v),
                rusqlite::types::ValueRef::Text(t) => json!(String::from_utf8_lossy(t).to_string()),
                rusqlite::types::ValueRef::Blob(b) => json!({
                    "$b64": base64::engine::general_purpose::STANDARD.encode(b)
                }),
            };
            map.insert(name.clone(), value);
        }
        Ok(Value::Object(map))
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn json_to_sql(value: &Value) -> AppResult<SqlValue> {
    Ok(match value {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(*b as i64),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                SqlValue::Integer(i)
            } else {
                SqlValue::Real(n.as_f64().unwrap_or(0.0))
            }
        }
        Value::String(s) => SqlValue::Text(s.clone()),
        Value::Object(map) => match map.get("$b64").and_then(|v| v.as_str()) {
            Some(encoded) => {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .map_err(|_| AppError::validation("Backup contains invalid binary data."))?;
                SqlValue::Blob(bytes)
            }
            None => SqlValue::Text(value.to_string()),
        },
        other => SqlValue::Text(other.to_string()),
    })
}

fn restore_table(conn: &Connection, table: &str, rows: &[Value]) -> AppResult<usize> {
    let mut inserted = 0usize;
    for row in rows {
        let Some(object) = row.as_object() else {
            return Err(AppError::validation("Backup contains a malformed row."));
        };
        if object.is_empty() {
            continue;
        }
        let mut columns: Vec<&str> = object.keys().map(|k| k.as_str()).collect();
        columns.sort_unstable();
        for column in &columns {
            validate_identifier(column)?;
        }
        let placeholders = vec!["?"; columns.len()].join(",");
        let sql = format!(
            "INSERT INTO {table} ({}) VALUES ({placeholders})",
            columns.join(",")
        );
        let mut values: Vec<SqlValue> = Vec::with_capacity(columns.len());
        for column in &columns {
            values.push(json_to_sql(object.get(*column).unwrap_or(&Value::Null))?);
        }
        conn.execute(&sql, rusqlite::params_from_iter(values))?;
        inserted += 1;
    }
    Ok(inserted)
}

pub fn export(
    state: &AppState,
    passphrase: Option<&str>,
    include_settings: bool,
) -> AppResult<BackupSummary> {
    let passphrase = passphrase
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty());
    let conn = state.conn()?;
    let mut tables = Map::new();
    for table in TABLES {
        tables.insert(
            (*table).to_string(),
            Value::Array(dump_table(&conn, table)?),
        );
    }
    let settings = if include_settings {
        Some(serde_json::to_value(state.settings())?)
    } else {
        None
    };
    let document = json!({
        "format": FORMAT,
        "version": VERSION,
        "createdAt": db::now(),
        "appVersion": env!("CARGO_PKG_VERSION"),
        "tables": tables,
        "settings": settings,
    });
    let payload = serde_json::to_vec_pretty(&document)?;

    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let path = state
        .paths
        .exports
        .join(format!("novamind-backup-{stamp}.nmb"));
    let (bytes, encrypted) = match &passphrase {
        Some(passphrase) => (encrypt(&payload, passphrase)?, true),
        None => (payload, false),
    };
    std::fs::write(&path, &bytes)?;
    let size = std::fs::metadata(&path)?.len();

    audit::record(
        &conn,
        "backup",
        &format!(
            "Created {} backup",
            if encrypted {
                "an encrypted"
            } else {
                "an unencrypted"
            }
        ),
        &path.to_string_lossy(),
        "allowed",
    )?;

    Ok(BackupSummary {
        path: path.to_string_lossy().to_string(),
        bytes: size,
        conversations: document["tables"]["conversations"]
            .as_array()
            .map(|a| a.len())
            .unwrap_or(0),
        documents: document["tables"]["documents"]
            .as_array()
            .map(|a| a.len())
            .unwrap_or(0),
        tasks: document["tables"]["tasks"]
            .as_array()
            .map(|a| a.len())
            .unwrap_or(0),
        automations: document["tables"]["automations"]
            .as_array()
            .map(|a| a.len())
            .unwrap_or(0),
        encrypted,
        created_at: db::now(),
    })
}

pub fn export_to(
    state: &AppState,
    path: &Path,
    passphrase: Option<&str>,
    include_settings: bool,
) -> AppResult<BackupSummary> {
    let summary = export(state, passphrase, include_settings)?;
    let source = PathBuf::from(&summary.path);
    if path != source {
        if let Some(parent) = path.parent() {
            if !parent.exists() {
                return Err(AppError::validation(
                    "The destination folder does not exist.",
                ));
            }
        }
        std::fs::copy(&source, path)?;
        let _ = std::fs::remove_file(&source);
    }
    Ok(BackupSummary {
        path: path.to_string_lossy().to_string(),
        ..summary
    })
}

pub fn restore(
    state: &Arc<AppState>,
    path: &Path,
    passphrase: Option<&str>,
) -> AppResult<BackupSummary> {
    let raw = std::fs::read(path)?;
    let json_bytes = if raw.starts_with(MAGIC) {
        let passphrase = passphrase
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .ok_or_else(|| {
                AppError::permission(
                    "This backup is encrypted. Enter the passphrase used when it was created.",
                )
            })?;
        decrypt(&raw, &passphrase)?
    } else {
        raw
    };
    let document: Value = serde_json::from_slice(&json_bytes)
        .map_err(|_| AppError::validation("That file is not a NovaMind backup."))?;
    if document.get("format").and_then(|f| f.as_str()) != Some(FORMAT) {
        return Err(AppError::validation("That file is not a NovaMind backup."));
    }
    let version = document
        .get("version")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    if version > VERSION {
        return Err(AppError::validation(
            "This backup was made by a newer version of NovaMind.",
        ));
    }
    let tables = document
        .get("tables")
        .and_then(|t| t.as_object())
        .ok_or_else(|| AppError::validation("The backup has no data section."))?;

    let mut counts = BackupSummary {
        path: path.to_string_lossy().to_string(),
        bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        conversations: 0,
        documents: 0,
        tasks: 0,
        automations: 0,
        encrypted: false,
        created_at: db::now(),
    };

    {
        let mut conn = state.conn()?;
        let tx = conn.transaction()?;
        for table in TABLES.iter().rev() {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        for table in TABLES {
            if let Some(rows) = tables.get(*table).and_then(|r| r.as_array()) {
                restore_table(&tx, table, rows)?;
                match *table {
                    "conversations" => counts.conversations = rows.len(),
                    "documents" => counts.documents = rows.len(),
                    "tasks" => counts.tasks = rows.len(),
                    "automations" => counts.automations = rows.len(),
                    _ => {}
                }
            }
        }
        tx.commit()?;
        audit::record(
            &conn,
            "backup",
            "Restored a backup",
            &format!("from {}", path.display()),
            "allowed",
        )?;
    }

    if let Some(settings) = document.get("settings").filter(|s| !s.is_null()) {
        if let Ok(mut parsed) =
            serde_json::from_value::<crate::settings::Settings>(settings.clone())
        {
            parsed.cloud_enabled = false; // never trust a backup to re-enable cloud access
            let _ = state.set_settings(parsed);
        }
    }

    Ok(counts)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WipeSummary {
    pub documents_removed: usize,
    pub conversations_removed: usize,
    pub files_removed: usize,
}

pub fn wipe(state: &AppState, confirm: &str) -> AppResult<WipeSummary> {
    if confirm.trim() != "DELETE" {
        return Err(AppError::validation("Type DELETE to confirm."));
    }
    let conn = state.conn()?;
    let conversations: i64 = conn
        .query_row("SELECT COUNT(*) FROM conversations", [], |r| r.get(0))
        .unwrap_or(0);
    let documents: i64 = conn
        .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
        .unwrap_or(0);
    for table in TABLES.iter().rev() {
        conn.execute(&format!("DELETE FROM {table}"), [])?;
    }
    conn.execute("DELETE FROM audit", [])?;
    let _ = std::fs::remove_dir_all(&state.paths.library);
    let _ = std::fs::remove_dir_all(&state.paths.trash);
    std::fs::create_dir_all(&state.paths.library)?;
    std::fs::create_dir_all(&state.paths.trash)?;
    audit::record(
        &conn,
        "privacy",
        "Deleted all local data",
        "conversations, documents, tasks, automations, runs, notes, research",
        "allowed",
    )?;
    Ok(WipeSummary {
        documents_removed: documents as usize,
        conversations_removed: conversations as usize,
        files_removed: 0,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataSummary {
    pub data_dir: String,
    pub db_bytes: u64,
    pub library_bytes: u64,
    pub library_files: usize,
    pub exports_bytes: u64,
    pub trash_bytes: u64,
}

pub fn summary(state: &AppState) -> AppResult<DataSummary> {
    let library_files = walkdir::WalkDir::new(&state.paths.library)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .count();
    Ok(DataSummary {
        data_dir: state.paths.data.to_string_lossy().to_string(),
        db_bytes: std::fs::metadata(&state.paths.db)
            .map(|m| m.len())
            .unwrap_or(0),
        library_bytes: crate::system::dir_size(&state.paths.library),
        library_files,
        exports_bytes: crate::system::dir_size(&state.paths.exports),
        trash_bytes: crate::system::dir_size(&state.paths.trash),
    })
}

#[tauri::command]
pub fn backup_create(
    state: State<'_, Arc<AppState>>,
    passphrase: Option<String>,
    include_settings: Option<bool>,
) -> AppResult<BackupSummary> {
    export(
        &state,
        passphrase.as_deref(),
        include_settings.unwrap_or(true),
    )
}

#[tauri::command]
pub fn backup_create_to(
    state: State<'_, Arc<AppState>>,
    path: String,
    passphrase: Option<String>,
    include_settings: Option<bool>,
) -> AppResult<BackupSummary> {
    let target = PathBuf::from(path);
    if target.as_os_str().is_empty() {
        return Err(AppError::validation("Choose where to save the backup."));
    }
    export_to(
        &state,
        &target,
        passphrase.as_deref(),
        include_settings.unwrap_or(true),
    )
}

#[tauri::command]
pub fn backup_restore(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    path: String,
    passphrase: Option<String>,
) -> AppResult<BackupSummary> {
    let summary = restore(&state, Path::new(&path), passphrase.as_deref())?;
    use tauri::Emitter;
    let _ = app.emit("data:restored", json!({ "ok": true }));
    Ok(summary)
}

#[tauri::command]
pub fn data_summary(state: State<'_, Arc<AppState>>) -> AppResult<DataSummary> {
    summary(&state)
}

#[tauri::command]
pub fn data_wipe(state: State<'_, Arc<AppState>>, confirm: String) -> AppResult<WipeSummary> {
    wipe(&state, &confirm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encryption_roundtrip() {
        let payload = b"hello local data".to_vec();
        let encrypted = encrypt(&payload, "correct horse battery staple").unwrap();
        assert!(encrypted.starts_with(MAGIC));
        assert_ne!(&encrypted[32..], payload.as_slice());
        let decrypted = decrypt(&encrypted, "correct horse battery staple").unwrap();
        assert_eq!(decrypted, payload);
        assert!(decrypt(&encrypted, "wrong passphrase").is_err());
    }

    #[test]
    fn rejects_tampered_ciphertext() {
        let payload = b"important".to_vec();
        let mut encrypted = encrypt(&payload, "secret-pass").unwrap();
        let last = encrypted.len() - 1;
        encrypted[last] ^= 0x01;
        assert!(decrypt(&encrypted, "secret-pass").is_err());
    }

    #[test]
    fn identifiers_are_validated() {
        assert!(validate_identifier("documents").is_ok());
        assert!(validate_identifier("documents; DROP TABLE x").is_err());
        assert!(validate_identifier("Documents").is_err());
    }
}

//! SQLite storage: connection setup, forward-only migrations and small helpers.
//!
//! Design notes
//! - One connection, guarded by a mutex. NovaMind is a single-window desktop app;
//!   serialising access keeps write ordering predictable and avoids a pool.
//! - `PRAGMA journal_mode = WAL` keeps reads fast while a write is in flight.
//! - Migrations are applied in a transaction and tracked with `user_version`, so a
//!   partially applied upgrade can never be left behind.

use crate::error::{AppError, AppResult};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct AppPaths {
    pub data: PathBuf,
    pub db: PathBuf,
    pub library: PathBuf,
    pub exports: PathBuf,
    pub trash: PathBuf,
    pub logs: PathBuf,
}

impl AppPaths {
    pub fn new(data: PathBuf) -> AppResult<Self> {
        let paths = AppPaths {
            library: data.join("library"),
            exports: data.join("exports"),
            trash: data.join("trash"),
            logs: data.join("logs"),
            db: data.join("novamind.db"),
            data,
        };
        for dir in [
            &paths.data,
            &paths.library,
            &paths.exports,
            &paths.trash,
            &paths.logs,
        ] {
            std::fs::create_dir_all(dir)
                .map_err(|e| AppError::io(format!("Could not create {}: {e}", dir.display())))?;
        }
        Ok(paths)
    }
}

const MIGRATIONS: &[&str] = &[
    // v1 — initial schema
    r#"
    CREATE TABLE settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );

    CREATE TABLE projects (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        created_at TEXT NOT NULL
    );

    CREATE TABLE conversations (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
        model TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        pinned INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX idx_conversations_updated ON conversations(updated_at DESC);

    CREATE TABLE messages (
        id TEXT PRIMARY KEY,
        conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        role TEXT NOT NULL,
        content TEXT NOT NULL,
        created_at TEXT NOT NULL,
        meta TEXT NOT NULL DEFAULT '{}'
    );
    CREATE INDEX idx_messages_conv ON messages(conversation_id, created_at);

    CREATE TABLE documents (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        path TEXT,
        kind TEXT NOT NULL,
        bytes INTEGER NOT NULL,
        hash TEXT NOT NULL UNIQUE,
        pages INTEGER NOT NULL DEFAULT 0,
        added_at TEXT NOT NULL,
        chunks INTEGER NOT NULL DEFAULT 0,
        embedding_model TEXT
    );

    CREATE TABLE chunks (
        id TEXT PRIMARY KEY,
        document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
        idx INTEGER NOT NULL,
        page INTEGER,
        text TEXT NOT NULL,
        tokens INTEGER NOT NULL DEFAULT 0,
        embedding BLOB
    );
    CREATE INDEX idx_chunks_doc ON chunks(document_id, idx);

    CREATE TABLE terms (
        term TEXT NOT NULL,
        chunk_id TEXT NOT NULL REFERENCES chunks(id) ON DELETE CASCADE,
        tf INTEGER NOT NULL,
        PRIMARY KEY (term, chunk_id)
    );
    CREATE INDEX idx_terms_term ON terms(term);

    CREATE TABLE tasks (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        notes TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL,
        priority TEXT NOT NULL DEFAULT 'normal',
        due_at TEXT,
        project_id TEXT,
        checklist TEXT NOT NULL DEFAULT '[]',
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        completed_at TEXT,
        notified INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE automations (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        description TEXT NOT NULL DEFAULT '',
        trigger TEXT NOT NULL,
        steps TEXT NOT NULL,
        enabled INTEGER NOT NULL DEFAULT 1,
        last_run_at TEXT,
        next_run_at TEXT,
        created_at TEXT NOT NULL
    );

    CREATE TABLE runs (
        id TEXT PRIMARY KEY,
        automation_id TEXT NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
        started_at TEXT NOT NULL,
        finished_at TEXT,
        status TEXT NOT NULL,
        log TEXT NOT NULL DEFAULT '[]',
        resume_at INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX idx_runs_automation ON runs(automation_id, started_at DESC);

    CREATE TABLE approvals (
        id TEXT PRIMARY KEY,
        run_id TEXT,
        kind TEXT NOT NULL,
        title TEXT NOT NULL,
        detail TEXT NOT NULL,
        payload TEXT NOT NULL,
        status TEXT NOT NULL,
        created_at TEXT NOT NULL,
        expires_at TEXT,
        decided_at TEXT
    );

    CREATE TABLE audit (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at TEXT NOT NULL,
        kind TEXT NOT NULL,
        summary TEXT NOT NULL,
        detail TEXT NOT NULL DEFAULT '',
        decision TEXT NOT NULL DEFAULT ''
    );
    CREATE INDEX idx_audit_at ON audit(at DESC);

    CREATE TABLE research (
        id TEXT PRIMARY KEY,
        question TEXT NOT NULL,
        answer TEXT NOT NULL,
        sources TEXT NOT NULL,
        created_at TEXT NOT NULL
    );

    CREATE TABLE notes (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        body TEXT NOT NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );

    CREATE TABLE scripts (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        interpreter TEXT NOT NULL,
        path TEXT NOT NULL,
        args TEXT NOT NULL DEFAULT '[]',
        created_at TEXT NOT NULL
    );
    "#,
    // v2 — v1.0: project index, document sources, plugins, backup history
    r#"
    CREATE INDEX idx_conversations_project ON conversations(project_id);
    ALTER TABLE documents ADD COLUMN source_path TEXT;
    ALTER TABLE documents ADD COLUMN source_mtime INTEGER;

    CREATE TABLE plugins (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        version TEXT NOT NULL,
        description TEXT NOT NULL,
        path TEXT NOT NULL,
        permissions TEXT NOT NULL,
        manifest TEXT NOT NULL,
        signature TEXT,
        verified INTEGER NOT NULL DEFAULT 0,
        enabled INTEGER NOT NULL DEFAULT 1,
        installed_at TEXT NOT NULL
    );

    CREATE TABLE backups (
        id TEXT PRIMARY KEY,
        path TEXT NOT NULL,
        bytes INTEGER NOT NULL,
        encrypted INTEGER NOT NULL,
        created_at TEXT NOT NULL
    );
    CREATE INDEX idx_backups_created ON backups(created_at DESC);
    "#,
];

pub fn open(path: &Path) -> AppResult<Connection> {
    let conn = Connection::open(path)?;
    configure(&conn)?;
    migrate(&conn)?;
    Ok(conn)
}

pub fn open_in_memory() -> AppResult<Connection> {
    let conn = Connection::open_in_memory()?;
    configure(&conn)?;
    migrate(&conn)?;
    Ok(conn)
}

fn configure(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;
         PRAGMA temp_store = MEMORY;",
    )?;
    Ok(())
}

fn migrate(conn: &Connection) -> AppResult<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let target = MIGRATIONS.len() as i64;
    if version > target {
        return Err(AppError::db(format!(
            "This database was created by a newer NovaMind (schema v{version}, this build understands v{target})."
        )));
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (index + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn new_id(prefix: &str) -> String {
    let mut buf = [0u8; 8];
    let _ = getrandom::fill(&mut buf);
    format!("{prefix}_{}", hex::encode(buf))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_apply_once_and_are_idempotent() {
        let conn = open_in_memory().unwrap();
        let v: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, MIGRATIONS.len() as i64);
        migrate(&conn).unwrap();
        let tables: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('conversations','documents','automations')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tables, 3);
    }

    #[test]
    fn ids_are_unique_and_prefixed() {
        let a = new_id("msg");
        let b = new_id("msg");
        assert!(a.starts_with("msg_"));
        assert_ne!(a, b);
    }
}

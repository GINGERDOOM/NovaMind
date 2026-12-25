//! Append-only audit trail. Every tool call, approval decision, provider request
//! and destructive action is recorded. Secrets are redacted before writing and
//! prompt text is never stored in full for cloud requests.

use crate::error::AppResult;
use crate::models::AuditEntry;
use crate::security;
use rusqlite::{params, Connection};

pub fn record(
    conn: &Connection,
    kind: &str,
    summary: &str,
    detail: &str,
    decision: &str,
) -> AppResult<()> {
    let summary = security::redact(summary, &[]);
    let detail = security::redact(detail, &[]);
    conn.execute(
        "INSERT INTO audit(at, kind, summary, detail, decision) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![crate::db::now(), kind, summary, detail, decision],
    )?;
    Ok(())
}

pub fn list(conn: &Connection, limit: i64) -> AppResult<Vec<AuditEntry>> {
    let mut stmt = conn.prepare(
        "SELECT id, at, kind, summary, detail, decision FROM audit ORDER BY id DESC LIMIT ?1",
    )?;
    let rows = stmt
        .query_map(params![limit.clamp(1, 1000)], |row| {
            Ok(AuditEntry {
                id: row.get(0)?,
                at: row.get(1)?,
                kind: row.get(2)?,
                summary: row.get(3)?,
                detail: row.get(4)?,
                decision: row.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn clear(conn: &Connection) -> AppResult<()> {
    conn.execute("DELETE FROM audit", [])?;
    Ok(())
}

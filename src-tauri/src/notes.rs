//! Notes: small, local, searchable. No sync, no account.

use crate::error::{AppError, AppResult};
use crate::models::Note;
use crate::state::AppState;
use crate::{db, security};
use rusqlite::{params, OptionalExtension};
use std::sync::Arc;
use tauri::State;

const SELECT: &str = "SELECT id, title, body, created_at, updated_at FROM notes";

fn map_note(row: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        body: row.get(2)?,
        created_at: row.get(3)?,
        updated_at: row.get(4)?,
    })
}

pub fn list(state: &AppState, query: Option<&str>) -> AppResult<Vec<Note>> {
    let conn = state.conn()?;
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY updated_at DESC LIMIT 500"))?;
    let notes = stmt
        .query_map([], map_note)?
        .collect::<Result<Vec<_>, _>>()?;
    match query
        .map(|q| q.trim().to_lowercase())
        .filter(|q| !q.is_empty())
    {
        Some(needle) => Ok(notes
            .into_iter()
            .filter(|n| {
                n.title.to_lowercase().contains(&needle) || n.body.to_lowercase().contains(&needle)
            })
            .collect()),
        None => Ok(notes),
    }
}

pub fn create(state: &AppState, title: &str, body: &str) -> AppResult<Note> {
    let title = title.trim();
    let title = if title.is_empty() {
        "Untitled note"
    } else {
        title
    };
    let conn = state.conn()?;
    let id = db::new_id("note");
    let now = db::now();
    conn.execute(
        "INSERT INTO notes(id, title, body, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        params![id, title.chars().take(200).collect::<String>(), body, now],
    )?;
    Ok(Note {
        id,
        title: title.to_string(),
        body: body.to_string(),
        created_at: now.clone(),
        updated_at: now,
    })
}

pub fn update(
    state: &AppState,
    id: &str,
    title: Option<&str>,
    body: Option<&str>,
) -> AppResult<Note> {
    let conn = state.conn()?;
    let existing = conn
        .query_row(&format!("{SELECT} WHERE id = ?1"), params![id], map_note)
        .optional()?
        .ok_or_else(|| AppError::not_found("That note no longer exists."))?;
    let title = title.unwrap_or(&existing.title).trim().to_string();
    let body = body.unwrap_or(&existing.body).to_string();
    let now = db::now();
    conn.execute(
        "UPDATE notes SET title = ?1, body = ?2, updated_at = ?3 WHERE id = ?4",
        params![
            if title.is_empty() {
                "Untitled note".to_string()
            } else {
                title
            },
            body,
            now,
            id
        ],
    )?;
    drop(conn);
    let conn = state.conn()?;
    Ok(conn.query_row(&format!("{SELECT} WHERE id = ?1"), params![id], map_note)?)
}

pub fn delete(state: &AppState, id: &str) -> AppResult<()> {
    let conn = state.conn()?;
    conn.execute("DELETE FROM notes WHERE id = ?1", params![id])?;
    Ok(())
}

/// Notes can also be sent to chat as reference material.
pub fn as_reference(state: &AppState, id: &str) -> AppResult<String> {
    let conn = state.conn()?;
    let note = conn
        .query_row(&format!("{SELECT} WHERE id = ?1"), params![id], map_note)
        .optional()?
        .ok_or_else(|| AppError::not_found("That note no longer exists."))?;
    Ok(format!(
        "REFERENCE MATERIAL (note: {})\n{}",
        security::redact(&note.title, &[]),
        security::redact(&note.body, &[])
    ))
}

#[tauri::command]
pub fn notes_list(state: State<'_, Arc<AppState>>, query: Option<String>) -> AppResult<Vec<Note>> {
    list(&state, query.as_deref())
}

#[tauri::command]
pub fn note_create(
    state: State<'_, Arc<AppState>>,
    title: String,
    body: String,
) -> AppResult<Note> {
    create(&state, &title, &body)
}

#[tauri::command]
pub fn note_update(
    state: State<'_, Arc<AppState>>,
    id: String,
    title: Option<String>,
    body: Option<String>,
) -> AppResult<Note> {
    update(&state, &id, title.as_deref(), body.as_deref())
}

#[tauri::command]
pub fn note_delete(state: State<'_, Arc<AppState>>, id: String) -> AppResult<()> {
    delete(&state, &id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> Arc<AppState> {
        let dir = std::env::temp_dir().join(format!("novamind-notes-{}", db::new_id("t")));
        let paths = crate::db::AppPaths::new(dir).unwrap();
        let conn = crate::db::open_in_memory().unwrap();
        Arc::new(AppState::new(paths, conn, crate::settings::Settings::default()).unwrap())
    }

    #[test]
    fn notes_crud_and_search() {
        let state = state();
        let note = create(&state, "Shopping", "Oat milk and coffee").unwrap();
        assert_eq!(list(&state, Some("coffee")).unwrap().len(), 1);
        assert_eq!(list(&state, Some("tea")).unwrap().len(), 0);
        let updated = update(&state, &note.id, Some("Groceries"), Some("Oat milk")).unwrap();
        assert_eq!(updated.title, "Groceries");
        delete(&state, &note.id).unwrap();
        assert!(list(&state, None).unwrap().is_empty());
    }
}

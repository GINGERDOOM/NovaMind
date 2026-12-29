//! Conversation projects. A project is just a named folder for conversations:
//! small on purpose, so it stays a filing aid rather than a second hierarchy.

use crate::error::{AppError, AppResult};
use crate::models::Project;
use crate::state::AppState;
use crate::{audit, db};
use rusqlite::{params, OptionalExtension};
use std::sync::Arc;
use tauri::State;

fn map_project(row: &rusqlite::Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get(0)?,
        name: row.get(1)?,
        created_at: row.get(2)?,
        conversation_count: row.get(3)?,
    })
}

const SELECT: &str = "SELECT p.id, p.name, p.created_at,
    (SELECT COUNT(*) FROM conversations c WHERE c.project_id = p.id)
    FROM projects p";

pub fn list(state: &AppState) -> AppResult<Vec<Project>> {
    let conn = state.conn()?;
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY p.created_at ASC"))?;
    let rows = stmt.query_map([], map_project)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn create(state: &AppState, name: &str) -> AppResult<Project> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::validation("A project needs a name."));
    }
    if name.chars().count() > 80 {
        return Err(AppError::validation(
            "Project names are limited to 80 characters.",
        ));
    }
    let conn = state.conn()?;
    let id = db::new_id("prj");
    let now = db::now();
    conn.execute(
        "INSERT INTO projects(id, name, created_at) VALUES (?1, ?2, ?3)",
        params![id, name, now],
    )?;
    audit::record(
        &conn,
        "project",
        &format!("Created project “{name}”"),
        "",
        "allowed",
    )?;
    Ok(Project {
        id,
        name: name.to_string(),
        created_at: now,
        conversation_count: 0,
    })
}

pub fn rename(state: &AppState, id: &str, name: &str) -> AppResult<Project> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::validation("A project needs a name."));
    }
    let conn = state.conn()?;
    conn.execute(
        "UPDATE projects SET name = ?1 WHERE id = ?2",
        params![name, id],
    )?;
    conn.query_row(
        &format!("{SELECT} WHERE p.id = ?1"),
        params![id],
        map_project,
    )
    .optional()?
    .ok_or_else(|| AppError::not_found("That project no longer exists."))
}

pub fn delete(state: &AppState, id: &str) -> AppResult<()> {
    let conn = state.conn()?;
    // Conversations keep existing; the foreign key sets project_id to NULL.
    conn.execute("DELETE FROM projects WHERE id = ?1", params![id])?;
    Ok(())
}

/// Move a conversation into a project, or out of every project with `None`.
pub fn assign(state: &AppState, conversation_id: &str, project_id: Option<&str>) -> AppResult<()> {
    let conn = state.conn()?;
    let exists: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM conversations WHERE id = ?1",
            params![conversation_id],
            |r| r.get(0),
        )
        .optional()?;
    if exists.is_none() {
        return Err(AppError::not_found("That conversation no longer exists."));
    }
    if let Some(project_id) = project_id {
        let project: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM projects WHERE id = ?1",
                params![project_id],
                |r| r.get(0),
            )
            .optional()?;
        if project.is_none() {
            return Err(AppError::not_found("That project no longer exists."));
        }
    }
    conn.execute(
        "UPDATE conversations SET project_id = ?1, updated_at = ?2 WHERE id = ?3",
        params![project_id, db::now(), conversation_id],
    )?;
    Ok(())
}

#[tauri::command]
pub fn projects_list(state: State<'_, Arc<AppState>>) -> AppResult<Vec<Project>> {
    list(&state)
}

#[tauri::command]
pub fn project_create(state: State<'_, Arc<AppState>>, name: String) -> AppResult<Project> {
    create(&state, &name)
}

#[tauri::command]
pub fn project_rename(
    state: State<'_, Arc<AppState>>,
    id: String,
    name: String,
) -> AppResult<Project> {
    rename(&state, &id, &name)
}

#[tauri::command]
pub fn project_delete(state: State<'_, Arc<AppState>>, id: String) -> AppResult<()> {
    delete(&state, &id)
}

#[tauri::command]
pub fn conversation_set_project(
    state: State<'_, Arc<AppState>>,
    id: String,
    project_id: Option<String>,
) -> AppResult<()> {
    assign(&state, &id, project_id.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> Arc<AppState> {
        let dir = std::env::temp_dir().join(format!("novamind-projects-{}", db::new_id("t")));
        let paths = crate::db::AppPaths::new(dir).unwrap();
        let conn = crate::db::open_in_memory().unwrap();
        Arc::new(AppState::new(paths, conn, crate::settings::Settings::default()).unwrap())
    }

    #[test]
    fn create_assign_and_delete_keeps_conversations() {
        let state = state();
        let project = create(&state, "Home energy").unwrap();
        let conversation =
            crate::chat::new_conversation(&state, Some("Solar quotes".into())).unwrap();
        assign(&state, &conversation.id, Some(&project.id)).unwrap();
        assert_eq!(list(&state).unwrap()[0].conversation_count, 1);
        delete(&state, &project.id).unwrap();
        let detail = crate::chat::get_conversation(&state, &conversation.id).unwrap();
        assert!(detail.conversation.project_id.is_none());
    }

    #[test]
    fn rejects_empty_names_and_unknown_projects() {
        let state = state();
        assert!(create(&state, "   ").is_err());
        let conversation = crate::chat::new_conversation(&state, None).unwrap();
        assert!(assign(&state, &conversation.id, Some("prj_missing")).is_err());
    }
}

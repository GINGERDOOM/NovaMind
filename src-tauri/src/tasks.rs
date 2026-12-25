//! Tasks, checklists and reminders. Deliberately small: a task list that works
//! offline and never needs an account.

use crate::error::{AppError, AppResult};
use crate::models::{ChecklistItem, Task};
use crate::state::AppState;
use crate::{audit, db};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::State;

fn map_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    let checklist: String = row.get(7)?;
    Ok(Task {
        id: row.get(0)?,
        title: row.get(1)?,
        notes: row.get(2)?,
        status: row.get(3)?,
        priority: row.get(4)?,
        due_at: row.get(5)?,
        project_id: row.get(6)?,
        checklist: serde_json::from_str(&checklist).unwrap_or_default(),
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
        completed_at: row.get(10)?,
    })
}

const SELECT: &str = "SELECT id, title, notes, status, priority, due_at, project_id, checklist, created_at, updated_at, completed_at FROM tasks";

pub fn list(state: &AppState) -> AppResult<Vec<Task>> {
    let conn = state.conn()?;
    let mut stmt = conn.prepare(&format!(
        "{SELECT} ORDER BY CASE status WHEN 'open' THEN 0 WHEN 'doing' THEN 1 ELSE 2 END, \
         CASE WHEN due_at IS NULL THEN 1 ELSE 0 END, due_at ASC, created_at DESC"
    ))?;
    let rows = stmt.query_map([], map_task)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn get(state: &AppState, id: &str) -> AppResult<Task> {
    let conn = state.conn()?;
    conn.query_row(&format!("{SELECT} WHERE id = ?1"), params![id], map_task)
        .optional()?
        .ok_or_else(|| AppError::not_found("That task no longer exists."))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTask {
    pub title: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub due_at: Option<String>,
    #[serde(default)]
    pub checklist: Vec<ChecklistItem>,
}

pub fn create(state: &AppState, input: NewTask) -> AppResult<Task> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(AppError::validation("A task needs a title."));
    }
    let priority = input.priority.unwrap_or_else(|| "normal".into());
    if !matches!(priority.as_str(), "low" | "normal" | "high") {
        return Err(AppError::validation(
            "Priority must be low, normal or high.",
        ));
    }
    let id = db::new_id("task");
    let now = db::now();
    let conn = state.conn()?;
    conn.execute(
        "INSERT INTO tasks(id, title, notes, status, priority, due_at, project_id, checklist, created_at, updated_at, completed_at)
         VALUES (?1, ?2, ?3, 'open', ?4, ?5, NULL, ?6, ?7, ?7, NULL)",
        params![id, title.chars().take(200).collect::<String>(), input.notes, priority, input.due_at, serde_json::to_string(&input.checklist)?, now],
    )?;
    drop(conn);
    get(state, &id)
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TaskPatch {
    pub title: Option<String>,
    pub notes: Option<String>,
    pub priority: Option<String>,
    pub due_at: Option<Option<String>>,
    pub checklist: Option<Vec<ChecklistItem>>,
    pub status: Option<String>,
}

pub fn update(state: &AppState, id: &str, patch: TaskPatch) -> AppResult<Task> {
    let mut task = get(state, id)?;
    if let Some(title) = patch.title {
        let title = title.trim().to_string();
        if title.is_empty() {
            return Err(AppError::validation("A task needs a title."));
        }
        task.title = title.chars().take(200).collect();
    }
    if let Some(notes) = patch.notes {
        task.notes = notes;
    }
    if let Some(priority) = patch.priority {
        if !matches!(priority.as_str(), "low" | "normal" | "high") {
            return Err(AppError::validation(
                "Priority must be low, normal or high.",
            ));
        }
        task.priority = priority;
    }
    if let Some(due) = patch.due_at {
        task.due_at = due;
    }
    if let Some(checklist) = patch.checklist {
        task.checklist = checklist;
    }
    if let Some(status) = patch.status {
        if !matches!(status.as_str(), "open" | "doing" | "done") {
            return Err(AppError::validation("Status must be open, doing or done."));
        }
        task.status = status;
    }
    task.completed_at = if task.status == "done" {
        Some(db::now())
    } else {
        None
    };
    task.updated_at = db::now();
    let conn = state.conn()?;
    conn.execute(
        "UPDATE tasks SET title = ?1, notes = ?2, status = ?3, priority = ?4, due_at = ?5, checklist = ?6, updated_at = ?7, completed_at = ?8, notified = 0 WHERE id = ?9",
        params![
            task.title,
            task.notes,
            task.status,
            task.priority,
            task.due_at,
            serde_json::to_string(&task.checklist)?,
            task.updated_at,
            task.completed_at,
            id
        ],
    )?;
    Ok(task)
}

pub fn delete(state: &AppState, id: &str) -> AppResult<()> {
    let conn = state.conn()?;
    conn.execute("DELETE FROM tasks WHERE id = ?1", params![id])?;
    let _ = audit::record(&conn, "task", "Deleted a task", id, "allowed");
    Ok(())
}

/// Tasks whose due time has passed and which the UI has not been told about yet.
pub fn take_due(state: &AppState, now: &str) -> AppResult<Vec<Task>> {
    let conn = state.conn()?;
    let mut stmt = conn.prepare(&format!(
        "{SELECT} WHERE status != 'done' AND notified = 0 AND due_at IS NOT NULL AND due_at <= ?1"
    ))?;
    let rows = stmt.query_map(params![now], map_task)?;
    let tasks: Vec<Task> = rows.collect::<Result<Vec<_>, _>>()?;
    for task in &tasks {
        conn.execute(
            "UPDATE tasks SET notified = 1 WHERE id = ?1",
            params![task.id],
        )?;
    }
    Ok(tasks)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskCounts {
    pub open: i64,
    pub doing: i64,
    pub done: i64,
    pub overdue: i64,
}

pub fn counts(state: &AppState) -> AppResult<TaskCounts> {
    let conn = state.conn()?;
    let open = conn.query_row(
        "SELECT COUNT(*) FROM tasks WHERE status = 'open'",
        [],
        |r| r.get(0),
    )?;
    let doing = conn.query_row(
        "SELECT COUNT(*) FROM tasks WHERE status = 'doing'",
        [],
        |r| r.get(0),
    )?;
    let done = conn.query_row(
        "SELECT COUNT(*) FROM tasks WHERE status = 'done'",
        [],
        |r| r.get(0),
    )?;
    let overdue = conn.query_row(
        "SELECT COUNT(*) FROM tasks WHERE status != 'done' AND due_at IS NOT NULL AND due_at < ?1",
        params![db::now()],
        |r| r.get(0),
    )?;
    Ok(TaskCounts {
        open,
        doing,
        done,
        overdue,
    })
}

#[tauri::command]
pub fn tasks_list(state: State<'_, Arc<AppState>>) -> AppResult<Vec<Task>> {
    list(&state)
}

#[tauri::command]
pub fn task_create(state: State<'_, Arc<AppState>>, input: NewTask) -> AppResult<Task> {
    create(&state, input)
}

#[tauri::command]
pub fn task_update(
    state: State<'_, Arc<AppState>>,
    id: String,
    patch: TaskPatch,
) -> AppResult<Task> {
    update(&state, &id, patch)
}

#[tauri::command]
pub fn task_delete(state: State<'_, Arc<AppState>>, id: String) -> AppResult<()> {
    delete(&state, &id)
}

#[tauri::command]
pub fn task_counts(state: State<'_, Arc<AppState>>) -> AppResult<TaskCounts> {
    counts(&state)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state() -> Arc<AppState> {
        let dir = std::env::temp_dir().join(format!("novamind-tasks-{}", db::new_id("t")));
        let paths = crate::db::AppPaths::new(dir).unwrap();
        let conn = crate::db::open_in_memory().unwrap();
        Arc::new(AppState::new(paths, conn, crate::settings::Settings::default()).unwrap())
    }

    #[test]
    fn create_complete_and_delete() {
        let state = test_state();
        let task = create(
            &state,
            NewTask {
                title: "Write the release notes".into(),
                notes: String::new(),
                priority: None,
                due_at: None,
                checklist: vec![],
            },
        )
        .unwrap();
        assert_eq!(task.status, "open");
        let updated = update(
            &state,
            &task.id,
            TaskPatch {
                status: Some("done".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(updated.status, "done");
        assert!(updated.completed_at.is_some());
        assert_eq!(counts(&state).unwrap().done, 1);
        delete(&state, &task.id).unwrap();
        assert!(list(&state).unwrap().is_empty());
    }

    #[test]
    fn rejects_empty_titles() {
        let state = test_state();
        let result = create(
            &state,
            NewTask {
                title: "   ".into(),
                notes: String::new(),
                priority: None,
                due_at: None,
                checklist: vec![],
            },
        );
        assert!(result.is_err());
    }

    #[test]
    fn due_tasks_are_returned_once() {
        let state = test_state();
        let task = create(
            &state,
            NewTask {
                title: "Call the dentist".into(),
                notes: String::new(),
                priority: Some("high".into()),
                due_at: Some((chrono::Utc::now() - chrono::Duration::minutes(5)).to_rfc3339()),
                checklist: vec![],
            },
        )
        .unwrap();
        let due = take_due(&state, &db::now()).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].id, task.id);
        assert!(take_due(&state, &db::now()).unwrap().is_empty());
    }
}

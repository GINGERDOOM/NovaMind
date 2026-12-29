//! Automations: scheduled, multi-step jobs that use the same tool layer and the
//! same approval gate as the UI.
//!
//! A run stops and waits whenever a step needs approval; approving the request
//! resumes the run from that point. Nothing destructive happens without the user
//! seeing exactly what is about to run.

use crate::error::{AppError, AppResult};
use crate::models::{Automation, Run, RunStep, Step, ToolOutcome, Trigger};
use crate::state::AppState;
use crate::{audit, db, tasks, tools};
use chrono::TimeZone;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const MAX_STEPS: usize = 12;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub trigger: Trigger,
    pub steps: Vec<Step>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

fn validate(input: &AutomationInput) -> AppResult<()> {
    if input.name.trim().is_empty() {
        return Err(AppError::validation("Give the automation a name."));
    }
    if input.steps.is_empty() {
        return Err(AppError::validation("Add at least one step."));
    }
    if input.steps.len() > MAX_STEPS {
        return Err(AppError::validation(format!(
            "An automation can have at most {MAX_STEPS} steps."
        )));
    }
    for step in &input.steps {
        if tools::risk_of(&step.tool).is_none() {
            return Err(AppError::validation(format!(
                "Unknown step tool “{}”.",
                step.tool
            )));
        }
        if !step.args.is_object() && !step.args.is_null() {
            return Err(AppError::validation("Step arguments must be an object."));
        }
        if step.retries > 5 {
            return Err(AppError::validation("A step can retry at most 5 times."));
        }
        if step.retry_delay_secs > 300 {
            return Err(AppError::validation(
                "Retry delays are limited to 300 seconds.",
            ));
        }
        if let Some(condition) = &step.when {
            for value in [condition.contains.as_ref(), condition.equals.as_ref()]
                .into_iter()
                .flatten()
            {
                if value.chars().count() > 200 {
                    return Err(AppError::validation(
                        "Conditions are limited to 200 characters.",
                    ));
                }
            }
        }
    }
    if let Trigger::Daily { time } = &input.trigger {
        parse_daily(time)?;
    }
    if let Trigger::Interval { minutes } = &input.trigger {
        if *minutes < 1 || *minutes > 60 * 24 * 30 {
            return Err(AppError::validation(
                "Interval must be between 1 minute and 30 days.",
            ));
        }
    }
    Ok(())
}

fn parse_daily(time: &str) -> AppResult<(u32, u32)> {
    let (hour, minute) = time
        .split_once(':')
        .ok_or_else(|| AppError::validation("Daily time must look like 08:30."))?;
    let hour: u32 = hour
        .parse()
        .map_err(|_| AppError::validation("Invalid hour."))?;
    let minute: u32 = minute
        .parse()
        .map_err(|_| AppError::validation("Invalid minute."))?;
    if hour > 23 || minute > 59 {
        return Err(AppError::validation(
            "Time must be between 00:00 and 23:59.",
        ));
    }
    Ok((hour, minute))
}

pub fn next_run_for(trigger: &Trigger, from: chrono::DateTime<chrono::Local>) -> Option<String> {
    match trigger {
        Trigger::Manual | Trigger::Startup => None,
        Trigger::Interval { minutes } => Some(
            (from + chrono::Duration::minutes(*minutes))
                .to_utc()
                .to_rfc3339(),
        ),
        Trigger::Daily { time } => {
            let (hour, minute) = time.split_once(':')?;
            let hour: u32 = hour.parse().ok()?;
            let minute: u32 = minute.parse().ok()?;
            let mut candidate = from
                .date_naive()
                .and_hms_opt(hour, minute, 0)
                .and_then(|naive| chrono::Local.from_local_datetime(&naive).single())?;
            if candidate <= from {
                let tomorrow = from.date_naive() + chrono::Duration::days(1);
                candidate = tomorrow
                    .and_hms_opt(hour, minute, 0)
                    .and_then(|naive| chrono::Local.from_local_datetime(&naive).single())?;
            }
            Some(candidate.to_utc().to_rfc3339())
        }
    }
}

fn map_automation(row: &rusqlite::Row<'_>) -> rusqlite::Result<Automation> {
    let trigger: String = row.get(3)?;
    let steps: String = row.get(4)?;
    Ok(Automation {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        trigger: serde_json::from_str(&trigger).unwrap_or(Trigger::Manual),
        steps: serde_json::from_str(&steps).unwrap_or_default(),
        enabled: row.get::<_, i64>(5)? != 0,
        last_run_at: row.get(6)?,
        next_run_at: row.get(7)?,
        created_at: row.get(8)?,
        awaiting_approval: row.get::<_, i64>(9)? != 0,
    })
}

const SELECT: &str = "SELECT a.id, a.name, a.description, a.trigger, a.steps, a.enabled, a.last_run_at, a.next_run_at, a.created_at,
    (SELECT COUNT(*) FROM runs r WHERE r.automation_id = a.id AND r.status = 'awaiting_approval') > 0
    FROM automations a";

pub fn list(state: &AppState) -> AppResult<Vec<Automation>> {
    let conn = state.conn()?;
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY a.created_at DESC"))?;
    let rows = stmt.query_map([], map_automation)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get(state: &AppState, id: &str) -> AppResult<Automation> {
    let conn = state.conn()?;
    conn.query_row(
        &format!("{SELECT} WHERE a.id = ?1"),
        params![id],
        map_automation,
    )
    .optional()?
    .ok_or_else(|| AppError::not_found("That automation no longer exists."))
}

pub fn create(state: &AppState, input: AutomationInput) -> AppResult<Automation> {
    validate(&input)?;
    let id = db::new_id("aut");
    let now = chrono::Local::now();
    let next = next_run_for(&input.trigger, now);
    let conn = state.conn()?;
    conn.execute(
        "INSERT INTO automations(id, name, description, trigger, steps, enabled, last_run_at, next_run_at, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8)",
        params![
            id,
            input.name.trim(),
            input.description.trim(),
            serde_json::to_string(&input.trigger)?,
            serde_json::to_string(&input.steps)?,
            input.enabled as i64,
            next,
            db::now()
        ],
    )?;
    audit::record(
        &conn,
        "automation",
        &format!("Created automation “{}”", input.name.trim()),
        "",
        "allowed",
    )?;
    drop(conn);
    get(state, &id)
}

pub fn update(state: &AppState, id: &str, input: AutomationInput) -> AppResult<Automation> {
    validate(&input)?;
    let next = next_run_for(&input.trigger, chrono::Local::now());
    let conn = state.conn()?;
    conn.execute(
        "UPDATE automations SET name = ?1, description = ?2, trigger = ?3, steps = ?4, enabled = ?5, next_run_at = ?6 WHERE id = ?7",
        params![
            input.name.trim(),
            input.description.trim(),
            serde_json::to_string(&input.trigger)?,
            serde_json::to_string(&input.steps)?,
            input.enabled as i64,
            next,
            id
        ],
    )?;
    drop(conn);
    get(state, id)
}

pub fn delete(state: &AppState, id: &str) -> AppResult<()> {
    let conn = state.conn()?;
    conn.execute("DELETE FROM automations WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn set_enabled(state: &AppState, id: &str, enabled: bool) -> AppResult<Automation> {
    let automation = get(state, id)?;
    let conn = state.conn()?;
    let next = if enabled {
        next_run_for(&automation.trigger, chrono::Local::now())
    } else {
        None
    };
    conn.execute(
        "UPDATE automations SET enabled = ?1, next_run_at = ?2 WHERE id = ?3",
        params![enabled as i64, next, id],
    )?;
    drop(conn);
    get(state, id)
}

fn append_log(state: &AppState, run_id: &str, entry: RunStep) -> AppResult<Vec<RunStep>> {
    let conn = state.conn()?;
    let raw: String = conn
        .query_row("SELECT log FROM runs WHERE id = ?1", params![run_id], |r| {
            r.get(0)
        })
        .map_err(|_| AppError::not_found("That run no longer exists."))?;
    let mut log: Vec<RunStep> = serde_json::from_str(&raw).unwrap_or_default();
    log.push(entry);
    conn.execute(
        "UPDATE runs SET log = ?1 WHERE id = ?2",
        params![serde_json::to_string(&log)?, run_id],
    )?;
    Ok(log)
}

pub fn runs(state: &AppState, automation_id: Option<&str>, limit: i64) -> AppResult<Vec<Run>> {
    let conn = state.conn()?;
    let sql = "SELECT r.id, r.automation_id, COALESCE(a.name,'(deleted)'), r.started_at, r.finished_at, r.status, r.log
               FROM runs r LEFT JOIN automations a ON a.id = r.automation_id
               WHERE (?1 IS NULL OR r.automation_id = ?1)
               ORDER BY r.started_at DESC LIMIT ?2";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params![automation_id, limit.clamp(1, 100)], |r| {
        let log: String = r.get(6)?;
        Ok(Run {
            id: r.get(0)?,
            automation_id: r.get(1)?,
            automation_name: r.get(2)?,
            started_at: r.get(3)?,
            finished_at: r.get(4)?,
            status: r.get(5)?,
            log: serde_json::from_str(&log).unwrap_or_default(),
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn create_run(state: &AppState, automation_id: &str) -> AppResult<String> {
    let id = db::new_id("run");
    let conn = state.conn()?;
    conn.execute(
        "INSERT INTO runs(id, automation_id, started_at, finished_at, status, log, resume_at) VALUES (?1, ?2, ?3, NULL, 'running', '[]', 0)",
        params![id, automation_id, db::now()],
    )?;
    Ok(id)
}

fn finish_run(state: &AppState, run_id: &str, status: &str, resume_at: usize) -> AppResult<()> {
    let conn = state.conn()?;
    conn.execute(
        "UPDATE runs SET status = ?1, finished_at = ?2, resume_at = ?3 WHERE id = ?4",
        params![status, db::now(), resume_at as i64, run_id],
    )?;
    Ok(())
}

fn set_run_status(state: &AppState, run_id: &str, status: &str, resume_at: usize) -> AppResult<()> {
    let conn = state.conn()?;
    conn.execute(
        "UPDATE runs SET status = ?1, resume_at = ?2 WHERE id = ?3",
        params![status, resume_at as i64, run_id],
    )?;
    Ok(())
}

pub fn start_run(app: &AppHandle, state: &Arc<AppState>, automation_id: &str) -> AppResult<Run> {
    let automation = get(state, automation_id)?;
    let run_id = create_run(state, automation_id)?;
    let app_clone = app.clone();
    let state_clone = state.clone();
    let id_for_task = run_id.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = continue_run(&app_clone, &state_clone, &id_for_task).await {
            let _ = state_clone.conn().map(|conn| {
                let _ = audit::record(
                    &conn,
                    "automation",
                    "Automation failed",
                    &err.message,
                    "error",
                );
            });
            let _ = finish_run(&state_clone, &id_for_task, "failed", 0);
            let _ = app_clone.emit(
                "automation:done",
                json!({ "runId": id_for_task, "status": "failed", "error": err.message }),
            );
        }
    });
    let _ = state.conn().map(|conn| {
        let _ = audit::record(
            &conn,
            "automation",
            &format!("Started automation “{}”", automation.name),
            "",
            "allowed",
        );
    });
    Ok(Run {
        id: run_id,
        automation_id: automation.id,
        automation_name: automation.name,
        started_at: db::now(),
        finished_at: None,
        status: "running".into(),
        log: Vec::new(),
    })
}

fn last_log_text(state: &AppState, run_id: &str) -> AppResult<String> {
    let conn = state.conn()?;
    let raw: String = conn
        .query_row("SELECT log FROM runs WHERE id = ?1", params![run_id], |r| {
            r.get(0)
        })
        .optional()?
        .unwrap_or_else(|| "[]".into());
    let log: Vec<RunStep> = serde_json::from_str(&raw).unwrap_or_default();
    Ok(log
        .last()
        .map(|step| step.detail.clone())
        .unwrap_or_default())
}

/// Run one step, honouring its retry policy. Returns the last outcome; a failed
/// outcome is turned into an error so the caller stops the run.
async fn execute_step(
    state: &Arc<AppState>,
    app: &AppHandle,
    run_id: &str,
    automation_id: &str,
    step: &Step,
    index: usize,
    label: &str,
) -> AppResult<ToolOutcome> {
    let attempts = step.retries.clamp(0, 5) + 1;
    let mut last: Option<AppResult<ToolOutcome>> = None;
    for attempt in 0..attempts {
        let result = tools::execute(
            state,
            &step.tool,
            &step.args,
            tools::Context::Automation,
            Some(run_id),
        )
        .await;
        let succeeded = matches!(&result, Ok(outcome) if outcome.ok && !outcome.needs_approval);
        last = Some(result);
        if succeeded {
            return last.unwrap();
        }
        if state.is_run_cancelled(run_id) {
            break;
        }
        if attempt + 1 < attempts {
            let delay = step.retry_delay_secs.min(300);
            let _ = app.emit(
                "automation:progress",
                json!({
                    "runId": run_id,
                    "automationId": automation_id,
                    "index": index,
                    "status": "retrying",
                    "attempt": attempt + 1,
                    "label": label
                }),
            );
            if delay > 0 {
                tokio::time::sleep(Duration::from_secs(delay)).await;
            }
        }
    }
    match last {
        Some(Ok(outcome)) if outcome.ok => Ok(outcome),
        Some(Ok(outcome)) => Err(AppError::provider(outcome.summary)),
        Some(Err(err)) => Err(err),
        None => Err(AppError::internal("The step did not run.")),
    }
}

/// Execute steps from the run's saved `resume_at` offset.
pub async fn continue_run(app: &AppHandle, state: &Arc<AppState>, run_id: &str) -> AppResult<()> {
    let (automation_id, resume_at): (String, i64) = {
        let conn = state.conn()?;
        conn.query_row(
            "SELECT automation_id, resume_at FROM runs WHERE id = ?1",
            params![run_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?
    };
    let automation = get(state, &automation_id)?;

    let start = resume_at.max(0) as usize;
    let mut previous = last_log_text(state, run_id).unwrap_or_default();
    for (index, step) in automation.steps.iter().enumerate().skip(start) {
        if state.is_run_cancelled(run_id) {
            finish_run(state, run_id, "cancelled", index)?;
            state.clear_run_cancel(run_id);
            let _ = app.emit(
                "automation:done",
                json!({ "runId": run_id, "status": "cancelled" }),
            );
            return Ok(());
        }
        if let Some(condition) = &step.when {
            if !condition.matches(&previous) {
                append_log(
                    state,
                    run_id,
                    RunStep {
                        index,
                        tool: step.tool.clone(),
                        label: if step.label.is_empty() {
                            step.tool.clone()
                        } else {
                            step.label.clone()
                        },
                        status: "skipped".into(),
                        detail: "Condition not met".into(),
                        at: db::now(),
                    },
                )?;
                let _ = app.emit(
                    "automation:progress",
                    json!({ "runId": run_id, "automationId": automation_id, "index": index, "status": "skipped", "detail": "Condition not met" }),
                );
                continue;
            }
        }
        let label = if step.label.is_empty() {
            tools::catalog(state)
                .iter()
                .find(|t| t.name == step.tool)
                .map(|t| t.title.clone())
                .unwrap_or_else(|| step.tool.clone())
        } else {
            step.label.clone()
        };

        let prepared = match tools::prepare(state, &step.tool, &step.args) {
            Ok(p) => p,
            Err(err) => {
                let _ = append_log(
                    state,
                    run_id,
                    RunStep {
                        index,
                        tool: step.tool.clone(),
                        label,
                        status: "failed".into(),
                        detail: err.message.clone(),
                        at: db::now(),
                    },
                );
                finish_run(state, run_id, "failed", index + 1)?;
                let _ = app.emit(
                    "automation:done",
                    json!({ "runId": run_id, "status": "failed", "error": err.message }),
                );
                return Ok(());
            }
        };

        if tools::requires_approval(&step.tool, tools::Context::Automation) {
            let approval_id = tools::request_approval(state, &prepared, Some(run_id))?;
            append_log(
                state,
                run_id,
                RunStep {
                    index,
                    tool: step.tool.clone(),
                    label,
                    status: "awaiting_approval".into(),
                    detail: prepared.detail.clone(),
                    at: db::now(),
                },
            )?;
            set_run_status(state, run_id, "awaiting_approval", index)?;
            let _ = app.emit(
                "automation:progress",
                json!({ "runId": run_id, "automationId": automation_id, "index": index, "status": "awaiting_approval", "approvalId": approval_id }),
            );
            let _ = app.emit("approvals:changed", json!({ "approvalId": approval_id }));
            return Ok(());
        }

        let _ = app.emit(
            "automation:progress",
            json!({ "runId": run_id, "automationId": automation_id, "index": index, "status": "running", "label": label }),
        );
        let outcome = execute_step(state, app, run_id, &automation_id, step, index, &label).await;
        match outcome {
            Ok(outcome) if !outcome.needs_approval => {
                let ok = outcome.ok;
                append_log(
                    state,
                    run_id,
                    RunStep {
                        index,
                        tool: step.tool.clone(),
                        label,
                        status: if ok { "ok".into() } else { "failed".into() },
                        detail: outcome.summary.clone(),
                        at: db::now(),
                    },
                )?;
                let _ = app.emit(
                    "automation:progress",
                    json!({ "runId": run_id, "automationId": automation_id, "index": index, "status": if ok { "ok" } else { "failed" }, "detail": outcome.summary }),
                );
                if !ok {
                    finish_run(state, run_id, "failed", index + 1)?;
                    let _ = app.emit(
                        "automation:done",
                        json!({ "runId": run_id, "status": "failed" }),
                    );
                    return Ok(());
                }
                previous = format!("{}\n{}", outcome.summary, outcome.data);
            }
            Ok(_) => {
                // Should not happen because approval-required tools are handled above.
                let _ = append_log(
                    state,
                    run_id,
                    RunStep {
                        index,
                        tool: step.tool.clone(),
                        label,
                        status: "skipped".into(),
                        detail: "Needs approval".into(),
                        at: db::now(),
                    },
                );
            }
            Err(err) => {
                let _ = append_log(
                    state,
                    run_id,
                    RunStep {
                        index,
                        tool: step.tool.clone(),
                        label,
                        status: "failed".into(),
                        detail: err.message.clone(),
                        at: db::now(),
                    },
                );
                finish_run(state, run_id, "failed", index + 1)?;
                let _ = app.emit(
                    "automation:done",
                    json!({ "runId": run_id, "status": "failed", "error": err.message }),
                );
                return Ok(());
            }
        }
    }

    state.clear_run_cancel(run_id);
    finish_run(state, run_id, "ok", automation.steps.len())?;
    let next = next_run_for(&automation.trigger, chrono::Local::now());
    {
        let conn = state.conn()?;
        conn.execute(
            "UPDATE automations SET last_run_at = ?1, next_run_at = ?2 WHERE id = ?3",
            params![db::now(), next, automation.id],
        )?;
    }
    let _ = app.emit(
        "automation:done",
        json!({ "runId": run_id, "status": "ok" }),
    );
    Ok(())
}

/// Called by the approval handler after the approved step has run.
pub async fn resume_with_result(
    app: &AppHandle,
    state: &Arc<AppState>,
    run_id: &str,
    outcome: &ToolOutcome,
) -> AppResult<()> {
    let resume_at: i64 = {
        let conn = state.conn()?;
        conn.query_row(
            "SELECT resume_at FROM runs WHERE id = ?1",
            params![run_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| AppError::not_found("That run no longer exists."))?
    };
    let (automation_id, steps_raw): (String, String) = {
        let conn = state.conn()?;
        conn.query_row(
            "SELECT a.id, a.steps FROM runs r JOIN automations a ON a.id = r.automation_id WHERE r.id = ?1",
            params![run_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?
    };
    let steps: Vec<Step> = serde_json::from_str(&steps_raw).unwrap_or_default();
    let index = resume_at.max(0) as usize;
    if let Some(step) = steps.get(index) {
        append_log(
            state,
            run_id,
            RunStep {
                index,
                tool: step.tool.clone(),
                label: if step.label.is_empty() {
                    step.tool.clone()
                } else {
                    step.label.clone()
                },
                status: if outcome.ok {
                    "ok".into()
                } else {
                    "failed".into()
                },
                detail: outcome.summary.clone(),
                at: db::now(),
            },
        )?;
    }
    set_run_status(state, run_id, "running", index + 1)?;
    let _ = app.emit("automation:progress", json!({ "runId": run_id, "automationId": automation_id, "index": index, "status": "ok", "detail": outcome.summary }));
    let _ = outcome;
    continue_run(app, state, run_id).await
}

pub fn preview(state: &Arc<AppState>, automation_id: &str) -> AppResult<Value> {
    let automation = get(state, automation_id)?;
    let mut steps = Vec::new();
    for (index, step) in automation.steps.iter().enumerate() {
        let risk = tools::risk_of(&step.tool)
            .map(|r| r.as_str())
            .unwrap_or("unknown");
        let detail = match tools::prepare(state, &step.tool, &step.args) {
            Ok(prepared) => prepared.detail,
            Err(err) => format!("Cannot run: {}", err.message),
        };
        steps.push(json!({
            "index": index,
            "tool": step.tool,
            "label": if step.label.is_empty() { step.tool.clone() } else { step.label.clone() },
            "risk": risk,
            "detail": detail,
        }));
    }
    Ok(json!({ "automation": automation.name, "steps": steps }))
}

fn running_count(state: &AppState) -> i64 {
    state
        .conn()
        .ok()
        .and_then(|conn| {
            conn.query_row(
                "SELECT COUNT(*) FROM runs WHERE status = 'running'",
                [],
                |r| r.get(0),
            )
            .ok()
        })
        .unwrap_or(0)
}

fn due_automations(state: &AppState) -> AppResult<Vec<Automation>> {
    let conn = state.conn()?;
    let now = db::now();
    let mut stmt = conn.prepare(&format!(
        "{SELECT} WHERE a.enabled = 1 AND a.next_run_at IS NOT NULL AND a.next_run_at <= ?1
         AND NOT EXISTS (SELECT 1 FROM runs r WHERE r.automation_id = a.id AND r.status IN ('running','awaiting_approval'))
         ORDER BY a.next_run_at ASC LIMIT 5"
    ))?;
    let rows = stmt.query_map(params![now], map_automation)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub async fn scheduler_tick(app: &AppHandle, state: &Arc<AppState>) {
    let concurrency = state.settings().automation_concurrency.max(1);
    let mut running = running_count(state);

    for automation in due_automations(state).unwrap_or_default() {
        if running >= concurrency {
            break;
        }
        if let Ok(run) = start_run(app, state, &automation.id) {
            running += 1;
            let _ = app.emit(
                "automation:started",
                json!({ "runId": run.id, "automationId": automation.id }),
            );
        }
        // Always advance the schedule, otherwise a failing automation would loop.
        let next = next_run_for(&automation.trigger, chrono::Local::now());
        if let Ok(conn) = state.conn() {
            let _ = conn.execute(
                "UPDATE automations SET next_run_at = ?1 WHERE id = ?2",
                params![next, automation.id],
            );
        }
    }

    if let Ok(due) = tasks::take_due(state, &db::now()) {
        for task in due {
            let _ = app.emit("task:due", json!({ "task": task }));
        }
    }
}

pub fn spawn_scheduler(app: AppHandle, state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(20)).await;
            scheduler_tick(&app, &state).await;
            if let Ok(Some(summary)) = crate::backup::scheduled_tick(&state) {
                let _ = app.emit("backup:done", json!(summary));
            }
        }
    });
}

/// Automations marked "on startup" run once, shortly after the window opens.
pub fn run_startup_automations(app: AppHandle, state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let automations = list(&state).unwrap_or_default();
        for automation in automations {
            if automation.enabled && matches!(automation.trigger, Trigger::Startup) {
                let _ = start_run(&app, &state, &automation.id);
            }
        }
    });
}

#[tauri::command]
pub fn automations_list(state: State<'_, Arc<AppState>>) -> AppResult<Vec<Automation>> {
    list(&state)
}

/// Stop a run. Running engines stop after the current step; a run that is
/// waiting for approval is cancelled immediately and its request denied.
pub fn cancel_run(app: &AppHandle, state: &Arc<AppState>, id: &str) -> AppResult<()> {
    state.cancel_run(id);
    let run: Option<(String, i64)> = {
        let conn = state.conn()?;
        conn.query_row(
            "SELECT status, resume_at FROM runs WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
    };
    if let Some((status, resume_at)) = run {
        if status == "awaiting_approval" {
            {
                let conn = state.conn()?;
                conn.execute(
                    "UPDATE approvals SET status = 'denied', decided_at = ?1 WHERE run_id = ?2 AND status = 'pending'",
                    params![db::now(), id],
                )?;
            }
            finish_run(state, id, "cancelled", resume_at.max(0) as usize)?;
            state.clear_run_cancel(id);
            let _ = app.emit(
                "automation:done",
                json!({ "runId": id, "status": "cancelled" }),
            );
        }
    }
    Ok(())
}

#[tauri::command]
pub fn automation_cancel(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> AppResult<()> {
    let state = state.inner().clone();
    cancel_run(&app, &state, &id)
}

#[tauri::command]
pub fn automation_cancel_active(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    automation_id: String,
) -> AppResult<bool> {
    let state = state.inner().clone();
    let run_id: Option<String> = {
        let conn = state.conn()?;
        conn.query_row(
            "SELECT id FROM runs WHERE automation_id = ?1 AND status IN ('running','awaiting_approval') ORDER BY started_at DESC LIMIT 1",
            params![automation_id],
            |r| r.get(0),
        )
        .optional()?
    };
    if let Some(run_id) = run_id {
        cancel_run(&app, &state, &run_id)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
pub fn automations_export_to(state: State<'_, Arc<AppState>>, path: String) -> AppResult<String> {
    let bundle = export_bundle(&state)?;
    let target = std::path::PathBuf::from(path.trim());
    if target.as_os_str().is_empty() {
        return Err(AppError::validation("Choose where to save the file."));
    }
    if let Some(parent) = target.parent() {
        if !parent.exists() {
            return Err(AppError::validation("That folder does not exist."));
        }
    }
    std::fs::write(&target, serde_json::to_vec_pretty(&bundle)?)?;
    if let Ok(conn) = state.conn() {
        let _ = audit::record(
            &conn,
            "automation",
            "Exported automation definitions",
            &target.to_string_lossy(),
            "allowed",
        );
    }
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
pub fn automations_import_file(
    state: State<'_, Arc<AppState>>,
    path: String,
) -> AppResult<Vec<Automation>> {
    let bytes = std::fs::read(path.trim())?;
    if bytes.len() > 2_000_000 {
        return Err(AppError::validation(
            "That file is too large to be an automation export.",
        ));
    }
    let data: Value = serde_json::from_slice(&bytes)
        .map_err(|_| AppError::validation("That file is not valid JSON."))?;
    import_bundle(&state, data)
}

pub fn export_bundle(state: &AppState) -> AppResult<Value> {
    let automations = list(state)?;
    let items: Vec<Value> = automations
        .iter()
        .map(|automation| {
            json!({
                "name": automation.name,
                "description": automation.description,
                "trigger": automation.trigger,
                "steps": automation.steps,
                "enabled": automation.enabled
            })
        })
        .collect();
    Ok(json!({
        "format": "novamind-automations",
        "version": 1,
        "exportedAt": db::now(),
        "automations": items
    }))
}

#[tauri::command]
pub fn automations_export(state: State<'_, Arc<AppState>>) -> AppResult<Value> {
    export_bundle(&state)
}

pub fn import_bundle(state: &AppState, data: Value) -> AppResult<Vec<Automation>> {
    let items = data
        .get("automations")
        .and_then(|value| value.as_array())
        .cloned()
        .or_else(|| data.as_array().cloned())
        .ok_or_else(|| AppError::validation("That file does not contain automations."))?;
    if items.is_empty() {
        return Err(AppError::validation("That file contains no automations."));
    }
    let mut created = Vec::new();
    for item in items.into_iter().take(200) {
        let input: AutomationInput = serde_json::from_value(item)
            .map_err(|e| AppError::validation(format!("Invalid automation: {e}")))?;
        validate(&input)?;
        created.push(create(state, input)?);
    }
    Ok(created)
}

#[tauri::command]
pub fn automations_import(
    state: State<'_, Arc<AppState>>,
    data: Value,
) -> AppResult<Vec<Automation>> {
    import_bundle(&state, data)
}

#[tauri::command]
pub fn automation_create(
    state: State<'_, Arc<AppState>>,
    input: AutomationInput,
) -> AppResult<Automation> {
    create(&state, input)
}

#[tauri::command]
pub fn automation_update(
    state: State<'_, Arc<AppState>>,
    id: String,
    input: AutomationInput,
) -> AppResult<Automation> {
    update(&state, &id, input)
}

#[tauri::command]
pub fn automation_delete(state: State<'_, Arc<AppState>>, id: String) -> AppResult<()> {
    delete(&state, &id)
}

#[tauri::command]
pub fn automation_toggle(
    state: State<'_, Arc<AppState>>,
    id: String,
    enabled: bool,
) -> AppResult<Automation> {
    set_enabled(&state, &id, enabled)
}

#[tauri::command]
pub fn automation_run(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> AppResult<Run> {
    start_run(&app, &state, &id)
}

#[tauri::command]
pub fn automation_preview(state: State<'_, Arc<AppState>>, id: String) -> AppResult<Value> {
    preview(&state, &id)
}

#[tauri::command]
pub fn runs_list(
    state: State<'_, Arc<AppState>>,
    automation_id: Option<String>,
    limit: Option<i64>,
) -> AppResult<Vec<Run>> {
    runs(&state, automation_id.as_deref(), limit.unwrap_or(30))
}

/// Close the window's in-flight run when the app is asked to quit.
pub fn cancel_all(app: &AppHandle) {
    if let Some(state) = app.try_state::<Arc<AppState>>() {
        if let Ok(conn) = state.conn() {
            let _ = conn.execute(
                "UPDATE runs SET status = 'cancelled', finished_at = ?1 WHERE status = 'running'",
                params![db::now()],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_schedule_is_in_the_future() {
        let now = chrono::Local::now();
        let next = next_run_for(
            &Trigger::Daily {
                time: "08:30".into(),
            },
            now,
        )
        .unwrap();
        let parsed = chrono::DateTime::parse_from_rfc3339(&next).unwrap();
        assert!(parsed.to_utc() > now.to_utc());
    }

    #[test]
    fn interval_schedule_adds_minutes() {
        let now = chrono::Local::now();
        let next = next_run_for(&Trigger::Interval { minutes: 15 }, now).unwrap();
        let parsed = chrono::DateTime::parse_from_rfc3339(&next).unwrap();
        let diff = parsed.to_utc() - now.to_utc();
        assert!(diff.num_seconds() >= 14 * 60 && diff.num_seconds() <= 16 * 60);
    }

    #[test]
    fn manual_has_no_schedule() {
        assert!(next_run_for(&Trigger::Manual, chrono::Local::now()).is_none());
        assert!(next_run_for(&Trigger::Startup, chrono::Local::now()).is_none());
    }

    #[test]
    fn validation_rejects_bad_input() {
        let bad = AutomationInput {
            name: " ".into(),
            description: String::new(),
            trigger: Trigger::Manual,
            steps: vec![],
            enabled: true,
        };
        assert!(validate(&bad).is_err());
        let bad_time = AutomationInput {
            name: "Nightly".into(),
            description: String::new(),
            trigger: Trigger::Daily {
                time: "25:99".into(),
            },
            steps: vec![Step {
                tool: "system.stats".into(),
                args: json!({}),
                label: String::new(),
                ..Default::default()
            }],
            enabled: true,
        };
        assert!(validate(&bad_time).is_err());
    }

    fn test_state() -> Arc<AppState> {
        let dir = std::env::temp_dir().join(format!("novamind-autos-{}", db::new_id("t")));
        let paths = crate::db::AppPaths::new(dir).unwrap();
        let conn = crate::db::open_in_memory().unwrap();
        Arc::new(AppState::new(paths, conn, crate::settings::Settings::default()).unwrap())
    }

    #[test]
    fn create_and_update_do_not_deadlock() {
        let state = test_state();
        let input = AutomationInput {
            name: "Morning".into(),
            description: String::new(),
            trigger: Trigger::Daily {
                time: "08:30".into(),
            },
            steps: vec![Step {
                tool: "system.stats".into(),
                args: json!({}),
                label: "Check".into(),
                ..Default::default()
            }],
            enabled: true,
        };
        let created = create(&state, input.clone()).expect("create");
        let mut changed = input;
        changed.name = "Evening".into();
        let updated = update(&state, &created.id, changed).expect("update");
        assert_eq!(updated.name, "Evening");
        let disabled = set_enabled(&state, &created.id, false).expect("toggle");
        assert!(!disabled.enabled);
    }

    #[test]
    fn export_and_import_roundtrip() {
        let state = test_state();
        let input = AutomationInput {
            name: "Brief".into(),
            description: "Checks the machine".into(),
            trigger: Trigger::Interval { minutes: 60 },
            steps: vec![Step {
                tool: "system.stats".into(),
                args: json!({}),
                label: "Check".into(),
                ..Default::default()
            }],
            enabled: true,
        };
        create(&state, input).unwrap();
        let bundle = export_bundle(&state).unwrap();
        assert_eq!(bundle["automations"].as_array().unwrap().len(), 1);
        let imported = import_bundle(&state, bundle).unwrap();
        assert_eq!(imported.len(), 1);
        assert_eq!(list(&state).unwrap().len(), 2);
    }

    #[test]
    fn validation_accepts_a_simple_automation() {
        let good = AutomationInput {
            name: "Daily brief".into(),
            description: String::new(),
            trigger: Trigger::Daily {
                time: "08:30".into(),
            },
            steps: vec![Step {
                tool: "system.stats".into(),
                args: json!({}),
                label: "Check the machine".into(),
                ..Default::default()
            }],
            enabled: true,
        };
        assert!(validate(&good).is_ok());
    }
}

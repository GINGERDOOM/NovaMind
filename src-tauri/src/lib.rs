//! NovaMind backend entry point: state wiring, window lifecycle and the commands
//! the interface is allowed to call.

pub mod audit;
pub mod automations;
pub mod backup;
pub mod chat;
pub mod db;
pub mod error;
pub mod extract;
pub mod knowledge;
pub mod models;
pub mod notes;
pub mod ocr;
pub mod plugins;
pub mod projects;
pub mod providers;
pub mod research;
pub mod search;
pub mod secrets;
pub mod security;
pub mod selftest;
pub mod settings;
pub mod state;
pub mod system;
pub mod tasks;
pub mod text;
pub mod tools;

use crate::error::{AppError, AppResult};
use crate::models::Bootstrap;
use crate::settings::Settings;
use crate::state::AppState;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_opener::OpenerExt;

fn empty_stats() -> crate::models::SystemStats {
    crate::models::SystemStats {
        cpu_percent: 0.0,
        mem_used_bytes: 0,
        mem_total_bytes: 0,
        disk_free_bytes: 0,
        disk_total_bytes: 0,
        app_mem_bytes: 0,
        process_count: 0,
        uptime_secs: 0,
    }
}

#[tauri::command]
async fn app_bootstrap(app: AppHandle, state: State<'_, Arc<AppState>>) -> AppResult<Bootstrap> {
    let state = state.inner().clone();
    let settings = state.settings();
    let providers = providers::provider_statuses(&state, false).await;
    let counts = {
        let conn = state.conn()?;
        crate::models::Counts {
            conversations: conn
                .query_row("SELECT COUNT(*) FROM conversations", [], |r| r.get(0))?,
            documents: conn.query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))?,
            tasks_open: conn.query_row(
                "SELECT COUNT(*) FROM tasks WHERE status != 'done'",
                [],
                |r| r.get(0),
            )?,
            automations: conn.query_row("SELECT COUNT(*) FROM automations", [], |r| r.get(0))?,
        }
    };
    let pending = tools::pending_approvals(&state)?;
    let stats = system::stats(&state).unwrap_or_else(|_| empty_stats());
    Ok(Bootstrap {
        settings,
        providers,
        app_version: app.package_info().version.to_string(),
        data_dir: state.paths.data.to_string_lossy().to_string(),
        db_bytes: std::fs::metadata(&state.paths.db)
            .map(|m| m.len())
            .unwrap_or(0),
        library_bytes: system::dir_size(&state.paths.library),
        has_api_key: secrets::get_cloud_key().is_some(),
        key_store: secrets::store_label(),
        stats,
        counts,
        pending_approvals: pending,
    })
}

#[tauri::command]
fn settings_get(state: State<'_, Arc<AppState>>) -> AppResult<Settings> {
    Ok(state.settings())
}

#[tauri::command]
fn settings_set(state: State<'_, Arc<AppState>>, settings: Settings) -> AppResult<Settings> {
    let previous = state.settings();
    if settings.privacy_mode == "strict" && settings.cloud_enabled {
        return Err(AppError::validation(
            "Strict privacy mode blocks cloud models. Turn off cloud access or switch privacy mode first.",
        ));
    }
    if settings.cloud_enabled && !previous.cloud_enabled && secrets::get_cloud_key().is_none() {
        return Err(AppError::validation(
            "Add an API key before enabling cloud models.",
        ));
    }
    let saved = state.set_settings(settings)?;
    if let Ok(conn) = state.conn() {
        let _ = audit::record(&conn, "settings", "Settings updated", "", "allowed");
    }
    Ok(saved)
}

#[tauri::command]
async fn providers_list(
    state: State<'_, Arc<AppState>>,
    refresh: Option<bool>,
) -> AppResult<Vec<models::ProviderStatus>> {
    Ok(providers::provider_statuses(&state, refresh.unwrap_or(false)).await)
}

#[tauri::command]
fn secret_status(state: State<'_, Arc<AppState>>) -> AppResult<serde_json::Value> {
    let settings = state.settings();
    Ok(serde_json::json!({
        "hasKey": secrets::get_cloud_key().is_some(),
        "store": secrets::store_label(),
        "cloudEnabled": settings.cloud_enabled,
        "privacyMode": settings.privacy_mode
    }))
}

#[tauri::command]
fn secret_set(state: State<'_, Arc<AppState>>, key: String) -> AppResult<serde_json::Value> {
    secrets::set_cloud_key(&key)?;
    if let Ok(conn) = state.conn() {
        let _ = audit::record(&conn, "secret", "Cloud API key updated", "", "allowed");
    }
    Ok(
        serde_json::json!({ "hasKey": secrets::get_cloud_key().is_some(), "store": secrets::store_label() }),
    )
}

#[tauri::command]
fn secret_clear(state: State<'_, Arc<AppState>>) -> AppResult<serde_json::Value> {
    secrets::clear_cloud_key()?;
    if let Ok(conn) = state.conn() {
        let _ = audit::record(&conn, "secret", "Cloud API key removed", "", "allowed");
    }
    Ok(serde_json::json!({ "hasKey": false, "store": secrets::store_label() }))
}

#[tauri::command]
fn audit_list(
    state: State<'_, Arc<AppState>>,
    limit: Option<i64>,
) -> AppResult<Vec<models::AuditEntry>> {
    let conn = state.conn()?;
    audit::list(&conn, limit.unwrap_or(200))
}

#[tauri::command]
fn audit_clear(state: State<'_, Arc<AppState>>) -> AppResult<()> {
    let conn = state.conn()?;
    audit::clear(&conn)
}

#[tauri::command]
fn system_stats(state: State<'_, Arc<AppState>>) -> AppResult<models::SystemStats> {
    system::stats(&state)
}

#[tauri::command]
fn open_external(app: AppHandle, url: String) -> AppResult<()> {
    let safe = security::check_url(&url)?;
    app.opener()
        .open_url(safe.url.to_string(), None::<&str>)
        .map_err(|e| AppError::io(format!("Could not open the link: {e}")))
}

#[tauri::command]
fn reveal_path(app: AppHandle, state: State<'_, Arc<AppState>>, path: String) -> AppResult<()> {
    let mut roots = state.settings().root_paths();
    roots.push(state.paths.library.clone());
    roots.push(state.paths.exports.clone());
    roots.push(state.paths.trash.clone());
    let resolved = security::resolve_within(&roots, &path, true)?;
    app.opener()
        .reveal_item_in_dir(&resolved)
        .map_err(|e| AppError::io(format!("Could not reveal that folder: {e}")))
}

#[tauri::command]
fn window_minimize(window: WebviewWindow) -> AppResult<()> {
    window.minimize().map_err(Into::into)
}

#[tauri::command]
fn window_toggle_maximize(window: WebviewWindow) -> AppResult<bool> {
    let maximized = window.is_maximized().unwrap_or(false);
    if maximized {
        window.unmaximize()?;
    } else {
        window.maximize()?;
    }
    Ok(!maximized)
}

#[tauri::command]
fn window_close(window: WebviewWindow) -> AppResult<()> {
    window.close().map_err(Into::into)
}

#[tauri::command]
fn ocr_availability() -> serde_json::Value {
    let (tesseract, poppler) = ocr::availability();
    serde_json::json!({
        "tesseract": tesseract,
        "pdftoppm": poppler
    })
}

fn setup_tray(app: &mut tauri::App) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show NovaMind", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit NovaMind", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("NovaMind")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

#[tauri::command]
fn app_info(app: AppHandle, state: State<'_, Arc<AppState>>) -> AppResult<serde_json::Value> {
    Ok(serde_json::json!({
        "version": app.package_info().version.to_string(),
        "dataDir": state.paths.data.to_string_lossy(),
        "library": state.paths.library.to_string_lossy(),
        "platform": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "networkAllowed": state.settings().allow_network
    }))
}

/// Pick sensible starting folders so the app is useful on first launch, without
/// granting access to the whole disk.
fn default_roots(app: &AppHandle) -> Vec<String> {
    let resolver = app.path();
    let candidates: Vec<Option<PathBuf>> = vec![
        resolver.document_dir().ok(),
        resolver.download_dir().ok(),
        resolver.desktop_dir().ok(),
    ];
    let mut roots: Vec<String> = Vec::new();
    for candidate in candidates.into_iter().flatten() {
        if let Ok(canonical) = candidate.canonicalize() {
            // Windows canonicalisation adds the `\\?\` verbatim prefix. Keep the
            // stored path friendly: the guard canonicalises again when it checks.
            let value = canonical
                .to_string_lossy()
                .trim_start_matches(r"\\?\")
                .to_string();
            if !roots.contains(&value) {
                roots.push(value);
            }
        }
    }
    roots
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            setup_tray(app)?;
            let data_dir = app.path().app_data_dir()?;
            let paths = db::AppPaths::new(data_dir)?;
            let conn = db::open(&paths.db)?;
            let mut settings = Settings::load(&conn)?;
            if settings.roots.is_empty() {
                settings.roots = default_roots(&app.handle().clone());
                settings.normalize();
                settings.save(&conn)?;
            }
            let state = Arc::new(AppState::new(paths, conn, settings)?);
            app.manage(state.clone());
            automations::spawn_scheduler(app.handle().clone(), state.clone());
            automations::run_startup_automations(app.handle().clone(), state);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let keep_running = window.state::<Arc<AppState>>().settings().keep_in_tray;
                if keep_running {
                    api.prevent_close();
                    let _ = window.hide();
                    return;
                }
                automations::cancel_all(&window.app_handle().clone());
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_bootstrap,
            settings_get,
            settings_set,
            providers_list,
            secret_status,
            secret_set,
            secret_clear,
            audit_list,
            audit_clear,
            system_stats,
            open_external,
            reveal_path,
            window_minimize,
            window_toggle_maximize,
            window_close,
            app_info,
            chat::conversations_list,
            chat::conversation_get,
            chat::conversation_new,
            chat::conversation_rename,
            chat::conversation_delete,
            chat::conversation_pin,
            chat::conversation_export,
            chat::conversation_export_to,
            chat::chat_send,
            chat::chat_cancel,
            chat::chat_active,
            knowledge::knowledge_list,
            knowledge::knowledge_import,
            knowledge::knowledge_search,
            knowledge::knowledge_delete,
            knowledge::knowledge_summarise,
            knowledge::knowledge_export,
            research::research_run,
            research::research_save,
            research::research_list,
            research::research_delete,
            tasks::tasks_list,
            tasks::task_create,
            tasks::task_update,
            tasks::task_delete,
            tasks::task_counts,
            automations::automations_list,
            automations::automation_create,
            automations::automation_update,
            automations::automation_delete,
            automations::automation_toggle,
            automations::automation_run,
            automations::automation_preview,
            automations::runs_list,
            tools::tools_catalog,
            tools::tool_run,
            tools::approvals_pending,
            tools::approvals_approve,
            tools::approvals_deny,
            tools::scripts_list,
            tools::scripts_add,
            tools::scripts_remove,
            notes::notes_list,
            notes::note_create,
            notes::note_update,
            notes::note_delete,
            backup::backup_create,
            backup::backup_create_to,
            backup::backup_restore,
            backup::backup_history,
            backup::backup_passphrase_status,
            backup::backup_set_passphrase,
            backup::backup_run_now,
            backup::backup_prune_now,
            backup::data_summary,
            backup::data_wipe,
            knowledge::knowledge_reindex,
            knowledge::knowledge_refresh_embeddings,
            knowledge::knowledge_refresh_all,
            projects::projects_list,
            projects::project_create,
            projects::project_rename,
            projects::project_delete,
            projects::conversation_set_project,
            plugins::plugins_list,
            plugins::plugin_install,
            plugins::plugin_enable,
            plugins::plugin_remove,
            plugins::plugin_verify_all,
            automations::automation_cancel,
            automations::automation_cancel_active,
            automations::automations_export,
            automations::automations_export_to,
            automations::automations_import,
            automations::automations_import_file,
            ocr_availability,
        ])
        .run(tauri::generate_context!())
        .expect("NovaMind failed to start");
}

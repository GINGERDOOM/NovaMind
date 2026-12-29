//! Tools that touch the machine.
//!
//! Every tool declares a risk level:
//! * `safe` — read-only, no approval needed.
//! * `approval` — changes files or runs a script; the user must approve each call.
//! * `network` — leaves the device; requires network permission, and approval when
//!   invoked from an automation.
//!
//! Approval is enforced server-side. The UI cannot bypass it by calling the tool
//! directly: risky tools always create a pending approval and return, and the
//! actual work happens only in `approvals_approve`.

use crate::error::{AppError, AppResult};
use crate::models::{ChecklistItem, ToolArg, ToolInfo, ToolOutcome};
use crate::state::AppState;
use crate::{audit, db, extract, knowledge, security, system, text};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    Safe,
    Approval,
    Network,
}

impl Risk {
    pub fn as_str(&self) -> &'static str {
        match self {
            Risk::Safe => "safe",
            Risk::Approval => "approval",
            Risk::Network => "network",
        }
    }
}

pub fn risk_of(tool: &str) -> Option<Risk> {
    if tool.starts_with("plugin.") {
        return Some(Risk::Approval);
    }
    Some(match tool {
        "fs.list" | "fs.read" | "fs.search" | "system.stats" | "knowledge.search" => Risk::Safe,
        "doc.summarise" => Risk::Safe,
        "reminder.create" => Risk::Safe,
        "fs.write" | "fs.move" | "fs.trash" | "archive.zip" | "script.run" | "doc.ocr" => {
            Risk::Approval
        }
        "web.fetch" => Risk::Network,
        _ => return None,
    })
}

fn arg(name: &str, label: &str, kind: &str, required: bool, placeholder: Option<&str>) -> ToolArg {
    ToolArg {
        name: name.into(),
        label: label.into(),
        kind: kind.into(),
        required,
        placeholder: placeholder.map(|p| p.into()),
    }
}

pub fn catalog(state: &AppState) -> Vec<ToolInfo> {
    let settings = state.settings();
    let has_roots = !settings.root_paths().is_empty();
    let scripts = count_scripts(state).unwrap_or(0);
    let mut tools = vec![
        ToolInfo {
            name: "fs.list".into(),
            title: "List a folder".into(),
            description: "Shows files and folders inside an approved location. Read-only.".into(),
            risk: "safe".into(),
            args: vec![arg("path", "Folder", "path", false, Some("Leave empty for your first approved folder"))],
            available: has_roots,
            unavailable_reason: if has_roots { None } else { Some("Approve a folder in Settings → Permissions first.".into()) },
        },
        ToolInfo {
            name: "fs.search".into(),
            title: "Search files".into(),
            description: "Finds files by name inside an approved location. Read-only.".into(),
            risk: "safe".into(),
            args: vec![
                arg("query", "File name contains", "text", true, Some("invoice")),
                arg("path", "Folder", "path", false, None),
            ],
            available: has_roots,
            unavailable_reason: if has_roots { None } else { Some("Approve a folder in Settings → Permissions first.".into()) },
        },
        ToolInfo {
            name: "fs.read".into(),
            title: "Read a file".into(),
            description: "Reads a text file so NovaMind can answer questions about it.".into(),
            risk: "safe".into(),
            args: vec![arg("path", "File", "path", true, None)],
            available: has_roots,
            unavailable_reason: if has_roots { None } else { Some("Approve a folder in Settings → Permissions first.".into()) },
        },
        ToolInfo {
            name: "doc.summarise".into(),
            title: "Summarise a document".into(),
            description: "Extracts text from a PDF, DOCX or text file and summarises it locally.".into(),
            risk: "safe".into(),
            args: vec![arg("path", "Document", "path", true, None)],
            available: has_roots,
            unavailable_reason: if has_roots { None } else { Some("Approve a folder in Settings → Permissions first.".into()) },
        },
        ToolInfo {
            name: "fs.write".into(),
            title: "Create or overwrite a file".into(),
            description: "Writes a text file inside an approved location. Asks for approval.".into(),
            risk: "approval".into(),
            args: vec![
                arg("path", "File", "path", true, None),
                arg("content", "Content", "text", true, None),
            ],
            available: has_roots,
            unavailable_reason: if has_roots { None } else { Some("Approve a folder in Settings → Permissions first.".into()) },
        },
        ToolInfo {
            name: "fs.move".into(),
            title: "Move or rename".into(),
            description: "Moves a file or folder inside your approved locations. Asks for approval.".into(),
            risk: "approval".into(),
            args: vec![arg("from", "From", "path", true, None), arg("to", "To", "path", true, None)],
            available: has_roots,
            unavailable_reason: if has_roots { None } else { Some("Approve a folder in Settings → Permissions first.".into()) },
        },
        ToolInfo {
            name: "fs.trash".into(),
            title: "Move to NovaMind trash".into(),
            description: "Moves files to a recoverable trash folder inside NovaMind's data. Asks for approval.".into(),
            risk: "approval".into(),
            args: vec![arg("paths", "Files", "text", true, Some("One path per line"))],
            available: has_roots,
            unavailable_reason: if has_roots { None } else { Some("Approve a folder in Settings → Permissions first.".into()) },
        },
        ToolInfo {
            name: "archive.zip".into(),
            title: "Zip a folder".into(),
            description: "Compresses a folder into a .zip archive. Asks for approval.".into(),
            risk: "approval".into(),
            args: vec![arg("path", "Folder", "path", true, None), arg("target", "Archive path", "path", false, None)],
            available: has_roots,
            unavailable_reason: if has_roots { None } else { Some("Approve a folder in Settings → Permissions first.".into()) },
        },
        ToolInfo {
            name: "script.run".into(),
            title: "Run an approved script".into(),
            description: "Runs one of the scripts you registered, with arguments, no shell. Asks for approval each time.".into(),
            risk: "approval".into(),
            args: vec![arg("script_id", "Script", "select", true, None)],
            available: scripts > 0,
            unavailable_reason: if scripts > 0 { None } else { Some("Register a script in Settings → Extensions first.".into()) },
        },
        ToolInfo {
            name: "web.fetch".into(),
            title: "Fetch a web page".into(),
            description: "Downloads a public page and extracts its text. Private addresses are blocked.".into(),
            risk: "network".into(),
            args: vec![arg("url", "URL", "text", true, Some("https://example.com/article"))],
            available: settings.allow_network,
            unavailable_reason: if settings.allow_network { None } else { Some("Turn on network access in Settings → Privacy.".into()) },
        },
        ToolInfo {
            name: "knowledge.search".into(),
            title: "Search the knowledge base".into(),
            description: "Searches your imported documents with keyword and semantic ranking.".into(),
            risk: "safe".into(),
            args: vec![
                arg("query", "Query", "text", true, None),
                arg("limit", "Results", "number", false, Some("8")),
            ],
            available: true,
            unavailable_reason: None,
        },
        ToolInfo {
            name: "system.stats".into(),
            title: "System status".into(),
            description: "CPU, memory, disk and process count for this machine.".into(),
            risk: "safe".into(),
            args: vec![],
            available: true,
            unavailable_reason: None,
        },
        ToolInfo {
            name: "reminder.create".into(),
            title: "Create a reminder".into(),
            description: "Adds a task with an optional due time to your task list.".into(),
            risk: "safe".into(),
            args: vec![
                arg("title", "Reminder", "text", true, None),
                arg("at", "Due (ISO date or time)", "text", false, Some("2026-01-31T09:00")),
            ],
            available: true,
            unavailable_reason: None,
        },
        ToolInfo {
            name: "doc.ocr".into(),
            title: "Read a scanned document (OCR)".into(),
            description: "Runs the local OCR engine (Tesseract, plus Poppler for PDFs) when OCR is enabled in Settings.".into(),
            risk: "approval".into(),
            args: vec![arg("path", "Scanned file", "path", true, None)],
            available: settings.ocr_enabled,
            unavailable_reason: if settings.ocr_enabled {
                None
            } else {
                Some("Enable OCR in Settings → Extensions first.".into())
            },
        },
    ];
    tools.extend(crate::plugins::catalog(state));
    tools
}

fn count_scripts(state: &AppState) -> AppResult<i64> {
    let conn = state.conn()?;
    Ok(conn.query_row("SELECT COUNT(*) FROM scripts", [], |r| r.get(0))?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context {
    Manual,
    Automation,
}

pub fn requires_approval(tool: &str, context: Context) -> bool {
    match risk_of(tool) {
        Some(Risk::Approval) => true,
        Some(Risk::Network) => context == Context::Automation,
        _ => false,
    }
}

pub struct Prepared {
    pub tool: String,
    pub args: Value,
    pub title: String,
    pub detail: String,
}

/// Validate arguments and describe the action for the approval dialog.
pub fn prepare(state: &AppState, tool: &str, args: &Value) -> AppResult<Prepared> {
    let risk =
        risk_of(tool).ok_or_else(|| AppError::validation(format!("Unknown tool “{tool}”.")))?;
    let string_arg = |key: &str| -> Option<String> {
        args.get(key)
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let roots = state.settings().root_paths();

    let (title, detail) = match tool {
        "fs.list" => {
            let path = string_arg("path").unwrap_or_else(|| {
                roots
                    .first()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default()
            });
            if path.is_empty() {
                return Err(AppError::permission("No approved folder yet."));
            }
            let resolved = security::resolve_within(&roots, &path, true)?;
            (
                "List folder",
                format!("Read the contents of {}", resolved.display()),
            )
        }
        "fs.search" => {
            let query = string_arg("query")
                .ok_or_else(|| AppError::validation("A search term is required."))?;
            let path = string_arg("path").unwrap_or_else(|| {
                roots
                    .first()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default()
            });
            let resolved = security::resolve_within(&roots, &path, true)?;
            (
                "Search files",
                format!("Find files matching “{query}” under {}", resolved.display()),
            )
        }
        "fs.read" => {
            let path =
                string_arg("path").ok_or_else(|| AppError::validation("A file is required."))?;
            let resolved = security::resolve_within(&roots, &path, true)?;
            if resolved.is_dir() {
                return Err(AppError::validation("That is a folder, not a file."));
            }
            ("Read file", format!("Read {}", resolved.display()))
        }
        "doc.summarise" => {
            let path = string_arg("path")
                .ok_or_else(|| AppError::validation("A document is required."))?;
            let resolved = security::resolve_within(&roots, &path, true)?;
            (
                "Summarise document",
                format!("Extract and summarise {}", resolved.display()),
            )
        }
        "fs.write" => {
            let path = string_arg("path")
                .ok_or_else(|| AppError::validation("A destination file is required."))?;
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if content.trim().is_empty() {
                return Err(AppError::validation("There is no content to write."));
            }
            let resolved = security::resolve_within(&roots, &path, false)?;
            let exists = resolved.exists();
            (
                if exists {
                    "Overwrite file"
                } else {
                    "Create file"
                },
                format!(
                    "{} {} with {} characters.{}",
                    if exists { "Overwrite" } else { "Create" },
                    resolved.display(),
                    content.chars().count(),
                    if exists {
                        " The existing content will be lost."
                    } else {
                        ""
                    }
                ),
            )
        }
        "fs.move" => {
            let from = string_arg("from")
                .ok_or_else(|| AppError::validation("A source path is required."))?;
            let to = string_arg("to")
                .ok_or_else(|| AppError::validation("A destination path is required."))?;
            let source = security::resolve_within(&roots, &from, true)?;
            let target = security::resolve_within(&roots, &to, false)?;
            (
                "Move",
                format!("Move {} to {}", source.display(), target.display()),
            )
        }
        "fs.trash" => {
            let list: Vec<String> = args
                .get("paths")
                .map(|v| match v {
                    Value::Array(items) => items
                        .iter()
                        .filter_map(|i| i.as_str().map(|s| s.to_string()))
                        .collect(),
                    Value::String(s) => s
                        .lines()
                        .map(|l| l.trim().to_string())
                        .filter(|l| !l.is_empty())
                        .collect(),
                    _ => vec![],
                })
                .unwrap_or_default();
            if list.is_empty() {
                return Err(AppError::validation(
                    "Choose at least one file to move to the trash.",
                ));
            }
            let mut resolved = Vec::new();
            for item in &list {
                resolved.push(security::resolve_within(&roots, item, true)?);
            }
            (
                "Move to trash",
                format!(
                    "Move {} item(s) to NovaMind's trash (recoverable):\n{}",
                    resolved.len(),
                    resolved
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join("\n")
                ),
            )
        }
        "archive.zip" => {
            let path =
                string_arg("path").ok_or_else(|| AppError::validation("A folder is required."))?;
            let resolved = security::resolve_within(&roots, &path, true)?;
            (
                "Create archive",
                format!("Zip {} into an archive.", resolved.display()),
            )
        }
        "script.run" => {
            let id =
                string_arg("script_id").ok_or_else(|| AppError::validation("Choose a script."))?;
            let entry = get_script(state, &id)?;
            let script_path = security::resolve_within(&roots, &entry.path, true)?;
            (
                "Run script",
                format!(
                    "Run “{}” with {} {}\n\nInterpreter: {}\nScript: {}\n\nOutput is captured. The script runs without a shell and cannot prompt.",
                    entry.name,
                    entry.interpreter,
                    script_path.display(),
                    entry.interpreter,
                    script_path.display()
                ),
            )
        }
        "web.fetch" => {
            let url =
                string_arg("url").ok_or_else(|| AppError::validation("A URL is required."))?;
            let safe = security::check_url(&url)?;
            ("Fetch web page", format!("Download and read {}", safe.url))
        }
        "knowledge.search" => {
            let query =
                string_arg("query").ok_or_else(|| AppError::validation("A query is required."))?;
            (
                "Search knowledge",
                format!("Search your library for “{query}”"),
            )
        }
        "system.stats" => (
            "System status",
            "Read CPU, memory and disk usage.".to_string(),
        ),
        "reminder.create" => {
            let title = string_arg("title")
                .ok_or_else(|| AppError::validation("A reminder title is required."))?;
            ("Create reminder", format!("Add “{title}” to your tasks."))
        }
        "doc.ocr" => {
            if !state.settings().ocr_enabled {
                return Err(AppError::permission(
                    "OCR is disabled. Turn it on in Settings → Extensions.",
                ));
            }
            let path =
                string_arg("path").ok_or_else(|| AppError::validation("Choose a scanned file."))?;
            let resolved = security::resolve_within(&roots, &path, true)?;
            (
                "OCR a document",
                format!(
                    "Run the local OCR engine on {}. The extracted text is returned to NovaMind; nothing is uploaded.",
                    resolved.display()
                ),
            )
        }
        other if other.starts_with("plugin.") => {
            let (plugin_id, tool_name) = crate::plugins::split_tool_name(other)
                .ok_or_else(|| AppError::validation("Invalid plugin tool name."))?;
            let (_title, detail) = crate::plugins::describe(state, plugin_id, tool_name, args)?;
            ("Run plugin tool", detail)
        }
        other => {
            return Err(AppError::validation(format!(
                "Tool “{other}” has no handler."
            )))
        }
    };
    let _ = risk;
    Ok(Prepared {
        tool: tool.into(),
        args: args.clone(),
        title: title.into(),
        detail,
    })
}

async fn run_prepared(state: &Arc<AppState>, prepared: &Prepared) -> AppResult<ToolOutcome> {
    let args = &prepared.args;
    let roots = state.settings().root_paths();
    let s = |key: &str| {
        args.get(key)
            .and_then(|v| v.as_str())
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
    };

    match prepared.tool.as_str() {
        "fs.list" => {
            let path = s("path").unwrap_or_else(|| {
                roots
                    .first()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default()
            });
            let resolved = security::resolve_within(&roots, &path, true)?;
            if !resolved.is_dir() {
                return Err(AppError::validation("That is a file, not a folder."));
            }
            let depth = args
                .get("depth")
                .and_then(|v| v.as_u64())
                .unwrap_or(1)
                .clamp(1, 3) as usize;
            let mut entries = Vec::new();
            let mut total_bytes = 0u64;
            for entry in walkdir::WalkDir::new(&resolved)
                .max_depth(depth)
                .follow_links(false)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if entry.path() == resolved {
                    continue;
                }
                let meta = entry.metadata().ok();
                let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                total_bytes += if is_dir { 0 } else { size };
                entries.push(json!({
                    "name": entry.file_name().to_string_lossy(),
                    "path": entry.path().to_string_lossy(),
                    "isDir": is_dir,
                    "bytes": size,
                    "modified": meta.and_then(|m| m.modified().ok()).map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339()),
                }));
                if entries.len() >= 300 {
                    break;
                }
            }
            entries.sort_by(|a, b| {
                let ad = a.get("isDir").and_then(|v| v.as_bool()).unwrap_or(false);
                let bd = b.get("isDir").and_then(|v| v.as_bool()).unwrap_or(false);
                bd.cmp(&ad).then_with(|| {
                    a.get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_lowercase()
                        .cmp(
                            &b.get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_lowercase(),
                        )
                })
            });
            let summary = format!(
                "{} item(s) in {} ({:.1} MB total).",
                entries.len(),
                resolved.display(),
                total_bytes as f64 / 1_048_576.0
            );
            Ok(ToolOutcome {
                ok: true,
                summary,
                data: json!({ "path": resolved.to_string_lossy(), "entries": entries }),
                approval_id: None,
                needs_approval: false,
            })
        }
        "fs.search" => {
            let query =
                s("query").ok_or_else(|| AppError::validation("A search term is required."))?;
            let path = s("path").unwrap_or_else(|| {
                roots
                    .first()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default()
            });
            let resolved = security::resolve_within(&roots, &path, true)?;
            let needle = query.to_lowercase();
            let mut matches = Vec::new();
            for entry in walkdir::WalkDir::new(&resolved)
                .max_depth(8)
                .follow_links(false)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if entry.file_type().is_dir() {
                    continue;
                }
                if entry
                    .file_name()
                    .to_string_lossy()
                    .to_lowercase()
                    .contains(&needle)
                {
                    matches.push(json!({
                        "name": entry.file_name().to_string_lossy(),
                        "path": entry.path().to_string_lossy(),
                        "bytes": entry.metadata().map(|m| m.len()).unwrap_or(0),
                    }));
                    if matches.len() >= 50 {
                        break;
                    }
                }
            }
            let summary = if matches.is_empty() {
                format!("No files matching “{query}” under {}.", resolved.display())
            } else {
                format!("{} file(s) matching “{query}”.", matches.len())
            };
            Ok(ToolOutcome {
                ok: true,
                summary,
                data: json!({ "matches": matches }),
                approval_id: None,
                needs_approval: false,
            })
        }
        "fs.read" => {
            let path = s("path").ok_or_else(|| AppError::validation("A file is required."))?;
            let resolved = security::resolve_within(&roots, &path, true)?;
            let meta = std::fs::metadata(&resolved)?;
            if meta.len() > 4_000_000 {
                return Err(AppError::validation(
                    "That file is larger than 4 MB. Import it into the knowledge base instead.",
                ));
            }
            let bytes = std::fs::read(&resolved)?;
            if security::looks_binary(&bytes) {
                return Err(AppError::validation(
                    "That looks like a binary file, not text.",
                ));
            }
            let content: String = String::from_utf8_lossy(&bytes)
                .chars()
                .take(40_000)
                .collect();
            Ok(ToolOutcome {
                ok: true,
                summary: format!("Read {} ({} bytes).", resolved.display(), meta.len()),
                data: json!({ "path": resolved.to_string_lossy(), "content": content }),
                approval_id: None,
                needs_approval: false,
            })
        }
        "doc.summarise" => {
            let path = s("path").ok_or_else(|| AppError::validation("A document is required."))?;
            let resolved = security::resolve_within(&roots, &path, true)?;
            let extracted = extract::extract_file(&resolved)?;
            // Local-only by design: document contents are never sent to a cloud model here.
            let target = crate::providers::pick_target(state).await;
            let summary = if matches!(target, crate::providers::Target::Builtin { .. })
                || !target.is_local()
            {
                text::extractive_summary(&extracted.text, 6)
            } else {
                let messages = vec![
                    crate::providers::ChatMessage::new(
                        "system",
                        "Summarise the document for its owner using only its text. One sentence, then 4–6 bullets. Do not invent anything.",
                    ),
                    crate::providers::ChatMessage::new("user", extracted.text.chars().take(12_000).collect::<String>()),
                ];
                match crate::providers::complete(state, &messages, 400).await {
                    Ok(outcome) if !outcome.text.trim().is_empty() => outcome.text,
                    _ => text::extractive_summary(&extracted.text, 6),
                }
            };
            Ok(ToolOutcome {
                ok: true,
                summary: format!(
                    "Summarised “{}” ({} characters).",
                    extracted.title,
                    extracted.text.chars().count()
                ),
                data: json!({ "title": extracted.title, "summary": summary, "pages": extracted.pages, "kind": extracted.kind }),
                approval_id: None,
                needs_approval: false,
            })
        }
        "fs.write" => {
            let path =
                s("path").ok_or_else(|| AppError::validation("A destination is required."))?;
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let resolved = security::resolve_within(&roots, &path, false)?;
            if let Some(parent) = resolved.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&resolved, &content)?;
            if let Ok(conn) = state.conn() {
                let _ = audit::record(
                    &conn,
                    "tool",
                    "Wrote a file",
                    &resolved.to_string_lossy(),
                    "allowed",
                );
            }
            Ok(ToolOutcome {
                ok: true,
                summary: format!(
                    "Wrote {} ({} characters).",
                    resolved.display(),
                    content.chars().count()
                ),
                data: json!({ "path": resolved.to_string_lossy() }),
                approval_id: None,
                needs_approval: false,
            })
        }
        "fs.move" => {
            let from = s("from").ok_or_else(|| AppError::validation("A source is required."))?;
            let to = s("to").ok_or_else(|| AppError::validation("A destination is required."))?;
            let source = security::resolve_within(&roots, &from, true)?;
            let target = security::resolve_within(&roots, &to, false)?;
            if target.exists() {
                return Err(AppError::validation("The destination already exists."));
            }
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::rename(&source, &target).or_else(|_| {
                // Fall back to copy+remove across volumes.
                if source.is_dir() {
                    Err(std::io::Error::other(
                        "cross-volume folder move is not supported",
                    ))
                } else {
                    std::fs::copy(&source, &target)
                        .map(|_| ())
                        .and_then(|_| std::fs::remove_file(&source))
                }
            })?;
            if let Ok(conn) = state.conn() {
                let _ = audit::record(
                    &conn,
                    "tool",
                    "Moved a file",
                    &format!("{} → {}", source.display(), target.display()),
                    "allowed",
                );
            }
            Ok(ToolOutcome {
                ok: true,
                summary: format!("Moved to {}.", target.display()),
                data: json!({ "from": source.to_string_lossy(), "to": target.to_string_lossy() }),
                approval_id: None,
                needs_approval: false,
            })
        }
        "fs.trash" => {
            let list: Vec<String> = match args.get("paths") {
                Some(Value::Array(items)) => items
                    .iter()
                    .filter_map(|i| i.as_str().map(|s| s.to_string()))
                    .collect(),
                Some(Value::String(s)) => s
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect(),
                _ => vec![],
            };
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
            let mut moved = Vec::new();
            for item in list {
                let resolved = security::resolve_within(&roots, &item, true)?;
                let name = resolved
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("item");
                let destination = state.paths.trash.join(format!("{stamp}-{name}"));
                std::fs::rename(&resolved, &destination)?;
                moved.push(destination.to_string_lossy().to_string());
            }
            if let Ok(conn) = state.conn() {
                let _ = audit::record(
                    &conn,
                    "tool",
                    "Moved items to trash",
                    &moved.join(", "),
                    "allowed",
                );
            }
            Ok(ToolOutcome {
                ok: true,
                summary: format!("Moved {} item(s) to NovaMind trash.", moved.len()),
                data: json!({ "moved": moved }),
                approval_id: None,
                needs_approval: false,
            })
        }
        "archive.zip" => {
            let path = s("path").ok_or_else(|| AppError::validation("A folder is required."))?;
            let resolved = security::resolve_within(&roots, &path, true)?;
            let target = match s("target") {
                Some(target) => security::resolve_within(&roots, &target, false)?,
                None => {
                    let name = resolved
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("archive");
                    state.paths.exports.join(format!("{name}.zip"))
                }
            };
            let file = std::fs::File::create(&target)?;
            let mut zip = zip::ZipWriter::new(file);
            let options: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            let mut count = 0usize;
            let mut bytes = 0u64;
            for entry in walkdir::WalkDir::new(&resolved)
                .follow_links(false)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if entry.path() == resolved {
                    continue;
                }
                let rel = entry.path().strip_prefix(&resolved).unwrap_or(entry.path());
                let name = rel.to_string_lossy().replace('\\', "/");
                if entry.file_type().is_dir() {
                    zip.add_directory(name, options)?;
                } else {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    bytes += size;
                    if bytes > 500 * 1024 * 1024 {
                        return Err(AppError::validation(
                            "That folder is larger than 500 MB; the archive was stopped.",
                        ));
                    }
                    zip.start_file(name, options)?;
                    let mut f = std::fs::File::open(entry.path())?;
                    std::io::copy(&mut f, &mut zip)?;
                    count += 1;
                    if count > 20_000 {
                        return Err(AppError::validation(
                            "That folder has more than 20,000 files; the archive was stopped.",
                        ));
                    }
                }
            }
            zip.finish()?;
            if let Ok(conn) = state.conn() {
                let _ = audit::record(
                    &conn,
                    "tool",
                    "Created an archive",
                    &target.to_string_lossy(),
                    "allowed",
                );
            }
            Ok(ToolOutcome {
                ok: true,
                summary: format!("Created {} with {} files.", target.display(), count),
                data: json!({ "path": target.to_string_lossy(), "files": count }),
                approval_id: None,
                needs_approval: false,
            })
        }
        "script.run" => {
            let id = s("script_id").ok_or_else(|| AppError::validation("Choose a script."))?;
            let entry = get_script(state, &id)?;
            let extra: Vec<String> = args
                .get("args")
                .map(|v| match v {
                    Value::Array(items) => items
                        .iter()
                        .filter_map(|i| i.as_str().map(|s| s.to_string()))
                        .collect(),
                    Value::String(s) => s.split_whitespace().map(|x| x.to_string()).collect(),
                    _ => vec![],
                })
                .unwrap_or_default();
            let output = run_script(state, &entry, &extra).await?;
            Ok(ToolOutcome {
                ok: output.status == "ok",
                summary: format!(
                    "Script “{}” finished with status {}.",
                    entry.name, output.status
                ),
                data: serde_json::to_value(output)?,
                approval_id: None,
                needs_approval: false,
            })
        }
        "web.fetch" => {
            let url = s("url").ok_or_else(|| AppError::validation("A URL is required."))?;
            if !state.settings().allow_network {
                return Err(AppError::permission(
                    "Network access is off in Settings → Privacy.",
                ));
            }
            let page = crate::research::fetch_page(&url).await?;
            Ok(ToolOutcome {
                ok: true,
                summary: format!("Fetched “{}”.", page.title),
                data: json!({
                    "url": page.url,
                    "title": page.title,
                    "published": page.published,
                    "text": page.text.chars().take(12_000).collect::<String>(),
                    "classification": crate::research::classify_source(&page.url),
                }),
                approval_id: None,
                needs_approval: false,
            })
        }
        "knowledge.search" => {
            let query = s("query").ok_or_else(|| AppError::validation("A query is required."))?;
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(8)
                .clamp(1, 25) as usize;
            let hits = knowledge::search_knowledge(state, &query, limit).await?;
            Ok(ToolOutcome {
                ok: true,
                summary: format!("{} matching passage(s).", hits.len()),
                data: serde_json::to_value(hits)?,
                approval_id: None,
                needs_approval: false,
            })
        }
        "doc.ocr" => {
            let path = s("path").ok_or_else(|| AppError::validation("Choose a scanned file."))?;
            let resolved = security::resolve_within(&roots, &path, true)?;
            let settings = state.settings();
            let extension = resolved
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let (text, pages) = if extension == "pdf" {
                crate::ocr::ocr_pdf(&resolved, &settings.ocr_languages).await?
            } else if matches!(
                extension.as_str(),
                "png" | "jpg" | "jpeg" | "tif" | "tiff" | "bmp" | "webp"
            ) {
                (
                    crate::ocr::ocr_image(&resolved, &settings.ocr_languages).await?,
                    1i64,
                )
            } else {
                return Err(AppError::validation(
                    "OCR supports PDFs and images (PNG, JPEG, TIFF, BMP, WebP).",
                ));
            };
            let characters = text.chars().count();
            if let Ok(conn) = state.conn() {
                let _ = audit::record(
                    &conn,
                    "tool",
                    "Ran OCR on a document",
                    &resolved.to_string_lossy(),
                    "allowed",
                );
            }
            Ok(ToolOutcome {
                ok: true,
                summary: format!("OCR read {characters} characters from {} page(s).", pages),
                data: json!({
                    "path": resolved.to_string_lossy(),
                    "pages": pages,
                    "text": text.chars().take(12_000).collect::<String>(),
                }),
                approval_id: None,
                needs_approval: false,
            })
        }
        "system.stats" => {
            let stats = system::stats(state)?;
            let memory_pct = if stats.mem_total_bytes > 0 {
                stats.mem_used_bytes as f64 / stats.mem_total_bytes as f64 * 100.0
            } else {
                0.0
            };
            Ok(ToolOutcome {
                ok: true,
                summary: format!(
                    "CPU {:.0}%, memory {:.0}%, {} processes.",
                    stats.cpu_percent, memory_pct, stats.process_count
                ),
                data: serde_json::to_value(&stats)?,
                approval_id: None,
                needs_approval: false,
            })
        }
        "reminder.create" => {
            let title =
                s("title").ok_or_else(|| AppError::validation("A reminder title is required."))?;
            let at = s("at");
            let conn = state.conn()?;
            let id = db::new_id("task");
            let now = db::now();
            let checklist: Vec<ChecklistItem> = vec![];
            conn.execute(
                "INSERT INTO tasks(id, title, notes, status, priority, due_at, project_id, checklist, created_at, updated_at, completed_at)
                 VALUES (?1, ?2, '', 'open', 'normal', ?3, NULL, ?4, ?5, ?5, NULL)",
                rusqlite::params![id, title, at, serde_json::to_string(&checklist)?, now],
            )?;
            Ok(ToolOutcome {
                ok: true,
                summary: format!("Reminder created: {title}."),
                data: json!({ "taskId": id }),
                approval_id: None,
                needs_approval: false,
            })
        }
        other if other.starts_with("plugin.") => {
            let (plugin_id, tool_name) = crate::plugins::split_tool_name(other)
                .ok_or_else(|| AppError::validation("Invalid plugin tool name."))?;
            crate::plugins::run_tool(state, plugin_id, tool_name, args).await
        }
        other => Err(AppError::validation(format!(
            "Tool “{other}” has no handler."
        ))),
    }
}

/// Create an approval record for a risky action.
pub fn request_approval(
    state: &AppState,
    prepared: &Prepared,
    run_id: Option<&str>,
) -> AppResult<String> {
    let conn = state.conn()?;
    let id = db::new_id("apv");
    let expires = (chrono::Utc::now() + chrono::Duration::minutes(15)).to_rfc3339();
    conn.execute(
        "INSERT INTO approvals(id, run_id, kind, title, detail, payload, status, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7, ?8)",
        rusqlite::params![
            id,
            run_id,
            prepared.tool,
            prepared.title,
            prepared.detail,
            serde_json::to_string(&json!({ "tool": prepared.tool, "args": prepared.args }))?,
            db::now(),
            expires
        ],
    )?;
    audit::record(
        &conn,
        "approval",
        &format!("Approval requested: {}", prepared.title),
        &prepared.detail,
        "pending",
    )?;
    Ok(id)
}

/// Execute a tool, gating risky operations behind an approval.
pub async fn execute(
    state: &Arc<AppState>,
    tool: &str,
    args: &Value,
    context: Context,
    run_id: Option<&str>,
) -> AppResult<ToolOutcome> {
    let prepared = prepare(state, tool, args)?;
    if requires_approval(tool, context) {
        let id = request_approval(state, &prepared, run_id)?;
        return Ok(ToolOutcome {
            ok: false,
            summary: format!("Waiting for your approval: {}", prepared.title),
            data: json!({ "approvalId": id, "detail": prepared.detail }),
            approval_id: Some(id),
            needs_approval: true,
        });
    }
    run_prepared(state, &prepared).await
}

/// Called only from `approvals_approve`, after the user said yes.
pub async fn execute_approved(
    state: &Arc<AppState>,
    prepared: &Prepared,
) -> AppResult<ToolOutcome> {
    run_prepared(state, prepared).await
}

pub fn pending_approvals(state: &AppState) -> AppResult<Vec<crate::models::Approval>> {
    let conn = state.conn()?;
    let now = chrono::Utc::now();
    conn.execute(
        "UPDATE approvals SET status = 'expired' WHERE status = 'pending' AND expires_at IS NOT NULL AND expires_at < ?1",
        rusqlite::params![now.to_rfc3339()],
    )?;
    let mut stmt = conn.prepare(
        "SELECT id, run_id, kind, title, detail, status, created_at, expires_at FROM approvals
         WHERE status = 'pending' ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(crate::models::Approval {
            id: r.get(0)?,
            run_id: r.get(1)?,
            kind: r.get(2)?,
            title: r.get(3)?,
            detail: r.get(4)?,
            status: r.get(5)?,
            created_at: r.get(6)?,
            expires_at: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub struct ScriptEntryRow {
    pub id: String,
    pub name: String,
    pub interpreter: String,
    pub path: String,
    pub args: Vec<String>,
}

pub fn get_script(state: &AppState, id: &str) -> AppResult<ScriptEntryRow> {
    let conn = state.conn()?;
    let row = conn
        .query_row(
            "SELECT id, name, interpreter, path, args FROM scripts WHERE id = ?1",
            rusqlite::params![id],
            |r| {
                let args: String = r.get(4)?;
                Ok(ScriptEntryRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    interpreter: r.get(2)?,
                    path: r.get(3)?,
                    args: serde_json::from_str(&args).unwrap_or_default(),
                })
            },
        )
        .map_err(|_| AppError::not_found("That script is not registered."))?;
    Ok(row)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptOutput {
    pub status: String,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub seconds: f64,
}

pub(crate) fn find_interpreter(name: &str) -> AppResult<PathBuf> {
    let candidates: &[&str] = match name {
        "python" => &["python.exe", "python3.exe", "python", "python3"],
        "node" => &["node.exe", "node"],
        "powershell" => &["powershell.exe", "pwsh.exe"],
        other => {
            return Err(AppError::permission(format!(
                "Interpreter “{other}” is not allowed."
            )))
        }
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        for candidate in candidates {
            let full = dir.join(candidate);
            if full.is_file() {
                return Ok(full);
            }
        }
    }
    Err(AppError::not_found(format!(
        "Could not find {name} on PATH."
    )))
}

pub async fn run_script(
    state: &AppState,
    entry: &ScriptEntryRow,
    extra: &[String],
) -> AppResult<ScriptOutput> {
    let roots = state.settings().root_paths();
    let script_path = security::resolve_within(&roots, &entry.path, true)?;
    let interpreter = find_interpreter(&entry.interpreter)?;
    let mut command = tokio::process::Command::new(interpreter);
    command.arg(&script_path);
    for arg in entry.args.iter().chain(extra.iter()) {
        if arg.len() > 2000 {
            return Err(AppError::validation("A script argument is too long."));
        }
        command.arg(arg);
    }
    if let Some(dir) = script_path.parent() {
        command.current_dir(dir);
    }
    command.env("NOVAMIND_SCRIPT", "1");
    command.stdin(std::process::Stdio::null());
    command.stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::piped());

    let started = std::time::Instant::now();
    let child = command
        .spawn()
        .map_err(|e| AppError::io(format!("Could not start the script: {e}")))?;
    let output =
        match tokio::time::timeout(std::time::Duration::from_secs(90), child.wait_with_output())
            .await
        {
            Ok(Ok(output)) => output,
            Ok(Err(e)) => return Err(AppError::io(format!("The script failed to run: {e}"))),
            Err(_) => {
                return Err(AppError::validation(
                    "The script exceeded the 90 second limit and was stopped.",
                ))
            }
        };
    let stdout: String = String::from_utf8_lossy(&output.stdout)
        .chars()
        .take(20_000)
        .collect();
    let stderr: String = String::from_utf8_lossy(&output.stderr)
        .chars()
        .take(20_000)
        .collect();
    let status = if output.status.success() {
        "ok"
    } else {
        "failed"
    };
    if let Ok(conn) = state.conn() {
        let _ = audit::record(
            &conn,
            "script",
            &format!("Ran script “{}”", entry.name),
            &format!("status: {status}, {} ms", started.elapsed().as_millis()),
            if output.status.success() {
                "allowed"
            } else {
                "error"
            },
        );
    }
    Ok(ScriptOutput {
        status: status.into(),
        exit_code: output.status.code(),
        stdout,
        stderr,
        seconds: started.elapsed().as_secs_f64(),
    })
}

// ---------------------------- Tauri commands ----------------------------

#[tauri::command]
pub fn tools_catalog(state: State<'_, Arc<AppState>>) -> AppResult<Vec<ToolInfo>> {
    Ok(catalog(&state))
}

#[tauri::command]
pub async fn tool_run(
    state: State<'_, Arc<AppState>>,
    tool: String,
    args: Value,
) -> AppResult<ToolOutcome> {
    execute(&state, &tool, &args, Context::Manual, None).await
}

#[tauri::command]
pub fn approvals_pending(
    state: State<'_, Arc<AppState>>,
) -> AppResult<Vec<crate::models::Approval>> {
    pending_approvals(&state)
}

#[tauri::command]
pub async fn approvals_approve(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> AppResult<ToolOutcome> {
    let state = state.inner().clone();
    let prepared = {
        let conn = state.conn()?;
        let (payload, status, run_id): (String, String, Option<String>) = conn
            .query_row(
                "SELECT payload, status, run_id FROM approvals WHERE id = ?1",
                rusqlite::params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| AppError::not_found("That approval request no longer exists."))?;
        if status != "pending" {
            return Err(AppError::validation(format!(
                "That request is already {status}."
            )));
        }
        let expires: Option<String> = conn
            .query_row(
                "SELECT expires_at FROM approvals WHERE id = ?1",
                rusqlite::params![id],
                |r| r.get(0),
            )
            .unwrap_or(None);
        if let Some(expires) = expires {
            if let Ok(deadline) = chrono::DateTime::parse_from_rfc3339(&expires) {
                if deadline.to_utc() < chrono::Utc::now() {
                    conn.execute(
                        "UPDATE approvals SET status = 'expired' WHERE id = ?1",
                        rusqlite::params![id],
                    )?;
                    return Err(AppError::validation(
                        "That approval expired. Ask NovaMind to run the action again if you still want it.",
                    ));
                }
            }
        }
        conn.execute(
            "UPDATE approvals SET status = 'approved', decided_at = ?1 WHERE id = ?2",
            rusqlite::params![db::now(), id],
        )?;
        audit::record(
            &conn,
            "approval",
            "Approved an action",
            &payload,
            "approved",
        )?;
        let value: Value = serde_json::from_str(&payload)?;
        let tool = value
            .get("tool")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let args = value.get("args").cloned().unwrap_or(Value::Null);
        let _ = run_id;
        Prepared {
            tool,
            args,
            title: String::new(),
            detail: String::new(),
        }
    };

    let outcome = execute_approved(&state, &prepared).await?;
    let _ = app.emit_to(
        "main",
        "approval:resolved",
        serde_json::json!({ "id": id, "approved": true, "outcome": outcome }),
    );
    Ok(outcome)
}

#[tauri::command]
pub fn approvals_deny(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> AppResult<()> {
    let conn = state.conn()?;
    conn.execute(
        "UPDATE approvals SET status = 'denied', decided_at = ?1 WHERE id = ?2 AND status = 'pending'",
        rusqlite::params![db::now(), id],
    )?;
    audit::record(
        &conn,
        "approval",
        "Denied an action",
        &format!("approval {id}"),
        "denied",
    )?;
    let _ = app.emit_to(
        "main",
        "approval:resolved",
        serde_json::json!({ "id": id, "approved": false }),
    );
    Ok(())
}

#[tauri::command]
pub fn scripts_list(state: State<'_, Arc<AppState>>) -> AppResult<Vec<crate::models::ScriptEntry>> {
    let conn = state.conn()?;
    let mut stmt = conn.prepare(
        "SELECT id, name, interpreter, path, args, created_at FROM scripts ORDER BY name",
    )?;
    let rows = stmt.query_map([], |r| {
        let args: String = r.get(4)?;
        Ok(crate::models::ScriptEntry {
            id: r.get(0)?,
            name: r.get(1)?,
            interpreter: r.get(2)?,
            path: r.get(3)?,
            args: serde_json::from_str(&args).unwrap_or_default(),
            created_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

#[tauri::command]
pub fn scripts_add(
    state: State<'_, Arc<AppState>>,
    name: String,
    interpreter: String,
    path: String,
    args: Option<Vec<String>>,
) -> AppResult<crate::models::ScriptEntry> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::validation("Give the script a name."));
    }
    if !matches!(interpreter.as_str(), "python" | "node" | "powershell") {
        return Err(AppError::validation(
            "Interpreter must be python, node or powershell.",
        ));
    }
    let roots = state.settings().root_paths();
    let resolved = security::resolve_within(&roots, &path, true)?;
    if !resolved.is_file() {
        return Err(AppError::validation("The script path must be a file."));
    }
    let conn = state.conn()?;
    let id = db::new_id("scr");
    let now = db::now();
    let args = args.unwrap_or_default();
    conn.execute(
        "INSERT INTO scripts(id, name, interpreter, path, args, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![id, name, interpreter, resolved.to_string_lossy(), serde_json::to_string(&args)?, now],
    )?;
    audit::record(
        &conn,
        "script",
        "Registered a script",
        &resolved.to_string_lossy(),
        "allowed",
    )?;
    Ok(crate::models::ScriptEntry {
        id,
        name,
        interpreter,
        path: resolved.to_string_lossy().to_string(),
        args,
        created_at: now,
    })
}

#[tauri::command]
pub fn scripts_remove(state: State<'_, Arc<AppState>>, id: String) -> AppResult<()> {
    let conn = state.conn()?;
    conn.execute("DELETE FROM scripts WHERE id = ?1", rusqlite::params![id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risk_levels_are_explicit() {
        assert_eq!(risk_of("fs.list"), Some(Risk::Safe));
        assert_eq!(risk_of("fs.write"), Some(Risk::Approval));
        assert_eq!(risk_of("web.fetch"), Some(Risk::Network));
        assert_eq!(risk_of("rm -rf /"), None);
    }

    #[test]
    fn network_tools_need_approval_only_in_automations() {
        assert!(requires_approval("web.fetch", Context::Automation));
        assert!(!requires_approval("web.fetch", Context::Manual));
        assert!(requires_approval("fs.trash", Context::Manual));
        assert!(!requires_approval("fs.read", Context::Manual));
    }

    #[test]
    fn unknown_tools_cannot_be_prepared() {
        let paths =
            crate::db::AppPaths::new(std::env::temp_dir().join("novamind-test-tools")).unwrap();
        let conn = crate::db::open_in_memory().unwrap();
        let state = AppState::new(paths, conn, crate::settings::Settings::default()).unwrap();
        assert!(prepare(&state, "shell.exec", &json!({})).is_err());
    }
}

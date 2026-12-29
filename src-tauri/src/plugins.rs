//! Out-of-process plugins.
//!
//! A plugin is a folder with a `plugin.json` manifest, an entry command from a
//! fixed allowlist (python, node, powershell) and one or more tools. NovaMind
//! never loads plugin code into its own process: each invocation spawns the
//! interpreter with the plugin folder as the working directory, sends one JSON
//! request on stdin and reads one JSON response from stdout.
//!
//! Permissions are a declared contract shown at approval time. They are not an OS
//! sandbox: a plugin runs with your user's rights, like a registered script. Path
//! arguments are validated against your approved folders before they are passed,
//! and every invocation is approval-gated and audited.
//!
//! Trust: a `plugin.json.sig` file may hold an Ed25519 signature over the exact
//! bytes of `plugin.json`. Trusted public keys are managed in Settings →
//! Extensions. Unsigned plugins install as "unverified" and are labelled so.

use crate::error::{AppError, AppResult};
use crate::models::{PluginArg, PluginInfo, PluginTool, ToolInfo, ToolOutcome};
use crate::state::AppState;
use crate::{audit, db, security};
use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tauri::State;

pub const API_VERSION: u32 = 1;
const MAX_MANIFEST_BYTES: u64 = 128 * 1024;
const MAX_PLUGIN_FILES: usize = 500;
const MAX_PLUGIN_BYTES: u64 = 16 * 1024 * 1024;
const MAX_OUTPUT_BYTES: usize = 1_000_000;
const ALLOWED_PERMISSIONS: &[&str] = &["files.read", "files.write", "network"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestTool {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub args: Vec<ManifestArg>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestArg {
    pub name: String,
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub placeholder: Option<String>,
}

fn default_kind() -> String {
    "text".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub manifest_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    pub entry: Entry,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub tools: Vec<ManifestTool>,
}

#[derive(Debug, Clone)]
pub struct InstalledPlugin {
    pub id: String,
    pub path: PathBuf,
    pub manifest: Manifest,
    pub verified: bool,
    pub enabled: bool,
    pub installed_at: String,
    pub signature: Option<String>,
}

fn manifest_bytes(path: &Path) -> AppResult<Vec<u8>> {
    let meta = std::fs::metadata(path)?;
    if meta.len() > MAX_MANIFEST_BYTES {
        return Err(AppError::validation("plugin.json is larger than 128 KB."));
    }
    Ok(std::fs::read(path)?)
}

pub fn parse_manifest(bytes: &[u8]) -> AppResult<Manifest> {
    let manifest: Manifest = serde_json::from_slice(bytes)
        .map_err(|e| AppError::validation(format!("plugin.json is not valid: {e}")))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

fn valid_name(name: &str, max: usize) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    name.len() <= max
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn validate_manifest(manifest: &Manifest) -> AppResult<()> {
    if manifest.manifest_version != 1 {
        return Err(AppError::validation(
            "Unsupported manifest version. This build understands manifestVersion 1.",
        ));
    }
    if !valid_name(&manifest.id, 64) || manifest.id.len() < 3 {
        return Err(AppError::validation(
            "Plugin id must be 3–64 characters: lowercase letters, digits, '-' or '_'.",
        ));
    }
    if manifest.name.trim().is_empty() || manifest.name.chars().count() > 100 {
        return Err(AppError::validation(
            "Plugin name must be 1–100 characters.",
        ));
    }
    if manifest.version.trim().is_empty() || manifest.version.chars().count() > 32 {
        return Err(AppError::validation(
            "Plugin version must be 1–32 characters.",
        ));
    }
    if !matches!(
        manifest.entry.command.as_str(),
        "python" | "node" | "powershell"
    ) {
        return Err(AppError::validation(
            "Plugin entry.command must be python, node or powershell.",
        ));
    }
    if manifest.entry.args.len() > 16 || manifest.entry.args.iter().any(|arg| arg.len() > 500) {
        return Err(AppError::validation("Too many entry arguments."));
    }
    for permission in &manifest.permissions {
        if !ALLOWED_PERMISSIONS.contains(&permission.as_str()) {
            return Err(AppError::validation(format!(
                "Unknown permission “{permission}”. Allowed: {}.",
                ALLOWED_PERMISSIONS.join(", ")
            )));
        }
    }
    if manifest.tools.is_empty() || manifest.tools.len() > 32 {
        return Err(AppError::validation("A plugin must expose 1–32 tools."));
    }
    let mut seen = std::collections::HashSet::new();
    for tool in &manifest.tools {
        if !valid_name(&tool.name, 40) {
            return Err(AppError::validation(format!(
                "Tool “{}” must be lowercase letters, digits, '-' or '_'.",
                tool.name
            )));
        }
        if !seen.insert(tool.name.as_str()) {
            return Err(AppError::validation(format!(
                "Duplicate tool “{}”.",
                tool.name
            )));
        }
        if tool.args.len() > 12 {
            return Err(AppError::validation(format!(
                "Tool “{}” has too many arguments.",
                tool.name
            )));
        }
        for arg in &tool.args {
            if !valid_name(&arg.name, 32) {
                return Err(AppError::validation(format!(
                    "Argument “{}” must be lowercase letters, digits, '-' or '_'.",
                    arg.name
                )));
            }
            if !matches!(arg.kind.as_str(), "text" | "path" | "number" | "bool") {
                return Err(AppError::validation(format!(
                    "Argument “{}” has unsupported type “{}”.",
                    arg.name, arg.kind
                )));
            }
        }
    }
    Ok(())
}

/// Verify `signature_b64` over the exact bytes of `plugin.json` with any of the
/// configured Ed25519 public keys (base64, 32 bytes each).
pub fn verify_signature(manifest: &[u8], signature_b64: &str, keys: &[String]) -> bool {
    let Ok(signature_raw) = base64::engine::general_purpose::STANDARD.decode(signature_b64.trim())
    else {
        return false;
    };
    let Ok(signature) = Signature::from_slice(&signature_raw) else {
        return false;
    };
    keys.iter().any(|key| {
        let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(key.trim()) else {
            return false;
        };
        let Ok(bytes) = <[u8; 32]>::try_from(raw.as_slice()) else {
            return false;
        };
        let Ok(verifying) = VerifyingKey::from_bytes(&bytes) else {
            return false;
        };
        verifying.verify_strict(manifest, &signature).is_ok()
    })
}

fn copy_tree(source: &Path, target: &Path) -> AppResult<()> {
    if target.exists() {
        return Err(AppError::validation("That plugin is already installed."));
    }
    std::fs::create_dir_all(target)?;
    let mut files = 0usize;
    let mut bytes = 0u64;
    for entry in walkdir::WalkDir::new(source).follow_links(false) {
        let entry =
            entry.map_err(|e| AppError::io(format!("Could not read the plugin folder: {e}")))?;
        let relative = entry
            .path()
            .strip_prefix(source)
            .map_err(|_| AppError::validation("Invalid plugin path."))?;
        if relative.as_os_str().is_empty() {
            continue;
        }
        if entry.file_type().is_symlink() {
            return Err(AppError::validation(
                "Plugin folders may not contain symbolic links.",
            ));
        }
        let destination = target.join(relative);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&destination)?;
            continue;
        }
        files += 1;
        bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
        if files > MAX_PLUGIN_FILES {
            return Err(AppError::validation(
                "A plugin may contain at most 500 files.",
            ));
        }
        if bytes > MAX_PLUGIN_BYTES {
            return Err(AppError::validation(
                "A plugin may not be larger than 16 MB.",
            ));
        }
        std::fs::copy(entry.path(), &destination)?;
    }
    Ok(())
}

fn plugin_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<InstalledPlugin> {
    let manifest_json: String = row.get(5)?;
    let manifest: Manifest = serde_json::from_str(&manifest_json).unwrap_or(Manifest {
        manifest_version: 1,
        id: row.get::<_, String>(0).unwrap_or_default(),
        name: row.get::<_, String>(1).unwrap_or_default(),
        version: row.get::<_, String>(2).unwrap_or_default(),
        description: String::new(),
        entry: Entry {
            command: "python".into(),
            args: vec![],
            timeout_secs: None,
        },
        permissions: vec![],
        tools: vec![],
    });
    Ok(InstalledPlugin {
        id: row.get(0)?,
        path: PathBuf::from(row.get::<_, String>(4)?),
        manifest,
        verified: row.get::<_, i64>(7)? != 0,
        enabled: row.get::<_, i64>(8)? != 0,
        installed_at: row.get(9)?,
        signature: row.get(6)?,
    })
}

const SELECT: &str = "SELECT id, name, version, description, path, manifest, signature, verified, enabled, installed_at FROM plugins";

pub fn list(state: &AppState) -> AppResult<Vec<InstalledPlugin>> {
    let conn = state.conn()?;
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY name"))?;
    let rows = stmt.query_map([], plugin_from_row)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get(state: &AppState, id: &str) -> AppResult<InstalledPlugin> {
    let conn = state.conn()?;
    use rusqlite::OptionalExtension;
    conn.query_row(
        &format!("{SELECT} WHERE id = ?1"),
        rusqlite::params![id],
        plugin_from_row,
    )
    .optional()?
    .ok_or_else(|| AppError::not_found("That plugin is not installed."))
}

pub fn install(state: &AppState, source: &Path) -> AppResult<PluginInfo> {
    if !source.is_dir() {
        return Err(AppError::validation("Choose a plugin folder."));
    }
    let manifest_path = source.join("plugin.json");
    if !manifest_path.is_file() {
        return Err(AppError::validation("That folder has no plugin.json."));
    }
    let bytes = manifest_bytes(&manifest_path)?;
    let manifest = parse_manifest(&bytes)?;
    if get(state, &manifest.id).is_ok() {
        return Err(AppError::validation(
            "A plugin with that id is already installed. Remove it first to update.",
        ));
    }

    let signature_path = source.join("plugin.json.sig");
    let signature = match std::fs::read_to_string(&signature_path) {
        Ok(text) if !text.trim().is_empty() => Some(text.trim().to_string()),
        _ => None,
    };
    let settings = state.settings();
    let verified = signature
        .as_deref()
        .map(|signature| verify_signature(&bytes, signature, &settings.plugin_trusted_keys))
        .unwrap_or(false);

    let target = state.paths.data.join("plugins").join(&manifest.id);
    copy_tree(source, &target)?;

    {
        let conn = state.conn()?;
        conn.execute(
        "INSERT INTO plugins(id, name, version, description, path, permissions, manifest, signature, verified, enabled, installed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, ?10)",
        rusqlite::params![
            manifest.id,
            manifest.name,
            manifest.version,
            manifest.description,
            target.to_string_lossy(),
            serde_json::to_string(&manifest.permissions)?,
            serde_json::to_string(&manifest)?,
            signature,
            verified as i64,
            db::now()
        ],
    )?;
        audit::record(
            &conn,
            "plugin",
            &format!("Installed plugin “{}” {}", manifest.name, manifest.version),
            &format!(
                "permissions: {}; signature: {}",
                if manifest.permissions.is_empty() {
                    "none".to_string()
                } else {
                    manifest.permissions.join(", ")
                },
                if verified { "verified" } else { "unverified" }
            ),
            "allowed",
        )?;
    }
    info_from(state, &manifest.id)
}

fn tools_of(plugin: &InstalledPlugin) -> Vec<PluginTool> {
    plugin
        .manifest
        .tools
        .iter()
        .map(|tool| PluginTool {
            plugin_id: plugin.id.clone(),
            plugin_name: plugin.manifest.name.clone(),
            name: tool.name.clone(),
            description: if tool.description.is_empty() {
                format!("{} tool from {}", tool.name, plugin.manifest.name)
            } else {
                tool.description.clone()
            },
            permissions: plugin.manifest.permissions.clone(),
            args: tool
                .args
                .iter()
                .map(|arg| PluginArg {
                    name: arg.name.clone(),
                    label: if arg.label.is_empty() {
                        arg.name.clone()
                    } else {
                        arg.label.clone()
                    },
                    kind: arg.kind.clone(),
                    required: arg.required,
                    placeholder: arg.placeholder.clone(),
                })
                .collect(),
            verified: plugin.verified,
        })
        .collect()
}

fn info_from(state: &AppState, id: &str) -> AppResult<PluginInfo> {
    let plugin = get(state, id)?;
    Ok(PluginInfo {
        id: plugin.id.clone(),
        name: plugin.manifest.name.clone(),
        version: plugin.manifest.version.clone(),
        description: plugin.manifest.description.clone(),
        permissions: plugin.manifest.permissions.clone(),
        verified: plugin.verified,
        enabled: plugin.enabled,
        installed_at: plugin.installed_at.clone(),
        tools: tools_of(&plugin),
        signature: plugin.signature.clone(),
    })
}

pub fn infos(state: &AppState) -> AppResult<Vec<PluginInfo>> {
    Ok(list(state)?
        .into_iter()
        .map(|plugin| PluginInfo {
            id: plugin.id.clone(),
            name: plugin.manifest.name.clone(),
            version: plugin.manifest.version.clone(),
            description: plugin.manifest.description.clone(),
            permissions: plugin.manifest.permissions.clone(),
            verified: plugin.verified,
            enabled: plugin.enabled,
            installed_at: plugin.installed_at.clone(),
            tools: tools_of(&plugin),
            signature: plugin.signature.clone(),
        })
        .collect())
}

pub fn set_enabled(state: &AppState, id: &str, enabled: bool) -> AppResult<PluginInfo> {
    {
        let conn = state.conn()?;
        conn.execute(
            "UPDATE plugins SET enabled = ?1 WHERE id = ?2",
            rusqlite::params![enabled as i64, id],
        )?;
    }
    info_from(state, id)
}

pub fn remove(state: &AppState, id: &str) -> AppResult<()> {
    let plugin = get(state, id)?;
    {
        let conn = state.conn()?;
        conn.execute("DELETE FROM plugins WHERE id = ?1", rusqlite::params![id])?;
        audit::record(
            &conn,
            "plugin",
            &format!("Removed plugin “{}”", plugin.manifest.name),
            "",
            "allowed",
        )?;
    }
    if plugin.path.starts_with(&state.paths.data) {
        let _ = std::fs::remove_dir_all(&plugin.path);
    }
    Ok(())
}

/// Tool entries contributed to the global catalogue. Only enabled plugins are
/// exposed; every one of them is approval-gated.
pub fn catalog(state: &AppState) -> Vec<ToolInfo> {
    if !state.settings().plugins_enabled {
        return Vec::new();
    }
    let mut out = Vec::new();
    for plugin in list(state).unwrap_or_default() {
        if !plugin.enabled {
            continue;
        }
        for tool in tools_of(&plugin) {
            out.push(ToolInfo {
                name: format!("plugin.{}.{}", plugin.id, tool.name),
                title: format!("{}: {}", plugin.manifest.name, tool.name),
                description: format!(
                    "{}{}",
                    tool.description,
                    if plugin.verified {
                        ""
                    } else {
                        " (unverified plugin)"
                    }
                ),
                risk: "approval".into(),
                args: tool
                    .args
                    .iter()
                    .map(|arg| crate::models::ToolArg {
                        name: arg.name.clone(),
                        label: arg.label.clone(),
                        kind: arg.kind.clone(),
                        required: arg.required,
                        placeholder: arg.placeholder.clone(),
                    })
                    .collect(),
                available: true,
                unavailable_reason: None,
            });
        }
    }
    out
}

pub fn split_tool_name(name: &str) -> Option<(&str, &str)> {
    let rest = name.strip_prefix("plugin.")?;
    let (plugin_id, tool) = rest.split_once('.')?;
    Some((plugin_id, tool))
}

/// Build the approval preview for a plugin tool.
pub fn describe(
    state: &AppState,
    plugin_id: &str,
    tool_name: &str,
    args: &Value,
) -> AppResult<(String, String)> {
    let plugin = get(state, plugin_id)?;
    let tool = plugin
        .manifest
        .tools
        .iter()
        .find(|tool| tool.name == tool_name)
        .ok_or_else(|| AppError::not_found("That plugin tool no longer exists."))?;
    let permissions = if plugin.manifest.permissions.is_empty() {
        "none declared".to_string()
    } else {
        plugin.manifest.permissions.join(", ")
    };
    let detail = format!(
        "Plugin: {} {}\nTrust: {}\nDeclared permissions: {}\nEntry: {} {}\nArguments:\n{}\n\nPlugins run with your user rights — review the folder before approving.",
        plugin.manifest.name,
        plugin.manifest.version,
        if plugin.verified { "signature verified" } else { "UNVERIFIED" },
        permissions,
        plugin.manifest.entry.command,
        plugin.manifest.entry.args.join(" "),
        serde_json::to_string_pretty(args).unwrap_or_else(|_| "{}".into())
    );
    let _ = tool;
    Ok((format!("Run plugin tool “{tool_name}”"), detail))
}

fn interpreter_for(command: &str) -> AppResult<PathBuf> {
    crate::tools::find_interpreter(command)
}

async fn execute(
    state: &Arc<AppState>,
    plugin: &InstalledPlugin,
    tool: &ManifestTool,
    args: &Value,
) -> AppResult<ToolOutcome> {
    // Validate declared arguments, resolving paths against approved folders.
    let roots = state.settings().root_paths();
    let mut normalized = serde_json::Map::new();
    for declared in &tool.args {
        let value = args.get(&declared.name).cloned().unwrap_or(Value::Null);
        let empty = value.is_null() || value.as_str().map(|s| s.trim().is_empty()).unwrap_or(false);
        if empty {
            if declared.required {
                return Err(AppError::validation(format!(
                    "“{}” is required.",
                    if declared.label.is_empty() {
                        &declared.name
                    } else {
                        &declared.label
                    }
                )));
            }
            continue;
        }
        if declared.kind == "path" {
            let raw = value
                .as_str()
                .ok_or_else(|| AppError::validation("A path must be text."))?;
            let resolved = security::resolve_within(&roots, raw, false)?;
            normalized.insert(declared.name.clone(), json!(resolved.to_string_lossy()));
        } else if declared.kind == "number" {
            let number = value
                .as_f64()
                .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
                .ok_or_else(|| {
                    AppError::validation(format!("“{}” must be a number.", declared.name))
                })?;
            normalized.insert(declared.name.clone(), json!(number));
        } else if declared.kind == "bool" {
            let flag = value.as_bool().unwrap_or(false);
            normalized.insert(declared.name.clone(), json!(flag));
        } else {
            normalized.insert(declared.name.clone(), value);
        }
    }

    let request = json!({
        "apiVersion": API_VERSION,
        "tool": tool.name,
        "args": Value::Object(normalized),
        "permissions": plugin.manifest.permissions,
        "pluginId": plugin.id,
    });

    let binary = interpreter_for(&plugin.manifest.entry.command)?;
    let mut command = tokio::process::Command::new(binary);
    for arg in &plugin.manifest.entry.args {
        command.arg(arg);
    }
    command.current_dir(&plugin.path);
    command.env("NOVAMIND_PLUGIN", "1");
    command.env("NOVAMIND_PLUGIN_ID", &plugin.id);
    command.stdin(std::process::Stdio::piped());
    command.stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::piped());

    let mut child = command
        .spawn()
        .map_err(|e| AppError::io(format!("Could not start the plugin: {e}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        use tokio::io::AsyncWriteExt;
        let payload = serde_json::to_vec(&request)?;
        stdin
            .write_all(&payload)
            .await
            .map_err(|e| AppError::io(format!("Could not send data to the plugin: {e}")))?;
        let _ = stdin.shutdown().await;
    }

    let timeout = Duration::from_secs(
        plugin
            .manifest
            .entry
            .timeout_secs
            .unwrap_or(60)
            .clamp(1, 300),
    );
    let output = match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(output)) => output,
        Ok(Err(e)) => return Err(AppError::io(format!("The plugin failed to run: {e}"))),
        Err(_) => {
            return Err(AppError::validation(
                "The plugin exceeded its time limit and was stopped.",
            ))
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if stdout.len() > MAX_OUTPUT_BYTES {
        return Err(AppError::validation(
            "The plugin returned more than 1 MB of output.",
        ));
    }
    if !output.status.success() {
        let detail: String = stderr.chars().take(400).collect();
        return Err(AppError::provider(format!(
            "The plugin exited with {}. {}",
            output.status.code().unwrap_or(-1),
            if detail.trim().is_empty() {
                "No error output."
            } else {
                detail.trim()
            }
        )));
    }
    let response: Value = serde_json::from_str(stdout.trim())
        .map_err(|_| AppError::validation("The plugin did not return a JSON object on stdout."))?;
    let ok = response
        .get("ok")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let summary = response
        .get("summary")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            if ok {
                "Plugin finished.".into()
            } else {
                "Plugin reported a failure.".into()
            }
        });
    let data = response.get("data").cloned().unwrap_or(Value::Null);

    if let Ok(conn) = state.conn() {
        let _ = audit::record(
            &conn,
            "plugin",
            &format!("Ran {}.{}", plugin.manifest.name, tool.name),
            &format!(
                "ok: {ok}; permissions: {}",
                plugin.manifest.permissions.join(", ")
            ),
            if ok { "allowed" } else { "error" },
        );
    }
    Ok(ToolOutcome {
        ok,
        summary,
        data,
        approval_id: None,
        needs_approval: false,
    })
}

pub async fn run_tool(
    state: &Arc<AppState>,
    plugin_id: &str,
    tool_name: &str,
    args: &Value,
) -> AppResult<ToolOutcome> {
    if !state.settings().plugins_enabled {
        return Err(AppError::permission(
            "Plugins are disabled in Settings → Extensions.",
        ));
    }
    let plugin = get(state, plugin_id)?;
    if !plugin.enabled {
        return Err(AppError::permission("That plugin is disabled."));
    }
    let tool = plugin
        .manifest
        .tools
        .iter()
        .find(|tool| tool.name == tool_name)
        .cloned()
        .ok_or_else(|| AppError::not_found("That plugin tool no longer exists."))?;
    execute(state, &plugin, &tool, args).await
}

// ------------------------------ commands ------------------------------

#[tauri::command]
pub fn plugins_list(state: State<'_, Arc<AppState>>) -> AppResult<Vec<PluginInfo>> {
    infos(&state)
}

#[tauri::command]
pub fn plugin_install(state: State<'_, Arc<AppState>>, path: String) -> AppResult<PluginInfo> {
    install(&state, Path::new(&path))
}

#[tauri::command]
pub fn plugin_enable(
    state: State<'_, Arc<AppState>>,
    id: String,
    enabled: bool,
) -> AppResult<PluginInfo> {
    set_enabled(&state, &id, enabled)
}

#[tauri::command]
pub fn plugin_remove(state: State<'_, Arc<AppState>>, id: String) -> AppResult<()> {
    remove(&state, &id)
}

#[tauri::command]
pub fn plugin_verify_all(state: State<'_, Arc<AppState>>) -> AppResult<Vec<PluginInfo>> {
    let settings = state.settings();
    {
        let conn = state.conn()?;
        for plugin in list(&state)? {
            let manifest_path = plugin.path.join("plugin.json");
            let verified = match (&plugin.signature, std::fs::read(&manifest_path).ok()) {
                (Some(signature), Some(bytes)) => {
                    verify_signature(&bytes, signature, &settings.plugin_trusted_keys)
                }
                _ => false,
            };
            conn.execute(
                "UPDATE plugins SET verified = ?1 WHERE id = ?2",
                rusqlite::params![verified as i64, plugin.id],
            )?;
        }
    }
    infos(&state)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_json(id: &str) -> String {
        format!(
            r#"{{"manifestVersion":1,"id":"{id}","name":"Demo","version":"1.0.0","entry":{{"command":"python","args":["main.py"]}},"permissions":["files.read"],"tools":[{{"name":"count","description":"Counts words","args":[{{"name":"path","kind":"path","required":true}}]}}]}}"#
        )
    }

    #[test]
    fn validates_manifests() {
        assert!(parse_manifest(manifest_json("demo.plugin").as_bytes()).is_err());
        let manifest = parse_manifest(manifest_json("demo_plugin").as_bytes()).unwrap();
        assert_eq!(manifest.tools.len(), 1);
    }

    #[test]
    fn rejects_unknown_permissions_and_commands() {
        let json = manifest_json("demo_plugin").replace("\"files.read\"", "\"root.access\"");
        assert!(parse_manifest(json.as_bytes()).is_err());
        let json = manifest_json("demo_plugin").replace("\"python\"", "\"bash\"");
        assert!(parse_manifest(json.as_bytes()).is_err());
    }

    #[test]
    fn rejects_bad_ids_and_tool_names() {
        let json = manifest_json("demo_plugin").replace("\"demo_plugin\"", "\"../evil\"");
        assert!(parse_manifest(json.as_bytes()).is_err());
        let json = manifest_json("demo_plugin").replace("\"count\"", "\"../count\"");
        assert!(parse_manifest(json.as_bytes()).is_err());
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn installs_and_runs_the_example_plugin() {
        let root = std::env::temp_dir().join(format!("novamind-plugin-{}", crate::db::new_id("t")));
        std::fs::create_dir_all(&root).unwrap();
        let paths = crate::db::AppPaths::new(root.clone()).unwrap();
        let conn = crate::db::open_in_memory().unwrap();
        let mut settings = crate::settings::Settings {
            roots: vec![root.to_string_lossy().to_string()],
            ..Default::default()
        };
        settings.plugins_enabled = true;
        settings.normalize();
        let state = Arc::new(AppState::new(paths, conn, settings).unwrap());

        eprintln!("state ready");
        let source = std::path::Path::new("../examples/plugins/word-count");
        assert!(source.is_dir(), "example plugin folder missing");
        let installed = install(&state, source).expect("install");
        eprintln!("installed");
        assert_eq!(installed.id, "word_count");
        assert!(!installed.verified, "the example is unsigned");

        let text_file = root.join("sample.txt");
        std::fs::write(&text_file, "one two three four five\n").unwrap();
        eprintln!("running");
        let outcome = run_tool(
            &state,
            "word_count",
            "count",
            &json!({ "path": text_file.to_string_lossy() }),
        )
        .await
        .expect("run plugin");
        assert!(outcome.ok, "{}", outcome.summary);
        assert_eq!(outcome.data.get("words").and_then(|v| v.as_i64()), Some(5));
    }
}

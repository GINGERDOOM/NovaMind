//! Data transfer objects shared with the frontend. Field names are camelCase on
//! the wire so TypeScript definitions stay idiomatic.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub project_id: Option<String>,
    pub model: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub pinned: bool,
    pub message_count: i64,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub conversation_id: String,
    pub role: String,
    pub content: String,
    pub created_at: String,
    #[serde(default)]
    pub meta: MessageMeta,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MessageMeta {
    pub model: Option<String>,
    pub provider: Option<String>,
    pub local: Option<bool>,
    pub tokens: Option<i64>,
    pub elapsed_ms: Option<i64>,
    pub error: Option<String>,
    pub sources: Vec<SourceRef>,
    pub used_knowledge: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SourceRef {
    pub title: String,
    pub url: String,
    pub publisher: String,
    pub published: Option<String>,
    pub accessed: String,
    /// "primary" | "reference" | "news" | "other"
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub id: String,
    pub title: String,
    pub path: String,
    pub kind: String,
    pub bytes: i64,
    pub hash: String,
    pub pages: i64,
    pub added_at: String,
    pub chunks: i64,
    pub embedding_model: Option<String>,
    /// Original file the document was imported from, when it still exists.
    pub source_path: Option<String>,
    pub source_mtime: Option<i64>,
    /// True when the original file has changed since it was imported.
    pub stale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub document_id: String,
    pub document_title: String,
    pub chunk_id: String,
    pub page: Option<i64>,
    pub score: f64,
    pub snippet: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub title: String,
    pub notes: String,
    pub status: String,
    pub priority: String,
    pub due_at: Option<String>,
    pub project_id: Option<String>,
    pub checklist: Vec<ChecklistItem>,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecklistItem {
    pub id: String,
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Trigger {
    Manual,
    Startup,
    Interval { minutes: i64 },
    Daily { time: String },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub tool: String,
    #[serde(default)]
    pub args: Value,
    #[serde(default)]
    pub label: String,
    /// Optional condition evaluated against the previous step's output.
    #[serde(default)]
    pub when: Option<StepCondition>,
    /// Extra attempts after a failure (0 = no retry).
    #[serde(default)]
    pub retries: u32,
    #[serde(default)]
    pub retry_delay_secs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StepCondition {
    pub contains: Option<String>,
    pub equals: Option<String>,
    pub not_empty: bool,
}

impl StepCondition {
    pub fn is_empty(&self) -> bool {
        self.contains.is_none() && self.equals.is_none() && !self.not_empty
    }

    /// Conditions only ever match on text the previous step produced.
    pub fn matches(&self, previous: &str) -> bool {
        if self.is_empty() {
            return true;
        }
        if self.not_empty && previous.trim().is_empty() {
            return false;
        }
        if let Some(needle) = &self.contains {
            if !previous.to_lowercase().contains(&needle.to_lowercase()) {
                return false;
            }
        }
        if let Some(expected) = &self.equals {
            if previous.trim() != expected.trim() {
                return false;
            }
        }
        true
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Automation {
    pub id: String,
    pub name: String,
    pub description: String,
    pub trigger: Trigger,
    pub steps: Vec<Step>,
    pub enabled: bool,
    pub last_run_at: Option<String>,
    pub next_run_at: Option<String>,
    pub created_at: String,
    /// Set when the most recent run needs the user's approval.
    pub awaiting_approval: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunStep {
    pub index: usize,
    pub tool: String,
    pub label: String,
    pub status: String, // "ok" | "failed" | "skipped" | "pending" | "awaiting_approval"
    pub detail: String,
    pub at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub automation_id: String,
    pub automation_name: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub status: String, // "running" | "ok" | "failed" | "awaiting_approval" | "cancelled"
    pub log: Vec<RunStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub id: String,
    pub run_id: Option<String>,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub status: String, // "pending" | "approved" | "denied" | "expired"
    pub created_at: String,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub provider: String,
    /// "chat" | "embedding"
    pub kind: String,
    pub size_bytes: Option<i64>,
    pub context: Option<i64>,
    pub local: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub id: String,
    pub name: String,
    pub url: String,
    pub reachable: bool,
    pub local: bool,
    pub requires_key: bool,
    pub has_key: bool,
    pub models: Vec<ModelInfo>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStats {
    pub cpu_percent: f64,
    pub mem_used_bytes: u64,
    pub mem_total_bytes: u64,
    pub disk_free_bytes: u64,
    pub disk_total_bytes: u64,
    pub app_mem_bytes: u64,
    pub process_count: usize,
    pub uptime_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub settings: crate::settings::Settings,
    pub providers: Vec<ProviderStatus>,
    pub app_version: String,
    pub data_dir: String,
    pub db_bytes: u64,
    pub library_bytes: u64,
    pub has_api_key: bool,
    pub key_store: String,
    pub stats: SystemStats,
    pub counts: Counts,
    pub pending_approvals: Vec<Approval>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub conversations: i64,
    pub documents: i64,
    pub tasks_open: i64,
    pub automations: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResearchResult {
    pub question: String,
    pub answer: String,
    pub sources: Vec<SourceRef>,
    pub generated_by: String,
    pub notes: Vec<String>,
    pub elapsed_ms: i64,
    pub searched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolInfo {
    pub name: String,
    pub title: String,
    pub description: String,
    /// "safe" | "approval" | "network"
    pub risk: String,
    pub args: Vec<ToolArg>,
    pub available: bool,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolArg {
    pub name: String,
    pub label: String,
    pub kind: String, // "text" | "path" | "number" | "bool" | "select"
    pub required: bool,
    pub placeholder: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolOutcome {
    pub ok: bool,
    pub summary: String,
    pub data: Value,
    pub approval_id: Option<String>,
    pub needs_approval: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptEntry {
    pub id: String,
    pub name: String,
    pub interpreter: String,
    pub path: String,
    pub args: Vec<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub title: String,
    pub body: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: i64,
    pub at: String,
    pub kind: String,
    pub summary: String,
    pub detail: String,
    pub decision: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub imported: Vec<Document>,
    pub skipped: Vec<String>,
    pub failed: Vec<String>,
    pub embedded: usize,
    pub ocred: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub created_at: String,
    pub conversation_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginArg {
    pub name: String,
    pub label: String,
    pub kind: String,
    pub required: bool,
    pub placeholder: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginTool {
    pub plugin_id: String,
    pub plugin_name: String,
    pub name: String,
    pub description: String,
    pub permissions: Vec<String>,
    pub args: Vec<PluginArg>,
    pub verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub permissions: Vec<String>,
    pub verified: bool,
    pub enabled: bool,
    pub installed_at: String,
    pub tools: Vec<PluginTool>,
    pub signature: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRecord {
    pub id: String,
    pub path: String,
    pub bytes: i64,
    pub encrypted: bool,
    pub created_at: String,
}

//! User settings. Stored as one JSON document in the `settings` table, validated
//! and clamped on every write so the rest of the app can trust the values.

use crate::error::{AppError, AppResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const SETTINGS_KEY: &str = "app";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    // Appearance
    pub theme: String,   // "dark" | "midnight" | "system"
    pub accent: String,  // "cyan" | "blue" | "violet" | "emerald"
    pub density: String, // "comfortable" | "compact"
    pub font_scale: f64, // 0.9 ..= 1.3
    pub reduce_motion: bool,

    // Models
    pub provider: String, // "auto" | "ollama" | "openai" | "builtin"
    pub ollama_url: String,
    pub openai_base_url: String,
    pub chat_model: String,
    pub embed_model: String,
    pub temperature: f64,
    pub context_messages: i64,
    pub max_tokens: i64,
    pub use_knowledge: bool,

    // Privacy and network
    pub privacy_mode: String, // "strict" | "guarded" | "open"
    pub allow_network: bool,
    pub research_sources: i64,
    pub search_provider: String, // "auto" | "searx" | "duckduckgo" | "wikipedia"
    pub searx_url: String,
    pub cloud_enabled: bool,
    pub cloud_base_url: String,
    pub cloud_model: String,

    // Permissions
    pub roots: Vec<String>,
    pub confirm_destructive: bool,
    pub automation_concurrency: i64,

    // Automation, backups and extensions
    pub backup_auto: bool,
    pub backup_every_days: i64,
    pub backup_keep: i64,
    pub plugins_enabled: bool,
    pub plugin_trusted_keys: Vec<String>,
    pub ocr_enabled: bool,
    pub ocr_languages: String,
    pub notifications_enabled: bool,
    pub keep_in_tray: bool,
    pub speak_replies: bool,

    // Housekeeping
    pub onboarding_done: bool,
    pub last_section: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            accent: "cyan".into(),
            density: "comfortable".into(),
            font_scale: 1.0,
            reduce_motion: false,
            provider: "auto".into(),
            ollama_url: "http://127.0.0.1:11434".into(),
            openai_base_url: "http://127.0.0.1:1234/v1".into(),
            chat_model: String::new(),
            embed_model: String::new(),
            temperature: 0.6,
            context_messages: 16,
            max_tokens: 1024,
            use_knowledge: true,
            privacy_mode: "guarded".into(),
            allow_network: false,
            research_sources: 4,
            search_provider: "auto".into(),
            searx_url: String::new(),
            cloud_enabled: false,
            cloud_base_url: "https://api.openai.com/v1".into(),
            cloud_model: String::new(),
            roots: Vec::new(),
            confirm_destructive: true,
            automation_concurrency: 1,
            backup_auto: false,
            backup_every_days: 7,
            backup_keep: 4,
            plugins_enabled: false,
            plugin_trusted_keys: Vec::new(),
            ocr_enabled: false,
            ocr_languages: "eng".into(),
            notifications_enabled: false,
            keep_in_tray: false,
            speak_replies: false,
            onboarding_done: false,
            last_section: "home".into(),
        }
    }
}

impl Settings {
    pub fn load(conn: &Connection) -> AppResult<Self> {
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![SETTINGS_KEY],
                |r| r.get(0),
            )
            .optional()?;
        match raw {
            None => Ok(Self::default()),
            Some(json) => serde_json::from_str(&json)
                .map_err(|e| {
                    AppError::db(format!(
                        "Stored settings could not be read ({e}); defaults were used."
                    ))
                })
                .or_else(|_| Ok(Self::default())),
        }
    }

    pub fn save(&self, conn: &Connection) -> AppResult<()> {
        let json = serde_json::to_string(self)?;
        conn.execute(
            "INSERT INTO settings(key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![SETTINGS_KEY, json, crate::db::now()],
        )?;
        Ok(())
    }

    /// Clamp and validate. Unknown values fall back to safe defaults rather than
    /// failing the whole save, so a stray field can never brick the app.
    pub fn normalize(&mut self) {
        if !matches!(self.theme.as_str(), "dark" | "midnight" | "system") {
            self.theme = "dark".into();
        }
        if !matches!(self.accent.as_str(), "cyan" | "blue" | "violet" | "emerald") {
            self.accent = "cyan".into();
        }
        if !matches!(self.density.as_str(), "comfortable" | "compact") {
            self.density = "comfortable".into();
        }
        self.font_scale = self.font_scale.clamp(0.9, 1.3);
        if !matches!(
            self.provider.as_str(),
            "auto" | "ollama" | "openai" | "builtin"
        ) {
            self.provider = "auto".into();
        }
        self.temperature = self.temperature.clamp(0.0, 1.5);
        self.context_messages = self.context_messages.clamp(2, 60);
        self.max_tokens = self.max_tokens.clamp(128, 8192);
        if !matches!(self.privacy_mode.as_str(), "strict" | "guarded" | "open") {
            self.privacy_mode = "guarded".into();
        }
        if !matches!(
            self.search_provider.as_str(),
            "auto" | "searx" | "duckduckgo" | "wikipedia"
        ) {
            self.search_provider = "auto".into();
        }
        self.research_sources = self.research_sources.clamp(1, 8);
        self.cloud_base_url = self.cloud_base_url.trim().trim_end_matches('/').to_string();
        if !(self.cloud_base_url.starts_with("http://")
            || self.cloud_base_url.starts_with("https://"))
        {
            self.cloud_base_url = "https://api.openai.com/v1".into();
        }
        self.automation_concurrency = self.automation_concurrency.clamp(1, 4);
        for url in [&mut self.ollama_url, &mut self.openai_base_url] {
            *url = url.trim().trim_end_matches('/').to_string();
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                *url = if url.starts_with("11434") {
                    "http://127.0.0.1:11434".into()
                } else {
                    "http://127.0.0.1:1234/v1".into()
                };
            }
        }
        // Strict privacy means no cloud provider may be used, whatever the checkbox says.
        if self.privacy_mode == "strict" {
            self.cloud_enabled = false;
        }
        self.backup_every_days = self.backup_every_days.clamp(1, 90);
        self.backup_keep = self.backup_keep.clamp(1, 52);
        self.ocr_languages = self
            .ocr_languages
            .split(['+', ',', ' '])
            .map(|part| part.trim())
            .filter(|part| {
                !part.is_empty()
                    && part.len() <= 8
                    && part.chars().all(|c| c.is_ascii_alphanumeric())
            })
            .collect::<Vec<_>>()
            .join("+");
        if self.ocr_languages.is_empty() {
            self.ocr_languages = "eng".into();
        }
        self.plugin_trusted_keys = self
            .plugin_trusted_keys
            .iter()
            .map(|key| key.trim().to_string())
            .filter(|key| !key.is_empty())
            .collect();
        if !matches!(
            self.last_section.as_str(),
            "home"
                | "chat"
                | "research"
                | "tasks"
                | "automations"
                | "knowledge"
                | "tools"
                | "settings"
        ) {
            self.last_section = "home".into();
        }
        let mut roots: Vec<String> = self
            .roots
            .iter()
            .map(|r| r.trim().to_string())
            .filter(|r| !r.is_empty())
            .collect();
        roots.sort();
        roots.dedup();
        self.roots = roots;
    }

    pub fn root_paths(&self) -> Vec<PathBuf> {
        self.roots
            .iter()
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .collect()
    }

    pub fn research_sources(&self) -> usize {
        self.research_sources.clamp(1, 8) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_out_of_range_values() {
        let mut s = Settings {
            temperature: 9.0,
            max_tokens: 10,
            context_messages: 500,
            ..Default::default()
        };
        s.normalize();
        assert_eq!(s.temperature, 1.5);
        assert_eq!(s.max_tokens, 128);
        assert_eq!(s.context_messages, 60);
    }

    #[test]
    fn strict_privacy_disables_cloud() {
        let mut s = Settings {
            privacy_mode: "strict".into(),
            cloud_enabled: true,
            ..Default::default()
        };
        s.normalize();
        assert!(!s.cloud_enabled);
    }

    #[test]
    fn roundtrips_through_sqlite() {
        let conn = crate::db::open_in_memory().unwrap();
        let mut s = Settings {
            accent: "violet".into(),
            roots: vec!["C:/tmp".into()],
            ..Settings::default()
        };
        s.normalize();
        s.save(&conn).unwrap();
        let loaded = Settings::load(&conn).unwrap();
        assert_eq!(loaded.accent, "violet");
        assert_eq!(loaded.roots, vec!["C:/tmp".to_string()]);
    }
}

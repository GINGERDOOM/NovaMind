//! Shared application state and the HTTP client factory.

use crate::db::AppPaths;
use crate::error::{AppError, AppResult};
use crate::models::ProviderStatus;
use crate::settings::Settings;
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

pub struct AppState {
    pub paths: AppPaths,
    pub db: Mutex<Connection>,
    pub http: reqwest::Client,
    settings: RwLock<Settings>,
    provider_cache: Mutex<Option<(Instant, Vec<ProviderStatus>)>>,
    streams: Mutex<HashMap<String, Arc<AtomicBool>>>,
    active_chats: Mutex<HashSet<String>>,
    cancelled_runs: Mutex<HashSet<String>>,
    pub started: Instant,
}

impl AppState {
    pub fn new(paths: AppPaths, conn: Connection, settings: Settings) -> AppResult<Self> {
        let http = build_http()?;
        Ok(Self {
            paths,
            db: Mutex::new(conn),
            http,
            settings: RwLock::new(settings),
            provider_cache: Mutex::new(None),
            streams: Mutex::new(HashMap::new()),
            active_chats: Mutex::new(HashSet::new()),
            cancelled_runs: Mutex::new(HashSet::new()),
            started: Instant::now(),
        })
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn set_settings(&self, mut next: Settings) -> AppResult<Settings> {
        next.normalize();
        {
            let conn = self
                .db
                .lock()
                .map_err(|_| AppError::internal("Database lock poisoned"))?;
            next.save(&conn)?;
        }
        if let Ok(mut guard) = self.settings.write() {
            *guard = next.clone();
        }
        self.clear_provider_cache();
        Ok(next)
    }

    pub fn conn(&self) -> AppResult<std::sync::MutexGuard<'_, Connection>> {
        self.db
            .lock()
            .map_err(|_| AppError::internal("Database lock poisoned"))
    }

    pub fn cached_providers(&self) -> Option<Vec<ProviderStatus>> {
        let guard = self.provider_cache.lock().ok()?;
        let (at, statuses) = guard.as_ref()?;
        if at.elapsed() < Duration::from_secs(12) {
            Some(statuses.clone())
        } else {
            None
        }
    }

    pub fn cache_providers(&self, statuses: Vec<ProviderStatus>) {
        if let Ok(mut guard) = self.provider_cache.lock() {
            *guard = Some((Instant::now(), statuses));
        }
    }

    pub fn clear_provider_cache(&self) {
        if let Ok(mut guard) = self.provider_cache.lock() {
            *guard = None;
        }
    }

    pub fn register_stream(&self, id: &str) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        if let Ok(mut streams) = self.streams.lock() {
            streams.insert(id.to_string(), flag.clone());
        }
        flag
    }

    pub fn finish_stream(&self, id: &str) {
        if let Ok(mut streams) = self.streams.lock() {
            streams.remove(id);
        }
    }

    pub fn cancel_stream(&self, id: &str) -> bool {
        if let Ok(streams) = self.streams.lock() {
            if let Some(flag) = streams.get(id) {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
                return true;
            }
        }
        false
    }

    /// Claim a conversation for streaming. Returns false if one is already running.
    pub fn begin_chat(&self, conversation_id: &str) -> bool {
        match self.active_chats.lock() {
            Ok(mut set) => set.insert(conversation_id.to_string()),
            Err(_) => false,
        }
    }

    pub fn end_chat(&self, conversation_id: &str) {
        if let Ok(mut set) = self.active_chats.lock() {
            set.remove(conversation_id);
        }
    }

    /// Ask a running automation to stop after the current step.
    pub fn cancel_run(&self, run_id: &str) {
        if let Ok(mut set) = self.cancelled_runs.lock() {
            set.insert(run_id.to_string());
        }
    }

    pub fn is_run_cancelled(&self, run_id: &str) -> bool {
        self.cancelled_runs
            .lock()
            .map(|set| set.contains(run_id))
            .unwrap_or(false)
    }

    pub fn clear_run_cancel(&self, run_id: &str) {
        if let Ok(mut set) = self.cancelled_runs.lock() {
            set.remove(run_id);
        }
    }

    pub fn has_active_stream(&self) -> bool {
        self.streams.lock().map(|s| !s.is_empty()).unwrap_or(false)
    }
}

/// Shared client for every outbound request. Timeouts are short on connect and
/// generous on read so a slow local model does not look like a hang, while a
/// dead host fails quickly.
pub fn build_http() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(format!(
            "NovaMind/{} (+local desktop app)",
            env!("CARGO_PKG_VERSION")
        ))
        .connect_timeout(Duration::from_secs(5))
        .read_timeout(Duration::from_secs(180))
        .redirect(reqwest::redirect::Policy::limited(4))
        .pool_max_idle_per_host(4)
        .build()
        .map_err(|e| AppError::internal(format!("Could not initialise the HTTP client: {e}")))
}

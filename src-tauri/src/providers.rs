//! Model providers.
//!
//! Three targets are supported:
//! * **Ollama** — `http://127.0.0.1:11434`, streaming NDJSON.
//! * **OpenAI-compatible** — LM Studio, llama.cpp server, vLLM, Jan, or a cloud
//!   endpoint. Streaming Server-Sent Events. Cloud use requires an explicit
//!   opt-in, a stored key and a privacy mode that allows it.
//! * **Builtin** — no model at all. NovaMind still works: it answers with
//!   extractive passages when reference material is available, and is explicit
//!   that no model is connected instead of inventing an answer.

use crate::error::{AppError, AppResult};
use crate::models::{ModelInfo, ProviderStatus};
use crate::settings::Settings;
use crate::state::AppState;
use crate::text;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn new(role: &str, content: impl Into<String>) -> Self {
        Self {
            role: role.to_string(),
            content: content.into(),
        }
    }
    fn json(&self) -> Value {
        json!({ "role": self.role, "content": self.content })
    }
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub model: String,
    pub temperature: f64,
    pub max_tokens: i64,
}

#[derive(Debug, Clone)]
pub struct ChatOutcome {
    pub text: String,
    pub model: String,
    pub provider: String,
    pub local: bool,
    pub tokens: Option<i64>,
    pub cancelled: bool,
}

#[derive(Debug, Clone)]
pub enum Target {
    Ollama {
        base: String,
        model: String,
    },
    OpenAi {
        base: String,
        key: Option<String>,
        cloud: bool,
        model: String,
    },
    Builtin {
        reason: String,
    },
}

impl Target {
    pub fn provider_name(&self) -> &'static str {
        match self {
            Target::Ollama { .. } => "ollama",
            Target::OpenAi { cloud: false, .. } => "openai-compatible",
            Target::OpenAi { cloud: true, .. } => "cloud",
            Target::Builtin { .. } => "builtin",
        }
    }
    pub fn is_local(&self) -> bool {
        match self {
            Target::Ollama { .. } => true,
            Target::OpenAi { cloud, .. } => !cloud,
            Target::Builtin { .. } => true,
        }
    }
    pub fn model(&self) -> String {
        match self {
            Target::Ollama { model, .. } | Target::OpenAi { model, .. } => model.clone(),
            Target::Builtin { .. } => "offline-assist".into(),
        }
    }
}

pub fn is_local_url(raw: &str) -> bool {
    match url::Url::parse(raw) {
        Ok(u) => match u.host_str() {
            Some(host) => {
                let host = host.to_ascii_lowercase();
                host == "localhost"
                    || host == "127.0.0.1"
                    || host == "::1"
                    || host == "[::1]"
                    || host.ends_with(".local")
                    || host.starts_with("192.168.")
                    || host.starts_with("10.")
                    || host.ends_with(".internal")
            }
            None => false,
        },
        Err(_) => false,
    }
}

/// Build the SSE/NDJSON request bodies separately so they can be unit-tested.
fn ollama_body(messages: &[ChatMessage], req: &ChatRequest) -> Value {
    json!({
        "model": req.model,
        "messages": messages.iter().map(|m| m.json()).collect::<Vec<_>>(),
        "stream": true,
        "options": { "temperature": req.temperature, "num_predict": req.max_tokens }
    })
}

fn openai_body(messages: &[ChatMessage], req: &ChatRequest) -> Value {
    json!({
        "model": req.model,
        "messages": messages.iter().map(|m| m.json()).collect::<Vec<_>>(),
        "stream": true,
        "temperature": req.temperature,
        "max_tokens": req.max_tokens
    })
}

fn first_choice_text(v: &Value) -> Option<&str> {
    v.get("choices")?
        .get(0)?
        .get("delta")?
        .get("content")?
        .as_str()
}

/// Some local models (Qwen3, DeepSeek-R1 and friends) stream their reasoning in a
/// separate field before the answer. NovaMind shows it live rather than dropping it.
fn first_choice_reasoning(v: &Value) -> Option<&str> {
    let delta = v.get("choices")?.get(0)?.get("delta")?;
    delta
        .get("reasoning_content")
        .or_else(|| delta.get("reasoning"))
        .and_then(|value| value.as_str())
}

/// Parse one OpenAI-style SSE payload. Returns `(text, reasoning, done)`.
fn parse_sse_data(data: &str) -> (Option<String>, Option<String>, bool) {
    let data = data.trim();
    if data == "[DONE]" {
        return (None, None, true);
    }
    let Ok(value) = serde_json::from_str::<Value>(data) else {
        return (None, None, false);
    };
    if let Some(err) = value
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
    {
        return (Some(format!("\u{0}ERROR:{err}")), None, true);
    }
    (
        first_choice_text(&value).map(|s| s.to_string()),
        first_choice_reasoning(&value).map(|s| s.to_string()),
        false,
    )
}

/// Parse one Ollama NDJSON line. Returns `(text, done, eval_count)`.
fn parse_ollama_line(line: &str) -> (Option<String>, bool, Option<i64>) {
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return (None, false, None);
    };
    if let Some(err) = value.get("error").and_then(|e| e.as_str()) {
        return (Some(format!("\u{0}ERROR:{err}")), true, None);
    }
    let done = value.get("done").and_then(|d| d.as_bool()).unwrap_or(false);
    let eval = value.get("eval_count").and_then(|c| c.as_i64());
    let text = value
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .map(|s| s.to_string());
    (text, done, eval)
}

fn friendly_http_error(status: u16, body: &str, model: &str) -> AppError {
    let snippet: String = body.chars().take(240).collect();
    match status {
        401 | 403 => AppError::provider("The provider rejected the request (check the API key or permissions)."),
        404 => AppError::provider(format!(
            "Model “{model}” was not found on that server. Pull or load it first, or choose another model in Settings → Models."
        )),
        400 if body.to_ascii_lowercase().contains("context") => AppError::provider(
            "The prompt was larger than this model's context window. Load a model with a bigger context, or reduce the sources to read.",
        ),
        429 => AppError::provider("The provider is rate limiting requests. Wait a moment and try again."),
        500..=599 => AppError::provider(format!("The model server reported an error ({status}): {snippet}")),
        _ => AppError::provider(format!("Provider returned HTTP {status}: {snippet}")),
    }
}

async fn list_ollama_models(base: &str, http: &reqwest::Client) -> Result<Vec<ModelInfo>, String> {
    let response = http
        .get(format!("{base}/api/tags"))
        .timeout(Duration::from_millis(1800))
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "Timed out".to_string()
            } else {
                format!("{e}")
            }
        })?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    let value: Value = response.json().await.map_err(|e| format!("{e}"))?;
    let mut models = Vec::new();
    if let Some(list) = value.get("models").and_then(|m| m.as_array()) {
        for item in list {
            let name = item
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or_default()
                .to_string();
            if name.is_empty() {
                continue;
            }
            let size = item.get("size").and_then(|s| s.as_i64());
            models.push(ModelInfo {
                id: name.clone(),
                name: name.clone(),
                provider: "ollama".into(),
                kind: if name.contains("embed") {
                    "embedding".into()
                } else {
                    "chat".into()
                },
                size_bytes: size,
                context: None,
                local: true,
            });
        }
    }
    Ok(models)
}

async fn list_openai_models(
    base: &str,
    key: Option<&str>,
    provider: &str,
    local: bool,
    http: &reqwest::Client,
) -> Result<Vec<ModelInfo>, String> {
    let mut request = http
        .get(format!("{base}/models"))
        .timeout(Duration::from_millis(1800));
    if let Some(key) = key {
        request = request.bearer_auth(key);
    }
    let response = request.send().await.map_err(|e| {
        if e.is_timeout() {
            "Timed out".to_string()
        } else {
            format!("{e}")
        }
    })?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    let value: Value = response.json().await.map_err(|e| format!("{e}"))?;
    let mut models = Vec::new();
    if let Some(list) = value.get("data").and_then(|d| d.as_array()) {
        for item in list {
            let id = item
                .get("id")
                .and_then(|i| i.as_str())
                .unwrap_or_default()
                .to_string();
            if id.is_empty() {
                continue;
            }
            models.push(ModelInfo {
                id: id.clone(),
                name: id.clone(),
                provider: provider.to_string(),
                kind: if id.to_ascii_lowercase().contains("embed") {
                    "embedding".into()
                } else {
                    "chat".into()
                },
                size_bytes: None,
                context: None,
                local,
            });
        }
    }
    Ok(models)
}

/// Probe all configured providers. Cached briefly in `AppState` so opening a
/// view does not hammer the local servers.
pub async fn provider_statuses(state: &AppState, refresh: bool) -> Vec<ProviderStatus> {
    if !refresh {
        if let Some(cached) = state.cached_providers() {
            return cached;
        }
    }
    let settings = state.settings();
    let cloud_key = if settings.cloud_enabled {
        crate::secrets::get_cloud_key()
    } else {
        None
    };

    let ollama = list_ollama_models(&settings.ollama_url, &state.http).await;
    let openai = list_openai_models(
        &settings.openai_base_url,
        None,
        "openai-compatible",
        is_local_url(&settings.openai_base_url),
        &state.http,
    )
    .await;
    let cloud = if settings.cloud_enabled && settings.privacy_mode != "strict" {
        list_openai_models(
            &settings.cloud_base_url,
            cloud_key.as_deref(),
            "cloud",
            false,
            &state.http,
        )
        .await
    } else {
        Err(if settings.privacy_mode == "strict" {
            "Blocked by Strict privacy mode".to_string()
        } else {
            "Cloud models are disabled".to_string()
        })
    };

    let statuses = vec![
        ProviderStatus {
            id: "ollama".into(),
            name: "Ollama".into(),
            url: settings.ollama_url.clone(),
            reachable: ollama.is_ok(),
            local: true,
            requires_key: false,
            has_key: true,
            models: ollama.clone().unwrap_or_default(),
            error: ollama.err(),
        },
        ProviderStatus {
            id: "openai".into(),
            name: if is_local_url(&settings.openai_base_url) {
                "Local OpenAI-compatible (LM Studio, llama.cpp)"
            } else {
                "OpenAI-compatible server"
            }
            .into(),
            url: settings.openai_base_url.clone(),
            reachable: openai.is_ok(),
            local: is_local_url(&settings.openai_base_url),
            requires_key: false,
            has_key: true,
            models: openai.clone().unwrap_or_default(),
            error: openai.err(),
        },
        ProviderStatus {
            id: "cloud".into(),
            name: "Cloud (optional)".into(),
            url: settings.cloud_base_url.clone(),
            reachable: cloud.is_ok(),
            local: false,
            requires_key: true,
            has_key: cloud_key.is_some(),
            models: cloud.clone().unwrap_or_default(),
            error: cloud.err(),
        },
    ];
    state.cache_providers(statuses.clone());
    statuses
}

pub fn default_chat_model(settings: &Settings, statuses: &[ProviderStatus]) -> Option<String> {
    if !settings.chat_model.is_empty() {
        return Some(settings.chat_model.clone());
    }
    statuses
        .iter()
        .flat_map(|p| p.models.iter())
        .find(|m| m.kind == "chat")
        .map(|m| m.id.clone())
}

/// Pick the provider for this request, honouring the user's explicit choice and
/// the privacy mode. Never silently sends data to a cloud endpoint.
pub async fn pick_target(state: &AppState) -> Target {
    let settings = state.settings();
    let cloud_key = if settings.cloud_enabled {
        crate::secrets::get_cloud_key()
    } else {
        None
    };
    let model_for = |provider: &str| -> String {
        if !settings.chat_model.is_empty() {
            return settings.chat_model.clone();
        }
        // Otherwise the caller fills in the first model from the probe below.
        let _ = provider;
        String::new()
    };

    match settings.provider.as_str() {
        "ollama" => {
            let models = list_ollama_models(&settings.ollama_url, &state.http)
                .await
                .unwrap_or_default();
            let model = choose_model(model_for("ollama"), &models, false);
            match model {
                Some(model) => Target::Ollama {
                    base: settings.ollama_url.clone(),
                    model,
                },
                None => Target::Builtin {
                    reason: format!(
                        "Ollama at {} is unreachable or has no models installed.",
                        settings.ollama_url
                    ),
                },
            }
        }
        "openai" => {
            let local = is_local_url(&settings.openai_base_url);
            if !local && (settings.privacy_mode == "strict" || !settings.cloud_enabled) {
                return Target::Builtin {
                    reason: "The configured OpenAI-compatible endpoint is remote, and cloud access is off."
                        .into(),
                };
            }
            let models = list_openai_models(
                &settings.openai_base_url,
                None,
                "openai-compatible",
                local,
                &state.http,
            )
            .await
            .unwrap_or_default();
            match choose_model(model_for("openai"), &models, false) {
                Some(model) => Target::OpenAi {
                    base: settings.openai_base_url.clone(),
                    key: None,
                    cloud: false,
                    model,
                },
                None => Target::Builtin {
                    reason: format!("No models are loaded at {}.", settings.openai_base_url),
                },
            }
        }
        "builtin" => Target::Builtin {
            reason: "Offline mode was selected in Settings.".into(),
        },
        _ => {
            // auto: local Ollama, then local OpenAI-compatible, then cloud if allowed,
            // then the builtin assistant.
            if let Ok(models) = list_ollama_models(&settings.ollama_url, &state.http).await {
                if let Some(model) = choose_model(model_for("ollama"), &models, false) {
                    return Target::Ollama {
                        base: settings.ollama_url.clone(),
                        model,
                    };
                }
            }
            let local = is_local_url(&settings.openai_base_url);
            if let Ok(models) = list_openai_models(
                &settings.openai_base_url,
                None,
                "openai-compatible",
                local,
                &state.http,
            )
            .await
            {
                if let Some(model) = choose_model(model_for("openai"), &models, false) {
                    return Target::OpenAi {
                        base: settings.openai_base_url.clone(),
                        key: None,
                        cloud: false,
                        model,
                    };
                }
            }
            if settings.cloud_enabled && settings.privacy_mode != "strict" {
                if let Some(key) = cloud_key.clone() {
                    if let Ok(models) = list_openai_models(
                        &settings.cloud_base_url,
                        Some(&key),
                        "cloud",
                        false,
                        &state.http,
                    )
                    .await
                    {
                        let preferred = if settings.cloud_model.is_empty() {
                            String::new()
                        } else {
                            settings.cloud_model.clone()
                        };
                        if let Some(model) = choose_model(preferred, &models, true) {
                            return Target::OpenAi {
                                base: settings.cloud_base_url.clone(),
                                key: Some(key),
                                cloud: true,
                                model,
                            };
                        }
                    }
                }
            }
            Target::Builtin {
                reason: "No local model server was found.".into(),
            }
        }
    }
}

fn choose_model(preferred: String, models: &[ModelInfo], require_chat: bool) -> Option<String> {
    if !preferred.is_empty() {
        let exists = models.iter().any(|m| m.id == preferred);
        if exists || models.is_empty() {
            return Some(preferred);
        }
    }
    models
        .iter()
        .filter(|m| !require_chat || m.kind == "chat")
        .find(|m| m.kind == "chat")
        .map(|m| m.id.clone())
        .or_else(|| models.first().map(|m| m.id.clone()))
}

/// Stream a chat completion. `on_delta` is called for every text fragment and is
/// responsible for forwarding to the UI. Cancellation is cooperative and checked
/// between fragments.
pub async fn stream_chat(
    target: &Target,
    messages: &[ChatMessage],
    req: &ChatRequest,
    cancel: &AtomicBool,
    on_delta: &mut (dyn FnMut(&str) + Send),
    on_reasoning: &mut (dyn FnMut(&str) + Send),
) -> AppResult<ChatOutcome> {
    match target {
        Target::Builtin { reason } => {
            let reply = builtin_reply(messages, reason);
            let mut out = String::new();
            let chars: Vec<char> = reply.chars().collect();
            for window in chars.chunks(12) {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let piece: String = window.iter().collect();
                out.push_str(&piece);
                on_delta(&piece);
                tokio::time::sleep(Duration::from_millis(12)).await;
            }
            Ok(ChatOutcome {
                text: out,
                model: "offline-assist".into(),
                provider: "builtin".into(),
                local: true,
                tokens: None,
                cancelled: cancel.load(Ordering::Relaxed),
            })
        }
        Target::Ollama { base, model } => {
            stream_ollama(base, model, messages, req, cancel, on_delta).await
        }
        Target::OpenAi {
            base,
            key,
            cloud,
            model,
        } => {
            stream_openai(
                base,
                key.as_deref(),
                *cloud,
                model,
                messages,
                req,
                cancel,
                on_delta,
                on_reasoning,
            )
            .await
        }
    }
}

async fn stream_ollama(
    base: &str,
    model: &str,
    messages: &[ChatMessage],
    req: &ChatRequest,
    cancel: &AtomicBool,
    on_delta: &mut (dyn FnMut(&str) + Send),
) -> AppResult<ChatOutcome> {
    let response = crate::state::build_http()?
        .post(format!("{base}/api/chat"))
        .json(&ollama_body(messages, req))
        .send()
        .await
        .map_err(|e| {
            AppError::provider(format!(
                "Could not reach Ollama at {base}. Start it with `ollama serve` and make sure “{model}” is pulled. ({e})"
            ))
        })?;
    if !response.status().is_success() {
        let status = response.status().as_u16();
        let body = response.text().await.unwrap_or_default();
        return Err(friendly_http_error(status, &body, model));
    }

    let mut out = String::new();
    let mut buffer = String::new();
    let mut tokens = None;
    let mut cancelled = false;
    let mut response = response;
    while let Some(chunk) = response.chunk().await? {
        buffer.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(idx) = buffer.find('\n') {
            let line: String = buffer.drain(..=idx).collect();
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let (piece, done, eval) = parse_ollama_line(line);
            if let Some(piece) = piece {
                if let Some(err) = piece.strip_prefix('\u{0}') {
                    return Err(AppError::provider(
                        err.trim_start_matches("ERROR:").to_string(),
                    ));
                }
                out.push_str(&piece);
                on_delta(&piece);
            }
            if done {
                tokens = eval.or(tokens);
                buffer.clear();
                break;
            }
        }
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
    }
    Ok(ChatOutcome {
        text: out.clone(),
        model: model.to_string(),
        provider: "ollama".into(),
        local: true,
        tokens: tokens.or(Some(text::approx_tokens(&out))),
        cancelled,
    })
}

#[allow(clippy::too_many_arguments)]
async fn stream_openai(
    base: &str,
    key: Option<&str>,
    cloud: bool,
    model: &str,
    messages: &[ChatMessage],
    req: &ChatRequest,
    cancel: &AtomicBool,
    on_delta: &mut (dyn FnMut(&str) + Send),
    on_reasoning: &mut (dyn FnMut(&str) + Send),
) -> AppResult<ChatOutcome> {
    let mut request = crate::state::build_http()?
        .post(format!("{base}/chat/completions"))
        .json(&openai_body(messages, req));
    if let Some(key) = key {
        request = request.bearer_auth(key);
    }
    let response = request.send().await.map_err(|e| {
        if cloud {
            AppError::provider(format!("Could not reach the cloud endpoint. Check your connection. ({e})"))
        } else {
            AppError::provider(format!(
                "Could not reach {base}. Start your local server (LM Studio, llama.cpp, vLLM or Jan) and load “{model}”. ({e})"
            ))
        }
    })?;
    if !response.status().is_success() {
        let status = response.status().as_u16();
        let body = response.text().await.unwrap_or_default();
        return Err(friendly_http_error(status, &body, model));
    }

    let mut out = String::new();
    let mut buffer = String::new();
    let mut cancelled = false;
    let mut response = response;
    'outer: while let Some(chunk) = response.chunk().await? {
        buffer.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(idx) = buffer.find('\n') {
            let line: String = buffer.drain(..=idx).collect();
            let line = line.trim();
            if let Some(data) = line.strip_prefix("data:") {
                let (piece, reasoning, done) = parse_sse_data(data);
                if let Some(piece) = piece {
                    if let Some(err) = piece.strip_prefix('\u{0}') {
                        return Err(AppError::provider(
                            err.trim_start_matches("ERROR:").to_string(),
                        ));
                    }
                    out.push_str(&piece);
                    on_delta(&piece);
                }
                if let Some(reasoning) = reasoning {
                    on_reasoning(&reasoning);
                }
                if done {
                    break 'outer;
                }
            }
        }
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
    }
    Ok(ChatOutcome {
        text: out.clone(),
        model: model.to_string(),
        provider: if cloud {
            "cloud".into()
        } else {
            "openai-compatible".into()
        },
        local: !cloud,
        tokens: Some(text::approx_tokens(&out)),
        cancelled,
    })
}

/// Non-streaming completion used by research summaries and document summaries.
pub async fn complete(
    state: &AppState,
    messages: &[ChatMessage],
    max_tokens: i64,
) -> AppResult<ChatOutcome> {
    let target = pick_target(state).await;
    let settings = state.settings();
    let req = ChatRequest {
        model: target.model(),
        temperature: (settings.temperature * 0.6).clamp(0.0, 1.0),
        max_tokens,
    };
    let cancel = AtomicBool::new(false);
    let mut sink = |_: &str| {};
    let mut sink_reasoning = |_: &str| {};
    stream_chat(
        &target,
        messages,
        &req,
        &cancel,
        &mut sink,
        &mut sink_reasoning,
    )
    .await
}

pub async fn embed(state: &AppState, texts: &[String]) -> AppResult<Option<Vec<Vec<f32>>>> {
    let settings = state.settings();
    if texts.is_empty() || settings.embed_model.trim().is_empty() {
        return Ok(None);
    }
    let model = settings.embed_model.clone();
    let http = crate::state::build_http()?;

    // Prefer Ollama when it is running; otherwise use the OpenAI-compatible server.
    let ollama_ok = http
        .get(format!("{}/api/tags", settings.ollama_url))
        .timeout(Duration::from_millis(800))
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false);

    let value = if ollama_ok {
        let response = http
            .post(format!("{}/api/embed", settings.ollama_url))
            .json(&json!({ "model": model, "input": texts }))
            .timeout(Duration::from_secs(120))
            .send()
            .await?;
        if !response.status().is_success() {
            return Ok(None);
        }
        response.json::<Value>().await?
    } else {
        let mut request = http
            .post(format!("{}/embeddings", settings.openai_base_url))
            .json(&json!({ "model": model, "input": texts }))
            .timeout(Duration::from_secs(120));
        if !is_local_url(&settings.openai_base_url) {
            if let Some(key) = crate::secrets::get_cloud_key() {
                request = request.bearer_auth(key);
            }
        }
        let response = match request.send().await {
            Ok(r) if r.status().is_success() => r,
            _ => return Ok(None),
        };
        response.json::<Value>().await?
    };

    let mut out: Vec<Vec<f32>> = Vec::new();
    if let Some(list) = value.get("embeddings").and_then(|e| e.as_array()) {
        for item in list {
            if let Some(arr) = item.as_array() {
                out.push(
                    arr.iter()
                        .filter_map(|v| v.as_f64())
                        .map(|v| v as f32)
                        .collect(),
                );
            }
        }
    } else if let Some(list) = value.get("data").and_then(|e| e.as_array()) {
        for item in list {
            if let Some(arr) = item.get("embedding").and_then(|e| e.as_array()) {
                out.push(
                    arr.iter()
                        .filter_map(|v| v.as_f64())
                        .map(|v| v as f32)
                        .collect(),
                );
            }
        }
    }
    if out.len() == texts.len() && out.iter().all(|v| !v.is_empty()) {
        Ok(Some(out))
    } else {
        Ok(None)
    }
}

/// The no-model assistant. It is deliberately explicit about what it is doing:
/// quoting the user's own material, or explaining how to connect a model.
fn builtin_reply(messages: &[ChatMessage], reason: &str) -> String {
    let question = messages
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.clone())
        .unwrap_or_default();

    let reference = messages
        .iter()
        .filter(|m| m.role == "system" && m.content.contains("REFERENCE MATERIAL"))
        .map(|m| m.content.clone())
        .collect::<Vec<_>>()
        .join("\n\n");

    if !reference.is_empty() {
        let mut passages: Vec<String> = reference
            .lines()
            .filter(|l| l.starts_with('['))
            .map(|l| l.trim_start_matches('[').to_string())
            .collect();
        if passages.is_empty() {
            passages = text::chunk_document(&reference, 700, 0)
                .into_iter()
                .take(3)
                .map(|c| c.text)
                .collect();
        }
        let summary = text::extractive_summary(&passages.join("\n"), 4);
        return format!(
            "**No model is connected — this is an extractive answer.**\n\n\
             I searched your knowledge base and quoted the most relevant passages below. \
             Nothing here was generated; it is taken verbatim from your files.\n\n\
             {summary}\n\n\
             ---\n\
             _Why this reply looks different: {reason} Connect a model in **Settings → Models** \
             (Ollama, LM Studio, llama.cpp or an OpenAI-compatible server) to get written answers instead of quotations._"
        );
    }

    let shown = if question.chars().count() > 160 {
        format!("{}…", question.chars().take(160).collect::<String>())
    } else {
        question.clone()
    };

    format!(
        "**No AI model is connected, so I can’t write an answer to “{shown}”.**\n\n\
         I won’t pretend otherwise. Here is what is true right now:\n\n\
         - **{reason}**\n\
         - Settings → Models can point NovaMind at Ollama (`ollama serve`), LM Studio, llama.cpp, vLLM or Jan.\n\
         - Until then, these still work: task list, knowledge-base search, approved file tools, \
           page fetching with citations, notes, backups and the audit log.\n\n\
         If you add a document to the knowledge base and ask again, I can quote the relevant \
         passages directly — no model required."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_parsing_extracts_delta_and_done() {
        let (text, reasoning, done) =
            parse_sse_data(r#"{"choices":[{"delta":{"content":"Hello"}}]}"#);
        assert_eq!(text.as_deref(), Some("Hello"));
        assert!(reasoning.is_none());
        assert!(!done);
        assert_eq!(parse_sse_data("[DONE]"), (None, None, true));
        assert_eq!(parse_sse_data("not json"), (None, None, false));
    }

    #[test]
    fn sse_parsing_separates_reasoning_from_content() {
        let (text, reasoning, done) = parse_sse_data(
            r#"{"choices":[{"delta":{"reasoning_content":"Let me think","content":""}}]}"#,
        );
        assert!(text.as_deref().unwrap_or_default().is_empty());
        assert_eq!(reasoning.as_deref(), Some("Let me think"));
        assert!(!done);
    }

    #[test]
    fn ollama_line_parsing_handles_done_and_errors() {
        let (text, done, _) = parse_ollama_line(r#"{"message":{"content":"Hi"},"done":false}"#);
        assert_eq!(text.as_deref(), Some("Hi"));
        assert!(!done);
        let (_, done, eval) = parse_ollama_line(r#"{"done":true,"eval_count":42}"#);
        assert!(done);
        assert_eq!(eval, Some(42));
        let (err, _, _) = parse_ollama_line(r#"{"error":"model not found"}"#);
        assert!(err.unwrap().contains("model not found"));
    }

    #[test]
    fn local_url_detection() {
        assert!(is_local_url("http://127.0.0.1:11434"));
        assert!(is_local_url("http://localhost:1234/v1"));
        assert!(!is_local_url("https://api.openai.com/v1"));
    }

    #[test]
    fn builtin_is_honest_without_a_model() {
        let messages = vec![ChatMessage::new("user", "What is the meaning of life?")];
        let reply = builtin_reply(&messages, "No local model server was found.");
        assert!(reply.contains("No AI model is connected"));
        assert!(reply.contains("No local model server was found."));
        assert!(!reply.contains("42"));
    }

    #[test]
    fn builtin_quotes_reference_material() {
        let messages = vec![
            ChatMessage::new(
                "system",
                "REFERENCE MATERIAL\n[notes.txt] Solar panels convert sunlight into electricity.",
            ),
            ChatMessage::new("user", "How do solar panels work?"),
        ];
        let reply = builtin_reply(&messages, "No model");
        assert!(reply.contains("extractive answer"));
        assert!(reply.to_lowercase().contains("solar panels"));
    }
}

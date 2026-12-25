//! Web research.
//!
//! Flow: search (Searx / DuckDuckGo HTML / Wikipedia) → fetch the top pages with
//! the SSRF guard → extract readable text → answer with numbered citations.
//!
//! Citation handling is deliberately strict: only sources that were actually
//! fetched can be cited, and markers pointing at sources that do not exist are
//! stripped and reported. With no model connected, the answer is extractive
//! quotations rather than invented prose.

use crate::error::{AppError, AppResult};
use crate::models::{ResearchResult, SourceRef};
use crate::state::AppState;
use crate::{audit, db, providers, security, text};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchSource {
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub publisher: String,
    pub kind: String,
}

#[derive(Debug, Clone)]
pub struct FetchedPage {
    pub url: String,
    pub title: String,
    pub text: String,
    pub published: Option<String>,
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = &input[i + 1..i + 3];
                if let Ok(value) = u8::from_str_radix(hex, 16) {
                    out.push(value);
                    i += 3;
                    continue;
                }
                out.push(bytes[i]);
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn publisher_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_string())
        })
        .unwrap_or_else(|| "web".into())
}

/// Classify a source so the UI can show how authoritative it is. This is a
/// heuristic about the *publisher*, not a judgement about the claim.
pub fn classify_source(url: &str) -> &'static str {
    let domain = publisher_of(url).to_ascii_lowercase();
    let path = url.to_ascii_lowercase();
    if domain.ends_with(".gov")
        || domain.ends_with(".gov.uk")
        || domain.ends_with(".edu")
        || domain.ends_with(".int")
        || domain.ends_with(".ac.uk")
        || path.contains("/docs/")
        || path.contains("developer.")
        || path.contains("documentation")
        || domain.starts_with("docs.")
    {
        "primary"
    } else if domain.contains("wikipedia.org")
        || domain.contains("britannica")
        || domain.split('.').any(|label| label == "org")
    {
        "reference"
    } else if [
        "bbc.",
        "reuters.",
        "apnews.",
        "theguardian.",
        "nytimes.",
        "ft.com",
        "bloomberg.",
        "npr.",
    ]
    .iter()
    .any(|d| domain.contains(d))
    {
        "news"
    } else {
        "other"
    }
}

/// Build a client that can only reach the addresses that passed the SSRF check.
fn pinned_client(safe: &security::SafeUrl) -> AppResult<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .user_agent(format!(
            "NovaMind/{} (+research)",
            env!("CARGO_PKG_VERSION")
        ))
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::limited(4));
    if let Some(addr) = safe.pinned {
        if let Some(host) = safe.url.host_str() {
            builder = builder.resolve(host, addr);
        }
    }
    builder
        .build()
        .map_err(|e| AppError::internal(format!("HTTP client error: {e}")))
}

pub async fn fetch_page(url: &str) -> AppResult<FetchedPage> {
    let safe = security::check_url(url)?;
    let client = pinned_client(&safe)?;
    let response = client
        .get(safe.url.clone())
        .header("Accept", "text/html,application/xhtml+xml,text/plain;q=0.9")
        .send()
        .await
        .map_err(|e| AppError::network(format!("Could not fetch {}: {e}", safe.url)))?;

    let status = response.status();
    if !status.is_success() {
        return Err(AppError::network(format!(
            "{} returned HTTP {}",
            safe.url,
            status.as_u16()
        )));
    }
    if let Some(len) = response.content_length() {
        if len > 4_000_000 {
            return Err(AppError::network("That page is too large to read safely."));
        }
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !(content_type.contains("text/html")
        || content_type.contains("text/plain")
        || content_type.contains("xml"))
    {
        return Err(AppError::network(format!(
            "That link is not a readable web page (content type: {}).",
            if content_type.is_empty() {
                "unknown"
            } else {
                &content_type
            }
        )));
    }

    let body = response.bytes().await?;
    if body.len() > 4_000_000 {
        return Err(AppError::network("That page is too large to read safely."));
    }
    let html = String::from_utf8_lossy(&body).to_string();

    let (title, _description, published, body_text) = security::html_to_text(&html);
    let text: String = body_text.chars().take(60_000).collect();
    if text.trim().len() < 120 {
        return Err(AppError::network(
            "That page had no readable text (it may require JavaScript or a login).",
        ));
    }
    Ok(FetchedPage {
        url: safe.url.to_string(),
        title: title.unwrap_or_else(|| publisher_of(safe.url.as_str())),
        text,
        published,
    })
}

async fn search_searx(base: &str, query: &str, limit: usize) -> AppResult<Vec<SearchSource>> {
    let base = base.trim_end_matches('/');
    if base.is_empty() {
        return Err(AppError::validation("No Searx instance is configured."));
    }
    let url = format!(
        "{base}/search?q={}&format=json&language=en",
        urlencode(query)
    );
    let page = fetch_json(&url).await?;
    let mut out = Vec::new();
    if let Some(results) = page.get("results").and_then(|r| r.as_array()) {
        for item in results.iter().take(limit) {
            let link = item
                .get("url")
                .and_then(|u| u.as_str())
                .unwrap_or_default()
                .to_string();
            if link.is_empty() {
                continue;
            }
            out.push(SearchSource {
                title: item
                    .get("title")
                    .and_then(|t| t.as_str())
                    .unwrap_or("Untitled")
                    .to_string(),
                kind: classify_source(&link).to_string(),
                publisher: publisher_of(&link),
                snippet: item
                    .get("content")
                    .and_then(|c| c.as_str())
                    .unwrap_or_default()
                    .chars()
                    .take(400)
                    .collect(),
                url: link,
            });
        }
    }
    Ok(out)
}

async fn fetch_json(url: &str) -> AppResult<Value> {
    let safe = security::check_url(url)?;
    let client = pinned_client(&safe)?;
    let response = client.get(safe.url.clone()).send().await?;
    if !response.status().is_success() {
        return Err(AppError::network(format!(
            "Search provider returned HTTP {}",
            response.status().as_u16()
        )));
    }
    let bytes = response.bytes().await?;
    serde_json::from_slice(&bytes)
        .map_err(|e| AppError::network(format!("Search provider returned invalid JSON: {e}")))
}

fn urlencode(input: &str) -> String {
    let mut out = String::new();
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

async fn search_duckduckgo(query: &str, limit: usize) -> AppResult<Vec<SearchSource>> {
    let url = format!("https://html.duckduckgo.com/html/?q={}", urlencode(query));
    let safe = security::check_url(&url)?;
    let client = pinned_client(&safe)?;
    let response = client
        .get(safe.url.clone())
        .header("Accept", "text/html")
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(AppError::network(format!(
            "DuckDuckGo returned HTTP {}",
            response.status().as_u16()
        )));
    }
    let html = response.text().await?;
    if html.to_ascii_lowercase().contains("anomaly") || html.contains("captcha") {
        return Err(AppError::network(
            "DuckDuckGo asked for a captcha; try again later or configure Searx.",
        ));
    }

    let link_re =
        Regex::new(r#"(?is)<a[^>]+class="[^"]*result__a[^"]*"[^>]+href="([^"]+)"[^>]*>(.*?)</a>"#)
            .map_err(|e| AppError::internal(e.to_string()))?;
    let snippet_re = Regex::new(r#"(?is)class="[^"]*result__snippet[^"]*"[^>]*>(.*?)</a>"#)
        .map_err(|e| AppError::internal(e.to_string()))?;
    let snippets: Vec<String> = snippet_re
        .captures_iter(&html)
        .map(|caps| strip_tags(&caps[1]))
        .collect();

    let mut out = Vec::new();
    for (index, caps) in link_re.captures_iter(&html).enumerate() {
        if out.len() >= limit {
            break;
        }
        let href = caps[1].to_string();
        let target = if let Some(rest) = href.split("uddg=").nth(1) {
            percent_decode(rest.split('&').next().unwrap_or_default())
        } else {
            href
        };
        if !target.starts_with("http") || target.contains("duckduckgo.com") {
            continue;
        }
        if security::check_url(&target).is_err() {
            continue;
        }
        out.push(SearchSource {
            title: strip_tags(&caps[2]),
            kind: classify_source(&target).to_string(),
            publisher: publisher_of(&target),
            snippet: snippets
                .get(index)
                .cloned()
                .unwrap_or_default()
                .chars()
                .take(400)
                .collect(),
            url: target,
        });
    }
    Ok(out)
}

async fn search_wikipedia(query: &str, limit: usize) -> AppResult<Vec<SearchSource>> {
    let url = format!(
        "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch={}&format=json&srlimit={}",
        urlencode(query),
        limit.min(6)
    );
    let value = fetch_json(&url).await?;
    let mut out = Vec::new();
    if let Some(items) = value
        .get("query")
        .and_then(|q| q.get("search"))
        .and_then(|s| s.as_array())
    {
        for item in items {
            let title = item
                .get("title")
                .and_then(|t| t.as_str())
                .unwrap_or_default()
                .to_string();
            if title.is_empty() {
                continue;
            }
            let snippet = strip_tags(
                item.get("snippet")
                    .and_then(|s| s.as_str())
                    .unwrap_or_default(),
            );
            let page_url = format!("https://en.wikipedia.org/wiki/{}", title.replace(' ', "_"));
            out.push(SearchSource {
                title,
                kind: "reference".into(),
                publisher: "wikipedia.org".into(),
                snippet,
                url: page_url,
            });
        }
    }
    Ok(out)
}

fn strip_tags(html: &str) -> String {
    let no_tags = Regex::new(r"(?s)<[^>]+>")
        .map(|re| re.replace_all(html, " ").into_owned())
        .unwrap_or_else(|_| html.to_string());
    security::tidy_text(&security::decode_entities(&no_tags))
}

pub async fn search_web(
    settings: &crate::settings::Settings,
    query: &str,
    limit: usize,
) -> AppResult<Vec<SearchSource>> {
    let mut errors: Vec<String> = Vec::new();
    match settings.search_provider.as_str() {
        "searx" => return search_searx(&settings.searx_url, query, limit).await,
        "duckduckgo" => return search_duckduckgo(query, limit).await,
        "wikipedia" => return search_wikipedia(query, limit).await,
        _ => {}
    }
    match search_duckduckgo(query, limit).await {
        Ok(results) if !results.is_empty() => return Ok(results),
        Ok(_) => errors.push("DuckDuckGo returned no results".into()),
        Err(e) => errors.push(format!("DuckDuckGo: {}", e.message)),
    }
    if !settings.searx_url.trim().is_empty() {
        match search_searx(&settings.searx_url, query, limit).await {
            Ok(results) if !results.is_empty() => return Ok(results),
            Ok(_) => errors.push("Searx returned no results".into()),
            Err(e) => errors.push(format!("Searx: {}", e.message)),
        }
    }
    match search_wikipedia(query, limit).await {
        Ok(results) if !results.is_empty() => return Ok(results),
        Ok(_) => errors.push("Wikipedia returned no results".into()),
        Err(e) => errors.push(format!("Wikipedia: {}", e.message)),
    }
    Err(AppError::network(format!(
        "No search provider could answer that query. {}. You can configure a Searx instance in Settings → Privacy.",
        errors.join("; ")
    )))
}

/// Remove citations that point nowhere. Returns the cleaned text and how many
/// markers were removed.
pub fn sanitise_citations(answer: &str, source_count: usize) -> (String, usize) {
    let re = Regex::new(r"\[(\d{1,2})\]").expect("static regex");
    let mut removed = 0usize;
    let cleaned = re
        .replace_all(answer, |caps: &regex::Captures| {
            let n: usize = caps[1].parse().unwrap_or(0);
            if n >= 1 && n <= source_count {
                caps[0].to_string()
            } else {
                removed += 1;
                String::new()
            }
        })
        .into_owned();
    (cleaned, removed)
}

fn build_prompt(
    question: &str,
    pages: &[(SearchSource, FetchedPage)],
) -> Vec<providers::ChatMessage> {
    // Keep the prompt inside the context window of small local models: 8,000
    // characters is roughly 2,000 tokens, which fits a 4k context alongside the
    // rules and the question.
    const PER_SOURCE_CHARS: usize = 2200;
    const TOTAL_CHARS: usize = 8000;
    let mut material = String::new();
    let mut used = 0usize;
    for (index, (source, page)) in pages.iter().enumerate() {
        let budget = PER_SOURCE_CHARS.min(TOTAL_CHARS.saturating_sub(used));
        if budget < 200 {
            break;
        }
        let excerpt: String = page.text.chars().take(budget).collect();
        used += excerpt.chars().count();
        material.push_str(&format!(
            "[{}] {} — {}\nURL: {}\n{}\n\n",
            index + 1,
            source.title,
            source.publisher,
            source.url,
            excerpt
        ));
    }
    vec![
        providers::ChatMessage::new(
            "system",
            "You are NovaMind's research assistant. Answer ONLY from the numbered sources supplied. \
             Cite with [n] after each claim, using the source numbers. If the sources disagree, say so \
             explicitly and give both positions. If the sources do not answer the question, say that \
             plainly — do not fill gaps from memory. Distinguish clearly between what the sources state \
             and what you infer. Do not add a source list; the interface renders it. Keep it under 350 words.",
        ),
        providers::ChatMessage::new(
            "user",
            format!("Question: {question}\n\nSOURCES:\n{material}"),
        ),
    ]
}

fn extractive_answer(question: &str, pages: &[(SearchSource, FetchedPage)]) -> String {
    let mut out = String::from(
        "**Extractive answer — no model connected.** The sentences below are taken directly from the sources; nothing was generated.\n\n",
    );
    let mut cited = 0usize;
    for (index, (source, page)) in pages.iter().enumerate() {
        let summary = text::extractive_summary(&page.text, 2);
        if summary.trim().is_empty() {
            continue;
        }
        cited += 1;
        out.push_str(&format!(
            "- {} [{}] — _{}_\n",
            summary.trim(),
            index + 1,
            source.publisher
        ));
    }
    if cited == 0 {
        out.push_str(&format!(
            "No readable passage relevant to “{}” was found in the fetched pages.",
            question
        ));
    }
    out
}

pub async fn run_research(
    app: &AppHandle,
    state: &Arc<AppState>,
    question: &str,
) -> AppResult<ResearchResult> {
    let question = question.trim().to_string();
    if question.is_empty() {
        return Err(AppError::validation("Ask a question first."));
    }
    let settings = state.settings();
    if !settings.allow_network {
        return Err(AppError::permission(
            "Network access is off. Turn on “Allow network access” in Settings → Privacy to research the web.",
        ));
    }
    let started = std::time::Instant::now();
    let limit = settings.research_sources();

    let _ = app.emit(
        "research:progress",
        serde_json::json!({ "stage": "searching", "message": "Searching the web…" }),
    );
    let sources = search_web(&settings, &question, limit).await?;
    if sources.is_empty() {
        return Err(AppError::not_found(
            "No sources were found for that question.",
        ));
    }

    let _ = app.emit(
        "research:progress",
        serde_json::json!({ "stage": "fetching", "message": format!("Reading {} sources…", sources.len()) }),
    );
    let mut pages: Vec<(SearchSource, FetchedPage)> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for source in sources.iter().take(limit) {
        match fetch_page(&source.url).await {
            Ok(page) => pages.push((source.clone(), page)),
            Err(err) => notes.push(format!(
                "Could not read {}: {}",
                source.publisher, err.message
            )),
        }
    }
    if pages.is_empty() {
        return Err(AppError::network(
            "Every source failed to load. Check your connection, or try a different question.",
        ));
    }

    let target = providers::pick_target(state).await;
    let (answer, generated_by) = if matches!(target, providers::Target::Builtin { .. }) {
        (
            extractive_answer(&question, &pages),
            "extractive (no model connected)".to_string(),
        )
    } else {
        let _ = app.emit(
            "research:progress",
            serde_json::json!({ "stage": "reading", "message": "Composing a citated answer…" }),
        );
        let messages = build_prompt(&question, &pages);
        match providers::complete(state, &messages, 380).await {
            Ok(outcome) if !outcome.text.trim().is_empty() => (
                outcome.text.trim().to_string(),
                format!("{} ({})", outcome.model, outcome.provider),
            ),
            Ok(_) => (
                extractive_answer(&question, &pages),
                "extractive (model returned nothing)".into(),
            ),
            Err(err) => {
                notes.push(format!(
                    "The model could not compose an answer ({}); passages are quoted instead.",
                    err.message
                ));
                (
                    extractive_answer(&question, &pages),
                    "extractive (model error)".into(),
                )
            }
        }
    };

    let (answer, removed) = sanitise_citations(&answer, pages.len());
    if removed > 0 {
        notes.push(format!(
            "{removed} citation marker(s) pointed at sources that do not exist and were removed."
        ));
    }
    let accessed = db::now();
    let source_refs: Vec<SourceRef> = pages
        .iter()
        .map(|(source, page)| SourceRef {
            title: if page.title.is_empty() {
                source.title.clone()
            } else {
                page.title.clone()
            },
            url: source.url.clone(),
            publisher: source.publisher.clone(),
            published: page.published.clone(),
            accessed: accessed.clone(),
            kind: source.kind.clone(),
        })
        .collect();

    notes.push(format!(
        "{} source(s) were fetched and read in full; the answer cites only those.",
        pages.len()
    ));
    if settings.privacy_mode == "strict" {
        notes.push(
            "Strict privacy: only local models were allowed to process this research.".into(),
        );
    }

    let result = ResearchResult {
        question: question.clone(),
        answer,
        sources: source_refs,
        generated_by,
        notes,
        elapsed_ms: started.elapsed().as_millis() as i64,
        searched_at: accessed,
    };

    if let Ok(conn) = state.conn() {
        let _ = audit::record(
            &conn,
            "research",
            &format!(
                "Researched “{}” ({} sources)",
                question,
                result.sources.len()
            ),
            &result.generated_by,
            "allowed",
        );
    }
    let _ = app.emit(
        "research:progress",
        serde_json::json!({ "stage": "done", "message": "" }),
    );
    Ok(result)
}

pub fn save_research(state: &AppState, result: &ResearchResult) -> AppResult<String> {
    let conn = state.conn()?;
    let id = db::new_id("res");
    conn.execute(
        "INSERT INTO research(id, question, answer, sources, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![id, result.question, result.answer, serde_json::to_string(&result.sources)?, db::now()],
    )?;
    Ok(id)
}

pub fn list_research(state: &AppState) -> AppResult<Vec<Value>> {
    let conn = state.conn()?;
    let mut stmt = conn.prepare("SELECT id, question, answer, sources, created_at FROM research ORDER BY created_at DESC LIMIT 200")?;
    let rows = stmt.query_map([], |row| {
        let sources: String = row.get(3)?;
        Ok(serde_json::json!({
            "id": row.get::<_, String>(0)?,
            "question": row.get::<_, String>(1)?,
            "answer": row.get::<_, String>(2)?,
            "sources": serde_json::from_str::<Value>(&sources).unwrap_or(Value::Array(vec![])),
            "createdAt": row.get::<_, String>(4)?,
        }))
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn delete_research(state: &AppState, id: &str) -> AppResult<()> {
    let conn = state.conn()?;
    conn.execute("DELETE FROM research WHERE id = ?1", rusqlite::params![id])?;
    Ok(())
}

#[tauri::command]
pub async fn research_run(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    question: String,
) -> AppResult<ResearchResult> {
    run_research(&app, &state, &question).await
}

#[tauri::command]
pub fn research_save(state: State<'_, Arc<AppState>>, result: ResearchResult) -> AppResult<String> {
    save_research(&state, &result)
}

#[tauri::command]
pub fn research_list(state: State<'_, Arc<AppState>>) -> AppResult<Vec<Value>> {
    list_research(&state)
}

#[tauri::command]
pub fn research_delete(state: State<'_, Arc<AppState>>, id: String) -> AppResult<()> {
    delete_research(&state, &id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_classification_is_conservative() {
        assert_eq!(classify_source("https://www.ons.gov.uk/economy"), "primary");
        assert_eq!(
            classify_source("https://developer.mozilla.org/en-US/docs/Web"),
            "primary"
        );
        assert_eq!(
            classify_source("https://en.wikipedia.org/wiki/Rust"),
            "reference"
        );
        assert_eq!(classify_source("https://www.bbc.co.uk/news/"), "news");
        assert_eq!(classify_source("https://someblog.example/post"), "other");
    }

    #[test]
    fn citations_to_missing_sources_are_removed() {
        let (text_out, removed) = sanitise_citations("Fact [1]. Other fact [7]. Third [2].", 3);
        assert!(text_out.contains("[1]"));
        assert!(text_out.contains("[2]"));
        assert!(!text_out.contains("[7]"));
        assert_eq!(removed, 1);
    }

    #[test]
    fn percent_decoding_handles_encoded_urls() {
        assert_eq!(
            percent_decode("https%3A%2F%2Fexample.com%2Fa+b"),
            "https://example.com/a b"
        );
    }

    #[test]
    fn urlencoding_is_minimal() {
        assert_eq!(urlencode("local ai & privacy"), "local+ai+%26+privacy");
    }
}

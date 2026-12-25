# Architecture

## Shape of the application

NovaMind is a Tauri 2 desktop app:

```text
┌────────────────────────────────────────────────────────────┐
│ WebView (React + TypeScript + Vite)                        │
│  views · components · typed IPC client · local streaming   │
└───────────────────────────┬────────────────────────────────┘
                            │ Tauri commands (invoke) and events
┌───────────────────────────▼────────────────────────────────┐
│ Rust backend                                               │
│  chat · providers · research · knowledge · search          │
│  tools · automations · tasks · backup · security · audit   │
│                        │                                   │
│                   SQLite (rusqlite, bundled)               │
└───────────────────────────┬────────────────────────────────┘
                            │ HTTP (client only, loopback by default)
              ┌─────────────┴──────────────┐
              │ Ollama / LM Studio / …      │
              └────────────────────────────┘
```

* No local HTTP server is started. The frontend talks to Rust through Tauri's IPC; model
  servers are contacted as an HTTP client.
* Everything that touches the filesystem, the network, the database or the OS credential
  store lives in Rust. The web view only renders and calls commands.

## Why Tauri rather than Electron

The brief asked for something lightweight. Tauri uses the system WebView2 (Windows),
WebKitGTK (Linux) or WKWebView (macOS) instead of shipping Chromium, and the backend is a
single native binary. On this development machine the release executable is tens of
megabytes rather than hundreds, and idle memory is dominated by the WebView rather than a
Node runtime.

The trade-off: Tauri requires a Rust toolchain and platform webview libraries, and the UI is
limited to what those engines support (no Chromium-only APIs).

## State and data

`AppState` (Rust) owns:

- `AppPaths` — data directory, database, library, exports, trash, logs.
- a single `rusqlite::Connection` behind a mutex (single-window desktop app; predictable
  write ordering);
- cached settings (read often, written rarely);
- a shared `reqwest::Client` with connect/read timeouts;
- a registry of in-flight stream cancellations;
- a short-lived provider cache.

Migrations are forward-only and applied inside a transaction, tracked with
`PRAGMA user_version`. Opening a database created by a newer build fails with a clear
message instead of guessing.

## Streaming chat

1. `chat_send` validates the conversation, persists the user message, claims the
   conversation (one in-flight reply per conversation) and returns a request id.
2. A background task assembles the prompt: system rules, reference material (attachments,
   retrieved library passages), then the last *N* messages.
3. `providers::stream_chat` dispatches to Ollama (NDJSON) or an OpenAI-compatible server
   (SSE), emitting `chat:delta` per fragment and `chat:thinking` for reasoning streams.
4. The assistant message (or an explicit error message) is saved with metadata: model,
   provider, locality, elapsed time, approximate tokens, sources and whether the library was
   used.

Cancellation sets an atomic flag that the stream loop checks between fragments; the partial
answer is saved and marked as stopped.

## Retrieval

`search.rs` implements two signals over the `chunks` and `terms` tables:

* **BM25** (`k1 = 1.2`, `b = 0.75`) over an inverted index of stemmed, stop-worded tokens.
* **Cosine similarity** over embeddings stored as little-endian `f32` blobs, when an
  embedding model is configured.

Results are merged with reciprocal rank fusion. Without embeddings the app is keyword-only
and says so. Chunking keeps page numbers when the extractor provides form-feed separators
(PDF), so citations can say "p. 12".

## Research and citations

Search providers are replaceable: Searx (JSON), DuckDuckGo HTML (no key) and Wikipedia
(fallback). Fetched pages pass through `security::check_url` and are fetched with an
address-pinned client. Readable text is extracted with a conservative HTML-to-text pass.

The model receives numbered sources and is instructed to cite with `[n]`. Before display,
`sanitise_citations` removes markers that point at sources that do not exist and reports how
many were removed. With no model, the answer is an extractive summary of the fetched text.

## Tools and approvals

`tools.rs` is the only place that changes the machine. Each tool declares a risk:

| Risk | Behaviour |
| --- | --- |
| `safe` | read-only; runs immediately |
| `approval` | writes/moves/trashes/archives/runs a script; creates a pending approval and returns |
| `network` | leaves the device; needs network permission, and approval when triggered by an automation |

The approval record stores the exact tool and arguments, a human-readable preview and an
expiry. `approvals_approve` is the only function that executes risky work. The UI cannot
bypass this: calling the tool directly just creates another approval request.

## Automations

A run is a row with a JSON log. Steps execute sequentially using the same preparation and
approval code as the UI. When a step needs approval the run is marked
`awaiting_approval`, its `resume_at` index is stored, and the scheduler moves on. Approving
executes that step and resumes the run from the next index. A failing step stops the run and
records why. The scheduler ticks every 20 seconds, respects the concurrency setting, and
advances `next_run_at` even if a run fails so a broken automation cannot spin.

## Frontend

* React 19 with a small, typed IPC layer (`src/lib/api.ts`).
* No UI framework, no CSS-in-JS, no icon package: a design-token stylesheet, inline SVG icons
  and ~50 KB of CSS.
* Markdown is parsed into React elements (`src/lib/markdown.tsx`) — never
  `dangerouslySetInnerHTML`.
* Streaming state lives in `AppProvider`, so leaving the Chat view does not cancel a reply;
  the sidebar shows that it is still generating.
* Every visible control either works or is explicitly marked unavailable (for example the
  plugin section states that plugins are not implemented yet).

## Testing strategy

| Layer | What is covered |
| --- | --- |
| Rust unit tests (51) | path guard, URL guard, HTML extraction, redaction, chunking, BM25, hybrid search, encryption round-trip, citation sanitising, task rules, automation validation, provider parsing |
| Frontend unit tests | Markdown parsing and safe rendering, formatting helpers |
| Runtime self-test | migrations, settings, conversation persistence, indexing/search, backup format, tool catalogue, citation safety |
| Manual | UI flows verified in the built app and captured in `docs/screenshots` |

There is no automated browser E2E suite yet; see `docs/limitations.md`.

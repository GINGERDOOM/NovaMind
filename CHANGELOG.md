# Changelog

All notable changes to NovaMind are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow semantic
versioning.

## [0.1.0] — 2026-12-24

First working release.

### Added

- Tauri 2 desktop shell with a frameless window, custom title bar and eight sections:
  Home, Chat, Research, Tasks, Automations, Knowledge, Tools, Settings.
- Streaming chat with Ollama and OpenAI-compatible local servers; live display of reasoning
  streams; cancellation; Markdown and code rendering; attachments; export to Markdown.
- Offline assistant that answers with verbatim extracts when no model is connected.
- Local knowledge base: PDF, DOCX, TXT, Markdown, CSV, JSON, HTML and RTF import; page-aware
  chunking; BM25 index; optional embeddings with hybrid ranking; summaries; export; delete.
- Research with DuckDuckGo/Searx/Wikipedia search, SSRF-guarded fetching, readable-text
  extraction, validated citations and a saved research library.
- Tasks with priorities, due dates, notes and checklists; due reminders.
- Automations with manual/startup/interval/daily triggers, previews, run history, resumable
  approvals and per-step logging.
- Tool catalogue with a server-side approval gate; recoverable trash; zip archives;
  registered scripts with an interpreter allowlist and a 90-second timeout.
- Settings for models, privacy modes, network access, folder permissions, appearance,
  storage, encrypted backups, restore and data deletion.
- Audit log with secret redaction.
- SQLite storage with forward-only migrations, WAL mode and foreign keys.
- 51 backend unit tests, 16 frontend unit tests and a headless `--selftest` mode.
- Documentation: architecture, privacy, data flow, limitations, security policy, roadmap,
  third-party notices and screenshots of the real interface.

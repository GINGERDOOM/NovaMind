# Changelog

All notable changes to NovaMind are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow semantic
versioning.

## [1.0.0] — 2026-12-29

First stable release. Everything promised in the 0.2–0.5 roadmap is implemented; what
remains is listed as future work in [ROADMAP.md](ROADMAP.md).

### Added

- **Conversation projects.** Group chats into named projects from the sidebar; create, rename,
  delete (chats are kept and unassigned) and filter the conversation list by project.
- **Incremental knowledge re-indexing.** Imported documents remember their source path,
  size and mtime. *Re-index* re-reads changed files, reports added/updated/removed counts
  and never duplicates chunks.
- **Embedding refresh.** Per-document and library-wide embedding refresh from
  Settings → Storage and the Knowledge toolbar, with a “stale” badge when a document was
  imported before embeddings were configured.
- **CSV/TSV table-aware extraction.** Delimited files become Markdown tables (with a
  configurable row cap) instead of one run-on paragraph.
- **Scheduled backups with retention.** Daily/weekly/interval scheduling runs while the app
  is open or in the tray, records every backup in a history table, prunes old files to a
  retention count, and stores the backup passphrase in the OS credential store so scheduled
  runs do not prompt.
- **Automation depth.** Conditions on previous step output (`contains`, `not contains`,
  `equals`, `empty`, `not empty`), per-step retry policy with delay, cancellation of a
  running automation from the UI, and import/export of automation definitions as a bundle
  or a single file.
- **Out-of-process plugins.** Manifest-validated plugins run as a separate process with a
  one-request/one-response JSON protocol over stdio, an interpreter allowlist
  (python/node/powershell), a timeout, captured output, declared permissions and the same
  approval gate as built-in tools. Optional Ed25519 signatures over the exact bytes of
  `plugin.json`; trusted keys are managed in Settings → Extensions. A reviewed example
  plugin ships in `examples/plugins/word-count`.
- **OCR for scanned documents (optional).** Detects Tesseract and Poppler `pdftoppm`; when
  enabled, images and image-only PDFs are OCR’d on this machine with the languages you
  choose. Nothing is bundled or uploaded.
- **System notifications.** Reminders, finished automations and backup results can raise a
  native notification (opt-in, permission requested once).
- **Tray mode.** Close-to-tray keeps scheduled automations and backups running with the
  window hidden; the tray menu restores or quits.
- **Speech output.** A speaker button on assistant messages reads replies with the OS voice
  (Web Speech API). Opt-in in Settings → Appearance. There is no speech input yet.
- **Accessibility pass.** Focus-visible outlines, ARIA labels on icon buttons, `aria-live`
  regions for streaming replies and run status, dialog roles and Escape handling, keyboard
  navigation for every view, and a reduced-motion setting that is honoured everywhere.

### Changed

- Database schema v2: document `source_path` / `source_mtime` / `source_size`, `projects`
  (now used), `plugins`, `backups`, and indexes for project and document lookup.
  Migration is automatic and forward-only.
- Retrieval: multilingual stop-word lists and ASCII-only stemming so non-English libraries
  are not mangled; research prompt context is capped so long pages cannot crowd out the
  question.
- CI pins Rust 1.99.1 and runs `clippy --all-targets -D warnings`.
- Settings gained `backupAuto`, `backupEveryDays`, `backupKeep`, `pluginsEnabled`,
  `pluginTrustedKeys`, `ocrEnabled`, `ocrLanguages`, `notificationsEnabled`, `keepInTray`
  and `speakReplies`, all normalised on read.

### Fixed

- Deadlocks when installing or toggling a plugin and when creating or updating an
  automation (a mutex was held across a second lock).
- Invented citations in composed research answers are now stripped before display.
- Research prompt budget overflow with several long sources.
- CSV imports collapsing into a single unreadable paragraph.
- The Extensions tab no longer pretends plugins are unimplemented.

### Security

- Plugin runs are audited (name, tool, outcome) and approval-gated by default; declared
  `path` arguments are confined to approved folders. Plugins are not an OS sandbox — see
  [SECURITY.md](SECURITY.md).
- Backup passphrases live in the OS credential store, never in the database.
- OCR shells out to fixed binaries with argument arrays (no shell), sanitised language tags
  and a timeout.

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

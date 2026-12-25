# Roadmap

Priorities are ordered. Anything not listed is not planned, and nothing here promises a date.

## 0.2 — retrieval and reliability

- [ ] Incremental re-indexing when a library document changes on disk
- [ ] Per-document embedding refresh in Settings → Storage
- [ ] Conversation projects/folders (the schema exists; the UI does not use it)
- [ ] Scheduled backups with retention
- [ ] CSV/TSV table-aware extraction
- [ ] Better multilingual stop words and stemming

## 0.3 — automation depth

- [ ] Conditional steps (`if` on previous output)
- [ ] Retry policy per step
- [ ] Run cancellation from the UI
- [ ] Optional tray process so scheduled jobs can run with the window closed
- [ ] Import/export automation definitions

## 0.4 — plugins

- [ ] Out-of-process plugin runtime with a manifest
- [ ] Per-plugin permissions (network, files, clipboard) approved by the user
- [ ] Signed plugin bundles and a review checklist
- [ ] A safe, documented API version

## 0.5 — reach

- [ ] Verified macOS and Linux builds with signed artifacts
- [ ] OCR for scanned PDFs via an optional local engine
- [ ] Speech input/output using local models
- [ ] System notifications for reminders
- [ ] Accessibility audit with screen-reader testing

## Always

- Keep the default configuration offline.
- Keep approvals mandatory for anything destructive.
- Keep the app usable with no model installed.
- No telemetry, ever.

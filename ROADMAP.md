# Roadmap

Priorities are ordered. Anything not listed is not planned, and nothing here promises a date.

**Status: the 0.2–0.5 list is complete and shipped in 1.0.0.** The completed items are kept
below so the history is visible; the “Next” section is genuinely future work.

## Shipped in 1.0.0

### 0.2 — retrieval and reliability

- [x] Incremental re-indexing when a library document changes on disk
- [x] Per-document embedding refresh in Settings → Storage
- [x] Conversation projects/folders
- [x] Scheduled backups with retention
- [x] CSV/TSV table-aware extraction
- [x] Better multilingual stop words and stemming

### 0.3 — automation depth

- [x] Conditional steps (`if` on previous output)
- [x] Retry policy per step
- [x] Run cancellation from the UI
- [x] Optional tray process so scheduled jobs can run with the window closed
- [x] Import/export automation definitions

### 0.4 — plugins

- [x] Out-of-process plugin runtime with a manifest
- [x] Per-plugin permissions (network, files, clipboard) approved by the user
- [x] Signed plugin bundles and a review checklist
- [x] A safe, documented API version (`apiVersion: 1`)

### 0.5 — reach

- [x] OCR for scanned PDFs via an optional local engine
- [x] Speech output using the OS voice (local, no service)
- [x] System notifications for reminders and automation results
- [x] Accessibility pass: keyboard navigation, ARIA, focus rings, reduced motion
- [ ] Verified macOS builds with signed artifacts — the workflow is ready but this account
      cannot run GitHub-hosted macOS jobs; build from source on a Mac or add a Mac runner

## Next

- **Speech input** — local transcription (whisper.cpp or an OS dictation API), push-to-talk
  in the composer, with a clear “no audio leaves this device” guarantee.
- **macOS signing and notarisation** — Developer ID, hardened runtime, `notarize` in CI, and
  a published universal `.dmg` as soon as a runner is available.
- **Plugin API v2** — streamed output, binary payloads, a declarative settings schema, and a
  browsable catalogue with signature metadata.
- **Conversation search** across projects, with jump-to-message.
- **Import formats** — XLSX, PPTX and EPUB via optional local converters.
- **Model tool calling** — the model may propose a tool call, but it still passes the same
  approval gate; no autonomous execution.
- **Incremental embedding cache** so a library-wide refresh only re-encodes changed chunks.

## Always

- Keep the default configuration offline.
- Keep approvals mandatory for anything destructive.
- Keep the app usable with no model installed.
- No telemetry, ever.

# Known limitations

NovaMind 1.0 is a working release, not a finished product. Everything the 0.2–0.5 roadmap
promised is implemented; this page lists what the app still does not do, with workarounds
where they exist. Nothing here is hidden in the UI: the app tells you when a feature is
unavailable and why.

## Models and answers

- **No bundled model.** You need Ollama, LM Studio, llama.cpp, vLLM, Jan or a compatible
  server. Without one, chat uses the offline assistant: extractive passages and guidance, no
  generated prose.
- **Small models are small.** A 0.6B model is fast but limited; treat its answers as drafts.
- **Reasoning models** (Qwen3, DeepSeek-R1) stream a "thinking" section; NovaMind shows it
  live but stores only the final answer.
- **No tool calling by the model.** NovaMind does not let a model invoke tools on its own.
  Tools are chosen by you (or by an automation you wrote) and always pass the approval gate.
- **Token counts are approximate** (characters ÷ 4). They are for display only.

## Knowledge base

- Supported: PDF, DOCX, TXT, Markdown, CSV/TSV, JSON, HTML, RTF and similar text formats.
  Images and scanned PDFs need OCR enabled (see below). Not supported: XLSX, PPTX, EPUB,
  audio, video.
- PDF page numbers are approximate when the extractor does not emit page separators.
- Embeddings require an embedding model; without it, search is keyword-only (BM25).
- CSV/TSV become Markdown tables with a row cap; very large files are truncated rather than
  split across documents.
- **Re-index** compares the stored source path, size and modification time. If the original
  file was moved or deleted, the document is reported as missing and keeps its last good
  text — it is not silently removed from the library.
- Embedding refresh re-encodes the chosen scope in one pass. There is no partial cache, so a
  library-wide refresh on a slow local model takes a while.

## OCR

- **No bundled engine.** Detection looks for Tesseract in `PATH` and, for PDFs, Poppler's
  `pdftoppm`. Nothing is downloaded for you.
- OCR only runs when **Settings → Extensions → OCR** is on. With it off, image-only PDFs fail
  with an explanation instead of an empty document.
- Recognition quality depends entirely on the engine, the language pack and the scan. The
  language field is a Tesseract language list such as `eng+deu`.
- OCR is per import: turning OCR on later does not retroactively convert documents already
  imported without it — re-import them.

## Speech

- **Output only.** Assistant replies can be read aloud with the operating system's voice
  (Web Speech API). The button appears only when the option is enabled.
- The voice list, quality and availability come from the OS. There is no bundled neural voice
  and no cloud voice.
- **No speech input.** Microphone capture and local transcription are future work, not a
  hidden feature.

## Automations

- Run while NovaMind is running — the window or the tray. Quitting the app stops scheduled
  work; there is no OS service or login item.
- Conditions compare against the **previous step's text output** only (`contains`,
  `not contains`, `equals`, `empty`, `not empty`). There is no expression language.
- At most 12 steps per automation and 4 concurrent runs.
- Cancellation stops the scheduler between steps and terminates a running script; a step that
  has already handed work to an external tool cannot be un-done.
- Imported definitions are validated, but they can reference tools or scripts that do not
  exist on this machine; the import report says which.

## Plugins

- Plugins are **out of process but not sandboxed**. They run with your user's rights. The
  manifest, the interpreter allowlist, the approval gate and the audit log are the controls;
  declared permissions are shown to you, not enforced by the OS.
- Interpreters are limited to `python`, `node` and `powershell`, resolved from `PATH`.
- The protocol is one JSON request in, one JSON response out, with a timeout (30 s by
  default). There is no streaming, no binary payload and no UI extension surface.
- Signatures are optional. An unsigned plugin installs as **UNVERIFIED**; a signature proves
  the manifest was signed by a key you trust, not that the code is safe.
- **Path arguments are confined** to approved folders; plugins can still read anything your
  user can read if they ignore the arguments they were given.

## Tray, notifications and background work

- Close-to-tray hides the window instead of quitting. Scheduled automations and backups keep
  running while the app sits in the tray; the tray menu restores or quits.
- Notifications are opt-in. Permission is requested from the OS on first use; if it is
  denied, reminders stay in-app.
- There is no auto-start at login.

## Backups

- Scheduled backups run on an interval in days while the app is running. Missed days are run
  at the next launch, not by a system timer.
- Retention keeps the newest *N* scheduled archives; manual backups are never pruned.
- A scheduled backup needs a stored passphrase to be encrypted. If none is stored, it is
  written unencrypted and the history row says so.
- Restoring replaces the whole database. There is no merge and no per-table restore.

## Security

- Scripts and plugins execute with your permissions. Approval and auditing are the controls;
  there is no OS-level sandbox.
- The database is not encrypted at rest. Use full-disk encryption if that matters.
- Prompt injection from documents or web pages cannot be fully prevented. Tools never run
  from model output, which limits the blast radius.
- The Windows build produced by CI is unsigned; SmartScreen will warn.

## Interface

- English only.
- No automated end-to-end UI tests; the UI is verified manually and with unit tests of its
  logic. The Rust self-test covers the backend.
- Accessibility was improved deliberately — focus rings, ARIA labels, live regions, dialog
  roles, keyboard navigation and reduced motion — but it has **not** been audited with a
  screen reader by a specialist. Treat it as a good-faith pass, not a certification.

## Platform

- Verified on Windows 11 (x86_64) with WebView2. Linux packages are built by CI. macOS is
  configured in Tauri and has a dispatch workflow, but **no macOS package was produced for
  this release**: this account's GitHub-hosted macOS jobs cancel while queued, and no Mac was
  available to build on. Build the `.dmg` locally with the documented command.
- The Windows executable here was built with the GNU toolchain (`--no-bundle`); CI builds
  installers with MSVC.

## Deployment and operations

- No auto-update and therefore no signed-update verification yet. Build and distribute new
  versions yourself; verify what you downloaded against the release you built.
- No crash reporting; errors are written to the UI and, where relevant, the audit log.

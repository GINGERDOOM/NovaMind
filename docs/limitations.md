# Known limitations

NovaMind 0.1 is a working release, not a finished product. This page lists what it does not
do, with workarounds where they exist.

## Models and answers

- **No bundled model.** You need Ollama, LM Studio, llama.cpp, vLLM, Jan or a compatible
  server. Without one, chat uses the offline assistant: extractive passages and guidance, no
  generated prose.
- **Small models are small.** A 0.6B model is fast but limited; treat its answers as drafts.
- **Reasoning models** (Qwen3, DeepSeek-R1) stream a "thinking" section; NovaMind shows it
  live but stores only the final answer.
- **No tool calling by the model.** NovaMind does not let a model invoke tools on its own.
  Tools are chosen by you (or by an automation you wrote) and always pass the approval gate.
- **No multilingual tuning.** Retrieval is English-centric (stop words and stemming).
- **No OCR.** Scanned PDFs have no text layer and fail with an explanatory error.
- **Token counts are approximate** (characters ÷ 4). They are for display only.

## Knowledge base

- Supported: PDF, DOCX, TXT, Markdown, CSV/TSV, JSON, HTML, RTF and similar text formats.
  Not supported: XLSX, PPTX, EPUB, images, audio, video.
- PDF page numbers are approximate when the extractor does not emit page separators.
- Embeddings require an embedding model; without it, search is keyword-only (BM25).
- Tables are extracted as text, not as tables.

## Automations

- Runs only while NovaMind is open. There is no background service or tray process.
- No conditional branching; steps run in order and stop on failure.
- At most 12 steps per automation and 4 concurrent runs.
- Scripts are limited to Python, Node.js and PowerShell, resolved from `PATH`.

## Cancellation

- A chat reply can be stopped from the composer; the partial answer is kept.
- **Research cannot be cancelled once it starts**; it finishes or fails.
- **Automation runs cannot be cancelled from the UI** yet. They are short, stop at the first
  failure, and pause for approval before anything destructive. A global stop control is on
  the roadmap.

## Security

- Scripts execute with your permissions. Approval and auditing are the controls; there is no
  OS-level sandbox.
- The database is not encrypted at rest. Use full-disk encryption if that matters.
- Prompt injection from documents or web pages cannot be fully prevented. Tools never run
  from model output, which limits the blast radius.
- The GNU-toolchain Windows build is unsigned. SmartScreen will warn.

## Interface

- English only.
- No automated end-to-end UI tests yet; the UI was verified manually and with unit tests of
  its logic. The Rust self-test covers the backend.
- No plugin system. The Settings → Extensions tab says so explicitly.
- No system notifications; due reminders appear in-app.
- No conversation folders/projects beyond named conversations (the `projects` table exists
  but is unused in the UI).

## Platform

- Verified on Windows 11 (x86_64) with WebView2. macOS and Linux builds are configured in
  Tauri but were not produced on this machine, so they are unverified.
- Installers require platform bundling tools (NSIS/WiX, or `dpkg`/`rpm`); the verified build
  is the portable executable (`--no-bundle`).

## Deployment and operations

- No auto-update and therefore no signed-update verification yet. Build and distribute new
  versions yourself; verify what you downloaded against the release you built.
- Optional speech input/output is not implemented.
- No crash reporting; errors are written to the UI and, where relevant, the audit log.

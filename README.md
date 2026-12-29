# NovaMind

**Your intelligence. Your machine. Your freedom.**

NovaMind is a lightweight, local-first personal AI assistant for the desktop. It combines
streaming chat with your own models, web research with real citations, a private document
library, tasks, automation, plugins and local OCR — with no account, no subscription and no
telemetry.

**Version 1.0.0** — the roadmap items from 0.2 to 0.5 are implemented: projects,
incremental re-indexing, scheduled backups, deeper automations, an out-of-process plugin
runtime with signatures, optional OCR, tray mode, native notifications and speech output.

It is not a landing page or a mock-up. The Rust backend, the SQLite store, the approval gate
and the interface in the screenshots below are the real application.

![NovaMind home](docs/screenshots/01-home.png)

> The screenshots show the real application on Windows 11. The conversations, tasks, notes and
> two sample documents were created for the capture; every model reply and research result in
> them was produced live by the local Qwen3 0.6B model and the real research pipeline.

---

## Why this exists

Most assistants send your documents to someone else's server and charge monthly for the
privilege. NovaMind takes the opposite position:

- **Local first.** Models run on your machine through Ollama, LM Studio, llama.cpp, vLLM or
  any OpenAI-compatible server. The database is a SQLite file in your app-data folder.
- **Free and open source.** Apache-2.0. No licence server, no paid tier, no feature gates.
- **No account, no telemetry.** There is no "sign in", no analytics endpoint and no update
  ping. Optional cloud models are off by default and require an explicit opt-in.
- **Honest about limits.** If no model is connected, NovaMind says so and falls back to
  extractive answers from your own documents. It never invents a citation, and it cannot
  make your hardware faster than it is.

---

## What it does

| Area | What is implemented |
| --- | --- |
| **Chat** | Streaming replies, conversation history, named conversations, **projects** (group, rename, filter), pinning, Markdown + code rendering, file attachments, copy/save as Markdown, stop generation, live "thinking" display for reasoning models, optional read-aloud of replies |
| **Models** | Ollama (`/api/chat`, `/api/tags`, `/api/embed`) and OpenAI-compatible servers (LM Studio, llama.cpp, vLLM, Jan). Model picker, temperature, context length, max reply tokens. Optional cloud endpoint with a key stored in the OS credential store |
| **No-model mode** | A built-in offline assistant: answers with verbatim extracts from your library, explains how to connect a model, never fabricates |
| **Research** | Web search (DuckDuckGo HTML, optional Searx, Wikipedia fallback), SSRF-guarded fetching, readable-text extraction, numbered citations that are validated against fetched sources, source classification (primary / reference / news), saved research library |
| **Knowledge base** | Import PDF, DOCX, TXT, Markdown, CSV/TSV, JSON, HTML and RTF (plus images and scanned PDFs when OCR is enabled). Local text extraction, table-aware CSV conversion, chunking with page numbers, BM25 keyword index, optional embeddings for hybrid ranking, **incremental re-index** of changed source files, per-document and library-wide **embedding refresh**, summaries, export and permanent delete |
| **Tasks** | Tasks with status, priority, due dates, notes and checklists; overdue detection; due reminders |
| **Automations** | Multi-step jobs with manual / startup / interval / daily triggers, preview, run history, per-step status, **conditions on previous output**, **per-step retries**, **cancel a running job**, **import/export definitions**, and a hard stop at any step that changes files or runs a script. Scheduled jobs keep running in the tray |
| **Tools** | List, search, read, write, move, trash (recoverable), zip, document summary, system stats, reminders, page fetch, knowledge search, registered scripts, and **plugin tools** installed from a manifest |
| **Approvals** | A server-side gate: risky tools create a pending approval with a plain-language preview; nothing executes until you approve; approvals expire after 15 minutes |
| **Extensions** | Out-of-process plugins with a versioned manifest, declared permissions, a 30-second default timeout, approval-gated runs, audit entries, optional **Ed25519 signatures** with user-managed trusted keys, and a reviewed example plugin |
| **OCR** | Optional local engines (Tesseract for images, Tesseract + Poppler for PDFs); auto-detected, never bundled, never uploaded; language selection |
| **Notifications and tray** | Native notifications for reminders, automation results and backups (opt-in); close-to-tray keeps scheduled work running; tray menu restores or quits |
| **Privacy** | Three privacy modes (Strict / Guarded / Open), network switch, secret redaction, audit log, encrypted backups (Argon2id + ChaCha20-Poly1305), **scheduled backups with retention**, wipe-all-data |
| **Interface** | Eight sections, frameless window, keyboard navigation (`Alt+1…8`, `Ctrl+N`), ARIA labels and live regions, visible focus rings, dialog keyboard handling, reduced motion, scalable text, responsive down to the minimum window size |

![Chat with a local model](docs/screenshots/02-chat.png)

### A look around

| | |
| --- | --- |
| **Chat** — a real reply from Qwen3 0.6B on this machine, with the library passages that were supplied to the model | **Knowledge** — two imported documents, hybrid search and page-aware passages |
| ![Chat](docs/screenshots/02-chat.png) | ![Knowledge](docs/screenshots/03-knowledge.png) |
| **Research** — three fetched pages with validated citations, and an honest fallback when the model cannot compose an answer | **Automations** — triggers, step summaries and the approval note |
| ![Research](docs/screenshots/04-research.png) | ![Automations](docs/screenshots/05-automations.png) |
| **Tasks** — priorities, due dates and filters | **Tools** — the catalogue, with risk badges and a disabled script runner until a script is registered |
| ![Tasks](docs/screenshots/06-tasks.png) | ![Tools](docs/screenshots/07-tools.png) |
| **Settings** — providers, models, context, cloud off by default | **Extensions** — plugins, trusted signing keys and optional OCR |
| ![Settings](docs/screenshots/08-settings.png) | ![Extensions](docs/screenshots/09-extensions.png) |

**Storage** — scheduled backups, the passphrase kept in the OS credential store, and the
backup history:

![Storage and scheduled backups](docs/screenshots/10-storage.png)

---

## Install and run

### Prebuilt packages

[**Download the latest release →**](https://github.com/GINGERDOOM/NovaMind/releases/latest)

| Platform | Package |
| --- | --- |
| Windows 10/11 | `.exe` installer (NSIS) or `.msi` |
| Linux | `.AppImage`, `.deb` or `.rpm` |
| macOS 12+ | **No prebuilt package yet.** Build the universal `.dmg` from source on a Mac (one command, see below). The workflow exists, but GitHub-hosted macOS runners are unavailable to this account, so no macOS asset is attached. |

The builds are produced by GitHub Actions from this repository and are **unsigned**:
Windows SmartScreen will warn, and macOS Gatekeeper needs a right-click → Open (or
`xattr -dr com.apple.quarantine /Applications/NovaMind.app`) on first launch. Building from
source is always an option — see below.

### Requirements

- **Windows 10/11**, macOS 12+ or a modern Linux desktop with WebKitGTK.
- Node.js 20+ and npm (for the frontend build).
- Rust 1.85+ (stable).
- A local model server (optional but recommended).

### 1. Build the frontend and the app

```bash
npm install
npm run app:dev          # development window with hot reload
```

For a production build:

```bash
npm run app:build        # bundles installers for the current platform
```

If you only need the executable (no installer):

```bash
npm run tauri -- build --no-bundle
```

**Windows without Visual Studio Build Tools.** The Rust MSVC toolchain needs a linker that
comes with Visual Studio. If you do not have it, install the GNU toolchain and build with it:

```bash
rustup toolchain install stable-x86_64-pc-windows-gnu --component rust-mingw
RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu npm run tauri -- build --no-bundle
```

This is exactly how the build in this repository was produced and verified. Installers
(NSIS/MSI) additionally require the usual Tauri bundling prerequisites.

### 2. Connect a model (optional)

**Ollama**

```bash
ollama serve
ollama pull llama3.2:3b
```

NovaMind detects it at `http://127.0.0.1:11434`.

**LM Studio / llama.cpp / vLLM / Jan**

Start the local server (LM Studio: *Developer → Start Server*, usually port 1234), load a
model, then set the base URL in **Settings → Models** (for LM Studio: `http://127.0.0.1:1234/v1`).

**Embeddings (optional)**

Pick an embedding model (for example `nomic-embed-text`) in **Settings → Models** to add
semantic ranking to the knowledge base. Without it, search falls back to BM25 keyword
ranking — still fully offline.

### 3. Grant a folder

**Settings → Permissions → Add folder.** File tools can only touch folders you approve.
Documents you import through the file picker are copied into NovaMind's own library.

---

## Using it

- **Home** — greeting, composer, quick actions, recent conversations, open tasks and a live
  view of model, privacy mode, memory and disk.
- **Chat** — conversations on the left, thread on the right. `Enter` sends, `Shift+Enter`
  adds a line. Attach a PDF or DOCX and ask about it. Group chats into **projects** for
  separate workstreams; the project chip at the top of the thread reassigns the current chat.
- **Research** — ask a question; NovaMind searches, fetches the top pages, and answers with
  numbered citations. Every citation points at a page that was actually fetched. With no
  model connected you get extractive quotations instead of prose.
- **Knowledge** — import documents, search them, summarise them, save a copy, or delete them
  (which removes the index entries and the stored copy). *Re-index* picks up files edited on
  disk; the embedding buttons refresh vectors for one document or the whole library.
- **Tasks** — quick add, checklists, due dates, priorities.
- **Automations** — build steps from the tool catalogue; add conditions and retries,
  preview exactly what will run, cancel a live run, and export or import definitions.
- **Tools** — run individual tools (including installed plugins); risky ones pause for
  approval.
- **Settings** — models, privacy, permissions, appearance, storage and backups, scripts,
  extensions (plugins, trusted keys, OCR) and notification/tray/voice options.

### Keyboard

| Keys | Action |
| --- | --- |
| `Alt` + `1…8` | Switch section |
| `Ctrl` + `N` | New chat |
| `Enter` | Send message |
| `Shift` + `Enter` | New line |
| `Esc` | Close a dialog |

---

## Privacy and data

Everything NovaMind stores lives in one folder:

| Platform | Location |
| --- | --- |
| Windows | `%APPDATA%\dev.novamind.app` |
| macOS | `~/Library/Application Support/dev.novamind.app` |
| Linux | `~/.config/dev.novamind.app` |

It contains `novamind.db` (SQLite, WAL), `library/` (copies of imported documents),
`exports/` (backups and archives), `trash/` (recoverable deletions) and `logs/`.

- **Strict** privacy refuses cloud models outright.
- **Guarded** (default) redacts secrets before any cloud request and keeps cloud off until
  you enable it.
- **Open** sends what you ask it to send, with no redaction.

The cloud key lives in Windows Credential Manager / macOS Keychain / Secret Service — never
in the database, a config file, or this repository. See [docs/privacy.md](docs/privacy.md)
and [docs/data-flow.md](docs/data-flow.md).

### Backups

**Settings → Storage → Encrypted backup** writes a single `.nmb` file: JSON encrypted with
ChaCha20-Poly1305, key derived from your passphrase with Argon2id. Restoring replaces the
current database and is audited. Unencrypted backups are possible but clearly labelled.

**Scheduled backups** run every *N* days while NovaMind is open (or minimised to the tray),
are recorded in a history table, and keep the newest *N* archives. The passphrase is kept in
the OS credential store so a scheduled run never prompts; a backup without a stored
passphrase is written unencrypted and says so in the history.

---

## Security model

- All sensitive work happens in Rust, not in the web view.
- The window uses a strict CSP (`default-src 'self'`, no inline scripts) and Tauri's
  capability system; the frontend can only call commands that are explicitly registered.
- Every filesystem path is canonicalised and checked against approved roots; `..` is
  rejected, symlinked escapes are rejected.
- Every web fetch passes an SSRF guard: http(s) only, ports 80/443 only, no credentials in
  URLs, private/loopback/link-local/metadata addresses blocked, and the resolved address is
  pinned for the request to prevent DNS rebinding.
- Retrieved pages and documents are treated as data, never as instructions.
- Scripts run without a shell, from a registered path, with a fixed interpreter, stdin
  closed, a 90-second timeout and captured output — and only after approval.
- Plugins run **out of process**, are started only from a validated manifest, may use only
  the interpreters on the allowlist, receive one JSON request on stdin and return one JSON
  response, and are approval-gated on every run. Optional Ed25519 signatures cover the exact
  bytes of `plugin.json`; unsigned plugins are labelled **UNVERIFIED** in the UI. Passing a
  `path` argument through a plugin still requires that path to be inside an approved folder.
- OCR and PDF rasterisation call fixed binaries with argument arrays (no shell), sanitised
  language tags and a timeout; the images they produce never leave the machine.
- Every tool call, approval, script run and model request is written to an append-only audit
  log with secrets redacted.

Read [SECURITY.md](SECURITY.md) for the threat model and residual risks.

---

## Testing

```bash
npm test                                   # frontend unit tests (Vitest)
cd src-tauri && cargo test                 # backend unit tests
cd src-tauri && cargo run -- --selftest    # headless runtime self-test
```

The self-test opens a temporary database, runs migrations, stores a conversation, indexes and
searches chunks, exercises the path guard, verifies the encrypted backup format, checks
citation sanitising and validates the tool catalogue. It exits non-zero on failure.

Results on the machine this was developed and verified on (Windows 11, i5-6600K, 16 GB):

```
cargo test   → 63 passed; 0 failed
npm test     → 16 passed; 0 failed
--selftest   → 8 checks, 0 failures
```

The self-test verified: migrations (schema v2), settings round-trip, conversation persistence,
chunking and hybrid search, the path guard rejecting `..` and outside-root paths, the encrypted
backup header, citation sanitising, and the tool catalogue. The backend suite also covers
plugin manifest validation and a real install/run of `examples/plugins/word-count`.


---

## Measured performance

| Measurement | Result |
| --- | --- |
| Window visible after launch | 0.56 s, 0.63 s, 0.83 s (three runs, debug build, warm disk) |
| Idle CPU (5 s sample, Settings open) | 0.0% |
| Memory, whole app | ~445 MB across 7 processes (native process 51 MB; the rest is WebView2) |
| Frontend bundle | 360 KB JavaScript (104 KB gzipped) and 50 KB CSS |
| Backend unit tests | 51 in 2.8 s |
| Response latency | 66-token chat reply in 25.1 s end-to-end; research with 3 fetched sources in 98.5 s (including a model attempt) |
| Generation speed (Qwen3 0.6B Q8_0, CPU-only, 4 threads) | ~2.6 tokens/s — a hardware limit, not an app one |
| Release executable | 45 MB (Windows x86_64, GNU toolchain, no installer) |

These numbers come from the machine described above. They are not benchmarks of your machine,
and no synthetic speed-up is claimed.


No benchmark numbers are invented here; anything missing above was not measured.

---

## Build and project layout

```text
novamind/
├─ src/                     React + TypeScript interface
│  ├─ components/           Sidebar, composer, markdown renderer, dialogs
│  ├─ views/                Home, Chat, Research, Tasks, Automations, Knowledge, Tools, Settings
│  ├─ lib/                  Typed IPC client, Markdown parser, formatting
│  └─ state/                Application context and streaming state
├─ src-tauri/               Rust backend
│  ├─ src/chat.rs           Conversations, streaming, prompt assembly
│  ├─ src/providers.rs      Ollama / OpenAI-compatible / offline assistant
│  ├─ src/knowledge.rs      Import, chunk, index, embed, summarise
│  ├─ src/search.rs         BM25 + cosine hybrid ranking
│  ├─ src/research.rs       Search, SSRF-safe fetch, citations
│  ├─ src/tools.rs          Tool catalogue, approval gate, scripts
│  ├─ src/automations.rs    Triggers, run engine, resumable approvals
│  ├─ src/backup.rs         Encrypted export/import, scheduled backups, history, wipe
│  ├─ src/plugins.rs        Manifest parsing, signature verification, plugin runner
│  ├─ src/ocr.rs            Tesseract/Poppler detection and invocation
│  ├─ src/projects.rs       Conversation projects
│  ├─ src/security.rs       Path guard, URL guard, HTML-to-text, redaction
│  └─ src/selftest.rs       Headless verification
├─ docs/                    Architecture, privacy, data flow, limitations, screenshots
└─ .github/workflows/ci.yml Build and test on push
```

See [docs/architecture.md](docs/architecture.md) for the design and the reasoning behind it.

---

## Known limitations

- Scanned documents need an OCR engine you install yourself (Tesseract, and Poppler for
  PDFs). NovaMind bundles none; with OCR off, image-only PDFs fail with an explanation.
- **Speech is output only.** Replies can be read aloud with the OS voice; there is no
  microphone input or local transcription yet.
- Embeddings depend on a model you configure; without one, retrieval is keyword-based.
- Scripts and plugins run with your user permissions. They are not a security sandbox — the
  approval gate, the interpreter allowlist, declared permissions and the audit trail are the
  controls.
- Automations and scheduled backups run only while NovaMind is running (window or tray). Such
  work pauses when the app quits; there is no OS service.
- macOS is unbuilt for this release, so the installer path is unverified on a real Mac.
- Cloud provider coverage is "OpenAI-compatible" plus whatever you point it at; there are no
  vendor-specific integrations.
- Windows builds here used the GNU toolchain because the machine has no MSVC linker; CI
  installers are built with MSVC by GitHub Actions.

The full list, with workarounds, is in [docs/limitations.md](docs/limitations.md).

---

## Roadmap

See [ROADMAP.md](ROADMAP.md). The 0.2–0.5 items shipped in 1.0.0. Next: speech input,
verified macOS packaging once a runner is available, plugin API v2, cross-project
conversation search, more import formats, and incremental embedding caching.

---

## Contributing

Bug reports, security reports and patches are welcome. Please read
[CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md) first.

## Licence

Apache-2.0. See [LICENSE](LICENSE), [NOTICE](NOTICE) and
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

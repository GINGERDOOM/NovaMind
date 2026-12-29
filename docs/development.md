# Development

## Prerequisites

| Tool | Version | Notes |
| --- | --- | --- |
| Node.js | 20+ | Builds the React frontend; `node:sqlite` is not used |
| npm | 10+ | Dependency management |
| Rust | 1.85+ | Stable toolchain |
| WebView2 | Any current build | Preinstalled on Windows 10/11 |
| WebKitGTK | 4.1 | Linux only |
| MSVC build tools | Optional on Windows | Or use the GNU toolchain (see below) |

## First run

```bash
npm install
npm run app:dev
```

`app:dev` starts Vite on `http://127.0.0.1:1420` and launches the Tauri window. Rust rebuilds
on change; the frontend hot-reloads.

## Useful commands

```bash
npm run build                 # type-check + production frontend bundle
npm test                      # Vitest (16 tests)
npm run tauri -- dev          # same as app:dev
npm run tauri -- build        # installers for the current platform
npm run tauri -- build --no-bundle   # just the executable
```

Backend:

```bash
cd src-tauri
cargo test                    # 63 unit tests, including a real plugin run
cargo run -- --selftest       # headless runtime checks (8)
cargo clippy --all-targets -- -D warnings
cargo fmt
```

## Building installers

```bash
npm run tauri -- build                 # bundles for the current platform
npm run tauri -- build --bundles nsis  # just the Windows NSIS installer
```

Tauri produces NSIS/MSI on Windows, `.dmg`/`.app` on macOS and `.AppImage`/`.deb`/`.rpm` on
Linux. Packaging requires the platform's tooling: NSIS and WiX are downloaded automatically
on Windows, macOS needs Xcode command-line tools, and Linux needs `patchelf`, `rpmbuild` and
`libfuse2` for AppImage.

A universal macOS build needs both Rust targets:

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run tauri -- build --target universal-apple-darwin
```

Releases are built by [`.github/workflows/release.yml`](../.github/workflows/release.yml) on
a `v*` tag: Windows installers and Linux packages are attached to a GitHub Release
automatically. macOS is built by the dispatch-only
[`macos-build.yml`](../.github/workflows/macos-build.yml) workflow (or locally with the
command above) because this account currently has no GitHub-hosted macOS runners — its macOS
jobs are cancelled while queued. When a runner is available, dispatch that workflow with the
`release_tag` input (for example `v1.0.0`) and it will build the universal `.dmg` and attach
it to that release in addition to uploading the artifact.

## Windows without Visual Studio

The MSVC linker ships with Visual Studio Build Tools. If you do not have them:

```bash
rustup toolchain install stable-x86_64-pc-windows-gnu --component rust-mingw
RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu npm run tauri -- build --no-bundle
```

Bundled installers (NSIS/MSI) still need the usual Tauri bundling prerequisites.

## Where data lives during development

The app uses the production app-data folder by default:

- Windows: `%APPDATA%\dev.novamind.app`
- macOS: `~/Library/Application Support/dev.novamind.app`
- Linux: `~/.config/dev.novamind.app`

Delete that folder to start fresh. The `--selftest` mode uses a temporary directory and
never touches your real data.

## Project conventions

- **Rust**: one module per concern (`chat`, `knowledge`, `research`, `tools`, `automations`,
  `backup`, `plugins`, `ocr`, `projects`, `security`). Commands live next to the logic they
  expose. Every path goes through `security::resolve_within`; every outbound URL goes through
  `security::check_url`.
- **Schema**: migrations are forward-only in `db.rs`. Add a new numbered migration, never edit
  an old one; bump the constant and add a test that opens an old database and reads the new
  columns.
- **TypeScript**: views compose components; all backend access goes through `src/lib/api.ts`.
  Never call `invoke` directly from a view.
- **CSS**: tokens in `src/styles/base.css`, shared components in `ui.css`, page-specific rules
  in `views.css`. No inline colours.
- **Markdown**: rendered to React elements in `src/lib/markdown.tsx`. Do not add
  `dangerouslySetInnerHTML`.
- **Errors**: return `AppError { kind, message }` from commands; messages must tell the user
  what to do next. Never leak secrets or full paths of unauthorised files.

## Adding a tool

1. Add an entry to `tools::catalog()` with its arguments and risk level.
2. Add the same name to `tools::risk_of()`.
3. Implement preparation (validation and preview text) in `tools::prepare()`.
4. Implement execution in `run_prepared()`.
5. Add a test for the risk level and for any validation you added.
6. If the tool is useful in automations, nothing else is needed — automations read the
   catalogue.

Risky tools are automatically approval-gated; do not add a bypass.

When a view calls `tool_run` directly, it must refresh approvals when the outcome says
`needsApproval` — otherwise the global approval dialog never opens. `ToolsView` does this for
the tool dialog and the script list.

## Writing a plugin

The smallest plugin is a folder with `plugin.json` and a script. See
[`examples/plugins/word-count`](../examples/plugins/word-count) for a complete, reviewed
example.

```json
{
  "manifestVersion": 1,
  "id": "word_count",
  "name": "Word count",
  "version": "1.0.0",
  "description": "Counts words, lines and characters.",
  "entry": { "command": "python", "args": ["main.py"], "timeoutSecs": 30 },
  "permissions": ["files.read"],
  "tools": [
    { "name": "count", "description": "Counts a file.",
      "args": [{ "name": "path", "label": "Text file", "kind": "path", "required": true }] }
  ]
}
```

The process receives one JSON request on stdin and must write one JSON response on stdout:

```json
{"apiVersion":1,"tool":"count","args":{"path":"..."},"permissions":["files.read"]}
{"ok":true,"summary":"4 words, 1 line","data":{"words":4}}
```

Rules enforced by the host: `command` must be `python`, `node` or `powershell`; `tool` names
must be unique inside the plugin; `path` arguments are resolved against approved roots; the
process is killed at the timeout; stderr is captured (truncated) and shown on failure; every
run is approval-gated and audited. See [docs/data-flow.md](data-flow.md#6a-plugins) for the
flow and [SECURITY.md](../SECURITY.md) for what is *not* enforced.

To sign a manifest, produce `plugin.json.sig` containing the base64 Ed25519 signature over
the exact bytes of `plugin.json`, and add your public key (base64) in Settings → Extensions →
Trusted signing keys. Any change to the manifest invalidates the signature.

## Screenshots

The screenshots in `docs/screenshots` were captured from the running Windows build with
`tools/capture.ps1`:

```powershell
powershell -ExecutionPolicy Bypass -File tools/capture.ps1 -Out docs/screenshots/01-home.png
```

The script uses `PrintWindow` with `PW_RENDERFULLCONTENT`, which includes WebView2 content.

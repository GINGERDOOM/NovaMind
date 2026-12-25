# Third-party notices

NovaMind is distributed under Apache-2.0. It depends on the following projects. Licences are
listed as declared by each project at the time of writing; the authoritative text ships with
each package (see `Cargo.lock` and `package-lock.json`).

## Runtime dependencies (Rust)

| Crate | Licence | Purpose |
| --- | --- | --- |
| tauri | MIT OR Apache-2.0 | Desktop shell, IPC, window management |
| tauri-plugin-dialog | MIT OR Apache-2.0 | Native open/save dialogs |
| tauri-plugin-opener | MIT OR Apache-2.0 | Reveal files and open validated links |
| rusqlite (bundled SQLite) | MIT; SQLite public domain | Local database |
| serde / serde_json | MIT OR Apache-2.0 | Serialisation |
| tokio | MIT | Async runtime |
| reqwest | MIT OR Apache-2.0 | HTTP client for model servers and research |
| chrono | MIT OR Apache-2.0 | Dates and scheduling |
| zip | MIT | DOCX reading and folder archives |
| quick-xml | MIT | DOCX parsing |
| pdf-extract | MIT | PDF text extraction |
| chacha20poly1305 | Apache-2.0 OR MIT | Backup encryption |
| argon2 | MIT OR Apache-2.0 | Passphrase key derivation |
| keyring | MIT OR Apache-2.0 | OS credential store |
| sysinfo | MIT | CPU, memory, disk reporting |
| sha2, hex, base64 | MIT OR Apache-2.0 | Hashing and encoding |
| regex | MIT OR Apache-2.0 | Redaction, HTML extraction, citation parsing |
| url | MIT OR Apache-2.0 | URL parsing and validation |
| walkdir | Unlicense OR MIT | Directory traversal |
| getrandom | MIT OR Apache-2.0 | Cryptographic randomness |

## Frontend dependencies

| Package | Licence | Purpose |
| --- | --- | --- |
| react, react-dom | MIT | User interface |
| @tauri-apps/api | MIT OR Apache-2.0 | IPC and events |
| @tauri-apps/plugin-dialog | MIT OR Apache-2.0 | File/folder pickers |
| vite, @vitejs/plugin-react | MIT | Build tooling |
| typescript | Apache-2.0 | Type checking |
| vitest, jsdom, @testing-library/* | MIT | Tests |

## Fonts

| Font | Licence | Use |
| --- | --- | --- |
| Inter | SIL Open Font License 1.1 | Interface text |
| JetBrains Mono | SIL Open Font License 1.1 | Code blocks, paths, numeric data |

## Assets

The NovaMind mark and application icon were drawn for this project and are covered by the
project licence. No third-party logo, artwork or icon pack is bundled.

## Compatibility statements

Ollama, LM Studio, llama.cpp, vLLM, Jan, OpenAI, Microsoft, Apple, Linux and WebView2 are
trademarks of their respective owners. NovaMind is independent and unaffiliated; names are
used only to describe interoperability.

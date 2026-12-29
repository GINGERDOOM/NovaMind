# Data flow

This document lists every path data can take. If a flow is not here, NovaMind does not do it.

## 1. Chat with a local model

```text
you → composer → chat_send (Rust)
                ├─ save your message to SQLite
                ├─ retrieve passages from your library (optional)
                ├─ build prompt: rules + references + recent messages
                ├─ POST http://127.0.0.1:<port>/… (Ollama or OpenAI-compatible)
                ├─ stream deltas → events → UI
                └─ save the reply to SQLite (model, latency, sources)
```

Network destination: the loopback address you configured. Nothing is sent elsewhere.

## 2. Chat with a cloud model (opt-in)

```text
same as above, except the POST goes to the HTTPS endpoint you configured
    requirements: privacy mode ≠ strict, cloud enabled, key present, model selected
    guarded mode: secrets are redacted from the system prompt and reference text
    saved locally: your messages, the reply and the model name — never the key
```

## 3. Research

```text
question → search provider (DuckDuckGo / Searx / Wikipedia)
         → top N result URLs
         → fetch each page (SSRF guard, size/time limits)
         → extract readable text
         → if a model is connected: prompt with numbered sources, model writes the answer
           if not: extractive quotations
         → strip citations that point at sources which were not fetched
         → show answer + source cards; optionally save to the local research library
```

Outbound: the query to the search provider, page requests to the publishers, and the fetched
text to your model (local or cloud, as configured).

## 4. Document import

```text
file picker → path (source path + size + mtime recorded)
            → read bytes, hash (SHA-256), deduplicate
            → copy into library/
            → extract text locally (PDF, DOCX, HTML, CSV/TSV tables, plain text)
            → if OCR is enabled and the text layer is empty:
                 images → tesseract <image>
                 PDFs   → pdftoppm <pdf> → tesseract <page images>
            → chunk (≈1,100 characters, 160 overlap, page-aware)
            → index terms (BM25) and, if configured, embeddings
            → store in SQLite
```

No document content leaves the device during import. OCR runs as a local child process; the
page images are written to a temporary folder inside the app-data directory and deleted
when the import finishes.

## 4a. Re-index and embedding refresh

```text
knowledge_reindex → for each document with a source path:
                      stat the source; compare size + mtime with the stored values
                      unchanged → skip
                      changed   → re-extract, re-chunk, replace chunks, re-embed if configured
                      missing   → report it, keep the last good text
                  → import report: added / updated / removed / skipped

knowledge_refresh_embeddings (one document or all)
                  → embed each chunk with the configured model on loopback
                  → replace vectors in SQLite; document marked indexed-at
```

## 5. Tools

```text
tool_run → validate arguments → path guard / URL guard
         → safe: execute now
         → risky: create approval (preview) → wait for approvals_approve → execute
         → write an audit entry
```

## 6. Automations

```text
scheduler tick (20 s) → due automation → run row
                      → for each step:
                          evaluate condition against the previous step's output
                            false → mark skipped, continue
                          prepare → approval gate → execute
                          failure → retry up to N times with a delay, then stop
                      → log each step; cancel sets a flag checked between steps
                      → approval resumes from the stored step index
```

Automations and scheduled backups also run while the window is hidden in the tray. They do
not run after the app quits.

## 6a. Plugins

```text
plugin_install → read plugin.json → validate manifest (id, version, entry, tools, permissions)
               → if plugin.json.sig exists: verify Ed25519 over the exact manifest bytes
                    against a key you marked trusted; otherwise mark UNVERIFIED
               → copy the folder into plugins/<id>/

plugin run → tool_run("plugin.<id>.<tool>") → path arguments resolved inside approved roots
           → approval gate (always)
           → spawn <allowlisted interpreter> in the plugin folder
           → write one JSON request to stdin, read one JSON response from stdout
           → timeout, captured stderr, audit entry
```

Plugins talk only to their own process through stdin/stdout. NovaMind does not give them
the database, the IPC bridge or the network; a plugin can still use the network itself
because it is an ordinary process — the manifest's `network` permission tells you that it
expected to.

## 7. Backup / restore / delete

```text
backup: dump tables → optional Argon2id + ChaCha20-Poly1305 → write .nmb where you choose
restore: read → optionally decrypt → validate → replace tables in one transaction
delete:  delete rows → remove library/trash contents → audit entry
```

## 7a. Notifications and speech

```text
automation finished / backup finished / task due
    → in-app toast always
    → if notificationsEnabled: OS notification (title + short text only)

speak button on a reply
    → Web Speech API in the web view
    → OS voice; the text is not sent anywhere
```

## 8. Secrets

```text
settings → secret_set → OS credential store (Windows Credential Manager / Keychain / Secret Service)
          never written to SQLite, logs, backups or the repository

backup passphrase → same credential store, separate entry
```

Backups deliberately exclude the key. Restoring a backup cannot re-enable cloud access on
its own, and settings restored from a backup force `cloud_enabled = false`.

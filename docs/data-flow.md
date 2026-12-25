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
file picker → path
            → read bytes, hash (SHA-256), deduplicate
            → copy into library/
            → extract text locally (PDF, DOCX, HTML, text)
            → chunk (≈1,100 characters, 160 overlap, page-aware)
            → index terms (BM25) and, if configured, embeddings
            → store in SQLite
```

No document content leaves the device during import.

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
                      → for each step: prepare → approval gate → execute
                      → log each step; stop on failure
                      → approval resumes from the stored step index
```

## 7. Backup / restore / delete

```text
backup: dump tables → optional Argon2id + ChaCha20-Poly1305 → write .nmb where you choose
restore: read → optionally decrypt → validate → replace tables in one transaction
delete:  delete rows → remove library/trash contents → audit entry
```

## 8. Secrets

```text
settings → secret_set → OS credential store (Windows Credential Manager / Keychain / Secret Service)
          never written to SQLite, logs, backups or the repository
```

Backups deliberately exclude the key. Restoring a backup cannot re-enable cloud access on
its own, and settings restored from a backup force `cloud_enabled = false`.

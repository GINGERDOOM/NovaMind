# Privacy

NovaMind is built so that the default configuration does not send your data anywhere.

## What is stored, and where

| Item | Location | Notes |
| --- | --- | --- |
| Conversations and messages | `novamind.db` (SQLite) | Full text, local only |
| Imported documents | `library/` (copies) + extracted text and chunks in SQLite | The original file is untouched |
| Embeddings | `chunks.embedding` in SQLite | Only if you configure an embedding model |
| Tasks, automations, runs, notes, research | SQLite | Local only |
| Projects | SQLite | Names you choose for grouping conversations |
| Plugins and their manifests | `plugins/` (copies) + `plugins` table | Installed by you; declarations and signature status recorded |
| Audit log | SQLite | Tool calls, approvals, model requests; secrets redacted |
| Settings | SQLite | Includes folder permissions and model URLs |
| Cloud API key | OS credential store | Never in the database or a file |
| Backup passphrase | OS credential store | Only if you choose to store one for scheduled backups |
| Backups | `.nmb` file you choose | Encrypted with your passphrase |
| Backup history | SQLite | Path, size, timestamp, whether it was encrypted |

The data folder is shown in **Settings → Storage**, with a button to reveal it in the file
manager.

## Modes

| Mode | Cloud models | Redaction before cloud requests | Network tools |
| --- | --- | --- | --- |
| **Strict** | Refused outright | n/a | Allowed only if you enable them |
| **Guarded** (default) | Off until you enable a key and the switch | Yes, plus your own secret values | Off until you enable network access |
| **Open** | Allowed if enabled | None | Allowed if enabled |

In every mode, local models work offline and nothing is uploaded implicitly.

## What leaves the device, and when

Only three things can:

1. **Prompts to a model server.** If you choose a local server, they go to `127.0.0.1`. If you
   explicitly enable a cloud model and select it, prompts for that conversation are sent to
   the base URL you configured.
2. **Research requests.** When you run research with network access on, the search query goes
   to the search provider, and the selected pages are fetched. The page URLs are also sent to
   the model you use — including a cloud model, if that is what you chose.
3. **Backups and exports.** Written only where you choose.

Plugins, OCR, speech and notifications do not add a destination:

- **Plugins** are separate processes. NovaMind itself sends them only the arguments and the
  tool name; it never hands them the database or the network stack. A plugin *can* open a
  network connection on its own — its manifest must declare `network`, and that declaration
  is shown before you install and approve it.
- **OCR** runs Tesseract and, for PDFs, Poppler locally. Page images are written to a temp
  folder in the app-data directory and removed after import.
- **Speech output** uses the operating system's speech engine through the Web Speech API.
  Nothing is uploaded and no audio is recorded — there is no microphone feature.
- **Notifications** contain a short title and body composed by the app; they go to the OS
  notification centre, not to a server.

There is no analytics, crash reporting, update check, "anonymous usage data", or remote
configuration.

## Deletion

- Deleting a conversation removes its messages.
- Deleting a document removes its chunks, index entries and the stored copy in `library/`.
- **Settings → Storage → Delete all local data** removes conversations, documents, tasks,
  automations, runs, notes, research and the audit log, and empties `library/` and `trash/`.
  Settings and the credential-store key are managed separately.
- **Settings → Privacy → Audit log → Clear** removes audit entries.
- Removing a plugin deletes its copied folder and its row; it does not touch files the plugin
  created outside the app-data directory.

## Backups

Encrypted backups use Argon2id (default parameters) to derive a 256-bit key and
ChaCha20-Poly1305 for authenticated encryption. The file format is:

```text
"NMB1" | salt (16 bytes) | nonce (12 bytes) | ciphertext + tag
```

The passphrase is never stored. A wrong passphrase fails cleanly; a tampered ciphertext fails
authentication. An unencrypted backup is possible but is labelled as such in the interface.

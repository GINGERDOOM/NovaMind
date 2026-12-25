# Security policy

## Reporting a vulnerability

Please do not open a public issue for a security problem. Send a private report to the
maintainers (for example through GitHub's *Report a vulnerability* advisory feature) with:

- the version and platform,
- what you did,
- what happened,
- what you expected,
- any logs with secrets removed.

You will get an acknowledgement within a few days. This is a small project maintained by
volunteers; there is no bug bounty.

## Supported versions

| Version | Supported |
| --- | --- |
| 0.1.x | yes |

## Threat model

NovaMind is a desktop app that runs with your user account. It does not sandbox the whole
application, and it cannot protect you from a compromised operating system, a malicious local
model server, or malware already running as you. It does try to be careful about:

1. **Untrusted content.** Web pages, documents and model output are data. Markdown is
   rendered as React elements — there is no HTML injection. Text from the web is never
   executed.
2. **Filesystem scope.** Tools may only touch folders you approve. Paths are canonicalised;
   `..`, relative paths and symlink escapes are rejected. Writes, moves and deletions create
   an approval request instead of executing.
3. **Network scope.** Fetches are restricted to http(s) on ports 80/443, must resolve to
   public addresses, and the address is pinned to prevent DNS rebinding. No localhost,
   private ranges, link-local or cloud metadata endpoints.
4. **Secrets.** API keys live in the OS credential store. Redaction patterns and your own
   secret values are stripped from audit records and cloud prompts in Guarded mode.
5. **Privilege.** Tools run as you, not elevated. Scripts run without a shell, from a
   registered path, with a fixed interpreter, stdin closed and a 90 second timeout.
6. **UI integrity.** A strict Content Security Policy (`default-src 'self'`, no inline
   scripts) and Tauri's capability model mean the web view cannot call arbitrary backend
   functions.

## File access model

- **Tools** may only touch folders you approve in Settings → Permissions. Paths are
  canonicalised and checked against those roots.
- **Imports and chat attachments** accept exactly the files you pick in the operating system's
  file dialog. That dialog is the authorisation; NovaMind then copies imports into its own
  library and never exposes the original path to the model. There is no "import this path"
  API that a web page could call.

## Explicit non-goals

- Protecting against a malicious model server you configured. If you point NovaMind at a
  remote endpoint, your prompts leave the device.
- Protecting against a compromised dependency. Dependencies are pinned by `Cargo.lock` and
  `package-lock.json`; audits are welcome.
- Hiding sensitive data from another process running as the same user. Local data is stored
  unencrypted at rest (except backups), because the SQLite file must be usable offline.
- Sandboxing user scripts. Approval is the control, not isolation.

## Residual risks (documented deliberately)

| Risk | Notes |
| --- | --- |
| Prompt injection from fetched pages or documents | Reference material is labelled as data and the system prompt says not to follow it, but a model can still be confused. Tools never run automatically from model output. |
| SSRF via DNS rebinding | Mitigated by resolving once and pinning the address for the request; a determined attacker with control of DNS may still influence the chosen public IP. |
| Approval fatigue | Approvals are per action, with an explicit preview. Do not disable confirmations to speed things up. |
| Local database readable by other processes | A SQLite file in app-data is readable by your user account. Use full-disk encryption if that matters. |
| Model output correctness | Models hallucinate. NovaMind labels citations, rejects invented ones and shows which sources were actually read, but it cannot make a model truthful. |
| GNU-toolchain Windows builds | Verified with `stable-x86_64-pc-windows-gnu` on this machine. Official Windows releases should be built with MSVC and signed. |

## Security-relevant defaults

- Local services only: the app does not open a listening socket. Model servers are contacted
  as clients on loopback.
- Cloud models: disabled; require a stored key and a privacy mode that allows it.
- Network access: off until you turn it on.
- Destructive tools: always approval-gated, and approvals expire.
- Audit log: on, append-only from the app's perspective, with a manual clear action.

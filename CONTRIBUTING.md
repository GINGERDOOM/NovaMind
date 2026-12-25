# Contributing

Thanks for taking the time to help. NovaMind aims to stay small, honest and safe, which
shapes what gets merged.

## Ground rules

- Be kind. Assume good faith and discuss the code, not the person.
- Security first: a feature that widens the permission surface needs a clear reason and a
  threat-model note.
- No dark patterns: nothing may claim a capability the app does not have.
- Keep dependencies lean. A new crate or npm package needs justification in the pull request.
- Do not add telemetry, analytics, remote configuration or auto-update calls.

## Getting set up

```bash
npm install
npm run app:dev        # Tauri window with hot reload
npm test               # frontend tests
cd src-tauri && cargo test
```

Requirements: Node 20+, Rust 1.85+, and the Tauri platform prerequisites (on Windows:
WebView2, and either MSVC build tools or the GNU toolchain described in the README).

## Before opening a pull request

1. `npm run build` (type-check + production bundle) passes.
2. `npm test` passes.
3. `cd src-tauri && cargo test` passes.
4. If you changed behaviour, update the relevant document in `docs/` and, where user-facing,
   `README.md`.
5. If you touched security-sensitive code (paths, URLs, script execution, approvals,
   secrets), add or update tests and explain the reasoning in the PR description.

## Code style

- Rust: `cargo fmt`, `cargo clippy` (warnings are not errors, but new warnings need a reason).
  Prefer explicit error messages that tell the user what to do next.
- TypeScript: strict mode, no `any` unless unavoidable, components in `src/components` or
  `src/views`, shared logic in `src/lib`.
- CSS: design tokens from `src/styles/base.css`; no hard-coded colours in components.
- Comments: explain *why*, not *what*. Do not leave commented-out code.

## Commit messages

Short imperative subject, then a paragraph explaining the change and its trade-offs. Example:

```text
Reject citations that point at unfetched sources

Models sometimes invent source numbers. After generation we now drop markers that
do not map to a fetched page and tell the user how many were removed. The alternative
(rewriting the answer) risks changing its meaning.
```

## Reporting bugs

Use the issue template. Include: version, platform, steps, expected/actual behaviour, and
whether a local model was involved. Remove secrets and personal paths from logs.

## Security issues

Do not open a public issue. See [SECURITY.md](../SECURITY.md).

## Licence

By contributing you agree that your work is licensed under Apache-2.0.

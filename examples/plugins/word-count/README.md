# Word count plugin

A minimal, real NovaMind plugin used by the documentation and the tests.

## Try it

1. **Settings → Extensions → Plugins → Install** and choose this folder. It installs as
   *unverified* because it has no signature — that is expected for the example.
2. Enable plugins, then run **Tools → Word count: count** and approve the action.
3. In an automation, the step appears as `plugin.word_count.count`.

## How the protocol works

NovaMind writes one JSON request to stdin and reads one JSON object from stdout:

```json
{"apiVersion": 1, "tool": "count", "args": {"path": "C:/.../notes.txt"}, "permissions": ["files.read"]}
{"ok": true, "summary": "120 words, 8 lines, 812 characters.", "data": {"words": 120}}
```

* The entry command must be `python`, `node` or `powershell`.
* Arguments declared with `"kind": "path"` are resolved inside your approved folders before
  they are passed. Other argument kinds are `text`, `number` and `bool`.
* The process runs in the plugin folder with stdin closed after the request, a timeout
  (`timeoutSecs`, default 60, max 300) and output capped at 1 MB.
* Every run is approval-gated and audited. Permissions are a declared contract shown at
  approval time; they are not an OS sandbox.

## Signing a plugin

Signatures use Ed25519 over the **exact bytes** of `plugin.json`:

```bash
openssl genpkey -algorithm ED25519 -out private.pem
openssl pkeyutl -sign -rawin -inkey private.pem -in plugin.json > plugin.json.sig
base64 -w0 plugin.json.sig > plugin.json.sig.b64 && mv plugin.json.sig.b64 plugin.json.sig

# public key, base64 (32 bytes)
openssl pkey -in private.pem -pubout -outform DER | tail -c 32 | base64 -w0
```

Paste the public key into **Settings → Extensions → Trusted signing keys**, then install the
plugin with `plugin.json.sig` next to the manifest. The plugin shows as *verified*.

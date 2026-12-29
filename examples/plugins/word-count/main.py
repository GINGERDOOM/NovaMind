"""NovaMind example plugin.

Protocol: one JSON request on stdin, one JSON response on stdout.

    in   {"apiVersion":1,"tool":"count","args":{"path":"..."},"permissions":["files.read"]}
    out  {"ok":true,"summary":"...","data":{...}}

NovaMind starts this process with the plugin folder as the working directory.
It is not a sandbox: the process runs with your user's rights. The only thing
NovaMind enforces is that declared `path` arguments resolve inside a folder you
have approved.
"""

import json
import sys


def main() -> int:
    try:
        request = json.load(sys.stdin)
    except Exception as exc:  # noqa: BLE001 - report a protocol error, not a traceback
        print(json.dumps({"ok": False, "summary": f"Invalid request: {exc}"}))
        return 0

    if request.get("apiVersion") != 1:
        print(json.dumps({"ok": False, "summary": "This plugin only speaks API version 1."}))
        return 0

    tool = request.get("tool")
    args = request.get("args") or {}
    if tool != "count":
        print(json.dumps({"ok": False, "summary": f"Unknown tool: {tool}"}))
        return 0

    path = args.get("path")
    if not isinstance(path, str) or not path:
        print(json.dumps({"ok": False, "summary": "A path is required."}))
        return 0

    try:
        with open(path, "r", encoding="utf-8", errors="replace") as handle:
            text = handle.read()
    except OSError as exc:
        print(json.dumps({"ok": False, "summary": f"Could not read the file: {exc}"}))
        return 0

    words = len(text.split())
    lines = text.count("\n") + (1 if text and not text.endswith("\n") else 0)
    print(
        json.dumps(
            {
                "ok": True,
                "summary": f"{words} words, {lines} lines, {len(text)} characters.",
                "data": {"words": words, "lines": lines, "characters": len(text)},
            }
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

import { useCallback, useEffect, useState } from "react";
import { call, errorMessage, pickFiles, pickFolder } from "../lib/api";
import { formatDateTime } from "../lib/format";
import { useApp } from "../state/AppProvider";
import { Icon } from "../components/Icon";
import { Empty, RiskBadge } from "../components/ui";
import { Modal } from "../components/Modal";
import type { Note, ScriptEntry, ToolInfo, ToolOutcome } from "../lib/types";

type Tab = "tools" | "notes" | "scripts";

export function ToolsView() {
  const { toast, dataVersion, reveal, refreshApprovals } = useApp();
  const [tab, setTab] = useState<Tab>("tools");
  const [tools, setTools] = useState<ToolInfo[]>([]);
  const [activeTool, setActiveTool] = useState<ToolInfo | null>(null);
  const [args, setArgs] = useState<Record<string, string | number>>({});
  const [running, setRunning] = useState(false);
  const [output, setOutput] = useState<{ tool: string; outcome: ToolOutcome } | null>(null);

  const [notes, setNotes] = useState<Note[]>([]);
  const [noteEditor, setNoteEditor] = useState<{ id?: string; title: string; body: string } | null>(null);
  const [noteFilter, setNoteFilter] = useState("");

  const [scripts, setScripts] = useState<ScriptEntry[]>([]);
  const [scriptForm, setScriptForm] = useState<{ name: string; interpreter: string; path: string; args: string } | null>(null);

  const load = useCallback(async () => {
    try {
      const [catalog, noteList, scriptList] = await Promise.all([
        call<ToolInfo[]>("tools_catalog"),
        call<Note[]>("notes_list", { query: null }),
        call<ScriptEntry[]>("scripts_list"),
      ]);
      setTools(catalog);
      setNotes(noteList);
      setScripts(scriptList);
    } catch (error) {
      toast("error", errorMessage(error));
    }
  }, [toast]);

  useEffect(() => {
    void load();
  }, [load, dataVersion]);

  const openTool = (tool: ToolInfo) => {
    setActiveTool(tool);
    const initial: Record<string, string | number> = {};
    for (const arg of tool.args) {
      if (arg.kind === "number") initial[arg.name] = 8;
      else initial[arg.name] = "";
    }
    setArgs(initial);
  };

  const runTool = async () => {
    if (!activeTool) return;
    setRunning(true);
    try {
      const payload: Record<string, unknown> = {};
      for (const arg of activeTool.args) {
        const value = args[arg.name];
        if (arg.kind === "number") payload[arg.name] = Number(value || 0);
        else if (typeof value === "string" && value.trim() !== "") payload[arg.name] = value.trim();
      }
      const outcome = await call<ToolOutcome>("tool_run", { tool: activeTool.name, args: payload });
      if (outcome.needsApproval) {
        toast("info", "Paused for approval. Confirm the action to continue.");
        setActiveTool(null);
        await refreshApprovals();
        return;
      }
      setOutput({ tool: activeTool.name, outcome });
      setActiveTool(null);
      await load();
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      setRunning(false);
    }
  };

  const saveNote = async () => {
    if (!noteEditor) return;
    try {
      if (noteEditor.id) {
        await call("note_update", { id: noteEditor.id, title: noteEditor.title, body: noteEditor.body });
      } else {
        await call("note_create", { title: noteEditor.title, body: noteEditor.body });
      }
      setNoteEditor(null);
      await load();
      toast("ok", "Note saved.");
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const addScript = async () => {
    if (!scriptForm) return;
    try {
      await call("scripts_add", {
        name: scriptForm.name,
        interpreter: scriptForm.interpreter,
        path: scriptForm.path,
        args: scriptForm.args.split("\n").map((line) => line.trim()).filter(Boolean),
      });
      setScriptForm(null);
      await load();
      toast("ok", "Script registered. Every run still needs approval.");
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const filteredNotes = notes.filter((note) => {
    const needle = noteFilter.trim().toLowerCase();
    if (!needle) return true;
    return note.title.toLowerCase().includes(needle) || note.body.toLowerCase().includes(needle);
  });

  const dataPreview = (data: unknown): string => {
    if (data && typeof data === "object") {
      const record = data as Record<string, unknown>;
      for (const key of ["content", "text", "summary"]) {
        if (typeof record[key] === "string") return record[key] as string;
      }
    }
    return JSON.stringify(data, null, 2);
  };

  return (
    <div className="view tools-view">
      <div className="tabs" role="tablist">
        {(["tools", "notes", "scripts"] as Tab[]).map((value) => (
          <button
            key={value}
            type="button"
            role="tab"
            aria-selected={tab === value}
            className={`tab${tab === value ? " active" : ""}`}
            onClick={() => setTab(value)}
          >
            {value === "tools" ? "Tools" : value === "notes" ? `Notes (${notes.length})` : `Scripts (${scripts.length})`}
          </button>
        ))}
      </div>

      {tab === "tools" && (
        <>
          <div className="tool-grid">
            {tools.map((tool) => (
              <article key={tool.name} className="card tool-card">
                <div className="row between">
                  <span className="tool-icon"><Icon name={tool.name.startsWith("fs.") ? "folder" : tool.name.startsWith("web") ? "globe" : tool.name.startsWith("script") ? "terminal" : "zap"} size={17} /></span>
                  <RiskBadge risk={tool.risk} />
                </div>
                <h3 className="tool-name">{tool.title}</h3>
                <p className="tool-desc">{tool.description}</p>
                <div className="tool-foot">
                  <span className="mono muted-2">{tool.name}</span>
                  <button
                    type="button"
                    className="btn sm"
                    disabled={!tool.available}
                    title={tool.unavailableReason ?? "Open"}
                    onClick={() => openTool(tool)}
                  >
                    Run
                  </button>
                </div>
                {!tool.available && tool.unavailableReason && (
                  <p className="field-hint" style={{ color: "var(--warn)" }}>{tool.unavailableReason}</p>
                )}
              </article>
            ))}
          </div>

          <section className="card pad">
            <div className="card-title"><Icon name="shield" size={16} /> How the permission gate works</div>
            <div className="policy-grid">
              <div>
                <RiskBadge risk="safe" />
                <p className="muted">Read-only actions run immediately. Nothing is modified.</p>
              </div>
              <div>
                <RiskBadge risk="approval" />
                <p className="muted">Writing, moving, deleting, zipping and scripts pause with a plain-language preview.</p>
              </div>
              <div>
                <RiskBadge risk="network" />
                <p className="muted">Fetching a page needs network access, and approval when triggered by an automation.</p>
              </div>
            </div>
            <p className="field-hint" style={{ marginTop: 12 }}>
              Approved actions are recorded in the audit log. Approvals expire after 15 minutes and are never reused.
            </p>
          </section>
        </>
      )}

      {tab === "notes" && (
        <section className="card">
          <div className="card-head">
            <span className="card-title"><Icon name="note" size={16} /> Notes</span>
            <div className="card-actions">
              <input
                className="input sm"
                style={{ width: 180 }}
                placeholder="Filter notes…"
                value={noteFilter}
                onChange={(event) => setNoteFilter(event.target.value)}
              />
              <button type="button" className="btn sm primary" onClick={() => setNoteEditor({ title: "", body: "" })}>
                <Icon name="plus" size={13} /> New note
              </button>
            </div>
          </div>
          {filteredNotes.length === 0 ? (
            <div className="card-body">
              <Empty icon="note" title="No notes" text="Notes are plain text, stored locally, and can be used as reference material in chat." />
            </div>
          ) : (
            <div className="list">
              {filteredNotes.map((note) => (
                <div className="list-row" key={note.id}>
                  <span className="row-main">
                    <button
                      type="button"
                      className="link-btn"
                      style={{ textAlign: "left" }}
                      onClick={() => setNoteEditor({ id: note.id, title: note.title, body: note.body })}
                    >
                      {note.title}
                    </button>
                    <span className="row-sub">{note.body.replace(/\s+/g, " ").slice(0, 120) || "Empty note"}</span>
                  </span>
                  <span className="row-meta">{formatDateTime(note.updatedAt)}</span>
                  <button
                    type="button"
                    className="icon-btn danger"
                    title="Delete note"
                    onClick={async () => {
                      await call("note_delete", { id: note.id }).catch(() => undefined);
                      await load();
                    }}
                  >
                    <Icon name="trash" size={14} />
                  </button>
                </div>
              ))}
            </div>
          )}
        </section>
      )}

      {tab === "scripts" && (
        <>
          <section className="card pad">
            <div className="row between wrap" style={{ gap: 12 }}>
              <div>
                <div className="card-title"><Icon name="terminal" size={16} /> Registered scripts</div>
                <p className="muted" style={{ fontSize: "0.83rem", marginTop: 5, maxWidth: "76ch" }}>
                  Only scripts you register here can run. NovaMind invokes the interpreter directly — no shell, no string
                  interpolation — with stdin closed, a 90 second limit, captured output and an approval prompt every time.
                </p>
              </div>
              <button type="button" className="btn primary" onClick={() => setScriptForm({ name: "", interpreter: "python", path: "", args: "" })}>
                <Icon name="plus" size={15} /> Register script
              </button>
            </div>
          </section>

          <section className="card">
            {scripts.length === 0 ? (
              <div className="card-body">
                <Empty
                  icon="terminal"
                  title="No scripts registered"
                  text="Registering a script does not run it. It only makes it available to the approval-gated script tool."
                />
              </div>
            ) : (
              <div className="list">
                {scripts.map((script) => (
                  <div className="list-row" key={script.id}>
                    <span className="doc-icon"><Icon name="terminal" size={14} /></span>
                    <span className="row-main">
                      <span className="row-title">{script.name}</span>
                      <span className="row-sub mono">{script.interpreter} · {script.path}</span>
                    </span>
                    <button
                      type="button"
                      className="btn sm"
                      onClick={async () => {
                        try {
                          const outcome = await call<ToolOutcome>("tool_run", {
                            tool: "script.run",
                            args: { script_id: script.id },
                          });
                          if (outcome.needsApproval) {
                            toast("info", "Approval requested.");
                            await refreshApprovals();
                          } else setOutput({ tool: "script.run", outcome });
                        } catch (error) {
                          toast("error", errorMessage(error));
                        }
                      }}
                    >
                      <Icon name="play" size={13} /> Run
                    </button>
                    <button type="button" className="icon-btn" title="Show in folder" onClick={() => void reveal(script.path)}>
                      <Icon name="folder" size={14} />
                    </button>
                    <button
                      type="button"
                      className="icon-btn danger"
                      title="Remove"
                      onClick={async () => {
                        await call("scripts_remove", { id: script.id }).catch(() => undefined);
                        await load();
                      }}
                    >
                      <Icon name="trash" size={14} />
                    </button>
                  </div>
                ))}
              </div>
            )}
          </section>
        </>
      )}

      {activeTool && (
        <Modal
          title={activeTool.title}
          subtitle={activeTool.description}
          onClose={() => setActiveTool(null)}
          footer={
            <>
              <button type="button" className="btn ghost" onClick={() => setActiveTool(null)}>Cancel</button>
              <button type="button" className="btn primary" onClick={() => void runTool()} disabled={running}>
                {running ? "Running…" : activeTool.risk === "approval" ? "Review and approve" : "Run"}
              </button>
            </>
          }
        >
          {activeTool.args.length === 0 ? (
            <p className="muted" style={{ fontSize: "0.86rem" }}>This tool needs no input.</p>
          ) : (
            activeTool.args.map((arg) => (
              <label className="field" key={arg.name}>
                <span className="field-label">
                  {arg.label}
                  {arg.required && <span style={{ color: "var(--danger)" }}>*</span>}
                </span>
                {arg.kind === "path" ? (
                  <div className="path-input">
                    <input
                      className="input"
                      value={String(args[arg.name] ?? "")}
                      placeholder={arg.placeholder ?? "Absolute path"}
                      onChange={(event) => setArgs((current) => ({ ...current, [arg.name]: event.target.value }))}
                    />
                    <button
                      type="button"
                      className="btn sm"
                      onClick={async () => {
                        const files = await pickFiles();
                        if (files[0]) setArgs((current) => ({ ...current, [arg.name]: files[0] }));
                      }}
                    >
                      File
                    </button>
                    <button
                      type="button"
                      className="btn sm"
                      onClick={async () => {
                        const folder = await pickFolder();
                        if (folder) setArgs((current) => ({ ...current, [arg.name]: folder }));
                      }}
                    >
                      Folder
                    </button>
                  </div>
                ) : arg.kind === "text" && (arg.name === "content" || arg.name === "paths") ? (
                  <textarea
                    className="textarea"
                    value={String(args[arg.name] ?? "")}
                    placeholder={arg.placeholder ?? ""}
                    onChange={(event) => setArgs((current) => ({ ...current, [arg.name]: event.target.value }))}
                  />
                ) : (
                  <input
                    className="input"
                    type={arg.kind === "number" ? "number" : "text"}
                    value={String(args[arg.name] ?? "")}
                    placeholder={arg.placeholder ?? ""}
                    onChange={(event) => setArgs((current) => ({ ...current, [arg.name]: event.target.value }))}
                  />
                )}
                {arg.placeholder && arg.kind !== "path" && <span className="field-hint">{arg.placeholder}</span>}
              </label>
            ))
          )}
          {activeTool.risk === "approval" && (
            <div className="callout warn">
              <Icon name="lock" size={15} />
              <span>This action changes something. You will see a preview and must approve it before it runs.</span>
            </div>
          )}
        </Modal>
      )}

      {output && (
        <Modal
          title={output.outcome.summary}
          subtitle={`Tool: ${output.tool}`}
          onClose={() => setOutput(null)}
          wide
          footer={<button type="button" className="btn" onClick={() => setOutput(null)}>Close</button>}
        >
          <pre className="result-pre">{dataPreview(output.outcome.data)}</pre>
        </Modal>
      )}

      {noteEditor && (
        <Modal
          title={noteEditor.id ? "Edit note" : "New note"}
          onClose={() => setNoteEditor(null)}
          wide
          footer={
            <>
              <button type="button" className="btn ghost" onClick={() => setNoteEditor(null)}>Cancel</button>
              <button type="button" className="btn primary" onClick={() => void saveNote()}>Save note</button>
            </>
          }
        >
          <label className="field">
            <span className="field-label">Title</span>
            <input
              className="input"
              value={noteEditor.title}
              onChange={(event) => setNoteEditor({ ...noteEditor, title: event.target.value })}
              placeholder="Untitled note"
            />
          </label>
          <label className="field">
            <span className="field-label">Body</span>
            <textarea
              className="textarea"
              style={{ minHeight: 260 }}
              value={noteEditor.body}
              onChange={(event) => setNoteEditor({ ...noteEditor, body: event.target.value })}
            />
          </label>
        </Modal>
      )}

      {scriptForm && (
        <Modal
          title="Register a script"
          subtitle="Registration does not grant execution rights. Each run needs approval."
          onClose={() => setScriptForm(null)}
          footer={
            <>
              <button type="button" className="btn ghost" onClick={() => setScriptForm(null)}>Cancel</button>
              <button type="button" className="btn primary" onClick={() => void addScript()}>Register</button>
            </>
          }
        >
          <label className="field">
            <span className="field-label">Name</span>
            <input
              className="input"
              value={scriptForm.name}
              onChange={(event) => setScriptForm({ ...scriptForm, name: event.target.value })}
              placeholder="Weekly report"
            />
          </label>
          <div className="grid-2">
            <label className="field">
              <span className="field-label">Interpreter</span>
              <select
                className="select"
                value={scriptForm.interpreter}
                onChange={(event) => setScriptForm({ ...scriptForm, interpreter: event.target.value })}
              >
                <option value="python">Python</option>
                <option value="node">Node.js</option>
                <option value="powershell">PowerShell</option>
              </select>
            </label>
            <label className="field">
              <span className="field-label">Script file</span>
              <div className="path-input">
                <input
                  className="input"
                  value={scriptForm.path}
                  placeholder="Inside an approved folder"
                  onChange={(event) => setScriptForm({ ...scriptForm, path: event.target.value })}
                />
                <button
                  type="button"
                  className="btn sm"
                  onClick={async () => {
                    const files = await pickFiles();
                    if (files[0]) setScriptForm({ ...scriptForm, path: files[0] });
                  }}
                >
                  Browse
                </button>
              </div>
            </label>
          </div>
          <label className="field">
            <span className="field-label">Default arguments (one per line)</span>
            <textarea
              className="textarea"
              style={{ minHeight: 70 }}
              value={scriptForm.args}
              onChange={(event) => setScriptForm({ ...scriptForm, args: event.target.value })}
            />
          </label>
          <div className="callout">
            <Icon name="alert" size={15} />
            <span>
              Scripts run with your user's permissions. NovaMind cannot sandbox them fully — only register code you trust.
            </span>
          </div>
        </Modal>
      )}
    </div>
  );
}

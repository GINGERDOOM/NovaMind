import { useCallback, useEffect, useMemo, useState } from "react";
import { call, errorMessage } from "../lib/api";
import { formatBytes, formatDateTime, greeting, relativeTime, truncate } from "../lib/format";
import { useApp } from "../state/AppProvider";
import { Composer } from "../components/Composer";
import { Icon } from "../components/Icon";
import { KeyValue, Meter } from "../components/ui";
import type { AuditEntry, Conversation, Task } from "../lib/types";

export function HomeView() {
  const {
    navigate,
    openConversation,
    sendChat,
    settings,
    providers,
    counts,
    stats,
    refreshCounts,
    activeModelLabel,
    activeModelLocal,
    dbBytes,
    libraryBytes,
    dataVersion,
    toast,
  } = useApp();
  const [draft, setDraft] = useState("");
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [audit, setAudit] = useState<AuditEntry[]>([]);
  const [busy, setBusy] = useState(false);
  const [quickTask, setQuickTask] = useState("");

  const load = useCallback(async () => {
    try {
      const [convs, taskList, entries] = await Promise.all([
        call<Conversation[]>("conversations_list"),
        call<Task[]>("tasks_list"),
        call<AuditEntry[]>("audit_list", { limit: 8 }),
      ]);
      setConversations(convs);
      setTasks(taskList);
      setAudit(entries);
    } catch (error) {
      toast("error", errorMessage(error));
    }
  }, [toast]);

  useEffect(() => {
    void load();
  }, [load, dataVersion]);

  const chatModel = useMemo(() => {
    const models = providers.flatMap((provider) => provider.models);
    return models.find((model) => model.kind === "chat") ?? null;
  }, [providers]);
  const hasModel = Boolean(chatModel) || settings.provider === "builtin";

  const startChat = async (text: string, attachments: string[]) => {
    setBusy(true);
    try {
      const conversation = await call<Conversation>("conversation_new", { title: null });
      openConversation(conversation.id);
      await sendChat(conversation.id, text, attachments);
      setDraft("");
    } catch {
      /* sendChat already surfaced the error */
    } finally {
      setBusy(false);
    }
  };

  const openTask = async (title: string) => {
    if (!title.trim()) return;
    try {
      await call("task_create", { input: { title: title.trim() } });
      setQuickTask("");
      await load();
      await refreshCounts();
      toast("ok", "Task added.");
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const openRecent = async (conversation: Conversation) => {
    openConversation(conversation.id);
  };

  const pendingTasks = tasks.filter((task) => task.status !== "done").slice(0, 4);
  const memPercent =
    stats && stats.memTotalBytes > 0 ? (stats.memUsedBytes / stats.memTotalBytes) * 100 : 0;
  const diskPercent =
    stats && stats.diskTotalBytes > 0 ? ((stats.diskTotalBytes - stats.diskFreeBytes) / stats.diskTotalBytes) * 100 : 0;

  return (
    <div className="view home">
      <section className="hero">
        <div className="hero-content">
          <span className="eyebrow">
            <span className="eyebrow-dot" />
            {greeting()}
          </span>
          <h2 className="hero-title">
            Your intelligence. Your machine. <span>Your freedom.</span>
          </h2>
          <p className="hero-sub">
            Chat, research with citations, a private document library, tasks and safe automation — in one app that runs
            on this computer.
          </p>
          <Composer
            value={draft}
            onChange={setDraft}
            onSend={startChat}
            placeholder="Ask anything, or describe something you want done…"
            autoFocus
            disabled={busy}
            quickActions={[
              { label: "Research", icon: "research", action: () => navigate("research") },
              { label: "Summarise", icon: "document", prompt: "Summarise the key points of: " },
              { label: "Create", icon: "sparkle", prompt: "Draft a concise plan for " },
              { label: "Organise", icon: "folder", action: () => navigate("tools") },
              { label: "Automate", icon: "automations", action: () => navigate("automations") },
            ]}
            hint={
              hasModel
                ? `${activeModelLocal ? "Local model" : "Cloud model"} · ${activeModelLabel} · your files stay on this device`
                : "No model connected yet — NovaMind still works offline with your library and tools."
            }
          />
          {!hasModel && (
            <div className="callout">
              <Icon name="zap" size={16} />
              <span>
                No model server answered. Start Ollama or LM Studio, then pick a model in Settings → Models.
              </span>
              <button type="button" className="link-btn" onClick={() => navigate("settings")}>
                Open settings
              </button>
            </div>
          )}
        </div>
      </section>

      <div className="quick-grid">
        <button type="button" className="quick-card" onClick={() => navigate("research")}>
          <span className="quick-icon"><Icon name="globe" size={19} /></span>
          <span className="quick-text">
            <strong>Search the web</strong>
            <span>Fetch sources and cite them</span>
          </span>
          <Icon name="chevronRight" size={15} className="quick-arrow" />
        </button>
        <button type="button" className="quick-card" onClick={() => navigate("knowledge")}>
          <span className="quick-icon"><Icon name="folder" size={19} /></span>
          <span className="quick-text">
            <strong>Manage files</strong>
            <span>Find, read and organise documents</span>
          </span>
          <Icon name="chevronRight" size={15} className="quick-arrow" />
        </button>
        <button type="button" className="quick-card" onClick={() => navigate("tasks")}>
          <span className="quick-icon"><Icon name="clock" size={19} /></span>
          <span className="quick-text">
            <strong>Set a reminder</strong>
            <span>Tasks, checklists and due dates</span>
          </span>
          <Icon name="chevronRight" size={15} className="quick-arrow" />
        </button>
        <button type="button" className="quick-card" onClick={() => navigate("tools")}>
          <span className="quick-icon"><Icon name="terminal" size={19} /></span>
          <span className="quick-text">
            <strong>Run a script</strong>
            <span>Approved, sandboxed, logged</span>
          </span>
          <Icon name="chevronRight" size={15} className="quick-arrow" />
        </button>
      </div>

      <div className="split">
        <div className="stack">
          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="chat" size={16} /> Recent conversations</span>
              <button type="button" className="link-btn" onClick={() => openConversation(null)}>
                New chat
              </button>
            </div>
            {conversations.length === 0 ? (
              <div className="card-body">
                <p className="muted" style={{ fontSize: "0.84rem" }}>
                  No conversations yet. Ask something above and it will appear here.
                </p>
              </div>
            ) : (
              <div className="list">
                {conversations.slice(0, 4).map((conversation) => (
                  <button key={conversation.id} type="button" className="list-row" onClick={() => void openRecent(conversation)}>
                    <span className="row-main" style={{ textAlign: "left" }}>
                      <span className="row-title">{conversation.title}</span>
                      <span className="row-sub">{conversation.preview || "No messages yet"}</span>
                    </span>
                    <span className="row-meta">{relativeTime(conversation.updatedAt)}</span>
                  </button>
                ))}
              </div>
            )}
          </section>

          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="tasks" size={16} /> Open tasks</span>
              <button type="button" className="link-btn" onClick={() => navigate("tasks")}>
                All tasks
              </button>
            </div>
            <div className="card-body stack" style={{ gap: 12 }}>
              <div className="quick-add">
                <input
                  className="input"
                  placeholder="Add a task and press Enter…"
                  value={quickTask}
                  onChange={(event) => setQuickTask(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") void openTask(quickTask);
                  }}
                />
                <button type="button" className="btn sm" onClick={() => void openTask(quickTask)} disabled={!quickTask.trim()}>
                  <Icon name="plus" size={14} /> Add
                </button>
              </div>
              {pendingTasks.length === 0 ? (
                <p className="muted" style={{ fontSize: "0.83rem" }}>Nothing open. Enjoy the quiet.</p>
              ) : (
                <div className="list" style={{ margin: "0 -18px -16px" }}>
                  {pendingTasks.map((task) => (
                    <div key={task.id} className="list-row">
                      <span className={`priority-dot ${task.priority}`} title={`${task.priority} priority`} />
                      <span className="row-main">
                        <span className="row-title">{task.title}</span>
                        <span className="row-sub">
                          {task.dueAt ? `Due ${formatDateTime(task.dueAt)}` : "No due date"}
                        </span>
                      </span>
                      <button
                        type="button"
                        className="icon-btn"
                        title="Mark done"
                        onClick={async () => {
                          await call("task_update", { id: task.id, patch: { status: "done" } }).catch(() => undefined);
                          await load();
                          await refreshCounts();
                        }}
                      >
                        <Icon name="check" size={15} />
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </section>
        </div>

        <div className="stack">
          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="cpu" size={16} /> This machine</span>
              <button type="button" className="icon-btn" title="Refresh" onClick={() => void load()}>
                <Icon name="refresh" size={14} />
              </button>
            </div>
            <div className="card-body stack" style={{ gap: 11 }}>
              <KeyValue label="Model">
                <span className={`chip ${activeModelLocal ? "ok" : "cloud"}`} style={{ height: 22 }}>
                  <span className="dot" /> {activeModelLabel}
                </span>
              </KeyValue>
              <KeyValue label="Privacy">
                {settings.privacyMode === "strict" ? "Strict (local only)" : settings.privacyMode === "guarded" ? "Guarded" : "Open"}
              </KeyValue>
              <KeyValue label="Network">{settings.allowNetwork ? "Allowed for research" : "Offline"}</KeyValue>
              <div className="divider" />
              <div>
                <div className="row between" style={{ fontSize: "0.78rem", marginBottom: 5 }}>
                  <span className="muted-2">Memory</span>
                  <span className="muted">
                    {stats ? `${formatBytes(stats.memUsedBytes)} of ${formatBytes(stats.memTotalBytes)}` : "—"}
                  </span>
                </div>
                <Meter value={memPercent} max={100} tone={memPercent > 88 ? "danger" : memPercent > 70 ? "warn" : "accent"} />
              </div>
              <div>
                <div className="row between" style={{ fontSize: "0.78rem", marginBottom: 5 }}>
                  <span className="muted-2">Disk</span>
                  <span className="muted">{stats ? `${formatBytes(stats.diskFreeBytes)} free` : "—"}</span>
                </div>
                <Meter value={diskPercent} max={100} tone={diskPercent > 92 ? "danger" : "accent"} />
              </div>
              <div className="divider" />
              <KeyValue label="Library">{formatBytes(libraryBytes)} · {counts.documents} docs</KeyValue>
              <KeyValue label="Database">{formatBytes(dbBytes)}</KeyValue>
              <KeyValue label="Processes">{stats ? stats.processCount : "—"}</KeyValue>
            </div>
          </section>

          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="shield" size={16} /> Recent activity</span>
              <button type="button" className="link-btn" onClick={() => navigate("settings")}>
                Audit log
              </button>
            </div>
            <div className="card-body">
              {audit.length === 0 ? (
                <p className="muted" style={{ fontSize: "0.83rem" }}>
                  Nothing yet. Tool calls, approvals and model requests are recorded here.
                </p>
              ) : (
                <div className="activity">
                  {audit.slice(0, 6).map((entry) => (
                    <div key={entry.id} className="activity-row">
                      <span className={`activity-dot ${entry.decision}`} />
                      <div className="grow">
                        <div className="activity-title">{truncate(entry.summary, 68)}</div>
                        <div className="activity-meta">
                          {entry.kind} · {relativeTime(entry.at)}
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </section>
        </div>
      </div>

      {counts.automations === 0 && (
        <section className="card pad">
          <div className="row between wrap" style={{ gap: 14 }}>
            <div>
              <div className="card-title"><Icon name="automations" size={16} /> Let NovaMind handle the repetitive part</div>
              <p className="muted" style={{ fontSize: "0.83rem", marginTop: 5, maxWidth: "70ch" }}>
                Schedule a daily brief, archive a folder, or run an approved script on a timer. Every risky step pauses
                for your approval and leaves an audit entry.
              </p>
            </div>
            <button type="button" className="btn subtle" onClick={() => navigate("automations")}>
              <Icon name="plus" size={15} /> Create an automation
            </button>
          </div>
        </section>
      )}
    </div>
  );
}

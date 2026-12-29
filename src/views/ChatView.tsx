import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { call, errorMessage, pickSavePath } from "../lib/api";
import { formatDuration, formatTime, relativeTime, sourceKindLabel } from "../lib/format";
import { Markdown } from "../lib/markdown";
import { useApp } from "../state/AppProvider";
import { Composer } from "../components/Composer";
import { Icon } from "../components/Icon";
import { Modal } from "../components/Modal";
import type { Conversation, ConversationDetail, Message, Project, SourceRef } from "../lib/types";

const starterPrompts = [
  { title: "Summarise a document", prompt: "Summarise the key points of the document I attach, and list anything unclear.", icon: "document" as const },
  { title: "Explain an error", prompt: "Explain this error message and how to fix it:\n\n", icon: "terminal" as const },
  { title: "Plan my week", prompt: "Help me plan my week. I have these commitments: ", icon: "clock" as const },
  { title: "Compare options", prompt: "Compare the options for ", icon: "filter" as const },
];

function SourceList({ sources, onOpen }: { sources: SourceRef[]; onOpen: (url: string) => void }) {
  if (!sources.length) return null;
  return (
    <div className="sources">
      <div className="sources-head">
        <Icon name="link" size={13} /> {sources.length === 1 ? "Source" : `${sources.length} sources`}
      </div>
      {sources.map((source, index) => (
        <div key={`${source.title}-${index}`} className="source-row">
          <span className="source-index">{index + 1}</span>
          <div className="grow">
            <div className="source-title">{source.title}</div>
            <div className="source-meta">
              <span>{source.publisher}</span>
              {source.published && <span>· {source.published}</span>}
              {!source.url && <span>· {sourceKindLabel(source.kind)}</span>}
            </div>
          </div>
          {source.url ? (
            <button type="button" className="icon-btn" title="Open in browser" onClick={() => onOpen(source.url)}>
              <Icon name="external" size={14} />
            </button>
          ) : (
            <span className="badge document">local</span>
          )}
        </div>
      ))}
    </div>
  );
}

export function ChatView() {
  const {
    activeConversationId,
    openConversation,
    sendChat,
    cancelChat,
    streaming,
    chatVersion,
    dataVersion,
    toast,
    openLink,
    settings,
    activeModelLabel,
    activeModelLocal,
    refreshCounts,
  } = useApp();

  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [detail, setDetail] = useState<ConversationDetail | null>(null);
  const [draft, setDraft] = useState("");
  const [filter, setFilter] = useState("");
  const [loading, setLoading] = useState(false);
  const [renameOpen, setRenameOpen] = useState(false);
  const [renameValue, setRenameValue] = useState("");
  const [deleteTarget, setDeleteTarget] = useState<Conversation | null>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [projectFilter, setProjectFilter] = useState("all");
  const [projectDialog, setProjectDialog] = useState<"new" | "manage" | null>(null);
  const [projectName, setProjectName] = useState("");
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const threadRef = useRef<HTMLDivElement>(null);
  const initialised = useRef(false);

  const loadConversations = useCallback(async () => {
    try {
      const list = await call<Conversation[]>("conversations_list");
      setConversations(list);
      return list;
    } catch (error) {
      toast("error", errorMessage(error));
      return [];
    }
  }, [toast]);

  const loadProjects = useCallback(async () => {
    try {
      setProjects(await call<Project[]>("projects_list"));
    } catch {
      /* projects are an organisational aid; ignore transient failures */
    }
  }, []);

  const loadDetail = useCallback(
    async (id: string) => {
      setLoading(true);
      try {
        const data = await call<ConversationDetail>("conversation_get", { id });
        setDetail(data);
      } catch (error) {
        toast("error", errorMessage(error));
        setDetail(null);
      } finally {
        setLoading(false);
      }
    },
    [toast],
  );

  useEffect(() => {
    void loadConversations().then((list) => {
      if (!initialised.current) {
        initialised.current = true;
        if (!activeConversationId && list.length > 0) openConversation(list[0].id);
      }
    });
  }, [loadConversations, chatVersion, dataVersion, activeConversationId, openConversation]);

  useEffect(() => {
    if (activeConversationId) void loadDetail(activeConversationId);
    else setDetail(null);
  }, [activeConversationId, loadDetail, chatVersion]);

  useEffect(() => {
    void loadProjects();
  }, [loadProjects, dataVersion, chatVersion]);

  useEffect(() => {
    const node = threadRef.current;
    if (!node) return;
    node.scrollTop = node.scrollHeight;
  }, [detail, streaming?.text]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "n") {
        event.preventDefault();
        openConversation(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [openConversation]);

  const selected = useMemo(
    () => conversations.find((conversation) => conversation.id === activeConversationId) ?? null,
    [conversations, activeConversationId],
  );

  const filtered = useMemo(() => {
    const inProject =
      projectFilter === "all"
        ? conversations
        : conversations.filter((conversation) => conversation.projectId === projectFilter);
    const needle = filter.trim().toLowerCase();
    if (!needle) return inProject;
    return inProject.filter(
      (conversation) =>
        conversation.title.toLowerCase().includes(needle) || conversation.preview.toLowerCase().includes(needle),
    );
  }, [conversations, filter, projectFilter]);

  const isStreamingHere = streaming?.conversationId === activeConversationId;

  const send = async (text: string, attachments: string[]) => {
    let id = activeConversationId;
    if (!id) {
      const conversation = await call<Conversation>("conversation_new", { title: null });
      id = conversation.id;
      openConversation(id);
      setDetail({ conversation, messages: [] });
      if (projectFilter !== "all") {
        await call("conversation_set_project", { id, projectId: projectFilter }).catch(() => undefined);
      }
      await loadConversations();
    }
    await sendChat(id, text, attachments);
    setDraft("");
    await refreshCounts();
  };

  const deleteConversation = async (conversation: Conversation) => {
    try {
      await call("conversation_delete", { id: conversation.id });
      setDeleteTarget(null);
      if (conversation.id === activeConversationId) openConversation(null);
      await loadConversations();
      toast("ok", "Conversation deleted.");
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const rename = async () => {
    if (!selected) return;
    try {
      await call("conversation_rename", { id: selected.id, title: renameValue });
      setRenameOpen(false);
      await loadConversations();
      if (activeConversationId) await loadDetail(activeConversationId);
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const exportMarkdown = async (mode: "copy" | "save") => {
    if (!selected) return;
    try {
      const markdown = await call<string>("conversation_export", { id: selected.id });
      if (mode === "copy") {
        await navigator.clipboard.writeText(markdown);
        toast("ok", "Conversation copied as Markdown.");
        return;
      }
      const path = await pickSavePath(`${selected.title.replace(/[^\w\- ]+/g, "").slice(0, 60) || "conversation"}.md`, [
        { name: "Markdown", extensions: ["md"] },
      ]);
      if (!path) return;
      await call("conversation_export_to", { id: selected.id, path });
      toast("ok", "Saved to disk.");
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const saveProject = async () => {
    if (!projectName.trim()) return;
    try {
      if (renamingId) {
        await call("project_rename", { id: renamingId, name: projectName.trim() });
      } else {
        await call("project_create", { name: projectName.trim() });
      }
      setProjectName("");
      setRenamingId(null);
      await loadProjects();
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const removeProject = async (project: Project) => {
    try {
      await call("project_delete", { id: project.id });
      if (projectFilter === project.id) setProjectFilter("all");
      await loadProjects();
      await loadConversations();
      if (activeConversationId) await loadDetail(activeConversationId);
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const messages: Message[] = detail?.messages ?? [];

  return (
    <div className="chat-layout">
      <aside className="chat-list">
        <div className="chat-list-head">
          <button type="button" className="btn primary sm" onClick={() => openConversation(null)}>
            <Icon name="plus" size={14} /> New chat
          </button>
          <div className="search-field">
            <Icon name="search" size={14} />
            <input
              value={filter}
              onChange={(event) => setFilter(event.target.value)}
              placeholder="Search conversations"
              aria-label="Search conversations"
            />
          </div>
          <div className="project-row">
            <button
              type="button"
              className={`chip${projectFilter === "all" ? " info" : ""}`}
              onClick={() => setProjectFilter("all")}
            >
              All
            </button>
            {projects.map((project) => (
              <button
                key={project.id}
                type="button"
                className={`chip${projectFilter === project.id ? " info" : ""}`}
                title={`${project.conversationCount} conversation(s)`}
                onClick={() => setProjectFilter(project.id)}
              >
                <Icon name="folder" size={11} /> {project.name}
              </button>
            ))}
            <button
              type="button"
              className="icon-btn"
              title="Projects"
              onClick={() => setProjectDialog("manage")}
            >
              <Icon name="settings" size={13} />
            </button>
          </div>
        </div>
        <div className="chat-list-scroll">
          {filtered.length === 0 && <p className="chat-list-empty">No conversations yet.</p>}
          {filtered.map((conversation) => (
            <div
              key={conversation.id}
              className={`chat-item${conversation.id === activeConversationId ? " active" : ""}`}
              role="button"
              tabIndex={0}
              onClick={() => openConversation(conversation.id)}
              onKeyDown={(event) => {
                if (event.key === "Enter") openConversation(conversation.id);
              }}
            >
              <div className="chat-item-main">
                <div className="chat-item-title">
                  {conversation.pinned && <Icon name="check" size={11} />}
                  {conversation.title}
                </div>
                <div className="chat-item-preview">{conversation.preview || "Empty conversation"}</div>
              </div>
              <div className="chat-item-meta">
                <span>{relativeTime(conversation.updatedAt)}</span>
                <div className="chat-item-actions">
                  <button
                    type="button"
                    className="icon-btn"
                    title={conversation.pinned ? "Unpin" : "Pin"}
                    onClick={async (event) => {
                      event.stopPropagation();
                      await call("conversation_pin", { id: conversation.id, pinned: !conversation.pinned }).catch(() => undefined);
                      await loadConversations();
                    }}
                  >
                    <Icon name={conversation.pinned ? "check" : "note"} size={13} />
                  </button>
                  <button
                    type="button"
                    className="icon-btn danger"
                    title="Delete"
                    onClick={(event) => {
                      event.stopPropagation();
                      setDeleteTarget(conversation);
                    }}
                  >
                    <Icon name="trash" size={13} />
                  </button>
                </div>
              </div>
            </div>
          ))}
        </div>
      </aside>

      <section className="chat-main">
        <header className="chat-head">
          <div className="grow">
            <h2 className="chat-title">{selected?.title ?? "New chat"}</h2>
            <p className="chat-sub">
              {selected ? `${messages.length} messages · ${relativeTime(selected.updatedAt)}` : "Nothing here leaves this machine."}
            </p>
          </div>
          <div className="row">
            {selected && (
              <select
                className="select sm"
                style={{ width: 140 }}
                value={selected.projectId ?? ""}
                title="Project"
                aria-label="Project"
                onChange={async (event) => {
                  await call("conversation_set_project", {
                    id: selected.id,
                    projectId: event.target.value || null,
                  }).catch((error) => toast("error", errorMessage(error)));
                  await loadConversations();
                  await loadProjects();
                  await loadDetail(selected.id);
                }}
              >
                <option value="">No project</option>
                {projects.map((project) => (
                  <option key={project.id} value={project.id}>
                    {project.name}
                  </option>
                ))}
              </select>
            )}
            <span className={`chip ${activeModelLocal ? "ok" : "cloud"}`}>
              <span className="dot" /> {activeModelLabel}
            </span>
            {selected && (
              <>
                <button type="button" className="icon-btn" title="Rename" onClick={() => { setRenameValue(selected.title); setRenameOpen(true); }}>
                  <Icon name="edit" size={15} />
                </button>
                <button type="button" className="icon-btn" title="Copy as Markdown" onClick={() => void exportMarkdown("copy")}>
                  <Icon name="copy" size={15} />
                </button>
                <button type="button" className="icon-btn" title="Save as Markdown" onClick={() => void exportMarkdown("save")}>
                  <Icon name="download" size={15} />
                </button>
              </>
            )}
          </div>
        </header>

        <div className="thread" ref={threadRef}>
          {!selected && messages.length === 0 ? (
            <div className="chat-welcome">
              <span className="chat-welcome-mark">
                <Icon name="sparkle" size={22} />
              </span>
              <h2>Start a conversation</h2>
              <p>
                {activeModelLocal
                  ? "Responses are generated by a model on this machine. Your history stays in a local database."
                  : "A cloud model is selected, so this conversation will be sent to the provider you configured."}
              </p>
              <div className="starter-grid">
                {starterPrompts.map((starter) => (
                  <button
                    key={starter.title}
                    type="button"
                    className="starter"
                    onClick={() => setDraft(starter.prompt)}
                  >
                    <Icon name={starter.icon} size={16} />
                    <span>{starter.title}</span>
                  </button>
                ))}
              </div>
            </div>
          ) : (
            <div className="thread-inner">
              {messages.map((message) => (
                <article key={message.id} className={`msg ${message.role}`}>
                  {message.role === "assistant" && (
                    <span className="avatar">
                      <Icon name="sparkle" size={14} />
                    </span>
                  )}
                  <div className="msg-col">
                    <div className={`msg-bubble${message.meta?.error ? " errored" : ""}`}>
                      {message.role === "user" ? (
                        <div className="user-text">{message.content}</div>
                      ) : (
                        <Markdown text={message.content} onOpenLink={openLink} />
                      )}
                    </div>
                    {message.role === "assistant" && (
                      <>
                        <SourceList sources={message.meta?.sources ?? []} onOpen={openLink} />
                        <div className="msg-meta">
                          {message.meta?.model && <span>{message.meta.model}</span>}
                          {message.meta?.provider && <span>· {message.meta.provider}</span>}
                          {message.meta?.local === false && <span className="cloud-flag">· cloud</span>}
                          {typeof message.meta?.elapsedMs === "number" && <span>· {formatDuration(message.meta.elapsedMs)}</span>}
                          {message.meta?.tokens ? <span>· ~{message.meta.tokens} tokens</span> : null}
                          <span>· {formatTime(message.createdAt)}</span>
                          {message.meta?.usedKnowledge && <span>· used your library</span>}
                          <button
                            type="button"
                            className="icon-btn"
                            title="Copy message"
                            onClick={async () => {
                              await navigator.clipboard.writeText(message.content).catch(() => undefined);
                              toast("ok", "Copied.");
                            }}
                          >
                            <Icon name="copy" size={12} />
                          </button>
                          {settings.speakReplies && (
                            <button
                              type="button"
                              className="icon-btn"
                              title="Read aloud (local system voice)"
                              onClick={() => {
                                if (!("speechSynthesis" in window)) {
                                  toast("error", "This webview has no speech synthesis.");
                                  return;
                                }
                                window.speechSynthesis.cancel();
                                const utterance = new SpeechSynthesisUtterance(
                                  message.content.replace(/[#*_`>\[\]]/g, " "),
                                );
                                utterance.rate = 1.02;
                                window.speechSynthesis.speak(utterance);
                              }}
                            >
                              <Icon name="eye" size={12} />
                            </button>
                          )}
                        </div>
                      </>
                    )}
                  </div>
                </article>
              ))}

              {isStreamingHere && (
                <article className="msg assistant">
                  <span className="avatar"><Icon name="sparkle" size={14} /></span>
                  <div className="msg-col">
                    <div className="msg-bubble streaming">
                      {streaming && streaming.thinking && (
                        <details className="thinking" open={!streaming.text}>
                          <summary>
                            <span className="spinner" /> Thinking…
                          </summary>
                          <div className="thinking-text">{streaming.thinking}</div>
                        </details>
                      )}
                      {streaming && streaming.text ? (
                        <Markdown text={streaming.text} onOpenLink={openLink} />
                      ) : (
                        !streaming?.thinking && <span className="typing"><span /><span /><span /></span>
                      )}
                    </div>
                    <div className="msg-meta">
                      <span>{settings.chatModel || activeModelLabel}</span>
                      <span>· generating…</span>
                    </div>
                  </div>
                </article>
              )}

              {loading && !isStreamingHere && <div className="thread-loading"><span className="spinner" /></div>}
            </div>
          )}
        </div>

        <div className="chat-composer">
          <Composer
            value={draft}
            onChange={setDraft}
            onSend={send}
            onStop={() => void cancelChat()}
            streaming={Boolean(isStreamingHere)}
            placeholder="Message NovaMind… (Shift+Enter for a new line)"
            quickActions={[
              { label: "Research", icon: "research", action: () => setDraft("Research this for me and cite sources: ") },
              { label: "Summarise", icon: "document", action: () => setDraft("Summarise this concisely: ") },
              { label: "Create", icon: "sparkle", action: () => setDraft("Draft a plan for ") },
              { label: "Organise", icon: "folder", action: () => setDraft("Suggest how to organise these files: ") },
              { label: "Automate", icon: "automations", action: () => setDraft("Turn this into a repeatable automation: ") },
            ]}
          />
        </div>
      </section>

      {projectDialog && (
        <Modal
          title="Projects"
          subtitle="Group conversations by topic or client. Projects are just folders — nothing leaves this machine."
          onClose={() => setProjectDialog(null)}
          footer={
            <button type="button" className="btn" onClick={() => setProjectDialog(null)}>
              Done
            </button>
          }
        >
          <div className="quick-add">
            <input
              className="input"
              placeholder={renamingId ? "New name" : "New project name"}
              value={projectName}
              onChange={(event) => setProjectName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void saveProject();
                if (event.key === "Escape") {
                  setRenamingId(null);
                  setProjectName("");
                }
              }}
            />
            <button
              type="button"
              className="btn primary"
              disabled={!projectName.trim()}
              onClick={() => void saveProject()}
            >
              {renamingId ? "Rename" : "Create"}
            </button>
          </div>
          <div className="list">
            {projects.map((project) => (
              <div className="list-row" key={project.id}>
                <span className="row-main">
                  <span className="row-title">{project.name}</span>
                  <span className="row-sub">{project.conversationCount} conversation(s)</span>
                </span>
                <button
                  type="button"
                  className="icon-btn"
                  title="Rename project"
                  onClick={() => {
                    setRenamingId(project.id);
                    setProjectName(project.name);
                  }}
                >
                  <Icon name="edit" size={14} />
                </button>
                <button
                  type="button"
                  className="icon-btn danger"
                  title="Delete project"
                  onClick={() => void removeProject(project)}
                >
                  <Icon name="trash" size={14} />
                </button>
              </div>
            ))}
            {projects.length === 0 && (
              <p className="field-hint" style={{ padding: "10px 4px" }}>
                No projects yet. Conversations stay unfiled until you add them.
              </p>
            )}
          </div>
        </Modal>
      )}

      {renameOpen && selected && (
        <Modal
          title="Rename conversation"
          onClose={() => setRenameOpen(false)}
          footer={
            <>
              <button type="button" className="btn ghost" onClick={() => setRenameOpen(false)}>Cancel</button>
              <button type="button" className="btn primary" onClick={() => void rename()}>Save</button>
            </>
          }
        >
          <label className="field">
            <span className="field-label">Name</span>
            <input
              className="input"
              value={renameValue}
              onChange={(event) => setRenameValue(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void rename();
              }}
            />
          </label>
        </Modal>
      )}

      {deleteTarget && (
        <Modal
          title="Delete this conversation?"
          subtitle="Messages and metadata are removed from the local database."
          onClose={() => setDeleteTarget(null)}
          footer={
            <>
              <button type="button" className="btn ghost" onClick={() => setDeleteTarget(null)}>Keep it</button>
              <button type="button" className="btn danger" onClick={() => void deleteConversation(deleteTarget)}>
                <Icon name="trash" size={15} /> Delete
              </button>
            </>
          }
        >
          <p className="muted" style={{ fontSize: "0.86rem" }}>
            “{deleteTarget.title}” and its {deleteTarget.messageCount} message(s) will be permanently removed. This cannot
            be undone.
          </p>
        </Modal>
      )}

    </div>
  );
}

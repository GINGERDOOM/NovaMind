import { useEffect } from "react";
import { Sidebar } from "./components/Sidebar";
import { TitleBar } from "./components/TitleBar";
import { ApprovalModal } from "./components/ApprovalModal";
import { Toasts } from "./components/Modal";
import { Logo } from "./components/Logo";
import { Icon } from "./components/Icon";
import { useApp } from "./state/AppProvider";
import { HomeView } from "./views/HomeView";
import { ChatView } from "./views/ChatView";
import { ResearchView } from "./views/ResearchView";
import { TasksView } from "./views/TasksView";
import { AutomationsView } from "./views/AutomationsView";
import { KnowledgeView } from "./views/KnowledgeView";
import { ToolsView } from "./views/ToolsView";
import { SettingsView } from "./views/SettingsView";
import { call, isTauri } from "./lib/api";
import type { Section } from "./lib/types";

const meta: Record<Section, { title: string; subtitle: string; icon: "home" | "chat" | "research" | "tasks" | "automations" | "knowledge" | "tools" | "settings" }> = {
  home: {
    title: "Home",
    subtitle: "Chat, research, files and tasks — all running on this machine.",
    icon: "home",
  },
  chat: {
    title: "Chat",
    subtitle: "Conversations are stored in a local database, never on a server.",
    icon: "chat",
  },
  research: {
    title: "Research",
    subtitle: "Fetched sources, honest citations, and no invented links.",
    icon: "research",
  },
  tasks: {
    title: "Tasks",
    subtitle: "Your plan, your checklists, your reminders.",
    icon: "tasks",
  },
  automations: {
    title: "Automations",
    subtitle: "Repeating work that pauses for approval before it changes anything.",
    icon: "automations",
  },
  knowledge: {
    title: "Knowledge",
    subtitle: "Documents indexed on this device with keyword and semantic search.",
    icon: "knowledge",
  },
  tools: {
    title: "Tools",
    subtitle: "Read, organise and summarise — with a permission gate on anything risky.",
    icon: "tools",
  },
  settings: {
    title: "Settings",
    subtitle: "Models, privacy, permissions, appearance and storage.",
    icon: "settings",
  },
};

const shortcutOrder: Section[] = [
  "home",
  "chat",
  "research",
  "tasks",
  "automations",
  "knowledge",
  "tools",
  "settings",
];

export default function App() {
  const { ready, fatal, section, navigate, settings, activeModelLabel, activeModelLocal, approvals, counts } = useApp();

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.altKey || event.ctrlKey || event.metaKey) return;
      const index = Number.parseInt(event.key, 10);
      if (index >= 1 && index <= shortcutOrder.length) {
        event.preventDefault();
        navigate(shortcutOrder[index - 1]);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [navigate]);

  if (!isTauri()) {
    return (
      <div className="boot-screen">
        <Logo size={72} />
        <h1 className="boot-title">NovaMind runs as a desktop app</h1>
        <p className="boot-text">
          You are looking at the interface in a browser preview, where the local engine is not available. Start the
          desktop build with <code className="md-code">npm run app:dev</code> to use chat, research, the knowledge base and
          automation.
        </p>
      </div>
    );
  }

  if (!ready) {
    return (
      <div className="boot-screen">
        <Logo size={64} />
        <div className="row" style={{ marginTop: 18 }}>
          <span className="spinner" />
          <span className="muted">Opening your local workspace…</span>
        </div>
      </div>
    );
  }

  if (fatal) {
    return (
      <div className="boot-screen">
        <Logo size={64} />
        <h1 className="boot-title">NovaMind could not start</h1>
        <p className="boot-text">{fatal}</p>
        <div className="row">
          <button type="button" className="btn" onClick={() => window.location.reload()}>
            <Icon name="refresh" size={15} /> Try again
          </button>
          <button
            type="button"
            className="btn ghost"
            onClick={() => void call("window_close").catch(() => undefined)}
          >
            Close
          </button>
        </div>
      </div>
    );
  }

  const current = meta[section];

  return (
    <div className="app-shell">
      <TitleBar />
      <div className="app-body">
        <Sidebar />
        <main className="main">
          <header className="main-header">
            <div>
              <h1 className="main-title">
                <Icon name={current.icon} size={20} style={{ marginRight: 9, verticalAlign: "-3px", color: "var(--accent)" }} />
                {current.title}
              </h1>
              <p className="main-sub">{current.subtitle}</p>
            </div>
            <div className="header-chips">
              {approvals.length > 0 && (
                <span className="chip warn">
                  <Icon name="lock" size={12} />
                  {approvals.length} approval{approvals.length > 1 ? "s" : ""} waiting
                </span>
              )}
              {counts.tasksOpen > 0 && section !== "tasks" && (
                <button type="button" className="chip" onClick={() => navigate("tasks")} title="Open tasks">
                  <Icon name="tasks" size={12} />
                  {counts.tasksOpen} open
                </button>
              )}
              <button
                type="button"
                className={`chip ${activeModelLocal ? "ok" : "cloud"}`}
                onClick={() => navigate("settings")}
                title="Model settings"
              >
                <span className="dot" />
                {activeModelLabel}
              </button>
              <button
                type="button"
                className={`chip ${settings.privacyMode === "strict" ? "ok" : settings.privacyMode === "open" ? "warn" : ""}`}
                onClick={() => navigate("settings")}
                title="Privacy settings"
              >
                <Icon name="shield" size={12} />
                {settings.privacyMode}
              </button>
              <button
                type="button"
                className={`chip ${settings.allowNetwork ? "warn" : "ok"}`}
                onClick={() => navigate("settings")}
                title="Network access"
              >
                <Icon name={settings.allowNetwork ? "globe" : "lock"} size={12} />
                {settings.allowNetwork ? "online" : "offline"}
              </button>
            </div>
          </header>
          <div className={`main-content${section === "chat" ? " flush" : ""}`}>
            {section === "home" && <HomeView />}
            {section === "chat" && <ChatView />}
            {section === "research" && <ResearchView />}
            {section === "tasks" && <TasksView />}
            {section === "automations" && <AutomationsView />}
            {section === "knowledge" && <KnowledgeView />}
            {section === "tools" && <ToolsView />}
            {section === "settings" && <SettingsView />}
          </div>
        </main>
      </div>
      <ApprovalModal />
      <Toasts />
    </div>
  );
}

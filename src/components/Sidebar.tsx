import { Icon, type IconName } from "./Icon";
import { useApp } from "../state/AppProvider";
import type { Section } from "../lib/types";
import { Logo } from "./Logo";

const items: { id: Section; label: string; icon: IconName }[] = [
  { id: "home", label: "Home", icon: "home" },
  { id: "chat", label: "Chat", icon: "chat" },
  { id: "research", label: "Research", icon: "research" },
  { id: "tasks", label: "Tasks", icon: "tasks" },
  { id: "automations", label: "Automations", icon: "automations" },
  { id: "knowledge", label: "Knowledge", icon: "knowledge" },
  { id: "tools", label: "Tools", icon: "tools" },
  { id: "settings", label: "Settings", icon: "settings" },
];

export function Sidebar() {
  const { section, navigate, counts, settings, approvals, streaming, appVersion, activeModelLabel } = useApp();
  const badges: Partial<Record<Section, number>> = {
    tasks: counts.tasksOpen,
    automations: approvals.length,
  };

  return (
    <aside className="sidebar">
      <div className="brand">
        <Logo size={38} className="brand-mark" />
        <div className="brand-text">
          <span className="brand-name">NovaMind</span>
          <span className="brand-tag">Private AI assistant</span>
        </div>
      </div>

      <nav className="nav" aria-label="Sections">
        {items.map((item) => {
          const badge = badges[item.id] ?? 0;
          const isChatStreaming = item.id === "chat" && streaming;
          return (
            <button
              key={item.id}
              type="button"
              className={`nav-item${section === item.id ? " active" : ""}`}
              aria-current={section === item.id ? "page" : undefined}
              onClick={() => navigate(item.id)}
              title={item.label}
            >
              <Icon name={item.icon} />
              <span className="nav-label">{item.label}</span>
              {badge > 0 && (
                <span className={`nav-badge${item.id === "automations" ? " warn" : ""}`}>{badge}</span>
              )}
              {isChatStreaming && <span className="nav-badge" aria-label="Replying">…</span>}
            </button>
          );
        })}
      </nav>

      <div className="sidebar-footer">
        <div className="privacy-card">
          <div className="row">
            <Icon name="shield" size={15} />
            <span>
              {settings.privacyMode === "strict"
                ? "Strict privacy"
                : settings.privacyMode === "guarded"
                  ? "Guarded privacy"
                  : "Open"}
            </span>
          </div>
          <p>
            {settings.privacyMode === "strict"
              ? "Cloud models are refused. Only local models and your own files."
              : settings.privacyMode === "guarded"
                ? "Secrets are redacted before any cloud request. Cloud stays off unless you enable it."
                : "No redaction. Only use this if you trust every service you connect."}
          </p>
          <span className={`chip ${settings.allowNetwork ? "warn" : "ok"}`}>
            <span className="dot" />
            {settings.allowNetwork ? "Network allowed" : "Offline"}
          </span>
        </div>
        <div className="sidebar-meta">
          <span>v{appVersion}</span>
          <span className="nowrap" title={activeModelLabel}>
            {activeModelLabel.length > 16 ? `${activeModelLabel.slice(0, 15)}…` : activeModelLabel}
          </span>
        </div>
      </div>
    </aside>
  );
}

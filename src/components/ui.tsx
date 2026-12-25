import type { ReactNode } from "react";
import { Icon, type IconName } from "./Icon";

export function Empty({
  icon = "sparkle",
  title,
  text,
  action,
}: {
  icon?: IconName;
  title: string;
  text: string;
  action?: ReactNode;
}) {
  return (
    <div className="empty">
      <span className="empty-icon">
        <Icon name={icon} size={20} />
      </span>
      <div className="empty-title">{title}</div>
      <p className="empty-text">{text}</p>
      {action}
    </div>
  );
}

export function Spinner({ label }: { label?: string }) {
  return (
    <span className="row" style={{ gap: 8 }}>
      <span className="spinner" />
      {label && <span className="muted">{label}</span>}
    </span>
  );
}

export function Meter({ value, max, tone = "accent" }: { value: number; max: number; tone?: "accent" | "warn" | "danger" }) {
  const percent = max > 0 ? Math.min(100, Math.round((value / max) * 100)) : 0;
  const color =
    tone === "danger" ? "linear-gradient(90deg,#fb7185,#f43f5e)" : tone === "warn" ? "linear-gradient(90deg,#fbbf24,#f59e0b)" : undefined;
  return (
    <div className="progress" role="progressbar" aria-valuenow={percent} aria-valuemin={0} aria-valuemax={100}>
      <div className="progress-bar" style={{ width: `${percent}%`, backgroundImage: color }} />
    </div>
  );
}

export function KeyValue({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="row between" style={{ gap: 16, fontSize: "0.82rem" }}>
      <span className="muted-2">{label}</span>
      <span className="nowrap" style={{ color: "var(--text-soft)", fontWeight: 550 }}>
        {children}
      </span>
    </div>
  );
}

export function RiskBadge({ risk }: { risk: "safe" | "approval" | "network" }) {
  if (risk === "approval") {
    return (
      <span className="badge" style={{ color: "#fcd34d", borderColor: "rgba(251,191,36,.35)", background: "rgba(251,191,36,.08)" }}>
        <Icon name="lock" size={11} /> Needs approval
      </span>
    );
  }
  if (risk === "network") {
    return (
      <span className="badge" style={{ color: "#7dd3fc", borderColor: "rgba(56,189,248,.35)", background: "rgba(56,189,248,.08)" }}>
        <Icon name="globe" size={11} /> Network
      </span>
    );
  }
  return (
    <span className="badge" style={{ color: "#86efac", borderColor: "rgba(74,222,128,.3)", background: "rgba(74,222,128,.07)" }}>
      <Icon name="check" size={11} /> Read-only
    </span>
  );
}

import { useEffect, useState } from "react";
import { call } from "../lib/api";
import { Icon } from "../components/Icon";
import { Logo } from "../components/Logo";
import { useApp } from "../state/AppProvider";

export function TitleBar() {
  const { activeModelLabel, settings, activeModelLocal, streaming } = useApp();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    const onDoubleClick = (event: MouseEvent) => {
      if ((event.target as HTMLElement)?.closest("[data-tauri-drag-region]")) {
        void call<boolean>("window_toggle_maximize").then(setMaximized).catch(() => undefined);
      }
    };
    window.addEventListener("dblclick", onDoubleClick);
    return () => window.removeEventListener("dblclick", onDoubleClick);
  }, []);

  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="titlebar-left" data-tauri-drag-region>
        <span className="brand-mini" data-tauri-drag-region>
          <Logo size={16} />
          NovaMind
        </span>
        <span className="dot-sep" />
        <span>{streaming ? "Generating…" : activeModelLabel}</span>
        <span className="dot-sep" />
        <span style={{ color: activeModelLocal ? "var(--ok)" : "var(--warn)" }}>
          {activeModelLocal ? "on this device" : "cloud"}
        </span>
        {settings.privacyMode === "strict" && (
          <>
            <span className="dot-sep" />
            <span style={{ color: "var(--accent)" }}>strict</span>
          </>
        )}
      </div>
      <div className="window-controls">
        <button
          type="button"
          aria-label="Minimise"
          title="Minimise"
          onClick={() => void call("window_minimize").catch(() => undefined)}
        >
          <Icon name="minimize" size={14} />
        </button>
        <button
          type="button"
          aria-label={maximized ? "Restore" : "Maximise"}
          title={maximized ? "Restore" : "Maximise"}
          onClick={() =>
            void call<boolean>("window_toggle_maximize")
              .then(setMaximized)
              .catch(() => undefined)
          }
        >
          <Icon name={maximized ? "copy" : "maximize"} size={13} />
        </button>
        <button
          type="button"
          className="close"
          aria-label="Close"
          title="Close"
          onClick={() => void call("window_close").catch(() => undefined)}
        >
          <Icon name="close" size={14} />
        </button>
      </div>
    </header>
  );
}

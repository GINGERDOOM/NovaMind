import { useEffect, useRef, useState } from "react";
import { Icon, type IconName } from "./Icon";
import { pickFiles } from "../lib/api";
import { useApp } from "../state/AppProvider";

export interface QuickAction {
  label: string;
  icon: IconName;
  prompt?: string;
  action?: () => void;
}

interface ComposerProps {
  value: string;
  onChange: (value: string) => void;
  onSend: (text: string, attachments: string[]) => void | Promise<void>;
  onStop?: () => void;
  streaming?: boolean;
  placeholder?: string;
  autoFocus?: boolean;
  quickActions?: QuickAction[];
  hint?: string;
  disabled?: boolean;
}

export function Composer({
  value,
  onChange,
  onSend,
  onStop,
  streaming = false,
  placeholder = "Ask NovaMind anything…",
  autoFocus,
  quickActions,
  hint,
  disabled,
}: ComposerProps) {
  const { activeModelLabel, activeModelLocal, settings } = useApp();
  const [attachments, setAttachments] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const textarea = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (autoFocus) textarea.current?.focus();
  }, [autoFocus]);

  useEffect(() => {
    const element = textarea.current;
    if (!element) return;
    element.style.height = "auto";
    element.style.height = `${Math.min(element.scrollHeight, 220)}px`;
  }, [value]);

  const submit = async () => {
    const text = value.trim();
    if ((!text && attachments.length === 0) || busy || streaming) return;
    setBusy(true);
    try {
      await onSend(text, attachments);
      setAttachments([]);
      onChange("");
    } finally {
      setBusy(false);
    }
  };

  const attach = async () => {
    const files = await pickFiles();
    if (files.length) setAttachments((current) => [...new Set([...current, ...files])].slice(0, 6));
  };

  const canSend = (value.trim().length > 0 || attachments.length > 0) && !streaming && !disabled;

  return (
    <div className="composer">
      {quickActions && quickActions.length > 0 && (
        <div className="composer-quick">
          {quickActions.map((action) => (
            <button
              key={action.label}
              type="button"
              className="quick-chip"
              onClick={() => {
                if (action.action) action.action();
                else if (action.prompt) {
                  onChange(action.prompt);
                  textarea.current?.focus();
                }
              }}
            >
              <Icon name={action.icon} size={14} />
              {action.label}
            </button>
          ))}
        </div>
      )}
      <div className={`composer-box${streaming ? " busy" : ""}`}>
        <textarea
          ref={textarea}
          className="composer-input"
          value={value}
          rows={1}
          placeholder={placeholder}
          onChange={(event) => onChange(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.shiftKey) {
              event.preventDefault();
              void submit();
            }
          }}
          aria-label="Message"
        />
        {attachments.length > 0 && (
          <div className="attachment-list">
            {attachments.map((path) => (
              <span className="attachment" key={path} title={path}>
                <Icon name="file" size={12} />
                <span>{path.split(/[\\/]/).pop()}</span>
                <button
                  type="button"
                  aria-label="Remove attachment"
                  onClick={() => setAttachments((current) => current.filter((item) => item !== path))}
                >
                  <Icon name="close" size={11} />
                </button>
              </span>
            ))}
          </div>
        )}
        <div className="composer-bar">
          <div className="composer-tools">
            <button type="button" className="icon-btn" onClick={attach} title="Attach a document" aria-label="Attach a document">
              <Icon name="attach" size={17} />
            </button>
            <span className={`chip ${activeModelLocal ? "ok" : "cloud"}`} title="Active model">
              <span className="dot" />
              {activeModelLabel}
            </span>
            {settings.useKnowledge && (
              <span className="chip" title="Relevant passages from your knowledge base are added to the context">
                <Icon name="knowledge" size={12} /> Library on
              </span>
            )}
          </div>
          {streaming ? (
            <button type="button" className="btn sm" onClick={onStop} title="Stop generating">
              <Icon name="stop" size={13} /> Stop
            </button>
          ) : (
            <button type="button" className="btn primary icon" onClick={() => void submit()} disabled={!canSend} aria-label="Send message">
              <Icon name="send" size={17} />
            </button>
          )}
        </div>
      </div>
      <p className="composer-hint">
        {hint ??
          (activeModelLocal
            ? "Local model · your messages stay in this app's database on this machine."
            : "Cloud model enabled · this conversation will be sent to the provider you configured.")}
      </p>
    </div>
  );
}

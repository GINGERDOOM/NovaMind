import { useState } from "react";
import { Modal } from "./Modal";
import { Icon } from "./Icon";
import { useApp } from "../state/AppProvider";
import { formatDateTime } from "../lib/format";

/**
 * Global approval gate. The backend always pauses risky actions and records a
 * pending approval; this dialog is the only way to let them continue.
 */
export function ApprovalModal() {
  const { approvals, approve, deny } = useApp();
  const [busy, setBusy] = useState<string | null>(null);
  const current = approvals[0];

  if (!current) return null;

  return (
    <Modal
      title="Approve this action?"
      subtitle={`${current.title}${approvals.length > 1 ? ` · ${approvals.length} requests waiting` : ""}`}
      onClose={() => undefined}
      footer={
        <>
          <button
            type="button"
            className="btn ghost"
            disabled={busy !== null}
            onClick={async () => {
              setBusy(current.id);
              await deny(current.id);
              setBusy(null);
            }}
          >
            Deny
          </button>
          <button
            type="button"
            className="btn primary"
            disabled={busy !== null}
            onClick={async () => {
              setBusy(current.id);
              try {
                await approve(current.id);
              } finally {
                setBusy(null);
              }
            }}
          >
            {busy === current.id ? "Running…" : "Approve and run"}
          </button>
        </>
      }
    >
      <div className="approval-note">
        <Icon name="shield" size={18} />
        <p>
          NovaMind paused before changing anything. Approving runs <strong>exactly this action, once</strong>. You can
          deny it and nothing will be touched.
        </p>
      </div>
      <pre className="approval-detail">{current.detail}</pre>
      <div className="row between muted-2" style={{ fontSize: "0.76rem" }}>
        <span>Requested {formatDateTime(current.createdAt)}</span>
        {current.expiresAt && <span>Expires {formatDateTime(current.expiresAt)}</span>}
      </div>
      <p className="field-hint">
        Approvals expire automatically. NovaMind never assumes “yes” for destructive, external or privileged actions.
      </p>
    </Modal>
  );
}

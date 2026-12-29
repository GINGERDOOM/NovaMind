import { useCallback, useEffect, useMemo, useState } from "react";
import { call, errorMessage, pickFiles, pickSavePath } from "../lib/api";
import { formatDateTime, relativeTime, triggerLabel } from "../lib/format";
import { useApp } from "../state/AppProvider";
import { Icon } from "../components/Icon";
import { Empty, RiskBadge } from "../components/ui";
import { Modal } from "../components/Modal";
import type { Automation, Run, Step, ToolInfo, Trigger } from "../lib/types";

interface Draft {
  id?: string;
  name: string;
  description: string;
  triggerKind: "manual" | "startup" | "interval" | "daily";
  intervalMinutes: number;
  dailyTime: string;
  steps: Step[];
  enabled: boolean;
}

const emptyDraft = (): Draft => ({
  name: "",
  description: "",
  triggerKind: "daily",
  intervalMinutes: 60,
  dailyTime: "08:30",
  steps: [],
  enabled: true,
});

function draftFrom(automation: Automation): Draft {
  const trigger = automation.trigger;
  return {
    id: automation.id,
    name: automation.name,
    description: automation.description,
    triggerKind: trigger.kind,
    intervalMinutes: trigger.kind === "interval" ? trigger.minutes : 60,
    dailyTime: trigger.kind === "daily" ? trigger.time : "08:30",
    steps: automation.steps.map((step) => ({
      ...step,
      retries: step.retries ?? 0,
      retryDelaySecs: step.retryDelaySecs ?? 0,
      when: step.when ?? null,
    })),
    enabled: automation.enabled,
  };
}

function toTrigger(draft: Draft): Trigger {
  switch (draft.triggerKind) {
    case "interval":
      return { kind: "interval", minutes: Math.max(1, Math.round(draft.intervalMinutes)) };
    case "daily":
      return { kind: "daily", time: draft.dailyTime || "08:30" };
    case "startup":
      return { kind: "startup" };
    default:
      return { kind: "manual" };
  }
}

function StepEditor({
  step,
  tools,
  onChange,
  onRemove,
  index,
}: {
  step: Step;
  tools: ToolInfo[];
  onChange: (step: Step) => void;
  onRemove: () => void;
  index: number;
}) {
  const tool = tools.find((entry) => entry.name === step.tool);
  const conditionKind = !step.when
    ? "none"
    : step.when.contains
      ? "contains"
      : step.when.equals
        ? "equals"
        : step.when.notEmpty
          ? "notEmpty"
          : "none";
  const conditionValue = step.when?.contains ?? step.when?.equals ?? "";
  const setCondition = (kind: string, value: string) => {
    const when =
      kind === "none"
        ? null
        : kind === "contains"
          ? { contains: value }
          : kind === "equals"
            ? { equals: value }
            : { notEmpty: true };
    onChange({ ...step, when });
  };
  return (
    <div className="step-editor">
      <div className="row between">
        <span className="step-index">{index + 1}</span>
        <div className="row" style={{ gap: 8 }}>
          {tool && <RiskBadge risk={tool.risk} />}
          <button type="button" className="icon-btn danger" onClick={onRemove} title="Remove step">
            <Icon name="trash" size={13} />
          </button>
        </div>
      </div>
      <div className="grid-2">
        <label className="field">
          <span className="field-label">Tool</span>
          <select
            className="select"
            value={step.tool}
            onChange={(event) => {
              const next = tools.find((entry) => entry.name === event.target.value);
              onChange({
                tool: event.target.value,
                label: next?.title ?? "",
                args: {},
                retries: step.retries ?? 0,
                retryDelaySecs: step.retryDelaySecs ?? 0,
              });
            }}
          >
            {tools.map((entry) => (
              <option key={entry.name} value={entry.name}>
                {entry.title}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span className="field-label">Step label</span>
          <input
            className="input"
            value={step.label}
            placeholder={tool?.title ?? "What this step does"}
            onChange={(event) => onChange({ ...step, label: event.target.value })}
          />
        </label>
      </div>
      <div className="step-options">
        <label className="field">
          <span className="field-label">Run only if previous step</span>
          <select
            className="select sm"
            value={conditionKind}
            onChange={(event) => setCondition(event.target.value, conditionValue)}
          >
            <option value="none">Always runs</option>
            <option value="contains">contains</option>
            <option value="equals">equals</option>
            <option value="notEmpty">produced any text</option>
          </select>
        </label>
        {(conditionKind === "contains" || conditionKind === "equals") && (
          <label className="field">
            <span className="field-label">Value</span>
            <input
              className="input sm"
              value={conditionValue}
              onChange={(event) => setCondition(conditionKind, event.target.value)}
              placeholder="text to match"
            />
          </label>
        )}
        <label className="field">
          <span className="field-label">Retries</span>
          <input
            className="input sm"
            type="number"
            min={0}
            max={5}
            value={step.retries}
            onChange={(event) => onChange({ ...step, retries: Number(event.target.value) })}
          />
        </label>
        <label className="field">
          <span className="field-label">Retry delay (s)</span>
          <input
            className="input sm"
            type="number"
            min={0}
            max={300}
            value={step.retryDelaySecs}
            onChange={(event) => onChange({ ...step, retryDelaySecs: Number(event.target.value) })}
          />
        </label>
      </div>
      {tool && tool.args.length > 0 && (
        <div className="step-args">
          {tool.args.map((argDef) => {
            const raw = step.args?.[argDef.name];
            const value = raw === undefined || raw === null ? "" : String(raw);
            return (
              <label className="field" key={argDef.name}>
                <span className="field-label">
                  {argDef.label}
                  {argDef.required && <span style={{ color: "var(--danger)" }}>*</span>}
                  {argDef.placeholder && <span className="muted-2" style={{ fontWeight: 400 }}>{argDef.placeholder}</span>}
                </span>
                {argDef.kind === "text" && argDef.name === "paths" ? (
                  <textarea
                    className="textarea"
                    style={{ minHeight: 60 }}
                    value={value}
                    onChange={(event) => onChange({ ...step, args: { ...step.args, [argDef.name]: event.target.value } })}
                    placeholder="One path per line"
                  />
                ) : argDef.kind === "number" ? (
                  <input
                    className="input"
                    type="number"
                    value={value}
                    onChange={(event) =>
                      onChange({ ...step, args: { ...step.args, [argDef.name]: Number(event.target.value) } })
                    }
                  />
                ) : (
                  <input
                    className="input"
                    value={value}
                    onChange={(event) => onChange({ ...step, args: { ...step.args, [argDef.name]: event.target.value } })}
                  />
                )}
              </label>
            );
          })}
        </div>
      )}
    </div>
  );
}

export function AutomationsView() {
  const { toast, dataVersion, refreshCounts, saveSettings, settings } = useApp();
  const [automations, setAutomations] = useState<Automation[]>([]);
  const [tools, setTools] = useState<ToolInfo[]>([]);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [preview, setPreview] = useState<{ automation: string; steps: { index: number; tool: string; label: string; risk: string; detail: string }[] } | null>(null);
  const [history, setHistory] = useState<{ automation: Automation; runs: Run[] } | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<Automation | null>(null);
  const [saving, setSaving] = useState(false);

  const load = useCallback(async () => {
    try {
      const [list, catalog] = await Promise.all([
        call<Automation[]>("automations_list"),
        call<ToolInfo[]>("tools_catalog"),
      ]);
      setAutomations(list);
      setTools(catalog);
    } catch (error) {
      toast("error", errorMessage(error));
    }
  }, [toast]);

  useEffect(() => {
    void load();
  }, [load, dataVersion]);

  const save = async () => {
    if (!draft) return;
    if (!draft.name.trim()) {
      toast("error", "Give the automation a name.");
      return;
    }
    if (draft.steps.length === 0) {
      toast("error", "Add at least one step.");
      return;
    }
    setSaving(true);
    try {
      const input = {
        name: draft.name.trim(),
        description: draft.description.trim(),
        trigger: toTrigger(draft),
        steps: draft.steps,
        enabled: draft.enabled,
      };
      if (draft.id) await call("automation_update", { id: draft.id, input });
      else await call("automation_create", { input });
      setDraft(null);
      await load();
      await refreshCounts();
      toast("ok", draft.id ? "Automation updated." : "Automation created.");
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      setSaving(false);
    }
  };

  const runNow = async (automation: Automation) => {
    try {
      await call("automation_run", { id: automation.id });
      toast("info", "Automation started. Risky steps will wait for approval.");
      await load();
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const showPreview = async (automation: Automation) => {
    try {
      const data = await call<typeof preview>("automation_preview", { id: automation.id });
      setPreview(data);
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const exportAutomations = async () => {
    const path = await pickSavePath("novamind-automations.json", [
      { name: "JSON", extensions: ["json"] },
    ]);
    if (!path) return;
    try {
      await call("automations_export_to", { path });
      toast("ok", "Automations exported.");
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const importAutomations = async () => {
    const files = await pickFiles();
    if (!files[0]) return;
    try {
      const created = await call<Automation[]>("automations_import_file", { path: files[0] });
      toast("ok", `Imported ${created.length} automation(s).`);
      await load();
      await refreshCounts();
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const cancelActive = async (automation: Automation) => {
    try {
      const cancelled = await call<boolean>("automation_cancel_active", { automationId: automation.id });
      toast(cancelled ? "info" : "error", cancelled ? "Cancellation requested." : "Nothing is running.");
      await load();
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const showHistory = async (automation: Automation) => {
    try {
      const runs = await call<Run[]>("runs_list", { automationId: automation.id, limit: 20 });
      setHistory({ automation, runs });
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const templates = useMemo(
    () => [
      {
        name: "Daily system brief",
        description: "Checks CPU, memory and disk every morning at 08:30.",
        trigger: { kind: "daily", time: "08:30" } as Trigger,
        steps: [{ tool: "system.stats", args: {}, label: "Check system health", retries: 0, retryDelaySecs: 0 }],
      },
      {
        name: "Hourly knowledge reindex check",
        description: "Adds a reminder to review the library if you have not in a while.",
        trigger: { kind: "interval", minutes: 240 } as Trigger,
        steps: [{ tool: "knowledge.search", args: { query: "summary", limit: 3 }, label: "Look for recent summaries", retries: 0, retryDelaySecs: 0 }],
      },
    ],
    [],
  );

  const applyTemplate = (template: (typeof templates)[number]) => {
    const base = emptyDraft();
    setDraft({
      ...base,
      name: template.name,
      description: template.description,
      triggerKind: template.trigger.kind as Draft["triggerKind"],
      dailyTime: template.trigger.kind === "daily" ? template.trigger.time : base.dailyTime,
      steps: template.steps,
    });
  };

  return (
    <div className="view automations">
      <section className="card pad">
        <div className="row between wrap" style={{ gap: 12 }}>
          <div>
            <div className="card-title"><Icon name="automations" size={16} /> Repeating work, with a brake</div>
            <p className="muted" style={{ fontSize: "0.83rem", marginTop: 5, maxWidth: "78ch" }}>
              Steps run in order and stop at the first failure. Anything that writes, moves, deletes, zips or runs a
              script pauses for your approval. Runs are logged in the audit trail.
            </p>
          </div>
          <div className="row">
            <button type="button" className="btn ghost sm" onClick={() => void exportAutomations()}>
              <Icon name="download" size={13} /> Export
            </button>
            <button type="button" className="btn ghost sm" onClick={() => void importAutomations()}>
              <Icon name="upload" size={13} /> Import
            </button>
            <label className="inline-field">
              <span>Concurrent runs</span>
              <select
                className="select sm"
                value={settings.automationConcurrency}
                onChange={(event) => void saveSettings({ automationConcurrency: Number(event.target.value) })}
              >
                {[1, 2, 3, 4].map((value) => (
                  <option key={value} value={value}>{value}</option>
                ))}
              </select>
            </label>
            <button type="button" className="btn primary" onClick={() => setDraft(emptyDraft())}>
              <Icon name="plus" size={15} /> New automation
            </button>
          </div>
        </div>
      </section>

      {automations.length === 0 ? (
        <section className="card pad">
          <Empty
            icon="automations"
            title="No automations yet"
            text="Start from a template, then adjust the trigger and steps. Nothing runs until you enable it."
          />
          <div className="template-grid">
            {templates.map((template) => (
              <button key={template.name} type="button" className="template" onClick={() => applyTemplate(template)}>
                <Icon name="zap" size={16} />
                <span>
                  <strong>{template.name}</strong>
                  <em>{template.description}</em>
                </span>
              </button>
            ))}
          </div>
        </section>
      ) : (
        <div className="automation-grid">
          {automations.map((automation) => (
            <article className="card automation-card" key={automation.id}>
              <div className="card-head">
                <div className="row" style={{ gap: 10, minWidth: 0 }}>
                  <span className={`status-orb${automation.awaitingApproval ? " warn" : automation.enabled ? " on" : ""}`} />
                  <div style={{ minWidth: 0 }}>
                    <div className="automation-name">{automation.name}</div>
                    <div className="row-meta">{triggerLabel(automation.trigger)}</div>
                  </div>
                </div>
                <button
                  type="button"
                  className="switch"
                  role="switch"
                  aria-checked={automation.enabled}
                  aria-label={automation.enabled ? "Disable automation" : "Enable automation"}
                  onClick={async () => {
                    await call("automation_toggle", { id: automation.id, enabled: !automation.enabled }).catch((error) =>
                      toast("error", errorMessage(error)),
                    );
                    await load();
                  }}
                />
              </div>
              <div className="card-body stack" style={{ gap: 10 }}>
                {automation.description && <p className="muted" style={{ fontSize: "0.82rem" }}>{automation.description}</p>}
                <div className="step-summary">
                  {automation.steps.map((step, index) => {
                    const tool = tools.find((entry) => entry.name === step.tool);
                    return (
                      <div className="step-summary-row" key={`${step.tool}-${index}`}>
                        <span className="step-index">{index + 1}</span>
                        <span className="grow">{step.label || tool?.title || step.tool}</span>
                        {tool && <span className={`mini-risk ${tool.risk}`} title={tool.risk}>{tool.risk}</span>}
                      </div>
                    );
                  })}
                </div>
                {automation.awaitingApproval && (
                  <div className="callout warn">
                    <Icon name="lock" size={15} />
                    <span className="grow">Paused — waiting for your approval to continue.</span>
                    <button type="button" className="btn sm ghost" onClick={() => void cancelActive(automation)}>
                      Cancel run
                    </button>
                  </div>
                )}
                <div className="row-meta" style={{ justifyContent: "space-between" }}>
                  <span>Last: {relativeTime(automation.lastRunAt)}</span>
                  <span>Next: {automation.nextRunAt ? formatDateTime(automation.nextRunAt) : "—"}</span>
                </div>
              </div>
              <div className="automation-actions">
                <button type="button" className="btn sm subtle" onClick={() => void runNow(automation)}>
                  <Icon name="play" size={13} /> Run now
                </button>
                <button type="button" className="btn sm ghost" onClick={() => void showPreview(automation)}>
                  <Icon name="eye" size={13} /> Preview
                </button>
                <button type="button" className="btn sm ghost" onClick={() => void showHistory(automation)}>
                  <Icon name="clock" size={13} /> History
                </button>
                <button type="button" className="icon-btn" title="Edit" onClick={() => setDraft(draftFrom(automation))}>
                  <Icon name="edit" size={14} />
                </button>
                <button type="button" className="icon-btn danger" title="Delete" onClick={() => setDeleteTarget(automation)}>
                  <Icon name="trash" size={14} />
                </button>
              </div>
            </article>
          ))}
        </div>
      )}

      {draft && (
        <Modal
          title={draft.id ? "Edit automation" : "New automation"}
          subtitle="Risky steps always ask before running, even here."
          onClose={() => setDraft(null)}
          wide
          footer={
            <>
              <button type="button" className="btn ghost" onClick={() => setDraft(null)}>Cancel</button>
              <button type="button" className="btn primary" onClick={() => void save()} disabled={saving}>
                {saving ? "Saving…" : draft.id ? "Save changes" : "Create automation"}
              </button>
            </>
          }
        >
          <div className="grid-2">
            <label className="field">
              <span className="field-label">Name</span>
              <input
                className="input"
                value={draft.name}
                onChange={(event) => setDraft({ ...draft, name: event.target.value })}
                placeholder="Morning brief"
              />
            </label>
            <label className="field">
              <span className="field-label">Enabled</span>
              <button
                type="button"
                className="switch"
                role="switch"
                aria-checked={draft.enabled}
                onClick={() => setDraft({ ...draft, enabled: !draft.enabled })}
              />
            </label>
          </div>
          <label className="field">
            <span className="field-label">Description</span>
            <input
              className="input"
              value={draft.description}
              onChange={(event) => setDraft({ ...draft, description: event.target.value })}
              placeholder="What this automation is for"
            />
          </label>
          <div className="grid-2">
            <label className="field">
              <span className="field-label">Trigger</span>
              <select
                className="select"
                value={draft.triggerKind}
                onChange={(event) => setDraft({ ...draft, triggerKind: event.target.value as Draft["triggerKind"] })}
              >
                <option value="manual">Manual only</option>
                <option value="daily">Every day</option>
                <option value="interval">Every N minutes</option>
                <option value="startup">When NovaMind starts</option>
              </select>
            </label>
            {draft.triggerKind === "daily" && (
              <label className="field">
                <span className="field-label">Time</span>
                <input
                  className="input"
                  type="time"
                  value={draft.dailyTime}
                  onChange={(event) => setDraft({ ...draft, dailyTime: event.target.value })}
                />
              </label>
            )}
            {draft.triggerKind === "interval" && (
              <label className="field">
                <span className="field-label">Minutes</span>
                <input
                  className="input"
                  type="number"
                  min={1}
                  value={draft.intervalMinutes}
                  onChange={(event) => setDraft({ ...draft, intervalMinutes: Number(event.target.value) })}
                />
              </label>
            )}
          </div>

          <div className="field">
            <span className="field-label">
              Steps
              <button
                type="button"
                className="btn sm subtle"
                onClick={() =>
                  setDraft({
                    ...draft,
                    steps: [
                      ...draft.steps,
                      { tool: tools[0]?.name ?? "system.stats", args: {}, label: "", retries: 0, retryDelaySecs: 0 },
                    ],
                  })
                }
              >
                <Icon name="plus" size={13} /> Add step
              </button>
            </span>
            <div className="step-list">
              {draft.steps.map((step, index) => (
                <StepEditor
                  key={index}
                  index={index}
                  step={step}
                  tools={tools.filter((tool) => tool.name !== "script.run" || tool.available || step.tool === "script.run")}
                  onChange={(next) => {
                    const steps = [...draft.steps];
                    steps[index] = next;
                    setDraft({ ...draft, steps });
                  }}
                  onRemove={() => setDraft({ ...draft, steps: draft.steps.filter((_, i) => i !== index) })}
                />
              ))}
              {draft.steps.length === 0 && (
                <p className="field-hint">No steps yet. Add the first one — it can be as simple as checking system health.</p>
              )}
            </div>
          </div>
        </Modal>
      )}

      {preview && (
        <Modal
          title={`Preview: ${preview.automation}`}
          subtitle="Exactly what will run, in order. Nothing is executed by a preview."
          onClose={() => setPreview(null)}
          footer={<button type="button" className="btn" onClick={() => setPreview(null)}>Close</button>}
        >
          <div className="preview-list">
            {preview.steps.map((step) => (
              <div className="preview-step" key={step.index}>
                <span className="step-index">{step.index + 1}</span>
                <div className="grow">
                  <div className="row between">
                    <strong style={{ fontSize: "0.86rem" }}>{step.label}</strong>
                    <RiskBadge risk={step.risk as "safe" | "approval" | "network"} />
                  </div>
                  <pre className="preview-detail">{step.detail}</pre>
                </div>
              </div>
            ))}
          </div>
        </Modal>
      )}

      {history && (
        <Modal
          title={`History: ${history.automation.name}`}
          subtitle="The 20 most recent runs, newest first."
          onClose={() => setHistory(null)}
          wide
          footer={<button type="button" className="btn" onClick={() => setHistory(null)}>Close</button>}
        >
          {history.runs.length === 0 ? (
            <p className="muted">No runs yet.</p>
          ) : (
            <div className="stack" style={{ gap: 12 }}>
              {history.runs.map((run) => (
                <div className="run-card" key={run.id}>
                  <div className="row between">
                    <span className={`badge ${run.status === "ok" ? "document" : run.status === "failed" ? "news" : ""}`}>
                      {run.status}
                    </span>
                    <span className="muted-2" style={{ fontSize: "0.76rem" }}>
                      {formatDateTime(run.startedAt)}
                    </span>
                  </div>
                  <div className="run-log">
                    {run.log.map((entry, index) => (
                      <div className="run-log-row" key={index}>
                        <span className={`activity-dot ${entry.status === "ok" ? "allowed" : entry.status === "failed" ? "error" : "pending"}`} />
                        <span className="run-step-label">{entry.label}</span>
                        <span className="run-step-detail">{entry.detail}</span>
                      </div>
                    ))}
                    {run.log.length === 0 && <span className="muted-2">No steps recorded.</span>}
                  </div>
                </div>
              ))}
            </div>
          )}
        </Modal>
      )}

      {deleteTarget && (
        <Modal
          title="Delete this automation?"
          onClose={() => setDeleteTarget(null)}
          footer={
            <>
              <button type="button" className="btn ghost" onClick={() => setDeleteTarget(null)}>Keep it</button>
              <button
                type="button"
                className="btn danger"
                onClick={async () => {
                  await call("automation_delete", { id: deleteTarget.id }).catch(() => undefined);
                  setDeleteTarget(null);
                  await load();
                  await refreshCounts();
                }}
              >
                Delete
              </button>
            </>
          }
        >
          <p className="muted" style={{ fontSize: "0.86rem" }}>
            “{deleteTarget.name}” and its run history will be removed. Scheduled runs will stop.
          </p>
        </Modal>
      )}
    </div>
  );
}

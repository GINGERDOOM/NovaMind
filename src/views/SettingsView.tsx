import { useCallback, useEffect, useMemo, useState } from "react";
import { call, errorMessage, pickFiles, pickFolder, pickSavePath } from "../lib/api";
import { formatBytes, formatDateTime, relativeTime } from "../lib/format";
import { useApp } from "../state/AppProvider";
import { Icon } from "../components/Icon";
import { KeyValue, Meter } from "../components/ui";
import { Modal } from "../components/Modal";
import type {
  AuditEntry,
  BackupRecord,
  BackupSummary,
  DataSummary,
  ModelInfo,
  PluginInfo,
  ScriptEntry,
} from "../lib/types";

type Tab = "models" | "privacy" | "permissions" | "appearance" | "storage" | "extensions";

const tabs: { id: Tab; label: string; icon: "cpu" | "shield" | "lock" | "sparkle" | "database" | "tools" }[] = [
  { id: "models", label: "Models", icon: "cpu" },
  { id: "privacy", label: "Privacy", icon: "shield" },
  { id: "permissions", label: "Permissions", icon: "lock" },
  { id: "appearance", label: "Appearance", icon: "sparkle" },
  { id: "storage", label: "Storage", icon: "database" },
  { id: "extensions", label: "Extensions", icon: "tools" },
];

function Toggle({ checked, onChange, label }: { checked: boolean; onChange: (value: boolean) => void; label: string }) {
  return (
    <button
      type="button"
      className="switch"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
    />
  );
}

function SettingRow({ title, description, children }: { title: string; description?: string; children: React.ReactNode }) {
  return (
    <div className="setting-row">
      <div className="setting-text">
        <div className="setting-title">{title}</div>
        {description && <p className="setting-desc">{description}</p>}
      </div>
      <div className="setting-control">{children}</div>
    </div>
  );
}

export function SettingsView() {
  const {
    settings,
    saveSettings,
    providers,
    refreshProviders,
    hasApiKey,
    keyStore,
    setApiKey,
    clearApiKey,
    toast,
    approvals,
    approve,
    deny,
    dataDir,
    dbBytes,
    libraryBytes,
    stats,
    reveal,
    bumpData,
  } = useApp();
  const [tab, setTab] = useState<Tab>("models");
  const [apiKeyDraft, setApiKeyDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [audit, setAudit] = useState<AuditEntry[]>([]);
  const [summary, setSummary] = useState<DataSummary | null>(null);
  const [passphrase, setPassphrase] = useState("");
  const [restorePassphrase, setRestorePassphrase] = useState("");
  const [lastBackup, setLastBackup] = useState<BackupSummary | null>(null);
  const [wipeOpen, setWipeOpen] = useState(false);
  const [wipeConfirm, setWipeConfirm] = useState("");
  const [restorePath, setRestorePath] = useState<string | null>(null);
  const [scripts, setScripts] = useState<ScriptEntry[]>([]);
  const [plugins, setPlugins] = useState<PluginInfo[]>([]);
  const [backups, setBackups] = useState<BackupRecord[]>([]);
  const [backupPass, setBackupPass] = useState<{ hasPassphrase: boolean; store: string } | null>(null);
  const [passphraseDraft, setPassphraseDraft] = useState("");
  const [trustedKeyDraft, setTrustedKeyDraft] = useState("");
  const [ocrInfo, setOcrInfo] = useState<{ tesseract: boolean; pdftoppm: boolean } | null>(null);
  const [scriptForm, setScriptForm] = useState<{ name: string; interpreter: string; path: string } | null>(null);

  const loadTabData = useCallback(async () => {
    try {
      if (tab === "privacy") setAudit(await call<AuditEntry[]>("audit_list", { limit: 40 }));
      if (tab === "storage") {
        const [data, history, pass] = await Promise.all([
          call<DataSummary>("data_summary"),
          call<BackupRecord[]>("backup_history", { limit: 20 }),
          call<{ hasPassphrase: boolean; store: string }>("backup_passphrase_status"),
        ]);
        setSummary(data);
        setBackups(history);
        setBackupPass(pass);
      }
      if (tab === "extensions") {
        const [scriptList, pluginList, ocr] = await Promise.all([
          call<ScriptEntry[]>("scripts_list"),
          call<PluginInfo[]>("plugins_list"),
          call<{ tesseract: boolean; pdftoppm: boolean }>("ocr_availability"),
        ]);
        setScripts(scriptList);
        setPlugins(pluginList);
        setOcrInfo(ocr);
      }
    } catch (error) {
      toast("error", errorMessage(error));
    }
  }, [tab, toast]);

  useEffect(() => {
    void loadTabData();
  }, [loadTabData]);

  const allModels = useMemo(() => {
    const list: (ModelInfo & { providerName: string })[] = [];
    for (const provider of providers) {
      for (const model of provider.models) {
        list.push({ ...model, providerName: provider.name });
      }
    }
    return list;
  }, [providers]);

  const chatModels = allModels.filter((model) => model.kind === "chat");
  const embedModels = allModels.filter((model) => model.kind === "embedding");
  const bestProvider = providers.find((provider) => provider.reachable && provider.models.length > 0);

  const saveBackupPassphrase = async () => {
    try {
      const result = await call<{ hasPassphrase: boolean; store: string }>("backup_set_passphrase", {
        passphrase: passphraseDraft || null,
      });
      setBackupPass(result);
      setPassphraseDraft("");
      toast("ok", result.hasPassphrase ? "Backup passphrase stored." : "Backup passphrase removed.");
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const runBackupNow = async () => {
    setBusy(true);
    try {
      const summary = await call<BackupSummary>("backup_run_now");
      setLastBackup(summary);
      setBackups(await call<BackupRecord[]>("backup_history", { limit: 20 }));
      toast("ok", "Encrypted backup created.");
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      setBusy(false);
    }
  };

  const installPlugin = async () => {
    const folder = await pickFolder();
    if (!folder) return;
    try {
      const plugin = await call<PluginInfo>("plugin_install", { path: folder });
      toast("ok", `Installed ${plugin.name} ${plugin.version}.`);
      setPlugins(await call<PluginInfo[]>("plugins_list"));
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const togglePlugin = async (plugin: PluginInfo) => {
    try {
      await call("plugin_enable", { id: plugin.id, enabled: !plugin.enabled });
      setPlugins(await call<PluginInfo[]>("plugins_list"));
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const removePlugin = async (plugin: PluginInfo) => {
    try {
      await call("plugin_remove", { id: plugin.id });
      setPlugins(await call<PluginInfo[]>("plugins_list"));
      toast("ok", `${plugin.name} removed.`);
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const verifyPlugins = async () => {
    try {
      setPlugins(await call<PluginInfo[]>("plugin_verify_all"));
      toast("ok", "Plugin signatures re-checked.");
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const addTrustedKey = async () => {
    const key = trustedKeyDraft.trim();
    if (!key) return;
    await saveSettings({ pluginTrustedKeys: [...settings.pluginTrustedKeys, key] });
    setTrustedKeyDraft("");
    toast("ok", "Key added. Verify plugins to re-check signatures.");
  };

  const removeTrustedKey = async (key: string) => {
    await saveSettings({ pluginTrustedKeys: settings.pluginTrustedKeys.filter((item) => item !== key) });
  };

  const createBackup = async (encrypted: boolean) => {
    setBusy(true);
    try {
      const result = await call<BackupSummary>("backup_create", {
        passphrase: encrypted ? passphrase : null,
        includeSettings: true,
      });
      setLastBackup(result);
      setPassphrase("");
      toast("ok", `Backup written to ${result.path}`);
      if (tab === "storage") setSummary(await call<DataSummary>("data_summary"));
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      setBusy(false);
    }
  };

  const saveBackupAs = async () => {
    const path = await pickSavePath("novamind-backup.nmb", [{ name: "NovaMind backup", extensions: ["nmb"] }]);
    if (!path) return;
    setBusy(true);
    try {
      const result = await call<BackupSummary>("backup_create_to", {
        path,
        passphrase: passphrase || null,
        includeSettings: true,
      });
      setLastBackup(result);
      setPassphrase("");
      toast("ok", "Backup saved.");
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      setBusy(false);
    }
  };

  const restore = async () => {
    if (!restorePath) return;
    setBusy(true);
    try {
      const result = await call<BackupSummary>("backup_restore", {
        path: restorePath,
        passphrase: restorePassphrase || null,
      });
      toast("ok", `Restored ${result.conversations} conversations and ${result.documents} documents.`);
      setRestorePath(null);
      setRestorePassphrase("");
      bumpData();
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      setBusy(false);
    }
  };

  const addRoot = async () => {
    const folder = await pickFolder();
    if (!folder) return;
    if (settings.roots.includes(folder)) {
      toast("info", "That folder is already approved.");
      return;
    }
    await saveSettings({ roots: [...settings.roots, folder] });
    toast("ok", "Folder approved. Tools can now work inside it.");
  };

  const memPercent = stats && stats.memTotalBytes > 0 ? (stats.memUsedBytes / stats.memTotalBytes) * 100 : 0;
  const appMem = stats ? stats.appMemBytes : 0;

  return (
    <div className="view settings">
      <div className="tabs" role="tablist">
        {tabs.map((entry) => (
          <button
            key={entry.id}
            type="button"
            role="tab"
            aria-selected={tab === entry.id}
            className={`tab${tab === entry.id ? " active" : ""}`}
            onClick={() => setTab(entry.id)}
          >
            <Icon name={entry.icon} size={14} /> {entry.label}
          </button>
        ))}
      </div>

      {tab === "models" && (
        <>
          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="cpu" size={16} /> Model provider</span>
              <button type="button" className="btn sm ghost" onClick={() => void refreshProviders(true)}>
                <Icon name="refresh" size={13} /> Re-scan
              </button>
            </div>
            <div className="card-body stack">
              <div className="choice-row">
                {(["auto", "ollama", "openai", "builtin"] as const).map((value) => (
                  <button
                    key={value}
                    type="button"
                    className={`choice${settings.provider === value ? " active" : ""}`}
                    onClick={() => void saveSettings({ provider: value })}
                  >
                    <strong>
                      {value === "auto"
                        ? "Automatic"
                        : value === "ollama"
                          ? "Ollama"
                          : value === "openai"
                            ? "OpenAI-compatible"
                            : "No model (offline)"}
                    </strong>
                    <span>
                      {value === "auto"
                        ? "Try local servers, fall back to the offline helper"
                        : value === "ollama"
                          ? "Local models via the Ollama daemon"
                          : value === "openai"
                            ? "LM Studio, llama.cpp, vLLM, Jan or cloud"
                            : "Extractive answers and tools only"}
                    </span>
                  </button>
                ))}
              </div>

              <div className="grid-2">
                <label className="field">
                  <span className="field-label">Ollama URL</span>
                  <input
                    className="input"
                    value={settings.ollamaUrl}
                    onChange={(event) => void saveSettings({ ollamaUrl: event.target.value })}
                    spellCheck={false}
                  />
                  <span className="field-hint">Default http://127.0.0.1:11434</span>
                </label>
                <label className="field">
                  <span className="field-label">OpenAI-compatible base URL</span>
                  <input
                    className="input"
                    value={settings.openaiBaseUrl}
                    onChange={(event) => void saveSettings({ openaiBaseUrl: event.target.value })}
                    spellCheck={false}
                  />
                  <span className="field-hint">LM Studio usually serves http://127.0.0.1:1234/v1</span>
                </label>
              </div>

              <div className="provider-list">
                {providers.map((provider) => (
                  <div key={provider.id} className="provider-row">
                    <span className={`status-orb${provider.reachable ? " on" : ""}`} />
                    <div className="grow">
                      <div className="row-title">{provider.name}</div>
                      <div className="row-sub mono">{provider.url}</div>
                    </div>
                    <div className="row" style={{ gap: 6 }}>
                      {provider.models.length > 0 && <span className="chip">{provider.models.length} models</span>}
                      {provider.requiresKey && (
                        <span className={`chip ${provider.hasKey ? "ok" : "warn"}`}>
                          {provider.hasKey ? "key stored" : "no key"}
                        </span>
                      )}
                      <span className={`chip ${provider.reachable ? "ok" : "warn"}`}>
                        {provider.reachable ? "reachable" : "offline"}
                      </span>
                    </div>
                  </div>
                ))}
              </div>
              {!bestProvider && (
                <div className="callout warn">
                  <Icon name="alert" size={15} />
                  <span>
                    No local model server answered. Start Ollama (<code className="md-code">ollama serve</code>) or LM
                    Studio's server, load a model, then re-scan. Chat still works in offline mode with extractive answers.
                  </span>
                </div>
              )}
            </div>
          </section>

          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="sparkle" size={16} /> Model choice</span>
            </div>
            <div className="card-body stack">
              <div className="grid-2">
                <label className="field">
                  <span className="field-label">Chat model</span>
                  <select
                    className="select"
                    value={settings.chatModel}
                    onChange={(event) => void saveSettings({ chatModel: event.target.value })}
                  >
                    <option value="">First available</option>
                    {chatModels.map((model) => (
                      <option key={`${model.providerName}-${model.id}`} value={model.id}>
                        {model.id} — {model.providerName}
                      </option>
                    ))}
                  </select>
                  <span className="field-hint">{chatModels.length} chat model(s) detected</span>
                </label>
                <label className="field">
                  <span className="field-label">Embedding model</span>
                  <select
                    className="select"
                    value={settings.embedModel}
                    onChange={(event) => void saveSettings({ embedModel: event.target.value })}
                  >
                    <option value="">Keyword search only</option>
                    {embedModels.map((model) => (
                      <option key={`${model.providerName}-${model.id}`} value={model.id}>
                        {model.id} — {model.providerName}
                      </option>
                    ))}
                  </select>
                  <span className="field-hint">Adds semantic ranking to the knowledge base</span>
                </label>
              </div>
              <div className="grid-2">
                <label className="field">
                  <span className="field-label">
                    Temperature
                    <span className="muted-2">{settings.temperature.toFixed(2)}</span>
                  </span>
                  <input
                    className="range"
                    type="range"
                    min={0}
                    max={1.5}
                    step={0.05}
                    value={settings.temperature}
                    onChange={(event) => void saveSettings({ temperature: Number(event.target.value) })}
                  />
                  <span className="field-hint">Lower is more literal, higher is more creative.</span>
                </label>
                <div className="grid-2">
                  <label className="field">
                    <span className="field-label">Context messages</span>
                    <input
                      className="input"
                      type="number"
                      min={2}
                      max={60}
                      value={settings.contextMessages}
                      onChange={(event) => void saveSettings({ contextMessages: Number(event.target.value) })}
                    />
                  </label>
                  <label className="field">
                    <span className="field-label">Max reply tokens</span>
                    <input
                      className="input"
                      type="number"
                      min={128}
                      max={8192}
                      step={128}
                      value={settings.maxTokens}
                      onChange={(event) => void saveSettings({ maxTokens: Number(event.target.value) })}
                    />
                  </label>
                </div>
              </div>
              <SettingRow
                title="Search my library while chatting"
                description="Adds the most relevant passages from your documents to the prompt, with citations."
              >
                <Toggle
                  checked={settings.useKnowledge}
                  onChange={(value) => void saveSettings({ useKnowledge: value })}
                  label="Use knowledge base in chat"
                />
              </SettingRow>
            </div>
          </section>

          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="globe" size={16} /> Cloud models (optional, off by default)</span>
              <Toggle
                checked={settings.cloudEnabled}
                onChange={async (value) => {
                  if (value && !hasApiKey) {
                    toast("error", "Add an API key first.");
                    return;
                  }
                  if (value && settings.privacyMode === "strict") {
                    toast("error", "Strict privacy blocks cloud models.");
                    return;
                  }
                  await saveSettings({ cloudEnabled: value });
                }}
                label="Enable cloud models"
              />
            </div>
            <div className="card-body stack">
              <p className="field-hint">
                When this is off, nothing is sent anywhere except your own local model server. When it is on, prompts
                for chats using the cloud model — and only those — leave this machine.
              </p>
              <div className="grid-2">
                <label className="field">
                  <span className="field-label">Cloud base URL</span>
                  <input
                    className="input"
                    value={settings.cloudBaseUrl}
                    onChange={(event) => void saveSettings({ cloudBaseUrl: event.target.value })}
                    spellCheck={false}
                  />
                </label>
                <label className="field">
                  <span className="field-label">Cloud model</span>
                  <input
                    className="input"
                    value={settings.cloudModel}
                    placeholder="Leave empty for the first model"
                    onChange={(event) => void saveSettings({ cloudModel: event.target.value })}
                  />
                </label>
              </div>
              <div className="field">
                <span className="field-label">
                  API key
                  <span className={`chip ${hasApiKey ? "ok" : "warn"}`}>{hasApiKey ? "stored" : "not set"}</span>
                </span>
                <div className="path-input">
                  <input
                    className="input"
                    type="password"
                    value={apiKeyDraft}
                    placeholder={hasApiKey ? "•••••••• (replace existing key)" : "Paste a key"}
                    onChange={(event) => setApiKeyDraft(event.target.value)}
                    autoComplete="off"
                  />
                  <button
                    type="button"
                    className="btn sm"
                    disabled={!apiKeyDraft.trim()}
                    onClick={async () => {
                      await setApiKey(apiKeyDraft);
                      setApiKeyDraft("");
                    }}
                  >
                    Save
                  </button>
                  {hasApiKey && (
                    <button type="button" className="btn sm danger" onClick={() => void clearApiKey()}>
                      Remove
                    </button>
                  )}
                </div>
                <span className="field-hint">
                  Stored in {keyStore}, never in the database or a config file. Keys are redacted from logs.
                </span>
              </div>
            </div>
          </section>
        </>
      )}

      {tab === "privacy" && (
        <>
          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="shield" size={16} /> Privacy mode</span>
            </div>
            <div className="card-body stack">
              {(
                [
                  {
                    id: "strict",
                    title: "Strict",
                    text: "Cloud models are refused outright. Only local models, your files and local search.",
                  },
                  {
                    id: "guarded",
                    title: "Guarded (default)",
                    text: "Secrets are redacted before any cloud request. Cloud remains off until you enable it.",
                  },
                  {
                    id: "open",
                    title: "Open",
                    text: "No redaction or blocking. Only choose this if you understand what leaves the device.",
                  },
                ] as const
              ).map((mode) => (
                <button
                  key={mode.id}
                  type="button"
                  className={`choice wide${settings.privacyMode === mode.id ? " active" : ""}`}
                  onClick={() => void saveSettings({ privacyMode: mode.id, cloudEnabled: mode.id === "strict" ? false : settings.cloudEnabled })}
                >
                  <strong>{mode.title}</strong>
                  <span>{mode.text}</span>
                </button>
              ))}

              <SettingRow
                title="Allow network access"
                description="Required for web research and page fetching. Off means NovaMind stays offline except for your local model server."
              >
                <Toggle
                  checked={settings.allowNetwork}
                  onChange={(value) => void saveSettings({ allowNetwork: value })}
                  label="Allow network access"
                />
              </SettingRow>

              <SettingRow
                title="Desktop notifications"
                description="Shows reminders, automation results and scheduled backups as system notifications. The OS will ask once."
              >
                <Toggle
                  checked={settings.notificationsEnabled}
                  onChange={(value) => void saveSettings({ notificationsEnabled: value })}
                  label="Desktop notifications"
                />
              </SettingRow>

              <div className="grid-2">
                <label className="field">
                  <span className="field-label">Search provider</span>
                  <select
                    className="select"
                    value={settings.searchProvider}
                    onChange={(event) => void saveSettings({ searchProvider: event.target.value as typeof settings.searchProvider })}
                  >
                    <option value="auto">Automatic</option>
                    <option value="duckduckgo">DuckDuckGo (no key)</option>
                    <option value="searx">Searx instance</option>
                    <option value="wikipedia">Wikipedia</option>
                  </select>
                </label>
                <label className="field">
                  <span className="field-label">Searx URL (optional)</span>
                  <input
                    className="input"
                    value={settings.searxUrl}
                    placeholder="https://searx.example.org"
                    onChange={(event) => void saveSettings({ searxUrl: event.target.value })}
                    spellCheck={false}
                  />
                </label>
              </div>
            </div>
          </section>

          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="document" size={16} /> Audit log</span>
              <div className="card-actions">
                <button type="button" className="btn sm ghost" onClick={() => void loadTabData()}>
                  <Icon name="refresh" size={13} /> Refresh
                </button>
                <button
                  type="button"
                  className="btn sm ghost"
                  onClick={async () => {
                    await call("audit_clear").catch(() => undefined);
                    await loadTabData();
                    toast("ok", "Audit log cleared.");
                  }}
                >
                  Clear
                </button>
              </div>
            </div>
            <div className="card-body">
              <p className="field-hint" style={{ marginBottom: 10 }}>
                Every tool call, approval decision and model request is recorded with secrets redacted. Prompt text is
                not stored for cloud requests.
              </p>
              {audit.length === 0 ? (
                <p className="muted" style={{ fontSize: "0.84rem" }}>Nothing logged yet.</p>
              ) : (
                <div className="audit-list">
                  {audit.map((entry) => (
                    <div className="audit-row" key={entry.id}>
                      <span className={`activity-dot ${entry.decision}`} />
                      <div className="grow">
                        <div className="audit-title">{entry.summary}</div>
                        {entry.detail && <div className="audit-detail">{entry.detail}</div>}
                      </div>
                      <div className="audit-meta">
                        <span>{entry.kind}</span>
                        <span>{formatDateTime(entry.at)}</span>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </section>
        </>
      )}

      {tab === "permissions" && (
        <>
          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="folder" size={16} /> Approved folders</span>
              <button type="button" className="btn sm subtle" onClick={() => void addRoot()}>
                <Icon name="plus" size={13} /> Add folder
              </button>
            </div>
            <div className="card-body stack">
              <p className="field-hint">
                Tools can only read or write inside these folders. Paths with <code className="md-code">..</code>, symbolic
                link escapes and everything else are rejected by the backend.
              </p>
              {settings.roots.length === 0 && (
                <div className="callout warn">
                  <Icon name="alert" size={15} />
                  <span>No folders approved yet. File tools and document imports are unavailable.</span>
                </div>
              )}
              <div className="root-list">
                {settings.roots.map((root) => (
                  <div className="root-row" key={root}>
                    <Icon name="folder" size={15} />
                    <span className="mono grow">{root}</span>
                    <button type="button" className="icon-btn" title="Show in folder" onClick={() => void reveal(root)}>
                      <Icon name="external" size={13} />
                    </button>
                    <button
                      type="button"
                      className="icon-btn danger"
                      title="Remove permission"
                      onClick={() => void saveSettings({ roots: settings.roots.filter((entry) => entry !== root) })}
                    >
                      <Icon name="close" size={14} />
                    </button>
                  </div>
                ))}
              </div>
              <div className="divider" />
              <SettingRow
                title="Confirm destructive actions"
                description="Ask before moving, overwriting or deleting. Turning this off never bypasses approvals — it only removes an extra confirmation in the UI."
              >
                <Toggle
                  checked={settings.confirmDestructive}
                  onChange={(value) => void saveSettings({ confirmDestructive: value })}
                  label="Confirm destructive actions"
                />
              </SettingRow>
              <SettingRow title="Concurrent automation runs" description="Limits how many scheduled jobs can run at once.">
                <select
                  className="select sm"
                  value={settings.automationConcurrency}
                  onChange={(event) => void saveSettings({ automationConcurrency: Number(event.target.value) })}
                >
                  {[1, 2, 3, 4].map((value) => (
                    <option key={value} value={value}>{value}</option>
                  ))}
                </select>
              </SettingRow>
            </div>
          </section>

          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="lock" size={16} /> Waiting for approval</span>
              <span className="chip">{approvals.length}</span>
            </div>
            <div className="card-body">
              {approvals.length === 0 ? (
                <p className="muted" style={{ fontSize: "0.84rem" }}>Nothing is waiting. Risky actions pause here.</p>
              ) : (
                <div className="list" style={{ margin: "-16px -18px" }}>
                  {approvals.map((approval) => (
                    <div className="list-row" key={approval.id}>
                      <span className="row-main">
                        <span className="row-title">{approval.title}</span>
                        <span className="row-sub">{relativeTime(approval.createdAt)}</span>
                      </span>
                      <button type="button" className="btn sm ghost" onClick={() => void deny(approval.id)}>Deny</button>
                      <button type="button" className="btn sm primary" onClick={() => void approve(approval.id)}>Approve</button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </section>
        </>
      )}

      {tab === "appearance" && (
        <section className="card">
          <div className="card-head">
            <span className="card-title"><Icon name="sparkle" size={16} /> Appearance and accessibility</span>
          </div>
          <div className="card-body stack">
            <SettingRow title="Theme" description="Midnight removes the ambient glow for dark rooms and OLED screens.">
              <div className="segmented">
                {(["dark", "midnight", "system"] as const).map((value) => (
                  <button
                    key={value}
                    type="button"
                    className={`segment${settings.theme === value ? " active" : ""}`}
                    onClick={() => void saveSettings({ theme: value })}
                  >
                    {value === "dark" ? "Dark" : value === "midnight" ? "Midnight" : "System"}
                  </button>
                ))}
              </div>
            </SettingRow>
            <SettingRow title="Accent colour">
              <div className="swatches">
                {(["cyan", "blue", "violet", "emerald"] as const).map((value) => (
                  <button
                    key={value}
                    type="button"
                    className={`swatch ${value}${settings.accent === value ? " active" : ""}`}
                    aria-label={value}
                    onClick={() => void saveSettings({ accent: value })}
                  />
                ))}
              </div>
            </SettingRow>
            <SettingRow title="Density" description="Compact tightens spacing for smaller windows.">
              <div className="segmented">
                {(["comfortable", "compact"] as const).map((value) => (
                  <button
                    key={value}
                    type="button"
                    className={`segment${settings.density === value ? " active" : ""}`}
                    onClick={() => void saveSettings({ density: value })}
                  >
                    {value === "comfortable" ? "Comfortable" : "Compact"}
                  </button>
                ))}
              </div>
            </SettingRow>
            <SettingRow title="Text size">
              <div className="row" style={{ gap: 12, width: 240 }}>
                <input
                  className="range"
                  type="range"
                  min={0.9}
                  max={1.3}
                  step={0.05}
                  value={settings.fontScale}
                  onChange={(event) => void saveSettings({ fontScale: Number(event.target.value) })}
                />
                <span className="muted nowrap">{Math.round(settings.fontScale * 100)}%</span>
              </div>
            </SettingRow>
            <SettingRow title="Reduce motion" description="Disables transitions and animations across the interface.">
              <Toggle
                checked={settings.reduceMotion}
                onChange={(value) => void saveSettings({ reduceMotion: value })}
                label="Reduce motion"
              />
            </SettingRow>
            <SettingRow
              title="Read replies aloud"
              description="Adds a speaker button to assistant messages, using voices installed in the operating system."
            >
              <Toggle
                checked={settings.speakReplies}
                onChange={(value) => void saveSettings({ speakReplies: value })}
                label="Read replies aloud"
              />
            </SettingRow>
            <SettingRow
              title="Keep running in the tray"
              description="Closing the window hides NovaMind instead of quitting, so scheduled automations and backups keep running. Use the tray menu to quit."
            >
              <Toggle
                checked={settings.keepInTray}
                onChange={(value) => void saveSettings({ keepInTray: value })}
                label="Keep running in the tray"
              />
            </SettingRow>
            <div className="divider" />
            <div className="field-hint">
              Keyboard: <kbd className="kbd">Alt</kbd> + <kbd className="kbd">1…8</kbd> switches sections, <kbd className="kbd">Ctrl</kbd> +{" "}
              <kbd className="kbd">N</kbd> starts a new chat, <kbd className="kbd">Enter</kbd> sends,{" "}
              <kbd className="kbd">Shift</kbd> + <kbd className="kbd">Enter</kbd> adds a line.
            </div>
          </div>
        </section>
      )}

      {tab === "storage" && (
        <>
          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="database" size={16} /> Local data</span>
              <button type="button" className="btn sm ghost" onClick={() => void reveal(dataDir)}>
                <Icon name="folder" size={13} /> Show data folder
              </button>
            </div>
            <div className="card-body stack">
              <div className="mono muted-2" style={{ fontSize: "0.78rem", overflowWrap: "anywhere" }}>{dataDir}</div>
              <div className="grid-2">
                <div className="stack" style={{ gap: 8 }}>
                  <KeyValue label="Database">{formatBytes(summary?.dbBytes ?? dbBytes)}</KeyValue>
                  <KeyValue label="Document library">{formatBytes(summary?.libraryBytes ?? libraryBytes)}</KeyValue>
                  <KeyValue label="Library files">{summary?.libraryFiles ?? 0}</KeyValue>
                </div>
                <div className="stack" style={{ gap: 8 }}>
                  <KeyValue label="Exports">{formatBytes(summary?.exportsBytes ?? 0)}</KeyValue>
                  <KeyValue label="Trash">{formatBytes(summary?.trashBytes ?? 0)}</KeyValue>
                  <KeyValue label="App memory">{formatBytes(appMem)}</KeyValue>
                </div>
              </div>
              <div>
                <div className="row between" style={{ fontSize: "0.78rem", marginBottom: 5 }}>
                  <span className="muted-2">Memory in use</span>
                  <span className="muted">{stats ? `${formatBytes(stats.memUsedBytes)} / ${formatBytes(stats.memTotalBytes)}` : "—"}</span>
                </div>
                <Meter value={memPercent} max={100} tone={memPercent > 88 ? "danger" : "accent"} />
              </div>
            </div>
          </section>

          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="clock" size={16} /> Scheduled backups</span>
              <Toggle
                checked={settings.backupAuto}
                onChange={(value) => void saveSettings({ backupAuto: value })}
                label="Scheduled backups"
              />
            </div>
            <div className="card-body stack">
              <div className="grid-2">
                <label className="field">
                  <span className="field-label">Every (days)</span>
                  <input
                    className="input"
                    type="number"
                    min={1}
                    max={90}
                    value={settings.backupEveryDays}
                    onChange={(event) => void saveSettings({ backupEveryDays: Number(event.target.value) })}
                  />
                </label>
                <label className="field">
                  <span className="field-label">Backups to keep</span>
                  <input
                    className="input"
                    type="number"
                    min={1}
                    max={52}
                    value={settings.backupKeep}
                    onChange={(event) => void saveSettings({ backupKeep: Number(event.target.value) })}
                  />
                </label>
              </div>
              <div className="field">
                <span className="field-label">
                  Backup passphrase
                  <span className={`chip ${backupPass?.hasPassphrase ? "ok" : "warn"}`}>
                    {backupPass?.hasPassphrase ? "stored" : "not set"}
                  </span>
                </span>
                <div className="path-input">
                  <input
                    className="input"
                    type="password"
                    placeholder={backupPass?.hasPassphrase ? "•••••••• (replace)" : "Set a passphrase"}
                    value={passphraseDraft}
                    onChange={(event) => setPassphraseDraft(event.target.value)}
                  />
                  <button type="button" className="btn sm" onClick={() => void saveBackupPassphrase()} disabled={!passphraseDraft}>
                    Save
                  </button>
                  {backupPass?.hasPassphrase && (
                    <button
                      type="button"
                      className="btn sm danger"
                      onClick={() => {
                        setPassphraseDraft("");
                        void call("backup_set_passphrase", { passphrase: null }).then(() =>
                          setBackupPass({ hasPassphrase: false, store: backupPass.store }),
                        );
                      }}
                    >
                      Remove
                    </button>
                  )}
                </div>
                <span className="field-hint">
                  Stored in {backupPass?.store ?? "the OS credential store"}. Scheduled backups are always encrypted.
                </span>
              </div>
              <div className="row">
                <button
                  type="button"
                  className="btn subtle sm"
                  onClick={() => void runBackupNow()}
                  disabled={busy || !backupPass?.hasPassphrase}
                >
                  <Icon name="download" size={13} /> Back up now
                </button>
                <span className="field-hint">Runs while NovaMind is open (or in the tray).</span>
              </div>
              {backups.length > 0 && (
                <div className="audit-list">
                  {backups.map((backup) => (
                    <div className="audit-row" key={backup.id}>
                      <span className={`badge ${backup.encrypted ? "document" : "news"}`}>
                        {backup.encrypted ? "encrypted" : "plain"}
                      </span>
                      <div className="grow">
                        <div className="audit-title">{formatBytes(backup.bytes)}</div>
                        <div className="audit-detail">{formatDateTime(backup.createdAt)}</div>
                      </div>
                      <button type="button" className="icon-btn" title="Show" onClick={() => void reveal(backup.path)}>
                        <Icon name="folder" size={13} />
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </section>

          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="lock" size={16} /> Encrypted backup</span>
            </div>
            <div className="card-body stack">
              <p className="field-hint">
                Backups contain conversations, documents metadata, tasks, automations and notes. Files in the library are
                not embedded; keep the data folder with the backup. Encryption uses Argon2id and ChaCha20-Poly1305.
              </p>
              <div className="path-input">
                <input
                  className="input"
                  type="password"
                  placeholder="Passphrase (leave empty for an unencrypted copy)"
                  value={passphrase}
                  onChange={(event) => setPassphrase(event.target.value)}
                />
                <button type="button" className="btn" onClick={() => void createBackup(true)} disabled={busy}>
                  <Icon name="download" size={14} /> Create backup
                </button>
                <button type="button" className="btn ghost" onClick={() => void saveBackupAs()} disabled={busy}>
                  Save as…
                </button>
              </div>
              {lastBackup && (
                <div className="callout">
                  <Icon name="check" size={15} />
                  <span>
                    {lastBackup.encrypted ? "Encrypted" : "Unencrypted"} backup · {formatBytes(lastBackup.bytes)} ·{" "}
                    {lastBackup.conversations} conversations · {formatBytes(0 + lastBackup.bytes)}
                  </span>
                  <button type="button" className="link-btn" onClick={() => void reveal(lastBackup.path)}>
                    Show
                  </button>
                </div>
              )}
              <div className="divider" />
              <div className="row wrap" style={{ gap: 10 }}>
                <button
                  type="button"
                  className="btn"
                  onClick={async () => {
                    const files = await pickFiles();
                    if (files[0]) setRestorePath(files[0]);
                  }}
                >
                  <Icon name="upload" size={14} /> Choose a backup to restore…
                </button>
                <span className="field-hint">Restoring replaces current data. You will be asked to confirm.</span>
              </div>
            </div>
          </section>

          <section className="card danger-zone">
            <div className="card-head">
              <span className="card-title" style={{ color: "var(--danger)" }}><Icon name="alert" size={16} /> Delete all data</span>
            </div>
            <div className="card-body">
              <p className="muted" style={{ fontSize: "0.84rem", maxWidth: "80ch" }}>
                Removes conversations, messages, the document library, tasks, automations, runs, notes, research and the
                audit log from this machine. Settings and API keys are managed separately. This cannot be undone.
              </p>
              <button type="button" className="btn danger" style={{ marginTop: 12 }} onClick={() => setWipeOpen(true)}>
                <Icon name="trash" size={14} /> Delete all local data
              </button>
            </div>
          </section>
        </>
      )}

      {tab === "extensions" && (
        <>
          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="tools" size={16} /> Plugins</span>
              <div className="card-actions">
                <button type="button" className="btn sm ghost" onClick={() => void verifyPlugins()}>
                  <Icon name="refresh" size={13} /> Verify
                </button>
                <button type="button" className="btn sm primary" onClick={() => void installPlugin()}>
                  <Icon name="plus" size={13} /> Install
                </button>
              </div>
            </div>
            <div className="card-body stack">
              <SettingRow
                title="Enable plugins"
                description="Adds plugin tools to the catalogue. Every plugin run is approval-gated and audited."
              >
                <Toggle
                  checked={settings.pluginsEnabled}
                  onChange={(value) => void saveSettings({ pluginsEnabled: value })}
                  label="Enable plugins"
                />
              </SettingRow>
              {plugins.length === 0 ? (
                <p className="field-hint">
                  No plugins installed. A plugin is a folder containing <code className="md-code">plugin.json</code> and a
                  Python, Node or PowerShell entry script. See examples/plugins in the repository.
                </p>
              ) : (
                <div className="stack" style={{ gap: 10 }}>
                  {plugins.map((plugin) => (
                    <div className="plugin-card" key={plugin.id}>
                      <div className="row between">
                        <div>
                          <div className="row-title">
                            {plugin.name} <span className="muted-2">v{plugin.version}</span>
                          </div>
                          <div className="row-sub">
                            {plugin.description || `${plugin.tools.length} tool(s)`}
                          </div>
                        </div>
                        <div className="row">
                          <span className={`badge ${plugin.verified ? "document" : "news"}`}>
                            {plugin.verified ? "verified" : "unverified"}
                          </span>
                          <Toggle
                            checked={plugin.enabled}
                            onChange={() => void togglePlugin(plugin)}
                            label={`Enable ${plugin.name}`}
                          />
                          <button
                            type="button"
                            className="icon-btn danger"
                            title="Remove plugin"
                            onClick={() => void removePlugin(plugin)}
                          >
                            <Icon name="trash" size={14} />
                          </button>
                        </div>
                      </div>
                      <div className="permission-list">
                        {plugin.permissions.length === 0 ? (
                          <span className="permission-pill">no permissions declared</span>
                        ) : (
                          plugin.permissions.map((permission) => (
                            <span className="permission-pill" key={permission}>
                              {permission}
                            </span>
                          ))
                        )}
                      </div>
                      <div className="row-meta">
                        Tools: {plugin.tools.map((tool) => tool.name).join(", ") || "none"}
                      </div>
                    </div>
                  ))}
                </div>
              )}
              <div className="divider" />
              <div className="field">
                <span className="field-label">Trusted signing keys</span>
                <div className="path-input">
                  <input
                    className="input"
                    placeholder="base64 Ed25519 public key"
                    value={trustedKeyDraft}
                    onChange={(event) => setTrustedKeyDraft(event.target.value)}
                  />
                  <button type="button" className="btn sm" onClick={() => void addTrustedKey()} disabled={!trustedKeyDraft.trim()}>
                    Add key
                  </button>
                </div>
                <span className="field-hint">
                  A plugin&apos;s <code className="md-code">plugin.json.sig</code> must be an Ed25519 signature over the exact
                  bytes of plugin.json. Unsigned plugins install as unverified.
                </span>
              </div>
              {settings.pluginTrustedKeys.length > 0 && (
                <div className="permission-list">
                  {settings.pluginTrustedKeys.map((key) => (
                    <button
                      key={key}
                      type="button"
                      className="permission-pill"
                      title="Remove this key"
                      onClick={() => void removeTrustedKey(key)}
                    >
                      {key.slice(0, 14)}… ×
                    </button>
                  ))}
                </div>
              )}
            </div>
          </section>

          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="eye" size={16} /> OCR (optional)</span>
              <Toggle
                checked={settings.ocrEnabled}
                onChange={(value) => void saveSettings({ ocrEnabled: value })}
                label="Enable OCR"
              />
            </div>
            <div className="card-body stack">
              <p className="field-hint">
                Scanned PDFs and images need Tesseract; PDFs also need Poppler&apos;s <code className="md-code">pdftoppm</code>.
                NovaMind never bundles them and never uploads a document.
              </p>
              <div className="grid-2">
                <label className="field">
                  <span className="field-label">OCR languages</span>
                  <input
                    className="input"
                    value={settings.ocrLanguages}
                    placeholder="eng+deu"
                    onChange={(event) => void saveSettings({ ocrLanguages: event.target.value })}
                  />
                  <span className="field-hint">Tesseract language codes joined with +.</span>
                </label>
                <div className="field">
                  <span className="field-label">Detected engines</span>
                  <div className="row wrap">
                    <span className={`chip ${ocrInfo?.tesseract ? "ok" : "warn"}`}>
                      Tesseract {ocrInfo?.tesseract ? "found" : "missing"}
                    </span>
                    <span className={`chip ${ocrInfo?.pdftoppm ? "ok" : "warn"}`}>
                      pdftoppm {ocrInfo?.pdftoppm ? "found" : "missing"}
                    </span>
                  </div>
                </div>
              </div>
            </div>
          </section>

          <section className="card">
            <div className="card-head">
              <span className="card-title"><Icon name="terminal" size={16} /> Scripts</span>
              <button type="button" className="btn sm subtle" onClick={() => setScriptForm({ name: "", interpreter: "python", path: "" })}>
                <Icon name="plus" size={13} /> Register
              </button>
            </div>
            <div className="card-body">
              {scripts.length === 0 ? (
                <p className="muted" style={{ fontSize: "0.84rem" }}>
                  No scripts registered. Scripts must be registered here or in Tools → Scripts before they can be run,
                  and every run needs approval.
                </p>
              ) : (
                <div className="list" style={{ margin: "-16px -18px" }}>
                  {scripts.map((script) => (
                    <div className="list-row" key={script.id}>
                      <span className="row-main">
                        <span className="row-title">{script.name}</span>
                        <span className="row-sub mono">{script.interpreter} · {script.path}</span>
                      </span>
                      <button
                        type="button"
                        className="icon-btn danger"
                        onClick={async () => {
                          await call("scripts_remove", { id: script.id }).catch(() => undefined);
                          setScripts(await call<ScriptEntry[]>("scripts_list"));
                        }}
                      >
                        <Icon name="trash" size={14} />
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </section>

          <section className="card pad">
            <div className="card-title"><Icon name="tools" size={16} /> Plugins</div>
            <p className="muted" style={{ fontSize: "0.84rem", marginTop: 6, maxWidth: "80ch" }}>
              A plugin system is on the roadmap, not in this release. NovaMind 0.1 ships a fixed tool catalogue so every
              capability is reviewed, and so nothing can quietly add new permissions. When plugins arrive they will run
              out of process with explicit, per-plugin permissions.
            </p>
            <div className="row" style={{ marginTop: 12 }}>
              <span className="chip warn">Not implemented yet</span>
              <span className="field-hint">No buttons here pretend otherwise.</span>
            </div>
          </section>
        </>
      )}

      {restorePath && (
        <Modal
          title="Restore a backup?"
          subtitle={restorePath}
          onClose={() => setRestorePath(null)}
          footer={
            <>
              <button type="button" className="btn ghost" onClick={() => setRestorePath(null)}>Cancel</button>
              <button type="button" className="btn danger" onClick={() => void restore()} disabled={busy}>
                {busy ? "Restoring…" : "Replace current data"}
              </button>
            </>
          }
        >
          <div className="callout warn">
            <Icon name="alert" size={15} />
            <span>Everything currently in NovaMind's database is replaced by the backup's contents.</span>
          </div>
          <label className="field">
            <span className="field-label">Passphrase (if encrypted)</span>
            <input
              className="input"
              type="password"
              value={restorePassphrase}
              onChange={(event) => setRestorePassphrase(event.target.value)}
              placeholder="Leave empty for an unencrypted backup"
            />
          </label>
        </Modal>
      )}

      {wipeOpen && (
        <Modal
          title="Delete all local data?"
          subtitle="This is not a backup. It removes the data from this device."
          onClose={() => setWipeOpen(false)}
          footer={
            <>
              <button type="button" className="btn ghost" onClick={() => setWipeOpen(false)}>Cancel</button>
              <button
                type="button"
                className="btn danger"
                disabled={wipeConfirm !== "DELETE"}
                onClick={async () => {
                  try {
                    await call("data_wipe", { confirm: wipeConfirm });
                    setWipeOpen(false);
                    setWipeConfirm("");
                    bumpData();
                    toast("ok", "All local data deleted.");
                  } catch (error) {
                    toast("error", errorMessage(error));
                  }
                }}
              >
                Delete everything
              </button>
            </>
          }
        >
          <label className="field">
            <span className="field-label">Type DELETE to confirm</span>
            <input className="input" value={wipeConfirm} onChange={(event) => setWipeConfirm(event.target.value)} />
          </label>
        </Modal>
      )}

      {scriptForm && (
        <Modal
          title="Register a script"
          onClose={() => setScriptForm(null)}
          footer={
            <>
              <button type="button" className="btn ghost" onClick={() => setScriptForm(null)}>Cancel</button>
              <button
                type="button"
                className="btn primary"
                onClick={async () => {
                  try {
                    await call("scripts_add", {
                      name: scriptForm.name,
                      interpreter: scriptForm.interpreter,
                      path: scriptForm.path,
                      args: [],
                    });
                    setScriptForm(null);
                    setScripts(await call<ScriptEntry[]>("scripts_list"));
                    toast("ok", "Script registered.");
                  } catch (error) {
                    toast("error", errorMessage(error));
                  }
                }}
              >
                Register
              </button>
            </>
          }
        >
          <label className="field">
            <span className="field-label">Name</span>
            <input className="input" value={scriptForm.name} onChange={(event) => setScriptForm({ ...scriptForm, name: event.target.value })} />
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
              <span className="field-label">Script path</span>
              <div className="path-input">
                <input className="input" value={scriptForm.path} onChange={(event) => setScriptForm({ ...scriptForm, path: event.target.value })} />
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
        </Modal>
      )}
    </div>
  );
}

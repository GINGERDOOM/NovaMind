import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { call, errorMessage, on } from "../lib/api";
import type {
  Approval,
  Bootstrap,
  Counts,
  ProviderStatus,
  Section,
  Settings,
  SystemStats,
  ToolOutcome,
} from "../lib/types";

export type ToastKind = "ok" | "error" | "info";

export interface ToastMessage {
  id: number;
  kind: ToastKind;
  message: string;
}

export interface StreamingState {
  requestId: string;
  conversationId: string;
  text: string;
  thinking: string;
  startedAt: number;
}

interface AppContextValue {
  ready: boolean;
  fatal: string | null;
  settings: Settings;
  providers: ProviderStatus[];
  stats: SystemStats | null;
  counts: Counts;
  approvals: Approval[];
  hasApiKey: boolean;
  keyStore: string;
  dataDir: string;
  appVersion: string;
  dbBytes: number;
  libraryBytes: number;

  section: Section;
  navigate: (section: Section) => void;

  toasts: ToastMessage[];
  toast: (kind: ToastKind, message: string) => void;
  dismissToast: (id: number) => void;

  saveSettings: (patch: Partial<Settings>) => Promise<void>;
  refreshProviders: (force?: boolean) => Promise<void>;
  refreshStats: () => Promise<void>;
  refreshCounts: () => Promise<void>;
  refreshApprovals: () => Promise<void>;
  setApiKey: (key: string) => Promise<void>;
  clearApiKey: () => Promise<void>;
  approve: (id: string) => Promise<ToolOutcome>;
  deny: (id: string) => Promise<void>;
  openLink: (url: string) => Promise<void>;
  reveal: (path: string) => Promise<void>;

  streaming: StreamingState | null;
  chatVersion: number;
  activeConversationId: string | null;
  openConversation: (id: string | null) => void;
  sendChat: (conversationId: string, content: string, attachments?: string[]) => Promise<void>;
  cancelChat: () => Promise<void>;
  dataVersion: number;
  bumpData: () => void;

  activeModelLabel: string;
  activeModelLocal: boolean;
  cloudReady: boolean;
}

const AppContext = createContext<AppContextValue | null>(null);

const fallbackSettings: Settings = {
  theme: "dark",
  accent: "cyan",
  density: "comfortable",
  fontScale: 1,
  reduceMotion: false,
  provider: "auto",
  ollamaUrl: "http://127.0.0.1:11434",
  openaiBaseUrl: "http://127.0.0.1:1234/v1",
  chatModel: "",
  embedModel: "",
  temperature: 0.6,
  contextMessages: 16,
  maxTokens: 1024,
  useKnowledge: true,
  privacyMode: "guarded",
  allowNetwork: false,
  researchSources: 4,
  searchProvider: "auto",
  searxUrl: "",
  cloudEnabled: false,
  cloudBaseUrl: "https://api.openai.com/v1",
  cloudModel: "",
  roots: [],
  confirmDestructive: true,
  automationConcurrency: 1,
  backupAuto: false,
  backupEveryDays: 7,
  backupKeep: 4,
  pluginsEnabled: false,
  pluginTrustedKeys: [],
  ocrEnabled: false,
  ocrLanguages: "eng",
  notificationsEnabled: false,
  keepInTray: false,
  speakReplies: false,
  onboardingDone: false,
  lastSection: "home",
};

const emptyCounts: Counts = { conversations: 0, documents: 0, tasksOpen: 0, automations: 0 };

export function AppProvider({ children }: { children: ReactNode }) {
  const [boot, setBoot] = useState<Bootstrap | null>(null);
  const [ready, setReady] = useState(false);
  const [fatal, setFatal] = useState<string | null>(null);
  const [section, setSection] = useState<Section>("home");
  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const [approvals, setApprovals] = useState<Approval[]>([]);
  const [streaming, setStreaming] = useState<StreamingState | null>(null);
  const [chatVersion, setChatVersion] = useState(0);
  const [activeConversationId, setActiveConversationId] = useState<string | null>(null);
  const [dataVersion, setDataVersion] = useState(0);
  const toastId = useRef(0);
  const settingsRef = useRef<Settings>(fallbackSettings);

  const settings = boot?.settings ?? fallbackSettings;
  settingsRef.current = settings;

  const toast = useCallback((kind: ToastKind, message: string) => {
    toastId.current += 1;
    const id = toastId.current;
    setToasts((current) => [...current.slice(-3), { id, kind, message }]);
    window.setTimeout(() => {
      setToasts((current) => current.filter((item) => item.id !== id));
    }, kind === "error" ? 9000 : 5000);
  }, []);

  const dismissToast = useCallback((id: number) => {
    setToasts((current) => current.filter((item) => item.id !== id));
  }, []);

  const notify = useCallback(async (title: string, body: string) => {
    if (!settingsRef.current.notificationsEnabled) return;
    try {
      const api = await import("@tauri-apps/plugin-notification");
      let granted = await api.isPermissionGranted();
      if (!granted) granted = (await api.requestPermission()) === "granted";
      if (granted) api.sendNotification({ title, body });
    } catch {
      /* notifications are optional; the in-app toast still shows */
    }
  }, []);

  const load = useCallback(async () => {
    try {
      const data = await call<Bootstrap>("app_bootstrap");
      setBoot(data);
      setApprovals(data.pendingApprovals);
      setSection(data.settings.lastSection ?? "home");
      setFatal(null);
    } catch (error) {
      setFatal(errorMessage(error));
    } finally {
      setReady(true);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const refreshProviders = useCallback(async (force = false) => {
    try {
      const providers = await call<ProviderStatus[]>("providers_list", { refresh: force });
      setBoot((current) => (current ? { ...current, providers } : current));
    } catch (error) {
      toast("error", errorMessage(error));
    }
  }, [toast]);

  const refreshStats = useCallback(async () => {
    try {
      const stats = await call<SystemStats>("system_stats");
      setBoot((current) => (current ? { ...current, stats } : current));
    } catch {
      /* stats are cosmetic; ignore transient failures */
    }
  }, []);

  const refreshCounts = useCallback(async () => {
    try {
      const [tasks, documents, conversations, automations] = await Promise.all([
        call<{ open: number; doing: number }>("task_counts").catch(() => null),
        call<unknown[]>("knowledge_list").catch(() => null),
        call<unknown[]>("conversations_list").catch(() => null),
        call<unknown[]>("automations_list").catch(() => null),
      ]);
      setBoot((current) =>
        current
          ? {
              ...current,
              counts: {
                tasksOpen: tasks ? tasks.open + tasks.doing : current.counts.tasksOpen,
                documents: documents ? documents.length : current.counts.documents,
                conversations: conversations ? conversations.length : current.counts.conversations,
                automations: automations ? automations.length : current.counts.automations,
              },
            }
          : current,
      );
    } catch {
      /* counts are cosmetic; ignore transient failures */
    }
  }, []);

  const refreshApprovals = useCallback(async () => {
    try {
      const pending = await call<Approval[]>("approvals_pending");
      setApprovals(pending);
    } catch {
      /* ignore */
    }
  }, []);

  const saveSettings = useCallback(
    async (patch: Partial<Settings>) => {
      const next = { ...settingsRef.current, ...patch };
      try {
        const saved = await call<Settings>("settings_set", { settings: next });
        setBoot((current) => (current ? { ...current, settings: saved } : current));
      } catch (error) {
        toast("error", errorMessage(error));
        throw error;
      }
    },
    [toast],
  );

  const setApiKey = useCallback(
    async (key: string) => {
      try {
        const result = await call<{ hasKey: boolean }>("secret_set", { key });
        setBoot((current) => (current ? { ...current, hasApiKey: result.hasKey } : current));
        toast("ok", result.hasKey ? "Key stored in the OS credential manager." : "Key removed.");
      } catch (error) {
        toast("error", errorMessage(error));
        throw error;
      }
    },
    [toast],
  );

  const clearApiKey = useCallback(async () => {
    try {
      await call("secret_clear");
      setBoot((current) =>
        current ? { ...current, hasApiKey: false, settings: { ...current.settings, cloudEnabled: false } } : current,
      );
      toast("ok", "Cloud key removed.");
    } catch (error) {
      toast("error", errorMessage(error));
    }
  }, [toast]);

  const approve = useCallback(
    async (id: string) => {
      try {
        const outcome = await call<ToolOutcome>("approvals_approve", { id });
        toast(outcome.ok ? "ok" : "error", outcome.summary || "Approved.");
        await refreshApprovals();
        return outcome;
      } catch (error) {
        toast("error", errorMessage(error));
        await refreshApprovals();
        throw error;
      }
    },
    [refreshApprovals, toast],
  );

  const deny = useCallback(
    async (id: string) => {
      try {
        await call("approvals_deny", { id });
        toast("info", "Denied. Nothing was changed.");
      } catch (error) {
        toast("error", errorMessage(error));
      } finally {
        await refreshApprovals();
      }
    },
    [refreshApprovals, toast],
  );

  const openLink = useCallback(
    async (url: string) => {
      try {
        await call("open_external", { url });
      } catch (error) {
        toast("error", errorMessage(error));
      }
    },
    [toast],
  );

  const reveal = useCallback(
    async (path: string) => {
      try {
        await call("reveal_path", { path });
      } catch (error) {
        toast("error", errorMessage(error));
      }
    },
    [toast],
  );

  const sendChat = useCallback(
    async (conversationId: string, content: string, attachments: string[] = []) => {
      try {
        const requestId = await call<string>("chat_send", { conversationId, content, attachments });
        setStreaming({ requestId, conversationId, text: "", thinking: "", startedAt: Date.now() });
        setChatVersion((version) => version + 1);
      } catch (error) {
        toast("error", errorMessage(error));
        throw error;
      }
    },
    [toast],
  );

  const cancelChat = useCallback(async () => {
    if (!streaming) return;
    try {
      await call("chat_cancel", { requestId: streaming.requestId });
    } catch (error) {
      toast("error", errorMessage(error));
    }
  }, [streaming, toast]);

  const navigate = useCallback((next: Section) => {
    setSection(next);
  }, []);

  const openConversation = useCallback((id: string | null) => {
    setActiveConversationId(id);
    setSection("chat");
  }, []);

  // Backend events -----------------------------------------------------------
  useEffect(() => {
    const unlisteners: Array<() => void> = [];
    let disposed = false;

    const register = (promise: Promise<() => void>) => {
      promise.then((unlisten) => {
        if (disposed) unlisten();
        else unlisteners.push(unlisten);
      });
    };

    register(
      on<{ requestId: string; conversationId: string; delta: string }>("chat:delta", (payload) => {
        setStreaming((current) =>
          current && current.requestId === payload.requestId
            ? { ...current, text: current.text + payload.delta }
            : current,
        );
      }),
    );

    register(
      on<{ requestId: string; conversationId: string; delta: string }>("chat:thinking", (payload) => {
        setStreaming((current) =>
          current && current.requestId === payload.requestId
            ? { ...current, thinking: current.thinking + payload.delta }
            : current,
        );
      }),
    );

    register(
      on<{ requestId: string }>("chat:done", (payload) => {
        setStreaming((current) => (current && current.requestId === payload.requestId ? null : current));
        setChatVersion((version) => version + 1);
      }),
    );

    register(
      on<{ requestId: string; error: { message: string } }>("chat:error", (payload) => {
        setStreaming((current) => (current && current.requestId === payload.requestId ? null : current));
        setChatVersion((version) => version + 1);
        toast("error", payload.error?.message ?? "The model could not answer.");
      }),
    );

    register(
      on<{ approvalId?: string }>("approvals:changed", () => {
        void refreshApprovals();
      }),
    );

    register(
      on<{ id: string; approved: boolean }>("approval:resolved", () => {
        void refreshApprovals();
      }),
    );

    register(
      on<{ task: { title: string } }>("task:due", (payload) => {
        toast("info", `Reminder: ${payload.task.title}`);
        void notify("NovaMind reminder", payload.task.title);
        void refreshCounts();
      }),
    );

    register(
      on<{ status: string }>("automation:done", (payload) => {
        if (payload.status === "failed") {
          toast("error", "An automation run failed. Open Automations to see why.");
          void notify("NovaMind automation failed", "Open Automations to see the run log.");
        } else if (payload.status === "ok") {
          toast("ok", "Automation finished.");
          void notify("NovaMind automation finished", "Every step completed.");
        } else if (payload.status === "cancelled") {
          toast("info", "Automation cancelled.");
        }
        void refreshCounts();
      }),
    );

    register(
      on<{ path: string; encrypted: boolean }>("backup:done", (payload) => {
        toast("ok", `Scheduled backup created: ${payload.path}`);
        void notify("NovaMind backup complete", payload.path);
      }),
    );

    register(
      on<{ ok: boolean }>("data:restored", () => {
        setDataVersion((version) => version + 1);
        void load();
      }),
    );

    return () => {
      disposed = true;
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [load, notify, refreshApprovals, refreshCounts, toast]);

  // Theme and accessibility attributes ---------------------------------------
  useEffect(() => {
    const root = document.documentElement;
    root.dataset.theme = settings.theme === "system" ? "dark" : settings.theme;
    root.dataset.accent = settings.accent;
    root.dataset.density = settings.density;
    root.dataset.reduceMotion = settings.reduceMotion ? "true" : "false";
    root.style.setProperty("--font-scale", String(settings.fontScale));
  }, [settings.theme, settings.accent, settings.density, settings.reduceMotion, settings.fontScale]);

  const providers = boot?.providers ?? [];
  const activeModel = useMemo(() => {
    const configured = settings.chatModel;
    const all = providers.flatMap((provider) => provider.models.map((model) => ({ ...model, providerId: provider.id })));
    if (configured) {
      const found = all.find((model) => model.id === configured);
      if (found) return { label: found.name, local: found.local };
      return { label: configured, local: true };
    }
    const first = all.find((model) => model.kind === "chat");
    if (first) return { label: first.name, local: first.local };
    return { label: "No model connected", local: true };
  }, [providers, settings.chatModel]);

  const cloudReady = settings.cloudEnabled && boot?.hasApiKey === true && settings.privacyMode !== "strict";

  const value: AppContextValue = {
    ready,
    fatal,
    settings,
    providers,
    stats: boot?.stats ?? null,
    counts: boot?.counts ?? emptyCounts,
    approvals,
    hasApiKey: boot?.hasApiKey ?? false,
    keyStore: boot?.keyStore ?? "OS credential store",
    dataDir: boot?.dataDir ?? "",
    appVersion: boot?.appVersion ?? "0.1.0",
    dbBytes: boot?.dbBytes ?? 0,
    libraryBytes: boot?.libraryBytes ?? 0,
    section,
    navigate,
    toasts,
    toast,
    dismissToast,
    saveSettings,
    refreshProviders,
    refreshStats,
    refreshCounts,
    refreshApprovals,
    setApiKey,
    clearApiKey,
    approve,
    deny,
    openLink,
    reveal,
    streaming,
    chatVersion,
    activeConversationId,
    openConversation,
    sendChat,
    cancelChat,
    dataVersion,
    bumpData: () => setDataVersion((version) => version + 1),
    activeModelLabel: activeModel.label,
    activeModelLocal: activeModel.local,
    cloudReady,
  };

  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}

export function useApp(): AppContextValue {
  const context = useContext(AppContext);
  if (!context) throw new Error("useApp must be used inside AppProvider");
  return context;
}

// Mirrors of the Rust DTOs (camelCase on the wire).

export type Section =
  | "home"
  | "chat"
  | "research"
  | "tasks"
  | "automations"
  | "knowledge"
  | "tools"
  | "settings";

export interface Settings {
  theme: "dark" | "midnight" | "system";
  accent: "cyan" | "blue" | "violet" | "emerald";
  density: "comfortable" | "compact";
  fontScale: number;
  reduceMotion: boolean;
  provider: "auto" | "ollama" | "openai" | "builtin";
  ollamaUrl: string;
  openaiBaseUrl: string;
  chatModel: string;
  embedModel: string;
  temperature: number;
  contextMessages: number;
  maxTokens: number;
  useKnowledge: boolean;
  privacyMode: "strict" | "guarded" | "open";
  allowNetwork: boolean;
  researchSources: number;
  searchProvider: "auto" | "searx" | "duckduckgo" | "wikipedia";
  searxUrl: string;
  cloudEnabled: boolean;
  cloudBaseUrl: string;
  cloudModel: string;
  roots: string[];
  confirmDestructive: boolean;
  automationConcurrency: number;
  backupAuto: boolean;
  backupEveryDays: number;
  backupKeep: number;
  pluginsEnabled: boolean;
  pluginTrustedKeys: string[];
  ocrEnabled: boolean;
  ocrLanguages: string;
  notificationsEnabled: boolean;
  keepInTray: boolean;
  speakReplies: boolean;
  onboardingDone: boolean;
  lastSection: Section;
}

export interface ModelInfo {
  id: string;
  name: string;
  provider: string;
  kind: "chat" | "embedding";
  sizeBytes: number | null;
  context: number | null;
  local: boolean;
}

export interface ProviderStatus {
  id: string;
  name: string;
  url: string;
  reachable: boolean;
  local: boolean;
  requiresKey: boolean;
  hasKey: boolean;
  models: ModelInfo[];
  error: string | null;
}

export interface SourceRef {
  title: string;
  url: string;
  publisher: string;
  published: string | null;
  accessed: string;
  kind: string;
}

export interface MessageMeta {
  model?: string | null;
  provider?: string | null;
  local?: boolean | null;
  tokens?: number | null;
  elapsedMs?: number | null;
  error?: string | null;
  sources: SourceRef[];
  usedKnowledge: boolean;
}

export interface Message {
  id: string;
  conversationId: string;
  role: "user" | "assistant" | "system";
  content: string;
  createdAt: string;
  meta: MessageMeta;
}

export interface Conversation {
  id: string;
  title: string;
  projectId: string | null;
  model: string | null;
  createdAt: string;
  updatedAt: string;
  pinned: boolean;
  messageCount: number;
  preview: string;
}

export interface ConversationDetail {
  conversation: Conversation;
  messages: Message[];
}

export interface Document {
  id: string;
  title: string;
  path: string;
  kind: string;
  bytes: number;
  hash: string;
  pages: number;
  addedAt: string;
  chunks: number;
  embeddingModel: string | null;
  sourcePath: string | null;
  sourceMtime: number | null;
  stale: boolean;
}

export interface SearchHit {
  documentId: string;
  documentTitle: string;
  chunkId: string;
  page: number | null;
  score: number;
  snippet: string;
  kind: string;
}

export interface ImportReport {
  imported: Document[];
  skipped: string[];
  failed: string[];
  embedded: number;
  ocred: number;
}

export interface ChecklistItem {
  id: string;
  text: string;
  done: boolean;
}

export interface Task {
  id: string;
  title: string;
  notes: string;
  status: "open" | "doing" | "done";
  priority: "low" | "normal" | "high";
  dueAt: string | null;
  projectId: string | null;
  checklist: ChecklistItem[];
  createdAt: string;
  updatedAt: string;
  completedAt: string | null;
}

export interface TaskCounts {
  open: number;
  doing: number;
  done: number;
  overdue: number;
}

export type Trigger =
  | { kind: "manual" }
  | { kind: "startup" }
  | { kind: "interval"; minutes: number }
  | { kind: "daily"; time: string };

export interface StepCondition {
  contains?: string | null;
  equals?: string | null;
  notEmpty?: boolean;
}

export interface Step {
  tool: string;
  args: Record<string, unknown>;
  label: string;
  when?: StepCondition | null;
  retries: number;
  retryDelaySecs: number;
}

export interface Automation {
  id: string;
  name: string;
  description: string;
  trigger: Trigger;
  steps: Step[];
  enabled: boolean;
  lastRunAt: string | null;
  nextRunAt: string | null;
  createdAt: string;
  awaitingApproval: boolean;
}

export interface RunStep {
  index: number;
  tool: string;
  label: string;
  status: "ok" | "failed" | "skipped" | "pending" | "awaiting_approval";
  detail: string;
  at: string;
}

export interface Run {
  id: string;
  automationId: string;
  automationName: string;
  startedAt: string;
  finishedAt: string | null;
  status: "running" | "ok" | "failed" | "awaiting_approval" | "cancelled";
  log: RunStep[];
}

export interface Approval {
  id: string;
  runId: string | null;
  kind: string;
  title: string;
  detail: string;
  status: "pending" | "approved" | "denied" | "expired";
  createdAt: string;
  expiresAt: string | null;
}

export interface ToolArg {
  name: string;
  label: string;
  kind: "text" | "path" | "number" | "bool" | "select";
  required: boolean;
  placeholder: string | null;
}

export interface ToolInfo {
  name: string;
  title: string;
  description: string;
  risk: "safe" | "approval" | "network";
  args: ToolArg[];
  available: boolean;
  unavailableReason: string | null;
}

export interface ToolOutcome {
  ok: boolean;
  summary: string;
  data: unknown;
  approvalId: string | null;
  needsApproval: boolean;
}

export interface ScriptEntry {
  id: string;
  name: string;
  interpreter: string;
  path: string;
  args: string[];
  createdAt: string;
}

export interface Note {
  id: string;
  title: string;
  body: string;
  createdAt: string;
  updatedAt: string;
}

export interface AuditEntry {
  id: number;
  at: string;
  kind: string;
  summary: string;
  detail: string;
  decision: string;
}

export interface SystemStats {
  cpuPercent: number;
  memUsedBytes: number;
  memTotalBytes: number;
  diskFreeBytes: number;
  diskTotalBytes: number;
  appMemBytes: number;
  processCount: number;
  uptimeSecs: number;
}

export interface Counts {
  conversations: number;
  documents: number;
  tasksOpen: number;
  automations: number;
}

export interface Bootstrap {
  settings: Settings;
  providers: ProviderStatus[];
  appVersion: string;
  dataDir: string;
  dbBytes: number;
  libraryBytes: number;
  hasApiKey: boolean;
  keyStore: string;
  stats: SystemStats;
  counts: Counts;
  pendingApprovals: Approval[];
}

export interface ResearchResult {
  question: string;
  answer: string;
  sources: SourceRef[];
  generatedBy: string;
  notes: string[];
  elapsedMs: number;
  searchedAt: string;
}

export interface SavedResearch {
  id: string;
  question: string;
  answer: string;
  sources: SourceRef[];
  createdAt: string;
}

export interface BackupSummary {
  path: string;
  bytes: number;
  conversations: number;
  documents: number;
  tasks: number;
  automations: number;
  encrypted: boolean;
  createdAt: string;
}

export interface DataSummary {
  dataDir: string;
  dbBytes: number;
  libraryBytes: number;
  libraryFiles: number;
  exportsBytes: number;
  trashBytes: number;
}

export interface AppError {
  kind: string;
  message: string;
}

export interface Project {
  id: string;
  name: string;
  createdAt: string;
  conversationCount: number;
}

export interface PluginArg {
  name: string;
  label: string;
  kind: "text" | "path" | "number" | "bool";
  required: boolean;
  placeholder: string | null;
}

export interface PluginTool {
  pluginId: string;
  pluginName: string;
  name: string;
  description: string;
  permissions: string[];
  args: PluginArg[];
  verified: boolean;
}

export interface PluginInfo {
  id: string;
  name: string;
  version: string;
  description: string;
  permissions: string[];
  verified: boolean;
  enabled: boolean;
  installedAt: string;
  tools: PluginTool[];
  signature: string | null;
}

export interface BackupRecord {
  id: string;
  path: string;
  bytes: number;
  encrypted: boolean;
  createdAt: string;
}

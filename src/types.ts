export interface AccountProfile {
  id: string;
  name: string;
  email: string | null;
  note: string;
  color: string;
  retryAfter: string | null;
  lastUsedAt: string | null;
  hasVault: boolean;
  isActive: boolean;
}

export type CodexAccountKind = "oauth" | "api";

export interface CodexQuotaWindow {
  usedPercent: number;
  limitWindowSeconds: number | null;
  resetAfterSeconds: number | null;
  resetAt: number | null;
}

export interface CodexAccountQuota {
  planType: string | null;
  allowed: boolean;
  limitReached: boolean;
  primary: CodexQuotaWindow | null;
  secondary: CodexQuotaWindow | null;
  hasCredits: boolean;
  unlimitedCredits: boolean;
  creditsBalance: string | null;
  fetchedAt: string;
  error: string | null;
}

export interface CodexAccountProfile {
  id: string;
  name: string;
  kind: CodexAccountKind;
  email: string | null;
  planType: string | null;
  chatgptAccountId: string | null;
  baseUrl: string | null;
  model: string | null;
  reasoningEffort: string | null;
  requiresOpenaiAuth: boolean;
  disableResponseStorage: boolean | null;
  note: string;
  color: string;
  lastUsedAt: string | null;
  hasVault: boolean;
  isActive: boolean;
  importSourceId: string | null;
  lastQuota: CodexAccountQuota | null;
}

export interface CodexLiveStatus {
  authMode: "chatgpt" | "apikey" | "none" | string;
  email: string | null;
  planType: string | null;
  chatgptAccountId: string | null;
  modelProvider: string | null;
  baseUrl: string | null;
  model: string | null;
  reasoningEffort: string | null;
  codexRunning: boolean;
  codexCliAvailable: boolean;
  ccSwitchDetected: boolean;
  unifyHistoryOnSwitch: boolean;
  autoRestartOnSwitch: boolean;
  matchedAccountId: string | null;
}

export interface CodexSwitchResult {
  account: CodexAccountProfile;
  writtenBackPrevious: string | null;
  unifiedThreads: number;
  unifiedSessions: number;
  backupCreated: string | null;
  codexRunning: boolean;
  restartedCodex: boolean;
  restartMessage: string | null;
}

export interface CodexHistoryUnifyResult {
  unifiedThreads: number;
  unifiedSessions: number;
  backupCreated: string | null;
}

export interface CcSwitchImportResult {
  importedOauth: number;
  updatedOauth?: number;
  importedApi: number;
  skippedDuplicates: number;
  warnings: string[];
}

export interface ModelPrice {
  inputPerMillion: number;
  outputPerMillion: number;
  cacheReadPerMillion: number;
  cacheWritePerMillion: number;
}

export type UsageSource = "agy" | "codex_session" | "codex_bridge" | string;
export type UsageSourceFilter = "ALL" | "agy" | "codex" | "codex_session" | "codex_bridge";

export interface UsageCallRecord {
  id: string;
  conversationId: string;
  source?: UsageSource;
  workspace: string;
  timestamp: number;
  timeText: string;
  timeUncertain?: boolean;
  model: string;
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
  costUsd: number;
  tps: number | null;
  ttftSec: number | null;
}

export interface HourlyBucket {
  hour: number;
  label: string;
  totalTokens: number;
  calls: number;
}

export interface UsageDashboard {
  rangeLabel: string;
  totalCostUsd: number;
  totalCalls: number;
  totalTokens: number;
  totalInputTokens: number;
  totalOutputTokens: number;
  totalCacheReadTokens: number;
  totalCacheWriteTokens: number;
  cacheHitRate: number;
  modelCount: number;
  models: string[];
  hourly: HourlyBucket[];
  records: UsageCallRecord[];
  lastUpdated: string;
  scannedDbCount: number;
  scannedCodexSessionCount?: number;
  scannedBridgeUsageCount?: number;
}

export interface CustomOpenApp {
  id: string;
  name: string;
  exePath: string;
  argsTemplate: string;
}

export interface DetectedOpenApp {
  id: string;
  name: string;
  icon: string;
  kind: string;
  exePath: string;
  isCustom: boolean;
}

export interface ProxyDiagnostic {
  systemProxyEnabled: boolean;
  systemProxyRaw: string | null;
  resolvedProxyUrl: string | null;
  hostPort: string | null;
  reachable: boolean;
  latencyMs: number | null;
  statusCode: "ok" | "unreachable" | "system_disabled" | "empty_manual" | "invalid_url" | string;
}

export type CodexReviewEntry = "auto" | "show" | "hide";
export type ChristmasThemePreset = "aurora" | "fireside" | "frost";
export type ChristmasSnowIntensity = "off" | "light" | "normal" | "heavy";

export interface EnhancementConfig {
  codexReviewEntry: CodexReviewEntry;
  localizeZh: boolean;
  translateThoughtZh: boolean;
  showMetricsBar: boolean;
  watchdogEnabled: boolean;
  watchdogNewChat: boolean;
  watchdogIdleSec: number;
  watchdogCountdownSec: number;
  watchdogMaxRetriesPerTask: number;
  minimizeToTray: boolean;
  fileContextMenu: boolean;
  quickPhrasesEnabled: boolean;
  quickPhrases: string[];
  customOpenApps: CustomOpenApp[];
  proxyEnabled: boolean;
  proxyMode: string;
  proxyUrl: string;
  proxyDisableQuic: boolean;
  christmasThemeEnabled: boolean;
  christmasThemePreset: ChristmasThemePreset;
  christmasSnowIntensity: ChristmasSnowIntensity;
  christmasOpticalPrism: boolean;
  christmasFairyLights: boolean;
  christmasContextVial: boolean;
  christmasHomeDashboard: boolean;
}

export interface SystemStatus {
  agyExePath: string | null;
  agyVersion: string;
  agyRunning: boolean;
  agyPidCount: number;
  cdpConnected: boolean;
  cdpPort: number | null;
  usageLastUpdated: string | null;
  lastWatchdogEvent: string | null;
  activeAccountName: string | null;
}

export interface MonitoredSessionView {
  conversationId: string;
  shortId: string;
  title: string;
  turnUserIdx: number;
  maxStepIdx: number;
  turnPayloadBytes: number;
  signature: string;
  idleSec: number;
  idleThresholdSec: number;
  isForeground: boolean;
  inSidebar: boolean;
  toolRunning: boolean;
  isStalled: boolean;
  alerted: boolean;
  lastProgressEpochMs: number;
  ackedTimerResetSeq?: number;
}

export interface WatchdogMonitorSnapshot {
  watchdogEnabled: boolean;
  idleThresholdSec: number;
  updatedAtEpochMs: number;
  sessions: MonitoredSessionView[];
  stalledBackground: MonitoredSessionView[];
}

export interface CodexDiagnostic {
  code: string;
  detail?: string | null;
}

export interface CodexConfigValues {
  executionSandbox?: "workspace-write" | "danger-full-access";
  executionNetworkAccess?: boolean;
  reuseThread?: boolean;
  ephemeralThreads?: boolean;
  defaultModel?: string;
  apiBaseUrl?: string;
  defaultExecutionEffort?: string;
  defaultPlanEffort?: string;
  defaultDiffEffort?: string;
  defaultDiffMode?: string;
  waitSeconds?: number;
  maxHistoryEntries?: number;
  enableHistoryLog?: boolean;
  allowProjectPolicyOverrides?: boolean;
  customInstructions?: string;
  ignorePaths?: string[];
}

export interface CodexConfigSnapshot {
  revision: string | null;
  editable: boolean;
  canReset: boolean;
  values: CodexConfigValues;
  diagnostics: CodexDiagnostic[];
}

export interface CodexReviewSettings {
  configPath: string;
  config: CodexConfigSnapshot;
  plugin: {
    path: string;
    installed: boolean;
    version: string | null;
    diagnostic: CodexDiagnostic | null;
  };
}

export type CodexConfigChange =
  | { action: "save"; revision: string; changes: Record<string, string | number | string[] | boolean | null> }
  | { action: "reset"; revision: string };

export interface CodexConfigWrite {
  config: CodexConfigSnapshot;
  backupPath: string | null;
}

export type CodexCategory = "RUNNING" | "APPROVE" | "WARN" | "BLOCK" | "FAILED" | "CANCELLED" | "EXECUTED" | "OTHER";

export interface CodexHistoryUsage {
  calls: number;
  inputTokens: number;
  uncachedInputTokens: number;
  cachedInputTokens: number;
  cacheWriteInputTokens: number;
  outputTokens: number;
  reasoningOutputTokens: number;
  totalTokens: number;
  cacheHitRate: number;
}

export interface CodexHistoryEntry {
  timestamp: string;
  jobId: string;
  cwd: string;
  category: CodexCategory;
  kind: string | null;
  mode: string | null;
  threadId: string | null;
  model: string | null;
  findingsCount: number | null;
  durationMs: number | null;
  summary: string | null;
  error: string | null;
  usage?: CodexHistoryUsage | null;
}

export interface CodexHistorySnapshot {
  entries: CodexHistoryEntry[];
  projects: { key: string; path: string }[];
  counts: Partial<Record<CodexCategory, number>>;
  total: number;
  matches: number;
  invalidLines: number;
  truncated: boolean;
  projectsTruncated: boolean;
}

export interface CodexHealthReport {
  ready: boolean;
  binary: { path: string; source: string; version: string | null } | null;
  handshakeMs: number | null;
  defaultModel: string | null;
  models: { id: string; efforts: string[] }[];
  storage: { historyCount: number };
  notes: string[];
}

export type TabKey = "usage" | "accounts" | "enhancements" | "codexReview" | "status";

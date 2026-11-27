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

export interface ModelPrice {
  inputPerMillion: number;
  outputPerMillion: number;
  cacheReadPerMillion: number;
  cacheWritePerMillion: number;
}

export interface UsageCallRecord {
  id: string;
  conversationId: string;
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

export interface EnhancementConfig {
  localizeZh: boolean;
  translateThoughtZh: boolean;
  showMetricsBar: boolean;
  watchdogEnabled: boolean;
  watchdogIdleSec: number;
  watchdogCountdownSec: number;
  watchdogMaxRetriesPerTask: number;
  minimizeToTray: boolean;
  fileContextMenu: boolean;
  customOpenApps: CustomOpenApp[];
  proxyEnabled: boolean;
  proxyMode: string;
  proxyUrl: string;
  proxyDisableQuic: boolean;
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
}

export interface WatchdogMonitorSnapshot {
  watchdogEnabled: boolean;
  idleThresholdSec: number;
  updatedAtEpochMs: number;
  sessions: MonitoredSessionView[];
  stalledBackground: MonitoredSessionView[];
}

export type TabKey = "usage" | "accounts" | "enhancements" | "status";

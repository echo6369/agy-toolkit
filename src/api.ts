import { invoke } from "@tauri-apps/api/core";
import type {
  AccountProfile,
  CodexCategory,
  CodexConfigChange,
  CodexConfigWrite,
  CodexHealthReport,
  CodexHistorySnapshot,
  CodexReviewSettings,
  DetectedOpenApp,
  EnhancementConfig,
  ModelPrice,
  ProxyDiagnostic,
  SystemStatus,
  UsageDashboard,
  WatchdogMonitorSnapshot,
} from "./types";

export const api = {
  getAccounts: () => invoke<AccountProfile[]>("get_accounts"),
  getCurrentLoginEmail: () => invoke<string | null>("get_current_login_email"),
  addAccount: (payload: {
    name: string;
    note: string;
    color: string;
    captureNow: boolean;
  }) => invoke<AccountProfile>("add_account", payload),
  updateAccount: (payload: {
    id: string;
    name: string;
    note: string;
    color: string;
    retryAfter: string | null;
  }) => invoke<AccountProfile>("update_account", payload),
  captureAccountCredential: (id: string) =>
    invoke<AccountProfile>("capture_account_credential", { id }),
  switchAccount: (id: string) => invoke<AccountProfile>("switch_account", { id }),
  deleteAccount: (id: string) => invoke<void>("delete_account", { id }),

  getUsageDashboard: (
    range: string,
    modelFilter: string | null,
    sourceFilter: string | null = null
  ) =>
    invoke<UsageDashboard>("get_usage_dashboard", {
      range,
      modelFilter,
      sourceFilter,
    }),
  getModelPrices: () => invoke<Record<string, ModelPrice>>("get_model_prices"),
  saveModelPrices: (prices: Record<string, ModelPrice>) =>
    invoke<void>("save_model_prices", { prices }),

  getEnhancementConfig: () => invoke<EnhancementConfig>("get_enhancement_config"),
  saveEnhancementConfig: (config: EnhancementConfig) =>
    invoke<string>("save_enhancement_config", { config }),
  applyEnhancementsNow: () => invoke<string>("apply_enhancements_now"),
  getDetectedOpenApps: () => invoke<DetectedOpenApp[]>("get_detected_open_apps"),
  inspectProxyStatus: (mode: string, manualUrl: string) =>
    invoke<ProxyDiagnostic>("inspect_proxy_status", { mode, manualUrl }),

  getMonitoredSessions: () =>
    invoke<WatchdogMonitorSnapshot>("get_monitored_sessions"),
  detectCodexReviewAvailable: () => invoke<boolean>("detect_codex_review_available"),
  fetchCodexModels: (baseUrl: string, apiKey: string) =>
    invoke<string[]>("fetch_codex_models", { baseUrl, apiKey }),
  getCodexReviewSettings: () =>
    invoke<CodexReviewSettings>("get_codex_review_settings"),
  writeCodexReviewSettings: (change: CodexConfigChange) =>
    invoke<CodexConfigWrite>("write_codex_review_settings", { change }),
  getCodexReviewHistory: (project: string | null, category: CodexCategory | null) =>
    invoke<CodexHistorySnapshot>("get_codex_review_history", { project, category }),
  runCodexReviewHealth: () =>
    invoke<CodexHealthReport>("run_codex_review_health"),
  getSystemStatus: () => invoke<SystemStatus>("get_system_status"),
  restartCurrentAgy: () => invoke<{ appliedProxyUrl: string | null }>("restart_current_agy"),
};

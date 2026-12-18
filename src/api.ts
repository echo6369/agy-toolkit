import { invoke } from "@tauri-apps/api/core";
import type {
  AccountProfile,
  CcSwitchImportResult,
  CodexAccountProfile,
  CodexCategory,
  CodexConfigChange,
  CodexConfigWrite,
  CodexHealthReport,
  CodexHistorySnapshot,
  CodexHistoryUnifyResult,
  CodexLiveStatus,
  CodexReviewSettings,
  CodexSwitchResult,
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

  getCodexAccounts: () => invoke<CodexAccountProfile[]>("get_codex_accounts"),
  getCodexLiveStatus: () => invoke<CodexLiveStatus>("get_codex_live_status"),
  setCodexUnifyHistoryOnSwitch: (enabled: boolean) =>
    invoke<boolean>("set_codex_unify_history_on_switch", { enabled }),
  setCodexAutoRestartOnSwitch: (enabled: boolean) =>
    invoke<boolean>("set_codex_auto_restart_on_switch", { enabled }),
  captureCurrentCodexAccount: (payload: {
    name: string | null;
    note: string;
    color: string;
  }) => invoke<CodexAccountProfile>("capture_current_codex_account", payload),
  recaptureCodexOauthAccount: (id: string) =>
    invoke<CodexAccountProfile>("recapture_codex_oauth_account", { id }),
  loginNewCodexOauthAccount: (payload: {
    name: string | null;
    note: string;
    color: string;
  }) => invoke<CodexAccountProfile>("login_new_codex_oauth_account", payload),
  saveCodexApiAccount: (payload: {
    id: string | null;
    name: string;
    baseUrl: string;
    apiKey: string | null;
    model: string | null;
    reasoningEffort: string | null;
    requiresOpenaiAuth: boolean;
    disableResponseStorage: boolean | null;
    note: string;
    color: string;
  }) => invoke<CodexAccountProfile>("save_codex_api_account", payload),
  updateCodexAccount: (payload: {
    id: string;
    name: string;
    note: string;
    color: string;
    model: string | null;
    reasoningEffort: string | null;
    baseUrl: string | null;
    apiKey: string | null;
    requiresOpenaiAuth: boolean | null;
    disableResponseStorage: boolean | null;
  }) => invoke<CodexAccountProfile>("update_codex_account", payload),
  switchCodexAccount: (
    id: string,
    unifyHistory?: boolean,
    autoRestart?: boolean
  ) =>
    invoke<CodexSwitchResult>("switch_codex_account", {
      id,
      unifyHistory: unifyHistory ?? null,
      autoRestart: autoRestart ?? null,
    }),
  deleteCodexAccount: (id: string) => invoke<void>("delete_codex_account", { id }),
  unifyCodexHistoryNow: () =>
    invoke<CodexHistoryUnifyResult>("unify_codex_history_now"),
  importCodexFromCcSwitch: () =>
    invoke<CcSwitchImportResult>("import_codex_from_cc_switch"),
  restartCodexDesktop: () => invoke<string>("restart_codex_desktop"),
  fetchCodexAccountQuota: (id: string) =>
    invoke<CodexAccountProfile>("fetch_codex_account_quota", { id }),
  fetchAllCodexQuotas: () =>
    invoke<CodexAccountProfile[]>("fetch_all_codex_quotas"),
  warmupCodexAccount: (id: string) =>
    invoke<CodexAccountProfile>("warmup_codex_account", { id }),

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

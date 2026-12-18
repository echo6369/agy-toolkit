import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Check,
  Download,
  ExternalLink,
  Gauge,
  History,
  KeyRound,
  Mail,
  Pencil,
  Play,
  Plus,
  RefreshCw,
  Server,
  Settings2,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import { api } from "../api";
import { useI18n, type Messages } from "../i18n";
import type {
  CodexAccountProfile,
  CodexLiveStatus,
  CodexQuotaWindow,
} from "../types";

const PRESET_COLORS = [
  "#38bdf8",
  "#34d399",
  "#a78bfa",
  "#f59e0b",
  "#f472b6",
  "#60a5fa",
];

const EFFORT_OPTIONS = ["", "low", "medium", "high", "xhigh"];

function formatWindowReset(
  win: CodexQuotaWindow,
  isWeekly: boolean,
  text: Messages["codexAccounts"]
): string | null {
  if (!win.resetAt) return null;
  const resetMs = win.resetAt * 1000;
  const diffSec = Math.floor((resetMs - Date.now()) / 1000);
  if (diffSec <= 0) {
    return text.quotaResetDone;
  }
  const mins = Math.ceil(diffSec / 60);
  const days = Math.floor(mins / 1440);
  const hours = Math.floor((mins % 1440) / 60);
  const remMins = mins % 60;
  const dur =
    days > 0
      ? `${days}d ${hours}h`
      : hours > 0
        ? `${hours}h ${remMins}m`
        : `${remMins}m`;
  const dt = new Date(resetMs);
  const at = isWeekly
    ? `${String(dt.getMonth() + 1).padStart(2, "0")}-${String(dt.getDate()).padStart(2, "0")} ${String(dt.getHours()).padStart(2, "0")}:${String(dt.getMinutes()).padStart(2, "0")}`
    : `${String(dt.getHours()).padStart(2, "0")}:${String(dt.getMinutes()).padStart(2, "0")}`;
  const base = text.quotaResetIn(dur, at);
  if (
    !isWeekly &&
    win.usedPercent <= 0 &&
    win.limitWindowSeconds &&
    win.resetAfterSeconds &&
    win.resetAfterSeconds >= win.limitWindowSeconds - 5
  ) {
    return `${base}${text.quotaUnstartedHint}`;
  }
  return base;
}

function quotaBarColor(remainingPct: number): string {
  if (remainingPct <= 10) return "#f87171";
  if (remainingPct <= 30) return "#f59e0b";
  return "#34d399";
}

function formatFetchedTime(iso: string): string {
  const dt = new Date(iso);
  if (Number.isNaN(dt.getTime())) return "";
  return `${String(dt.getHours()).padStart(2, "0")}:${String(dt.getMinutes()).padStart(2, "0")}`;
}

export function CodexAccountsPanel({
  notify,
}: {
  notify: (msg: string, isError?: boolean) => void;
}) {
  const { t } = useI18n();
  const text = t.codexAccounts;

  const [accounts, setAccounts] = useState<CodexAccountProfile[]>([]);
  const [live, setLive] = useState<CodexLiveStatus | null>(null);
  const [filterKind, setFilterKind] = useState<"all" | "oauth" | "api">("all");
  const [showSettings, setShowSettings] = useState(false);
  const [showAddModal, setShowAddModal] = useState(false);
  const [addMode, setAddMode] = useState<"oauth" | "api">("oauth");

  // 新增官方 OAuth 表单
  const [oauthName, setOauthName] = useState("");
  const [oauthNote, setOauthNote] = useState("");
  const [oauthColor, setOauthColor] = useState(PRESET_COLORS[0]);

  // 新增 API 中转站表单
  const [apiName, setApiName] = useState("");
  const [apiUrl, setApiUrl] = useState("");
  const [apiKey, setApiKey] = useState("");
  const [apiModel, setApiModel] = useState("");
  const [apiEffort, setApiEffort] = useState("");
  const [apiNote, setApiNote] = useState("");
  const [apiRequiresAuth, setApiRequiresAuth] = useState(true);
  const [apiDisableStorage, setApiDisableStorage] = useState(false);
  const [apiColor, setApiColor] = useState(PRESET_COLORS[2]);

  // 编辑态
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editName, setEditName] = useState("");
  const [editNote, setEditNote] = useState("");
  const [editColor, setEditColor] = useState(PRESET_COLORS[0]);
  const [editUrl, setEditUrl] = useState("");
  const [editKey, setEditKey] = useState("");
  const [editModel, setEditModel] = useState("");
  const [editEffort, setEditEffort] = useState("");
  const [editRequiresAuth, setEditRequiresAuth] = useState(true);
  const [editDisableStorage, setEditDisableStorage] = useState(false);

  // 操作忙态
  const [busyId, setBusyId] = useState<string | null>(null);
  const [quotaBusyId, setQuotaBusyId] = useState<string | null>(null);
  const [warmupBusyId, setWarmupBusyId] = useState<string | null>(null);
  const [globalBusy, setGlobalBusy] = useState<
    null | "capture" | "login" | "addApi" | "import" | "unify" | "restart" | "quotaAll"
  >(null);
  const [confirmDelete, setConfirmDelete] = useState<CodexAccountProfile | null>(null);

  const actionsDisabled =
    busyId !== null || quotaBusyId !== null || warmupBusyId !== null || globalBusy !== null;
  const oauthCount = accounts.filter((a) => a.kind === "oauth").length;
  const apiCount = accounts.filter((a) => a.kind === "api").length;
  const hasOauthVault = accounts.some((a) => a.kind === "oauth" && a.hasVault);

  const visibleAccounts = accounts.filter((a) => {
    if (filterKind === "all") return true;
    return a.kind === filterKind;
  });

  const load = async () => {
    try {
      const [list, status] = await Promise.all([
        api.getCodexAccounts(),
        api.getCodexLiveStatus(),
      ]);
      setAccounts(list);
      setLive(status);
    } catch (e) {
      notify(String(e), true);
    }
  };

  useEffect(() => {
    load();
  }, []);

  const handleToggleUnify = async (enabled: boolean) => {
    try {
      await api.setCodexUnifyHistoryOnSwitch(enabled);
      setLive((prev) => (prev ? { ...prev, unifyHistoryOnSwitch: enabled } : prev));
      notify(text.unifySettingSaved(enabled));
    } catch (e) {
      notify(String(e), true);
    }
  };

  const handleToggleAutoRestart = async (enabled: boolean) => {
    try {
      await api.setCodexAutoRestartOnSwitch(enabled);
      setLive((prev) => (prev ? { ...prev, autoRestartOnSwitch: enabled } : prev));
      notify(text.autoRestartSettingSaved(enabled));
    } catch (e) {
      notify(String(e), true);
    }
  };

  const handleUnifyNow = async () => {
    setGlobalBusy("unify");
    try {
      const res = await api.unifyCodexHistoryNow();
      notify(text.unifyDone(res.unifiedThreads, res.unifiedSessions));
    } catch (e) {
      notify(String(e), true);
    } finally {
      setGlobalBusy(null);
    }
  };

  const handleImportCcSwitch = async () => {
    setGlobalBusy("import");
    try {
      const res = await api.importCodexFromCcSwitch();
      notify(
        text.importCcDone(
          res.importedOauth,
          res.updatedOauth ?? 0,
          res.importedApi,
          res.skippedDuplicates
        )
      );
      await load();
    } catch (e) {
      notify(String(e), true);
    } finally {
      setGlobalBusy(null);
    }
  };

  const handleRestartCodex = async () => {
    setGlobalBusy("restart");
    try {
      const msg = await api.restartCodexDesktop();
      notify(msg);
      await load();
    } catch (e) {
      notify(String(e), true);
    } finally {
      setGlobalBusy(null);
    }
  };

  const handleCheckQuota = async (acc: CodexAccountProfile) => {
    setQuotaBusyId(acc.id);
    try {
      const updated = await api.fetchCodexAccountQuota(acc.id);
      setAccounts((prev) => prev.map((x) => (x.id === updated.id ? updated : x)));
      notify(text.quotaSingleOk(updated.name));
    } catch (e) {
      notify(String(e), true);
    } finally {
      setQuotaBusyId(null);
    }
  };

  const handleWarmup = async (acc: CodexAccountProfile) => {
    setWarmupBusyId(acc.id);
    try {
      const updated = await api.warmupCodexAccount(acc.id);
      setAccounts((prev) => prev.map((x) => (x.id === updated.id ? updated : x)));
      notify(text.warmupDoneMsg(updated.name));
    } catch (e) {
      notify(String(e), true);
    } finally {
      setWarmupBusyId(null);
    }
  };

  const handleCheckAllQuotas = async () => {
    setGlobalBusy("quotaAll");
    try {
      const updatedList = await api.fetchAllCodexQuotas();
      setAccounts(updatedList);
      const oauths = updatedList.filter((a) => a.kind === "oauth" && a.hasVault);
      const failCount = oauths.filter((a) => a.lastQuota?.error).length;
      const okCount = oauths.length - failCount;
      notify(text.quotaBatchDone(okCount, failCount), failCount > 0 && okCount === 0);
    } catch (e) {
      notify(String(e), true);
    } finally {
      setGlobalBusy(null);
    }
  };

  const handleCaptureCurrent = async () => {
    setGlobalBusy("capture");
    try {
      const created = await api.captureCurrentCodexAccount({
        name: oauthName.trim() || null,
        note: oauthNote,
        color: oauthColor,
      });
      setOauthName("");
      setOauthNote("");
      setShowAddModal(false);
      notify(text.capturedMsg(created.name, created.email));
      await load();
    } catch (e) {
      notify(String(e), true);
    } finally {
      setGlobalBusy(null);
    }
  };

  const handleOfficialLogin = async () => {
    setGlobalBusy("login");
    try {
      const created = await api.loginNewCodexOauthAccount({
        name: oauthName.trim() || null,
        note: oauthNote,
        color: oauthColor,
      });
      setOauthName("");
      setOauthNote("");
      setShowAddModal(false);
      notify(text.loggedInMsg(created.name, created.email));
      await load();
    } catch (e) {
      notify(String(e), true);
    } finally {
      setGlobalBusy(null);
    }
  };

  const handleAddApi = async () => {
    setGlobalBusy("addApi");
    try {
      const created = await api.saveCodexApiAccount({
        id: null,
        name: apiName,
        baseUrl: apiUrl,
        apiKey: apiKey,
        model: apiModel.trim() || null,
        reasoningEffort: apiEffort || null,
        requiresOpenaiAuth: apiRequiresAuth,
        disableResponseStorage: apiDisableStorage ? true : null,
        note: apiNote,
        color: apiColor,
      });
      setApiName("");
      setApiUrl("");
      setApiKey("");
      setApiModel("");
      setApiEffort("");
      setApiNote("");
      setApiRequiresAuth(true);
      setApiDisableStorage(false);
      setShowAddModal(false);
      notify(text.savedApiMsg(created.name));
      await load();
    } catch (e) {
      notify(String(e), true);
    } finally {
      setGlobalBusy(null);
    }
  };

  const handleSwitch = async (acc: CodexAccountProfile) => {
    setBusyId(acc.id);
    try {
      const autoRestart = live?.autoRestartOnSwitch ?? true;
      const res = await api.switchCodexAccount(
        acc.id,
        live?.unifyHistoryOnSwitch ?? true,
        autoRestart
      );
      notify(
        text.switchedMsg(
          res.account.name,
          res.writtenBackPrevious,
          res.unifiedThreads,
          res.codexRunning,
          res.restartedCodex,
          res.restartMessage
        )
      );
      await load();
    } catch (e) {
      notify(String(e), true);
    } finally {
      setBusyId(null);
    }
  };

  const handleRecapture = async (acc: CodexAccountProfile) => {
    setBusyId(acc.id);
    try {
      const updated = await api.recaptureCodexOauthAccount(acc.id);
      notify(text.capturedMsg(updated.name, updated.email));
      await load();
    } catch (e) {
      notify(String(e), true);
    } finally {
      setBusyId(null);
    }
  };

  const startEdit = (acc: CodexAccountProfile) => {
    setEditingId(acc.id);
    setEditName(acc.name);
    setEditNote(acc.note);
    setEditColor(acc.color);
    setEditUrl(acc.baseUrl || "");
    setEditKey("");
    setEditModel(acc.model || "");
    setEditEffort(acc.reasoningEffort || "");
    setEditRequiresAuth(acc.requiresOpenaiAuth);
    setEditDisableStorage(acc.disableResponseStorage === true);
  };

  const saveEdit = async (acc: CodexAccountProfile) => {
    setBusyId(acc.id);
    try {
      const updated = await api.updateCodexAccount({
        id: acc.id,
        name: editName,
        note: editNote,
        color: editColor,
        model: editModel.trim() || null,
        reasoningEffort: editEffort || null,
        baseUrl: acc.kind === "api" ? editUrl.trim() || null : null,
        apiKey: acc.kind === "api" && editKey.trim() ? editKey.trim() : null,
        requiresOpenaiAuth: acc.kind === "api" ? editRequiresAuth : null,
        disableResponseStorage:
          acc.kind === "api" ? (editDisableStorage ? true : null) : null,
      });
      setEditingId(null);
      notify(text.updatedMsg(updated.name));
      await load();
    } catch (e) {
      notify(String(e), true);
    } finally {
      setBusyId(null);
    }
  };

  const executeDelete = async (acc: CodexAccountProfile) => {
    setBusyId(acc.id);
    try {
      await api.deleteCodexAccount(acc.id);
      notify(text.deletedMsg(acc.name));
      await load();
    } catch (e) {
      notify(String(e), true);
    } finally {
      setBusyId(null);
    }
  };

  const liveSummary = !live
    ? "..."
    : live.authMode === "chatgpt"
      ? text.liveOfficial(live.email, live.planType)
      : live.authMode === "apikey"
        ? text.liveApi(live.baseUrl, live.model)
        : text.liveNone;

  return (
    <>
      {/* 极简一行顶栏：实时状态 + 核心操作 */}
      <div className="codex-topbar">
        <div className="codex-live-group">
          <span
            className={`codex-status-dot ${live?.codexRunning ? "on" : "off"}`}
            title={
              live?.codexRunning
                ? text.codexRunningBadge
                : text.codexStoppedBadge
            }
          />
          <span
            className="mono"
            style={{
              fontSize: 12.5,
              color: "#cbd5e1",
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
              maxWidth: 420,
            }}
            title={liveSummary}
          >
            {liveSummary}
          </span>
        </div>

        <div className="toolbar" style={{ gap: 6 }}>
          {hasOauthVault && (
            <button
              className="btn"
              style={{ padding: "5px 10px", fontSize: 12.5 }}
              disabled={actionsDisabled}
              onClick={handleCheckAllQuotas}
            >
              <Gauge size={13} />
              {globalBusy === "quotaAll"
                ? text.checkingAllQuotasBtn
                : text.checkAllQuotasBtn}
            </button>
          )}
          <button
            className="btn"
            style={{ padding: "5px 10px", fontSize: 12.5 }}
            disabled={actionsDisabled}
            onClick={handleRestartCodex}
          >
            <RefreshCw size={13} />
            {globalBusy === "restart"
              ? text.restartingCodexBtn
              : text.restartCodexBtn}
          </button>
          <button
            className="btn"
            style={{
              padding: "5px 10px",
              fontSize: 12.5,
              borderColor: showSettings
                ? "rgba(56, 189, 248, 0.45)"
                : undefined,
              color: showSettings ? "#7dd3fc" : undefined,
            }}
            onClick={() => setShowSettings((v) => !v)}
          >
            <Settings2 size={13} /> {text.settingsBtn}
          </button>
          <button
            className="btn btn-primary"
            style={{ padding: "5px 11px", fontSize: 12.5 }}
            disabled={actionsDisabled}
            onClick={() => setShowAddModal(true)}
          >
            <Plus size={14} /> {text.addAccountBtn}
          </button>
        </div>
      </div>

      {/* 按需展开的切号设置与维护抽屉（默认收起，不挤占首屏） */}
      {showSettings && (
        <div className="codex-settings-drawer">
          <div className="codex-settings-row">
            <label
              style={{
                display: "flex",
                alignItems: "flex-start",
                gap: 8,
                cursor: "pointer",
                flex: 1,
                minWidth: 260,
              }}
            >
              <input
                type="checkbox"
                style={{ marginTop: 3 }}
                checked={live?.unifyHistoryOnSwitch ?? true}
                onChange={(e) => handleToggleUnify(e.target.checked)}
              />
              <div>
                <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                  {text.unifySwitchLabel}
                </div>
                <div style={{ fontSize: 11.5, color: "var(--muted)" }}>
                  {text.unifySwitchHint}
                </div>
              </div>
            </label>
            <div className="toolbar" style={{ gap: 6 }}>
              <button
                className="btn"
                style={{ fontSize: 12, padding: "4px 9px" }}
                disabled={actionsDisabled}
                onClick={handleUnifyNow}
              >
                <History size={13} /> {text.unifyNowBtn}
              </button>
              {live?.ccSwitchDetected && (
                <button
                  className="btn"
                  style={{ fontSize: 12, padding: "4px 9px" }}
                  disabled={actionsDisabled}
                  onClick={handleImportCcSwitch}
                >
                  <Download size={13} />
                  {globalBusy === "import"
                    ? text.importingCcBtn
                    : text.importCcBtn}
                </button>
              )}
            </div>
          </div>

          <label
            style={{
              display: "flex",
              alignItems: "flex-start",
              gap: 8,
              cursor: "pointer",
              paddingTop: 8,
              borderTop: "1px solid var(--border)",
            }}
          >
            <input
              type="checkbox"
              style={{ marginTop: 3 }}
              checked={live?.autoRestartOnSwitch ?? true}
              onChange={(e) => handleToggleAutoRestart(e.target.checked)}
            />
            <div>
              <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                {text.autoRestartLabel}
              </div>
              <div style={{ fontSize: 11.5, color: "var(--muted)" }}>
                {text.autoRestartHint}
              </div>
            </div>
          </label>
        </div>
      )}

      {/* 轻量分类筛选条（仅当同时存在官方号和中转站时显示） */}
      {oauthCount > 0 && apiCount > 0 && (
        <div className="codex-filter-bar">
          <div className="codex-filter-pills">
            <button
              className={`codex-filter-pill ${filterKind === "all" ? "active" : ""}`}
              onClick={() => setFilterKind("all")}
            >
              {text.filterAll} ({accounts.length})
            </button>
            <button
              className={`codex-filter-pill ${filterKind === "oauth" ? "active" : ""}`}
              onClick={() => setFilterKind("oauth")}
            >
              {text.filterOauth} ({oauthCount})
            </button>
            <button
              className={`codex-filter-pill ${filterKind === "api" ? "active" : ""}`}
              onClick={() => setFilterKind("api")}
            >
              {text.filterApi} ({apiCount})
            </button>
          </div>
        </div>
      )}

      {/* Codex 账号列表（首屏核心视觉区） */}
      <div style={{ display: "grid", gap: 10 }}>
        {visibleAccounts.length === 0 ? (
          <div
            className="card"
            style={{
              textAlign: "center",
              color: "var(--muted)",
              padding: "32px 20px",
              display: "grid",
              gap: 12,
              justifyItems: "center",
            }}
          >
            <div>{text.emptyList}</div>
            <div className="toolbar">
              {live?.ccSwitchDetected && (
                <button
                  className="btn"
                  disabled={actionsDisabled}
                  onClick={handleImportCcSwitch}
                >
                  <Download size={14} />
                  {globalBusy === "import"
                    ? text.importingCcBtn
                    : text.importCcBtn}
                </button>
              )}
              <button
                className="btn btn-primary"
                disabled={actionsDisabled}
                onClick={() => setShowAddModal(true)}
              >
                <Plus size={14} /> {text.addAccountBtn}
              </button>
            </div>
          </div>
        ) : (
          visibleAccounts.map((acc) => {
            // 避免名称里已经包含完整邮箱时在副标题又重复显示一次
            const nameAlreadyHasEmail =
              acc.email &&
              acc.name.toLowerCase().includes(acc.email.toLowerCase());
            const displaySubEmail = nameAlreadyHasEmail ? null : acc.email;
            const fetchedTime = acc.lastQuota
              ? formatFetchedTime(acc.lastQuota.fetchedAt)
              : "";

            return (
              <div
                key={acc.id}
                className={`codex-account-card ${acc.isActive ? "is-active" : ""}`}
              >
                <div className="codex-card-header">
                  {editingId === acc.id ? (
                    <div
                      style={{
                        display: "grid",
                        gap: 8,
                        flex: 1,
                        minWidth: 300,
                      }}
                    >
                      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                        <input
                          className="input"
                          style={{ width: 170 }}
                          value={editName}
                          onChange={(e) => setEditName(e.target.value)}
                          placeholder={t.accounts.editNamePlaceholder}
                          autoFocus
                        />
                        <input
                          className="input"
                          style={{ flex: 1, minWidth: 160 }}
                          value={editNote}
                          onChange={(e) => setEditNote(e.target.value)}
                          placeholder={t.accounts.editNotePlaceholder}
                        />
                        <input
                          className="input mono"
                          style={{ width: 150 }}
                          value={editModel}
                          onChange={(e) => setEditModel(e.target.value)}
                          placeholder={text.apiModelPlaceholder}
                        />
                        <select
                          className="select"
                          style={{ width: 110 }}
                          value={editEffort}
                          onChange={(e) => setEditEffort(e.target.value)}
                        >
                          <option value="">{text.apiEffortPlaceholder}</option>
                          {EFFORT_OPTIONS.filter(Boolean).map((ef) => (
                            <option key={ef} value={ef}>
                              {ef}
                            </option>
                          ))}
                        </select>
                      </div>
                      {acc.kind === "api" && (
                        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                          <input
                            className="input mono"
                            style={{ flex: 1, minWidth: 220 }}
                            value={editUrl}
                            onChange={(e) => setEditUrl(e.target.value)}
                            placeholder={text.apiUrlPlaceholder}
                          />
                          <input
                            className="input mono"
                            type="password"
                            style={{ width: 220 }}
                            value={editKey}
                            onChange={(e) => setEditKey(e.target.value)}
                            placeholder={text.apiKeyEditPlaceholder}
                          />
                          <label
                            style={{
                              display: "inline-flex",
                              alignItems: "center",
                              gap: 5,
                              fontSize: 12,
                              color: "var(--muted)",
                            }}
                          >
                            <input
                              type="checkbox"
                              checked={editRequiresAuth}
                              onChange={(e) => setEditRequiresAuth(e.target.checked)}
                            />
                            auth
                          </label>
                          <label
                            style={{
                              display: "inline-flex",
                              alignItems: "center",
                              gap: 5,
                              fontSize: 12,
                              color: "var(--muted)",
                            }}
                          >
                            <input
                              type="checkbox"
                              checked={editDisableStorage}
                              onChange={(e) => setEditDisableStorage(e.target.checked)}
                            />
                            no-storage
                          </label>
                        </div>
                      )}
                      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                        <span style={{ fontSize: 12, color: "var(--muted)" }}>
                          {t.accounts.colorLabel}
                        </span>
                        {PRESET_COLORS.map((c) => (
                          <button
                            key={c}
                            onClick={() => setEditColor(c)}
                            style={{
                              width: 16,
                              height: 16,
                              borderRadius: "50%",
                              background: c,
                              border:
                                editColor === c
                                  ? "2px solid #fff"
                                  : "1px solid transparent",
                              cursor: "pointer",
                            }}
                          />
                        ))}
                        <button
                          className="btn btn-primary"
                          style={{ padding: "4px 10px", fontSize: 12, marginLeft: 8 }}
                          disabled={actionsDisabled}
                          onClick={() => saveEdit(acc)}
                        >
                          <Check size={13} /> {text.saveBtn}
                        </button>
                        <button
                          className="btn"
                          style={{ padding: "4px 10px", fontSize: 12 }}
                          onClick={() => setEditingId(null)}
                        >
                          <X size={13} /> {text.cancelBtn}
                        </button>
                      </div>
                    </div>
                  ) : (
                    <>
                      <div
                        style={{
                          display: "flex",
                          alignItems: "center",
                          gap: 10,
                          minWidth: 0,
                          flex: "1 1 260px",
                        }}
                      >
                        <span
                          style={{
                            width: 10,
                            height: 10,
                            borderRadius: "50%",
                            background: acc.color,
                            flexShrink: 0,
                          }}
                        />
                        <div style={{ minWidth: 0 }}>
                          <div
                            style={{
                              display: "flex",
                              alignItems: "center",
                              gap: 7,
                              flexWrap: "wrap",
                            }}
                          >
                            <strong
                              style={{
                                fontSize: 14.5,
                                overflow: "hidden",
                                textOverflow: "ellipsis",
                                whiteSpace: "nowrap",
                                maxWidth: 340,
                              }}
                              title={acc.name}
                            >
                              {acc.name}
                            </strong>
                            <span
                              className={`pill ${
                                acc.kind === "oauth" ? "pill-green" : "pill-blue"
                              }`}
                              style={{ fontSize: 10.5, padding: "1px 7px" }}
                            >
                              {acc.kind === "oauth"
                                ? acc.planType
                                  ? `${text.kindOauthBadge} · ${acc.planType.toUpperCase()}`
                                  : text.kindOauthBadge
                                : text.kindApiBadge}
                            </span>
                            {acc.isActive && (
                              <span
                                className="pill pill-blue"
                                style={{ fontSize: 10.5, padding: "1px 7px" }}
                              >
                                {text.activeBadge}
                              </span>
                            )}
                            {!acc.hasVault && (
                              <span
                                className="pill pill-amber"
                                style={{ fontSize: 10.5, padding: "1px 7px" }}
                              >
                                {text.vaultEmptyBadge}
                              </span>
                            )}
                            {acc.lastQuota?.limitReached && (
                              <span
                                className="pill"
                                style={{
                                  background: "rgba(248, 113, 113, 0.16)",
                                  borderColor: "rgba(248, 113, 113, 0.4)",
                                  color: "#fca5a5",
                                  fontSize: 10.5,
                                  padding: "1px 7px",
                                }}
                              >
                                {text.quotaLimitReached}
                              </span>
                            )}
                          </div>
                          {(displaySubEmail ||
                            acc.baseUrl ||
                            acc.model ||
                            acc.note ||
                            fetchedTime) && (
                            <div
                              style={{
                                display: "flex",
                                alignItems: "center",
                                gap: 10,
                                flexWrap: "wrap",
                                fontSize: 12,
                                color: "var(--muted)",
                                marginTop: 3,
                              }}
                            >
                              {displaySubEmail && (
                                <span
                                  className="mono"
                                  style={{
                                    display: "inline-flex",
                                    alignItems: "center",
                                    gap: 4,
                                    color: "#cbd5e1",
                                  }}
                                >
                                  <Mail size={11.5} /> {displaySubEmail}
                                </span>
                              )}
                              {acc.baseUrl && (
                                <span className="mono" style={{ color: "#cbd5e1" }}>
                                  {acc.baseUrl}
                                </span>
                              )}
                              {acc.model && (
                                <span className="mono">
                                  {acc.model}
                                  {acc.reasoningEffort
                                    ? ` (${acc.reasoningEffort})`
                                    : ""}
                                </span>
                              )}
                              {acc.note && <span>{acc.note}</span>}
                              {acc.kind === "oauth" && fetchedTime && (
                                <span style={{ opacity: 0.75 }}>
                                  · {text.quotaUpdatedAt(fetchedTime)}
                                </span>
                              )}
                            </div>
                          )}
                        </div>
                      </div>

                      {/* 降噪操作区：次要操作紧凑图标化，突出主切换按钮 */}
                      <div className="toolbar" style={{ gap: 6 }}>
                        {acc.kind === "oauth" && (
                          <>
                            <button
                              className="codex-icon-btn"
                              disabled={
                                actionsDisabled ||
                                !acc.hasVault ||
                                live?.codexCliAvailable === false
                              }
                              onClick={() => handleWarmup(acc)}
                              title={
                                warmupBusyId === acc.id
                                  ? text.warmingUpTitle
                                  : text.warmupBtnTitle
                              }
                              style={
                                warmupBusyId === acc.id
                                  ? {
                                      color: "#f59e0b",
                                      borderColor: "rgba(245, 158, 11, 0.45)",
                                    }
                                  : undefined
                              }
                            >
                              <Zap size={14} />
                            </button>
                            <button
                              className="codex-icon-btn"
                              disabled={actionsDisabled || !acc.hasVault}
                              onClick={() => handleCheckQuota(acc)}
                              title={
                                quotaBusyId === acc.id
                                  ? text.checkingQuotaBtn
                                  : text.checkQuotaBtn
                              }
                            >
                              <Gauge size={14} />
                            </button>
                          </>
                        )}
                        <button
                          className="codex-icon-btn"
                          disabled={actionsDisabled}
                          onClick={() => startEdit(acc)}
                          title={text.editBtn}
                        >
                          <Pencil size={13.5} />
                        </button>
                        {acc.kind === "oauth" && (
                          <button
                            className="codex-icon-btn"
                            disabled={actionsDisabled}
                            onClick={() => handleRecapture(acc)}
                            title={text.recaptureTitle}
                          >
                            <KeyRound size={13.5} />
                          </button>
                        )}
                        <button
                          className={`btn ${acc.isActive ? "" : "btn-primary"}`}
                          style={{
                            padding: "5px 12px",
                            fontSize: 12.5,
                            minWidth: 96,
                            justifyContent: "center",
                          }}
                          disabled={actionsDisabled || !acc.hasVault}
                          onClick={() => handleSwitch(acc)}
                        >
                          {acc.isActive && busyId !== acc.id ? (
                            <Check size={13.5} />
                          ) : (
                            <Play size={13} />
                          )}
                          {busyId === acc.id
                            ? text.switchingBtn
                            : acc.isActive
                              ? text.activeCurrentBtn
                              : (live?.autoRestartOnSwitch ?? true)
                                ? text.switchAndRestartBtn
                                : text.switchBtn}
                        </button>
                        <button
                          className="codex-icon-btn danger"
                          disabled={actionsDisabled}
                          onClick={() => setConfirmDelete(acc)}
                          title={text.deleteBtnTitle}
                        >
                          <Trash2 size={13.5} />
                        </button>
                      </div>
                    </>
                  )}
                </div>

                {/* 官方 OAuth 额度区：两个独立柔和卡片清晰区隔 5h / 7d */}
                {acc.kind === "oauth" && acc.lastQuota && editingId !== acc.id && (
                  acc.lastQuota.error ? (
                    <div
                      style={{
                        fontSize: 12,
                        color: "#fca5a5",
                        padding: "6px 10px",
                        borderRadius: 8,
                        background: "rgba(248, 113, 113, 0.08)",
                        border: "1px solid rgba(248, 113, 113, 0.2)",
                      }}
                    >
                      {acc.lastQuota.error}
                    </div>
                  ) : (
                    <div className="codex-quota-grid">
                      {[
                        {
                          key: "primary",
                          label: text.quotaPrimaryLabel,
                          win: acc.lastQuota.primary,
                          isWeekly: false,
                        },
                        {
                          key: "secondary",
                          label: text.quotaSecondaryLabel,
                          win: acc.lastQuota.secondary,
                          isWeekly: true,
                        },
                      ]
                        .filter((item) => item.win !== null)
                        .map((item) => {
                          const win = item.win as CodexQuotaWindow;
                          const remaining = Math.max(
                            0,
                            Math.min(100, Math.round(100 - win.usedPercent))
                          );
                          const barColor = quotaBarColor(remaining);
                          const resetText = formatWindowReset(
                            win,
                            item.isWeekly,
                            text
                          );
                          return (
                            <div key={item.key} className="codex-quota-box">
                              <div
                                style={{
                                  display: "flex",
                                  alignItems: "center",
                                  justifyContent: "space-between",
                                  gap: 8,
                                  fontSize: 12,
                                }}
                              >
                                <span style={{ color: "var(--muted)" }}>
                                  {item.label}
                                </span>
                                <span
                                  className="mono"
                                  style={{ fontWeight: 600, color: barColor }}
                                >
                                  {text.quotaRemaining(remaining)}
                                </span>
                              </div>
                              <div className="codex-quota-bar-track">
                                <div
                                  className="codex-quota-bar-fill"
                                  style={{
                                    width: `${remaining}%`,
                                    background: barColor,
                                  }}
                                />
                              </div>
                              {resetText && (
                                <div
                                  style={{
                                    fontSize: 11,
                                    color: "var(--muted)",
                                  }}
                                >
                                  {resetText}
                                </div>
                              )}
                            </div>
                          );
                        })}

                      {(acc.lastQuota.unlimitedCredits ||
                        (acc.lastQuota.hasCredits &&
                          acc.lastQuota.creditsBalance &&
                          acc.lastQuota.creditsBalance !== "0")) && (
                        <div
                          className="codex-quota-box"
                          style={{
                            justifyContent: "center",
                            alignItems: "flex-start",
                          }}
                        >
                          <span
                            className={`pill ${
                              acc.lastQuota.unlimitedCredits
                                ? "pill-green"
                                : "pill-blue"
                            } mono`}
                            style={{ fontSize: 11.5 }}
                          >
                            {acc.lastQuota.unlimitedCredits
                              ? text.quotaCreditsUnlimited
                              : text.quotaCreditsBalance(
                                  acc.lastQuota.creditsBalance || "0"
                                )}
                          </span>
                        </div>
                      )}
                    </div>
                  )
                )}
              </div>
            );
          })
        )}
      </div>

      {/* 添加 Codex 账号弹窗（避免常驻表单挤占首屏） */}
      {showAddModal && (
        <div
          onClick={() => !actionsDisabled && setShowAddModal(false)}
          style={{
            position: "fixed",
            inset: 0,
            zIndex: 9999,
            background: "rgba(5, 7, 12, 0.72)",
            backdropFilter: "blur(6px)",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            padding: 20,
          }}
        >
          <div
            className="card"
            onClick={(e) => e.stopPropagation()}
            style={{
              width: "100%",
              maxWidth: 580,
              boxShadow: "0 20px 50px rgba(0, 0, 0, 0.55)",
              display: "grid",
              gap: 14,
            }}
          >
            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 10,
              }}
            >
              <strong style={{ fontSize: 15 }}>{text.addModalTitle}</strong>
              <button
                className="codex-icon-btn"
                disabled={actionsDisabled}
                onClick={() => setShowAddModal(false)}
              >
                <X size={15} />
              </button>
            </div>

            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 10,
                flexWrap: "wrap",
              }}
            >
              <div className="account-subtabs" style={{ marginBottom: 0 }}>
                <button
                  className={`account-subtab ${addMode === "oauth" ? "active" : ""}`}
                  onClick={() => setAddMode("oauth")}
                >
                  <KeyRound size={13} /> {text.addOauthTab}
                </button>
                <button
                  className={`account-subtab ${addMode === "api" ? "active" : ""}`}
                  onClick={() => setAddMode("api")}
                >
                  <Server size={13} /> {text.addApiTab}
                </button>
              </div>
              <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <span style={{ fontSize: 12, color: "var(--muted)" }}>
                  {t.accounts.colorLabel}
                </span>
                {PRESET_COLORS.map((c) => {
                  const cur = addMode === "oauth" ? oauthColor : apiColor;
                  return (
                    <button
                      key={c}
                      onClick={() =>
                        addMode === "oauth" ? setOauthColor(c) : setApiColor(c)
                      }
                      style={{
                        width: 17,
                        height: 17,
                        borderRadius: "50%",
                        background: c,
                        border:
                          cur === c ? "2px solid #fff" : "1px solid transparent",
                        cursor: "pointer",
                      }}
                    />
                  );
                })}
              </div>
            </div>

            {addMode === "oauth" ? (
              <div style={{ display: "grid", gap: 10 }}>
                <input
                  className="input"
                  placeholder={text.oauthNamePlaceholder}
                  value={oauthName}
                  onChange={(e) => setOauthName(e.target.value)}
                />
                <input
                  className="input"
                  placeholder={text.oauthNotePlaceholder}
                  value={oauthNote}
                  onChange={(e) => setOauthNote(e.target.value)}
                />
                <div
                  style={{
                    fontSize: 12,
                    color: "var(--muted)",
                    lineHeight: 1.5,
                  }}
                >
                  {text.officialLoginHint}
                </div>
                <div
                  className="toolbar"
                  style={{ justifyContent: "flex-end", marginTop: 4 }}
                >
                  <button
                    className="btn"
                    disabled={actionsDisabled}
                    onClick={handleCaptureCurrent}
                  >
                    <KeyRound size={14} /> {text.captureCurrentBtn}
                  </button>
                  <button
                    className="btn btn-primary"
                    disabled={actionsDisabled || live?.codexCliAvailable === false}
                    onClick={handleOfficialLogin}
                  >
                    <ExternalLink size={14} />
                    {globalBusy === "login"
                      ? text.loggingInBtn
                      : text.officialLoginBtn}
                  </button>
                </div>
              </div>
            ) : (
              <div style={{ display: "grid", gap: 10 }}>
                <div
                  style={{
                    display: "grid",
                    gridTemplateColumns: "1fr 1fr",
                    gap: 10,
                  }}
                >
                  <input
                    className="input"
                    placeholder={text.apiNamePlaceholder}
                    value={apiName}
                    onChange={(e) => setApiName(e.target.value)}
                  />
                  <input
                    className="input mono"
                    type="password"
                    placeholder={text.apiKeyPlaceholder}
                    value={apiKey}
                    onChange={(e) => setApiKey(e.target.value)}
                  />
                </div>
                <input
                  className="input mono"
                  placeholder={text.apiUrlPlaceholder}
                  value={apiUrl}
                  onChange={(e) => setApiUrl(e.target.value)}
                />
                <div
                  style={{
                    display: "grid",
                    gridTemplateColumns: "1fr 140px",
                    gap: 10,
                  }}
                >
                  <input
                    className="input mono"
                    placeholder={text.apiModelPlaceholder}
                    value={apiModel}
                    onChange={(e) => setApiModel(e.target.value)}
                  />
                  <select
                    className="select"
                    value={apiEffort}
                    onChange={(e) => setApiEffort(e.target.value)}
                  >
                    <option value="">{text.apiEffortPlaceholder}</option>
                    {EFFORT_OPTIONS.filter(Boolean).map((ef) => (
                      <option key={ef} value={ef}>
                        {ef}
                      </option>
                    ))}
                  </select>
                </div>
                <input
                  className="input"
                  placeholder={text.apiNotePlaceholder}
                  value={apiNote}
                  onChange={(e) => setApiNote(e.target.value)}
                />
                <div
                  style={{
                    display: "flex",
                    gap: 16,
                    flexWrap: "wrap",
                    fontSize: 12,
                    color: "var(--muted)",
                  }}
                >
                  <label
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: 6,
                      cursor: "pointer",
                    }}
                  >
                    <input
                      type="checkbox"
                      checked={apiRequiresAuth}
                      onChange={(e) => setApiRequiresAuth(e.target.checked)}
                    />
                    <span className="mono">{text.requiresAuthLabel}</span>
                  </label>
                  <label
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: 6,
                      cursor: "pointer",
                    }}
                  >
                    <input
                      type="checkbox"
                      checked={apiDisableStorage}
                      onChange={(e) => setApiDisableStorage(e.target.checked)}
                    />
                    <span>{text.disableStorageLabel}</span>
                  </label>
                </div>
                <div
                  className="toolbar"
                  style={{ justifyContent: "flex-end", marginTop: 4 }}
                >
                  <button
                    className="btn"
                    disabled={actionsDisabled}
                    onClick={() => setShowAddModal(false)}
                  >
                    {text.cancelBtn}
                  </button>
                  <button
                    className="btn btn-primary"
                    disabled={actionsDisabled}
                    onClick={handleAddApi}
                  >
                    <Plus size={14} /> {text.addApiBtn}
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      )}

      {/* 删除二次确认弹窗 */}
      {confirmDelete && (
        <div
          onClick={() => setConfirmDelete(null)}
          style={{
            position: "fixed",
            inset: 0,
            zIndex: 9999,
            background: "rgba(5, 7, 12, 0.72)",
            backdropFilter: "blur(6px)",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            padding: 20,
          }}
        >
          <div
            className="card"
            onClick={(e) => e.stopPropagation()}
            style={{
              width: "100%",
              maxWidth: 440,
              borderColor: "rgba(239, 68, 68, 0.45)",
              boxShadow: "0 20px 50px rgba(0, 0, 0, 0.55)",
            }}
          >
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 8,
                fontSize: 15,
                fontWeight: 600,
                marginBottom: 10,
                color: "#fca5a5",
              }}
            >
              <AlertTriangle size={17} />
              {text.confirmDeleteTitle(confirmDelete.name)}
            </div>
            <div style={{ fontSize: 13, color: "var(--muted)", lineHeight: 1.65 }}>
              {text.confirmDeleteDesc(confirmDelete.name)}
            </div>
            <div
              className="toolbar"
              style={{ justifyContent: "flex-end", marginTop: 16 }}
            >
              <button className="btn" onClick={() => setConfirmDelete(null)}>
                {text.cancelBtn}
              </button>
              <button
                className="btn btn-danger"
                disabled={actionsDisabled}
                onClick={() => {
                  const target = confirmDelete;
                  setConfirmDelete(null);
                  executeDelete(target);
                }}
              >
                {text.confirmDeleteBtn}
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}

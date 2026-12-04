import { useEffect, useState } from "react";
import {
  Brain,
  FolderOpen,
  Gauge,
  Languages,
  MessageSquareText,
  MousePointerClick,
  Network,
  PanelBottomClose,
  Plus,
  RefreshCw,
  RotateCcw,
  Save,
  ShieldAlert,
  Snowflake,
  Sparkles,
  Trash2,
} from "lucide-react";
import { api } from "../api";
import {
  localizeBackendSyncMsg,
  localizeDetectedAppName,
  useI18n,
} from "../i18n";
import type {
  ChristmasSnowIntensity,
  ChristmasThemePreset,
  CodexReviewEntry,
  CustomOpenApp,
  DetectedOpenApp,
  EnhancementConfig,
  ProxyDiagnostic,
} from "../types";

function ToggleRow({
  icon,
  title,
  desc,
  checked,
  stateOnLabel,
  stateOffLabel,
  onChange,
}: {
  icon: JSX.Element;
  title: string;
  desc: string;
  checked: boolean;
  stateOnLabel: string;
  stateOffLabel: string;
  onChange: (next: boolean) => void;
}) {
  return (
    <div
      className={`switch-row ${checked ? "is-on" : ""}`}
      onClick={() => onChange(!checked)}
    >
      <div className="switch-left">
        <span className="switch-icon">{icon}</span>
        <div>
          <div className="switch-title">{title}</div>
          <div className="switch-desc">{desc}</div>
        </div>
      </div>
      <div className="switch-control">
        <span className={`switch-state-tag ${checked ? "is-on" : ""}`}>
          {checked ? stateOnLabel : stateOffLabel}
        </span>
        <button
          type="button"
          role="switch"
          aria-checked={checked}
          aria-label={title}
          className={`toggle-btn ${checked ? "is-on" : ""}`}
          onClick={(e) => {
            e.stopPropagation();
            onChange(!checked);
          }}
        >
          <span className="toggle-thumb" />
        </button>
      </div>
    </div>
  );
}

export function EnhancementsView({
  notify,
  savedConfig,
  watchdogEnabled,
  codexAvailable,
}: {
  notify: (msg: string, isError?: boolean) => void;
  savedConfig: EnhancementConfig | null;
  watchdogEnabled: boolean | null;
  codexAvailable: boolean | null;
}) {
  const { locale, t } = useI18n();
  const [cfg, setCfg] = useState<EnhancementConfig | null>(null);
  const [detectedApps, setDetectedApps] = useState<DetectedOpenApp[]>([]);
  const [saving, setSaving] = useState(false);
  const [proxyDiag, setProxyDiag] = useState<ProxyDiagnostic | null>(null);
  const [testingProxy, setTestingProxy] = useState(false);
  const [restartingProxy, setRestartingProxy] = useState(false);
  const [newAppName, setNewAppName] = useState("");
  const [newAppPath, setNewAppPath] = useState("");
  const [newAppArgs, setNewAppArgs] = useState("");
  // 防卡死参数独立文本态，允许自由清空/键入任意数字，失焦或保存时再做合理边界校验
  const [idleSecInput, setIdleSecInput] = useState("120");
  const [countdownSecInput, setCountdownSecInput] = useState("5");
  const [maxRetriesInput, setMaxRetriesInput] = useState("2");

  const clampInt = (raw: string, min: number, max: number, fallback: number) => {
    const n = parseInt(raw.trim(), 10);
    if (!Number.isFinite(n)) return fallback;
    return Math.max(min, Math.min(max, n));
  };

  const loadDetectedApps = () => {
    api
      .getDetectedOpenApps()
      .then(setDetectedApps)
      .catch(() => {});
  };

  const inspectProxy = async (mode: string, manualUrl: string, showToast = false) => {
    setTestingProxy(true);
    try {
      const diag = await api.inspectProxyStatus(mode, manualUrl);
      setProxyDiag(diag);
      if (showToast) {
        if (diag.statusCode === "ok" && diag.resolvedProxyUrl) {
          notify(t.enhancements.proxyStatusOk(diag.resolvedProxyUrl, diag.latencyMs ?? 1));
        } else if (diag.statusCode === "unreachable") {
          notify(
            t.enhancements.proxyStatusUnreachable(diag.hostPort || diag.resolvedProxyUrl || ""),
            true
          );
        } else if (diag.statusCode === "system_disabled") {
          notify(t.enhancements.proxyStatusSystemDisabled, true);
        } else if (diag.statusCode === "empty_manual") {
          notify(t.enhancements.proxyStatusEmptyManual, true);
        } else {
          notify(t.enhancements.proxyStatusInvalid, true);
        }
      }
      return diag;
    } catch (e) {
      if (showToast) notify(String(e), true);
      return null;
    } finally {
      setTestingProxy(false);
    }
  };

  useEffect(() => {
    if (!savedConfig || cfg) return;
    const normalized: EnhancementConfig = {
      ...savedConfig,
      watchdogEnabled: watchdogEnabled ?? savedConfig.watchdogEnabled,
      fileContextMenu: savedConfig.fileContextMenu ?? false,
      quickPhrasesEnabled: savedConfig.quickPhrasesEnabled ?? false,
      quickPhrases: savedConfig.quickPhrases ?? [],
      customOpenApps: Array.isArray(savedConfig.customOpenApps) ? savedConfig.customOpenApps : [],
      proxyEnabled: savedConfig.proxyEnabled ?? false,
      proxyMode: savedConfig.proxyMode || "auto",
      proxyUrl: savedConfig.proxyUrl ?? "",
      proxyDisableQuic: savedConfig.proxyDisableQuic ?? true,
      christmasThemeEnabled: savedConfig.christmasThemeEnabled ?? false,
      christmasThemePreset: savedConfig.christmasThemePreset || "aurora",
      christmasSnowIntensity: savedConfig.christmasSnowIntensity || "normal",
      christmasOpticalPrism: savedConfig.christmasOpticalPrism ?? true,
      christmasFairyLights: savedConfig.christmasFairyLights ?? true,
      christmasContextVial: savedConfig.christmasContextVial ?? true,
      christmasHomeDashboard: savedConfig.christmasHomeDashboard ?? true,
    };
    setCfg(normalized);
    setIdleSecInput(String(normalized.watchdogIdleSec));
    setCountdownSecInput(String(normalized.watchdogCountdownSec));
    setMaxRetriesInput(String(normalized.watchdogMaxRetriesPerTask));
    inspectProxy(normalized.proxyMode, normalized.proxyUrl, false);
    loadDetectedApps();
  }, [savedConfig, watchdogEnabled, cfg]);

  useEffect(() => {
    if (watchdogEnabled === null) return;
    setCfg((current) => current && { ...current, watchdogEnabled });
  }, [watchdogEnabled]);

  const handleSave = async (overrideCfg?: EnhancementConfig): Promise<boolean> => {
    const base = overrideCfg || cfg;
    if (!base) return false;
    const useWatchdogInputs = !overrideCfg && base.watchdogEnabled;
    const idleSec = useWatchdogInputs
      ? clampInt(idleSecInput, 10, 3600, base.watchdogIdleSec || 120)
      : base.watchdogIdleSec;
    const countdownSec = useWatchdogInputs
      ? clampInt(countdownSecInput, 1, 60, base.watchdogCountdownSec || 5)
      : base.watchdogCountdownSec;
    const maxRetries = useWatchdogInputs
      ? clampInt(maxRetriesInput, 1, 20, base.watchdogMaxRetriesPerTask || 2)
      : base.watchdogMaxRetriesPerTask;
    const target: EnhancementConfig = {
      ...base,
      quickPhrases: base.quickPhrases.map(s => s.trim()).filter(Boolean),
      watchdogIdleSec: idleSec,
      watchdogCountdownSec: countdownSec,
      watchdogMaxRetriesPerTask: maxRetries,
    };
    setCfg(target);
    setIdleSecInput(String(idleSec));
    setCountdownSecInput(String(countdownSec));
    setMaxRetriesInput(String(maxRetries));
    setSaving(true);
    try {
      const msg = await api.saveEnhancementConfig(target);
      notify(localizeBackendSyncMsg(msg, locale));
      loadDetectedApps();
      return true;
    } catch (e) {
      setCfg((current) => current === target ? base : current);
      notify(String(e), true);
      return false;
    } finally {
      setSaving(false);
    }
  };

  const handleAddCustomApp = async () => {
    if (!cfg) return;
    const name = newAppName.trim();
    const exePath = newAppPath.trim().replace(/^"(.*)"$/, "$1");
    if (!name || !exePath) {
      notify(t.enhancements.missingAppFields, true);
      return;
    }
    const item: CustomOpenApp = {
      id: `app_${Date.now().toString(36)}`,
      name,
      exePath,
      argsTemplate: newAppArgs.trim(),
    };
    const next: EnhancementConfig = {
      ...cfg,
      customOpenApps: [...(cfg.customOpenApps || []), item],
    };
    if (!(await handleSave(next))) {
      setCfg((current) => current && { ...current, customOpenApps: cfg.customOpenApps });
      return;
    }
    setNewAppName("");
    setNewAppPath("");
    setNewAppArgs("");
  };

  const handleRemoveCustomApp = async (id: string) => {
    if (!cfg) return;
    const next: EnhancementConfig = {
      ...cfg,
      customOpenApps: (cfg.customOpenApps || []).filter((a) => a.id !== id),
    };
    if (!(await handleSave(next))) {
      setCfg((current) => current && { ...current, customOpenApps: cfg.customOpenApps });
    }
  };

  const handleApplyNow = async () => {
    try {
      const msg = await api.applyEnhancementsNow();
      notify(localizeBackendSyncMsg(msg, locale));
    } catch (e) {
      notify(String(e), true);
    }
  };

  const handleSaveAndRestartProxy = async () => {
    if (!cfg) return;
    setRestartingProxy(true);
    try {
      const saved = await handleSave();
      if (!saved) return;
      const { appliedProxyUrl } = await api.restartCurrentAgy();
      if (appliedProxyUrl) {
        notify(t.enhancements.proxyRestartedWithProxy(appliedProxyUrl));
      } else {
        notify(t.enhancements.proxyRestartedDirect);
      }
    } catch (e) {
      notify(String(e), true);
    } finally {
      setRestartingProxy(false);
    }
  };

  if (!cfg) {
    return <div className="card">{t.enhancements.loading}</div>;
  }

  return (
    <>
      <div className="page-header">
        <div>
          <div className="page-title">{t.enhancements.title}</div>
          <div className="page-desc">
            {t.enhancements.descPrefix}
            <span className="mono">127.0.0.1</span>
            {t.enhancements.descSuffix}
          </div>
        </div>
        <div className="toolbar">
          <button className="btn" onClick={handleApplyNow}>
            <RefreshCw size={14} /> {t.enhancements.applyNowBtn}
          </button>
          <button
            className="btn btn-primary"
            disabled={saving}
            onClick={() => handleSave()}
          >
            <Save size={14} /> {saving ? t.enhancements.savingBtn : t.enhancements.saveBtn}
          </button>
        </div>
      </div>

      <div className="card switch-list">
        <ToggleRow
          icon={<Languages size={17} />}
          title={t.enhancements.localizeTitle}
          desc={t.enhancements.localizeDesc}
          checked={cfg.localizeZh}
          stateOnLabel={t.enhancements.stateOn}
          stateOffLabel={t.enhancements.stateOff}
          onChange={(v) => setCfg({ ...cfg, localizeZh: v })}
        />

        <ToggleRow
          icon={<Brain size={17} />}
          title={t.enhancements.translateTitle}
          desc={t.enhancements.translateDesc}
          checked={cfg.translateThoughtZh}
          stateOnLabel={t.enhancements.stateOn}
          stateOffLabel={t.enhancements.stateOff}
          onChange={(v) => setCfg({ ...cfg, translateThoughtZh: v })}
        />

        <ToggleRow
          icon={<Gauge size={17} />}
          title={t.enhancements.metricsTitle}
          desc={t.enhancements.metricsDesc}
          checked={cfg.showMetricsBar}
          stateOnLabel={t.enhancements.stateOn}
          stateOffLabel={t.enhancements.stateOff}
          onChange={(v) => setCfg({ ...cfg, showMetricsBar: v })}
        />

        <ToggleRow
          icon={<ShieldAlert size={17} />}
          title={t.enhancements.watchdogTitle}
          desc={t.enhancements.watchdogDesc}
          checked={cfg.watchdogEnabled}
          stateOnLabel={t.enhancements.stateOn}
          stateOffLabel={t.enhancements.stateOff}
          onChange={(v) => setCfg({ ...cfg, watchdogEnabled: v })}
        />

        <ToggleRow
          icon={<MessageSquareText size={17} />}
          title={t.enhancements.quickPhrases}
          desc={t.enhancements.quickPhraseDesc}
          checked={cfg.quickPhrasesEnabled}
          stateOnLabel={t.enhancements.stateOn}
          stateOffLabel={t.enhancements.stateOff}
          onChange={(v) => setCfg({ ...cfg, quickPhrasesEnabled: v })}
        />
        {cfg.quickPhrasesEnabled && (
          <label className="quick-phrase-settings">
            <span className="page-desc">{t.enhancements.quickPhraseHint}</span>
            <textarea className="textarea" rows={5} value={cfg.quickPhrases.join("\n")}
              onChange={e => setCfg({ ...cfg, quickPhrases: e.target.value.split("\n") })} />
          </label>
        )}

        <ToggleRow
          icon={<MousePointerClick size={17} />}
          title={t.enhancements.contextMenuTitle}
          desc={t.enhancements.contextMenuDesc}
          checked={cfg.fileContextMenu}
          stateOnLabel={t.enhancements.stateOn}
          stateOffLabel={t.enhancements.stateOff}
          onChange={(v) => setCfg({ ...cfg, fileContextMenu: v })}
        />

        <ToggleRow
          icon={<PanelBottomClose size={17} />}
          title={t.enhancements.trayTitle}
          desc={t.enhancements.trayDesc}
          checked={cfg.minimizeToTray}
          stateOnLabel={t.enhancements.stateOn}
          stateOffLabel={t.enhancements.stateOff}
          onChange={(v) => {
            const next = { ...cfg, minimizeToTray: v };
            setCfg(next);
            void handleSave(next);
          }}
        />

        <ToggleRow
          icon={<Network size={17} />}
          title={t.enhancements.proxyTitle}
          desc={t.enhancements.proxyDesc}
          checked={cfg.proxyEnabled}
          stateOnLabel={t.enhancements.stateOn}
          stateOffLabel={t.enhancements.stateOff}
          onChange={(v) => setCfg({ ...cfg, proxyEnabled: v })}
        />

        <ToggleRow
          icon={<Snowflake size={17} />}
          title={t.enhancements.christmasTitle}
          desc={t.enhancements.christmasDesc}
          checked={cfg.christmasThemeEnabled}
          stateOnLabel={t.enhancements.stateOn}
          stateOffLabel={t.enhancements.stateOff}
          onChange={(v) => {
            const next = { ...cfg, christmasThemeEnabled: v };
            setCfg(next);
            void handleSave(next);
          }}
        />
      </div>

      {/* 圣诞光学主题特效定制面板 */}
      {cfg.christmasThemeEnabled && (
        <div className="card xmas-config-card">
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 10,
              flexWrap: "wrap",
            }}
          >
            <div style={{ display: "flex", alignItems: "center", gap: 6, fontWeight: 600 }}>
              <Sparkles size={15} />
              {t.enhancements.christmasCardTitle}
            </div>
            <button
              type="button"
              className="btn btn-primary"
              style={{ padding: "4px 10px", fontSize: 12 }}
              disabled={saving}
              onClick={() => handleSave()}
            >
              <Save size={12} /> {t.enhancements.christmasApplyBtn}
            </button>
          </div>

          <div className="xmas-control-grid">
            <div className="xmas-control-row">
              <div className="xmas-control-label">{t.enhancements.christmasPresetLabel}</div>
              <div className="toolbar">
                {(
                  [
                    {
                      id: "aurora",
                      label: t.enhancements.christmasPresetAurora,
                      swatch: "#34d399",
                    },
                    {
                      id: "fireside",
                      label: t.enhancements.christmasPresetFireside,
                      swatch: "#fb7185",
                    },
                    {
                      id: "frost",
                      label: t.enhancements.christmasPresetFrost,
                      swatch: "#7dd3fc",
                    },
                  ] as { id: ChristmasThemePreset; label: string; swatch: string }[]
                ).map((preset) => (
                  <button
                    key={preset.id}
                    type="button"
                    className={`preset-chip ${cfg.christmasThemePreset === preset.id ? "active" : ""}`}
                    style={{ padding: "5px 11px", fontSize: 12 }}
                    onClick={() => {
                      const next = { ...cfg, christmasThemePreset: preset.id };
                      setCfg(next);
                      void handleSave(next);
                    }}
                  >
                    <span className="xmas-swatch" style={{ background: preset.swatch }} />
                    {preset.label}
                  </button>
                ))}
              </div>
            </div>

            <div className="xmas-control-row">
              <div className="xmas-control-label">{t.enhancements.christmasSnowLabel}</div>
              <div className="toolbar">
                {(
                  [
                    { id: "off", label: t.enhancements.christmasSnowOff },
                    { id: "light", label: t.enhancements.christmasSnowLight },
                    { id: "normal", label: t.enhancements.christmasSnowNormal },
                    { id: "heavy", label: t.enhancements.christmasSnowHeavy },
                  ] as { id: ChristmasSnowIntensity; label: string }[]
                ).map((lvl) => (
                  <button
                    key={lvl.id}
                    type="button"
                    className={`preset-chip ${cfg.christmasSnowIntensity === lvl.id ? "active" : ""}`}
                    style={{ padding: "5px 11px", fontSize: 12 }}
                    onClick={() => {
                      const next = { ...cfg, christmasSnowIntensity: lvl.id };
                      setCfg(next);
                      void handleSave(next);
                    }}
                  >
                    {lvl.label}
                  </button>
                ))}
              </div>
            </div>

            <div className="xmas-control-row">
              <div className="xmas-control-label">{t.enhancements.christmasModulesLabel}</div>
              <div className="xmas-module-toggles">
                <button
                  type="button"
                  className={`xmas-module-chip ${cfg.christmasOpticalPrism ? "active" : ""}`}
                  onClick={() => {
                    const next = { ...cfg, christmasOpticalPrism: !cfg.christmasOpticalPrism };
                    setCfg(next);
                    void handleSave(next);
                  }}
                >
                  {cfg.christmasOpticalPrism ? "✓" : "+"} {t.enhancements.christmasOpticalLabel}
                </button>
                <button
                  type="button"
                  className={`xmas-module-chip ${cfg.christmasFairyLights ? "active" : ""}`}
                  onClick={() => {
                    const next = { ...cfg, christmasFairyLights: !cfg.christmasFairyLights };
                    setCfg(next);
                    void handleSave(next);
                  }}
                >
                  {cfg.christmasFairyLights ? "✓" : "+"} {t.enhancements.christmasFairyLightsLabel}
                </button>
                <button
                  type="button"
                  className={`xmas-module-chip ${cfg.christmasContextVial ? "active" : ""}`}
                  onClick={() => {
                    const next = { ...cfg, christmasContextVial: !cfg.christmasContextVial };
                    setCfg(next);
                    void handleSave(next);
                  }}
                >
                  {cfg.christmasContextVial ? "✓" : "+"} {t.enhancements.christmasVialLabel}
                </button>
                <button
                  type="button"
                  className={`xmas-module-chip ${cfg.christmasHomeDashboard ? "active" : ""}`}
                  onClick={() => {
                    const next = { ...cfg, christmasHomeDashboard: !cfg.christmasHomeDashboard };
                    setCfg(next);
                    void handleSave(next);
                  }}
                >
                  {cfg.christmasHomeDashboard ? "✓" : "+"} {t.enhancements.christmasHomeLabel}
                </button>
              </div>
            </div>
          </div>

          <div style={{ fontSize: 12, color: "var(--muted)" }}>
            {t.enhancements.christmasPreviewHint}
          </div>
        </div>
      )}

      <div className="card">
        <div className="status-row">
          <div>
            <label htmlFor="codex-review-entry" style={{ fontWeight: 600 }}>
              {t.enhancements.codexEntryTitle}
            </label>
            {codexAvailable !== null && (
              <div style={{ fontSize: 12, color: "var(--muted)" }}>
                {codexAvailable ? t.enhancements.codexDetected : t.enhancements.codexNotDetected}
              </div>
            )}
          </div>
          <select
            id="codex-review-entry"
            className="select"
            value={cfg.codexReviewEntry}
            onChange={(e) => setCfg({ ...cfg, codexReviewEntry: e.target.value as CodexReviewEntry })}
          >
            <option value="auto">{t.enhancements.codexEntryAuto}</option>
            <option value="show">{t.enhancements.codexEntryShow}</option>
            <option value="hide">{t.enhancements.codexEntryHide}</option>
          </select>
        </div>
      </div>

      {/* 免 TUN 本地代理启动配置 */}
      {cfg.proxyEnabled && <div className="card">
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 10,
            flexWrap: "wrap",
            marginBottom: 10,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 6, fontWeight: 600 }}>
            <Network size={15} />
            {t.enhancements.proxyCardTitle}
          </div>
          <div className="toolbar">
            <button
              type="button"
              className="btn"
              style={{ padding: "4px 10px", fontSize: 12 }}
              disabled={testingProxy}
              onClick={() => inspectProxy(cfg.proxyMode, cfg.proxyUrl, true)}
            >
              <RefreshCw size={12} />{" "}
              {testingProxy ? t.enhancements.proxyTestingBtn : t.enhancements.proxyTestBtn}
            </button>
            <button
              type="button"
              className="btn btn-primary"
              style={{ padding: "4px 10px", fontSize: 12 }}
              disabled={saving || restartingProxy}
              onClick={handleSaveAndRestartProxy}
            >
              <RotateCcw size={12} />{" "}
              {restartingProxy
                ? t.enhancements.proxyRestartingBtn
                : t.enhancements.proxyApplyRestartBtn}
            </button>
          </div>
        </div>

        <div className="toolbar" style={{ marginBottom: 10 }}>
          <button
            type="button"
            className={`preset-chip ${cfg.proxyMode !== "manual" ? "active" : ""}`}
            style={{ padding: "5px 11px", fontSize: 12 }}
            onClick={() => {
              setCfg({ ...cfg, proxyMode: "auto" });
              inspectProxy("auto", cfg.proxyUrl, false);
            }}
          >
            {t.enhancements.proxyModeAuto}
          </button>
          <button
            type="button"
            className={`preset-chip ${cfg.proxyMode === "manual" ? "active" : ""}`}
            style={{ padding: "5px 11px", fontSize: 12 }}
            onClick={() => {
              setCfg({ ...cfg, proxyMode: "manual" });
              inspectProxy("manual", cfg.proxyUrl, false);
            }}
          >
            {t.enhancements.proxyModeManual}
          </button>
        </div>

        {cfg.proxyMode === "manual" ? (
          <div style={{ marginBottom: 10 }}>
            <input
              className="input mono"
              style={{ width: "100%" }}
              placeholder={t.enhancements.proxyUrlPlaceholder}
              value={cfg.proxyUrl}
              onChange={(e) => setCfg({ ...cfg, proxyUrl: e.target.value })}
            />
            <div className="preset-chips">
              {[
                { label: "7897 (Clash Verge)", url: "http://127.0.0.1:7897" },
                { label: "7890 (Clash)", url: "http://127.0.0.1:7890" },
                { label: "10809 (v2rayN HTTP)", url: "http://127.0.0.1:10809" },
                { label: "10808 (SOCKS5)", url: "socks5://127.0.0.1:10808" },
                { label: "20171 (v2rayA)", url: "http://127.0.0.1:20171" },
              ].map((preset) => (
                <button
                  key={preset.url}
                  type="button"
                  className={`preset-chip ${cfg.proxyUrl.trim() === preset.url ? "active" : ""}`}
                  onClick={() => {
                    setCfg({ ...cfg, proxyUrl: preset.url });
                    inspectProxy("manual", preset.url, false);
                  }}
                >
                  {preset.label}
                </button>
              ))}
            </div>
          </div>
        ) : (
          <div
            style={{
              marginBottom: 10,
              padding: "8px 10px",
              borderRadius: 8,
              background: "rgba(255,255,255,0.03)",
              border: "1px solid var(--border)",
              fontSize: 12,
              color: "var(--muted)",
            }}
          >
            {proxyDiag?.systemProxyEnabled && proxyDiag.resolvedProxyUrl ? (
              <span className="mono" style={{ color: "#e2e8f0" }}>
                {t.enhancements.proxyAutoDetected(proxyDiag.resolvedProxyUrl)}
              </span>
            ) : (
              <span>{t.enhancements.proxyAutoDisabled}</span>
            )}
          </div>
        )}

        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 10,
            flexWrap: "wrap",
          }}
        >
          <label
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 6,
              fontSize: 12,
              color: "var(--muted)",
              cursor: "pointer",
            }}
          >
            <input
              type="checkbox"
              checked={cfg.proxyDisableQuic}
              onChange={(e) => setCfg({ ...cfg, proxyDisableQuic: e.target.checked })}
            />
            {t.enhancements.proxyDisableQuicLabel}
          </label>

          {proxyDiag && (
            <span
              className={`pill ${
                proxyDiag.statusCode === "ok"
                  ? "pill-green"
                  : proxyDiag.statusCode === "unreachable"
                    ? "pill-red"
                    : "pill-amber"
              }`}
            >
              {proxyDiag.statusCode === "ok" && proxyDiag.resolvedProxyUrl
                ? t.enhancements.proxyStatusOk(
                    proxyDiag.resolvedProxyUrl,
                    proxyDiag.latencyMs ?? 1
                  )
                : proxyDiag.statusCode === "unreachable"
                  ? t.enhancements.proxyStatusUnreachable(
                      proxyDiag.hostPort || proxyDiag.resolvedProxyUrl || ""
                    )
                  : proxyDiag.statusCode === "system_disabled"
                    ? t.enhancements.proxyStatusSystemDisabled
                    : proxyDiag.statusCode === "empty_manual"
                      ? t.enhancements.proxyStatusEmptyManual
                      : t.enhancements.proxyStatusInvalid}
            </span>
          )}
        </div>

        <div style={{ fontSize: 11.5, color: "var(--muted)", marginTop: 8 }}>
          {t.enhancements.proxyHint}
        </div>
      </div>}

      {/* 右键「打开方式」程序管理 */}
      {cfg.fileContextMenu && <div className="card">
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            marginBottom: 10,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 6, fontWeight: 600 }}>
            <FolderOpen size={15} />
            {t.enhancements.openAppsTitle}
          </div>
          <button
            className="btn"
            onClick={loadDetectedApps}
            style={{ padding: "4px 10px", fontSize: 12 }}
          >
            <RefreshCw size={12} /> {t.enhancements.redetectBtn}
          </button>
        </div>

        <div style={{ display: "flex", flexWrap: "wrap", gap: 6, marginBottom: 12 }}>
          {detectedApps.map((app) => {
            const displayName = localizeDetectedAppName(app.name, locale);
            return (
              <span
                key={app.id}
                title={app.exePath || displayName}
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  gap: 5,
                  padding: "3px 9px",
                  borderRadius: 999,
                  fontSize: 12,
                  background: app.isCustom
                    ? "rgba(20, 184, 166, 0.14)"
                    : "rgba(255, 255, 255, 0.06)",
                  border: app.isCustom
                    ? "1px solid rgba(20, 184, 166, 0.35)"
                    : "1px solid rgba(255, 255, 255, 0.1)",
                }}
              >
                {displayName}
              </span>
            );
          })}
        </div>

        {cfg.customOpenApps && cfg.customOpenApps.length > 0 && (
          <div style={{ display: "flex", flexDirection: "column", gap: 6, marginBottom: 12 }}>
            {cfg.customOpenApps.map((app) => (
              <div
                key={app.id}
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 8,
                  padding: "6px 10px",
                  borderRadius: 8,
                  background: "rgba(255,255,255,0.03)",
                  border: "1px solid rgba(255,255,255,0.07)",
                  fontSize: 12,
                }}
              >
                <div
                  style={{
                    minWidth: 0,
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                  }}
                >
                  <strong>{app.name}</strong>{" "}
                  <span className="mono" style={{ color: "var(--muted)" }}>
                    {app.exePath}
                    {app.argsTemplate ? ` (${app.argsTemplate})` : ""}
                  </span>
                </div>
                <button
                  className="btn"
                  style={{ padding: "3px 7px", fontSize: 11, flexShrink: 0 }}
                  onClick={() => handleRemoveCustomApp(app.id)}
                  disabled={saving}
                >
                  <Trash2 size={12} /> {t.enhancements.removeBtn}
                </button>
              </div>
            ))}
          </div>
        )}

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "150px 1fr 190px auto",
            gap: 8,
            alignItems: "center",
          }}
        >
          <input
            className="input"
            placeholder={t.enhancements.appNamePlaceholder}
            value={newAppName}
            onChange={(e) => setNewAppName(e.target.value)}
          />
          <input
            className="input mono"
            placeholder={t.enhancements.appPathPlaceholder}
            value={newAppPath}
            onChange={(e) => setNewAppPath(e.target.value)}
          />
          <input
            className="input mono"
            placeholder={t.enhancements.appArgsPlaceholder}
            value={newAppArgs}
            onChange={(e) => setNewAppArgs(e.target.value)}
          />
          <button className="btn" onClick={handleAddCustomApp} disabled={saving}>
            <Plus size={14} /> {t.enhancements.addAppBtn}
          </button>
        </div>
      </div>}

      {/* 防卡死参数微调 */}
      {cfg.watchdogEnabled && <div className="card">
        <div style={{ fontWeight: 600, marginBottom: 12 }}>
          {t.enhancements.watchdogParamsTitle}
        </div>
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(3, minmax(0, 1fr))",
            gap: 14,
            alignItems: "start",
          }}
        >
          <div>
            <label style={{ display: "block", fontSize: 12.5, color: "var(--muted)" }}>
              {t.enhancements.idleSecLabel}
              <input
                className="input mono"
                type="number"
                inputMode="numeric"
                min={10}
                max={3600}
                placeholder="10 ~ 3600"
                style={{ width: "100%", marginTop: 6 }}
                value={idleSecInput}
                onChange={(e) => {
                  const val = e.target.value;
                  setIdleSecInput(val);
                  const n = parseInt(val, 10);
                  if (Number.isFinite(n) && n >= 10 && n <= 3600) {
                    setCfg({ ...cfg, watchdogIdleSec: n });
                  }
                }}
                onBlur={() => {
                  const v = clampInt(idleSecInput, 10, 3600, cfg.watchdogIdleSec || 120);
                  setIdleSecInput(String(v));
                  setCfg({ ...cfg, watchdogIdleSec: v });
                }}
              />
            </label>
            <div className="preset-chips">
              {[30, 60, 90, 120, 180, 300].map((sec) => (
                <button
                  key={sec}
                  type="button"
                  className={`preset-chip ${cfg.watchdogIdleSec === sec ? "active" : ""}`}
                  onClick={() => {
                    setIdleSecInput(String(sec));
                    setCfg({ ...cfg, watchdogIdleSec: sec });
                  }}
                >
                  {sec}s
                </button>
              ))}
            </div>
          </div>

          <div>
            <label style={{ display: "block", fontSize: 12.5, color: "var(--muted)" }}>
              {t.enhancements.countdownSecLabel}
              <input
                className="input mono"
                type="number"
                inputMode="numeric"
                min={1}
                max={60}
                placeholder="1 ~ 60"
                style={{ width: "100%", marginTop: 6 }}
                value={countdownSecInput}
                onChange={(e) => {
                  const val = e.target.value;
                  setCountdownSecInput(val);
                  const n = parseInt(val, 10);
                  if (Number.isFinite(n) && n >= 1 && n <= 60) {
                    setCfg({ ...cfg, watchdogCountdownSec: n });
                  }
                }}
                onBlur={() => {
                  const v = clampInt(
                    countdownSecInput,
                    1,
                    60,
                    cfg.watchdogCountdownSec || 5
                  );
                  setCountdownSecInput(String(v));
                  setCfg({ ...cfg, watchdogCountdownSec: v });
                }}
              />
            </label>
            <div style={{ fontSize: 11, color: "var(--muted)", marginTop: 7 }}>
              {t.enhancements.countdownSecHint}
            </div>
          </div>

          <div>
            <label style={{ display: "block", fontSize: 12.5, color: "var(--muted)" }}>
              {t.enhancements.maxRetriesLabel}
              <input
                className="input mono"
                type="number"
                inputMode="numeric"
                min={1}
                max={20}
                placeholder="1 ~ 20"
                style={{ width: "100%", marginTop: 6 }}
                value={maxRetriesInput}
                onChange={(e) => {
                  const val = e.target.value;
                  setMaxRetriesInput(val);
                  const n = parseInt(val, 10);
                  if (Number.isFinite(n) && n >= 1 && n <= 20) {
                    setCfg({ ...cfg, watchdogMaxRetriesPerTask: n });
                  }
                }}
                onBlur={() => {
                  const v = clampInt(
                    maxRetriesInput,
                    1,
                    20,
                    cfg.watchdogMaxRetriesPerTask || 2
                  );
                  setMaxRetriesInput(String(v));
                  setCfg({ ...cfg, watchdogMaxRetriesPerTask: v });
                }}
              />
            </label>
            <div style={{ fontSize: 11, color: "var(--muted)", marginTop: 7 }}>
              {t.enhancements.maxRetriesHint}
            </div>
          </div>
        </div>
        <ToggleRow
          icon={<MessageSquareText size={17} />}
          title={t.enhancements.handoffTitle}
          desc={t.enhancements.handoffDesc}
          checked={cfg.watchdogNewChat}
          stateOnLabel={t.enhancements.stateOn}
          stateOffLabel={t.enhancements.stateOff}
          onChange={(v) => setCfg({ ...cfg, watchdogNewChat: v })}
        />
      </div>}
    </>
  );
}

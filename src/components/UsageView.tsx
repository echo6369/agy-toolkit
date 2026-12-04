import { useCallback, useEffect, useRef, useState } from "react";
import { RefreshCw, Settings2 } from "lucide-react";
import { api } from "../api";
import { useI18n } from "../i18n";
import type { ModelPrice, UsageCallRecord, UsageDashboard, UsageSourceFilter } from "../types";

const AUTO_REFRESH_ENABLED_KEY = "agy_toolkit_usage_auto_refresh";
const AUTO_REFRESH_INTERVAL_KEY = "agy_toolkit_usage_auto_refresh_sec";
const REFRESH_INTERVALS = [10, 30, 60] as const;
type RefreshIntervalSec = (typeof REFRESH_INTERVALS)[number];

function readSavedAutoRefresh(): boolean {
  try {
    const raw = window.localStorage.getItem(AUTO_REFRESH_ENABLED_KEY);
    if (raw === "true") return true;
    if (raw === "false") return false;
  } catch {
    // 忽略本地存储不可用场景
  }
  return true;
}

function readSavedIntervalSec(): RefreshIntervalSec {
  try {
    const raw = Number(window.localStorage.getItem(AUTO_REFRESH_INTERVAL_KEY));
    if (raw === 10 || raw === 30 || raw === 60) return raw;
  } catch {
    // 忽略本地存储不可用场景
  }
  return 30;
}

function formatTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
  return String(n);
}

/** 计算单次请求的缓存命中率（%），口径与后端 usage.rs 保持一致 */
function calcCacheHitRate(r: UsageCallRecord): number | null {
  const denom = r.inputTokens + r.cacheReadTokens + r.cacheWriteTokens;
  if (denom <= 0) return null;
  return (r.cacheReadTokens / denom) * 100;
}

export function UsageView({
  notify,
  active = true,
}: {
  notify: (msg: string, isError?: boolean) => void;
  active?: boolean;
}) {
  const { t } = useI18n();
  const [range, setRange] = useState("today");
  const [sourceFilter, setSourceFilter] = useState<UsageSourceFilter>("ALL");
  const [modelFilter, setModelFilter] = useState("ALL");
  const [data, setData] = useState<UsageDashboard | null>(null);
  const [loading, setLoading] = useState(false);
  const [showPrices, setShowPrices] = useState(false);
  const [prices, setPrices] = useState<Record<string, ModelPrice>>({});
  const [autoRefresh, setAutoRefresh] = useState<boolean>(readSavedAutoRefresh);
  const [refreshIntervalSec, setRefreshIntervalSec] = useState<RefreshIntervalSec>(
    readSavedIntervalSec
  );

  const inFlightRef = useRef(false);
  const requestSeqRef = useRef(0);
  const prevActiveRef = useRef(active);
  const notifyRef = useRef(notify);
  const loadFailedRef = useRef(t.usage.loadFailed);

  useEffect(() => {
    notifyRef.current = notify;
    loadFailedRef.current = t.usage.loadFailed;
  }, [notify, t.usage.loadFailed]);

  const load = useCallback(
    async (
      r = range,
      mf = modelFilter,
      sf: UsageSourceFilter = sourceFilter,
      options?: { silent?: boolean }
    ) => {
      const silent = options?.silent ?? false;
      // 静默轮询时若已有请求在进行中则跳过，避免扫描任务堆积
      if (silent && inFlightRef.current) return;

      const seq = ++requestSeqRef.current;
      inFlightRef.current = true;
      if (!silent) setLoading(true);
      try {
        const res = await api.getUsageDashboard(
          r,
          mf === "ALL" ? null : mf,
          sf === "ALL" ? null : sf
        );
        if (seq === requestSeqRef.current) {
          setData(res);
        }
      } catch (e) {
        if (!silent && seq === requestSeqRef.current) {
          notifyRef.current(loadFailedRef.current(String(e)), true);
        }
      } finally {
        if (seq === requestSeqRef.current) {
          inFlightRef.current = false;
          if (!silent) setLoading(false);
        }
      }
    },
    [range, modelFilter, sourceFilter]
  );

  useEffect(() => {
    load(range, modelFilter, sourceFilter);
  }, [load, range, modelFilter, sourceFilter]);

  // 持久化自动刷新偏好
  useEffect(() => {
    try {
      window.localStorage.setItem(AUTO_REFRESH_ENABLED_KEY, String(autoRefresh));
      window.localStorage.setItem(
        AUTO_REFRESH_INTERVAL_KEY,
        String(refreshIntervalSec)
      );
    } catch {
      // 忽略本地存储不可用场景
    }
  }, [autoRefresh, refreshIntervalSec]);

  // 仅在「用量统计」Tab 激活且窗口可见时按选定间隔静默轮询
  useEffect(() => {
    if (!autoRefresh || !active) return;

    const triggerSilentRefresh = () => {
      if (document.visibilityState !== "visible") return;
      void load(range, modelFilter, sourceFilter, { silent: true });
    };

    const timer = window.setInterval(
      triggerSilentRefresh,
      refreshIntervalSec * 1000
    );

    const handleVisibilityChange = () => {
      if (document.visibilityState === "visible") {
        triggerSilentRefresh();
      }
    };
    document.addEventListener("visibilitychange", handleVisibilityChange);

    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", handleVisibilityChange);
    };
  }, [autoRefresh, active, refreshIntervalSec, range, modelFilter, sourceFilter, load]);

  // 从其他 Tab 切回「用量统计」时，若开启自动刷新则立即静默同步一次
  useEffect(() => {
    const wasActive = prevActiveRef.current;
    prevActiveRef.current = active;
    if (!wasActive && active && autoRefresh) {
      void load(range, modelFilter, sourceFilter, { silent: true });
    }
  }, [active, autoRefresh, range, modelFilter, sourceFilter, load]);

  const handleToggleAutoRefresh = () => {
    const next = !autoRefresh;
    setAutoRefresh(next);
    if (next) {
      void load(range, modelFilter, sourceFilter, { silent: true });
    }
  };

  const renderSourceBadge = (r: UsageCallRecord) => {
    switch (r.source) {
      case "codex_session":
        return <span className="pill pill-green">{t.usage.badgeCodexSession}</span>;
      case "codex_bridge":
        return <span className="pill pill-purple">{t.usage.badgeCodexBridge}</span>;
      case "agy":
        return <span className="pill pill-blue">{t.usage.badgeAgy}</span>;
      default:
        return <span className="pill pill-blue">{r.workspace}</span>;
    }
  };

  const openPrices = async () => {
    try {
      const p = await api.getModelPrices();
      setPrices(p);
      setShowPrices(true);
    } catch (e) {
      notify(String(e), true);
    }
  };

  const handleSavePrices = async () => {
    try {
      await api.saveModelPrices(prices);
      setShowPrices(false);
      notify(t.usage.pricesSaved);
      load();
    } catch (e) {
      notify(String(e), true);
    }
  };

  useEffect(() => {
    if (!showPrices) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setShowPrices(false);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [showPrices]);

  const maxHourly = Math.max(
    1,
    ...(data?.hourly.map((b) => b.totalTokens) ?? [1])
  );
  const descSourcesText = t.usage.descSources(sourceFilter);

  return (
    <>
      <div className="page-header usage-page-header">
        <div>
          <div className="page-title">{t.usage.title}</div>
          <div
            className="page-desc"
            title={`${t.usage.descPrefix}${descSourcesText}${t.usage.descSuffix}`}
          >
            {t.usage.descPrefix}
            <span className="mono">{descSourcesText}</span>
            {t.usage.descSuffix}
          </div>
        </div>
        <div className="toolbar usage-toolbar">
          <select
            className="select"
            value={range}
            onChange={(e) => setRange(e.target.value)}
          >
            <option value="today">{t.usage.rangeToday}</option>
            <option value="24h">{t.usage.range24h}</option>
            <option value="7d">{t.usage.range7d}</option>
            <option value="30d">{t.usage.range30d}</option>
            <option value="all">{t.usage.rangeAll}</option>
          </select>

          <select
            className="select usage-select-source"
            value={sourceFilter}
            onChange={(e) => {
              const next = e.target.value as UsageSourceFilter;
              setSourceFilter(next);
              setModelFilter("ALL");
            }}
          >
            <option value="ALL">{t.usage.sourceAll}</option>
            <option value="agy">{t.usage.sourceAgy}</option>
            <option value="codex">{t.usage.sourceCodex}</option>
            <option value="codex_session">{t.usage.sourceCodexSession}</option>
            <option value="codex_bridge">{t.usage.sourceCodexBridge}</option>
          </select>

          <select
            className="select usage-select-model"
            value={modelFilter}
            onChange={(e) => setModelFilter(e.target.value)}
          >
            <option value="ALL">{t.usage.allModels}</option>
            {(data?.models ?? []).map((m) => (
              <option key={m} value={m}>
                {m}
              </option>
            ))}
          </select>

          <div
            className={`auto-refresh-control ${autoRefresh ? "is-on" : ""}`}
            title={t.usage.autoRefreshTitle}
          >
            <button
              type="button"
              role="switch"
              aria-checked={autoRefresh}
              className="auto-refresh-toggle"
              onClick={handleToggleAutoRefresh}
            >
              <span className={`toggle-mini ${autoRefresh ? "is-on" : ""}`}>
                <span className="toggle-mini-thumb" />
              </span>
              <span>{t.usage.autoRefresh}</span>
            </button>
            <div className="auto-refresh-intervals" role="group" aria-label={t.usage.autoRefresh}>
              {REFRESH_INTERVALS.map((sec) => (
                <button
                  key={sec}
                  type="button"
                  className={`interval-btn ${refreshIntervalSec === sec ? "active" : ""}`}
                  onClick={() => setRefreshIntervalSec(sec)}
                >
                  {t.usage.intervalSec(sec)}
                </button>
              ))}
            </div>
          </div>

          <button className="btn" onClick={openPrices}>
            <Settings2 size={14} /> {t.usage.priceTable}
          </button>
          <button
            className="btn btn-primary"
            disabled={loading}
            onClick={() => load()}
          >
            <RefreshCw size={14} /> {loading ? t.usage.syncing : t.usage.refresh}
          </button>
        </div>
      </div>

      {/* 4 大 KPI 指标卡 */}
      <div className="kpi-grid">
        <div className="kpi-card">
          <div className="kpi-label">{t.usage.kpiCost}</div>
          <div className="kpi-value">
            ${(data?.totalCostUsd ?? 0).toFixed(2)}
          </div>
          <div className="kpi-sub">
            {t.usage.kpiScannedSources(
              sourceFilter,
              data?.scannedDbCount ?? 0,
              data?.scannedCodexSessionCount ?? 0,
              data?.scannedBridgeUsageCount ?? 0
            )}
          </div>
        </div>
        <div className="kpi-card">
          <div className="kpi-label">{t.usage.kpiCalls}</div>
          <div className="kpi-value">{data?.totalCalls ?? 0}</div>
          <div className="kpi-sub">
            {t.usage.kpiModels(data?.modelCount ?? 0)}
          </div>
        </div>
        <div className="kpi-card">
          <div className="kpi-label">{t.usage.kpiTokens}</div>
          <div className="kpi-value">
            {formatTokens(data?.totalTokens ?? 0)}
          </div>
          <div className="kpi-sub">
            {t.usage.kpiInOut(
              formatTokens(data?.totalInputTokens ?? 0),
              formatTokens(data?.totalOutputTokens ?? 0)
            )}
          </div>
        </div>
        <div className="kpi-card">
          <div className="kpi-label">{t.usage.kpiCacheRate}</div>
          <div className="kpi-value" style={{ color: "var(--green)" }}>
            {(data?.cacheHitRate ?? 0).toFixed(1)}%
          </div>
          <div className="kpi-sub">
            {t.usage.kpiCacheDetail(
              formatTokens(data?.totalCacheReadTokens ?? 0),
              formatTokens(data?.totalCacheWriteTokens ?? 0)
            )}
          </div>
        </div>
      </div>

      {/* 按小时 Tokens 分布柱状图 */}
      <div className="card">
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            marginBottom: 8,
          }}
        >
          <span style={{ fontWeight: 600 }}>{t.usage.hourlyTitle}</span>
          <span style={{ fontSize: 11.5, color: "var(--muted)" }}>
            {t.usage.updatedAt(data?.lastUpdated ?? "-")}
          </span>
        </div>
        <div className="bar-chart">
          {(data?.hourly ?? []).map((b) => {
            const pct = Math.round((b.totalTokens / maxHourly) * 100);
            return (
              <div
                key={b.hour}
                className="bar-col"
                title={t.usage.hourlyTooltip(
                  b.label,
                  formatTokens(b.totalTokens),
                  b.calls
                )}
              >
                <div
                  className="bar-fill"
                  style={{
                    height: `${b.totalTokens > 0 ? Math.max(6, pct) : 2}%`,
                    opacity: b.totalTokens > 0 ? 1 : 0.18,
                  }}
                />
                <div className="bar-label">
                  {b.hour % 2 === 0 ? `${String(b.hour).padStart(2, "0")}` : ""}
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* 请求明细表 */}
      <div className="card" style={{ padding: 0, overflow: "hidden" }}>
        <div
          style={{
            padding: "12px 16px",
            borderBottom: "1px solid var(--border)",
            display: "flex",
            justifyContent: "space-between",
            gap: 12,
            flexWrap: "wrap",
          }}
        >
          <span style={{ fontWeight: 600 }}>
            {t.usage.logTitle(data?.records.length ?? 0)}
          </span>
          <span style={{ fontSize: 12, color: "var(--muted)" }}>
            {t.usage.logHint}
          </span>
        </div>
        <div style={{ overflowX: "auto" }}>
          <table className="data-table">
            <thead>
              <tr>
                <th>{t.usage.colTime}</th>
                <th>{t.usage.colSource}</th>
                <th>{t.usage.colModel}</th>
                <th>{t.usage.colCost}</th>
                <th>{t.usage.colInput}</th>
                <th>{t.usage.colOutput}</th>
                <th>{t.usage.colCacheRate}</th>
                <th>{t.usage.colSpeed}</th>
                <th>{t.usage.colTtft}</th>
              </tr>
            </thead>
            <tbody>
              {(data?.records ?? []).length === 0 ? (
                <tr>
                  <td
                    colSpan={9}
                    style={{
                      textAlign: "center",
                      color: "var(--muted)",
                      padding: 28,
                    }}
                  >
                    {t.usage.emptyRecords}
                  </td>
                </tr>
              ) : (
                (data?.records ?? []).map((r) => {
                  const cacheHitRate = calcCacheHitRate(r);
                  return (
                    <tr key={r.id}>
                      <td className="mono">
                        {r.timeUncertain ? (
                          <span className="pill pill-amber">{t.usage.timeUncertain}</span>
                        ) : (
                          r.timeText
                        )}
                      </td>
                      <td>{renderSourceBadge(r)}</td>
                      <td className="mono">{r.model}</td>
                      <td className="mono">${r.costUsd.toFixed(4)}</td>
                      <td className="mono">{r.inputTokens.toLocaleString()}</td>
                      <td className="mono">{r.outputTokens.toLocaleString()}</td>
                      <td
                        className="mono"
                        title={t.usage.kpiCacheDetail(
                          formatTokens(r.cacheReadTokens),
                          formatTokens(r.cacheWriteTokens)
                        )}
                      >
                        {cacheHitRate !== null ? `${cacheHitRate.toFixed(1)}%` : "—"}
                      </td>
                      <td className="mono" style={{ color: "var(--muted)" }}>
                        {r.tps ? `≈${Math.round(r.tps)} tok/s` : "—"}
                      </td>
                      <td className="mono" style={{ color: "var(--muted)" }}>
                        {r.ttftSec !== null ? `≈${r.ttftSec.toFixed(1)}s` : "—"}
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* 本地单价表弹窗 */}
      {showPrices && (
        <div
          className="modal-backdrop"
          role="dialog"
          aria-modal="true"
          aria-label={t.usage.priceModalTitle}
          onClick={(e) => {
            if (e.target === e.currentTarget) setShowPrices(false);
          }}
        >
          <div className="modal-panel">
            <div className="modal-header">
              <div style={{ fontWeight: 600 }}>{t.usage.priceModalTitle}</div>
              <div className="toolbar">
                <button className="btn" onClick={() => setShowPrices(false)}>
                  {t.usage.cancel}
                </button>
                <button className="btn btn-primary" onClick={handleSavePrices}>
                  {t.usage.saveAndRecalc}
                </button>
              </div>
            </div>
            <div className="modal-body">
              {Object.entries(prices)
                .sort(([a], [b]) => {
                  if (a === "default") return 1;
                  if (b === "default") return -1;
                  return a.localeCompare(b);
                })
                .map(([modelKey, p]) => (
                  <div
                    key={modelKey}
                    style={{
                      display: "grid",
                      gridTemplateColumns: "160px repeat(4, 1fr)",
                      gap: 8,
                      alignItems: "center",
                    }}
                  >
                    <span className="mono">{modelKey}</span>
                    <label style={{ fontSize: 12, color: "var(--muted)" }}>
                      {t.usage.priceInput}
                      <input
                        className="input"
                        type="number"
                        step="0.01"
                        style={{ width: "100%", marginTop: 2 }}
                        value={p.inputPerMillion}
                        onChange={(e) =>
                          setPrices({
                            ...prices,
                            [modelKey]: {
                              ...p,
                              inputPerMillion: Number(e.target.value) || 0,
                            },
                          })
                        }
                      />
                    </label>
                    <label style={{ fontSize: 12, color: "var(--muted)" }}>
                      {t.usage.priceOutput}
                      <input
                        className="input"
                        type="number"
                        step="0.01"
                        style={{ width: "100%", marginTop: 2 }}
                        value={p.outputPerMillion}
                        onChange={(e) =>
                          setPrices({
                            ...prices,
                            [modelKey]: {
                              ...p,
                              outputPerMillion: Number(e.target.value) || 0,
                            },
                          })
                        }
                      />
                    </label>
                    <label style={{ fontSize: 12, color: "var(--muted)" }}>
                      {t.usage.priceCacheRead}
                      <input
                        className="input"
                        type="number"
                        step="0.01"
                        style={{ width: "100%", marginTop: 2 }}
                        value={p.cacheReadPerMillion}
                        onChange={(e) =>
                          setPrices({
                            ...prices,
                            [modelKey]: {
                              ...p,
                              cacheReadPerMillion: Number(e.target.value) || 0,
                            },
                          })
                        }
                      />
                    </label>
                    <label style={{ fontSize: 12, color: "var(--muted)" }}>
                      {t.usage.priceCacheWrite}
                      <input
                        className="input"
                        type="number"
                        step="0.01"
                        style={{ width: "100%", marginTop: 2 }}
                        value={p.cacheWritePerMillion ?? 0}
                        onChange={(e) =>
                          setPrices({
                            ...prices,
                            [modelKey]: {
                              ...p,
                              cacheWritePerMillion: Number(e.target.value) || 0,
                            },
                          })
                        }
                      />
                    </label>
                  </div>
                ))}
            </div>
          </div>
        </div>
      )}
    </>
  );
}

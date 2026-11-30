import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { RefreshCw, RotateCcw } from "lucide-react";
import { api } from "../api";
import { useI18n } from "../i18n";
import type { SystemStatus, WatchdogMonitorSnapshot } from "../types";

export function StatusView({
  notify,
  watchdogEnabled,
}: {
  notify: (msg: string, isError?: boolean) => void;
  watchdogEnabled: boolean;
}) {
  const { t } = useI18n();
  const [status, setStatus] = useState<SystemStatus | null>(null);
  const [monitor, setMonitor] = useState<WatchdogMonitorSnapshot | null>(null);
  const [loading, setLoading] = useState(false);
  const [restarting, setRestarting] = useState(false);

  const load = async () => {
    setLoading(true);
    try {
      if (watchdogEnabled) {
        const [s, m] = await Promise.all([
          api.getSystemStatus(),
          api.getMonitoredSessions(),
        ]);
        setStatus(s);
        if (m.watchdogEnabled) {
          setMonitor(m);
        }
      } else {
        setStatus(await api.getSystemStatus());
      }
    } catch (e) {
      notify(String(e), true);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    load();
  }, []);

  useEffect(() => {
    if (!watchdogEnabled) {
      setMonitor(null);
      return;
    }
    let active = true;
    const listener = listen<WatchdogMonitorSnapshot>("watchdog:monitor-update", ({ payload }) => {
      if (active) setMonitor(payload);
    });
    listener.then(() => api.getMonitoredSessions()).then((snapshot) => {
      if (active && snapshot.watchdogEnabled) {
        setMonitor((current) => current ?? snapshot);
      }
    }).catch((err) => {
      if (active) notify(String(err), true);
    });
    return () => {
      active = false;
      void listener.then((unlisten) => unlisten(), () => {});
    };
  }, [watchdogEnabled]);

  const handleRestartAgy = async () => {
    setRestarting(true);
    try {
      await api.restartCurrentAgy();
      notify(t.status.restartSuccess);
      setTimeout(load, 2500);
    } catch (e) {
      notify(String(e), true);
    } finally {
      setRestarting(false);
    }
  };

  return (
    <>
      <div className="page-header">
        <div>
          <div className="page-title">{t.status.title}</div>
          <div className="page-desc">{t.status.desc}</div>
        </div>
        <div className="toolbar">
          <button className="btn" disabled={loading} onClick={load}>
            <RefreshCw size={14} /> {t.status.refreshBtn}
          </button>
          <button
            className="btn btn-danger"
            disabled={restarting}
            onClick={handleRestartAgy}
          >
            <RotateCcw size={14} />
            {restarting ? t.status.restartingBtn : t.status.restartBtn}
          </button>
        </div>
      </div>

      <div className="card">
        <div className="status-row">
          <div>
            <div style={{ fontWeight: 600 }}>{t.status.clientTitle}</div>
            <div className="mono" style={{ fontSize: 12, color: "var(--muted)" }}>
              {status
                ? (status.agyExePath ?? t.status.clientNotFound)
                : t.status.detectingClient}
            </div>
          </div>
          <div className="toolbar">
            <span className="pill pill-blue">
              {t.status.versionPrefix}
              {status ? status.agyVersion : "..."}
            </span>
            {!status ? (
              <span className="pill pill-gray">{t.status.detecting}</span>
            ) : status.agyRunning ? (
              <span className="pill pill-green">
                {t.status.runningPids(status.agyPidCount)}
              </span>
            ) : (
              <span className="pill pill-gray">{t.status.notRunning}</span>
            )}
          </div>
        </div>

        <div className="status-row">
          <div>
            <div style={{ fontWeight: 600 }}>{t.status.cdpTitle}</div>
            <div style={{ fontSize: 12, color: "var(--muted)" }}>
              {t.status.cdpDesc}
            </div>
          </div>
          {!status ? (
            <span className="pill pill-gray">{t.status.detecting}</span>
          ) : status.cdpConnected ? (
            <span className="pill pill-green">
              {t.status.cdpConnected(status.cdpPort)}
            </span>
          ) : (
            <span className="pill pill-amber">{t.status.cdpDisconnected}</span>
          )}
        </div>

        <div className="status-row">
          <div>
            <div style={{ fontWeight: 600 }}>{t.status.dbUpdatedTitle}</div>
            <div style={{ fontSize: 12, color: "var(--muted)" }}>
              ~/.gemini/antigravity/conversations/*.db
            </div>
          </div>
          <span className="mono" style={{ fontSize: 12.5 }}>
            {status ? (status.usageLastUpdated ?? t.status.noRecord) : t.status.detecting}
          </span>
        </div>

        {watchdogEnabled && <div className="status-row">
          <div>
            <div style={{ fontWeight: 600 }}>{t.status.lastWatchdogTitle}</div>
            <div style={{ fontSize: 12, color: "var(--muted)" }}>
              {t.status.lastWatchdogDesc}
            </div>
          </div>
          <span style={{ fontSize: 12.5, color: "var(--muted)" }}>
            {status
              ? (status.lastWatchdogEvent ?? t.status.noWatchdogEvent)
              : t.status.detecting}
          </span>
        </div>}
      </div>

      {watchdogEnabled && <div className="card" style={{ marginTop: 14 }}>
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            marginBottom: 10,
            gap: 12,
            flexWrap: "wrap",
          }}
        >
          <div>
            <div style={{ fontWeight: 600 }}>
              {t.status.monitorTitle(monitor?.sessions.length ?? 0)}
            </div>
            <div style={{ fontSize: 12, color: "var(--muted)" }}>
              {t.status.monitorDesc}
            </div>
          </div>
          <span
            className={`pill ${
              (monitor?.stalledBackground.length ?? 0) > 0
                ? "pill-amber"
                : "pill-green"
            }`}
          >
            {(monitor?.stalledBackground.length ?? 0) > 0
              ? t.status.stalledBadge(monitor?.stalledBackground.length ?? 0)
              : t.status.monitorNormalBadge}
          </span>
        </div>

        {!monitor || monitor.sessions.length === 0 ? (
          <div style={{ fontSize: 12.5, color: "var(--muted)", padding: "8px 0" }}>
            {t.status.noRunningSessions}
          </div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            {monitor.sessions.map((s) => (
              <div
                key={s.conversationId}
                className="status-row"
                style={{
                  padding: "8px 10px",
                  borderRadius: 8,
                  background: s.isStalled
                    ? "rgba(245, 158, 11, 0.10)"
                    : "rgba(255, 255, 255, 0.025)",
                  border: s.isStalled
                    ? "1px solid rgba(245, 158, 11, 0.42)"
                    : "1px solid rgba(255, 255, 255, 0.06)",
                }}
              >
                <div style={{ minWidth: 0 }}>
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: 6,
                      fontWeight: 600,
                      fontSize: 13,
                    }}
                  >
                    <span
                      className={`pill ${
                        s.isForeground ? "pill-blue" : "pill-gray"
                      }`}
                      style={{ fontSize: 11 }}
                    >
                      {s.isForeground
                        ? t.status.foregroundBadge
                        : t.status.backgroundBadge}
                    </span>
                    <span
                      style={{
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {s.title}
                    </span>
                    <span
                      className="mono"
                      style={{ fontSize: 11.5, color: "var(--muted)" }}
                    >
                      ({s.shortId})
                    </span>
                  </div>
                  <div
                    className="mono"
                    style={{ fontSize: 11.5, color: "var(--muted)", marginTop: 3 }}
                  >
                    {t.status.sessionMeta(
                      s.turnUserIdx,
                      s.maxStepIdx,
                      Math.round(s.turnPayloadBytes / 1024)
                    )}
                  </div>
                </div>
                <div className="toolbar" style={{ flexShrink: 0 }}>
                  {s.toolRunning ? (
                    <span className="pill pill-blue">{t.status.toolRunningBadge}</span>
                  ) : s.isStalled ? (
                    <span className="pill pill-amber">
                      {t.status.stalledSecBadge(s.idleSec, s.idleThresholdSec)}
                    </span>
                  ) : (
                    <span className="pill pill-green">
                      {t.status.idleSecBadge(s.idleSec, s.idleThresholdSec)}
                    </span>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>}
    </>
  );
}

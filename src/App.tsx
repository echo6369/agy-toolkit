import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  BarChart3,
  FileCheck2,
  Globe,
  ShieldCheck,
  Sparkles,
  Users,
} from "lucide-react";
import { version } from "../src-tauri/tauri.conf.json";
import { api } from "./api";
import type { EnhancementConfig, TabKey } from "./types";
import { useI18n } from "./i18n";
import { UsageView } from "./components/UsageView";
import { AccountsView } from "./components/AccountsView";
import { EnhancementsView } from "./components/EnhancementsView";
import { CodexReviewView } from "./components/CodexReviewView";
import { StatusView } from "./components/StatusView";

export default function App() {
  const { locale, setLocale, t } = useI18n();
  const [selectedTab, setTab] = useState<TabKey>("usage");
  const [savedConfig, setSavedConfig] = useState<EnhancementConfig | null>(null);
  const [watchdogEnabled, setWatchdogEnabled] = useState<boolean | null>(null);
  const [codexAvailable, setCodexAvailable] = useState<boolean | null>(null);
  const codexProbe = useRef<Promise<boolean>>();
  const codexEntry = savedConfig?.codexReviewEntry;
  const showCodexReview = codexEntry === "show"
    || (codexEntry === "auto" && codexAvailable === true);
  const tab = selectedTab === "codexReview" && !showCodexReview ? "usage" : selectedTab;
  // 记录访问过的页面，采用 Keep-Alive 隐藏而非销毁，实现左侧菜单 0ms 瞬切零卡顿
  const [visited, setVisited] = useState<Record<TabKey, boolean>>({
    usage: true,
    accounts: false,
    enhancements: false,
    codexReview: false,
    status: false,
  });
  const [toast, setToast] = useState<{ msg: string; isError?: boolean } | null>(
    null
  );

  const switchTab = (next: TabKey) => {
    setTab(next);
    setVisited((prev) => (prev[next] ? prev : { ...prev, [next]: true }));
  };

  const notify = (msg: string, isError = false) => {
    setToast({ msg, isError });
  };

  useEffect(() => {
    let active = true;
    api.getEnhancementConfig().then((config) => {
      if (!active) return;
      setSavedConfig((current) => current ?? config);
      setWatchdogEnabled((current) => current ?? config.watchdogEnabled);
    }).catch((err) => {
      if (active) notify(String(err), true);
    });
    codexProbe.current ??= api.detectCodexReviewAvailable();
    codexProbe.current.then((available) => {
      if (active) setCodexAvailable(available);
    }).catch(() => {
      if (active) setCodexAvailable(false);
    });
    return () => { active = false; };
  }, []);

  useEffect(() => {
    if (!showCodexReview) {
      setTab((current) => current === "codexReview" ? "usage" : current);
      setVisited((current) => current.codexReview ? { ...current, codexReview: false } : current);
    }
  }, [showCodexReview]);

  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(null), 3600);
    return () => clearTimeout(timer);
  }, [toast]);

  // 响应系统托盘快捷菜单事件、账号预计重试时间到点提醒与侧栏防卡死告警
  useEffect(() => {
    const listeners = [
      listen<EnhancementConfig>("enhancements:saved", ({ payload }) => {
        setSavedConfig(payload);
        setWatchdogEnabled(payload.watchdogEnabled);
      }),
      listen<boolean>("tray:watchdog-toggled", ({ payload }) => {
        setWatchdogEnabled(payload);
        notify(payload ? t.app.trayWatchdogResumed : t.app.trayWatchdogPaused);
      }),
      listen<{ accountId: string; accountName: string; message: string }>(
        "account:retry-ready",
        (ev) => notify(`⏰ ${ev.payload.message}`)
      ),
      listen<{ conversationId: string; title: string; message: string }>(
        "watchdog:stall-alert",
        (ev) => notify(`⚠️ ${ev.payload.message}`, true)
      ),
    ];
    return () => {
      for (const listener of listeners) void listener.then((unlisten) => unlisten(), () => {});
    };
  }, [t]);

  const navItems: { key: TabKey; label: string; icon: JSX.Element }[] = [
    { key: "usage", label: t.app.navUsage, icon: <BarChart3 size={16} /> },
    { key: "accounts", label: t.app.navAccounts, icon: <Users size={16} /> },
    { key: "enhancements", label: t.app.navEnhancements, icon: <Sparkles size={16} /> },
    { key: "codexReview", label: t.app.navCodexReview, icon: <FileCheck2 size={16} /> },
    { key: "status", label: t.app.navStatus, icon: <Activity size={16} /> },
  ];

  const xmasPreset = savedConfig?.christmasThemeEnabled
    ? savedConfig.christmasThemePreset || "aurora"
    : undefined;

  return (
    <div className="app-shell" data-xmas-preset={xmasPreset}>
      {xmasPreset && (
        <div className="toolkit-xmas-aurora" aria-hidden="true" />
      )}
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-badge">A</div>
          <div>
            <div className="brand-title">AgyToolkit</div>
            <div className="brand-sub">{t.app.brandSub} v{version}</div>
          </div>
        </div>

        <nav className="nav-list">
          {navItems.filter(({ key }) => key !== "codexReview" || showCodexReview).map((item) => (
            <button
              key={item.key}
              className={`nav-item ${tab === item.key ? "active" : ""}`}
              onClick={() => switchTab(item.key)}
            >
              {item.icon}
              <span>{item.label}</span>
            </button>
          ))}
        </nav>

        <div className="lang-switch">
          <span className="lang-switch-label">
            <Globe size={13} />
            {t.app.langLabel}
          </span>
          <div className="lang-switch-group" role="group" aria-label={t.app.langLabel}>
            <button
              type="button"
              className={`lang-btn ${locale === "zh" ? "active" : ""}`}
              onClick={() => setLocale("zh")}
            >
              中文
            </button>
            <button
              type="button"
              className={`lang-btn ${locale === "en" ? "active" : ""}`}
              onClick={() => setLocale("en")}
            >
              EN
            </button>
          </div>
        </div>

        <div className="safety-note">
          <div
            style={{
              display: "flex",
              alignItems: "center",
              gap: 6,
              fontWeight: 600,
              marginBottom: 4,
            }}
          >
            <ShieldCheck size={14} />
            {t.app.safetyTitle}
          </div>
          {t.app.safetyDesc}
        </div>
      </aside>

      <main className="main-area">
        {visited.usage && (
          <div style={{ display: tab === "usage" ? "block" : "none" }}>
            <UsageView notify={notify} active={tab === "usage"} />
          </div>
        )}
        {visited.accounts && (
          <div style={{ display: tab === "accounts" ? "block" : "none" }}>
            <AccountsView notify={notify} />
          </div>
        )}
        {visited.enhancements && (
          <div style={{ display: tab === "enhancements" ? "block" : "none" }}>
            <EnhancementsView
              notify={notify}
              savedConfig={savedConfig}
              watchdogEnabled={watchdogEnabled}
              codexAvailable={codexAvailable}
            />
          </div>
        )}
        {showCodexReview && visited.codexReview && (
          <div style={{ display: tab === "codexReview" ? "block" : "none" }}>
            <CodexReviewView notify={notify} />
          </div>
        )}
        {visited.status && (
          <div style={{ display: tab === "status" ? "block" : "none" }}>
            <StatusView notify={notify} watchdogEnabled={watchdogEnabled === true} />
          </div>
        )}
      </main>

      {toast && (
        <div className={`toast ${toast.isError ? "toast-error" : ""}`}>
          {toast.msg}
        </div>
      )}
    </div>
  );
}

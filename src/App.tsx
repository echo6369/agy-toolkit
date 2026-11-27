import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  BarChart3,
  Globe,
  ShieldCheck,
  Sparkles,
  Users,
} from "lucide-react";
import type { TabKey } from "./types";
import { useI18n } from "./i18n";
import { UsageView } from "./components/UsageView";
import { AccountsView } from "./components/AccountsView";
import { EnhancementsView } from "./components/EnhancementsView";
import { StatusView } from "./components/StatusView";

export default function App() {
  const { locale, setLocale, t } = useI18n();
  const [tab, setTab] = useState<TabKey>("usage");
  // 记录访问过的页面，采用 Keep-Alive 隐藏而非销毁，实现左侧菜单 0ms 瞬切零卡顿
  const [visited, setVisited] = useState<Record<TabKey, boolean>>({
    usage: true,
    accounts: false,
    enhancements: false,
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
    if (!toast) return;
    const timer = setTimeout(() => setToast(null), 3600);
    return () => clearTimeout(timer);
  }, [toast]);

  // 响应系统托盘快捷菜单事件、账号预计重试时间到点提醒与侧栏防卡死告警
  useEffect(() => {
    let unlistenWd: (() => void) | undefined;
    let unlistenRetry: (() => void) | undefined;
    let unlistenStall: (() => void) | undefined;
    listen<boolean>("tray:watchdog-toggled", (ev) => {
      notify(ev.payload ? t.app.trayWatchdogResumed : t.app.trayWatchdogPaused);
    }).then((fn) => (unlistenWd = fn));
    listen<{ accountId: string; accountName: string; message: string }>(
      "account:retry-ready",
      (ev) => {
        notify(`⏰ ${ev.payload.message}`);
      }
    ).then((fn) => (unlistenRetry = fn));
    listen<{ conversationId: string; title: string; message: string }>(
      "watchdog:stall-alert",
      (ev) => {
        notify(`⚠️ ${ev.payload.message}`, true);
      }
    ).then((fn) => (unlistenStall = fn));
    return () => {
      unlistenWd?.();
      unlistenRetry?.();
      unlistenStall?.();
    };
  }, [t]);

  const navItems: { key: TabKey; label: string; icon: JSX.Element }[] = [
    { key: "usage", label: t.app.navUsage, icon: <BarChart3 size={16} /> },
    { key: "accounts", label: t.app.navAccounts, icon: <Users size={16} /> },
    { key: "enhancements", label: t.app.navEnhancements, icon: <Sparkles size={16} /> },
    { key: "status", label: t.app.navStatus, icon: <Activity size={16} /> },
  ];

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-badge">A</div>
          <div>
            <div className="brand-title">AgyToolkit</div>
            <div className="brand-sub">{t.app.brandSub}</div>
          </div>
        </div>

        <nav className="nav-list">
          {navItems.map((item) => (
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
            <UsageView notify={notify} />
          </div>
        )}
        {visited.accounts && (
          <div style={{ display: tab === "accounts" ? "block" : "none" }}>
            <AccountsView notify={notify} />
          </div>
        )}
        {visited.enhancements && (
          <div style={{ display: tab === "enhancements" ? "block" : "none" }}>
            <EnhancementsView notify={notify} />
          </div>
        )}
        {visited.status && (
          <div style={{ display: tab === "status" ? "block" : "none" }}>
            <StatusView notify={notify} />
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

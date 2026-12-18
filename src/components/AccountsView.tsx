import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Check,
  Clock,
  KeyRound,
  Mail,
  Pencil,
  Play,
  Plus,
  Trash2,
  X,
} from "lucide-react";
import { api } from "../api";
import { useI18n, type Messages } from "../i18n";
import type { AccountProfile } from "../types";
import { CodexAccountsPanel } from "./CodexAccountsPanel";

const PRESET_COLORS = [
  "#38bdf8",
  "#34d399",
  "#a78bfa",
  "#f59e0b",
  "#f472b6",
  "#60a5fa",
];

function formatRetryCountdown(
  iso: string | null,
  accText: Messages["accounts"]
): { text: string; expired: boolean } | null {
  if (!iso) return null;
  const target = new Date(iso).getTime();
  if (Number.isNaN(target)) return null;
  const diffMs = target - Date.now();
  const timeStr = new Date(target).toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
  });
  if (diffMs <= 0) {
    return { text: accText.retryExpired(timeStr), expired: true };
  }
  const mins = Math.ceil(diffMs / 60000);
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return {
    text: accText.retryCountdown(timeStr, h, m),
    expired: false,
  };
}

export function AccountsView({
  notify,
}: {
  notify: (msg: string, isError?: boolean) => void;
}) {
  const { t } = useI18n();
  const [accountPlatform, setAccountPlatform] = useState<"agy" | "codex">("agy");
  const [accounts, setAccounts] = useState<AccountProfile[]>([]);
  const [name, setName] = useState("");
  const [note, setNote] = useState("");
  const [color, setColor] = useState(PRESET_COLORS[0]);
  const [captureNow, setCaptureNow] = useState(true);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const accountActionsDisabled = busyId !== null || adding;
  const [manualRetryMap, setManualRetryMap] = useState<Record<string, string>>({});
  const [currentEmail, setCurrentEmail] = useState<string | null>(null);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editName, setEditName] = useState("");
  const [editNote, setEditNote] = useState("");
  const [editColor, setEditColor] = useState(PRESET_COLORS[0]);
  const [confirmDialog, setConfirmDialog] = useState<{
    kind: "overwrite-capture" | "delete";
    acc: AccountProfile;
    liveEmail?: string | null;
  } | null>(null);
  const [, setNowTick] = useState(0);

  const load = async () => {
    try {
      const [list, liveEm] = await Promise.all([
        api.getAccounts(),
        api.getCurrentLoginEmail().catch(() => null),
      ]);
      setAccounts(list);
      setCurrentEmail(liveEm);
    } catch (e) {
      notify(String(e), true);
    }
  };

  useEffect(() => {
    load();
    // 每 15 秒刷新一次倒计时文本，停留在页面时到点即可自动高亮
    const timer = setInterval(() => setNowTick((n) => n + 1), 15000);
    return () => clearInterval(timer);
  }, []);

  const handleAdd = async () => {
    const finalName =
      name.trim() || (captureNow && currentEmail ? currentEmail.split("@")[0] : "");
    if (!finalName) {
      notify(t.accounts.nameRequiredAdd, true);
      return;
    }
    setAdding(true);
    try {
      const created = await api.addAccount({ name: finalName, note, color, captureNow });
      setName("");
      setNote("");
      notify(
        captureNow
          ? t.accounts.createdWithCapture(created.email)
          : t.accounts.createdSlotOnly
      );
      await load();
    } catch (e) {
      notify(String(e), true);
    } finally {
      setAdding(false);
    }
  };

  const startEdit = (acc: AccountProfile) => {
    setEditingId(acc.id);
    setEditName(acc.name);
    setEditNote(acc.note);
    setEditColor(acc.color);
  };

  const cancelEdit = () => {
    setEditingId(null);
  };

  const saveEdit = async (acc: AccountProfile) => {
    if (!editName.trim()) {
      notify(t.accounts.nameRequiredEdit, true);
      return;
    }
    setBusyId(acc.id);
    try {
      await api.updateAccount({
        id: acc.id,
        name: editName.trim(),
        note: editNote.trim(),
        color: editColor,
        retryAfter: acc.retryAfter,
      });
      setEditingId(null);
      notify(t.accounts.updatedAccount(editName.trim()));
      load();
    } catch (e) {
      notify(String(e), true);
    } finally {
      setBusyId(null);
    }
  };

  const executeCapture = async (acc: AccountProfile) => {
    setBusyId(acc.id);
    try {
      const updated = await api.captureAccountCredential(acc.id);
      notify(t.accounts.capturedCredential(updated.name, updated.email));
      await load();
    } catch (e) {
      notify(String(e), true);
    } finally {
      setBusyId(null);
    }
  };

  const handleCaptureClick = async (acc: AccountProfile) => {
    if (!acc.hasVault) {
      await executeCapture(acc);
      return;
    }
    // 已有凭据时，先实时读取当前登录邮箱并弹出二次确认框防误覆盖
    setBusyId(acc.id);
    try {
      const liveEmail = await api.getCurrentLoginEmail().catch(() => currentEmail);
      setCurrentEmail(liveEmail);
      setConfirmDialog({ kind: "overwrite-capture", acc, liveEmail });
    } finally {
      setBusyId(null);
    }
  };

  const handleSwitch = async (acc: AccountProfile) => {
    setBusyId(acc.id);
    try {
      await api.switchAccount(acc.id);
      notify(t.accounts.switchedAccount(acc.name));
      await load();
    } catch (e) {
      notify(String(e), true);
    } finally {
      setBusyId(null);
    }
  };

  const setRetryAfter = async (acc: AccountProfile, iso: string | null) => {
    try {
      await api.updateAccount({
        id: acc.id,
        name: acc.name,
        note: acc.note,
        color: acc.color,
        retryAfter: iso,
      });
      notify(iso ? t.accounts.retrySet(acc.name) : t.accounts.retryCleared);
      load();
    } catch (e) {
      notify(String(e), true);
    }
  };

  const markPlus5Hours = (acc: AccountProfile) => {
    const dt = new Date(Date.now() + 5 * 3600 * 1000).toISOString();
    setRetryAfter(acc, dt);
  };

  const handleManualTime = (acc: AccountProfile) => {
    const raw = (manualRetryMap[acc.id] || "").trim();
    if (!raw) return;
    // 支持 HH:MM 简写或完整日期时间
    let targetDate: Date;
    if (/^\d{1,2}:\d{2}$/.test(raw)) {
      const [hh, mm] = raw.split(":").map(Number);
      targetDate = new Date();
      targetDate.setHours(hh, mm, 0, 0);
      if (targetDate.getTime() < Date.now()) {
        targetDate.setDate(targetDate.getDate() + 1);
      }
    } else {
      targetDate = new Date(raw);
    }
    if (Number.isNaN(targetDate.getTime())) {
      notify(t.accounts.invalidTimeFormat, true);
      return;
    }
    setRetryAfter(acc, targetDate.toISOString());
    setManualRetryMap({ ...manualRetryMap, [acc.id]: "" });
  };

  const executeDelete = async (acc: AccountProfile) => {
    try {
      await api.deleteAccount(acc.id);
      notify(t.accounts.deletedAccount(acc.name));
      load();
    } catch (e) {
      notify(String(e), true);
    }
  };

  const handleDeleteClick = (acc: AccountProfile) => {
    setConfirmDialog({ kind: "delete", acc });
  };

  return (
    <>
      <div className="page-header">
        <div>
          <div className="page-title">
            {accountPlatform === "agy" ? t.accounts.title : t.codexAccounts.title}
          </div>
          <div className="page-desc">
            {accountPlatform === "agy" ? t.accounts.desc : t.codexAccounts.desc}
          </div>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
          {accountPlatform === "agy" && currentEmail && (
            <span
              className="pill pill-blue mono"
              style={{ display: "inline-flex", alignItems: "center", gap: 6, fontSize: 12 }}
              title={t.accounts.currentLoginTitle}
            >
              <Mail size={13} /> {t.accounts.currentLoginPrefix}
              {currentEmail}
            </span>
          )}
          <div className="account-subtabs" style={{ marginBottom: 0 }}>
            <button
              className={`account-subtab ${accountPlatform === "agy" ? "active" : ""}`}
              onClick={() => setAccountPlatform("agy")}
            >
              {t.accounts.tabAgy}
            </button>
            <button
              className={`account-subtab ${accountPlatform === "codex" ? "active" : ""}`}
              onClick={() => setAccountPlatform("codex")}
            >
              {t.accounts.tabCodex}
            </button>
          </div>
        </div>
      </div>

      {accountPlatform === "codex" ? (
        <CodexAccountsPanel notify={notify} />
      ) : (
        <>

      {/* 新增账号卡片 */}
      <div className="card">
        <div style={{ fontWeight: 600, marginBottom: 10 }}>{t.accounts.createTitle}</div>
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "180px 1fr auto",
            gap: 10,
            alignItems: "center",
          }}
        >
          <input
            className="input"
            placeholder={t.accounts.namePlaceholder}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <input
            className="input"
            placeholder={t.accounts.notePlaceholder}
            value={note}
            onChange={(e) => setNote(e.target.value)}
          />
          <button className="btn btn-primary" disabled={accountActionsDisabled} onClick={handleAdd}>
            <Plus size={14} /> {t.accounts.addBtn}
          </button>
        </div>
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            marginTop: 10,
            flexWrap: "wrap",
            gap: 12,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <span style={{ fontSize: 12, color: "var(--muted)" }}>
              {t.accounts.colorLabel}
            </span>
            {PRESET_COLORS.map((c) => (
              <button
                key={c}
                onClick={() => setColor(c)}
                style={{
                  width: 18,
                  height: 18,
                  borderRadius: "50%",
                  background: c,
                  border:
                    color === c ? "2px solid #fff" : "1px solid transparent",
                  cursor: "pointer",
                }}
              />
            ))}
          </div>
          <label
            style={{
              display: "flex",
              alignItems: "center",
              gap: 6,
              fontSize: 12.5,
              color: "var(--muted)",
              cursor: "pointer",
            }}
          >
            <input
              type="checkbox"
              checked={captureNow}
              onChange={(e) => setCaptureNow(e.target.checked)}
            />
            {t.accounts.captureNowLabel}
          </label>
        </div>
      </div>

      {/* 账号列表 */}
      <div style={{ display: "grid", gap: 12 }}>
        {accounts.length === 0 ? (
          <div
            className="card"
            style={{ textAlign: "center", color: "var(--muted)", padding: 32 }}
          >
            {t.accounts.emptyList}
          </div>
        ) : (
          accounts.map((acc) => {
            const retryInfo = formatRetryCountdown(acc.retryAfter, t.accounts);
            return (
              <div
                key={acc.id}
                className="card"
                style={{
                  borderColor: acc.isActive
                    ? "rgba(56, 189, 248, 0.45)"
                    : "var(--border)",
                }}
              >
                <div
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    gap: 12,
                    flexWrap: "wrap",
                  }}
                >
                  {editingId === acc.id ? (
                    <div
                      style={{
                        display: "flex",
                        flexDirection: "column",
                        gap: 8,
                        flex: 1,
                        minWidth: 260,
                      }}
                    >
                      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                        <input
                          className="input"
                          style={{ width: 170 }}
                          placeholder={t.accounts.editNamePlaceholder}
                          value={editName}
                          onChange={(e) => setEditName(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") saveEdit(acc);
                            if (e.key === "Escape") cancelEdit();
                          }}
                          autoFocus
                        />
                        <input
                          className="input"
                          style={{ flex: 1, minWidth: 160 }}
                          placeholder={t.accounts.editNotePlaceholder}
                          value={editNote}
                          onChange={(e) => setEditNote(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") saveEdit(acc);
                            if (e.key === "Escape") cancelEdit();
                          }}
                        />
                      </div>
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
                          disabled={accountActionsDisabled}
                          onClick={() => saveEdit(acc)}
                        >
                          <Check size={13} /> {t.accounts.save}
                        </button>
                        <button
                          className="btn"
                          style={{ padding: "4px 10px", fontSize: 12 }}
                          onClick={cancelEdit}
                        >
                          <X size={13} /> {t.accounts.cancel}
                        </button>
                      </div>
                    </div>
                  ) : (
                    <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                      <span
                        style={{
                          width: 12,
                          height: 12,
                          borderRadius: "50%",
                          background: acc.color,
                          flexShrink: 0,
                        }}
                      />
                      <div>
                        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                          <strong style={{ fontSize: 15 }}>{acc.name}</strong>
                          {acc.isActive && (
                            <span className="pill pill-blue">{t.accounts.activeBadge}</span>
                          )}
                          {acc.hasVault ? (
                            <span className="pill pill-green">{t.accounts.vaultReadyBadge}</span>
                          ) : (
                            <span className="pill pill-amber">{t.accounts.vaultEmptyBadge}</span>
                          )}
                        </div>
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
                          {acc.email && (
                            <span
                              className="mono"
                              style={{
                                display: "inline-flex",
                                alignItems: "center",
                                gap: 4,
                                color: "#cbd5e1",
                              }}
                            >
                              <Mail size={12} /> {acc.email}
                            </span>
                          )}
                          {acc.note && <span>{acc.note}</span>}
                        </div>
                      </div>
                    </div>
                  )}

                  <div className="toolbar">
                    <button
                      className="btn"
                      disabled={accountActionsDisabled}
                      onClick={() => startEdit(acc)}
                      title={t.accounts.editBtnTitle}
                    >
                      <Pencil size={13} /> {t.accounts.editBtn}
                    </button>
                    <button
                      className="btn"
                      disabled={accountActionsDisabled}
                      onClick={() => handleCaptureClick(acc)}
                      title={
                        acc.hasVault
                          ? t.accounts.captureOverwriteTitle
                          : t.accounts.captureNewTitle
                      }
                    >
                      <KeyRound size={14} /> {t.accounts.captureBtn}
                    </button>
                    <button
                      className="btn btn-primary"
                      disabled={accountActionsDisabled || !acc.hasVault}
                      onClick={() => handleSwitch(acc)}
                    >
                      <Play size={14} />
                      {busyId === acc.id ? t.accounts.switchingBtn : t.accounts.switchBtn}
                    </button>
                    <button
                      className="btn btn-danger"
                      disabled={accountActionsDisabled}
                      onClick={() => handleDeleteClick(acc)}
                      title={t.accounts.deleteBtnTitle}
                    >
                      <Trash2 size={14} />
                    </button>
                  </div>
                </div>

                {/* 预计重试时间提醒区（纯本地，绝不联网查额度） */}
                <div
                  style={{
                    marginTop: 12,
                    paddingTop: 10,
                    borderTop: "1px solid var(--border)",
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 10,
                    flexWrap: "wrap",
                  }}
                >
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <Clock size={14} color="var(--muted)" />
                    {retryInfo ? (
                      <span
                        className={`pill ${
                          retryInfo.expired ? "pill-green" : "pill-amber"
                        }`}
                      >
                        {retryInfo.text}
                      </span>
                    ) : (
                      <span style={{ fontSize: 12, color: "var(--muted)" }}>
                        {t.accounts.retryUnset}
                      </span>
                    )}
                    {acc.retryAfter && (
                      <button
                        className="btn"
                        style={{ padding: "2px 8px", fontSize: 11.5 }}
                        disabled={accountActionsDisabled}
                        onClick={() => setRetryAfter(acc, null)}
                      >
                        {t.accounts.clear}
                      </button>
                    )}
                  </div>

                  <div className="toolbar">
                    <button
                      className="btn"
                      style={{ padding: "4px 9px", fontSize: 12 }}
                      disabled={accountActionsDisabled}
                      onClick={() => markPlus5Hours(acc)}
                    >
                      {t.accounts.plus5hBtn}
                    </button>
                    <input
                      className="input"
                      style={{ width: 110, padding: "4px 8px", fontSize: 12 }}
                      placeholder={t.accounts.manualTimePlaceholder}
                      value={manualRetryMap[acc.id] || ""}
                      onChange={(e) =>
                        setManualRetryMap({
                          ...manualRetryMap,
                          [acc.id]: e.target.value,
                        })
                      }
                    />
                    <button
                      className="btn"
                      style={{ padding: "4px 9px", fontSize: 12 }}
                      disabled={accountActionsDisabled}
                      onClick={() => handleManualTime(acc)}
                    >
                      {t.accounts.setReminderBtn}
                    </button>
                  </div>
                </div>
              </div>
            );
          })
        )}
      </div>

      {/* 防误操作二次确认弹窗（覆盖凭据 / 删除档位） */}
      {confirmDialog && (
        <div
          onClick={() => setConfirmDialog(null)}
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
              maxWidth: 460,
              borderColor:
                confirmDialog.kind === "delete"
                  ? "rgba(239, 68, 68, 0.45)"
                  : "rgba(245, 158, 11, 0.45)",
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
                color:
                  confirmDialog.kind === "delete" ? "#fca5a5" : "#fcd34d",
              }}
            >
              <AlertTriangle size={17} />
              {confirmDialog.kind === "delete"
                ? t.accounts.confirmDeleteTitle(confirmDialog.acc.name)
                : t.accounts.confirmOverwriteTitle(confirmDialog.acc.name)}
            </div>

            {confirmDialog.kind === "overwrite-capture" ? (
              <div style={{ fontSize: 13, color: "var(--muted)", lineHeight: 1.65 }}>
                <p style={{ margin: "0 0 8px" }}>{t.accounts.overwriteDesc}</p>
                <div
                  style={{
                    background: "rgba(255,255,255,0.03)",
                    border: "1px solid var(--border)",
                    borderRadius: 8,
                    padding: "8px 10px",
                    display: "grid",
                    gap: 4,
                    fontSize: 12.5,
                  }}
                >
                  <div>
                    {t.accounts.slotEmailLabel}
                    <span className="mono" style={{ color: "#e2e8f0" }}>
                      {confirmDialog.acc.email || t.accounts.unrecorded}
                    </span>
                  </div>
                  <div>
                    {t.accounts.liveEmailLabel}
                    <span className="mono" style={{ color: "#38bdf8" }}>
                      {confirmDialog.liveEmail || t.accounts.notDetected}
                    </span>
                  </div>
                </div>
                {confirmDialog.acc.email &&
                  confirmDialog.liveEmail &&
                  confirmDialog.acc.email.toLowerCase() !==
                    confirmDialog.liveEmail.toLowerCase() && (
                    <div
                      style={{
                        marginTop: 8,
                        padding: "6px 10px",
                        borderRadius: 6,
                        background: "rgba(245, 158, 11, 0.14)",
                        border: "1px solid rgba(245, 158, 11, 0.35)",
                        color: "#fde68a",
                        fontSize: 12,
                      }}
                    >
                      {t.accounts.emailMismatchWarn}
                    </div>
                  )}
              </div>
            ) : (
              <div style={{ fontSize: 13, color: "var(--muted)", lineHeight: 1.65 }}>
                {t.accounts.deleteDescPrefix}
                <span className="mono" style={{ color: "#e2e8f0" }}>
                  {confirmDialog.acc.email || confirmDialog.acc.name}
                </span>
                {t.accounts.deleteDescSuffix}
              </div>
            )}

            <div
              className="toolbar"
              style={{ justifyContent: "flex-end", marginTop: 16 }}
            >
              <button className="btn" onClick={() => setConfirmDialog(null)}>
                {t.accounts.cancel}
              </button>
              {confirmDialog.kind === "overwrite-capture" ? (
                <button
                  className="btn btn-primary"
                  disabled={accountActionsDisabled}
                  onClick={() => {
                    const target = confirmDialog.acc;
                    setConfirmDialog(null);
                    executeCapture(target);
                  }}
                >
                  {t.accounts.confirmOverwriteBtn}
                </button>
              ) : (
                <button
                  className="btn btn-danger"
                  disabled={accountActionsDisabled}
                  onClick={() => {
                    const target = confirmDialog.acc;
                    setConfirmDialog(null);
                    executeDelete(target);
                  }}
                >
                  {t.accounts.confirmDeleteBtn}
                </button>
              )}
            </div>
          </div>
        </div>
      )}
        </>
      )}
    </>
  );
}

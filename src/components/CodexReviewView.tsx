import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { Activity, Check, ChevronRight, Cpu, RefreshCw, Save, SlidersHorizontal } from "lucide-react";
import { api } from "../api";
import { useI18n, type Messages } from "../i18n";
import type {
  CodexCategory,
  CodexConfigChange,
  CodexConfigValues,
  CodexDiagnostic,
  CodexHealthReport,
  CodexHistorySnapshot,
  CodexReviewSettings,
} from "../types";

type ReviewMessages = Messages["codexReview"];
type Field = keyof CodexConfigValues;
type Draft = Record<Field, string>;
type SaveChange = Extract<CodexConfigChange, { action: "save" }>;

const EFFORTS = ["low", "medium", "high", "xhigh", "max", "ultra"];
const MODES = ["structured", "adversarial", "native"] as const;
const CATEGORIES: CodexCategory[] = ["RUNNING", "APPROVE", "WARN", "BLOCK", "EXECUTED", "FAILED", "CANCELLED", "OTHER"];
const BADGE: Record<CodexCategory, string> = {
  RUNNING: "pill-blue", APPROVE: "pill-green", WARN: "pill-amber", BLOCK: "pill-red",
  FAILED: "pill-red", CANCELLED: "pill-gray", EXECUTED: "pill-blue", OTHER: "pill-gray",
};

function formatUsageTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
  return String(n);
}

function formValues(config: CodexConfigValues): Draft {
  return {
    executionSandbox: config.executionSandbox ?? "workspace-write",
    executionNetworkAccess: config.executionNetworkAccess === true ? "true" : "false",
    reuseThread: config.reuseThread === false ? "false" : "true",
    ephemeralThreads: config.ephemeralThreads === true ? "true" : "false",
    apiBaseUrl: config.apiBaseUrl ?? "",
    defaultExecutionEffort: config.defaultExecutionEffort ?? "",
    defaultModel: config.defaultModel ?? "",
    defaultPlanEffort: config.defaultPlanEffort ?? "",
    defaultDiffEffort: config.defaultDiffEffort ?? "",
    defaultDiffMode: config.defaultDiffMode ?? "",
    waitSeconds: config.waitSeconds?.toString() ?? "",
    maxHistoryEntries: config.maxHistoryEntries?.toString() ?? "",
    enableHistoryLog: config.enableHistoryLog?.toString() ?? "",
    allowProjectPolicyOverrides: config.allowProjectPolicyOverrides?.toString() ?? "",
    customInstructions: config.customInstructions ?? "",
    ignorePaths: config.ignorePaths?.join("\n") ?? "",
  };
}

function configValue(field: Field, input: string): SaveChange["changes"][string] {
  const value = input.trim();
  if (!value) return null;
  switch (field) {
    case "waitSeconds":
    case "maxHistoryEntries":
      return Number(value);
    case "executionNetworkAccess":
    case "reuseThread":
    case "ephemeralThreads":
    case "enableHistoryLog":
    case "allowProjectPolicyOverrides":
      return value === "true";
    case "ignorePaths":
      return value.split("\n").map((line) => line.trim()).filter(Boolean);
    default:
      return value;
  }
}

function asDiagnostic(error: unknown): CodexDiagnostic {
  if (error && typeof error === "object" && "code" in error && typeof error.code === "string") {
    return {
      code: error.code,
      detail: "detail" in error && typeof error.detail === "string" ? error.detail : null,
    };
  }
  return { code: "unknown", detail: String(error) };
}

function Diagnostic({ diagnostic, messages }: { diagnostic: CodexDiagnostic; messages: ReviewMessages }) {
  const code = diagnostic.code as keyof ReviewMessages["errors"];
  const message = messages.errors[code];
  const field = diagnostic.detail as Field;
  const label = code === "invalidSetting" && Object.prototype.hasOwnProperty.call(messages.fields, field)
    ? messages.fields[field] : null;
  return (
    <div className="review-diagnostic" role="status">
      <span>{typeof message === "string" ? message : messages.errors.unknown} {label}</span>
      {diagnostic.detail && !label && (
        <details><summary>{messages.details}</summary><pre>{diagnostic.detail}</pre></details>
      )}
    </div>
  );
}

export function CodexReviewView({ notify }: { notify: (message: string, error?: boolean) => void }) {
  const { locale, t } = useI18n();
  const m = t.codexReview;
  const [settings, setSettings] = useState<CodexReviewSettings>();
  const [draft, setDraft] = useState<Draft>(() => formValues({}));
  const [settingsBusy, setSettingsBusy] = useState(true);
  const [settingsError, setSettingsError] = useState<CodexDiagnostic>();
  const [confirmReset, setConfirmReset] = useState(false);
  const [backupPath, setBackupPath] = useState<string>();
  const settingsRequest = useRef(0);

  const [customApi, setCustomApi] = useState(false);
  const [apiKey, setApiKey] = useState("");
  const [catalog, setCatalog] = useState<string[]>();
  const [catalogOpen, setCatalogOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [fetching, setFetching] = useState(false);
  const [catalogError, setCatalogError] = useState<CodexDiagnostic>();
  const catalogRequest = useRef(0);

  function clearCatalog() {
    catalogRequest.current++;
    setCatalog(undefined);
    setCatalogOpen(false);
    setCatalogError(undefined);
    setFetching(false);
    setQuery("");
  }

  const [health, setHealth] = useState<CodexHealthReport>();
  const [healthError, setHealthError] = useState<CodexDiagnostic>();
  const [checking, setChecking] = useState(false);
  const healthRequest = useRef(0);

  const [project, setProject] = useState("");
  const [category, setCategory] = useState<CodexCategory | "">("");
  const [history, setHistory] = useState<CodexHistorySnapshot>();
  const [projectOptions, setProjectOptions] = useState<CodexHistorySnapshot["projects"]>([]);
  const [historyError, setHistoryError] = useState<CodexDiagnostic>();
  const [historyBusy, setHistoryBusy] = useState(true);
  const [refresh, setRefresh] = useState(0);

  const baseline = formValues(settings?.config.values ?? {});
  const invalidApi = settings?.config.diagnostics.some(
    ({ code, detail }) => code === "invalidSetting" && detail === "apiBaseUrl",
  );
  const clearInvalidApi = invalidApi && !customApi;
  const changes: SaveChange["changes"] = {};
  for (const field of Object.keys(baseline) as Field[]) {
    if (draft[field] !== baseline[field]) changes[field] = configValue(field, draft[field]);
  }
  if (clearInvalidApi) changes.apiBaseUrl = null;
  if (customApi && apiKey.trim()) changes.apiKey = apiKey.trim();
  const validConnection = !customApi || Boolean(draft.apiBaseUrl.trim() &&
    (apiKey.trim() || draft.apiBaseUrl.trim() === baseline.apiBaseUrl));
  const dirty = Object.keys(changes).length > 0;
  const selectedModel = !customApi ? health?.models.find((model) => model.id === (draft.defaultModel.trim() || health.defaultModel)) : undefined;
  const efforts = selectedModel
    ? selectedModel.efforts.filter((effort) => EFFORTS.includes(effort))
    : EFFORTS;

  const reloadSettings = useCallback(async () => {
    const request = ++settingsRequest.current;
    setSettingsBusy(true);
    setSettingsError(undefined);
    setConfirmReset(false);
    try {
      const result = await api.getCodexReviewSettings();
      if (request !== settingsRequest.current) return;
      clearCatalog();
      setApiKey("");
      setCustomApi(Boolean(result.config.values.apiBaseUrl));
      setSettings(result);
      setDraft(formValues(result.config.values));
    } catch (error) {
      if (request === settingsRequest.current) setSettingsError(asDiagnostic(error));
    } finally {
      if (request === settingsRequest.current) setSettingsBusy(false);
    }
  }, []);

  useEffect(() => {
    void reloadSettings();
    return () => {
      settingsRequest.current++;
      healthRequest.current++;
      catalogRequest.current++;
    };
  }, [reloadSettings]);

  useEffect(() => {
    let active = true;
    setHistoryBusy(true);
    setHistory(undefined);
    setHistoryError(undefined);
    api.getCodexReviewHistory(project || null, category || null)
      .then((result) => {
        if (!active) return;
        setProjectOptions(result.projects);
        if (project && !result.projects.some((item) => item.key === project)) setProject("");
        else setHistory(result);
      })
      .catch((error) => { if (active) setHistoryError(asDiagnostic(error)); })
      .finally(() => { if (active) setHistoryBusy(false); });
    return () => { active = false; };
  }, [project, category, refresh]);

  async function checkHealth() {
    const request = ++healthRequest.current;
    setChecking(true);
    setHealthError(undefined);
    try {
      const result = await api.runCodexReviewHealth();
      if (request === healthRequest.current) setHealth(result);
    } catch (error) {
      if (request === healthRequest.current) {
        setHealth(undefined);
        setHealthError(asDiagnostic(error));
      }
    } finally {
      if (request === healthRequest.current) setChecking(false);
    }
  }

  async function writeSettings(action: "save" | "reset") {
    const revision = settings?.config.revision;
    if (!revision || settingsBusy) return;
    const request = ++settingsRequest.current;
    setSettingsBusy(true);
    setSettingsError(undefined);
    setConfirmReset(false);
    try {
      const result = await api.writeCodexReviewSettings(
        action === "save" ? { action, revision, changes } : { action, revision },
      );
      if (request !== settingsRequest.current) return;
      setSettings((current) => current && { ...current, config: result.config });
      setDraft(formValues(result.config.values));
      setApiKey("");
      setCustomApi(Boolean(result.config.values.apiBaseUrl));
      if (result.backupPath) setBackupPath(result.backupPath);
      notify(m.saved);
    } catch (error) {
      if (request === settingsRequest.current) setSettingsError(asDiagnostic(error));
    } finally {
      if (request === settingsRequest.current) setSettingsBusy(false);
    }
  }

  function setField(field: Field, value: string) {
    setDraft((current) => ({ ...current, [field]: value }));
  }

  function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (settings?.config.editable && dirty && validConnection) void writeSettings("save");
  }

  function effortField(field: "defaultExecutionEffort" | "defaultPlanEffort" | "defaultDiffEffort") {
    const value = draft[field];
    const unsupported = Boolean(value && selectedModel && !efforts.includes(value));
    return (
      <div className="review-field">
        <span>{m.fields[field]}</span>
        <div role="group" aria-label={m.fields[field]} className="review-segments">
          {["", ...efforts, ...(unsupported ? [value] : [])].map((effort) => (
            <button type="button" key={effort} aria-pressed={value === effort}
              onClick={() => setField(field, effort)}>{effort || m.defaults}</button>
          ))}
        </div>
        {unsupported && <small className="review-warning">{m.unsupported}</small>}
      </div>
    );
  }

  async function discover() {
    const request = ++catalogRequest.current;
    setCatalogError(undefined);
    setFetching(true);
    try {
      let models: string[];
      if (customApi) {
        models = await api.fetchCodexModels(draft.apiBaseUrl.trim(), apiKey.trim());
      } else {
        const result = await api.runCodexReviewHealth();
        models = result.models.map(({ id }) => id);
        if (request === catalogRequest.current) setHealth(result);
      }
      if (request === catalogRequest.current) { setCatalog(models); setCatalogOpen(true); setQuery(""); }
    } catch (error) {
      if (request === catalogRequest.current) setCatalogError(asDiagnostic(error));
    } finally {
      if (request === catalogRequest.current) setFetching(false);
    }
  }

  const dateFormat = new Intl.DateTimeFormat(locale === "zh" ? "zh-CN" : "en", {
    dateStyle: "short", timeStyle: "short",
  });

  return (
    <div className="review-page">
      <header className="page-header">
        <div>
          <h1 className="page-title">{m.title}</h1>
          <p className="page-desc">{m.dispatchHint}</p>
        </div>
      </header>

      <section className="card review-card">
        <div className="review-heading">
          <h2><Cpu size={17} />{m.preferences}</h2>
          <button className="btn" onClick={() => void reloadSettings()} disabled={settingsBusy}>
            <RefreshCw size={14} />{dirty ? m.reloadDiscard : m.reload}
          </button>
        </div>
        {settings && <div className="review-current">
          <div><small>{m.activeModel}</small><strong>{baseline.defaultModel || health?.defaultModel || m.defaults}</strong></div>
          <span>{invalidApi ? m.invalidApi : baseline.apiBaseUrl || m.inherited}</span>
        </div>}
        {settingsBusy && !settings && <p className="page-desc" role="status">{m.loading}</p>}
        {settingsError && <Diagnostic diagnostic={settingsError} messages={m} />}
        {settings?.config.diagnostics.map((diagnostic) =>
          <Diagnostic key={diagnostic.code + (diagnostic.detail ?? "")} diagnostic={diagnostic} messages={m} />,
        )}
        {backupPath && <p className="page-desc review-path" role="status">{m.backup} <code>{backupPath}</code></p>}
        {settings?.config.canReset && (
          confirmReset ? (
            <div className="review-reset">
              <p>{m.resetPrompt}</p>
              <div className="toolbar">
                <button className="btn btn-danger" onClick={() => void writeSettings("reset")} disabled={settingsBusy}>{m.confirmReset}</button>
                <button className="btn" onClick={() => setConfirmReset(false)}>{m.cancel}</button>
              </div>
            </div>
          ) : <button className="btn btn-danger" onClick={() => setConfirmReset(true)} disabled={settingsBusy}>{m.reset}</button>
        )}
        {settings?.config.editable && (
          <form onSubmit={save}>
            <fieldset className="review-form" disabled={settingsBusy}>
              <div className="review-full review-field">
                <span>{m.provider}</span>
                <div className="review-segments" role="group" aria-label={m.provider}>
                  {[false, true].map((custom) => <button type="button" key={String(custom)} aria-pressed={customApi === custom}
                    onClick={() => { if (custom === customApi) return; clearCatalog(); setApiKey(""); setCustomApi(custom);
                      setField("apiBaseUrl", custom ? baseline.apiBaseUrl : ""); }}>{custom ? m.customApi : m.inherited}</button>)}
                </div>
              </div>
              {customApi && <>
                <label><span>API Base URL</span><input className="input mono" placeholder="https://api.openai.com/v1"
                  value={draft.apiBaseUrl} onChange={(e) => {clearCatalog(); setApiKey(""); setField("apiBaseUrl", e.target.value);}} />
                  <small className="page-desc">{m.apiHint}</small></label>
                <label><span>{m.key}</span><input className="input" autoComplete="off" type="password"
                  placeholder={baseline.apiBaseUrl && baseline.apiBaseUrl === draft.apiBaseUrl ? m.savedKey : "sk-…"}
                  value={apiKey} onChange={(e) => {clearCatalog(); setApiKey(e.target.value);}} /></label>
              </>}
              <div className="review-model-picker review-full">
                <label htmlFor="review-model">{m.chooseModel}</label>
                <div className="review-model-entry"><input id="review-model" className="input mono" value={draft.defaultModel}
                  placeholder={customApi ? "gpt-6.2-sol" : health?.defaultModel ?? m.defaults}
                  onFocus={() => { if (catalog) setCatalogOpen(true); }}
                  onClick={() => { if (catalog) setCatalogOpen(true); }}
                  onChange={(e) => setField("defaultModel", e.target.value)} />
                  <button className="btn" type="button" disabled={fetching || !validConnection || (!customApi && !settings.plugin.installed)}
                    onClick={() => void discover()}><RefreshCw size={14}/>{fetching ? m.discovering : catalog ? m.refreshModels : m.discover}</button></div>
                {catalogError && <Diagnostic diagnostic={catalogError} messages={m}/>}
                {catalog && catalogOpen && <div className="review-catalog">
                  <input className="input" aria-label={m.searchModels} placeholder={m.searchModels} value={query} onChange={(e) => setQuery(e.target.value)} />
                  <div className="review-model-list">
                    {catalog.filter(id => id.toLowerCase().includes(query.trim().toLowerCase())).map(id => <button type="button" key={id}
                      aria-pressed={draft.defaultModel === id} onClick={() => { setField("defaultModel", id); setCatalogOpen(false); setQuery(""); }}><span>{id}</span>{draft.defaultModel === id && <Check size={14}/>}</button>)}
                    {!catalog.some(id => id.toLowerCase().includes(query.trim().toLowerCase())) && <small>{m.noModels}</small>}
                  </div></div>}
              </div>
              <div className="review-efforts review-full">
                {effortField("defaultPlanEffort")}
                {effortField("defaultDiffEffort")}
                {effortField("defaultExecutionEffort")}
              </div>
              <details className="review-full review-fold"><summary><SlidersHorizontal size={16}/>{m.advanced}<ChevronRight size={16}/></summary>
              <div className="review-form review-fold-body">
              <label className="review-full">
                <span>{m.fields.executionSandbox}</span>
                <select className="select" value={draft.executionSandbox} onChange={(event) => setField("executionSandbox", event.target.value)}>
                  <option value="workspace-write">{m.sandboxWorkspace}</option>
                  <option value="danger-full-access">{m.sandboxFullAccess}</option>
                </select>
                <small className={draft.executionSandbox === "danger-full-access" ? "review-warning" : "page-desc"}>
                  {draft.executionSandbox === "danger-full-access" ? m.sandboxDangerHint : m.sandboxSafeHint}
                </small>
              </label>
              <label className="review-full">
                <span>{m.fields.executionNetworkAccess}</span>
                <select
                  className="select"
                  value={draft.executionNetworkAccess}
                  disabled={draft.executionSandbox === "danger-full-access"}
                  onChange={(event) => setField("executionNetworkAccess", event.target.value)}
                >
                  <option value="false">{m.sandboxNetworkDisabled}</option>
                  <option value="true">{m.sandboxNetworkEnabled}</option>
                </select>
                <small className="page-desc">
                  {draft.executionSandbox === "danger-full-access"
                    ? m.sandboxNetworkFullAccessHint
                    : draft.executionNetworkAccess === "true"
                      ? m.sandboxNetworkEnabledHint
                      : m.sandboxNetworkOfflineHint}
                </small>
              </label>
              <label className="review-full">
                <span>{m.fields.reuseThread}</span>
                <select
                  className="select"
                  value={draft.reuseThread}
                  onChange={(event) => setField("reuseThread", event.target.value)}
                >
                  <option value="true">{m.reuseThreadEnabled}</option>
                  <option value="false">{m.reuseThreadDisabled}</option>
                </select>
                <small className="page-desc">
                  {draft.reuseThread === "true" ? m.reuseThreadEnabledHint : m.reuseThreadDisabledHint}
                </small>
              </label>
              <label className="review-full">
                <span>{m.fields.ephemeralThreads}</span>
                <select
                  className="select"
                  value={draft.ephemeralThreads}
                  onChange={(event) => setField("ephemeralThreads", event.target.value)}
                >
                  <option value="false">{m.ephemeralDisabled}</option>
                  <option value="true">{m.ephemeralEnabled}</option>
                </select>
                <small className="page-desc">
                  {draft.ephemeralThreads === "true" ? m.ephemeralEnabledHint : m.ephemeralDisabledHint}
                </small>
                {draft.reuseThread === "true" && draft.ephemeralThreads === "true" && (
                  <small className="review-warning">{m.ephemeralReuseConflictHint}</small>
                )}
              </label>
              <label>
                <span>{m.fields.defaultDiffMode}</span>
                <select className="select" value={draft.defaultDiffMode} onChange={(event) => setField("defaultDiffMode", event.target.value)}>
                  <option value="">{m.defaults}</option>
                  {MODES.map((mode) => <option key={mode} value={mode}>{m.mode[mode]}</option>)}
                </select>
              </label>
              {(["waitSeconds", "maxHistoryEntries"] as const).map((field) => (
                <label key={field}>
                  <span>{m.fields[field]}</span>
                  <input className="input" type="number" step="any"
                    min={field === "waitSeconds" ? 0 : 20}
                    max={field === "waitSeconds" ? 300 : 5000}
                    value={draft[field]} placeholder={field === "waitSeconds" ? "45" : "500"}
                    onChange={(event) => setField(field, event.target.value)} />
                </label>
              ))}
              {(["enableHistoryLog", "allowProjectPolicyOverrides"] as const).map((field) => (
                <label key={field}>
                  <span>{m.fields[field]}</span>
                  <select className="select" value={draft[field]} onChange={(event) => setField(field, event.target.value)}>
                    <option value="">{m.defaults}</option><option value="true">{m.enabled}</option>
                    <option value="false">{m.disabled}</option>
                  </select>
                </label>
              ))}
              {(["ignorePaths", "customInstructions"] as const).map((field) => (
                <label className="review-full" key={field}>
                  <span>{m.fields[field]}</span>
                  <textarea className="textarea" rows={3} value={draft[field]}
                    onChange={(event) => setField(field, event.target.value)} />
                </label>
              ))}
                <p className="page-desc mono review-path review-full">{settings.configPath}</p>
              </div></details>
              <div className="review-actions review-full">
                {dirty && <span>{m.pending}</span>}
                <button className="btn btn-primary" type="submit" disabled={!dirty || !validConnection}>
                  <Save size={14} />{clearInvalidApi ? m.clearInvalidApi : m.save}
                </button>
              </div>
            </fieldset>
          </form>
        )}
      </section>

      <section className="card review-card">
        <div className="review-heading">
          <h2>{m.history}</h2>
          <button className="btn" onClick={() => setRefresh((value) => value + 1)} disabled={historyBusy}>
            <RefreshCw size={14} />{m.refresh}
          </button>
        </div>
        <div className="toolbar review-filters">
          <select className="select" aria-label={m.columns.project} value={project} onChange={(event) => setProject(event.target.value)}>
            <option value="">{m.allProjects}</option>
            {projectOptions.map((item) => <option key={item.key} value={item.key}>{item.path}</option>)}
          </select>
          <select className="select" aria-label={m.columns.result} value={category}
            onChange={(event) => setCategory(event.target.value as CodexCategory | "")}>
            <option value="">{m.allResults}</option>
            {CATEGORIES.map((value) => <option key={value} value={value}>{m.category[value]}</option>)}
          </select>
        </div>
        {historyBusy && <p className="page-desc" role="status">{m.loading}</p>}
        {historyError && <Diagnostic diagnostic={historyError} messages={m} />}
        {history && (
          <>
            <div className="toolbar">
              {CATEGORIES.map((value) => (
                <span key={value} className={"pill " + BADGE[value]}>{m.category[value]} {history.counts[value] ?? 0}</span>
              ))}
            </div>
            <p className="page-desc">{m.historyCount(history.entries.length, history.matches, history.total)}</p>
            {history.invalidLines > 0 && <p className="page-desc">{m.invalidLines(history.invalidLines)}</p>}
            {history.truncated && <p className="page-desc">{m.truncated}</p>}
            {history.projectsTruncated && <p className="page-desc">{m.projectsTruncated}</p>}
            {history.entries.length ? (
              <div className="review-table">
                <table className="data-table">
                  <thead><tr>
                    <th scope="col">{m.columns.time}</th><th scope="col">{m.columns.result}</th>
                    <th scope="col">{m.columns.project}</th><th scope="col">{m.columns.review}</th>
                    <th scope="col">{m.columns.duration}</th>
                  </tr></thead>
                  <tbody>
                    {history.entries.map((entry, index) => {
                      const time = new Date(entry.timestamp);
                      const kind = m.kind[entry.kind as keyof ReviewMessages["kind"]];
                      return (
                        <tr key={entry.jobId + "/" + index}>
                          <td>{Number.isNaN(time.getTime()) ? entry.timestamp : dateFormat.format(time)}</td>
                          <td><span className={"pill " + BADGE[entry.category]}>{m.category[entry.category]}</span></td>
                          <td className="review-wrap mono">{entry.cwd}</td>
                          <td className="review-wrap">
                            <div>{typeof kind === "string" ? kind : entry.kind ?? "—"}{entry.model && " · " + entry.model}</div>
                            {entry.usage && entry.usage.totalTokens > 0 && (
                              <div className="mono" style={{ fontSize: 11.5, color: "var(--muted)", marginTop: 2 }}>
                                {m.usageLine(
                                  formatUsageTokens(entry.usage.totalTokens),
                                  entry.usage.cacheHitRate.toFixed(1),
                                  entry.usage.calls
                                )}
                              </div>
                            )}
                            {entry.summary && <p>{entry.summary}</p>}
                            {entry.error && entry.error !== entry.summary && (
                              <details><summary>{m.details}</summary><pre>{entry.error}</pre></details>
                            )}
                          </td>
                          <td>{entry.durationMs == null ? "—" : (entry.durationMs / 1000).toFixed(1) + " s"}</td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            ) : <p className="page-desc">{m.noHistory}</p>}
          </>
        )}
      </section>
      <details className="card review-card review-fold"><summary><Activity size={16} />{m.environment}<ChevronRight size={16} /></summary><div className="review-fold-body">
        <div className="review-heading">
          
          <button className="btn" onClick={() => void checkHealth()} disabled={checking || !settings?.plugin.installed}>
            <Activity size={15} />{checking ? m.checking : m.check}
          </button>
        </div>
        {settings && (
          <div className="review-environment">
            <span className={"pill " + (settings.plugin.installed ? "pill-green" : "pill-gray")}>
              {settings.plugin.installed ? m.installed : m.missing}
              {settings.plugin.version && " · " + settings.plugin.version}
            </span>
            <code className="mono">{settings.plugin.path}</code>
          </div>
        )}
        {settings?.plugin.diagnostic && <Diagnostic diagnostic={settings.plugin.diagnostic} messages={m} />}
        <p className="page-desc">{m.checkHint}</p>
        {healthError && <Diagnostic diagnostic={healthError} messages={m} />}
        {health ? (
          <>
            <dl className="review-facts">
              <div><dt>{m.environment}</dt><dd>{health.ready ? m.ready : m.notReady}</dd></div>
              <div><dt>{m.handshake}</dt><dd>{health.handshakeMs == null ? "—" : health.handshakeMs + " ms"}</dd></div>
              <div><dt>{m.model}</dt><dd>{health.defaultModel ?? "—"}</dd></div>
              <div><dt>{m.foundHistory}</dt><dd>{health.storage.historyCount}</dd></div>
              {health.binary && (
                <div className="review-full">
                  <dt>{m.binary}</dt>
                  <dd className="mono">{health.binary.path}</dd>
                  <dd>{m.version} {health.binary.version ?? "—"} · {m.source} {health.binary.source}</dd>
                </div>
              )}
            </dl>
            {health.notes.length > 0 && (
              <details className="review-details"><summary>{m.details}</summary><pre>{health.notes.join("\n")}</pre></details>
            )}
          </>
        ) : settings?.plugin.installed && !healthError && !checking && <p className="page-desc">{m.unchecked}</p>}
      </div></details>
    </div>
  );
}

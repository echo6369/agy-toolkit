use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use uuid::Uuid;

#[cfg(windows)]
mod health;
pub(crate) mod provider;
#[cfg(test)]
mod tests;

const EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max", "ultra"];
const DIFF_MODES: &[&str] = &["structured", "adversarial", "native"];
const EXECUTION_SANDBOXES: &[&str] = &["workspace-write", "danger-full-access"];
const CONFIG_LIMIT: u64 = 4 * 1024 * 1024;
const HISTORY_SCAN_LIMIT: u64 = 32 * 1024 * 1024;
const HISTORY_LINE_LIMIT: usize = 128 * 1024;
const HISTORY_ENTRY_LIMIT: usize = 100;
const HISTORY_PROJECT_LIMIT: usize = 200;

type JsonObject = Map<String, Value>;
type ReviewResult<T> = Result<T, ReviewDiagnostic>;

#[derive(Debug, Serialize)]
pub(crate) struct ReviewDiagnostic {
    code: &'static str,
    detail: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HealthReport {
    ready: bool,
    binary: Option<HealthBinary>,
    handshake_ms: Option<u64>,
    default_model: Option<String>,
    models: Vec<HealthModel>,
    storage: HealthStorage,
    notes: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
struct HealthBinary {
    path: String,
    source: String,
    version: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
struct HealthModel {
    id: String,
    efforts: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthStorage {
    history_count: u64,
}

impl ReviewDiagnostic {
    fn new(code: &'static str) -> Self {
        Self { code, detail: None }
    }

    fn detail(code: &'static str, detail: impl ToString) -> Self {
        Self {
            code,
            detail: Some(detail.to_string()),
        }
    }
}

fn home_dir() -> ReviewResult<PathBuf> {
    #[cfg(windows)]
    if let Some(home) = std::env::var_os("USERPROFILE").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(home));
    }
    directories::BaseDirs::new()
        .map(|dirs| dirs.home_dir().to_path_buf())
        .ok_or_else(|| ReviewDiagnostic::new("homeUnavailable"))
}

fn state_dir() -> ReviewResult<PathBuf> {
    if let Ok(value) = std::env::var("AGY_CODEX_STATE_DIR") {
        if !value.trim().is_empty() {
            return std::path::absolute(value.trim())
                .map_err(|err| ReviewDiagnostic::detail("statePath", err));
        }
    }
    Ok(home_dir()?.join(".agy-codex-bridge"))
}

fn plugin_dir() -> ReviewResult<PathBuf> {
    Ok(home_dir()?.join(".gemini/config/plugins/agy-codex-bridge"))
}

fn codex_review_available(
    plugin: impl FnOnce() -> ReviewResult<PathBuf>,
    state: impl FnOnce() -> ReviewResult<PathBuf>,
) -> bool {
    plugin().is_ok_and(|dir| dir.join("dist/mcp-server.js").is_file())
        || state().is_ok_and(|dir| dir.join("config.json").is_file())
}

#[tauri::command]
pub(crate) fn detect_codex_review_available() -> bool {
    codex_review_available(plugin_dir, state_dir)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PluginInfo {
    path: PathBuf,
    installed: bool,
    version: Option<String>,
    diagnostic: Option<ReviewDiagnostic>,
}

fn plugin_info(path: PathBuf) -> PluginInfo {
    let installed = path.join("dist/mcp-server.js").is_file();
    let manifest = path.join("plugin.json");
    let version = fs::read(manifest)
        .map_err(|err| ReviewDiagnostic::detail("pluginManifest", err))
        .and_then(|bytes| {
            serde_json::from_slice::<Value>(&bytes)
                .ok()
                .and_then(|value| value.get("version")?.as_str().map(str::to_owned))
                .ok_or_else(|| ReviewDiagnostic::new("pluginManifest"))
        });
    let (version, diagnostic) = match version {
        Ok(version) => (Some(version), None),
        Err(err) if installed => (None, Some(err)),
        Err(_) => (None, None),
    };
    PluginInfo {
        path,
        installed,
        version,
        diagnostic,
    }
}

enum ConfigFile {
    Missing,
    Valid {
        revision: String,
        object: JsonObject,
    },
    Invalid {
        revision: String,
        bytes: Vec<u8>,
        diagnostic: ReviewDiagnostic,
    },
}

impl ConfigFile {
    fn revision(&self) -> &str {
        match self {
            Self::Missing => "missing",
            Self::Valid { revision, .. } | Self::Invalid { revision, .. } => revision,
        }
    }
}

fn revision(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn read_config(path: &Path) -> ReviewResult<ConfigFile> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(ConfigFile::Missing),
        Err(err) => return Err(ReviewDiagnostic::detail("configRead", err)),
    };
    let mut bytes = Vec::new();
    file.take(CONFIG_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| ReviewDiagnostic::detail("configRead", err))?;
    if bytes.len() as u64 > CONFIG_LIMIT {
        return Err(ReviewDiagnostic::new("configTooLarge"));
    }
    let revision = revision(&bytes);
    let diagnostic = match serde_json::from_slice::<Value>(&bytes) {
        Ok(Value::Object(object)) => return Ok(ConfigFile::Valid { revision, object }),
        Ok(_) => ReviewDiagnostic::new("configRoot"),
        Err(err) => ReviewDiagnostic::detail("configJson", err),
    };
    Ok(ConfigFile::Invalid {
        revision,
        bytes,
        diagnostic,
    })
}

fn trimmed(value: &Value) -> Option<Value> {
    let value = value.as_str()?.trim();
    Some(if value.is_empty() {
        Value::Null
    } else {
        Value::from(value)
    })
}

fn normalize_setting(key: &str, value: &Value) -> Option<Value> {
    if value.is_null()
        && matches!(
            key,
            "defaultModel"
                | "customInstructions"
                | "apiBaseUrl"
                | "defaultExecutionEffort"
                | "defaultPlanEffort"
                | "defaultDiffEffort"
                | "defaultDiffMode"
                | "executionSandbox"
                | "executionNetworkAccess"
                | "reuseThread"
                | "ephemeralThreads"
                | "waitSeconds"
                | "maxHistoryEntries"
                | "enableHistoryLog"
                | "allowProjectPolicyOverrides"
                | "ignorePaths"
        )
    {
        return Some(Value::Null);
    }
    match key {
        "defaultModel" | "customInstructions" => trimmed(value),
        "apiBaseUrl" => provider::normalize_url(value.as_str()?).ok().map(Value::from),
        "defaultExecutionEffort" | "defaultPlanEffort" | "defaultDiffEffort" => value
            .as_str()
            .filter(|value| EFFORTS.contains(value))
            .map(Value::from),
        "defaultDiffMode" => value
            .as_str()
            .filter(|value| DIFF_MODES.contains(value))
            .map(Value::from),
        "executionSandbox" => value
            .as_str()
            .filter(|value| EXECUTION_SANDBOXES.contains(value))
            .map(Value::from),
        "waitSeconds" => value
            .as_f64()
            .filter(|value| value.is_finite() && (0.0..=300.0).contains(value))
            .map(|_| value.clone()),
        "maxHistoryEntries" => value
            .as_f64()
            .filter(|value| value.is_finite() && (20.0..=5000.0).contains(value))
            .map(|_| value.clone()),
        "executionNetworkAccess"
        | "reuseThread"
        | "ephemeralThreads"
        | "enableHistoryLog"
        | "allowProjectPolicyOverrides" => value.as_bool().map(Value::from),
        "ignorePaths" => {
            let items = value
                .as_array()?
                .iter()
                .map(trimmed)
                .collect::<Option<Vec<_>>>()?;
            Some(Value::Array(
                items.into_iter().filter(|item| !item.is_null()).collect(),
            ))
        }
        _ => None,
    }
}

const SETTINGS_KEYS: &[&str] = &[
    "executionSandbox",
    "executionNetworkAccess",
    "reuseThread",
    "ephemeralThreads",
    "defaultModel",
    "apiBaseUrl",
    "defaultExecutionEffort",
    "defaultPlanEffort",
    "defaultDiffEffort",
    "defaultDiffMode",
    "waitSeconds",
    "maxHistoryEntries",
    "enableHistoryLog",
    "allowProjectPolicyOverrides",
    "customInstructions",
    "ignorePaths",
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConfigSnapshot {
    revision: Option<String>,
    editable: bool,
    can_reset: bool,
    values: JsonObject,
    diagnostics: Vec<ReviewDiagnostic>,
}

fn snapshot(file: ReviewResult<ConfigFile>) -> ConfigSnapshot {
    let mut result = ConfigSnapshot {
        revision: None,
        editable: false,
        can_reset: false,
        values: JsonObject::new(),
        diagnostics: Vec::new(),
    };
    match file {
        Ok(file) => {
            result.revision = Some(file.revision().to_owned());
            match file {
                ConfigFile::Missing => result.editable = true,
                ConfigFile::Valid { object, .. } => {
                    result.editable = true;
                    for &key in SETTINGS_KEYS {
                        if let Some(value) = object.get(key) {
                            match normalize_setting(key, value) {
                                Some(value) if !value.is_null() => {
                                    result.values.insert(key.to_owned(), value);
                                }
                                Some(_) => {}
                                None => result
                                    .diagnostics
                                    .push(ReviewDiagnostic::detail("invalidSetting", key)),
                            }
                        }
                    }
                }
                ConfigFile::Invalid { diagnostic, .. } => {
                    result.can_reset = true;
                    result.diagnostics.push(diagnostic);
                }
            }
        }
        Err(err) => result.diagnostics.push(err),
    }
    result
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReviewSettings {
    config_path: PathBuf,
    config: ConfigSnapshot,
    plugin: PluginInfo,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub(crate) enum ConfigChange {
    Save {
        revision: String,
        changes: JsonObject,
    },
    Reset {
        revision: String,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConfigWrite {
    config: ConfigSnapshot,
    backup_path: Option<PathBuf>,
}

fn lock_config(dir: &Path) -> ReviewResult<File> {
    fs::create_dir_all(dir).map_err(|err| ReviewDiagnostic::detail("configWrite", err))?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("config.json.lock"))
        .map_err(|err| ReviewDiagnostic::detail("configLock", err))?;
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(ReviewDiagnostic::new("configBusy"))
            }
            Err(err) => return Err(ReviewDiagnostic::detail("configLock", err)),
        }
    }
}

fn new_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().create_new(true).write(true).open(path)?;
    if let Err(err) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(err);
    }
    Ok(())
}

fn replace_config(path: &Path, expected: &str, object: &JsonObject) -> ReviewResult<()> {
    let mut bytes = serde_json::to_vec_pretty(object)
        .map_err(|err| ReviewDiagnostic::detail("configWrite", err))?;
    bytes.push(b'\n');
    if bytes.len() as u64 > CONFIG_LIMIT {
        return Err(ReviewDiagnostic::new("configTooLarge"));
    }
    let temp = path.with_file_name(format!("config.json.{}.tmp", Uuid::new_v4()));
    new_file(&temp, &bytes).map_err(|err| ReviewDiagnostic::detail("configWrite", err))?;
    let result = (|| {
        if read_config(path)?.revision() != expected {
            return Err(ReviewDiagnostic::new("configConflict"));
        }
        fs::rename(&temp, path).map_err(|err| ReviewDiagnostic::detail("configWrite", err))
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn write_config(dir: &Path, change: ConfigChange) -> ReviewResult<ConfigWrite> {
    let path = dir.join("config.json");
    let _lock = lock_config(dir)?;
    let file = read_config(&path)?;
    let expected = match &change {
        ConfigChange::Save { revision, .. } | ConfigChange::Reset { revision } => revision,
    };
    if file.revision() != expected {
        return Err(ReviewDiagnostic::new("configConflict"));
    }
    let expected = expected.clone();
    let mut backup_path = None;
    let object = match change {
        ConfigChange::Save { mut changes, .. } => {
            let mut object = match file {
                ConfigFile::Missing => JsonObject::new(),
                ConfigFile::Valid { object, .. } => object,
                ConfigFile::Invalid { diagnostic, .. } => return Err(diagnostic),
            };
            object.remove("workflowMode");
            provider::apply_connection(&mut object, &mut changes)?;
            for (key, value) in changes {
                let normalized = normalize_setting(&key, &value)
                    .ok_or_else(|| ReviewDiagnostic::detail("invalidSetting", &key))?;
                if normalized.is_null() {
                    object.remove(&key);
                } else {
                    object.insert(key, normalized);
                }
            }
            object
        }
        ConfigChange::Reset { .. } => {
            let ConfigFile::Invalid { bytes, .. } = file else {
                return Err(ReviewDiagnostic::new("configResetUnavailable"));
            };
            let path = path.with_file_name(format!(
                "config.json.bak.{}.{}",
                chrono::Utc::now().format("%Y%m%dT%H%M%S%.3fZ"),
                Uuid::new_v4()
            ));
            new_file(&path, &bytes).map_err(|err| ReviewDiagnostic::detail("configBackup", err))?;
            backup_path = Some(path);
            JsonObject::new()
        }
    };
    replace_config(&path, &expected, &object)?;
    Ok(ConfigWrite {
        config: snapshot(read_config(&path)),
        backup_path,
    })
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum Category {
    Approve,
    Warn,
    Block,
    Failed,
    Cancelled,
    Executed,
    Other,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryUsage {
    #[serde(default)]
    calls: u64,
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    uncached_input_tokens: u64,
    #[serde(default)]
    cached_input_tokens: u64,
    #[serde(default)]
    cache_write_input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    reasoning_output_tokens: u64,
    #[serde(default)]
    total_tokens: u64,
    #[serde(default)]
    cache_hit_rate: f64,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryEntry {
    timestamp: String,
    job_id: String,
    cwd: String,
    status: String,
    kind: Option<String>,
    mode: Option<String>,
    thread_id: Option<String>,
    model: Option<String>,
    verdict: Option<String>,
    findings_count: Option<u32>,
    duration_ms: Option<u64>,
    summary: Option<String>,
    error: Option<String>,
    #[serde(default)]
    usage: Option<HistoryUsage>,
}

impl HistoryEntry {
    fn category(&self) -> Category {
        match (self.status.as_str(), self.verdict.as_deref()) {
            ("failed", _) => Category::Failed,
            ("cancelled", _) => Category::Cancelled,
            ("completed", _) if self.kind.as_deref() == Some("execution") => Category::Executed,
            (_, Some("APPROVE")) => Category::Approve,
            (_, Some("WARN")) => Category::Warn,
            (_, Some("BLOCK")) => Category::Block,
            _ => Category::Other,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryRow {
    category: Category,
    #[serde(flatten)]
    entry: HistoryEntry,
}

#[derive(Serialize)]
struct HistoryProject {
    key: String,
    path: String,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HistorySnapshot {
    entries: VecDeque<HistoryRow>,
    projects: Vec<HistoryProject>,
    counts: BTreeMap<Category, usize>,
    total: usize,
    matches: usize,
    invalid_lines: usize,
    truncated: bool,
    projects_truncated: bool,
}

fn project_key(cwd: &str) -> String {
    #[cfg(windows)]
    {
        let value = cwd.replace('/', "\\");
        let value = if value
            .get(..8)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("\\\\?\\unc\\"))
        {
            let unc = &value[8..];
            format!("\\\\{unc}")
        } else {
            value.strip_prefix("\\\\?\\").unwrap_or(&value).to_owned()
        };
        let path = std::path::absolute(&value).unwrap_or_else(|_| PathBuf::from(value));
        path.to_string_lossy().trim_end_matches('\\').to_lowercase()
    }
    #[cfg(not(windows))]
    std::path::absolute(cwd)
        .unwrap_or_else(|_| PathBuf::from(cwd))
        .to_string_lossy()
        .into_owned()
}

fn scan_history(
    path: &Path,
    project: Option<&str>,
    category: Option<Category>,
) -> ReviewResult<HistorySnapshot> {
    let io_error = |err| ReviewDiagnostic::detail("historyRead", err);
    let mut result = HistorySnapshot::default();
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(result),
        Err(err) => return Err(io_error(err)),
    };
    let length = file.metadata().map_err(io_error)?.len();
    let offset = length.saturating_sub(HISTORY_SCAN_LIMIT);
    result.truncated = offset > 0;
    let mut skip_partial = false;
    if offset > 0 {
        file.seek(SeekFrom::Start(offset - 1)).map_err(io_error)?;
        let mut previous = [0];
        file.read_exact(&mut previous).map_err(io_error)?;
        skip_partial = previous[0] != b'\n';
    }
    let mut reader = BufReader::new(file.take(length - offset));
    let mut line = Vec::new();
    let mut oversized = false;
    let mut projects = BTreeMap::new();
    loop {
        let available = reader.fill_buf().map_err(io_error)?;
        if available.is_empty() {
            break;
        }
        let newline = available.iter().position(|&byte| byte == b'\n');
        let len = newline.unwrap_or(available.len());
        if !skip_partial && !oversized {
            if line.len() + len <= HISTORY_LINE_LIMIT {
                line.extend_from_slice(&available[..len]);
            } else {
                oversized = true;
            }
        }
        reader.consume(len + usize::from(newline.is_some()));
        if newline.is_none() {
            continue;
        }
        if !skip_partial {
            if oversized {
                result.invalid_lines += 1;
            } else if !line.iter().all(u8::is_ascii_whitespace) {
                match serde_json::from_slice::<HistoryEntry>(&line) {
                    Ok(entry) => {
                        let key = project_key(&entry.cwd);
                        if projects.contains_key(&key) || projects.len() < HISTORY_PROJECT_LIMIT {
                            projects.insert(key.clone(), entry.cwd.clone());
                        } else {
                            result.projects_truncated = true;
                        }
                        if project.is_none_or(|project| project == key) {
                            let kind = entry.category();
                            result.total += 1;
                            *result.counts.entry(kind).or_default() += 1;
                            if category.is_none_or(|category| category == kind) {
                                result.matches += 1;
                                if result.entries.len() == HISTORY_ENTRY_LIMIT {
                                    result.entries.pop_back();
                                }
                                result.entries.push_front(HistoryRow {
                                    category: kind,
                                    entry,
                                });
                            }
                        }
                    }
                    Err(_) => result.invalid_lines += 1,
                }
            }
        }
        line.clear();
        skip_partial = false;
        oversized = false;
    }
    result.projects = projects
        .into_iter()
        .map(|(key, path)| HistoryProject { key, path })
        .collect();
    Ok(result)
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> ReviewResult<T> + Send + 'static,
) -> ReviewResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| ReviewDiagnostic::detail("workerFailed", err))?
}

#[tauri::command]
pub(crate) async fn get_codex_review_settings() -> ReviewResult<ReviewSettings> {
    blocking(|| {
        let config_path = state_dir()?.join("config.json");
        let config = snapshot(read_config(&config_path));
        Ok(ReviewSettings {
            config_path,
            config,
            plugin: plugin_info(plugin_dir()?),
        })
    })
    .await
}

#[tauri::command]
pub(crate) async fn write_codex_review_settings(change: ConfigChange) -> ReviewResult<ConfigWrite> {
    blocking(move || write_config(&state_dir()?, change)).await
}

#[tauri::command]
pub(crate) async fn get_codex_review_history(
    project: Option<String>,
    category: Option<Category>,
) -> ReviewResult<HistorySnapshot> {
    blocking(move || {
        scan_history(
            &state_dir()?.join("history.jsonl"),
            project.as_deref(),
            category,
        )
    })
    .await
}

#[tauri::command]
pub(crate) async fn run_codex_review_health() -> ReviewResult<HealthReport> {
    #[cfg(windows)]
    return blocking(|| health::run(&plugin_dir()?.join("dist/mcp-server.js"))).await;
    #[cfg(not(windows))]
    Err(ReviewDiagnostic::new("healthPlatform"))
}

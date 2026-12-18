use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 单个本地保存的 Antigravity 账号档案（凭据通过 Windows DPAPI 单独加密落盘）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub email: Option<String>,
    pub note: String,
    pub color: String,
    /// 可选：本地手动设置的“预计重试时间”（ISO-8601 字符串，仅用于本地提醒，绝不联网探测）
    pub retry_after: Option<String>,
    /// 最近一次切入/保存凭据的时间
    pub last_used_at: Option<String>,
    /// 凭据快照是否已就绪
    pub has_vault: bool,
    /// 是否当前激活账号
    pub is_active: bool,
}

/// 切号时间线日志（为 V2 分账号用量统计提前积累本地记录）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchLogEntry {
    pub timestamp: String,
    pub account_id: String,
    pub account_name: String,
}

fn default_codex_color() -> String {
    "#38bdf8".to_string()
}

/// Codex 官方额度单个时间窗口（如 5h 主窗口 / 7d 周窗口）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexQuotaWindow {
    /// 已用百分比 (0.0 - 100.0)
    pub used_percent: f64,
    /// 窗口时长（秒），如 18000 = 5h，604800 = 7d
    #[serde(default)]
    pub limit_window_seconds: Option<i64>,
    /// 距离重置还剩秒数（抓取时刻）
    #[serde(default)]
    pub reset_after_seconds: Option<i64>,
    /// 重置时间 Unix 秒时间戳
    #[serde(default)]
    pub reset_at: Option<i64>,
}

/// Codex 官方账号最近一次手动查询到的额度快照（按需查询缓存，不后台轮询）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexAccountQuota {
    #[serde(default)]
    pub plan_type: Option<String>,
    #[serde(default)]
    pub allowed: bool,
    #[serde(default)]
    pub limit_reached: bool,
    #[serde(default)]
    pub primary: Option<CodexQuotaWindow>,
    #[serde(default)]
    pub secondary: Option<CodexQuotaWindow>,
    #[serde(default)]
    pub has_credits: bool,
    #[serde(default)]
    pub unlimited_credits: bool,
    #[serde(default)]
    pub credits_balance: Option<String>,
    pub fetched_at: String,
    #[serde(default)]
    pub error: Option<String>,
}

/// 单个本地保存的 Codex 账号 / Provider 档案（凭据通过 Windows DPAPI 单独加密落盘）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexAccountProfile {
    pub id: String,
    pub name: String,
    /// "oauth"（ChatGPT 官方 OAuth 快照）| "api"（自定义 API 中转站）
    pub kind: String,
    #[serde(default)]
    pub email: Option<String>,
    /// ChatGPT 套餐标识（纯本地解析 id_token，如 plus / pro / team / free）
    #[serde(default)]
    pub plan_type: Option<String>,
    /// OAuth 账号 ID（切走前用于匹配当前 ~/.codex/auth.json 并自动回写最新 token）
    #[serde(default)]
    pub chatgpt_account_id: Option<String>,
    /// API 中转站 Base URL（kind == "api" 时使用）
    #[serde(default)]
    pub base_url: Option<String>,
    /// 可选默认模型（留空时沿用当前 config.toml）
    #[serde(default)]
    pub model: Option<String>,
    /// 可选推理强度（low / medium / high / xhigh 等）
    #[serde(default)]
    pub reasoning_effort: Option<String>,
    /// 是否在 [model_providers.custom] 中写入 requires_openai_auth = true
    #[serde(default = "default_true")]
    pub requires_openai_auth: bool,
    /// 可选：部分自建中转站需要 disable_response_storage = true
    #[serde(default)]
    pub disable_response_storage: Option<bool>,
    #[serde(default)]
    pub note: String,
    #[serde(default = "default_codex_color")]
    pub color: String,
    #[serde(default)]
    pub last_used_at: Option<String>,
    #[serde(default)]
    pub has_vault: bool,
    #[serde(default)]
    pub is_active: bool,
    /// 外部导入来源 ID（用于从 cc-switch 幂等导入去重）
    #[serde(default)]
    pub import_source_id: Option<String>,
    /// 最近一次手动查询到的官方额度快照（仅官方 OAuth 账号）
    #[serde(default)]
    pub last_quota: Option<CodexAccountQuota>,
}

/// Codex 本机实时状态（纯本地只读解析 ~/.codex/auth.json 与 config.toml）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLiveStatus {
    /// "chatgpt" | "apikey" | "none"
    pub auth_mode: String,
    pub email: Option<String>,
    pub plan_type: Option<String>,
    pub chatgpt_account_id: Option<String>,
    pub model_provider: Option<String>,
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
    pub codex_running: bool,
    pub codex_cli_available: bool,
    pub cc_switch_detected: bool,
    pub unify_history_on_switch: bool,
    pub auto_restart_on_switch: bool,
    pub matched_account_id: Option<String>,
}

/// Codex 切号操作结果
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSwitchResult {
    pub account: CodexAccountProfile,
    pub written_back_previous: Option<String>,
    pub unified_threads: usize,
    pub unified_sessions: usize,
    pub backup_created: Option<String>,
    pub codex_running: bool,
    pub restarted_codex: bool,
    pub restart_message: Option<String>,
}

/// 手动统一 Codex 历史会话可见性结果
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexHistoryUnifyResult {
    pub unified_threads: usize,
    pub unified_sessions: usize,
    pub backup_created: Option<String>,
}

/// 从本机 ~/.cc-switch 一次性导入 Codex 配置的结果
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CcSwitchImportResult {
    pub imported_oauth: usize,
    #[serde(default)]
    pub updated_oauth: usize,
    pub imported_api: usize,
    pub skipped_duplicates: usize,
    pub warnings: Vec<String>,
}

/// 模型单价配置（美元 / 1M tokens）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelPrice {
    pub input_per_million: f64,
    pub output_per_million: f64,
    pub cache_read_per_million: f64,
    #[serde(default)]
    pub cache_write_per_million: f64,
}

fn default_usage_source() -> String {
    "agy".to_string()
}

/// 单次模型请求记录（从本地 AGY conversations/*.db、Codex sessions/*.jsonl 与 Bridge usage.jsonl 只读解析）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageCallRecord {
    pub id: String,
    pub conversation_id: String,
    /// 数据来源分类："agy" | "codex_session" | "codex_bridge"
    #[serde(default = "default_usage_source")]
    pub source: String,
    pub workspace: String,
    pub timestamp: i64,
    pub time_text: String,
    #[serde(default)]
    pub time_uncertain: bool,
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub cost_usd: f64,
    pub tps: Option<f64>,
    pub ttft_sec: Option<f64>,
}

/// 按小时聚合数据
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HourlyBucket {
    pub hour: u32,
    pub label: String,
    pub total_tokens: u64,
    pub calls: u64,
}

/// 用量统计看板响应
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageDashboard {
    pub range_label: String,
    pub total_cost_usd: f64,
    pub total_calls: u64,
    pub total_tokens: u64,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_cache_read_tokens: u64,
    pub total_cache_write_tokens: u64,
    pub cache_hit_rate: f64,
    pub model_count: usize,
    pub models: Vec<String>,
    pub hourly: Vec<HourlyBucket>,
    pub records: Vec<UsageCallRecord>,
    pub last_updated: String,
    pub scanned_db_count: usize,
    #[serde(default)]
    pub scanned_codex_session_count: usize,
    #[serde(default)]
    pub scanned_bridge_usage_count: usize,
}

/// 用户自定义的右键「打开方式」外部程序
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomOpenApp {
    pub id: String,
    pub name: String,
    pub exe_path: String,
    #[serde(default)]
    pub args_template: String,
}

/// 探测到的可用外部程序（含内置与自定义）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedOpenApp {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub kind: String,
    pub exe_path: String,
    pub is_custom: bool,
}

/// 免 TUN 本地代理诊断结果
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyDiagnostic {
    pub system_proxy_enabled: bool,
    pub system_proxy_raw: Option<String>,
    pub resolved_proxy_url: Option<String>,
    pub host_port: Option<String>,
    pub reachable: bool,
    pub latency_ms: Option<u64>,
    pub status_code: String,
}

/// 本地 CDP 增强注入设置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhancementConfig {
    #[serde(
        default = "default_codex_review_entry",
        deserialize_with = "deserialize_codex_review_entry"
    )]
    pub codex_review_entry: String,
    #[serde(default)]
    pub localize_zh: bool,
    #[serde(default)]
    pub translate_thought_zh: bool,
    #[serde(default = "default_true")]
    pub show_metrics_bar: bool,
    #[serde(default)]
    pub watchdog_enabled: bool,
    #[serde(default)]
    pub watchdog_new_chat: bool,
    pub watchdog_idle_sec: u32,
    pub watchdog_countdown_sec: u32,
    pub watchdog_max_retries_per_task: u32,
    #[serde(default)]
    pub minimize_to_tray: bool,
    #[serde(default)]
    pub file_context_menu: bool,
    #[serde(default)]
    pub quick_phrases_enabled: bool,
    #[serde(default = "default_quick_phrases")]
    pub quick_phrases: Vec<String>,
    #[serde(default)]
    pub custom_open_apps: Vec<CustomOpenApp>,
    /// 免 TUN 本地代理启动开关（默认关闭，按需开启）
    #[serde(default)]
    pub proxy_enabled: bool,
    /// 代理模式："auto"（自动跟随 Windows 系统代理）或 "manual"（手动指定地址）
    #[serde(default = "default_proxy_mode")]
    pub proxy_mode: String,
    /// 手动指定的本地代理地址（如 http://127.0.0.1:7897）
    #[serde(default)]
    pub proxy_url: String,
    /// 启动时附加 --disable-quic，防止 UDP/QUIC 绕过本地 HTTP 代理
    #[serde(default = "default_true")]
    pub proxy_disable_quic: bool,
    /// 圣诞光学主题特效总开关（默认关闭，按需开启，关闭即无损还原）
    #[serde(default)]
    pub christmas_theme_enabled: bool,
    /// 圣诞主题配色预设："aurora"（极夜极光松林）| "fireside"（暖炉红金）| "frost"（轻装冰雪）
    #[serde(
        default = "default_christmas_theme_preset",
        deserialize_with = "deserialize_christmas_theme_preset"
    )]
    pub christmas_theme_preset: String,
    /// 飘雪强度："off" | "light" | "normal" | "heavy"
    #[serde(
        default = "default_christmas_snow_intensity",
        deserialize_with = "deserialize_christmas_snow_intensity"
    )]
    pub christmas_snow_intensity: String,
    /// 光学棱镜玻璃表面与阻尼弹簧动效编排
    #[serde(default = "default_true")]
    pub christmas_optical_prism: bool,
    /// 顶部暖光圣诞彩灯串 + 输入框积雪与四角冰霜结晶
    #[serde(default = "default_true")]
    pub christmas_fairy_lights: bool,
    /// 512K 圣诞上下文雪景水瓶（基于本地只读 LiveMetrics 实时水位与浅水波浪）
    #[serde(default = "default_true")]
    pub christmas_context_vial: bool,
    /// Antigravity 空白首页圣诞光学用量看板（100% 本地只读热力图与模型分布）
    #[serde(default = "default_true")]
    pub christmas_home_dashboard: bool,
}

fn default_true() -> bool {
    true
}

pub fn default_quick_phrases() -> Vec<String> {
    [
        "让 Codex 审核方案",
        "让 Codex 审核当前改动",
        "让 Codex 按方案执行",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn default_proxy_mode() -> String {
    "auto".to_string()
}

fn default_codex_review_entry() -> String {
    "auto".to_string()
}

fn normalize_codex_review_entry(value: String) -> String {
    match value.as_str() {
        "auto" | "show" | "hide" => value,
        _ => default_codex_review_entry(),
    }
}

fn deserialize_codex_review_entry<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    let value = Option::<String>::deserialize(deserializer)?;
    Ok(normalize_codex_review_entry(value.unwrap_or_default()))
}

fn default_christmas_theme_preset() -> String {
    "aurora".to_string()
}

fn normalize_christmas_theme_preset(value: String) -> String {
    match value.as_str() {
        "aurora" | "fireside" | "frost" => value,
        _ => default_christmas_theme_preset(),
    }
}

fn deserialize_christmas_theme_preset<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    let value = Option::<String>::deserialize(deserializer)?;
    Ok(normalize_christmas_theme_preset(value.unwrap_or_default()))
}

fn default_christmas_snow_intensity() -> String {
    "normal".to_string()
}

fn normalize_christmas_snow_intensity(value: String) -> String {
    match value.as_str() {
        "off" | "light" | "normal" | "heavy" => value,
        _ => default_christmas_snow_intensity(),
    }
}

fn deserialize_christmas_snow_intensity<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    let value = Option::<String>::deserialize(deserializer)?;
    Ok(normalize_christmas_snow_intensity(value.unwrap_or_default()))
}

impl Default for EnhancementConfig {
    fn default() -> Self {
        Self {
            codex_review_entry: default_codex_review_entry(),
            localize_zh: false,
            translate_thought_zh: false,
            show_metrics_bar: true,
            watchdog_enabled: false,
            watchdog_new_chat: false,
            watchdog_idle_sec: 120,
            watchdog_countdown_sec: 5,
            watchdog_max_retries_per_task: 2,
            minimize_to_tray: false,
            file_context_menu: false,
            quick_phrases_enabled: false,
            quick_phrases: default_quick_phrases(),
            custom_open_apps: Vec::new(),
            proxy_enabled: false,
            proxy_mode: default_proxy_mode(),
            proxy_url: String::new(),
            proxy_disable_quic: true,
            christmas_theme_enabled: false,
            christmas_theme_preset: default_christmas_theme_preset(),
            christmas_snow_intensity: default_christmas_snow_intensity(),
            christmas_optical_prism: true,
            christmas_fairy_lights: true,
            christmas_context_vial: true,
            christmas_home_dashboard: true,
        }
    }
}

#[cfg(test)]
mod enhancement_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_enable_only_metrics_bar_and_codex_quick_phrases() {
        let cfg = EnhancementConfig::default();
        assert!(cfg.show_metrics_bar);
        assert!(!cfg.localize_zh);
        assert!(!cfg.translate_thought_zh);
        assert!(!cfg.watchdog_enabled);
        assert!(!cfg.minimize_to_tray);
        assert!(!cfg.file_context_menu);
        assert!(!cfg.quick_phrases_enabled);
        assert!(!cfg.proxy_enabled);
        assert!(!cfg.christmas_theme_enabled);
        assert_eq!(cfg.christmas_theme_preset, "aurora");
        assert_eq!(cfg.christmas_snow_intensity, "normal");
        assert!(cfg.christmas_optical_prism);
        assert!(cfg.christmas_fairy_lights);
        assert!(cfg.christmas_context_vial);
        assert!(cfg.christmas_home_dashboard);
        assert_eq!(
            cfg.quick_phrases,
            vec![
                "让 Codex 审核方案",
                "让 Codex 审核当前改动",
                "让 Codex 按方案执行",
            ]
        );
    }

    #[test]
    fn codex_review_entry_defaults_to_auto_for_new_and_legacy_configs() {
        assert_eq!(EnhancementConfig::default().codex_review_entry, "auto");
        let legacy = json!({
            "watchdogEnabled": true,
            "watchdogIdleSec": 300,
            "watchdogCountdownSec": 7,
            "watchdogMaxRetriesPerTask": 3
        });
        let cfg: EnhancementConfig = serde_json::from_value(legacy).unwrap();
        assert_eq!(cfg.codex_review_entry, "auto");
        assert!(cfg.watchdog_enabled);
        assert_eq!(cfg.watchdog_idle_sec, 300);
    }

    #[test]
    fn codex_review_entry_round_trips_valid_values_and_normalizes_invalid_values() {
        let mut input = serde_json::to_value(EnhancementConfig::default()).unwrap();
        for (value, expected) in [
            (json!("auto"), "auto"),
            (json!("show"), "show"),
            (json!("hide"), "hide"),
            (json!("unknown"), "auto"),
            (json!(null), "auto"),
        ] {
            input["codexReviewEntry"] = value;
            let cfg: EnhancementConfig = serde_json::from_value(input.clone()).unwrap();
            assert_eq!(
                serde_json::to_value(cfg).unwrap()["codexReviewEntry"],
                expected
            );
        }
    }

    #[test]
    fn christmas_theme_options_normalize_invalid_values_and_preserve_legacy_defaults() {
        let legacy = json!({
            "watchdogIdleSec": 120,
            "watchdogCountdownSec": 5,
            "watchdogMaxRetriesPerTask": 2
        });
        let cfg: EnhancementConfig = serde_json::from_value(legacy).unwrap();
        assert!(!cfg.christmas_theme_enabled);
        assert_eq!(cfg.christmas_theme_preset, "aurora");
        assert_eq!(cfg.christmas_snow_intensity, "normal");
        assert!(cfg.christmas_optical_prism);
        assert!(cfg.christmas_fairy_lights);
        assert!(cfg.christmas_context_vial);
        assert!(cfg.christmas_home_dashboard);

        let invalid = json!({
            "watchdogIdleSec": 120,
            "watchdogCountdownSec": 5,
            "watchdogMaxRetriesPerTask": 2,
            "christmasThemeEnabled": true,
            "christmasThemePreset": "invalid-preset",
            "christmasSnowIntensity": "blizzard-999",
            "christmasMascotEnabled": true,
            "christmasMascotCharacter": "dragon",
            "christmasMascots": ["santa", "penguin"]
        });
        let normalized: EnhancementConfig = serde_json::from_value(invalid).unwrap();
        assert!(normalized.christmas_theme_enabled);
        assert_eq!(normalized.christmas_theme_preset, "aurora");
        assert_eq!(normalized.christmas_snow_intensity, "normal");
        assert!(normalized.christmas_context_vial);
        assert!(normalized.christmas_home_dashboard);
    }
}

/// 系统状态与自救诊断信息
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    pub agy_exe_path: Option<String>,
    pub agy_version: String,
    pub agy_running: bool,
    pub agy_pid_count: usize,
    pub cdp_connected: bool,
    pub cdp_port: Option<u16>,
    pub usage_last_updated: Option<String>,
    pub last_watchdog_event: Option<String>,
    pub active_account_name: Option<String>,
}

/// AgyToolkit 持久化总配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStateData {
    pub active_account_id: Option<String>,
    pub accounts: Vec<AccountProfile>,
    pub switch_logs: Vec<SwitchLogEntry>,
    pub enhancement: EnhancementConfig,
    pub model_prices: HashMap<String, ModelPrice>,
    pub last_watchdog_event: Option<String>,
    #[serde(default)]
    pub codex_active_account_id: Option<String>,
    #[serde(default)]
    pub codex_accounts: Vec<CodexAccountProfile>,
    /// 切换 Codex 账号时是否自动统一历史会话可见性（默认开启）
    #[serde(default = "default_true")]
    pub codex_unify_history_on_switch: bool,
    /// 切换 Codex 账号后是否自动重启 Codex Desktop（默认开启）
    #[serde(default = "default_true")]
    pub codex_auto_restart_on_switch: bool,
}

use crate::accounts::agy_roaming_dir;
use crate::file_opener::{self, FileActionRequest};
use crate::models::{CustomOpenApp, EnhancementConfig};
use crate::translate;
use crate::usage::{self, LiveMetrics, TurnProgress};
use crate::watchdog_monitor::{self, PageWatchdogReport, StallAlert, WatchdogMonitorSnapshot};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;
use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;
use tungstenite::{Message, WebSocket};

/// 内置 4,557 条 Antigravity 宿主完整中文词典（覆盖设置页、侧边栏、弹窗、按钮等）
const ZH_CN_DICT_JSON: &str = include_str!("zh_cn_dict.json");
/// 注入到 Antigravity 页面的文件右键「打开方式 / 资源管理器」菜单模块
const WATCHDOG_HANDOFF_JS: &str = include_str!("watchdog_handoff.js");
const QUICK_PHRASES_JS: &str = include_str!("quick_phrases.js");
const FILE_CONTEXT_MENU_JS: &str = include_str!("file_context_menu.js");
const FILE_CONTEXT_METADATA_JS: &str = include_str!("file_context_metadata.js");
const CHRISTMAS_THEME_JS: &str = include_str!("christmas_theme.js");
const CHRISTMAS_THEME_VER: &str = "xmas-prism-v16";
pub static CONFIG_VERSION: AtomicU64 = AtomicU64::new(1);
static HOST_EXITING: AtomicBool = AtomicBool::new(false);
const CDP_DISCOVERY_TIMEOUT: Duration = Duration::from_millis(700);
const CDP_EVAL_TIMEOUT: Duration = Duration::from_secs(2);
const HOST_OFFLINE_TIMEOUT: Duration = Duration::from_millis(1800);

fn host_session_id() -> &'static str {
    static ID: OnceLock<String> = OnceLock::new();
    ID.get_or_init(|| uuid::Uuid::new_v4().to_string())
}

#[derive(Debug, Deserialize)]
struct CdpTarget {
    #[serde(rename = "type")]
    target_type: Option<String>,
    title: Option<String>,
    url: Option<String>,
    #[serde(rename = "webSocketDebuggerUrl")]
    ws_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HubPage {
    pub title: String,
    pub url: String,
    pub ws_url: String,
}

/// 读取当前用户 Antigravity 的本地 DevToolsActivePort
pub fn read_cdp_port() -> Option<u16> {
    let path = agy_roaming_dir().join("DevToolsActivePort");
    let raw = fs::read_to_string(path).ok()?;
    raw.lines().next()?.trim().parse::<u16>().ok()
}

/// 从 Antigravity 页面 URL（如 https://127.0.0.1:51181/c/<uuid>?project=...）提取 conversationId
pub fn extract_conv_id_from_url(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?;
    let cid = path.split_once("/c/")?.1.split('/').next()?;
    (cid.len() >= 8
        && cid
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    .then(|| cid.to_string())
}

/// 查找本地 Antigravity Hub 页面的完整目标信息（标题、URL、WebSocket 地址）
pub fn find_hub_pages() -> Result<(u16, Vec<HubPage>), String> {
    let port = read_cdp_port().ok_or_else(|| "未检测到 Antigravity DevToolsActivePort".to_string())?;
    verify_cdp_port_owner(port, None)?;
    let list_url = format!("http://127.0.0.1:{port}/json/list");
    let targets: Vec<CdpTarget> = ureq::AgentBuilder::new()
        .timeout_connect(CDP_DISCOVERY_TIMEOUT)
        .redirects(0)
        .build()
        .get(&list_url)
        .timeout(CDP_DISCOVERY_TIMEOUT)
        .call()
        .map_err(|e| format!("连接本地 CDP 端口 {port} 失败: {e}"))?
        .into_json()
        .map_err(|e| format!("解析 CDP target 列表失败: {e}"))?;

    let pages: Vec<HubPage> = targets
        .into_iter()
        .filter(|t| {
            t.target_type.as_deref() == Some("page")
                && t.url
                    .as_deref()
                    .map(|u| u.starts_with("https://127.0.0.1:") || u.starts_with("http://127.0.0.1:"))
                    .unwrap_or(false)
        })
        .filter_map(|t| {
            let ws_url = t.ws_url?;
            let (_, addr) = validate_loopback_cdp_ws(&ws_url).ok()?;
            if addr != SocketAddr::from((Ipv4Addr::LOCALHOST, port)) {
                return None;
            }
            Some(HubPage {
                title: t.title.unwrap_or_default(),
                url: t.url.unwrap_or_default(),
                ws_url,
            })
        })
        .collect();

    if pages.is_empty() {
        return Err("已连上 CDP，但未找到 Antigravity 聊天页面".to_string());
    }
    Ok((port, pages))
}

/// 查找本地 Antigravity Hub 页面的 WebSocket 调试地址
pub fn find_hub_ws_urls() -> Result<(u16, Vec<String>), String> {
    let (port, pages) = find_hub_pages()?;
    Ok((port, pages.into_iter().map(|p| p.ws_url).collect()))
}

#[cfg(windows)]
fn verify_cdp_port_owner(port: u16, client_port: Option<u16>) -> Result<(), String> {
    use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCP_STATE_ESTAB,
        TCP_TABLE_OWNER_PID_CONNECTIONS, TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows::Win32::Networking::WinSock::AF_INET;

    let denied = || format!("无法确认 CDP 端口 {port} 归当前用户的 Antigravity.exe 所有");
    let mut size = 0;
    let table_class = if client_port.is_some() {
        TCP_TABLE_OWNER_PID_CONNECTIONS
    } else {
        TCP_TABLE_OWNER_PID_LISTENER
    };
    let query = |table, size: &mut u32| unsafe {
        GetExtendedTcpTable(table, size, false, u32::from(AF_INET.0), table_class, 0)
    };
    if query(None, &mut size) != ERROR_INSUFFICIENT_BUFFER.0 {
        return Err(denied());
    }
    // 原生表以 DWORD 行数开头，后接对齐的 MIB_TCPROW_OWNER_PID 数组；系统连接数动态增长时允许少量重试。
    let mut table = Vec::new();
    let mut queried = false;
    for _ in 0..4 {
        let alloc_bytes = (size as usize).saturating_add(1024);
        size = u32::try_from(alloc_bytes).unwrap_or(u32::MAX);
        table.resize(alloc_bytes.div_ceil(std::mem::size_of::<u32>()), 0u32);
        let status = query(Some(table.as_mut_ptr().cast()), &mut size);
        if status == NO_ERROR.0 {
            queried = true;
            break;
        }
        if status != ERROR_INSUFFICIENT_BUFFER.0 {
            return Err(denied());
        }
    }
    if !queried || table.is_empty() {
        return Err(denied());
    }
    let count = table[0] as usize;
    let row_size = std::mem::size_of::<MIB_TCPROW_OWNER_PID>();
    let max_rows = table
        .len()
        .saturating_mul(std::mem::size_of::<u32>())
        .saturating_sub(4)
        / row_size;
    if count > max_rows {
        return Err(denied());
    }
    let rows = unsafe {
        std::slice::from_raw_parts(table.as_ptr().add(1).cast::<MIB_TCPROW_OWNER_PID>(), count)
    };
    let my_pids = crate::accounts::list_my_agy_pids();
    let mut found = false;
    for row in rows {
        let address = Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes());
        if u16::from_be(row.dwLocalPort as u16) == port
            && match client_port {
                None => address == Ipv4Addr::LOCALHOST || address.is_unspecified(),
                Some(client_port) => {
                    address == Ipv4Addr::LOCALHOST
                        && Ipv4Addr::from(row.dwRemoteAddr.to_ne_bytes()) == Ipv4Addr::LOCALHOST
                        && u16::from_be(row.dwRemotePort as u16) == client_port
                        && row.dwState == MIB_TCP_STATE_ESTAB.0 as u32
                }
            }
        {
            if !my_pids.contains(&row.dwOwningPid) {
                return Err(denied());
            }
            found = true;
        }
    }
    found.then_some(()).ok_or_else(denied)
}

#[cfg(not(windows))]
fn verify_cdp_port_owner(_: u16, _: Option<u16>) -> Result<(), String> {
    Err("当前仅支持在 Windows 核验本地 CDP 端口归属".to_string())
}

fn remaining_cdp_time(deadline: Instant) -> io::Result<Duration> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(io::Error::new(ErrorKind::TimedOut, "CDP 操作超时"));
    }
    Ok(remaining)
}

// 握手和 WS 帧都可能分多次读写，每次使用同一个截止时间，避免持续收到零碎数据而无限延期。
struct CdpDeadlineStream {
    tcp: TcpStream,
    deadline: Instant,
}

impl Read for CdpDeadlineStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.tcp.set_read_timeout(Some(remaining_cdp_time(self.deadline)?))?;
        self.tcp.read(buf)
    }
}

impl Write for CdpDeadlineStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.tcp.set_write_timeout(Some(remaining_cdp_time(self.deadline)?))?;
        self.tcp.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.tcp.flush()
    }
}

fn eval_cdp(ws_url: &str, expression: &str) -> Result<serde_json::Value, String> {
    if HOST_EXITING.load(Ordering::SeqCst) {
        return Err("AgyToolkit 正在退出".to_string());
    }
    eval_cdp_until(ws_url, expression, Instant::now() + CDP_EVAL_TIMEOUT)
}

fn eval_cdp_until(
    ws_url: &str,
    expression: &str,
    deadline: Instant,
) -> Result<serde_json::Value, String> {
    eval_cdp_versioned_until(ws_url, expression, deadline, None)
}

fn validate_loopback_cdp_ws(
    ws_url: &str,
) -> Result<(tungstenite::handshake::client::Request, SocketAddr), String> {
    let request = ws_url
        .into_client_request()
        .map_err(|e| format!("CDP 地址无效: {e}"))?;
    let uri = request.uri();
    // DevToolsActivePort 返回本机明文 WS 地址，直接连接回环 IP，避免不受截止时间约束的 DNS 查询。
    let host = uri.host().unwrap_or_default().trim_matches(['[', ']']);
    let ip = if host.eq_ignore_ascii_case("localhost") {
        Some(IpAddr::V4(Ipv4Addr::LOCALHOST))
    } else {
        host.parse::<IpAddr>().ok().filter(IpAddr::is_loopback)
    };
    let ip = ip
        .filter(|_| uri.scheme_str() == Some("ws"))
        .ok_or_else(|| "CDP 地址必须使用本机 ws 回环端点".to_string())?;
    let addr = SocketAddr::new(ip, uri.port_u16().unwrap_or(80));
    if uri.authority().is_some_and(|authority| authority.as_str().contains('@')) || addr.port() == 0 {
        return Err("CDP 地址的主机或端口无效".to_string());
    }
    Ok((request, addr))
}

fn connect_cdp(
    ws_url: &str,
    deadline: Instant,
    verified_port: Option<u16>,
) -> Result<WebSocket<CdpDeadlineStream>, String> {
    let (request, addr) = validate_loopback_cdp_ws(ws_url)?;
    if let Some(port) = verified_port {
        if addr != SocketAddr::from((Ipv4Addr::LOCALHOST, port)) {
            return Err("CDP 地址与已发现的本机端口不一致".to_string());
        }
        verify_cdp_port_owner(port, None)?;
    }
    let remaining = remaining_cdp_time(deadline).map_err(|e| e.to_string())?;
    let tcp = TcpStream::connect_timeout(&addr, remaining)
        .map_err(|e| format!("连接本地 CDP 失败: {e}"))?;
    if let Some(port) = verified_port {
        let client_port = tcp.local_addr().map_err(|e| e.to_string())?.port();
        // 校验已建立连接的服务端 PID，防止监听端口在发现与连接之间被替换。
        verify_cdp_port_owner(port, Some(client_port))?;
    }
    tungstenite::client(request, CdpDeadlineStream { tcp, deadline })
        .map(|(socket, _)| socket)
        .map_err(|e| format!("WebSocket 握手失败: {e}"))
}

fn config_is_current(version: u64) -> bool {
    CONFIG_VERSION.load(Ordering::SeqCst) == version
}

fn eval_cdp_config(ws_url: &str, expression: &str, version: u64) -> Result<serde_json::Value, String> {
    if HOST_EXITING.load(Ordering::SeqCst) || !config_is_current(version) {
        return Err("增强配置快照已失效".to_string());
    }
    eval_cdp_versioned_until(ws_url, expression, Instant::now() + CDP_EVAL_TIMEOUT, Some(version))
}

fn eval_cdp_versioned_until(
    ws_url: &str,
    expression: &str,
    deadline: Instant,
    version: Option<u64>,
) -> Result<serde_json::Value, String> {
    let mut socket = connect_cdp(ws_url, deadline, None)?;
    if version.is_some_and(|version| !config_is_current(version)) {
        return Err("增强配置快照已失效".to_string());
    }
    let payload = json!({
        "id": 1,
        "method": "Runtime.evaluate",
        "params": {
            "expression": expression,
            "returnByValue": true
        }
    });
    socket
        .send(Message::Text(payload.to_string().into()))
        .map_err(|e| format!("发送 CDP 指令失败: {e}"))?;

    for _ in 0..15 {
        let msg = socket
            .read()
            .map_err(|e| format!("读取 CDP 响应失败: {e}"))?;
        if let Message::Text(txt) = msg {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                if v.get("id").and_then(|x| x.as_i64()) == Some(1) {
                    if let Some(error) = v.get("error") {
                        return Err(format!("CDP 返回错误: {error}"));
                    }
                    if let Some(exception) = v.pointer("/result/exceptionDetails") {
                        return Err(format!("CDP 脚本执行异常: {exception}"));
                    }
                    return Ok(v);
                }
            }
        }
    }
    Err("等待 CDP 响应超时".to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PageEnhancementConfig<'a> {
    localize_zh: bool,
    translate_thought_zh: bool,
    show_metrics_bar: bool,
    watchdog_enabled: bool,
    watchdog_new_chat: bool,
    watchdog_idle_sec: u32,
    watchdog_countdown_sec: u32,
    watchdog_max_retries_per_task: u32,
    quick_phrases_enabled: bool,
    quick_phrases: &'a [String],
    config_version: u64,
}

impl<'a> PageEnhancementConfig<'a> {
    fn new(cfg: &'a EnhancementConfig, config_version: u64) -> Self {
        Self {
            localize_zh: cfg.localize_zh,
            translate_thought_zh: cfg.translate_thought_zh,
            show_metrics_bar: cfg.show_metrics_bar,
            watchdog_enabled: cfg.watchdog_enabled,
            watchdog_new_chat: cfg.watchdog_new_chat,
            watchdog_idle_sec: cfg.watchdog_idle_sec,
            watchdog_countdown_sec: cfg.watchdog_countdown_sec,
            watchdog_max_retries_per_task: cfg.watchdog_max_retries_per_task,
            quick_phrases_enabled: cfg.quick_phrases_enabled,
            quick_phrases: &cfg.quick_phrases,
            config_version,
        }
    }
}

/// 生成统一注入脚本：精准汉化 + 本地实时状态指标 + 多会话独立计时防卡死 Watchdog（含侧栏卡顿提醒与恢复前目标强校验）
fn build_unified_inject_js(
    cfg: &EnhancementConfig,
    version: u64,
    metrics: Option<&LiveMetrics>,
    turn_progress: Option<&TurnProgress>,
    monitor_snapshot: Option<&WatchdogMonitorSnapshot>,
    conversation_id: Option<&str>,
) -> String {
    let workspace = conversation_id.filter(|_| cfg.watchdog_enabled && cfg.watchdog_new_chat)
        .and_then(usage::watchdog_workspace).unwrap_or(serde_json::Value::Null);
    let cfg_json = serde_json::to_string(&PageEnhancementConfig::new(cfg, version)).unwrap_or_else(|_| "{}".to_string());
    let host_session = host_session_id();
    let metrics_json = metrics
        .and_then(|m| serde_json::to_string(m).ok())
        .unwrap_or_else(|| "null".to_string());
    let turn_progress_json = turn_progress
        .and_then(|p| serde_json::to_string(p).ok())
        .unwrap_or_else(|| "null".to_string());
    let monitor_json = monitor_snapshot
        .and_then(|m| serde_json::to_string(m).ok())
        .unwrap_or_else(|| "null".to_string());
    format!(
        r##"(() => {{
  const HOST_SESSION = '{host_session}';
  if (window.__agyToolkitOfflineHost === HOST_SESSION) return 'OFFLINE';
  const CFG = {cfg_json};
  const previousHost = window.__agyToolkitHostSession;
  window.__agyToolkitHostSession = HOST_SESSION;
  function syncQuickPhrases(cfg) {{
    ({QUICK_PHRASES_JS})(cfg.quickPhrasesEnabled ? cfg.quickPhrases : [], cfg.localizeZh || navigator.language.startsWith("zh"));
  }}
  const METRICS = {metrics_json};
  const TURN_PROGRESS = {turn_progress_json};
  const MONITOR = {monitor_json};
  const KEY = '__agyToolkitInjectV24';
  const OWNER_KEY = '__AGY_WATCHDOG_OWNER__';
  const WATCHDOG_VER = 'v27';
  const INSTANCE_ID = WATCHDOG_VER + '_' + Date.now() + '_' + Math.random().toString(36).slice(2, 8);

  // 统一接管协议：工具箱接管页面时主动销毁独立版 watchdog.js 及任意其他版本工具箱实例，杜绝双守护/双胶囊
  function suppressOtherWatchdogs() {{
    window.__AGY_TOOLKIT_ACTIVE__ = true;
    try {{
      if (window.__agyWatchdogV1 && typeof window.__agyWatchdogV1.destroy === 'function') {{
        window.__agyWatchdogV1.destroy();
      }}
    }} catch {{}}
    const standAlonePill = document.getElementById('agy-watchdog-pill-host');
    if (standAlonePill) standAlonePill.remove();
    try {{
      for (const k of Object.keys(window)) {{
        if (/^__agyToolkitInjectV\d+$/.test(k) && k !== KEY && window[k]) {{
          try {{
            if (typeof window[k].destroy === 'function') window[k].destroy();
          }} catch {{}}
          try {{ delete window[k]; }} catch {{}}
        }}
      }}
    }} catch {{}}
  }}
  suppressOtherWatchdogs();

  // 关键：热更新分支必须置于最前，绝不在心跳时误删自己的 <style> 与悬浮卡！
  if (previousHost === HOST_SESSION && window[KEY]?.version === WATCHDOG_VER && typeof window[KEY].updateConfig === 'function') {{
    window[KEY].updateConfig(CFG, METRICS, TURN_PROGRESS, MONITOR, {workspace});
    return window[KEY].getLastEvent ? (window[KEY].getLastEvent() || 'UPDATED') : 'UPDATED';
  }}
  window[KEY]?.destroy?.();

  // 首次挂载 V11 时清理所有旧 DOM 与样式残影（动态覆盖全版本）
  document.querySelectorAll('#agy-toolkit-hud, #agy-toolkit-footer-metrics, #agy-toolkit-footer-dock, #agy-toolkit-popover, #agy-toolkit-sidebar-alert, style[id^="agy-toolkit-v"]').forEach(el => el.remove());

  const MAX_TOOL_PAUSE_SEC = 600;
  const HOST_BRIDGE_OFFLINE_MS = 18000;
  let lastHostBridgeAt = Date.now();
  const state = {{
    cfg: CFG,
    workspace: {workspace},
    metrics: METRICS,
    monitor: MONITOR,
    convStates: Object.create(null),
    dismissedAlerts: Object.create(null),
    localPaused: false,
    lastConfigVersion: CFG.configVersion,
    lastRemoteWatchdogEnabled: !!CFG.watchdogEnabled,
    recoveryToken: 0,
    running: false,
    lastUrl: location.href,
    countdownLeft: 0,
    countdownMode: null,
    countdownTarget: null,
    countdownTimer: null,
    recovering: false,
    noticeText: '',
    noticeUntil: 0,
    lastEvent: '',
    lastVerifyFailReason: '',
    appliedDictVer: window.__agyToolkitZhDictVer || '',
    destroyed: false,
  }};

  function getCurrentConvId() {{
    const m = /\/c\/([a-zA-Z0-9_-]{{8,}})(?:\/|$)/.exec(location.pathname || '');
    return m ? m[1] : '';
  }}

  function getCurrentMetrics() {{
    const cid = getCurrentConvId();
    const metrics = state.metrics;
    return cid && metrics?.conversationId === cid ? metrics : null;
  }}

  function getOrCreateConvState(cid) {{
    const key = cid || '__unknown__';
    if (!state.convStates[key]) {{
      state.convStates[key] = {{
        lastSig: '',
        lastChangeAt: Date.now(),
        domSettleUntil: 0,
        toolRunningSince: 0,
        lastBackendTurnIdx: -1,
        lastBackendSig: '',
        lastBackendProgressAt: 0,
        taskRetryCount: 0,
        circuitBroken: false,
        handoffRetryTurn: null,
        turnProgress: null,
        timerResetSeq: 0,
        retryBtnCooldownUntil: 0,
        expectAutoTurnUntil: 0,
        expectAutoTurnFromIdx: -1,
      }};
    }}
    return state.convStates[key];
  }}

  function getCurConvState() {{
    return getOrCreateConvState(getCurrentConvId());
  }}

  // 重置会话静默计时并递增同步序号，确保后端全会话监控同步从 0 重新计时，防止下一次心跳覆写回旧超时值
  function resetConvIdleTimer(cs, withRetryBtnCooldown) {{
    if (!cs) return;
    const now = Date.now();
    cs.lastChangeAt = now;
    cs.timerResetSeq = (cs.timerResetSeq || 0) + 1;
    if (withRetryBtnCooldown) {{
      const sec = Math.max(10, Number(state.cfg.watchdogIdleSec) || 120);
      cs.retryBtnCooldownUntil = now + sec * 1000;
    }}
  }}

  // 统一处理后端轮次推进：防卡死自身发送「继续」引发的新轮次保留重试次数与熔断状态；仅用户主动新轮次清零
  function handleBackendTurnAdvance(cs, nextTurn) {{
    const now = Date.now();
    const isExpectedAutoContinue =
      (cs.expectAutoTurnUntil || 0) > now &&
      (cs.expectAutoTurnFromIdx < 0 || nextTurn > cs.expectAutoTurnFromIdx);
    cs.lastBackendTurnIdx = nextTurn;
    cs.expectAutoTurnUntil = 0;
    cs.expectAutoTurnFromIdx = -1;
    if (!isExpectedAutoContinue) {{
      cs.taskRetryCount = 0;
      cs.handoffRetryTurn = null;
      cs.circuitBroken = false;
    }}
  }}

  function getCurrentConvTitle(cid) {{
    const targetId = cid || getCurrentConvId();
    if (targetId && state.monitor && Array.isArray(state.monitor.sessions)) {{
      const found = state.monitor.sessions.find(s => s && s.conversationId === targetId);
      if (found && found.title) return found.title;
    }}
    const rawTitle = (document.title || '').replace(/\s*-\s*Antigravity\s*$/i, '').trim();
    if (rawTitle) return rawTitle.split(/\s+-\s+/)[0].trim() || rawTitle;
    return targetId ? ('会话 ' + targetId.slice(0, 8)) : '当前会话';
  }}

  // 按当前会话 ID 与当前轮次比对只读后台进度：仅在当前会话当前轮有新内容/载荷增长/步骤推进时重置静默计时
  function applyTurnProgress(nextProgress) {{
    if (!nextProgress || typeof nextProgress !== 'object') return false;
    if (typeof nextProgress.conversationId !== 'string' || typeof nextProgress.signature !== 'string') return false;
    const curConvId = getCurrentConvId();
    if (!curConvId || nextProgress.conversationId !== curConvId) return false;
    const cs = getOrCreateConvState(curConvId);
    cs.turnProgress = nextProgress;
    const nextTurn = typeof nextProgress.turnUserIdx === 'number' ? nextProgress.turnUserIdx : -1;
    if (!cs.lastBackendSig) {{
      cs.lastBackendTurnIdx = nextTurn;
      cs.lastBackendSig = nextProgress.signature;
      if ((cs.expectAutoTurnUntil || 0) > Date.now() && nextTurn > (cs.expectAutoTurnFromIdx ?? -1)) {{
        cs.expectAutoTurnUntil = 0;
        cs.expectAutoTurnFromIdx = -1;
      }}
      return false;
    }}
    if (nextTurn !== cs.lastBackendTurnIdx) {{
      // 轮次推进：若是防卡死发送「继续」引起则保留重试次数，若是用户新任务则清零重试与熔断状态
      handleBackendTurnAdvance(cs, nextTurn);
      cs.lastBackendSig = nextProgress.signature;
      cs.lastBackendProgressAt = Date.now();
      cs.lastChangeAt = Date.now();
      if (state.countdownMode === 'stall' && (state.countdownTimer || state.countdownLeft > 0)) {{
        cancelCountdown(false);
      }}
      return true;
    }}
    if (nextProgress.signature !== cs.lastBackendSig) {{
      cs.lastBackendSig = nextProgress.signature;
      cs.lastBackendProgressAt = Date.now();
      cs.lastChangeAt = Date.now();
      if (state.countdownMode === 'stall' && (state.countdownTimer || state.countdownLeft > 0)) {{
        cancelCountdown(false);
      }}
      return true;
    }}
    return false;
  }}

  // 同步工具箱后台权威全会话监控快照：保证切换页面后各会话独立计时连续累计、绝不清空
  function applyMonitorSnapshot(nextMonitor) {{
    if (!nextMonitor || typeof nextMonitor !== 'object') return;
    state.monitor = nextMonitor;
    if (!Array.isArray(nextMonitor.sessions)) return;
    const curConvId = getCurrentConvId();
    const now = Date.now();
    for (const s of nextMonitor.sessions) {{
      if (!s || typeof s.conversationId !== 'string' || !s.conversationId) continue;
      const cs = getOrCreateConvState(s.conversationId);
      const prevTurn = cs.lastBackendTurnIdx;
      const prevSig = cs.lastBackendSig;
      if (typeof s.turnUserIdx === 'number') {{
        if (prevTurn !== -1 && s.turnUserIdx !== prevTurn) {{
          handleBackendTurnAdvance(cs, s.turnUserIdx);
          cs.lastBackendProgressAt = now;
        }} else {{
          cs.lastBackendTurnIdx = s.turnUserIdx;
        }}
      }}
      if (typeof s.signature === 'string' && s.signature) cs.lastBackendSig = s.signature;
      if (typeof s.idleSec === 'number' && Number.isFinite(s.idleSec)) {{
        const backendLastAt = now - Math.max(0, s.idleSec) * 1000;
        // 正在倒计时/恢复期间，或前端本地取消重置尚未被后端确认前，绝不用旧快照覆写本地计时基线
        const isCurrentBusy = s.conversationId === curConvId && (state.recovering || Boolean(state.countdownTimer));
        const hasPendingLocalReset = (cs.timerResetSeq || 0) > (typeof s.ackedTimerResetSeq === 'number' ? s.ackedTimerResetSeq : 0);
        if (!isCurrentBusy && !hasPendingLocalReset) {{
          // 与后端权威计时对齐（防止页面切换重置或偏差）
          cs.lastChangeAt = backendLastAt;
        }}
      }}
      if (prevSig && s.signature && s.signature !== prevSig) {{
        cs.lastBackendProgressAt = now;
        if (s.conversationId === curConvId && state.countdownMode === 'stall' && (state.countdownTimer || state.countdownLeft > 0)) {{
          cancelCountdown(false);
        }}
      }}
    }}
  }}

  function isHostBridgeOnline() {{
    return lastHostBridgeAt !== null && Date.now() - lastHostBridgeAt < HOST_BRIDGE_OFFLINE_MS;
  }}

  function revokeWatchdogHost() {{
    if (lastHostBridgeAt === null) return;
    lastHostBridgeAt = null;
    if (window[OWNER_KEY]?.instanceId === INSTANCE_ID) {{
      delete window[OWNER_KEY];
      window.__AGY_TOOLKIT_ACTIVE__ = false;
    }}
    cancelCountdown(false);
  }}

  function isWatchdogActive() {{
    return Boolean(state.cfg.watchdogEnabled && !state.localPaused && !state.destroyed && isHostBridgeOnline());
  }}

  function claimToolkitOwner() {{
    if (state.destroyed || !isHostBridgeOnline()) return;
    suppressOtherWatchdogs();
    window[OWNER_KEY] = {{
      owner: 'toolkit',
      version: WATCHDOG_VER,
      instanceId: INSTANCE_ID,
      paused: !isWatchdogActive(),
      leaseAt: Date.now(),
    }};
  }}

  function isToolkitOwner() {{
    if (state.destroyed) return false;
    const ow = window[OWNER_KEY];
    return Boolean(ow && ow.owner === 'toolkit' && ow.instanceId === INSTANCE_ID);
  }}

  function canExecuteRecovery(expectedToken) {{
    if (!isWatchdogActive() || !isToolkitOwner()) return false;
    if (typeof expectedToken === 'number' && expectedToken !== state.recoveryToken) return false;
    return true;
  }}

  // 自动恢复前强制校验操作目标：必须确认当前前台窗口正是那条会话，且轮次与进度指纹未被推进
  function buildRecoveryTarget(mode) {{
    const convId = getCurrentConvId();
    if (!convId) return null;
    const cs = getOrCreateConvState(convId);
    return {{
      convId,
      turnUserIdx: cs.lastBackendTurnIdx,
      expectedSig: cs.lastBackendSig,
      title: getCurrentConvTitle(convId),
      mode,
    }};
  }}

  function verifyRecoveryTarget(target, expectedToken) {{
    const fail = (reason) => {{
      state.lastVerifyFailReason = reason;
      return false;
    }};
    if (!canExecuteRecovery(expectedToken)) return fail('cannot_execute');
    if (!target || typeof target.convId !== 'string' || !target.convId) return fail('invalid_target');
    const curConvId = getCurrentConvId();
    if (!curConvId || curConvId !== target.convId) return fail('conv_switched');
    const cs = state.convStates[target.convId];
    const isPostStopSend = target.mode === 'send';
    if (cs) {{
      if (typeof target.turnUserIdx === 'number' && target.turnUserIdx >= 0 && cs.lastBackendTurnIdx >= 0) {{
        if (isPostStopSend) {{
          // 已点击停止后仅拦截“用户已发起更新轮次”，绝不因停止本身触发的同轮 DB 取消态变化而中止发送「继续」
          if (cs.lastBackendTurnIdx > target.turnUserIdx) return fail('newer_turn_started');
        }} else if (cs.lastBackendTurnIdx !== target.turnUserIdx) {{
          return fail('turn_changed');
        }}
      }}
      if (!isPostStopSend && target.expectedSig && cs.lastBackendSig && cs.lastBackendSig !== target.expectedSig) {{
        return fail('cs_sig_changed');
      }}
    }}
    if (!isPostStopSend && state.monitor && Array.isArray(state.monitor.sessions)) {{
      const ms = state.monitor.sessions.find(s => s && s.conversationId === target.convId);
      if (ms) {{
        // 不再依赖滞后 3s 的 ms.isForeground（前台页面自身的 curConvId === target.convId 才是实时权威）
        if (typeof target.turnUserIdx === 'number' && target.turnUserIdx >= 0 && typeof ms.turnUserIdx === 'number' && ms.turnUserIdx >= 0 && ms.turnUserIdx !== target.turnUserIdx) {{
          return fail('monitor_turn_changed');
        }}
        if (target.expectedSig && ms.signature && ms.signature !== target.expectedSig) {{
          return fail('monitor_sig_changed');
        }}
      }}
    }}
    if (target.mode === 'stall' && !getCancelBtn()) return fail('no_cancel_btn');
    state.lastVerifyFailReason = '';
    return true;
  }}

  claimToolkitOwner();

  // ===== 1. 完整全界面汉化引擎（4,557 条宿主词典 + 动态正则 + 关闭无损还原） =====
  const FALLBACK_DICT = {{
    'General': '通用', 'Application': '应用设置', 'Appearance': '外观',
    'Shortcuts': '快捷键', 'Notifications': '通知', 'Models': '模型配置',
    'Browser': '浏览器', 'Settings': '设置', 'Projects': '项目列表',
    'New Conversation': '新建会话', 'Show All': '显示全部',
    'Not in Project': '未归属项目', 'Conversations': '会话列表',
    'Interface Layout': '界面布局', 'Permissions': '权限',
    'This computer': '此电脑', 'Remote': '远程',
  }};
  const origTextMap = new WeakMap();
  const translatedNodes = new Set();
  const origPlaceholderMap = new WeakMap();
  const translatedPlaceholders = new Set();

  function getZhDict() {{
    return (window.__agyToolkitZhDict && typeof window.__agyToolkitZhDict === 'object')
      ? window.__agyToolkitZhDict
      : FALLBACK_DICT;
  }}

  function translateDynamicUiText(raw) {{
    let m;
    if ((m = /^Thought for (.+)$/i.exec(raw))) return '已思考 ' + m[1];
    if ((m = /^Worked for (.+)$/i.exec(raw))) return '已工作 ' + m[1];
    if ((m = /^(\d+)\s+conversations?$/i.exec(raw))) return m[1] + ' 个会话';
    if ((m = /^(\d+)\s+files?\s+changed$/i.exec(raw))) return m[1] + ' 个文件已更改';
    if ((m = /^(\d+)\s+agents?\s+running$/i.exec(raw))) return m[1] + ' 个正在运行的智能体';
    if ((m = /^(\d+)\s+tasks?\s+running$/i.exec(raw))) return m[1] + ' 个运行中的任务';
    return null;
  }}

  function isProtectedNode(el) {{
    if (!el || !el.closest) return true;
    return !!el.closest(
      'style, script, noscript, template, svg, pre, code, [contenteditable="true"], .cm-editor, .monaco-editor, #agy-toolkit-footer-dock, #agy-toolkit-popover, #agy-toolkit-file-menu, #agy-toolkit-file-submenu, #agy-toolkit-file-toast, .agyt-thought-overlay, [data-agyt-no-tr="1"]'
    );
  }}

  function isInsideChatMessageBody(el) {{
    if (!el || !el.closest) return false;
    // 跳过聊天对话中的用户/AI 正文和思考面板正文（思考面板由专门的思考翻译模块处理），但保留设置页、侧边栏、工具栏、弹窗按钮
    if (el.closest('[data-testid="thinking-collapsible-trigger"]')) return false;
    const prev = el.closest('div')?.previousElementSibling;
    if (prev && prev.getAttribute && prev.getAttribute('data-testid') === 'thinking-collapsible-trigger') return true;
    return !!el.closest('.prose, .markdown-body, [data-testid="user-message"], [data-testid="assistant-message"]');
  }}

  function restoreAllLocalization() {{
    for (const node of Array.from(translatedNodes)) {{
      if (node && node.isConnected && origTextMap.has(node)) {{
        const orig = origTextMap.get(node);
        if (node.nodeValue !== orig) node.nodeValue = orig;
      }}
      translatedNodes.delete(node);
    }}
    for (const el of Array.from(translatedPlaceholders)) {{
      if (el && el.isConnected && origPlaceholderMap.has(el)) {{
        const orig = origPlaceholderMap.get(el);
        if (el.getAttribute('placeholder') !== orig) el.setAttribute('placeholder', orig);
      }}
      translatedPlaceholders.delete(el);
    }}
  }}

  function applyLocalization() {{
    if (!state.cfg.localizeZh) {{
      if (translatedNodes.size > 0 || translatedPlaceholders.size > 0) restoreAllLocalization();
      return;
    }}
    const dict = getZhDict();
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    let node;
    while ((node = walker.nextNode())) {{
      const p = node.parentElement;
      if (!p || isProtectedNode(p) || isInsideChatMessageBody(p)) continue;
      const curVal = node.nodeValue || '';
      const raw = curVal.trim();
      if (!raw || raw.length > 185) continue;
      // 已经是纯中文直接跳过
      if (/^[\u4e00-\u9fff0-9\s·.,，。：:()（）/\-]+$/.test(raw)) continue;
      const hit = Object.prototype.hasOwnProperty.call(dict, raw)
        ? dict[raw]
        : translateDynamicUiText(raw);
      if (hit && hit !== raw) {{
        if (!origTextMap.has(node)) origTextMap.set(node, curVal);
        node.nodeValue = curVal.replace(raw, hit);
        translatedNodes.add(node);
      }}
    }}
    // 精准翻译设置搜索框等 UI 输入框 placeholder（跳过聊天区与受保护节点，关闭汉化时无损还原）
    for (const el of document.querySelectorAll('input[placeholder], textarea[placeholder]')) {{
      if (!el || isProtectedNode(el) || isInsideChatMessageBody(el)) continue;
      const curPh = el.getAttribute('placeholder') || '';
      const rawPh = curPh.trim();
      if (!rawPh || rawPh.length > 185) continue;
      if (/^[\u4e00-\u9fff0-9\s·.,，。：:()（）/\-]+$/.test(rawPh)) continue;
      const hit = Object.prototype.hasOwnProperty.call(dict, rawPh)
        ? dict[rawPh]
        : translateDynamicUiText(rawPh);
      if (hit && hit !== rawPh) {{
        if (!origPlaceholderMap.has(el)) origPlaceholderMap.set(el, curPh);
        el.setAttribute('placeholder', curPh.replace(rawPh, hit));
        translatedPlaceholders.add(el);
      }}
    }}
  }}

  // ===== 1b. 思考过程段落级独立增量翻译（纯 CDP 桥接 + 段落独立缓存 + 零重译零闪烁） =====
  const THOUGHT_CACHE_KEY = 'agy_toolkit_thought_zh_cache_v3';
  const thoughtCache = new Map();
  try {{
    const saved = JSON.parse(localStorage.getItem(THOUGHT_CACHE_KEY) || '{{}}');
    for (const [k, v] of Object.entries(saved)) {{
      if (typeof v === 'string' && v) thoughtCache.set(k, v);
    }}
  }} catch {{}}
  function persistThoughtCache() {{
    try {{
      const entries = Array.from(thoughtCache.entries()).slice(-500);
      const obj = {{}};
      for (const [k, v] of entries) obj[k] = v;
      localStorage.setItem(THOUGHT_CACHE_KEY, JSON.stringify(obj));
    }} catch {{}}
  }}

  const pendingThoughtQueue = new Map(); // paraSig -> paraText
  const inflightThoughts = new Map();    // paraSig -> startedAt
  const thoughtErrors = new Map();       // paraSig -> {{ msg, at }}
  const THOUGHT_ERROR_COOLDOWN_MS = 45000;
  const METRICS_HOST_OFFLINE_MS = 12000;
  let lastThoughtBridgeAt = Date.now();
  let lastMetricsSyncAt = Date.now();
  const tailStability = new WeakMap();   // panel -> {{ text, since }}
  const thoughtShowRaw = new WeakMap();  // panel -> boolean

  function hashThoughtText(s) {{
    let h1 = 0x811c9dc5;
    let h2 = 0x9e3779b9;
    for (let i = 0; i < s.length; i++) {{
      const c = s.charCodeAt(i);
      h1 ^= c;
      h1 = Math.imul(h1, 0x01000193);
      h2 ^= c + i;
      h2 = Math.imul(h2, 0x85ebca6b);
    }}
    return 'p_' + (h1 >>> 0).toString(16) + '_' + (h2 >>> 0).toString(16) + '_' + s.length;
  }}

  function looksEnglishThought(text) {{
    if (!text || text.length < 10) return false;
    if (/^\s*\/\*[\s\S]*?\*\/\s*@media\b|^\s*@media\s*\(|^\s*--color-/i.test(text)) return false;
    const latin = (text.match(/[A-Za-z]/g) || []).length;
    const cjk = (text.match(/[\u4e00-\u9fff]/g) || []).length;
    return latin >= 10 && latin > cjk * 1.4;
  }}

  const SKIP_THOUGHT_TAGS = new Set(['STYLE', 'SCRIPT', 'NOSCRIPT', 'TEMPLATE', 'SVG', 'LINK', 'META', 'IFRAME', 'CANVAS']);

  // 纯 DOM 文本提取（绝不使用受 display:none 影响的 innerText，并严格跳过 <style>/<script>/<svg> 等非正文标签）
  function serializeInlineText(node) {{
    if (!node) return '';
    if (node.nodeType === 3) return node.nodeValue || '';
    if (node.nodeType !== 1) return '';
    const tag = node.tagName;
    if (SKIP_THOUGHT_TAGS.has(tag)) return '';
    if (node.hasAttribute && (node.hasAttribute('hidden') || node.getAttribute('aria-hidden') === 'true')) return '';
    if (tag === 'BR') return '\n';
    if (tag === 'CODE' && !node.closest('pre')) {{
      const inner = (node.textContent || '').trim();
      if (inner && !inner.includes('\n') && inner.length <= 120) {{
        return '`' + inner + '`';
      }}
    }}
    let out = '';
    for (const c of Array.from(node.childNodes)) {{
      out += serializeInlineText(c);
    }}
    return out;
  }}

  const BLOCK_TAGS = new Set(['P', 'LI', 'BLOCKQUOTE', 'H1', 'H2', 'H3', 'H4', 'H5', 'H6', 'PRE']);

  function extractThoughtParagraphs(panel) {{
    const paras = [];
    function pushText(raw) {{
      const norm = String(raw || '')
        .replace(/\r\n/g, '\n')
        .replace(/[ \t]+/g, ' ')
        .trim();
      if (!norm) return;
      for (const seg of norm.split(/\n{{2,}}/)) {{
        const t = seg.trim();
        if (t) paras.push(t);
      }}
    }}

    function walk(node) {{
      if (!node) return;
      if (node.nodeType === 3) {{
        pushText(node.nodeValue || '');
        return;
      }}
      if (node.nodeType !== 1) return;
      if (SKIP_THOUGHT_TAGS.has(node.tagName)) return;
      if (node.hasAttribute && (node.hasAttribute('hidden') || node.getAttribute('aria-hidden') === 'true')) return;
      if (node.classList && node.classList.contains('agyt-thought-overlay')) return;
      if (BLOCK_TAGS.has(node.tagName)) {{
        // 若块内部仍嵌套了子块（如 blockquote > p 或 li > p），递归下去避免合并多段
        const hasChildBlock = Array.from(node.children).some((ch) => BLOCK_TAGS.has(ch.tagName) || ch.tagName === 'UL' || ch.tagName === 'OL');
        if (hasChildBlock) {{
          for (const c of Array.from(node.childNodes)) walk(c);
        }} else {{
          const prefix = node.tagName === 'LI' ? '• ' : '';
          pushText(prefix + serializeInlineText(node));
        }}
        return;
      }}
      const hasDescBlock = node.querySelector && node.querySelector('p, li, blockquote, h1, h2, h3, h4, h5, h6, pre');
      if (hasDescBlock) {{
        for (const c of Array.from(node.childNodes)) walk(c);
      }} else {{
        pushText(serializeInlineText(node));
      }}
    }}

    for (const child of Array.from(panel.childNodes)) {{
      walk(child);
    }}
    return paras;
  }}

  function setPanelNativeChildrenHidden(panel, hidden) {{
    for (const child of Array.from(panel.children)) {{
      if (child.classList && child.classList.contains('agyt-thought-overlay')) continue;
      if (hidden) {{
        if (!child.hasAttribute('data-agyt-orig-disp')) {{
          child.setAttribute('data-agyt-orig-disp', child.style.display || '');
        }}
        if (child.style.display !== 'none') child.style.display = 'none';
      }} else if (child.hasAttribute('data-agyt-orig-disp')) {{
        child.style.display = child.getAttribute('data-agyt-orig-disp') || '';
        child.removeAttribute('data-agyt-orig-disp');
      }}
    }}
  }}

  function fillFormattedParagraph(pEl, text, tagMode, errMsg) {{
    pEl.replaceChildren();
    const segs = text.split(/(`[^`\n]{{1,120}}`)/g);
    for (const seg of segs) {{
      if (!seg) continue;
      if (seg.startsWith('`') && seg.endsWith('`') && seg.length >= 2) {{
        const code = document.createElement('code');
        code.className = 'agyt-thought-code';
        code.textContent = seg.slice(1, -1);
        pEl.appendChild(code);
      }} else {{
        pEl.appendChild(document.createTextNode(seg));
      }}
    }}
    if (tagMode === 'pending') {{
      const tag = document.createElement('span');
      tag.className = 'agyt-thought-pending-tag';
      tag.textContent = '翻译中…';
      pEl.appendChild(tag);
    }} else if (tagMode === 'error') {{
      const tag = document.createElement('span');
      tag.className = 'agyt-thought-error-tag';
      tag.textContent = '翻译失败';
      if (errMsg) tag.title = errMsg;
      pEl.appendChild(tag);
    }}
  }}

  function renderThoughtOverlay(panel, items) {{
    let ov = panel.querySelector(':scope > .agyt-thought-overlay');
    if (!ov) {{
      ov = document.createElement('div');
      ov.className = 'agyt-thought-overlay';
      ov.setAttribute('data-agyt-no-tr', '1');
      const bar = document.createElement('div');
      bar.className = 'agyt-thought-bar';
      const status = document.createElement('span');
      status.className = 'agyt-thought-status';
      const actions = document.createElement('span');
      actions.className = 'agyt-thought-actions';
      const retryBtn = document.createElement('button');
      retryBtn.type = 'button';
      retryBtn.className = 'agyt-thought-toggle agyt-thought-retry';
      retryBtn.textContent = '重试翻译';
      retryBtn.addEventListener('click', (e) => {{
        e.preventDefault();
        e.stopPropagation();
        const curItems = extractThoughtParagraphs(panel);
        for (const raw of curItems) {{
          const sig = hashThoughtText(raw);
          thoughtErrors.delete(sig);
          inflightThoughts.delete(sig);
        }}
        scanThoughtPanels();
      }});
      const toggle = document.createElement('button');
      toggle.type = 'button';
      toggle.className = 'agyt-thought-toggle agyt-thought-raw-toggle';
      toggle.addEventListener('click', (e) => {{
        e.preventDefault();
        e.stopPropagation();
        const curRaw = !!thoughtShowRaw.get(panel);
        thoughtShowRaw.set(panel, !curRaw);
        scanThoughtPanels();
      }});
      actions.append(retryBtn, toggle);
      bar.append(status, actions);
      const body = document.createElement('div');
      body.className = 'agyt-thought-body';
      ov.append(bar, body);
      panel.prepend(ov);
    }}

    const statusEl = ov.querySelector('.agyt-thought-status');
    const retryEl = ov.querySelector('.agyt-thought-retry');
    const toggleEl = ov.querySelector('.agyt-thought-raw-toggle');
    const bodyEl = ov.querySelector('.agyt-thought-body');
    const showingRaw = !!thoughtShowRaw.get(panel);

    let totalEng = 0;
    let translatedEng = 0;
    let failedEng = 0;
    let firstErrMsg = '';
    for (const it of items) {{
      if (it.needsZh) {{
        totalEng++;
        if (it.zh) {{
          translatedEng++;
        }} else if (it.err) {{
          failedEng++;
          if (!firstErrMsg) firstErrMsg = it.err;
        }}
      }}
    }}
    const pendingEng = Math.max(0, totalEng - translatedEng - failedEng);
    const bridgeOffline = lastThoughtBridgeAt === null || (Date.now() - lastThoughtBridgeAt) > HOST_BRIDGE_OFFLINE_MS;

    if (showingRaw) {{
      statusEl.textContent = '思考过程 · 英文原文';
      retryEl.style.display = 'none';
      toggleEl.style.display = 'inline-flex';
      toggleEl.textContent = '返回中文';
      bodyEl.style.display = 'none';
      setPanelNativeChildrenHidden(panel, false);
      return;
    }}

    // 尚未译出任何一段时，先保持原文可见并仅展示状态条；一旦任意段落译出，立即逐段锁定中文显示，新段落增量追加绝不闪烁
    if (translatedEng === 0) {{
      if (failedEng > 0 && pendingEng === 0) {{
        const shortErr = firstErrMsg.length > 36 ? (firstErrMsg.slice(0, 36) + '…') : firstErrMsg;
        statusEl.textContent = '思考过程翻译失败：' + (shortErr || '服务暂不可用');
        statusEl.title = firstErrMsg || '';
        retryEl.style.display = 'inline-flex';
      }} else if (bridgeOffline) {{
        statusEl.textContent = '工具箱后台未连接，打开 AgyToolkit 后自动翻译';
        statusEl.title = '';
        retryEl.style.display = 'none';
      }} else {{
        statusEl.textContent = '正在翻译思考过程…';
        statusEl.title = '';
        retryEl.style.display = 'none';
      }}
      toggleEl.style.display = 'none';
      bodyEl.style.display = 'none';
      setPanelNativeChildrenHidden(panel, false);
      return;
    }}

    statusEl.title = firstErrMsg || '';
    if (failedEng > 0 && pendingEng === 0) {{
      statusEl.textContent = '思考过程 · 已译 ' + translatedEng + '/' + totalEng + ' 段，' + failedEng + ' 段翻译失败';
      retryEl.style.display = 'inline-flex';
    }} else if (translatedEng < totalEng) {{
      statusEl.textContent = bridgeOffline
        ? ('思考过程 · 已译 ' + translatedEng + '/' + totalEng + ' 段（后台未连接）')
        : ('思考过程 · 已译 ' + translatedEng + '/' + totalEng + ' 段，新段落翻译中…');
      retryEl.style.display = failedEng > 0 ? 'inline-flex' : 'none';
    }} else {{
      statusEl.textContent = '思考过程 · 中文译文';
      retryEl.style.display = 'none';
    }}
    toggleEl.style.display = 'inline-flex';
    toggleEl.textContent = '查看原文';
    bodyEl.style.display = 'block';
    setPanelNativeChildrenHidden(panel, true);

    // 逐段增量复用 DOM 节点：已翻译段落的 <p> 节点完全不动，阅读/划选零中断
    for (let i = 0; i < items.length; i++) {{
      const it = items[i];
      const desiredState = it.zh ? 'zh' : (it.needsZh ? (it.err ? 'error' : 'pending') : 'raw');
      const desiredSig = it.sig + ':' + desiredState;
      let pEl = bodyEl.children[i];
      if (!pEl) {{
        pEl = document.createElement('p');
        pEl.className = 'agyt-thought-p';
        bodyEl.appendChild(pEl);
      }}
      if (pEl.getAttribute('data-agyt-psig') !== desiredSig) {{
        pEl.setAttribute('data-agyt-psig', desiredSig);
        pEl.classList.toggle('is-pending', desiredState === 'pending' || desiredState === 'error');
        fillFormattedParagraph(pEl, it.zh || it.raw, desiredState, it.err);
      }}
    }}
    while (bodyEl.children.length > items.length) {{
      bodyEl.lastElementChild.remove();
    }}
  }}

  function clearAllThoughtOverlays() {{
    document.querySelectorAll('.agyt-thought-overlay').forEach((ov) => {{
      const panel = ov.parentElement;
      if (panel) setPanelNativeChildrenHidden(panel, false);
      ov.remove();
    }});
    pendingThoughtQueue.clear();
    thoughtErrors.clear();
  }}

  function scanThoughtPanels() {{
    if (!state.cfg.translateThoughtZh) {{
      clearAllThoughtOverlays();
      return;
    }}
    const now = Date.now();
    // 清理超时的 inflight 与过期失败冷却记录
    for (const [sig, ts] of inflightThoughts.entries()) {{
      if (now - ts > 30000) inflightThoughts.delete(sig);
    }}
    for (const [sig, rec] of thoughtErrors.entries()) {{
      if (now - rec.at > THOUGHT_ERROR_COOLDOWN_MS) thoughtErrors.delete(sig);
    }}
    const triggers = document.querySelectorAll('button[data-testid="thinking-collapsible-trigger"]');
    for (const btn of triggers) {{
      if (btn.getAttribute('aria-expanded') !== 'true') continue;
      const panel = btn.nextElementSibling;
      if (!panel) continue;
      const paragraphs = extractThoughtParagraphs(panel);
      if (paragraphs.length === 0) continue;

      let hasAnyEnglish = false;
      const items = paragraphs.map((raw) => {{
        const needsZh = looksEnglishThought(raw);
        if (needsZh) hasAnyEnglish = true;
        const sig = hashThoughtText(raw);
        const zh = needsZh ? (thoughtCache.get(sig) || '') : '';
        const errRec = (needsZh && !zh) ? thoughtErrors.get(sig) : null;
        return {{ raw, sig, needsZh, zh, err: errRec ? errRec.msg : '' }};
      }});
      if (!hasAnyEnglish) continue;

      // 只对尚未命中缓存且未处于错误冷却期的新段落排队翻译；已完成的前置段落立刻入队，末尾流式段落等待 650ms 稳定后入队
      const lastIdx = items.length - 1;
      const tailText = items[lastIdx].raw;
      let stab = tailStability.get(panel);
      if (!stab || stab.text !== tailText) {{
        stab = {{ text: tailText, since: now }};
        tailStability.set(panel, stab);
      }}
      const tailStable = (now - stab.since) >= 650;

      for (let i = 0; i < items.length; i++) {{
        const it = items[i];
        if (!it.needsZh || it.zh || it.err) continue;
        if (i === lastIdx && !tailStable) continue;
        if (!inflightThoughts.has(it.sig) && !pendingThoughtQueue.has(it.sig)) {{
          pendingThoughtQueue.set(it.sig, it.raw.slice(0, 4000));
        }}
      }}

      renderThoughtOverlay(panel, items);
    }}
  }}

  // ===== 2. 原生质感底栏微组件样式表（全整合至底部模型选择器右侧，零右上角浮窗遮挡） =====
  const STYLE_ID = 'agy-toolkit-v15-css';
  const DOCK_ID = 'agy-toolkit-footer-dock';
  const POPOVER_ID = 'agy-toolkit-popover';
  const SIDEBAR_ALERT_ID = 'agy-toolkit-sidebar-alert';

  const styleEl = document.createElement('style');
  styleEl.id = STYLE_ID;
  styleEl.textContent = `
    .agyt-thought-overlay {{
      margin-bottom: 6px;
      font-family: system-ui, -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
    }}
    .agyt-thought-bar {{
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      margin-bottom: 6px;
      font-size: 11px;
      color: rgba(164, 174, 194, 0.78);
    }}
    .agyt-thought-actions {{
      display: inline-flex;
      align-items: center;
      gap: 6px;
      flex-shrink: 0;
    }}
    .agyt-thought-toggle {{
      display: inline-flex;
      align-items: center;
      padding: 2px 8px;
      border-radius: 999px;
      border: 1px solid rgba(255, 255, 255, 0.11);
      background: rgba(255, 255, 255, 0.04);
      color: rgba(206, 214, 228, 0.88);
      font-size: 10.5px;
      cursor: pointer;
      transition: background 0.16s ease, border-color 0.16s ease;
    }}
    .agyt-thought-toggle:hover {{
      background: rgba(255, 255, 255, 0.1);
      border-color: rgba(255, 255, 255, 0.22);
    }}
    .agyt-thought-body {{
      color: rgba(206, 212, 226, 0.88);
      font-size: 13px;
      line-height: 1.65;
    }}
    .agyt-thought-p {{
      margin: 0 0 8px 0;
    }}
    .agyt-thought-p.is-pending {{
      color: rgba(168, 178, 198, 0.72);
    }}
    .agyt-thought-pending-tag {{
      display: inline-block;
      margin-left: 6px;
      padding: 0 6px;
      border-radius: 999px;
      font-size: 10px;
      line-height: 1.5;
      color: rgba(125, 211, 252, 0.9);
      background: rgba(56, 189, 248, 0.12);
      border: 1px solid rgba(56, 189, 248, 0.25);
      vertical-align: middle;
    }}
    .agyt-thought-error-tag {{
      display: inline-block;
      margin-left: 6px;
      padding: 0 6px;
      border-radius: 999px;
      font-size: 10px;
      line-height: 1.5;
      color: rgba(252, 165, 165, 0.95);
      background: rgba(239, 68, 68, 0.14);
      border: 1px solid rgba(239, 68, 68, 0.3);
      vertical-align: middle;
    }}
    .agyt-thought-p:last-child {{
      margin-bottom: 0;
    }}
    .agyt-thought-code {{
      padding: 1px 5px;
      border-radius: 4px;
      background: rgba(255, 255, 255, 0.08);
      color: rgba(186, 230, 253, 0.94);
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 0.9em;
    }}
    @keyframes agytPulse {{
      0%, 100% {{ transform: scale(1); opacity: 0.92; }}
      50% {{ transform: scale(1.22); opacity: 0.55; }}
    }}
    #agy-toolkit-footer-dock {{
      display: inline-flex;
      align-items: center;
      gap: 6px;
      margin-left: 6px;
      padding-left: 8px;
      border-left: 1px solid rgba(255, 255, 255, 0.08);
      height: 24px;
      min-width: 0;
      flex-shrink: 1;
      overflow: hidden;
      user-select: none;
      font-family: system-ui, -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
      font-variant-numeric: tabular-nums;
    }}
    .agyt-pill {{
      display: inline-flex;
      align-items: center;
      gap: 6px;
      height: 22px;
      padding: 0 8px;
      border-radius: 999px;
      font-size: 11px;
      line-height: 1;
      letter-spacing: 0.01em;
      color: rgba(206, 210, 222, 0.84);
      background: rgba(255, 255, 255, 0.032);
      border: 1px solid rgba(255, 255, 255, 0.075);
      box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.04);
      transition: background 0.18s ease, border-color 0.18s ease, color 0.18s ease, opacity 0.18s ease;
      white-space: nowrap;
      flex-shrink: 0;
    }}
    .agyt-pill:hover {{
      background: rgba(255, 255, 255, 0.068);
      border-color: rgba(255, 255, 255, 0.14);
      color: rgba(238, 241, 248, 0.96);
    }}
    .agyt-chip {{
      display: inline-flex;
      align-items: center;
      gap: 3.5px;
    }}
    .agyt-sep {{
      width: 2px;
      height: 2px;
      border-radius: 50%;
      background: rgba(255, 255, 255, 0.22);
      flex-shrink: 0;
    }}
    .agyt-wd {{
      cursor: pointer;
    }}
    .agyt-metrics {{
      cursor: pointer;
    }}
    .agyt-metrics.is-pinned {{
      background: rgba(255, 255, 255, 0.09);
      border-color: rgba(255, 255, 255, 0.24);
    }}
    .agyt-wd.is-paused {{
      opacity: 0.56;
    }}
    .agyt-wd.is-warn {{
      background: rgba(245, 158, 11, 0.14);
      border-color: rgba(245, 158, 11, 0.48);
      color: rgba(254, 243, 199, 0.96);
    }}
    .agyt-wd.is-danger {{
      background: rgba(239, 68, 68, 0.14);
      border-color: rgba(239, 68, 68, 0.48);
      color: rgba(254, 226, 226, 0.96);
    }}
    .agyt-dot {{
      width: 6px;
      height: 6px;
      border-radius: 50%;
      flex-shrink: 0;
      transition: background 0.2s ease, box-shadow 0.2s ease;
    }}
    .agyt-dot.pulse {{
      animation: agytPulse 2.2s ease-in-out infinite;
    }}
    .agyt-action-btn {{
      display: none;
      margin-left: 2px;
      padding: 2px 6px;
      border-radius: 999px;
      border: 1px solid rgba(255, 255, 255, 0.22);
      background: rgba(255, 255, 255, 0.12);
      color: #fff;
      font-size: 10.5px;
      line-height: 1.1;
      cursor: pointer;
      transition: background 0.15s ease;
    }}
    .agyt-action-btn:hover {{
      background: rgba(255, 255, 255, 0.24);
    }}
    #agy-toolkit-popover {{
      position: fixed;
      z-index: 99999;
      min-width: 244px;
      max-width: 290px;
      padding: 11px 13px;
      border-radius: 12px;
      background: rgba(18, 20, 26, 0.92);
      backdrop-filter: blur(18px) saturate(140%);
      -webkit-backdrop-filter: blur(18px) saturate(140%);
      border: 1px solid rgba(255, 255, 255, 0.11);
      box-shadow: 0 14px 36px rgba(0, 0, 0, 0.48), inset 0 1px 0 rgba(255, 255, 255, 0.06);
      color: rgba(232, 236, 245, 0.92);
      font-family: system-ui, -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
      font-variant-numeric: tabular-nums;
      pointer-events: none;
      opacity: 0;
      transform: translateY(4px);
      transition: opacity 0.16s ease, transform 0.16s ease;
    }}
    #agy-toolkit-popover.show {{
      opacity: 1;
      transform: translateY(0);
    }}
    #agy-toolkit-popover.is-pinned {{
      pointer-events: auto;
    }}
    .agyt-pop-head {{
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      margin-bottom: 9px;
    }}
    .agyt-pop-model {{
      font-size: 12px;
      font-weight: 600;
      color: rgba(244, 246, 252, 0.96);
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }}
    .agyt-pop-tag {{
      font-size: 10px;
      padding: 2px 6px;
      border-radius: 999px;
      background: rgba(255, 255, 255, 0.07);
      color: rgba(188, 194, 210, 0.85);
      flex-shrink: 0;
    }}
    .agyt-pop-grid {{
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: 6px;
      margin-bottom: 9px;
    }}
    .agyt-pop-box {{
      padding: 6px 8px;
      border-radius: 8px;
      background: rgba(255, 255, 255, 0.035);
      border: 1px solid rgba(255, 255, 255, 0.055);
    }}
    .agyt-pop-k {{
      font-size: 10px;
      color: rgba(160, 168, 186, 0.78);
      margin-bottom: 3px;
    }}
    .agyt-pop-v {{
      font-size: 13px;
      font-weight: 600;
      color: rgba(242, 245, 252, 0.96);
    }}
    .agyt-pop-sub {{
      font-size: 10px;
      margin-top: 3px;
      color: rgba(164, 172, 190, 0.78);
    }}
    .agyt-pop-ctx-row {{
      display: flex;
      justify-content: space-between;
      align-items: center;
      font-size: 10.5px;
      color: rgba(176, 183, 198, 0.85);
      margin-bottom: 5px;
    }}
    .agyt-pop-track {{
      width: 100%;
      height: 4px;
      border-radius: 999px;
      background: rgba(255, 255, 255, 0.09);
      overflow: hidden;
      margin-bottom: 9px;
    }}
    .agyt-pop-fill {{
      height: 100%;
      border-radius: 999px;
      transition: width 0.3s ease, background 0.3s ease;
    }}
    .agyt-pop-foot {{
      padding-top: 8px;
      border-top: 1px solid rgba(255, 255, 255, 0.08);
      display: flex;
      justify-content: space-between;
      align-items: center;
      gap: 8px;
      font-size: 10.5px;
      color: rgba(164, 172, 190, 0.82);
    }}
    .agyt-pop-foot-actions {{
      display: inline-flex;
      align-items: center;
      gap: 6px;
      flex-shrink: 0;
    }}
    .agyt-pop-wd-btn {{
      padding: 2px 7px;
      border-radius: 999px;
      border: 1px solid rgba(245, 158, 11, 0.45);
      background: rgba(245, 158, 11, 0.16);
      color: #fde68a;
      font-size: 10px;
      line-height: 1.3;
      cursor: pointer;
      transition: background 0.15s ease;
    }}
    .agyt-pop-wd-btn:hover {{
      background: rgba(245, 158, 11, 0.28);
    }}
    .agyt-pop-switch {{
      display: inline-flex;
      align-items: center;
      gap: 5px;
      padding: 2px 6px 2px 7px;
      border-radius: 999px;
      border: 1px solid rgba(255, 255, 255, 0.12);
      background: rgba(255, 255, 255, 0.05);
      color: rgba(214, 222, 236, 0.9);
      font-size: 10px;
      line-height: 1.2;
      cursor: pointer;
      transition: background 0.18s ease, border-color 0.18s ease, color 0.18s ease;
    }}
    .agyt-pop-switch:hover {{
      background: rgba(255, 255, 255, 0.1);
      border-color: rgba(255, 255, 255, 0.22);
    }}
    .agyt-pop-switch-track {{
      position: relative;
      width: 24px;
      height: 13px;
      border-radius: 999px;
      background: rgba(148, 163, 184, 0.32);
      transition: background 0.18s ease;
      flex-shrink: 0;
    }}
    .agyt-pop-switch-thumb {{
      position: absolute;
      top: 1.5px;
      left: 1.5px;
      width: 10px;
      height: 10px;
      border-radius: 50%;
      background: #e2e8f0;
      transition: transform 0.2s cubic-bezier(0.34, 1.56, 0.64, 1);
    }}
    .agyt-pop-switch.is-on {{
      border-color: rgba(52, 211, 153, 0.42);
      background: rgba(52, 211, 153, 0.12);
      color: #a7f3d0;
    }}
    .agyt-pop-switch.is-on .agyt-pop-switch-track {{
      background: #10b981;
    }}
    .agyt-pop-switch.is-on .agyt-pop-switch-thumb {{
      transform: translateX(11px);
      background: #ffffff;
    }}
    .agyt-pop-sessions {{
      margin-top: 8px;
      padding-top: 8px;
      border-top: 1px solid rgba(255, 255, 255, 0.08);
      display: none;
      flex-direction: column;
      gap: 4px;
    }}
    .agyt-pop-sess-title {{
      font-size: 10px;
      color: rgba(160, 168, 186, 0.78);
      margin-bottom: 2px;
    }}
    .agyt-pop-sess-row {{
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      font-size: 10.5px;
      color: rgba(214, 220, 232, 0.9);
    }}
    .agyt-pop-sess-row.is-stalled {{
      color: #fbbf24;
      font-weight: 600;
    }}
    .agyt-sb-pill {{
      display: none;
      cursor: pointer;
      background: rgba(245, 158, 11, 0.14);
      border-color: rgba(245, 158, 11, 0.48);
      color: rgba(254, 243, 199, 0.96);
      max-width: 190px;
      overflow: hidden;
      text-overflow: ellipsis;
    }}
    #agy-toolkit-sidebar-alert {{
      position: fixed;
      right: 18px;
      bottom: 76px;
      z-index: 99998;
      display: none;
      align-items: center;
      gap: 10px;
      max-width: 420px;
      padding: 10px 13px;
      border-radius: 12px;
      background: rgba(34, 24, 10, 0.94);
      backdrop-filter: blur(16px);
      -webkit-backdrop-filter: blur(16px);
      border: 1px solid rgba(245, 158, 11, 0.52);
      box-shadow: 0 12px 30px rgba(0, 0, 0, 0.48);
      color: rgba(254, 243, 199, 0.96);
      font-size: 12px;
      line-height: 1.45;
      font-family: system-ui, -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
    }}
    .agyt-sba-btn {{
      padding: 3px 9px;
      border-radius: 999px;
      border: 1px solid rgba(245, 158, 11, 0.45);
      background: rgba(245, 158, 11, 0.18);
      color: #fef3c7;
      font-size: 11px;
      cursor: pointer;
      white-space: nowrap;
      flex-shrink: 0;
    }}
    .agyt-sba-btn:hover {{
      background: rgba(245, 158, 11, 0.32);
    }}
    .agyt-sba-close {{
      padding: 3px 7px;
      border-radius: 999px;
      border: 1px solid rgba(255, 255, 255, 0.18);
      background: rgba(255, 255, 255, 0.08);
      color: rgba(226, 232, 240, 0.86);
      font-size: 11px;
      cursor: pointer;
      white-space: nowrap;
      flex-shrink: 0;
    }}
  `;
  document.head.appendChild(styleEl);

  const SVG_NS = 'http://www.w3.org/2000/svg';
  function makeSvg(w, h, viewBox, children) {{
    const s = document.createElementNS(SVG_NS, 'svg');
    s.setAttribute('width', String(w));
    s.setAttribute('height', String(h));
    s.setAttribute('viewBox', viewBox);
    s.setAttribute('fill', 'none');
    s.style.flexShrink = '0';
    for (const [tag, attrs] of children) {{
      const el = document.createElementNS(SVG_NS, tag);
      for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, String(v));
      s.appendChild(el);
    }}
    return s;
  }}

  // 稳定复用底栏 DOM 节点，避免每秒刷新闪烁或破坏 CSS 过渡与悬浮态
  const dock = document.createElement('div');
  dock.id = DOCK_ID;
  dock.className = 'no-focus-agent-input';

  // 2a. 实时遥测微胶囊（守护状态点 · 速度 · 缓存 · 上下文环形进度/雪景瓶）
  const metricsPill = document.createElement('div');
  metricsPill.className = 'agyt-pill agyt-metrics';
  const metricsWdDot = document.createElement('span');
  metricsWdDot.className = 'agyt-dot';
  metricsWdDot.style.display = 'none';
  const metricsEmpty = document.createElement('span');
  metricsEmpty.className = 'agyt-chip';
  metricsEmpty.textContent = '暂无用量数据';

  const tpsChip = document.createElement('span');
  tpsChip.className = 'agyt-chip';
  tpsChip.setAttribute('data-agyt-tps-chip', '1');
  const boltGradId = 'agyt-bolt-g-' + INSTANCE_ID;
  const boltIcon = document.createElementNS(SVG_NS, 'svg');
  boltIcon.setAttribute('width', '14');
  boltIcon.setAttribute('height', '15');
  boltIcon.setAttribute('viewBox', '0 0 20 22');
  boltIcon.setAttribute('fill', 'none');
  boltIcon.style.flexShrink = '0';
  boltIcon.style.filter = 'drop-shadow(0 0 4px rgba(251, 191, 36, 0.42))';
  boltIcon.innerHTML =
    '<defs><linearGradient id="' + boltGradId + '" x1="5" y1="2" x2="15" y2="20" gradientUnits="userSpaceOnUse">' +
    '<stop offset="0%" stop-color="#fffbeb"/><stop offset="42%" stop-color="#fde047"/><stop offset="100%" stop-color="#f59e0b"/>' +
    '</linearGradient></defs>' +
    '<circle cx="10.5" cy="11" r="6.8" fill="rgba(251, 191, 36, 0.14)"/>' +
    '<path d="M11.8 2.2L4.9 11.4h4.7l-1.4 8.4 7.1-9.6h-4.7l1.2-8z" fill="url(#' + boltGradId + ')" stroke="rgba(255, 251, 235, 0.78)" stroke-width="0.75" stroke-linejoin="round"/>' +
    '<path d="M10.4 5.1L7.2 9.8" stroke="rgba(255, 255, 255, 0.85)" stroke-width="0.9" stroke-linecap="round"/>' +
    '<circle cx="15.4" cy="5.2" r="0.95" fill="#fef08a" opacity="0.9"/>';
  const tpsText = document.createElement('span');
  tpsChip.append(boltIcon, tpsText);

  const sep1 = document.createElement('span');
  sep1.className = 'agyt-sep';

  const cacheChip = document.createElement('span');
  cacheChip.className = 'agyt-chip';
  cacheChip.setAttribute('data-agyt-cache-chip', '1');
  const cacheGradId = 'agyt-cache-g-' + INSTANCE_ID;
  const cacheIcon = document.createElementNS(SVG_NS, 'svg');
  cacheIcon.setAttribute('width', '15');
  cacheIcon.setAttribute('height', '15');
  cacheIcon.setAttribute('viewBox', '0 0 22 22');
  cacheIcon.setAttribute('fill', 'none');
  cacheIcon.style.flexShrink = '0';
  cacheIcon.style.filter = 'drop-shadow(0 0 4px rgba(52, 211, 153, 0.38))';
  cacheIcon.innerHTML =
    '<defs><linearGradient id="' + cacheGradId + '" x1="4" y1="3" x2="18" y2="14" gradientUnits="userSpaceOnUse">' +
    '<stop offset="0%" stop-color="#d1fae5"/><stop offset="50%" stop-color="#34d399"/><stop offset="100%" stop-color="#059669"/>' +
    '</linearGradient></defs>' +
    '<path d="M3.4 14.5L11 18.6l7.6-4.1-7.6-3.9-7.6 3.9z" fill="rgba(16, 185, 129, 0.34)" stroke="rgba(110, 231, 183, 0.55)" stroke-width="0.8" stroke-linejoin="round"/>' +
    '<path d="M3.4 11.1L11 15.2l7.6-4.1-7.6-3.9-7.6 3.9z" fill="rgba(52, 211, 153, 0.54)" stroke="rgba(167, 243, 208, 0.72)" stroke-width="0.85" stroke-linejoin="round"/>' +
    '<path d="M11 3.1L3.4 7.3 11 11.5l7.6-4.2L11 3.1z" fill="url(#' + cacheGradId + ')" stroke="rgba(236, 253, 245, 0.82)" stroke-width="0.85" stroke-linejoin="round"/>' +
    '<path d="M6.4 7.1L11 4.6l3.2 1.8" stroke="rgba(255, 255, 255, 0.78)" stroke-width="0.85" stroke-linecap="round" stroke-linejoin="round"/>' +
    '<circle cx="15.8" cy="5.1" r="0.85" fill="#ecfdf5" opacity="0.9"/>';
  const cacheText = document.createElement('span');
  cacheChip.append(cacheIcon, cacheText);

  const sep2 = document.createElement('span');
  sep2.className = 'agyt-sep';

  const ctxChip = document.createElement('span');
  ctxChip.className = 'agyt-chip';
  ctxChip.setAttribute('data-agyt-ctx-chip', '1');
  const RING_R = 5;
  const RING_C = 2 * Math.PI * RING_R;
  const ringSvg = makeSvg(13, 13, '0 0 14 14', [
    ['circle', {{ cx: 7, cy: 7, r: RING_R, stroke: 'rgba(255,255,255,0.14)', 'stroke-width': '1.7' }}],
    ['circle', {{ cx: 7, cy: 7, r: RING_R, stroke: '#7dd3fc', 'stroke-width': '1.7', 'stroke-linecap': 'round', 'stroke-dasharray': RING_C.toFixed(2), 'stroke-dashoffset': RING_C.toFixed(2), transform: 'rotate(-90 7 7)' }}],
  ]);
  ringSvg.setAttribute('data-agyt-ctx-ring', '1');
  const ringArc = ringSvg.children[1];
  ringArc.style.transition = 'stroke-dashoffset 0.35s ease, stroke 0.25s ease';
  const ctxText = document.createElement('span');
  ctxChip.append(ringSvg, ctxText);

  metricsPill.append(metricsWdDot, tpsChip, sep1, cacheChip, sep2, ctxChip, metricsEmpty);

  // 2b. 防卡死守护微胶囊（紧挨指标胶囊，点击可一键暂停/恢复）
  const wdPill = document.createElement('div');
  wdPill.className = 'agyt-pill agyt-wd';
  const dot = document.createElement('span');
  dot.className = 'agyt-dot';
  const textSpan = document.createElement('span');
  const btn = document.createElement('button');
  btn.className = 'agyt-action-btn';
  wdPill.append(dot, textSpan, btn);

  // 2b-2. 侧栏会话疑似卡住提醒微胶囊（点击可直接切到该会话）
  const sbAlertPill = document.createElement('div');
  sbAlertPill.className = 'agyt-pill agyt-sb-pill';
  const sbDot = document.createElement('span');
  sbDot.className = 'agyt-dot pulse';
  sbDot.style.background = '#f59e0b';
  const sbText = document.createElement('span');
  sbText.style.overflow = 'hidden';
  sbText.style.textOverflow = 'ellipsis';
  sbAlertPill.append(sbDot, sbText);

  dock.append(metricsPill, wdPill, sbAlertPill);

  // 2b-3. 侧栏疑似卡住浮动提醒条（明确指出是哪一条会话，支持一键切过去或关闭）
  const sbAlertBanner = document.createElement('div');
  sbAlertBanner.id = SIDEBAR_ALERT_ID;
  const sbAlertMsg = document.createElement('div');
  sbAlertMsg.style.flex = '1';
  const sbAlertGoBtn = document.createElement('button');
  sbAlertGoBtn.className = 'agyt-sba-btn';
  sbAlertGoBtn.textContent = '切过去查看';
  const sbAlertCloseBtn = document.createElement('button');
  sbAlertCloseBtn.className = 'agyt-sba-close';
  sbAlertCloseBtn.textContent = '知道了';
  sbAlertBanner.append(sbAlertMsg, sbAlertGoBtn, sbAlertCloseBtn);
  document.body.appendChild(sbAlertBanner);

  let currentSidebarAlertTarget = null;
  function navigateToConversation(convId) {{
    if (!convId) return;
    const link = document.querySelector('a[href*="/c/' + convId + '"]');
    if (link && typeof link.click === 'function') {{
      link.click();
      return;
    }}
    location.href = '/c/' + convId;
  }}
  sbAlertPill.addEventListener('click', (e) => {{
    e.stopPropagation();
    if (currentSidebarAlertTarget && currentSidebarAlertTarget.conversationId) {{
      navigateToConversation(currentSidebarAlertTarget.conversationId);
    }}
  }});
  sbAlertGoBtn.addEventListener('click', (e) => {{
    e.stopPropagation();
    if (currentSidebarAlertTarget && currentSidebarAlertTarget.conversationId) {{
      const k = currentSidebarAlertTarget.conversationId + ':' + currentSidebarAlertTarget.turnUserIdx;
      state.dismissedAlerts[k] = true;
      sbAlertBanner.style.display = 'none';
      navigateToConversation(currentSidebarAlertTarget.conversationId);
    }}
  }});
  sbAlertCloseBtn.addEventListener('click', (e) => {{
    e.stopPropagation();
    if (currentSidebarAlertTarget && currentSidebarAlertTarget.conversationId) {{
      const k = currentSidebarAlertTarget.conversationId + ':' + currentSidebarAlertTarget.turnUserIdx;
      state.dismissedAlerts[k] = true;
    }}
    sbAlertBanner.style.display = 'none';
  }});

  // 2c. 自定义暗色毛玻璃悬浮详情卡（挂载 body，不被底栏裁切）
  const popover = document.createElement('div');
  popover.id = POPOVER_ID;
  const popHead = document.createElement('div');
  popHead.className = 'agyt-pop-head';
  const popModel = document.createElement('span');
  popModel.className = 'agyt-pop-model';
  const popTag = document.createElement('span');
  popTag.className = 'agyt-pop-tag';
  popHead.append(popModel, popTag);

  const popGrid = document.createElement('div');
  popGrid.className = 'agyt-pop-grid';
  const boxTps = document.createElement('div');
  boxTps.className = 'agyt-pop-box';
  const boxTpsK = document.createElement('div');
  boxTpsK.className = 'agyt-pop-k';
  boxTpsK.textContent = '生成速度';
  const boxTpsV = document.createElement('div');
  boxTpsV.className = 'agyt-pop-v';
  const boxTpsSub = document.createElement('div');
  boxTpsSub.className = 'agyt-pop-sub';
  boxTps.append(boxTpsK, boxTpsV, boxTpsSub);

  const boxCache = document.createElement('div');
  boxCache.className = 'agyt-pop-box';
  const boxCacheK = document.createElement('div');
  boxCacheK.className = 'agyt-pop-k';
  boxCacheK.textContent = '缓存命中 · 全会话';
  const boxCacheV = document.createElement('div');
  boxCacheV.className = 'agyt-pop-v';
  const boxCacheSub = document.createElement('div');
  boxCacheSub.className = 'agyt-pop-sub';
  boxCache.append(boxCacheK, boxCacheV, boxCacheSub);
  popGrid.append(boxTps, boxCache);

  const popCtxRow = document.createElement('div');
  popCtxRow.className = 'agyt-pop-ctx-row';
  const popCtxLabel = document.createElement('span');
  popCtxLabel.textContent = '上下文占用';
  const popCtxVal = document.createElement('span');
  popCtxRow.append(popCtxLabel, popCtxVal);

  const popTrack = document.createElement('div');
  popTrack.className = 'agyt-pop-track';
  const popFill = document.createElement('div');
  popFill.className = 'agyt-pop-fill';
  popTrack.appendChild(popFill);

  const popFoot = document.createElement('div');
  popFoot.className = 'agyt-pop-foot';
  const popWdInfo = document.createElement('span');
  const popFootActions = document.createElement('div');
  popFootActions.className = 'agyt-pop-foot-actions';
  const popWdActionBtn = document.createElement('button');
  popWdActionBtn.type = 'button';
  popWdActionBtn.className = 'agyt-pop-wd-btn';
  popWdActionBtn.style.display = 'none';
  const popWdSwitch = document.createElement('button');
  popWdSwitch.type = 'button';
  popWdSwitch.className = 'agyt-pop-switch';
  popWdSwitch.setAttribute('role', 'switch');
  const popWdSwitchLabel = document.createElement('span');
  const popWdSwitchTrack = document.createElement('span');
  popWdSwitchTrack.className = 'agyt-pop-switch-track';
  const popWdSwitchThumb = document.createElement('span');
  popWdSwitchThumb.className = 'agyt-pop-switch-thumb';
  popWdSwitchTrack.appendChild(popWdSwitchThumb);
  popWdSwitch.append(popWdSwitchLabel, popWdSwitchTrack);
  popFootActions.append(popWdActionBtn, popWdSwitch);
  popFoot.append(popWdInfo, popFootActions);

  const popSessions = document.createElement('div');
  popSessions.className = 'agyt-pop-sessions';

  popover.append(popHead, popGrid, popCtxRow, popTrack, popFoot, popSessions);
  document.body.appendChild(popover);

  let hoverOpen = false;
  let pinnedOpen = false;
  function syncPopoverState() {{
    const open = hoverOpen || pinnedOpen;
    popover.classList.toggle('show', open);
    popover.classList.toggle('is-pinned', pinnedOpen);
    metricsPill.classList.toggle('is-pinned', pinnedOpen);
  }}
  function positionPopover() {{
    if ((!hoverOpen && !pinnedOpen) || !dock.isConnected) return;
    const r = dock.getBoundingClientRect();
    const pr = popover.getBoundingClientRect();
    const pw = pr.width || 256;
    const ph = pr.height || 150;
    let left = r.left + Math.min(0, (r.width - pw) / 2);
    left = Math.max(12, Math.min(window.innerWidth - pw - 12, left));
    const top = Math.max(12, r.top - ph - 10);
    popover.style.left = Math.round(left) + 'px';
    popover.style.top = Math.round(top) + 'px';
  }}
  dock.addEventListener('mouseenter', () => {{
    hoverOpen = true;
    renderPopover();
    syncPopoverState();
    requestAnimationFrame(positionPopover);
  }});
  dock.addEventListener('mouseleave', () => {{
    hoverOpen = false;
    syncPopoverState();
  }});
  metricsPill.addEventListener('click', (e) => {{
    e.stopPropagation();
    pinnedOpen = !pinnedOpen;
    if (!pinnedOpen) {{
      hoverOpen = false;
    }} else {{
      renderPopover();
      requestAnimationFrame(positionPopover);
    }}
    syncPopoverState();
  }});
  popover.addEventListener('click', (e) => {{
    e.stopPropagation();
  }});
  popWdSwitch.addEventListener('click', (e) => {{
    e.stopPropagation();
    setLocalPaused(!state.localPaused);
  }});
  popWdActionBtn.addEventListener('click', (e) => {{
    e.stopPropagation();
    handleWatchdogPrimaryAction();
  }});
  const onDocOutsideClick = (e) => {{
    if (!pinnedOpen) return;
    const t = e.target;
    if (dock.contains(t) || popover.contains(t)) return;
    pinnedOpen = false;
    hoverOpen = false;
    syncPopoverState();
  }};
  const onDocKeydown = (e) => {{
    if (e.key === 'Escape' && pinnedOpen) {{
      pinnedOpen = false;
      hoverOpen = false;
      syncPopoverState();
    }}
  }};
  document.addEventListener('mousedown', onDocOutsideClick, true);
  document.addEventListener('keydown', onDocKeydown, true);

  function getCancelBtn() {{ return document.querySelector('button[data-testid="input-cancel-button"]'); }}
  function getMainContainer() {{
    const containers = Array.from(document.querySelectorAll('div')).filter(d => {{
      const s = getComputedStyle(d);
      if (s.overflowY !== 'auto' && s.overflowY !== 'scroll') return false;
      const r = d.getBoundingClientRect();
      return r.width > 420 && r.height > 260 && r.left > 150;
    }});
    containers.sort((a, b) => (b.clientWidth * b.clientHeight) - (a.clientWidth * a.clientHeight));
    return containers[0] || null;
  }}
  // 严格限定在主聊天区内（且排除底栏输入框卡片与自身 dock/菜单）检测命令运行态，绝不误命中左侧栏 Stop execution 按钮
  function isInsideComposerOrDock(el) {{
    if (!el || !el.closest) return false;
    return !!el.closest('.surface-composer-card, .agy-composer-footer, #agy-toolkit-footer-dock, #agy-toolkit-popover, #agy-toolkit-sidebar-alert, #agy-toolkit-file-menu, #agy-toolkit-file-submenu, #agy-toolkit-file-toast, .agyt-thought-overlay, [data-agyt-xmas="1"]');
  }}
  // 排除所有非正文动态 UI 节点（时间戳、耗时计数器、思考翻译层、悬停按钮、导航条、样式/图标），防止无意义 DOM 抖动清零静默计时
  function isNonContentUiNode(el) {{
    if (!el || !el.closest) return true;
    return !!el.closest(
      '.surface-composer-card, .agy-composer-footer, #agy-toolkit-footer-dock, #agy-toolkit-popover, #agy-toolkit-sidebar-alert, #agy-toolkit-file-menu, #agy-toolkit-file-submenu, #agy-toolkit-file-toast, .agyt-thought-overlay, [data-agyt-xmas="1"], [data-testid="tool-group-elapsed"], [data-testid="worked-for-collapsible"], [data-testid="thinking-collapsible-trigger"], [data-testid="user-message-actions"], [data-testid="cascade-system-message-toolbar"], [data-testid="conversation-navigator"], [data-testid="load-older-messages-button"], [data-testid="revert-button"], style, script, noscript, template, svg, button'
    );
  }}
  // 采集左侧栏所有正在运行的会话（convId + 标题），供工具箱后台按会话独立计时
  // 严格限制在“单个会话条目边界”内匹配链接，绝不跨越到包含多个会话的列表容器造成张冠李戴
  function collectSidebarRunning() {{
    const main = getMainContainer();
    const mrLeft = main ? main.getBoundingClientRect().left : 220;
    const seen = new Set();
    const out = [];
    const btns = document.querySelectorAll('button[aria-label="Stop execution"]');
    for (const b of btns) {{
      if (b.offsetParent === null || isInsideComposerOrDock(b)) continue;
      const r = b.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0 || r.left >= mrLeft - 4) continue;
      let matchedLink = b.closest ? b.closest('a[href*="/c/"]') : null;
      let rowContainer = matchedLink;
      if (!matchedLink) {{
        let cur = b.parentElement;
        for (let i = 0; i < 6 && cur; i++) {{
          if (cur === document.body || cur === document.documentElement) break;
          const links = cur.querySelectorAll ? cur.querySelectorAll('a[href*="/c/"]') : [];
          if (links.length > 0) {{
            const uniqueIds = new Set();
            let firstLink = null;
            for (const lk of links) {{
              const mId = /\/c\/([a-zA-Z0-9_-]+)/.exec(lk.getAttribute('href') || '');
              if (mId) {{
                uniqueIds.add(mId[1]);
                if (!firstLink) firstLink = lk;
              }}
            }}
            // 若当前祖先容器包含多个不同会话，说明已越出单条会话边界，立即放弃
            if (uniqueIds.size === 1 && firstLink) {{
              matchedLink = firstLink;
              rowContainer = cur;
            }}
            break;
          }}
          cur = cur.parentElement;
        }}
      }}
      if (!matchedLink) continue;
      const href = matchedLink.getAttribute('href') || '';
      const m = /\/c\/([a-zA-Z0-9_-]+)/.exec(href);
      if (m && !seen.has(m[1])) {{
        seen.add(m[1]);
        let title = (matchedLink.innerText || '').trim().replace(/\s+/g, ' ');
        if ((!title || title.length >= 120) && rowContainer) {{
          const raw = (rowContainer.innerText || '').trim().replace(/\s+/g, ' ');
          if (raw && raw.length < 120) title = raw;
        }}
        if (title.length >= 120) title = title.slice(0, 120);
        out.push({{ convId: m[1], title }});
      }}
    }}
    return out;
  }}
  function getNodeRawOriginalText(el) {{
    if (!el) return '';
    if (el.childNodes && el.childNodes.length === 1 && el.childNodes[0].nodeType === 3) {{
      const tn = el.childNodes[0];
      if (origTextMap.has(tn)) return (origTextMap.get(tn) || '').trim();
    }}
    return (el.textContent || '').trim();
  }}
  function getToolActivity() {{
    const main = getMainContainer();
    if (!main) return {{ toolStopVisible: false, toolRunningBadge: false }};
    const mr = main.getBoundingClientRect();
    const toolStopVisible = Array.from(main.querySelectorAll('button[aria-label="Stop execution"]')).some(b => {{
      if (b.offsetParent === null || isInsideComposerOrDock(b) || getComputedStyle(b).visibility !== 'visible') return false;
      const r = b.getBoundingClientRect();
      return r.width > 0 && r.height > 0 && r.left >= mr.left - 4;
    }});
    // 步骤序号无法对应到具体徽标。检查当前轮的所有工具卡片，避免遗漏较早启动的并行工具。
    const responses = main.querySelectorAll('[data-testid="agent-response"]');
    const turns = responses.length ? responses : main.querySelectorAll('[data-testid="turn-cards-container"]');
    const turn = turns.length ? turns[turns.length - 1] : main;
    const cards = '[data-testid="tool-group-collapsible"], [data-testid="turn-cards-container"]';
    const spans = turn.querySelectorAll(`:is(${{cards}}) :is(span, div)`);
    const candidates = spans.length ? spans : Array.from(turn.querySelectorAll('span, div')).slice(-120);
    for (const el of candidates) {{
      if (el.children.length > 0 || el.offsetParent === null || isInsideComposerOrDock(el)) continue;
      const orig = getNodeRawOriginalText(el);
      const cur = (el.textContent || '').trim();
      const isRealRunningBadge =
        orig === 'Running' ||
        cur === 'Running' ||
        cur === '运行中' ||
        (cur === '正在运行' && orig !== 'Working' && orig !== 'Working...' && !!el.closest('[data-testid="tool-group-collapsible"]'));
      if (isRealRunningBadge && getComputedStyle(el).visibility === 'visible') {{
        const r = el.getBoundingClientRect();
        if (r.width > 0 && r.height > 0 && r.left >= mr.left - 4) {{
          return {{ toolStopVisible, toolRunningBadge: true }};
        }}
      }}
    }}
    return {{ toolStopVisible, toolRunningBadge: false }};
  }}
  function isToolRunning() {{
    const {{ toolStopVisible, toolRunningBadge }} = getToolActivity();
    return toolStopVisible || toolRunningBadge;
  }}
  function findRetryBtn() {{
    const view = watchdogEditor()?.closest('[data-testid="conversation-view"]');
    if (!view) return null;
    const cards = view.querySelectorAll('[data-testid="input-box-notification-card"], [data-turn-content="latest"] [role="alert"]');
    for (const card of cards) {{
      const turn = card.closest('[data-turn-content]');
      if (card.closest('[data-testid="conversation-view"]') !== view || (turn && turn.dataset.turnContent !== 'latest')) continue;
      const button = Array.from(card.querySelectorAll('button')).find(b =>
        b.offsetParent !== null && !b.disabled && /^(Retry|Try again|重试)$/i.test(b.innerText.trim()));
      if (!button) continue;
      // 错误证据必须来自卡片正文，不能让按钮自己的“重试”二字满足条件。
      const copy = card.cloneNode(true);
      copy.querySelectorAll('button').forEach(b => b.remove());
      if (/error|failed|timeout|network|traffic|terminated|capacity|expired|错误|失败|超时|网络|终止|过期|容量/i.test(copy.textContent)) return button;
    }}
    return null;
  }}
  // 聚焦当前最后一轮的真实正文，彻底排除时间戳（刚刚/1m ago）、耗时组件、思考翻译层与悬停控件，避免非进展 DOM 抖动误清静默计时
  function getChatSig() {{
    const main = getMainContainer();
    if (!main) return '';
    // 优先只扫描当前最后一轮（最后一个用户消息之后或最后一个智能体回复节点），避免滚动/加载/折叠历史消息影响当前轮计时
    const roots = [];
    const responses = main.querySelectorAll('[data-testid="agent-response"]');
    if (responses.length > 0) {{
      roots.push(responses[responses.length - 1]);
    }} else {{
      roots.push(main);
    }}
    const chunks = [];
    let textLen = 0;
    for (const root of roots) {{
      const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      let node;
      while ((node = walker.nextNode())) {{
        const p = node.parentElement;
        if (!p || isNonContentUiNode(p)) continue;
        const raw = (node.nodeValue || '').trim();
        if (!raw) continue;
        const cleaned = raw
          .replace(/^(?:刚刚|just\s+now)$/i, '')
          .replace(/<?\b\d+\s*(?:[smhd]|secs?|seconds?|mins?|minutes?|hrs?|hours?)\s+ago\b/gi, '')
          .replace(/\d+\s*(?:秒|分钟|小时|天)前/g, '')
          .replace(/\b(?:Worked|Thought|Thinking|Working|Running)\s+for\s+<?(?:\d+\s*(?:[hms]|secs?|mins?|hours?)\s*)+/gi, '')
          .replace(/(?:已思考|思考了|正在思考|已工作|已运行|运行了|正在运行)\s*<?(?:\d+\s*[时分秒hms]\s*)+/gi, '')
          .replace(/^<?(?:\d+\s*[时分秒hms]\s*)+$/i, '')
          .replace(/^(?:Running|Working|Working\.\.\.|Thinking|Thinking\.\.\.|Streaming|正在运行|正在运行\.\.\.|深度思考中|运行中|已运行|已停止|流式输出)$/i, '')
          .trim();
        if (!cleaned) continue;
        textLen += cleaned.length;
        chunks.push(cleaned);
      }}
    }}
    const tail = chunks.slice(-14).join('|').slice(-320);
    return textLen + ':' + chunks.length + ':' + tail;
  }}

  function insertComposerText(ed, text) {{
    ed.focus();
    let inserted = false;
    try {{
      const lex = ed.__lexicalEditor;
      if (lex && lex._commands && typeof lex.dispatchCommand === 'function') {{
        try {{ lex.focus && lex.focus(); }} catch {{}}
        for (const k of lex._commands.keys()) {{
          if (k && k.type === 'CONTROLLED_TEXT_INSERTION_COMMAND') {{
            inserted = lex.dispatchCommand(k, text);
            break;
          }}
        }}
      }}
    }} catch {{}}
    if (!inserted) {{
      try {{ inserted = document.execCommand('insertText', false, text); }} catch {{}}
    }}
    return inserted;
  }}

  function sendTextToComposer(text) {{
    const ed = document.querySelector('[contenteditable="true"][aria-label="Message input"]');
    if (!ed) return {{ ok: false, reason: 'no_editor' }};
    if (!insertComposerText(ed, text)) return {{ ok: false, reason: 'insert_failed' }};
    setTimeout(() => {{
      const sendBtn = document.querySelector('button[data-testid="input-send-button"]') ||
        Array.from(document.querySelectorAll('button')).find(b => !b.disabled && /send|发送/i.test(b.getAttribute('aria-label') || ''));
      if (sendBtn) sendBtn.click();
      else ed.dispatchEvent(new KeyboardEvent('keydown', {{ key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true, cancelable: true }}));
    }}, 250);
    return {{ ok: true }};
  }}

  function clearCountdownTimer() {{
    if (state.countdownTimer) {{ clearInterval(state.countdownTimer); state.countdownTimer = null; }}
    state.countdownLeft = 0;
    state.countdownMode = null;
    state.countdownTarget = null;
  }}

  function cancelCountdown(byUser) {{
    const prevMode = state.countdownMode;
    const prevTargetCid = state.countdownTarget && state.countdownTarget.convId;
    state.recoveryToken++;
    clearCountdownTimer();
    if (byUser) {{
      const cs = getOrCreateConvState(prevTargetCid || getCurrentConvId());
      resetConvIdleTimer(cs, prevMode === 'retry-btn');
      state.noticeText = '已取消本次重试，已从 0 重新计时';
      state.noticeUntil = Date.now() + 3000;
    }}
    renderHud();
  }}

  {WATCHDOG_HANDOFF_JS}

  async function doRecover(mode, expectedToken, target) {{
    if (!verifyRecoveryTarget(target, expectedToken) || state.recovering) return;
    const cs = getOrCreateConvState(target.convId);
    if (cs.circuitBroken && mode !== 'handoff-retry') return;
    if (mode === 'handoff-retry' && (!state.cfg.watchdogNewChat || cs.handoffRetryTurn == null ||
        state.workspace?.turn !== cs.handoffRetryTurn || !state.workspace.idle || getCancelBtn())) return;
    state.recovering = true;
    renderHud();
    const label = target.title ? ('「' + target.title.slice(0, 18) + '」(' + target.convId.slice(0, 8) + ')') : target.convId.slice(0, 8);
    try {{
      if (mode === 'handoff-retry' || (state.cfg.watchdogNewChat && cs.taskRetryCount >= state.cfg.watchdogMaxRetriesPerTask)) {{
        cs.circuitBroken = true;
        cs.handoffRetryTurn = null;
        try {{
          await handoffToNewChat(target, expectedToken);
        }} catch (err) {{
          cs.handoffRetryTurn = err.handoffRetryTurn ?? null;
          state.lastEvent = '新对话交接停止：' + err.message;
        }}
        return;
      }}
      if (mode === 'retry-btn') {{
        if (!verifyRecoveryTarget(target, expectedToken)) return;
        const rb = findRetryBtn();
        if (rb) {{
          cs.taskRetryCount++;
          cs.retryBtnCooldownUntil = Date.now() + 8000;
          state.lastEvent = new Date().toLocaleTimeString() + ' ' + label + ' 自动点击官方重试 (' + cs.taskRetryCount + '/' + state.cfg.watchdogMaxRetriesPerTask + ')';
          rb.click();
        }}
      }} else {{
        if (!verifyRecoveryTarget(target, expectedToken)) return;
        const postStopTarget = {{ ...target, mode: 'send' }};
        const cb = getCancelBtn();
        if (cb) cb.click();
        const t0 = Date.now();
        let retriedCancel = false;
        while (Date.now() - t0 < 4500) {{
          await new Promise(r => setTimeout(r, 300));
          // 已点击停止后仅校验未切会话/未暂停/未开启新轮次，不再因停止导致的 DB 取消态 signature 变更而误中止
          if (!verifyRecoveryTarget(postStopTarget, expectedToken)) return;
          if (!getCancelBtn()) break;
          if (!retriedCancel && Date.now() - t0 >= 2200) {{
            retriedCancel = true;
            const cb2 = getCancelBtn();
            if (cb2) cb2.click();
          }}
        }}
        if (!verifyRecoveryTarget(postStopTarget, expectedToken)) return;
        if (getCancelBtn()) {{
          cs.taskRetryCount++;
          state.lastEvent = new Date().toLocaleTimeString() + ' ' + label + ' 尝试停止假死会话未响应 (' + cs.taskRetryCount + '/' + state.cfg.watchdogMaxRetriesPerTask + ')';
        }} else {{
          await new Promise(r => setTimeout(r, 350));
          if (!verifyRecoveryTarget(postStopTarget, expectedToken)) return;
          try {{
            await sendWatchdogText(
              '继续（若刚才在生成超大文件导致长时间无响应，请改为小步 edit_file 分块修改）',
              () => verifyRecoveryTarget(postStopTarget, expectedToken),
            );
            cs.taskRetryCount++;
            // 标记即将到来的 1 次新 USER_INPUT 轮次由防卡死自动发送「继续」触发，避免心跳误清 taskRetryCount 与熔断状态
            cs.expectAutoTurnFromIdx = typeof target.turnUserIdx === 'number' && target.turnUserIdx >= 0
              ? target.turnUserIdx
              : cs.lastBackendTurnIdx;
            cs.expectAutoTurnUntil = Date.now() + 45000;
            state.lastEvent = new Date().toLocaleTimeString() + ' ' + label + ' 静默超时，已点击发送「继续」(' + cs.taskRetryCount + '/' + state.cfg.watchdogMaxRetriesPerTask + ')';
          }} catch (err) {{
            state.lastEvent = label + ' 未发送「继续」：' + err.message;
          }}
        }}
      }}
      if (!state.cfg.watchdogNewChat && cs.taskRetryCount >= state.cfg.watchdogMaxRetriesPerTask) {{
        cs.circuitBroken = true;
      }}
      resetConvIdleTimer(cs, false);
      cs.lastSig = getChatSig();
    }} finally {{
      state.recovering = false;
      renderHud();
    }}
  }}

  function startCountdown(mode, explicitTarget) {{
    const target = explicitTarget || buildRecoveryTarget(mode);
    if (!target || !verifyRecoveryTarget(target) || state.countdownTimer || state.recovering) return;
    const myToken = ++state.recoveryToken;
    const startedAt = Date.now();
    state.countdownMode = mode;
    state.countdownTarget = target;
    state.countdownLeft = state.cfg.watchdogCountdownSec || 5;
    renderHud();
    state.countdownTimer = setInterval(() => {{
      // 关键守卫：暂停、关闭、失去接管权、切换会话或目标已有进展时，立刻中止倒计时，绝不误操作其他会话
      if (!verifyRecoveryTarget(target, myToken)) {{
        cancelCountdown(false);
        return;
      }}
      const cs = getOrCreateConvState(target.convId);
      if (mode === 'stall') {{
        if (cs.lastBackendProgressAt > startedAt) {{
          cancelCountdown(false);
          return;
        }}
        const sig = getChatSig();
        if (sig && sig !== cs.lastSig) {{
          cs.lastSig = sig;
          cs.lastChangeAt = Date.now();
          cancelCountdown(false);
          return;
        }}
        if (isToolRunning() && cs.toolRunningSince > 0 && ((Date.now() - cs.toolRunningSince) / 1000) < MAX_TOOL_PAUSE_SEC) {{
          cancelCountdown(false);
          return;
        }}
      }}
      state.countdownLeft--;
      if (state.countdownLeft <= 0) {{
        const m = state.countdownMode;
        const tgt = state.countdownTarget;
        clearCountdownTimer();
        if (verifyRecoveryTarget(tgt, myToken)) {{
          doRecover(m, myToken, tgt);
        }} else {{
          renderHud();
        }}
      }} else {{
        renderHud();
      }}
    }}, 1000);
  }}

  function formatCompactK(n) {{
    if (typeof n !== 'number' || !Number.isFinite(n)) return '';
    if (n >= 1000000) return (n / 1000000).toFixed(2) + 'M';
    if (n >= 1000) return Math.round(n / 1000) + 'K';
    return String(n);
  }}

  function ensureDockMounted() {{
    const wantShow = !!(state.cfg.showMetricsBar || state.cfg.watchdogEnabled);
    if (!wantShow) {{
      if (dock.parentElement) dock.remove();
      popover.classList.remove('show');
      sbAlertBanner.style.display = 'none';
      return false;
    }}
    // 强力去重：移除页面中可能存在的任何异版本重复底栏容器，确保永远只有一个守护胶囊
    document.querySelectorAll('#' + DOCK_ID).forEach(el => {{
      if (el !== dock) el.remove();
    }});
    // 样式与悬浮卡自愈：防止页面重绘或外力清理导致样式丢失
    if (!document.getElementById(STYLE_ID)) {{
      document.head.appendChild(styleEl);
    }}
    if (!document.getElementById(POPOVER_ID)) {{
      document.body.appendChild(popover);
    }}
    if (!document.getElementById(SIDEBAR_ALERT_ID)) {{
      document.body.appendChild(sbAlertBanner);
    }}
    const modelBtn = document.querySelector('[data-testid="model-selector-trigger"]');
    if (!modelBtn) return false;
    const footer = modelBtn.closest('.agy-composer-footer');
    const hostRow = (footer && footer.firstElementChild) || modelBtn.parentElement?.parentElement?.parentElement;
    if (!hostRow) return false;
    const qp = hostRow.querySelector('[data-agyt-quick-phrases]');
    if (qp) {{
      if (dock.parentElement !== hostRow || dock.nextElementSibling !== qp) {{
        hostRow.insertBefore(dock, qp);
      }}
    }} else if (dock.parentElement !== hostRow) {{
      hostRow.appendChild(dock);
    }}
    return true;
  }}

  function renderPopover() {{
    const m = getCurrentMetrics();
    const cs = getCurConvState();
    popModel.textContent = (m && m.model) ? m.model : 'AgyToolkit 本地监控';
    // 彻底解耦：未开启防卡死时，悬浮卡完全不显示防卡死状态标签与底部防卡死行
    if (state.cfg.watchdogEnabled) {{
      popTag.style.display = 'inline-block';
      popTag.textContent = state.localPaused ? '已暂停' : cs.circuitBroken ? '已熔断' : '守护中';
      popFoot.style.display = 'flex';
      popWdInfo.textContent = '防卡死 ' + state.cfg.watchdogIdleSec + 's · 重试 ' + cs.taskRetryCount + '/' + state.cfg.watchdogMaxRetriesPerTask;
      const isOn = !state.localPaused;
      popWdSwitch.classList.toggle('is-on', isOn);
      popWdSwitch.setAttribute('aria-checked', String(isOn));
      popWdSwitchLabel.textContent = isOn ? '守护开' : '已暂停';
      if (state.countdownLeft > 0) {{
        popWdActionBtn.style.display = 'inline-block';
        popWdActionBtn.textContent = '取消 ' + state.countdownLeft + 's';
      }} else if (cs.circuitBroken) {{
        popWdActionBtn.style.display = 'inline-block';
        popWdActionBtn.textContent = state.cfg.watchdogNewChat && cs.handoffRetryTurn != null ? '重试交接' : '重置熔断';
      }} else {{
        popWdActionBtn.style.display = 'none';
      }}
    }} else {{
      popTag.style.display = 'none';
      popFoot.style.display = 'none';
    }}

    // 展示后台正在监控的所有运行中会话（当前 + 侧栏）
    const sessions = (state.cfg.watchdogEnabled && state.monitor && Array.isArray(state.monitor.sessions)) ? state.monitor.sessions : [];
    if (sessions.length > 0) {{
      popSessions.style.display = 'flex';
      popSessions.innerHTML = '';
      const heading = document.createElement('div');
      heading.className = 'agyt-pop-sess-title';
      heading.textContent = '后台运行中会话 (' + sessions.length + ')';
      popSessions.appendChild(heading);
      for (const s of sessions.slice(0, 5)) {{
        const row = document.createElement('div');
        row.className = 'agyt-pop-sess-row' + (s.isStalled ? ' is-stalled' : '');
        const left = document.createElement('span');
        left.style.overflow = 'hidden';
        left.style.textOverflow = 'ellipsis';
        left.style.whiteSpace = 'nowrap';
        left.textContent = (s.isForeground ? '[当前] ' : '[侧栏] ') + (s.title || s.shortId);
        const right = document.createElement('span');
        right.style.flexShrink = '0';
        right.textContent = s.isStalled ? ('疑似卡顿 ' + s.idleSec + 's') : (s.idleSec + '/' + s.idleThresholdSec + 's');
        row.append(left, right);
        popSessions.appendChild(row);
      }}
    }} else {{
      popSessions.style.display = 'none';
    }}

    const showM = !!state.cfg.showMetricsBar;
    popGrid.style.display = showM ? 'grid' : 'none';
    popCtxRow.style.display = showM ? 'flex' : 'none';
    popTrack.style.display = showM ? 'block' : 'none';

    if (showM) {{
      if (m && typeof m.tps === 'number' && Number.isFinite(m.tps)) {{
        boxTpsV.textContent = m.tps.toFixed(0) + ' tok/s';
        boxTpsV.style.color = m.tps >= 100 ? '#34d399' : m.tps < 30 ? '#fbbf24' : 'rgba(241, 245, 249, 0.96)';
      }} else {{
        boxTpsV.textContent = '—';
        boxTpsV.style.color = '';
      }}
      if (m && typeof m.ttftSec === 'number' && Number.isFinite(m.ttftSec)) {{
        boxTpsSub.textContent = '首字延迟 ' + m.ttftSec.toFixed(2) + 's';
        boxTpsSub.style.color = m.ttftSec >= 25
          ? '#f87171'
          : m.ttftSec >= 12
            ? '#fbbf24'
            : m.ttftSec < 5
              ? '#6ee7b7'
              : 'rgba(164, 172, 190, 0.85)';
      }} else {{
        boxTpsSub.textContent = '首字延迟 —';
        boxTpsSub.style.color = 'rgba(164, 172, 190, 0.72)';
      }}
      if (m && typeof m.cacheHitPct === 'number' && Number.isFinite(m.cacheHitPct)) {{
        boxCacheV.textContent = m.cacheHitPct.toFixed(1) + '%';
        boxCacheV.style.color = m.cacheHitPct >= 80 ? '#4ade80' : '#93c5fd';
      }} else {{
        boxCacheV.textContent = '—';
        boxCacheV.style.color = '';
      }}
      if (m && typeof m.lastTurnCacheHitPct === 'number' && Number.isFinite(m.lastTurnCacheHitPct)) {{
        boxCacheSub.textContent = '最近一轮 ' + m.lastTurnCacheHitPct.toFixed(1) + '%';
        boxCacheSub.style.color = m.lastTurnCacheHitPct < 50 ? '#fbbf24' : 'rgba(164, 172, 190, 0.85)';
      }} else {{
        boxCacheSub.textContent = '最近一轮 —';
        boxCacheSub.style.color = 'rgba(164, 172, 190, 0.72)';
      }}
      if (m && typeof m.ctxPct === 'number' && Number.isFinite(m.ctxPct)) {{
        const pct = Math.max(0, Math.min(100, m.ctxPct));
        const color = pct >= 80 ? '#f87171' : pct >= 50 ? '#fbbf24' : '#7dd3fc';
        const detail = (typeof m.ctxUsed === 'number' && typeof m.ctxMax === 'number')
          ? (formatCompactK(m.ctxUsed) + ' / ' + formatCompactK(m.ctxMax) + ' (' + pct.toFixed(0) + '%)')
          : (pct.toFixed(0) + '%');
        popCtxVal.textContent = detail;
        popCtxVal.style.color = color;
        popFill.style.width = pct.toFixed(1) + '%';
        popFill.style.background = color;
      }} else {{
        popCtxVal.textContent = '暂无数据';
        popCtxVal.style.color = '';
        popFill.style.width = '0%';
      }}
    }}
  }}

  function isMetricsHostOnline() {{
    return lastMetricsSyncAt > 0 && (Date.now() - lastMetricsSyncAt) <= METRICS_HOST_OFFLINE_MS;
  }}

  function renderHud() {{
    if (!ensureDockMounted()) return;

    // 1. 更新遥测微胶囊（速度 · 缓存 · 上下文环）— 仅在工具箱在线且当前会话存在真实用量数据时显示，绝不展示「暂无用量数据」
    const hostOnline = isMetricsHostOnline();
    const m = hostOnline ? getCurrentMetrics() : null;
    const hasTps = !!(m && typeof m.tps === 'number' && Number.isFinite(m.tps));
    const hasCache = !!(m && typeof m.cacheHitPct === 'number' && Number.isFinite(m.cacheHitPct));
    const hasCtx = !!(m && typeof m.ctxPct === 'number' && Number.isFinite(m.ctxPct));
    const hasAnyMetric = hasTps || hasCache || hasCtx;
    const showMetrics = !!state.cfg.showMetricsBar && hostOnline && hasAnyMetric;
    dock.setAttribute('data-agyt-host-online', hostOnline ? '1' : '0');
    dock.setAttribute('data-agyt-metrics-enabled', state.cfg.showMetricsBar ? '1' : '0');
    metricsPill.style.display = showMetrics ? 'inline-flex' : 'none';
    metricsEmpty.style.display = 'none';

    if (showMetrics) {{
      tpsChip.style.display = hasTps ? 'inline-flex' : 'none';
      if (hasTps) {{
        tpsText.textContent = m.tps.toFixed(0) + ' t/s';
        tpsText.style.color = m.tps >= 100 ? '#34d399' : m.tps < 30 ? '#fbbf24' : 'rgba(226, 232, 240, 0.94)';
      }}

      cacheChip.style.display = hasCache ? 'inline-flex' : 'none';
      if (hasCache) {{
        cacheText.textContent = m.cacheHitPct.toFixed(0) + '%';
        cacheChip.style.color = m.cacheHitPct >= 80 ? 'rgba(74, 222, 128, 0.92)' : 'rgba(147, 197, 253, 0.92)';
      }}

      ctxChip.style.display = hasCtx ? 'inline-flex' : 'none';
      if (hasCtx) {{
        const pct = Math.max(0, Math.min(100, m.ctxPct));
        const ctxColor = pct >= 80 ? '#f87171' : pct >= 50 ? '#fbbf24' : '#7dd3fc';
        ringArc.setAttribute('stroke', ctxColor);
        ringArc.setAttribute('stroke-dashoffset', (RING_C * (1 - pct / 100)).toFixed(2));
        ctxText.textContent = pct.toFixed(0) + '%';
        ctxText.style.color = pct >= 50 ? ctxColor : 'rgba(206, 210, 222, 0.88)';
      }}

      sep1.style.display = (hasTps && (hasCache || hasCtx)) ? 'inline-block' : 'none';
      sep2.style.display = (hasCache && hasCtx) ? 'inline-block' : 'none';
    }} else if (hoverOpen || pinnedOpen) {{
      pinnedOpen = false;
      hoverOpen = false;
      syncPopoverState();
    }}

    // 2. 更新底栏防卡死守护状态 — 彻底独立：关闭防卡死时直接隐藏，绝不显示「已暂停」
    if (!state.cfg.watchdogEnabled) {{
      metricsWdDot.style.display = 'none';
      wdPill.style.display = 'none';
      sbAlertPill.style.display = 'none';
      sbAlertBanner.style.display = 'none';
      if (!showMetrics) {{
        dock.style.display = 'none';
        pinnedOpen = false;
        hoverOpen = false;
        syncPopoverState();
      }} else {{
        dock.style.display = 'inline-flex';
      }}
      if (hoverOpen || pinnedOpen) {{
        renderPopover();
        positionPopover();
      }}
      return;
    }}

    const cs = getCurConvState();
    dock.style.display = 'inline-flex';
    wdPill.classList.remove('is-paused', 'is-warn', 'is-danger');
    dot.classList.remove('pulse');
    metricsWdDot.classList.remove('pulse');
    btn.style.display = 'none';

    const needUrgentPill =
      !showMetrics ||
      state.recovering ||
      state.countdownLeft > 0 ||
      cs.circuitBroken ||
      state.noticeUntil > Date.now();
    // 有指标胶囊且处于常规状态时，直接把守护状态浓缩为指标胶囊左端圆点 + 悬浮卡底栏开关，告别多余胶囊
    wdPill.style.display = needUrgentPill ? 'inline-flex' : 'none';
    metricsWdDot.style.display = showMetrics ? 'inline-block' : 'none';

    let wdColor = '#34d399';
    let wdShadow = '0 0 6px rgba(52, 211, 153, 0.48)';
    let wdPulse = false;

    if (state.localPaused) {{
      wdPill.classList.add('is-paused');
      wdColor = '#71717a';
      wdShadow = 'none';
      textSpan.textContent = '已暂停';
    }} else if (state.recovering) {{
      wdPulse = true;
      wdColor = '#38bdf8';
      wdShadow = '0 0 8px rgba(56, 189, 248, 0.7)';
      textSpan.textContent = '恢复中...';
    }} else if (state.countdownLeft > 0) {{
      wdPill.classList.add('is-warn');
      wdPulse = true;
      wdColor = '#f59e0b';
      wdShadow = '0 0 8px rgba(245, 158, 11, 0.75)';
      const tgtTag = state.countdownTarget && state.countdownTarget.convId ? ('[' + state.countdownTarget.convId.slice(0, 6) + '] ') : '';
      textSpan.textContent = (state.cfg.watchdogNewChat && cs.taskRetryCount >= state.cfg.watchdogMaxRetriesPerTask ? '新对话接手 ' : state.countdownMode === 'retry-btn' ? '重试 ' : '恢复 ') + tgtTag + state.countdownLeft + 's';
      btn.textContent = '取消';
      btn.style.display = 'inline-block';
    }} else if (cs.circuitBroken) {{
      wdPill.classList.add('is-danger');
      wdColor = '#ef4444';
      wdShadow = '0 0 8px rgba(239, 68, 68, 0.65)';
      textSpan.textContent = '已熔断';
      btn.textContent = state.cfg.watchdogNewChat && cs.handoffRetryTurn != null ? '重试交接' : '重置';
      btn.style.display = 'inline-block';
    }} else if (state.noticeUntil > Date.now()) {{
      wdColor = '#34d399';
      wdShadow = '0 0 6px rgba(52, 211, 153, 0.55)';
      textSpan.textContent = state.noticeText;
    }} else if (state.running) {{
      if (isToolRunning()) {{
        const toolSec = cs.toolRunningSince ? Math.floor((Date.now() - cs.toolRunningSince) / 1000) : 0;
        wdPulse = true;
        wdColor = '#60a5fa';
        wdShadow = '0 0 7px rgba(96, 165, 250, 0.65)';
        textSpan.textContent = '执行 ' + toolSec + 's';
      }} else {{
        const idle = Math.max(0, Math.floor((Date.now() - cs.lastChangeAt) / 1000));
        const near = idle > state.cfg.watchdogIdleSec * 0.7;
        wdPulse = true;
        wdColor = near ? '#fbbf24' : '#34d399';
        wdShadow = near ? '0 0 7px rgba(251, 191, 36, 0.65)' : '0 0 7px rgba(52, 211, 153, 0.55)';
        textSpan.textContent = idle > 0 ? (idle + '/' + state.cfg.watchdogIdleSec + 's') : '监控中';
      }}
    }} else {{
      textSpan.textContent = '守护';
    }}

    dot.style.background = wdColor;
    dot.style.boxShadow = wdShadow;
    metricsWdDot.style.background = wdColor;
    metricsWdDot.style.boxShadow = wdShadow;
    if (wdPulse) {{
      dot.classList.add('pulse');
      metricsWdDot.classList.add('pulse');
    }}

    // 3. 更新侧栏疑似卡住提醒微胶囊与轻量浮动提示条（只提醒，不误操作当前页）
    const curCid = getCurrentConvId();
    const stalledBg = (state.cfg.watchdogEnabled && state.monitor && Array.isArray(state.monitor.stalledBackground))
      ? state.monitor.stalledBackground.filter(s => s && s.conversationId && s.conversationId !== curCid)
      : [];
    if (state.cfg.watchdogEnabled && stalledBg.length > 0 && !state.localPaused) {{
      const top = stalledBg[0];
      currentSidebarAlertTarget = top;
      sbAlertPill.style.display = 'inline-flex';
      const shortName = (top.title || top.shortId || '').slice(0, 10);
      sbText.textContent = stalledBg.length > 1
        ? ('侧栏 ' + stalledBg.length + ' 条疑似卡住')
        : ('侧栏卡顿: ' + shortName + ' ' + top.idleSec + 's');
      sbAlertPill.title = stalledBg.map(s => '「' + (s.title || s.shortId) + '」(' + s.shortId + ') 已静默 ' + s.idleSec + 's').join('\n');

      const alertKey = top.conversationId + ':' + top.turnUserIdx;
      if (!state.dismissedAlerts[alertKey]) {{
        const extra = stalledBg.length > 1 ? ('（另有 ' + (stalledBg.length - 1) + ' 条侧栏会话疑似卡住）') : '';
        sbAlertMsg.textContent = '侧栏会话「' + (top.title || top.shortId) + '」(' + top.shortId + ') 已静默 ' + top.idleSec + 's，疑似卡住' + extra;
        sbAlertBanner.style.display = 'flex';
      }} else {{
        sbAlertBanner.style.display = 'none';
      }}
    }} else {{
      currentSidebarAlertTarget = null;
      sbAlertPill.style.display = 'none';
      sbAlertBanner.style.display = 'none';
    }}

    if (hoverOpen || pinnedOpen) {{
      renderPopover();
      positionPopover();
    }}
  }}

  function setLocalPaused(paused) {{
    state.localPaused = !!paused;
    if (state.localPaused) {{
      cancelCountdown(false);
    }}
    claimToolkitOwner();
    renderHud();
  }}

  function handleWatchdogPrimaryAction() {{
    const cs = getCurConvState();
    if (state.countdownLeft > 0) cancelCountdown(true);
    else if (cs.circuitBroken) {{
      if (state.cfg.watchdogNewChat && cs.handoffRetryTurn != null && state.workspace?.turn === cs.handoffRetryTurn && state.workspace.idle && !getCancelBtn()) {{
        const target = buildRecoveryTarget('handoff-retry');
        if (target) doRecover('handoff-retry', ++state.recoveryToken, target);
        return;
      }}
      cs.handoffRetryTurn = null;
      cs.circuitBroken = false;
      cs.taskRetryCount = 0;
      cs.expectAutoTurnUntil = 0;
      cs.expectAutoTurnFromIdx = -1;
      resetConvIdleTimer(cs, true);
      renderHud();
    }}
  }}

  wdPill.addEventListener('click', (e) => {{
    if (e.target === btn) return;
    setLocalPaused(!state.localPaused);
  }});
  btn.addEventListener('click', (e) => {{
    e.stopPropagation();
    handleWatchdogPrimaryAction();
  }});

  function destroySelf() {{
    if (state.destroyed) return;
    state.destroyed = true;
    clearInterval(timer);
    cancelCountdown(false);
    document.removeEventListener('mousedown', onDocOutsideClick, true);
    document.removeEventListener('keydown', onDocKeydown, true);
    try {{ restoreAllLocalization(); }} catch {{}}
    try {{ clearAllThoughtOverlays(); }} catch {{}}
    try {{ dock.remove(); }} catch {{}}
    try {{ popover.remove(); }} catch {{}}
    try {{ sbAlertBanner.remove(); }} catch {{}}
    try {{ styleEl.remove(); }} catch {{}}
    if (window[OWNER_KEY] && window[OWNER_KEY].instanceId === INSTANCE_ID) {{
      window.__AGY_TOOLKIT_ACTIVE__ = false;
      delete window[OWNER_KEY];
    }}
    if (window[KEY] === api) {{
      delete window[KEY];
    }}
  }}

  const timer = setInterval(() => {{
    // 互斥自毁守卫：若已有新版本或新实例接管，旧实例立刻自毁，彻底杜绝双守护
    if (state.destroyed || window[KEY] !== api || (window[OWNER_KEY] && window[OWNER_KEY].owner === 'toolkit' && window[OWNER_KEY].instanceId && window[OWNER_KEY].instanceId !== INSTANCE_ID)) {{
      destroySelf();
      return;
    }}
    if (isHostBridgeOnline()) claimToolkitOwner();
    else revokeWatchdogHost();
    const curCid = getCurrentConvId();
    const cs = getOrCreateConvState(curCid);
    if (location.href !== state.lastUrl) {{
      state.lastUrl = location.href;
      // 切换页面时立刻取消旧会话的任何倒计时（绝不误操作新会话），但绝不清空各会话独立计时器！
      if (state.countdownTimer || state.countdownLeft > 0) {{
        cancelCountdown(false);
      }}
      // 切页后 3.5s 内作为 DOM 渲染/汉化/翻译基线对齐期，仅更新 lastSig 不重置 lastChangeAt，避免历史消息加载瞬间误清计时
      cs.domSettleUntil = Date.now() + 3500;
      cs.lastSig = getChatSig();
    }}
    applyLocalization();
    scanThoughtPanels();
    const isRun = !!getCancelBtn();
    if (!isWatchdogActive()) {{
      if (state.countdownTimer || state.countdownLeft > 0) cancelCountdown(false);
      state.running = isRun;
      renderHud();
      return;
    }}
    if (!state.cfg.watchdogNewChat && cs.taskRetryCount >= state.cfg.watchdogMaxRetriesPerTask) cs.circuitBroken = true;
    if (!isToolkitOwner() || state.recovering || state.countdownLeft > 0 || cs.circuitBroken) {{
      state.running = isRun;
      renderHud();
      return;
    }}
    if (!isRun) {{
      const rb = findRetryBtn();
      if (rb) {{
        state.running = false;
        if (Date.now() >= (cs.retryBtnCooldownUntil || 0)) {{
          const tgt = buildRecoveryTarget('retry-btn');
          if (tgt) startCountdown('retry-btn', tgt);
        }} else {{
          renderHud();
        }}
        return;
      }}
      cs.retryBtnCooldownUntil = 0;
      state.running = false;
      // 仅当后端未标记该会话仍在运行时才重置本地基准，避免切页瞬间渲染延迟误清计时
      const trackedRunning = !!(state.monitor && Array.isArray(state.monitor.sessions) && state.monitor.sessions.some(s => s && s.conversationId === curCid));
      if (!trackedRunning) {{
        cs.lastChangeAt = Date.now();
      }}
      renderHud();
      return;
    }}
    const sig = getChatSig();
    if (!state.running) {{
      state.running = true;
      cs.lastSig = sig;
      // 若该会话已有跨页保留的后端/本地计时，切回来时不清空 lastChangeAt（同时避开尚未确认本地取消重置的过期快照）
      const tracked = state.monitor && Array.isArray(state.monitor.sessions) && state.monitor.sessions.find(s => s && s.conversationId === curCid);
      if (tracked && typeof tracked.idleSec === 'number') {{
        const hasPendingLocalReset = (cs.timerResetSeq || 0) > (typeof tracked.ackedTimerResetSeq === 'number' ? tracked.ackedTimerResetSeq : 0);
        if (!hasPendingLocalReset) {{
          cs.lastChangeAt = Date.now() - Math.max(0, tracked.idleSec) * 1000;
        }}
      }}
      renderHud();
      return;
    }}
    if (sig && sig !== cs.lastSig) {{
      cs.lastSig = sig;
      if (Date.now() >= (cs.domSettleUntil || 0)) {{
        cs.lastChangeAt = Date.now();
      }}
    }}
    if (isToolRunning()) {{
      if (!cs.toolRunningSince) cs.toolRunningSince = Date.now();
      const toolSec = (Date.now() - cs.toolRunningSince) / 1000;
      if (toolSec < MAX_TOOL_PAUSE_SEC) {{
        cs.lastChangeAt = Date.now();
        renderHud();
        return;
      }}
    }} else {{
      cs.toolRunningSince = 0;
    }}
    if ((Date.now() - cs.lastChangeAt) / 1000 >= state.cfg.watchdogIdleSec) {{
      const tgt = buildRecoveryTarget('stall');
      if (tgt) startCountdown('stall', tgt);
      renderHud();
    }} else {{
      renderHud();
    }}
  }}, 1000);

  syncQuickPhrases(CFG);
  applyTurnProgress(TURN_PROGRESS);
  applyMonitorSnapshot(MONITOR);
  renderHud();
  applyLocalization();
  scanThoughtPanels();
  const api = {{
    version: WATCHDOG_VER,
    instanceId: INSTANCE_ID,
    updateConfig: (next, nextMetrics, nextProgress, nextMonitor, workspace) => {{
      if (next.configVersion < state.lastConfigVersion) return false;
      state.lastConfigVersion = next.configVersion;
      const now = Date.now();
      // 后台页面定时器可能被浏览器节流，补到的心跳也要先作废已过期的恢复操作。
      if (!isHostBridgeOnline()) revokeWatchdogHost();
      lastHostBridgeAt = now;
      lastThoughtBridgeAt = now;
      lastMetricsSyncAt = now;
      state.workspace = workspace;
      const prevLoc = state.cfg.localizeZh;
      const prevThought = state.cfg.translateThoughtZh;
      const nextRemoteWd = !!next.watchdogEnabled;
      // 仅当远端工具箱/托盘实际切换防卡死总开关时重置本地暂停态，避免心跳冲掉用户手动点的暂停
      if (nextRemoteWd !== state.lastRemoteWatchdogEnabled) {{
        state.lastRemoteWatchdogEnabled = nextRemoteWd;
        state.localPaused = false;
      }}
      state.cfg = next;
      if (nextMetrics !== undefined) state.metrics = nextMetrics;
      if (nextProgress !== undefined) applyTurnProgress(nextProgress);
      if (!next.watchdogEnabled) {{
        state.recoveryToken++;
        state.monitor = null;
      }} else if (nextMonitor !== undefined) {{
        applyMonitorSnapshot(nextMonitor);
      }}
      if (!isWatchdogActive()) {{
        cancelCountdown(false);
      }}
      claimToolkitOwner();
      const curDictVer = window.__agyToolkitZhDictVer || '';
      const dictChanged = curDictVer !== state.appliedDictVer;
      if ((prevLoc && !next.localizeZh) || (dictChanged && next.localizeZh)) {{
        restoreAllLocalization();
      }}
      if (next.localizeZh) {{
        applyLocalization();
        state.appliedDictVer = curDictVer;
      }}
      if (prevThought && !next.translateThoughtZh) clearAllThoughtOverlays();
      if (next.translateThoughtZh) scanThoughtPanels();
      syncQuickPhrases(next);
      renderHud();
    }},
    setLocalPaused: (paused) => setLocalPaused(paused),
    markHostOffline: () => {{
      lastMetricsSyncAt = 0;
      lastThoughtBridgeAt = null;
      state.metrics = null;
      pinnedOpen = false;
      hoverOpen = false;
      revokeWatchdogHost();
      syncPopoverState();
      renderHud();
    }},
    getPageWatchdogReport: () => {{
      const cid = getCurrentConvId();
      const cs = getOrCreateConvState(cid);
      return {{
        convId: cid,
        title: getCurrentConvTitle(cid),
        running: !!getCancelBtn(),
        ...getToolActivity(),
        domSig: getChatSig(),
        domSettling: Date.now() < (cs.domSettleUntil || 0),
        localPaused: state.localPaused,
        timerResetSeq: cs.timerResetSeq || 0,
        lastEvent: state.lastEvent,
        sidebarRunning: collectSidebarRunning(),
      }};
    }},
    getWatchdogState: () => {{
      const cid = getCurrentConvId();
      const cs = getOrCreateConvState(cid);
      return {{
        version: WATCHDOG_VER,
        instanceId: INSTANCE_ID,
        owner: window[OWNER_KEY] || null,
        active: isWatchdogActive(),
        remoteEnabled: !!state.cfg.watchdogEnabled,
        showMetricsBar: !!state.cfg.showMetricsBar,
        localPaused: state.localPaused,
        running: state.running,
        toolRunning: isToolRunning(),
        domSettling: Date.now() < (cs.domSettleUntil || 0),
        convId: cid,
        backendConvId: cid,
        backendTurnIdx: cs.lastBackendTurnIdx,
        backendSig: cs.lastBackendSig,
        backendPayloadBytes: cs.turnProgress ? cs.turnProgress.turnPayloadBytes : null,
        backendMaxStepIdx: cs.turnProgress ? cs.turnProgress.maxStepIdx : null,
        lastBackendProgressAt: cs.lastBackendProgressAt,
        idleSec: Math.max(0, Math.floor((Date.now() - cs.lastChangeAt) / 1000)),
        timerResetSeq: cs.timerResetSeq || 0,
        countdownLeft: state.countdownLeft,
        countdownMode: state.countdownMode,
        countdownTarget: state.countdownTarget,
        recovering: state.recovering,
        recoveryToken: state.recoveryToken,
        lastVerifyFailReason: state.lastVerifyFailReason,
        taskRetryCount: cs.taskRetryCount,
        circuitBroken: cs.circuitBroken,
        stalledBackgroundCount: (state.monitor && Array.isArray(state.monitor.stalledBackground)) ? state.monitor.stalledBackground.length : 0,
        sidebarAlertBannerVisible: sbAlertBanner.style.display !== 'none',
        sidebarAlertText: sbAlertMsg.textContent || '',
        dockCount: document.querySelectorAll('#' + DOCK_ID).length,
      }};
    }},
    drainPendingThoughts: () => {{
      lastThoughtBridgeAt = Date.now();
      if (!state.cfg.translateThoughtZh) return [];
      scanThoughtPanels();
      const batch = [];
      const now = Date.now();
      for (const [sig, text] of pendingThoughtQueue.entries()) {{
        pendingThoughtQueue.delete(sig);
        inflightThoughts.set(sig, now);
        batch.push({{ sig, text }});
        if (batch.length >= 8) break;
      }}
      return batch;
    }},
    applyThoughtTranslations: (map, errMap) => {{
      lastThoughtBridgeAt = Date.now();
      let added = false;
      let changed = false;
      const now = Date.now();
      if (map && typeof map === 'object') {{
        for (const [sig, zh] of Object.entries(map)) {{
          inflightThoughts.delete(sig);
          thoughtErrors.delete(sig);
          if (typeof zh === 'string' && zh.trim()) {{
            thoughtCache.set(sig, zh);
            added = true;
            changed = true;
          }}
        }}
      }}
      if (errMap && typeof errMap === 'object') {{
        for (const [sig, err] of Object.entries(errMap)) {{
          inflightThoughts.delete(sig);
          if (!thoughtCache.has(sig)) {{
            thoughtErrors.set(sig, {{ msg: String(err || '翻译请求失败'), at: now }});
            changed = true;
          }}
        }}
      }}
      if (added) persistThoughtCache();
      if (changed) scanThoughtPanels();
    }},
    sendText: (txt) => sendTextToComposer(txt),
    getLastEvent: () => state.lastEvent,
    destroy: () => destroySelf(),
  }};
  window[KEY] = api;
  return 'MOUNTED';
}})()"##
    )
}

const ZH_DICT_VER: &str = "20261204-1";

/// 首次或词典版本升级时向页面下发宿主汉化词典（已加载同版本则直接跳过，零冗余流量）
fn ensure_dict_loaded(ws_url: &str) -> Result<(), String> {
    let check_js = format!(
        "window.__agyToolkitZhDictVer === '{ZH_DICT_VER}' && Boolean(window.__agyToolkitZhDict)"
    );
    let res = eval_cdp(ws_url, &check_js)?;
    if res.pointer("/result/result/value").and_then(|v| v.as_bool()) == Some(true) {
        return Ok(());
    }
    let js = format!(
        "(() => {{ window.__agyToolkitZhDict = {ZH_CN_DICT_JSON}; window.__agyToolkitZhDictVer = '{ZH_DICT_VER}'; return true; }})()"
    );
    eval_cdp(ws_url, &js).map(|_| ())
}

/// 按需注入并同步圣诞光学棱镜主题特效模块（关闭即无损清理所有 DOM/样式/动画循环）
fn sync_christmas_theme(
    ws_url: &str,
    cfg: &EnhancementConfig,
    version: u64,
    metrics: Option<&LiveMetrics>,
    home_summary: Option<&usage::ChristmasHomeSummary>,
) -> Result<(), String> {
    let res = eval_cdp(ws_url, "window.__agyToolkitChristmasTheme?.version || ''")?;
    let loaded_ver = res.pointer("/result/result/value")
        .and_then(|v| v.as_str())
        .unwrap_or_default();

    if !cfg.christmas_theme_enabled {
        if !loaded_ver.is_empty() {
            eval_cdp_config(
                ws_url,
                &christmas_config_script(json!({ "enabled": false }), version),
                version,
            )?;
        }
        return Ok(());
    }

    if loaded_ver != CHRISTMAS_THEME_VER {
        eval_cdp_config(ws_url, CHRISTMAS_THEME_JS, version)?;
    }

    let payload = json!({
        "enabled": cfg.christmas_theme_enabled,
        "preset": cfg.christmas_theme_preset,
        "snowIntensity": cfg.christmas_snow_intensity,
        "opticalPrism": cfg.christmas_optical_prism,
        "fairyLights": cfg.christmas_fairy_lights,
        "contextVial": cfg.christmas_context_vial,
        "homeDashboard": cfg.christmas_home_dashboard,
        "chinese": cfg.localize_zh,
        "metrics": metrics,
        "homeSummary": home_summary,
    });
    eval_cdp_config(ws_url, &christmas_config_script(payload, version), version).map(|_| ())
}

fn christmas_config_script(payload: serde_json::Value, version: u64) -> String {
    let host_session = host_session_id();
    format!(r#"(() => {{
        if (window.__agyToolkitOfflineHost === '{host_session}') return;
        const previous = window.__agyToolkitChristmasConfig;
        if (previous?.host === '{host_session}' && previous.version > {version}) return;
        window.__agyToolkitChristmasConfig = {{ host: '{host_session}', version: {version} }};
        window.__agyToolkitChristmasTheme?.sync?.({payload});
    }})()"#)
}

/// 从已打开的 AGY 页面拉取当前会话与左侧栏的运行态摘要（供后台全会话监控聚合）
fn pull_page_watchdog_report(ws_url: &str, page_url: &str, page_title: &str) -> PageWatchdogReport {
    let fallback_cid = extract_conv_id_from_url(page_url).unwrap_or_default();
    let fallback_title = page_title
        .trim_end_matches(" - Antigravity")
        .split(" - ")
        .next()
        .unwrap_or("")
        .trim()
        .to_string();

    if let Ok(res) = eval_cdp(
        ws_url,
        "(window.__agyToolkitInjectV24 || window.__agyToolkitInjectV23 || window.__agyToolkitInjectV22 || window.__agyToolkitInjectV21 || window.__agyToolkitInjectV20 || window.__agyToolkitInjectV19 || window.__agyToolkitInjectV18 || window.__agyToolkitInjectV16 || window.__agyToolkitInjectV15)?.getPageWatchdogReport?.() || null",
    ) {
        if let Some(val) = res.pointer("/result/result/value") {
            if !val.is_null() {
                if let Ok(mut rep) = serde_json::from_value::<PageWatchdogReport>(val.clone()) {
                    if rep.conv_id.is_empty() {
                        rep.conv_id = fallback_cid;
                    }
                    if rep.title.trim().is_empty() {
                        rep.title = fallback_title;
                    }
                    return rep;
                }
            }
        }
    }

    PageWatchdogReport {
        conv_id: fallback_cid,
        title: fallback_title,
        ..Default::default()
    }
}

/// 退出 AgyToolkit 前向本地 Antigravity 页面发送离线信号，立刻隐藏用量胶囊与空雪景瓶（强杀时由前端心跳超时自动兜底）
pub fn notify_host_offline() {
    HOST_EXITING.store(true, Ordering::SeqCst);
    let deadline = Instant::now() + HOST_OFFLINE_TIMEOUT;
    let (finished, wait) = std::sync::mpsc::channel::<()>();
    // 总时限也覆盖读取 DevToolsActivePort 和发现窗口，退出流程只等待剩余时间。
    let _ = std::thread::Builder::new().spawn(move || {
        if let Ok((_, pages)) = find_hub_pages() {
            notify_pages_offline(pages, deadline);
        }
        let _ = finished.send(());
    });
    let _ = wait.recv_timeout(deadline.saturating_duration_since(Instant::now()));
}

fn notify_pages_offline(pages: Vec<HubPage>, deadline: Instant) {
    let host_session = host_session_id();
    let js = format!(r#"(() => {{
        const session = '{host_session}';
        window.__agyToolkitOfflineHost = session;
        if (window.__agyToolkitHostSession && window.__agyToolkitHostSession !== session) return;
        try {{ window.__agyToolkitInjectV24?.markHostOffline?.(); }}
        finally {{ window.__agyToolkitChristmasTheme?.markHostOffline?.(); }}
    }})()"#);
    // 所有窗口共享同一截止时间并行通知，单个卡死窗口不会耗尽其他窗口的机会。
    std::thread::scope(|scope| {
        for page in pages {
            let js = &js;
            let _ = std::thread::Builder::new().spawn_scoped(scope, move || {
                let _ = eval_cdp_until(&page.ws_url, js, deadline);
            });
        }
    });
}

#[cfg(test)]
mod cdp_tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};

    #[test]
    fn page_config_serializes_only_allowed_fields() {
        let cfg = EnhancementConfig::default();
        let value = serde_json::to_value(PageEnhancementConfig::new(&cfg, 12)).unwrap();
        let keys = value.as_object().unwrap();
        for key in [
            "localizeZh", "translateThoughtZh", "showMetricsBar", "watchdogEnabled",
            "watchdogNewChat", "watchdogIdleSec", "watchdogCountdownSec",
            "watchdogMaxRetriesPerTask", "quickPhrasesEnabled", "quickPhrases", "configVersion",
        ] {
            assert!(keys.contains_key(key), "{key}");
        }
        assert_eq!(keys.len(), 11);
        assert_eq!(value["configVersion"], 12);
        for key in ["proxyUrl", "customOpenApps", "minimizeToTray", "codexReviewEntry"] {
            assert!(!keys.contains_key(key), "{key}");
        }
    }

    #[test]
    fn old_config_version_skips_eval_and_conversation_pages_skip_home_cache() {
        assert!(config_is_current(CONFIG_VERSION.load(Ordering::SeqCst)));
        let error = eval_cdp_config("无效地址", "42", 0).unwrap_err();
        assert!(error.contains("快照已失效"));
        assert!(is_home_page("https://127.0.0.1:8888/?project=a"));
        assert!(!is_home_page("https://127.0.0.1:8888/c/abc?project=a"));
        assert!(!is_home_page("https://127.0.0.1:8888/settings"));
    }

    #[test]
    fn validates_loopback_ws_without_resolving_remote_hosts() {
        for url in ["ws://localhost:3000/a", "ws://127.0.0.1:3000/a", "ws://[::1]:3000/a"] {
            assert!(validate_loopback_cdp_ws(url).is_ok(), "{url}");
        }
        for url in [
            "wss://127.0.0.1/a", "ws://192.0.2.1/a", "ws://example.invalid/a",
            "ws://localhost:0/a", "ws://user@localhost/a",
        ] {
            assert!(validate_loopback_cdp_ws(url).is_err(), "{url}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn loopback_listener_owned_by_toolkit_cannot_be_a_file_bridge() {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        assert!(verify_cdp_port_owner(socket.local_addr().unwrap().port(), None).is_err());
    }

    #[test]
    fn file_binding_requires_both_isolated_context_and_connection_nonce() {
        let event = |context_id, nonce: Option<&str>| {
            let mut payload = json!({ "id": 1, "action": "reveal", "path": "README.md" });
            if let Some(nonce) = nonce {
                payload["nonce"] = json!(nonce);
            }
            json!({
                "method": "Runtime.bindingCalled",
                "params": {
                    "name": "__agyToolkitFileAction", "executionContextId": context_id,
                    "payload": payload.to_string(),
                },
            })
        };
        assert!(authorized_file_request(&event(20, Some("有效")), 21, "有效").is_none());
        assert!(authorized_file_request(&event(21, None), 21, "有效").is_none());
        assert!(authorized_file_request(&event(21, Some("旧连接")), 21, "有效").is_none());
        let req = authorized_file_request(&event(21, Some("有效")), 21, "有效").unwrap();
        assert_eq!(req.path, "README.md");
    }

    fn test_endpoint(serve: impl FnOnce(TcpStream) + Send + 'static) -> (HubPage, JoinHandle<()>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let page = HubPage {
            ws_url: format!("ws://{}/test", listener.local_addr().unwrap()),
            title: String::new(),
            url: String::new(),
        };
        let worker = thread::spawn(move || {
            let (tcp, _) = listener.accept().unwrap();
            tcp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            tcp.set_write_timeout(Some(Duration::from_secs(2))).unwrap();
            serve(tcp);
        });
        (page, worker)
    }

    #[test]
    fn eval_deadline_bounds_hung_handshake_and_hung_response() {
        for handshake in [false, true] {
            let (page, server) = test_endpoint(move |mut tcp| {
                if handshake {
                    let mut ws = tungstenite::accept(tcp).unwrap();
                    ws.read().unwrap();
                    let _ = ws.read();
                } else {
                    // 让 TCP 连接保持打开，但不响应 WebSocket 握手。
                    let _ = tcp.read_to_end(&mut Vec::new());
                }
            });
            let started = Instant::now();
            let err = eval_cdp_until(&page.ws_url, "42", started + Duration::from_millis(200))
                .unwrap_err();
            assert!(err.contains(if handshake { "读取 CDP 响应失败" } else { "WebSocket 握手失败" }), "{err}");
            assert!(started.elapsed() < Duration::from_secs(1));
            server.join().unwrap();
        }
    }

    #[test]
    fn eval_reports_protocol_errors_and_script_exceptions() {
        for (response, expected) in [
            (json!({"id": 1, "error": {"message": "unknown method"}}), "CDP 返回错误"),
            (json!({"id": 1, "result": {"exceptionDetails": {"text": "Uncaught"}}}), "CDP 脚本执行异常"),
        ] {
            let (page, server) = test_endpoint(move |tcp| {
                let mut ws = tungstenite::accept(tcp).unwrap();
                ws.read().unwrap();
                ws.send(Message::Text(response.to_string())).unwrap();
            });
            let err = eval_cdp_until(&page.ws_url, "42", Instant::now() + CDP_EVAL_TIMEOUT).unwrap_err();
            assert!(err.contains(expected), "{err}");
            server.join().unwrap();
        }
    }

    #[test]
    fn offline_notification_reaches_other_pages_under_a_shared_deadline() {
        let (hung, hung_server) = test_endpoint(|mut tcp| {
            let _ = tcp.read_to_end(&mut Vec::new());
        });
        let (live, live_server) = test_endpoint(|tcp| {
            let mut ws = tungstenite::accept(tcp).unwrap();
            let request = ws.read().unwrap().into_text().unwrap();
            assert!(request.contains("markHostOffline"));
            ws.send(Message::Text(json!({"id": 1, "result": {}}).to_string())).unwrap();
        });
        let started = Instant::now();
        notify_pages_offline(vec![hung, live], started + Duration::from_millis(350));
        assert!(started.elapsed() < Duration::from_secs(1));
        hung_server.join().unwrap();
        live_server.join().unwrap();
    }
}

fn is_home_page(url: &str) -> bool {
    let Some((_, address)) = url.split_once("://") else { return false };
    let address = address.split(['?', '#']).next().unwrap_or_default();
    address.split_once('/').is_none_or(|(_, path)| path.is_empty())
}

/// 同步注入增强脚本并执行全会话后台防卡死监控：返回 (最新页面事件, 全会话监控快照, 新增卡顿提醒)
pub fn sync_inject_and_monitor(
    cfg: &EnhancementConfig,
    version: u64,
) -> (Option<String>, WatchdogMonitorSnapshot, Vec<StallAlert>) {
    let pages = find_hub_pages().map(|(_, p)| p).unwrap_or_default();
    let mut reports: Vec<PageWatchdogReport> = Vec::with_capacity(pages.len());
    for page in &pages {
        reports.push(pull_page_watchdog_report(
            &page.ws_url,
            &page.url,
            &page.title,
        ));
    }

    // 即使暂时无打开页面或未启用指标栏，工具箱后台仍按会话 ID 与轮次独立监控所有运行中会话
    let (monitor_snap, new_alerts) = watchdog_monitor::poll_all_running_sessions(cfg, &reports, || config_is_current(version));

    let home_summary = (cfg.christmas_theme_enabled && cfg.christmas_home_dashboard
        && pages.iter().any(|page| is_home_page(&page.url)))
        .then(usage::read_christmas_home_summary)
        .flatten();
    let need_metrics =
        cfg.show_metrics_bar || (cfg.christmas_theme_enabled && cfg.christmas_context_vial);

    let mut latest_event: Option<String> = None;
    for page in pages {
        if !config_is_current(version) {
            break;
        }
        if cfg.localize_zh {
            let _ = ensure_dict_loaded(&page.ws_url);
        }
        let conv_id = extract_conv_id_from_url(&page.url);
        let metrics = if need_metrics {
            conv_id.as_deref().and_then(usage::read_live_metrics)
        } else {
            None
        };
        let _ = sync_christmas_theme(
            &page.ws_url,
            cfg,
            version,
            metrics.as_ref(),
            home_summary.as_ref().filter(|_| is_home_page(&page.url)),
        );
        // 按当前会话 ID 与当前轮次只读检查后台进度，完全独立于 show_metrics_bar
        let turn_progress = if cfg.watchdog_enabled {
            conv_id.as_deref().and_then(usage::read_turn_progress)
        } else {
            None
        };
        let js = build_unified_inject_js(
            cfg,
            version,
            metrics.as_ref(),
            turn_progress.as_ref(),
            Some(&monitor_snap),
            conv_id.as_deref(),
        );
        if let Ok(res) = eval_cdp_config(&page.ws_url, &js, version) {
            if let Some(val) = res.pointer("/result/result/value").and_then(|v| v.as_str()) {
                if val != "MOUNTED" && val != "UPDATED" && !val.trim().is_empty() {
                    latest_event = Some(val.to_string());
                }
            }
        }
    }
    (latest_event, monitor_snap, new_alerts)
}

/// 同步注入/更新统一增强脚本到当前所有 Antigravity 聊天页面
pub fn sync_inject_enhancements(cfg: &EnhancementConfig, version: u64) -> Result<String, String> {
    let (_, pages) = find_hub_pages()?;
    let monitor_snap = cfg.watchdog_enabled.then(watchdog_monitor::get_latest_snapshot);
    let home_summary = (cfg.christmas_theme_enabled && cfg.christmas_home_dashboard
        && pages.iter().any(|page| is_home_page(&page.url)))
        .then(usage::read_christmas_home_summary)
        .flatten();
    let need_metrics =
        cfg.show_metrics_bar || (cfg.christmas_theme_enabled && cfg.christmas_context_vial);
    let mut mounted = 0;
    for page in pages {
        if !config_is_current(version) {
            break;
        }
        let dict_synced = !cfg.localize_zh || ensure_dict_loaded(&page.ws_url).is_ok();
        let conv_id = extract_conv_id_from_url(&page.url);
        let metrics = if need_metrics {
            conv_id.as_deref().and_then(usage::read_live_metrics)
        } else {
            None
        };
        let theme_synced = sync_christmas_theme(
            &page.ws_url,
            cfg,
            version,
            metrics.as_ref(),
            home_summary.as_ref().filter(|_| is_home_page(&page.url)),
        ).is_ok();
        let turn_progress = if cfg.watchdog_enabled {
            conv_id.as_deref().and_then(usage::read_turn_progress)
        } else {
            None
        };
        let js = build_unified_inject_js(
            cfg,
            version,
            metrics.as_ref(),
            turn_progress.as_ref(),
            monitor_snap.as_ref(),
            conv_id.as_deref(),
        );
        if eval_cdp_config(&page.ws_url, &js, version).is_ok() && dict_synced && theme_synced {
            mounted += 1;
        }
    }
    Ok(format!("已向 {mounted} 个本地 Antigravity 窗口同步增强配置"))
}

type CdpSocket = WebSocket<CdpDeadlineStream>;

fn bridge_command(
    socket: &mut CdpSocket,
    id: &mut u64,
    method: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    *id += 1;
    socket.get_mut().deadline = Instant::now() + CDP_EVAL_TIMEOUT;
    let cmd = json!({ "id": *id, "method": method, "params": params });
    socket.send(Message::Text(cmd.to_string())).map_err(|e| e.to_string())?;
    loop {
        let msg = socket.read().map_err(|e| e.to_string())?;
        let Message::Text(txt) = msg else { continue };
        let Ok(response) = serde_json::from_str::<serde_json::Value>(&txt) else { continue };
        if response.get("id").and_then(|n| n.as_u64()) != Some(*id) {
            // 初始化过程丢弃调用事件，防止隔离环境就绪之前触发操作。
            continue;
        }
        if let Some(err) = response.get("error").or_else(|| response.pointer("/result/exceptionDetails")) {
            return Err(format!("文件桥接 CDP 指令 {method} 失败: {err}"));
        }
        return Ok(response);
    }
}

fn authorized_file_request(
    event: &serde_json::Value,
    context_id: u64,
    nonce: &str,
) -> Option<FileActionRequest> {
    if event.get("method")?.as_str()? != "Runtime.bindingCalled"
        || event.pointer("/params/name")?.as_str()? != "__agyToolkitFileAction"
        || event.pointer("/params/executionContextId")?.as_u64()? != context_id
    {
        return None;
    }
    #[derive(Deserialize)]
    struct AuthorizedRequest {
        nonce: String,
        #[serde(flatten)]
        action: FileActionRequest,
    }
    let payload = event.pointer("/params/payload")?.as_str()?;
    let request: AuthorizedRequest = serde_json::from_str(payload).ok()?;
    (request.nonce == nonce).then_some(request.action)
}

fn file_menu_apps(custom_apps: &[CustomOpenApp]) -> serde_json::Value {
    let apps: Vec<_> = file_opener::detect_installed_apps(custom_apps)
        .into_iter()
        .map(|app| json!({ "id": app.id, "name": app.name, "icon": app.icon }))
        .collect();
    json!(apps)
}

fn run_file_action_ws_listener(
    ws_url: &str,
    port: u16,
    is_enabled: impl Fn() -> bool,
    get_custom_apps: impl Fn() -> Vec<CustomOpenApp>,
) -> Result<(), String> {
    let mut socket = connect_cdp(ws_url, Instant::now() + CDP_EVAL_TIMEOUT, Some(port))?;
    let mut id = 0;
    bridge_command(&mut socket, &mut id, "Page.enable", json!({}))?;
    bridge_command(&mut socket, &mut id, "Runtime.enable", json!({}))?;
    let tree = bridge_command(&mut socket, &mut id, "Page.getFrameTree", json!({}))?;
    let frame_id = tree.pointer("/result/frameTree/frame/id").and_then(|v| v.as_str())
        .ok_or_else(|| "文件桥接无法确认主帧".to_string())?;
    let context = bridge_command(&mut socket, &mut id, "Page.createIsolatedWorld", json!({
        "frameId": frame_id, "worldName": "AgyToolkitFileMenu",
    }))?;
    let context_id = context.pointer("/result/executionContextId").and_then(|v| v.as_u64())
        .ok_or_else(|| "文件桥接无法确认隔离世界".to_string())?;
    bridge_command(&mut socket, &mut id, "Runtime.addBinding", json!({
        "name": "__agyToolkitFileAction", "executionContextId": context_id,
    }))?;
    bridge_command(&mut socket, &mut id, "Runtime.evaluate", json!({
        "expression": FILE_CONTEXT_METADATA_JS, "returnByValue": true,
    }))?;
    let nonce = uuid::Uuid::new_v4().to_string();
    let mut apps = file_menu_apps(&get_custom_apps());
    let expression = format!(
        "({FILE_CONTEXT_MENU_JS})({}, {apps})",
        json!(nonce)
    );
    bridge_command(&mut socket, &mut id, "Runtime.evaluate", json!({
        "expression": expression, "contextId": context_id,
    }))?;

    let mut next_apps_check = Instant::now() + Duration::from_secs(3);
    loop {
        if HOST_EXITING.load(Ordering::SeqCst) || !is_enabled() {
            let destroyed = bridge_command(&mut socket, &mut id, "Runtime.evaluate", json!({
                "expression": "window.__agyToolkitFileMenu?.destroy?.()", "contextId": context_id,
            }));
            let _ = bridge_command(&mut socket, &mut id, "Runtime.evaluate", json!({
                "expression": "window.__agyToolkitFileMetadata?.()",
            }));
            return destroyed.map(|_| ());
        }
        if Instant::now() >= next_apps_check {
            let next_apps = file_menu_apps(&get_custom_apps());
            if apps != next_apps {
                id += 1;
                let cmd = json!({
                    "id": id, "method": "Runtime.evaluate",
                    "params": {
                        "expression": format!("window.__agyToolkitFileMenu?.sync?.(true, {next_apps})"),
                        "contextId": context_id,
                    },
                });
                socket.get_mut().deadline = Instant::now() + CDP_EVAL_TIMEOUT;
                socket.send(Message::Text(cmd.to_string())).map_err(|e| e.to_string())?;
                apps = next_apps;
            }
            next_apps_check = Instant::now() + Duration::from_secs(3);
        }
        socket.get_mut().deadline = Instant::now() + Duration::from_millis(500);
        let txt = match socket.read() {
            Ok(Message::Text(txt)) => txt,
            Ok(Message::Close(_)) => return Ok(()),
            Ok(_) => continue,
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => continue,
            Err(e) => return Err(e.to_string()),
        };
        let Ok(event) = serde_json::from_str::<serde_json::Value>(&txt) else { continue };
        match event.get("method").and_then(|v| v.as_str()) {
            Some("Runtime.executionContextsCleared") => return Ok(()),
            Some("Runtime.executionContextDestroyed")
                if event.pointer("/params/executionContextId").and_then(|v| v.as_u64())
                    == Some(context_id) => return Ok(()),
            Some("Page.frameNavigated")
                if event.pointer("/params/frame/id").and_then(|v| v.as_str()) == Some(frame_id)
                    => return Ok(()),
            _ => {}
        }
        if let Some(req) = authorized_file_request(&event, context_id, &nonce) {
            if !is_enabled() || HOST_EXITING.load(Ordering::SeqCst) {
                continue;
            }
            let req_id = req.id.unwrap_or(0);
            let response = file_opener::execute_file_action(&req, &get_custom_apps());
            let expression = format!(
                "window.__agyToolkitFileMenu?.onActionResult?.({req_id}, {})", json!(response)
            );
            id += 1;
            let cmd = json!({
                "id": id, "method": "Runtime.evaluate",
                "params": { "expression": expression, "contextId": context_id },
            });
            socket.get_mut().deadline = Instant::now() + CDP_EVAL_TIMEOUT;
            socket.send(Message::Text(cmd.to_string())).map_err(|e| e.to_string())?;
        }
    }
}

/// 后台维护专属隔离世界，主帧导航后由下一次发现重建通道。
pub fn run_file_action_bridge_supervisor<FE, FA>(is_enabled: FE, get_custom_apps: FA)
where
    FE: Fn() -> bool + Send + Sync + 'static,
    FA: Fn() -> Vec<CustomOpenApp> + Send + Sync + 'static,
{
    let is_enabled = Arc::new(is_enabled);
    let active_set: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
    let custom_apps = Arc::new(get_custom_apps);

    while !HOST_EXITING.load(Ordering::SeqCst) {
        if is_enabled() {
            if let Ok((port, pages)) = find_hub_pages() {
                for page in pages {
                    let should_spawn = active_set
                        .lock()
                        .map(|mut set| set.insert(page.ws_url.clone()))
                        .unwrap_or(false);
                    if should_spawn {
                        let is_enabled = Arc::clone(&is_enabled);
                        let active_set = Arc::clone(&active_set);
                        let custom_apps = Arc::clone(&custom_apps);
                        std::thread::spawn(move || {
                            let _ = run_file_action_ws_listener(
                                &page.ws_url, port, || is_enabled(), || custom_apps(),
                            );
                            if let Ok(mut set) = active_set.lock() {
                                set.remove(&page.ws_url);
                            }
                        });
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// 纯 CDP 桥接处理页面中待翻译的思考过程块（100% 绕过页面 CSP/CORS，支持批量翻译、多端点降级与错误回传）
pub fn process_pending_thought_translations(proxy_url: Option<&str>) -> Result<(), String> {
    let (_, pages) = find_hub_pages()?;
    for page in pages {
        let Ok(res) = eval_cdp(
            &page.ws_url,
            "(window.__agyToolkitInjectV24 || window.__agyToolkitInjectV23 || window.__agyToolkitInjectV22)?.drainPendingThoughts?.() || []",
        ) else {
            continue;
        };
        let Some(items) = res.pointer("/result/result/value").and_then(|v| v.as_array()) else {
            continue;
        };
        if items.is_empty() {
            continue;
        }
        let mut req_items: Vec<(String, String)> = Vec::with_capacity(items.len());
        for item in items {
            let sig = item.get("sig").and_then(|v| v.as_str()).unwrap_or("");
            let text = item.get("text").and_then(|v| v.as_str()).unwrap_or("");
            if sig.is_empty() || text.is_empty() {
                continue;
            }
            req_items.push((sig.to_string(), text.to_string()));
        }
        if req_items.is_empty() {
            continue;
        }
        let batch_res = translate::translate_thoughts_batch(&req_items, proxy_url);
        if !batch_res.translations.is_empty() || !batch_res.errors.is_empty() {
            let map_json = serde_json::to_string(&batch_res.translations)
                .unwrap_or_else(|_| "{}".to_string());
            let err_json =
                serde_json::to_string(&batch_res.errors).unwrap_or_else(|_| "{}".to_string());
            let apply_js = format!(
                "(window.__agyToolkitInjectV24 || window.__agyToolkitInjectV23 || window.__agyToolkitInjectV22)?.applyThoughtTranslations?.({map_json}, {err_json})"
            );
            let _ = eval_cdp(&page.ws_url, &apply_js);
        }
    }
    Ok(())
}

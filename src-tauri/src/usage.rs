use crate::models::{HourlyBucket, ModelPrice, UsageCallRecord, UsageDashboard};
use chrono::{DateTime, Duration as ChronoDuration, Local, NaiveDate, TimeZone, Timelike};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

fn user_home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    if let Some(home) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(home));
    }
    directories::UserDirs::new().map(|u| u.home_dir().to_path_buf())
}

fn antigravity_home_dir() -> Option<PathBuf> {
    let home = user_home_dir()?;
    let dir = home.join(".gemini").join("antigravity");
    if dir.exists() {
        Some(dir)
    } else {
        None
    }
}

fn conversations_dir() -> Option<PathBuf> {
    let dir = antigravity_home_dir()?.join("conversations");
    if dir.exists() {
        Some(dir)
    } else {
        None
    }
}

fn codex_sessions_dir() -> Option<PathBuf> {
    if let Some(codex_home) = std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
        let dir = PathBuf::from(codex_home).join("sessions");
        if dir.exists() {
            return Some(dir);
        }
    }
    let dir = user_home_dir()?.join(".codex").join("sessions");
    if dir.exists() {
        Some(dir)
    } else {
        None
    }
}

fn bridge_usage_file() -> Option<PathBuf> {
    let base = if let Some(state_dir) =
        std::env::var_os("AGY_CODEX_STATE_DIR").filter(|v| !v.is_empty())
    {
        PathBuf::from(state_dir)
    } else {
        user_home_dir()?.join(".agy-codex-bridge")
    };
    let path = base.join("usage.jsonl");
    if path.is_file() {
        Some(path)
    } else {
        None
    }
}

/// 从本地 conversation_summaries.db 只读提取的运行中顶层会话摘要
#[derive(Debug, Clone)]
pub struct RunningConversationSummary {
    pub conversation_id: String,
    pub title: String,
    pub project_id: String,
}

fn parse_summary_utc_ts_ms(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.timestamp_millis());
    }
    // 兼容 SQLite 格式 "2026-11-27 09:03:03.7265181+00:00"
    let normalized = if trimmed.len() >= 19 && trimmed.as_bytes()[10] == b' ' {
        let mut s = trimmed.to_string();
        s.replace_range(10..11, "T");
        s
    } else {
        trimmed.to_string()
    };
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&normalized) {
        return Some(dt.timestamp_millis());
    }
    chrono::NaiveDateTime::parse_from_str(trimmed.get(..19)?, "%Y-%m-%d %H:%M:%S")
        .ok()
        .map(|naive| naive.and_utc().timestamp_millis())
}

fn parse_summary_utc_ts(raw: &str) -> Option<i64> {
    parse_summary_utc_ts_ms(raw).map(|ms| ms.div_euclid(1000))
}

/// 只读扫描 ~/.gemini/antigravity/conversation_summaries.db，返回当前处于运行态的顶层会话（排除子智能体与超过 6 小时的陈旧残留）
pub fn list_running_conversations() -> Vec<RunningConversationSummary> {
    let Some(home) = antigravity_home_dir() else {
        return Vec::new();
    };
    let db_path = home.join("conversation_summaries.db");
    if !db_path.exists() {
        return Vec::new();
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = Connection::open_with_flags(&db_path, flags) else {
        return Vec::new();
    };
    let _ = conn.busy_timeout(std::time::Duration::from_millis(150));

    let Ok(mut stmt) = conn.prepare(
        "SELECT conversation_id, COALESCE(title, ''), COALESCE(last_modified_time, ''), COALESCE(project_id, '') \
         FROM conversation_summaries \
         WHERE status = 'CASCADE_RUN_STATUS_RUNNING' \
           AND COALESCE(killed, 0) = 0 \
           AND COALESCE(parent_conversation_id, '') = '' \
           AND COALESCE(nesting_depth, 0) = 0 \
         ORDER BY last_modified_time DESC \
         LIMIT 32",
    ) else {
        return Vec::new();
    };

    let now_ts = chrono::Utc::now().timestamp();
    let max_stale_sec: i64 = 6 * 3600;
    let mut out = Vec::new();
    if let Ok(rows) = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
        ))
    }) {
        for (cid, title, lmt, pid) in rows.flatten() {
            if cid.is_empty() {
                continue;
            }
            if let Some(ts) = parse_summary_utc_ts(&lmt) {
                if now_ts - ts > max_stale_sec {
                    continue;
                }
            }
            out.push(RunningConversationSummary {
                conversation_id: cid,
                title: title.trim().to_string(),
                project_id: pid,
            });
        }
    }
    out
}

/// conversation_summaries.db 中单条会话的权威运行状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbConversationStatus {
    /// 数据库明确标记为运行中（CASCADE_RUN_STATUS_RUNNING 且未 killed）
    Running,
    /// 数据库明确标记为已结束/空闲或已终止（非 RUNNING 或 killed != 0）
    Idle,
    /// 未查到该会话记录（如刚创建尚未落库、或 DB 暂时不可读）
    Unknown,
}

/// 按会话 ID 从 conversation_summaries.db 只读查询权威运行状态
pub fn lookup_conversation_run_status(conv_id: &str) -> DbConversationStatus {
    if conv_id.is_empty() {
        return DbConversationStatus::Unknown;
    }
    let Some(home) = antigravity_home_dir() else {
        return DbConversationStatus::Unknown;
    };
    let db_path = home.join("conversation_summaries.db");
    if !db_path.exists() {
        return DbConversationStatus::Unknown;
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = Connection::open_with_flags(&db_path, flags) else {
        return DbConversationStatus::Unknown;
    };
    let _ = conn.busy_timeout(std::time::Duration::from_millis(100));
    let res: Result<(String, i64), _> = conn.query_row(
        "SELECT COALESCE(status, ''), COALESCE(killed, 0) FROM conversation_summaries WHERE conversation_id = ?1",
        [conv_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    );
    match res {
        Ok((status, killed)) => {
            if killed != 0 {
                DbConversationStatus::Idle
            } else if status == "CASCADE_RUN_STATUS_RUNNING" {
                DbConversationStatus::Running
            } else if !status.is_empty() {
                DbConversationStatus::Idle
            } else {
                DbConversationStatus::Unknown
            }
        }
        Err(_) => DbConversationStatus::Unknown,
    }
}

/// The current project and actual working directories can differ between worktrees.
pub fn watchdog_workspace(cid: &str) -> Option<Value> {
    uuid::Uuid::parse_str(cid).ok()?;
    let home = antigravity_home_dir()?;
    let conn = Connection::open_with_flags(home.join("conversation_summaries.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
    let (project, uris, status, killed, turn): (String, String, String, bool, i64) = conn.query_row(
        "SELECT project_id, workspace_uris, status, killed, last_user_input_step_index FROM conversation_summaries WHERE conversation_id = ?1",
        [cid], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
    ).ok()?;
    let mut folders: Vec<String> = serde_json::from_str(&uris).ok()?;
    folders.sort();
    let transcript = home.join("brain").join(cid).join(".system_generated/logs/transcript.jsonl");
    Some(serde_json::json!({
        "id": cid, "project": project, "folders": folders, "turn": turn,
        "idle": killed || status == "CASCADE_RUN_STATUS_IDLE",
        "transcript": transcript.is_file().then_some(transcript)
    }))
}

/// 按会话 ID 从 conversation_summaries.db 只读查询会话标题
pub fn lookup_conversation_title(conv_id: &str) -> Option<String> {
    if conv_id.is_empty() {
        return None;
    }
    let db_path = antigravity_home_dir()?.join("conversation_summaries.db");
    if !db_path.exists() {
        return None;
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(&db_path, flags).ok()?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(100));
    let title: String = conn
        .query_row(
            "SELECT COALESCE(title, '') FROM conversation_summaries WHERE conversation_id = ?1",
            [conv_id],
            |row| row.get(0),
        )
        .ok()?;
    let trimmed = title.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

pub fn latest_usage_mtime() -> Option<String> {
    latest_conversation_db_mtime(&conversations_dir()?).map(|t| {
        let dt: DateTime<Local> = DateTime::from(t);
        dt.format("%Y-%m-%d %H:%M:%S").to_string()
    })
}

fn latest_conversation_db_mtime(dir: &Path) -> Option<SystemTime> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| entry.path().extension().and_then(|s| s.to_str()) == Some("db"))
        .filter_map(|entry| {
            let metadata = fs::metadata(entry.path()).ok()?;
            metadata.is_file().then_some(metadata)?.modified().ok()
        })
        .max()
}

// ===== 轻量只读 Protobuf Wire 解析器 =====

fn read_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut result: u64 = 0;
    let mut shift: u32 = 0;
    while *pos < buf.len() {
        let b = buf[*pos];
        *pos += 1;
        result |= ((b & 0x7f) as u64).checked_shl(shift)?;
        if (b & 0x80) == 0 {
            return Some(result);
        }
        shift += 7;
        if shift > 63 {
            return None;
        }
    }
    None
}

fn skip_field(buf: &[u8], pos: &mut usize, wire: u64) -> Option<()> {
    match wire {
        0 => {
            read_varint(buf, pos)?;
            Some(())
        }
        1 => {
            if let Some(next) = pos.checked_add(8) {
                if next <= buf.len() {
                    *pos = next;
                    return Some(());
                }
            }
            None
        }
        2 => {
            let len = usize::try_from(read_varint(buf, pos)?).ok()?;
            let next = pos.checked_add(len)?;
            if next <= buf.len() {
                *pos = next;
                Some(())
            } else {
                None
            }
        }
        5 => {
            if let Some(next) = pos.checked_add(4) {
                if next <= buf.len() {
                    *pos = next;
                    return Some(());
                }
            }
            None
        }
        _ => None,
    }
}

fn parse_duration_sec(buf: &[u8]) -> Option<f64> {
    let mut pos = 0;
    let mut secs: i64 = 0;
    let mut nanos: i64 = 0;
    while pos < buf.len() {
        let tag = read_varint(buf, &mut pos)?;
        let field = tag >> 3;
        let wire = tag & 7;
        if wire == 0 && field == 1 {
            secs = read_varint(buf, &mut pos)? as i64;
        } else if wire == 0 && field == 2 {
            nanos = read_varint(buf, &mut pos)? as i64;
        } else {
            skip_field(buf, &mut pos, wire)?;
        }
    }
    let val = (secs as f64) + (nanos as f64) / 1e9;
    if val >= 0.0 && val < 86400.0 {
        Some(val)
    } else {
        None
    }
}

fn parse_timestamp_sec(buf: &[u8]) -> Option<i64> {
    let mut pos = 0;
    while pos < buf.len() {
        let tag = read_varint(buf, &mut pos)?;
        let field = tag >> 3;
        let wire = tag & 7;
        if wire == 0 && field == 1 {
            return Some(read_varint(buf, &mut pos)? as i64);
        } else {
            skip_field(buf, &mut pos, wire)?;
        }
    }
    None
}

#[derive(Default, PartialEq, Eq)]
struct ParsedUsage {
    input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
    cache_write_tokens: u64,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveMetrics {
    pub conversation_id: String,
    pub model: String,
    pub tps: Option<f64>,
    /// 最近一轮请求的首字响应延迟（秒，TTFT）
    pub ttft_sec: Option<f64>,
    /// 整个会话累计缓存命中率（%）
    pub cache_hit_pct: Option<f64>,
    /// 最近一轮请求的缓存命中率（%，便于第一时间察觉缓存失效）
    pub last_turn_cache_hit_pct: Option<f64>,
    /// 当前会话累计模型请求次数
    pub session_calls: u64,
    pub ctx_used: Option<u64>,
    pub ctx_max: Option<u64>,
    pub ctx_pct: Option<f64>,
}

/// 当前会话当前轮次的只读后台进度快照（供防卡死独立判定，不依赖指标栏开关、不使用文件 mtime）
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnProgress {
    pub conversation_id: String,
    /// 当前轮起始 USER_INPUT 的 step idx（step_type = 14），若无则为 -1
    pub turn_user_idx: i64,
    /// 当前轮最大 step idx（步骤/工具推进时会增长）
    pub max_step_idx: i64,
    /// 当前轮步骤总数
    pub turn_step_count: i64,
    /// 当前轮所有步骤的 step_payload 字节总和（流式代码生成与回复增长时会增长）
    pub turn_payload_bytes: i64,
    /// 当前轮所有步骤的 metadata 字节总和
    pub turn_meta_bytes: i64,
    /// 当前轮步骤状态加权摘要（捕捉 RUNNING -> DONE 等状态推进）
    pub turn_status_checksum: i64,
    /// 最新步骤类型、状态与载荷长度
    pub latest_step_type: i64,
    pub latest_step_status: i64,
    pub latest_payload_bytes: i64,
    /// 确定性进度指纹：仅在当前会话当前轮有新内容、数据增长或步骤推进时变化
    pub signature: String,
}

fn parse_usage_blob(buf: &[u8]) -> ParsedUsage {
    let mut u = ParsedUsage::default();
    let mut pos = 0;
    while pos < buf.len() {
        let Some(tag) = read_varint(buf, &mut pos) else {
            break;
        };
        let field = tag >> 3;
        let wire = tag & 7;
        if wire == 0 {
            let Some(v) = read_varint(buf, &mut pos) else {
                break;
            };
            match field {
                2 => u.input_tokens = v,
                3 => u.output_tokens = v,
                // 实测验证：field 4 为 cache_write_tokens，field 5 为 cache_read_tokens（field 6 为固定枚举 24）
                4 => u.cache_write_tokens = v,
                5 => u.cache_read_tokens = v,
                _ => {}
            }
        } else if skip_field(buf, &mut pos, wire).is_none() {
            break;
        }
    }
    u
}

fn parse_context_window(buf: &[u8]) -> (Option<u64>, Option<u64>) {
    // field 9 内部 -> field 10 -> (field 1 = ctx_used, field 2 = ctx_max)
    let mut pos = 0;
    while pos < buf.len() {
        let Some(tag) = read_varint(buf, &mut pos) else {
            break;
        };
        let field = tag >> 3;
        let wire = tag & 7;
        if wire == 2 && field == 10 {
            let Some(len) = read_varint(buf, &mut pos).and_then(|n| usize::try_from(n).ok()) else {
                break;
            };
            let Some(end) = pos.checked_add(len) else {
                break;
            };
            if end > buf.len() {
                break;
            }
            let sub = &buf[pos..end];
            let mut spos = 0;
            let mut used = None;
            let mut max_ctx = None;
            while spos < sub.len() {
                let Some(stag) = read_varint(sub, &mut spos) else {
                    break;
                };
                let sf = stag >> 3;
                let sw = stag & 7;
                if sw == 0 {
                    let Some(v) = read_varint(sub, &mut spos) else {
                        break;
                    };
                    match sf {
                        1 => used = Some(v),
                        2 | 4 => max_ctx = Some(v),
                        _ => {}
                    }
                } else if skip_field(sub, &mut spos, sw).is_none() {
                    break;
                }
            }
            return (used, max_ctx);
        } else if skip_field(buf, &mut pos, wire).is_none() {
            break;
        }
    }
    (None, None)
}

struct ParsedGenRecord {
    gen_id: String,
    /// gen_metadata 顶层 field 2：该笔请求生成的 steps.idx 列表，可唯一关联单笔请求原始时间
    step_indices: Vec<i64>,
    model: String,
    usage: ParsedUsage,
    ttft_sec: Option<f64>,
    stream_sec: Option<f64>,
    ctx_used: Option<u64>,
    ctx_max: Option<u64>,
}

fn parse_packed_varints(buf: &[u8]) -> Vec<i64> {
    let mut pos = 0;
    let mut out = Vec::new();
    while pos < buf.len() {
        let Some(v) = read_varint(buf, &mut pos) else {
            break;
        };
        out.push(v as i64);
    }
    out
}

fn parse_chat_model(
    buf: &[u8],
) -> (
    String,
    ParsedUsage,
    Option<f64>,
    Option<f64>,
    Option<u64>,
    Option<u64>,
) {
    let mut pos = 0;
    let mut usage = ParsedUsage::default();
    let mut model_short = String::new();
    let mut model_display = String::new();
    let mut ttft_sec = None;
    let mut stream_sec = None;
    let mut ctx_used = None;
    let mut ctx_max = None;

    while pos < buf.len() {
        let Some(tag) = read_varint(buf, &mut pos) else {
            break;
        };
        let field = tag >> 3;
        let wire = tag & 7;
        if wire == 2 {
            let Some(len) = read_varint(buf, &mut pos).and_then(|n| usize::try_from(n).ok()) else {
                break;
            };
            let Some(end) = pos.checked_add(len) else {
                break;
            };
            if end > buf.len() {
                break;
            }
            let slice = &buf[pos..end];
            pos = end;
            match field {
                4 => usage = parse_usage_blob(slice),
                9 => {
                    let (u, m) = parse_context_window(slice);
                    if u.is_some() {
                        ctx_used = u;
                    }
                    if m.is_some() {
                        ctx_max = m;
                    }
                }
                11 => ttft_sec = parse_duration_sec(slice),
                12 => stream_sec = parse_duration_sec(slice),
                19 => {
                    if let Ok(s) = std::str::from_utf8(slice) {
                        model_short = s.to_string();
                    }
                }
                21 => {
                    if let Ok(s) = std::str::from_utf8(slice) {
                        model_display = s.to_string();
                    }
                }
                _ => {}
            }
        } else if skip_field(buf, &mut pos, wire).is_none() {
            break;
        }
    }

    let model = if !model_display.is_empty() {
        model_display
    } else if !model_short.is_empty() {
        model_short
    } else {
        "Unknown Model".to_string()
    };
    (model, usage, ttft_sec, stream_sec, ctx_used, ctx_max)
}

fn parse_gen_metadata_blob(buf: &[u8]) -> Option<ParsedGenRecord> {
    let mut pos = 0;
    let mut gen_id = String::new();
    let mut step_indices = Vec::new();
    let mut model = String::new();
    let mut usage = ParsedUsage::default();
    let mut ttft_sec = None;
    let mut stream_sec = None;
    let mut ctx_used = None;
    let mut ctx_max = None;
    let mut found_chat = false;

    while pos < buf.len() {
        let tag = read_varint(buf, &mut pos)?;
        let field = tag >> 3;
        let wire = tag & 7;
        if wire == 0 && field == 2 {
            let v = read_varint(buf, &mut pos)?;
            step_indices.push(v as i64);
        } else if wire == 2 {
            let len = usize::try_from(read_varint(buf, &mut pos)?).ok()?;
            let end = pos.checked_add(len)?;
            if end > buf.len() {
                break;
            }
            let slice = &buf[pos..end];
            pos = end;
            match field {
                1 => {
                    // 不设字节大小上限：skip_field 对大字段是 O(1) 指针跳转，避免漏记大上下文请求
                    let (m, u, ttft, st, cu, cm) = parse_chat_model(slice);
                    if u.input_tokens > 0
                        || u.output_tokens > 0
                        || u.cache_read_tokens > 0
                        || u.cache_write_tokens > 0
                    {
                        model = m;
                        usage = u;
                        ttft_sec = ttft;
                        stream_sec = st;
                        ctx_used = cu;
                        ctx_max = cm;
                        found_chat = true;
                    }
                }
                2 => {
                    step_indices.extend(parse_packed_varints(slice));
                }
                4 => {
                    if let Ok(s) = std::str::from_utf8(slice) {
                        gen_id = s.to_string();
                    }
                }
                _ => {}
            }
        } else {
            skip_field(buf, &mut pos, wire)?;
        }
    }

    if found_chat {
        Some(ParsedGenRecord {
            gen_id,
            step_indices,
            model,
            usage,
            ttft_sec,
            stream_sec,
            ctx_used,
            ctx_max,
        })
    } else {
        None
    }
}

struct StepTimeIndex {
    /// steps.idx -> 原始请求时间（优先 created_at field 1，缺失回退 field 6）
    by_step_idx: HashMap<i64, i64>,
    /// generatorId -> 按 steps.idx 升序收集到的最早时间戳（仅当该 gen_id 唯一对应单笔请求时作为降级兜底）
    by_gen_id: HashMap<String, i64>,
}

/// 从 steps 表只读提取 step_idx 与 generatorId 对应的原始时间戳
fn extract_step_time_index(conn: &Connection) -> StepTimeIndex {
    let mut index = StepTimeIndex {
        by_step_idx: HashMap::new(),
        by_gen_id: HashMap::new(),
    };
    let Ok(mut stmt) =
        conn.prepare("SELECT idx, metadata FROM steps WHERE metadata IS NOT NULL ORDER BY idx ASC")
    else {
        return index;
    };
    let Ok(rows) = stmt.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
    }) else {
        return index;
    };
    for (step_idx, blob) in rows.flatten() {
        let mut pos = 0;
        let mut created_ts: Option<i64> = None;
        let mut fallback_ts: Option<i64> = None;
        let mut gen_id: Option<String> = None;
        while pos < blob.len() {
            let Some(tag) = read_varint(&blob, &mut pos) else {
                break;
            };
            let field = tag >> 3;
            let wire = tag & 7;
            if wire == 2 {
                let Some(len) = read_varint(&blob, &mut pos).and_then(|n| usize::try_from(n).ok()) else {
                    break;
                };
                let Some(end) = pos.checked_add(len) else {
                    break;
                };
                if end > blob.len() {
                    break;
                }
                let slice = &blob[pos..end];
                pos = end;
                match field {
                    1 => {
                        if created_ts.is_none() {
                            created_ts = parse_timestamp_sec(slice);
                        }
                    }
                    6 => {
                        if fallback_ts.is_none() {
                            fallback_ts = parse_timestamp_sec(slice);
                        }
                    }
                    12 => {
                        if let Ok(s) = std::str::from_utf8(slice) {
                            gen_id = Some(s.to_string());
                        }
                    }
                    _ => {}
                }
            } else if skip_field(&blob, &mut pos, wire).is_none() {
                break;
            }
        }
        if let Some(t) = created_ts.or(fallback_ts) {
            index.by_step_idx.insert(step_idx, t);
            if let Some(gid) = gen_id {
                index.by_gen_id.entry(gid).or_insert(t);
            }
        }
    }
    index
}

/// 统一全程平均速度口径：输出 token ÷（首字等待时间 + 后续流式输出时长）
fn calc_avg_tps(output_tokens: u64, ttft_sec: Option<f64>, stream_sec: Option<f64>) -> Option<f64> {
    if output_tokens == 0 {
        return None;
    }
    let total_sec = match (ttft_sec, stream_sec) {
        (Some(ttft), Some(stream)) if ttft >= 0.0 && stream >= 0.0 => ttft + stream,
        (None, Some(stream)) if stream > 0.0 => stream,
        (Some(ttft), None) if ttft > 0.0 => ttft,
        _ => return None,
    };
    if total_sec > 0.15 {
        Some((output_tokens as f64) / total_sec)
    } else {
        None
    }
}

/// 为单笔模型请求确定原始时间戳：
/// 1. 优先使用该笔独有的 step_indices（gen_metadata field 2）对应的首个 step 原始时间；
/// 2. 若无 step_indices 且该 gen_id 在本库中唯一对应单笔请求，使用该 gen_id 关联时间；
/// 3. 否则返回 None，明确标记时间无法确认，绝不把共用 gen_id 的最早时间或文件 mtime 冒充为单笔时间。
fn resolve_record_timestamp(
    rec: &ParsedGenRecord,
    step_time_index: &StepTimeIndex,
    step_idx_owners: &HashMap<i64, usize>,
    gen_id_owners: &HashMap<String, usize>,
) -> Option<i64> {
    if !rec.step_indices.is_empty() {
        let mut unique_steps: Vec<i64> = rec
            .step_indices
            .iter()
            .copied()
            .filter(|sid| step_idx_owners.get(sid).copied().unwrap_or(0) == 1)
            .collect();
        unique_steps.sort_unstable();
        unique_steps.dedup();
        for sid in unique_steps {
            if let Some(&ts) = step_time_index.by_step_idx.get(&sid) {
                return Some(ts);
            }
        }
        return None;
    }

    if !rec.gen_id.is_empty() && gen_id_owners.get(&rec.gen_id).copied().unwrap_or(0) == 1 {
        if let Some(&ts) = step_time_index.by_gen_id.get(&rec.gen_id) {
            return Some(ts);
        }
    }

    None
}

fn resolve_price<'a>(model: &str, prices: &'a HashMap<String, ModelPrice>) -> &'a ModelPrice {
    let low = model.to_lowercase();
    if let Some(p) = prices.get(&low) {
        return p;
    }
    // 优先匹配更具体的型号键（按 key 长度倒序，避免无序 HashMap 导致短键抢先匹配）
    let mut keys: Vec<&String> = prices.keys().filter(|k| k.as_str() != "default").collect();
    keys.sort_by(|a, b| b.len().cmp(&a.len()));
    for k in keys {
        if low.contains(&k.to_lowercase()) {
            return &prices[k];
        }
    }
    if low.contains("neon") && low.contains("high") {
        if let Some(p) = prices.get("gemini-4-neon-high") {
            return p;
        }
    }
    if low.contains("neon") {
        if let Some(p) = prices.get("gemini-4-neon") {
            return p;
        }
    }
    if low.contains("flash") {
        if let Some(p) = prices.get("gemini-3.8-flash") {
            return p;
        }
    }
    if low.contains("sonnet") {
        if let Some(p) = prices.get("claude-sonnet") {
            return p;
        }
    }
    if low.contains("opus") {
        if let Some(p) = prices.get("claude-opus") {
            return p;
        }
    }
    static FALLBACK_PRICE: ModelPrice = ModelPrice {
        input_per_million: 2.0,
        output_per_million: 12.0,
        cache_read_per_million: 0.2,
        cache_write_per_million: 2.5,
    };
    prices
        .get("default")
        .or_else(|| prices.values().next())
        .unwrap_or(&FALLBACK_PRICE)
}

fn calc_cost_usd(u: &ParsedUsage, price: &ModelPrice) -> f64 {
    let in_cost = (u.input_tokens as f64 / 1_000_000.0) * price.input_per_million;
    let out_cost = (u.output_tokens as f64 / 1_000_000.0) * price.output_per_million;
    let cache_read_cost =
        (u.cache_read_tokens as f64 / 1_000_000.0) * price.cache_read_per_million;
    let cache_write_cost =
        (u.cache_write_tokens as f64 / 1_000_000.0) * price.cache_write_per_million.max(0.0);
    in_cost + out_cost + cache_read_cost + cache_write_cost
}

/// 只读取指定会话的实时指标：
/// - 缓存命中率同时提供「整个会话累计」与「最近一轮」
/// - 内置按 (db路径, 文件大小, 修改时间) 的内存缓存，避免 5 秒心跳重复全表扫描
pub fn read_live_metrics(conv_id: &str) -> Option<LiveMetrics> {
    read_live_metrics_from_dir(&conversations_dir()?, conv_id)
}

fn read_live_metrics_from_dir(dir: &Path, conv_id: &str) -> Option<LiveMetrics> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (u64, u128, LiveMetrics)>>> = OnceLock::new();

    if conv_id.is_empty()
        || !conv_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let target_db = dir.join(format!("{conv_id}.db"));

    // 检查文件指纹（包含 .db-wal 修改时间，避免 WAL 模式下漏刷新）
    let meta = fs::metadata(&target_db).ok()?;
    let mut fp_len = meta.len();
    let mut fp_mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let wal_path = PathBuf::from(format!("{}-wal", target_db.display()));
    if let Ok(wmeta) = fs::metadata(&wal_path) {
        fp_len = fp_len.wrapping_add(wmeta.len());
        let wm = wmeta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        if wm > fp_mtime {
            fp_mtime = wm;
        }
    }

    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some((clen, cmtime, cached)) = guard.get(&target_db) {
            if *clen == fp_len && *cmtime == fp_mtime {
                return Some(cached.clone());
            }
        }
    }

    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(&target_db, flags).ok()?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(150));

    let mut stmt = conn
        .prepare("SELECT data FROM gen_metadata WHERE data IS NOT NULL ORDER BY idx DESC")
        .ok()?;
    let rows = stmt.query_map([], |row| row.get::<_, Vec<u8>>(0)).ok()?;

    let mut latest_rec: Option<ParsedGenRecord> = None;
    let mut sum_in = 0u64;
    let mut sum_cr = 0u64;
    let mut sum_cw = 0u64;
    let mut session_calls = 0u64;

    for blob in rows.flatten() {
        if let Some(rec) = parse_gen_metadata_blob(&blob) {
            sum_in = sum_in.saturating_add(rec.usage.input_tokens);
            sum_cr = sum_cr.saturating_add(rec.usage.cache_read_tokens);
            sum_cw = sum_cw.saturating_add(rec.usage.cache_write_tokens);
            session_calls += 1;
            if latest_rec.is_none() {
                latest_rec = Some(rec);
            }
        }
    }

    let rec = latest_rec?;
    let tps = calc_avg_tps(rec.usage.output_tokens, rec.ttft_sec, rec.stream_sec);
    let cache_denom = (sum_in + sum_cr + sum_cw) as f64;
    let cache_hit_pct = if cache_denom > 0.0 {
        Some((sum_cr as f64 / cache_denom) * 100.0)
    } else {
        None
    };
    let last_denom = (rec.usage.input_tokens + rec.usage.cache_read_tokens + rec.usage.cache_write_tokens) as f64;
    let last_turn_cache_hit_pct = if last_denom > 0.0 {
        Some((rec.usage.cache_read_tokens as f64 / last_denom) * 100.0)
    } else {
        None
    };
    let ctx_pct = match (rec.ctx_used, rec.ctx_max) {
        (Some(u), Some(m)) if m > 0 => Some(((u as f64) / (m as f64)) * 100.0),
        _ => None,
    };

    let result = LiveMetrics {
        conversation_id: conv_id.to_string(),
        model: rec.model,
        tps,
        ttft_sec: rec.ttft_sec,
        cache_hit_pct,
        last_turn_cache_hit_pct,
        session_calls,
        ctx_used: rec.ctx_used,
        ctx_max: rec.ctx_max,
        ctx_pct,
    };

    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 32 {
            guard.clear();
        }
        guard.insert(target_db, (fp_len, fp_mtime, result.clone()));
    }

    Some(result)
}

fn scan_single_db(
    db_path: &Path,
    since_ts: i64,
    prices: &HashMap<String, ModelPrice>,
) -> Vec<UsageCallRecord> {
    let mut out = Vec::new();
    let fallback_ts = fs::metadata(db_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    // 如果整个数据库文件修改时间早于筛选起点，直接跳过，大幅提速
    if fallback_ts > 0 && fallback_ts < since_ts {
        return out;
    }

    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = Connection::open_with_flags(db_path, flags) else {
        return out;
    };
    let _ = conn.busy_timeout(std::time::Duration::from_millis(200));

    let step_time_index = extract_step_time_index(&conn);
    let conv_id = db_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();

    let Ok(mut stmt) = conn.prepare("SELECT idx, data FROM gen_metadata WHERE data IS NOT NULL ORDER BY idx ASC") else {
        return out;
    };
    let Ok(rows) = stmt.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
    }) else {
        return out;
    };

    let mut parsed_rows: Vec<(i64, ParsedGenRecord)> = Vec::new();
    let mut step_idx_owners: HashMap<i64, usize> = HashMap::new();
    let mut gen_id_owners: HashMap<String, usize> = HashMap::new();

    for (idx, blob) in rows.flatten() {
        let Some(rec) = parse_gen_metadata_blob(&blob) else {
            continue;
        };
        let mut seen_steps = BTreeSet::new();
        for &sid in &rec.step_indices {
            if seen_steps.insert(sid) {
                *step_idx_owners.entry(sid).or_insert(0) += 1;
            }
        }
        if !rec.gen_id.is_empty() {
            *gen_id_owners.entry(rec.gen_id.clone()).or_insert(0) += 1;
        }
        parsed_rows.push((idx, rec));
    }

    for (idx, rec) in parsed_rows {
        let resolved_ts = resolve_record_timestamp(
            &rec,
            &step_time_index,
            &step_idx_owners,
            &gen_id_owners,
        );
        let time_uncertain = resolved_ts.is_none();
        let filter_ts = resolved_ts.unwrap_or(fallback_ts);
        if filter_ts < since_ts {
            continue;
        }

        let price = resolve_price(&rec.model, prices);
        let cost_usd = calc_cost_usd(&rec.usage, price);
        let tps = calc_avg_tps(rec.usage.output_tokens, rec.ttft_sec, rec.stream_sec);
        let (timestamp, time_text) = match resolved_ts {
            Some(ts) => {
                let text = Local
                    .timestamp_opt(ts, 0)
                    .single()
                    .map(|dt| dt.format("%H:%M:%S").to_string())
                    .unwrap_or_else(|| "时间无法确认".to_string());
                (ts, text)
            }
            None => (0, "时间无法确认".to_string()),
        };

        out.push(UsageCallRecord {
            id: format!("{conv_id}:{idx}"),
            conversation_id: conv_id.clone(),
            source: "agy".to_string(),
            workspace: "AGY 会话".to_string(),
            timestamp,
            time_text,
            time_uncertain,
            model: rec.model,
            input_tokens: rec.usage.input_tokens,
            output_tokens: rec.usage.output_tokens,
            cache_read_tokens: rec.usage.cache_read_tokens,
            cache_write_tokens: rec.usage.cache_write_tokens,
            cost_usd,
            tps,
            ttft_sec: rec.ttft_sec,
        });
    }
    out
}

#[derive(Default, Clone, Copy)]
struct CodexRawTokens {
    input_tokens: u64,
    cached_input_tokens: u64,
    cache_write_input_tokens: u64,
    output_tokens: u64,
    total_tokens: u64,
}

impl CodexRawTokens {
    fn from_value(v: &Value) -> Option<Self> {
        let obj = v.as_object()?;
        let input_tokens = obj
            .get("input_tokens")
            .or_else(|| obj.get("inputTokens"))
            .and_then(|n| n.as_u64())
            .unwrap_or(0);
        let cached_input_tokens = obj
            .get("cached_input_tokens")
            .or_else(|| obj.get("cachedInputTokens"))
            .and_then(|n| n.as_u64())
            .unwrap_or(0);
        let cache_write_input_tokens = obj
            .get("cache_write_input_tokens")
            .or_else(|| obj.get("cacheWriteInputTokens"))
            .and_then(|n| n.as_u64())
            .unwrap_or(0);
        let output_tokens = obj
            .get("output_tokens")
            .or_else(|| obj.get("outputTokens"))
            .and_then(|n| n.as_u64())
            .unwrap_or(0);
        let total_tokens = obj
            .get("total_tokens")
            .or_else(|| obj.get("totalTokens"))
            .and_then(|n| n.as_u64())
            .unwrap_or(input_tokens.saturating_add(output_tokens));
        if total_tokens == 0
            && input_tokens == 0
            && output_tokens == 0
            && cached_input_tokens == 0
            && cache_write_input_tokens == 0
        {
            return None;
        }
        Some(Self {
            input_tokens,
            cached_input_tokens,
            cache_write_input_tokens,
            output_tokens,
            total_tokens,
        })
    }

    fn diff_from(self, prev: Self) -> Self {
        let input_tokens = self.input_tokens.saturating_sub(prev.input_tokens);
        let cached_input_tokens = self
            .cached_input_tokens
            .saturating_sub(prev.cached_input_tokens);
        let cache_write_input_tokens = self
            .cache_write_input_tokens
            .saturating_sub(prev.cache_write_input_tokens);
        let output_tokens = self.output_tokens.saturating_sub(prev.output_tokens);
        let total_tokens = self
            .total_tokens
            .saturating_sub(prev.total_tokens);
        Self {
            input_tokens,
            cached_input_tokens,
            cache_write_input_tokens,
            output_tokens,
            total_tokens,
        }
    }

    fn has_any(self) -> bool {
        self.input_tokens > 0
            || self.output_tokens > 0
            || self.cached_input_tokens > 0
            || self.cache_write_input_tokens > 0
            || self.total_tokens > 0
    }

    /// OpenAI / Codex 的 input_tokens 已包含 cached_input_tokens 与 cache_write_input_tokens，
    /// 这里统一换算为与 AgyToolkit 一致的纯新增输入口径，避免缓存命中被重复计算。
    fn to_parsed_usage(self) -> ParsedUsage {
        let uncached_input = self
            .input_tokens
            .saturating_sub(self.cached_input_tokens)
            .saturating_sub(self.cache_write_input_tokens);
        ParsedUsage {
            input_tokens: uncached_input,
            output_tokens: self.output_tokens,
            cache_read_tokens: self.cached_input_tokens,
            cache_write_tokens: self.cache_write_input_tokens,
        }
    }
}

fn format_local_hms(ts: i64) -> String {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|dt| dt.format("%H:%M:%S").to_string())
        .unwrap_or_else(|| "时间无法确认".to_string())
}

struct LegacyBridgeCall {
    timestamp_ms: i64,
    model: Option<String>,
    usage: ParsedUsage,
}

#[derive(Default)]
struct BridgeTurnIndex {
    turns: HashMap<String, HashSet<String>>,
    legacy_calls: HashMap<String, Vec<LegacyBridgeCall>>,
}

impl BridgeTurnIndex {
    fn insert(&mut self, thread_id: &str, turn_id: Option<&str>, row: &serde_json::Map<String, Value>) {
        if thread_id.is_empty() {
            return;
        }
        if let Some(turn_id) = turn_id.map(str::trim).filter(|id| !id.is_empty()) {
            self.turns
                .entry(thread_id.to_string())
                .or_default()
                .insert(turn_id.to_string());
        } else if let Some(timestamp_ms) = row.get("timestamp").and_then(Value::as_str)
            .and_then(parse_summary_utc_ts_ms)
        {
            let usage = bridge_call_usage(row);
            if usage != ParsedUsage::default() {
                self.legacy_calls.entry(thread_id.to_string()).or_default().push(LegacyBridgeCall {
                    timestamp_ms,
                    model: row.get("model").and_then(Value::as_str).map(str::trim)
                        .filter(|model| !model.is_empty() && *model != "codex").map(str::to_owned),
                    usage,
                });
            }
        }
    }

    fn covers_turn(&self, session_id: &str, turn_id: Option<&str>) -> bool {
        turn_id.is_some_and(|id| self.turns.get(session_id).is_some_and(|turns| turns.contains(id)))
    }

    fn covers(&self, session_id: &str, event: &CodexUsageEvent, matched_legacy: &mut HashSet<usize>) -> bool {
        if self.covers_turn(session_id, event.turn_id.as_deref()) {
            return true;
        }
        let Some(calls) = self.legacy_calls.get(session_id) else { return false };
        // 旧账本记录的是桥接收到用量的时间。允许 5 秒传递误差，且每笔仅匹配一次。
        let nearest = calls.iter().enumerate().filter_map(|(index, call)| {
            let delay = event.timestamp_ms.abs_diff(call.timestamp_ms);
            (delay <= 5_000
                && event.turn_started_ms.is_none_or(|started| started <= call.timestamp_ms)
                && !matched_legacy.contains(&index)
                && call.usage == event.usage
                && call.model.as_deref().is_none_or(|model| model.eq_ignore_ascii_case(&event.model)))
                .then_some((delay, index))
        }).min();
        nearest.is_some_and(|(_, index)| matched_legacy.insert(index))
    }
}

fn bridge_call_usage(row: &serde_json::Map<String, Value>) -> ParsedUsage {
    let tokens = |key| row.get(key).and_then(Value::as_u64).unwrap_or(0);
    ParsedUsage {
        input_tokens: tokens("inputTokens"),
        output_tokens: tokens("outputTokens"),
        cache_read_tokens: tokens("cacheReadTokens"),
        cache_write_tokens: tokens("cacheWriteTokens"),
    }
}

/// 索引覆盖整份账本，用量记录按查询时段生成。
fn scan_bridge_usage_file(
    path: &Path,
    mut turn_index: Option<&mut BridgeTurnIndex>,
    record_params: Option<(i64, &HashMap<String, ModelPrice>)>,
) -> (Vec<UsageCallRecord>, usize) {
    let mut records = Vec::new();
    let mut scanned_entries = 0usize;

    let Ok(file) = File::open(path) else {
        return (records, scanned_entries);
    };
    let reader = BufReader::new(file);

    for (line_idx, line_res) in reader.lines().enumerate() {
        let Ok(line) = line_res else {
            continue;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let Some(obj) = val.as_object() else {
            continue;
        };
        scanned_entries += 1;

        let thread_id = obj
            .get("threadId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if let Some(index) = turn_index.as_deref_mut() {
            index.insert(thread_id, obj.get("turnId").and_then(Value::as_str), obj);
        }
        let Some((since_ts, prices)) = record_params else {
            continue;
        };

        let ts_opt = obj
            .get("timestamp")
            .and_then(|v| v.as_str())
            .and_then(parse_summary_utc_ts);
        let Some(ts) = ts_opt else {
            continue;
        };
        if ts < since_ts {
            continue;
        }

        let model = obj
            .get("model")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("codex")
            .to_string();
        let usage = bridge_call_usage(obj);
        if usage == ParsedUsage::default() {
            continue;
        }
        let price = resolve_price(&model, prices);
        let cost_usd = calc_cost_usd(&usage, price);
        let job_id = obj
            .get("jobId")
            .and_then(|v| v.as_str())
            .unwrap_or("bridge");
        let conversation_id = if thread_id.is_empty() { job_id } else { thread_id };

        records.push(UsageCallRecord {
            id: format!("bridge:{job_id}:{line_idx}"),
            conversation_id: conversation_id.to_string(),
            source: "codex_bridge".to_string(),
            workspace: "Codex 协同".to_string(),
            timestamp: ts,
            time_text: format_local_hms(ts),
            time_uncertain: false,
            model,
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            cache_read_tokens: usage.cache_read_tokens,
            cache_write_tokens: usage.cache_write_tokens,
            cost_usd,
            tps: None,
            ttft_sec: None,
        });
    }

    (records, scanned_entries)
}

fn collect_codex_rollout_files(dir: &Path, since_ts: i64, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_codex_rollout_files(&p, since_ts, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
            if since_ts > 0 {
                let mtime = fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                if mtime > 0 && mtime < since_ts {
                    continue;
                }
            }
            out.push(p);
        }
    }
}

struct CodexUsageEvent {
    line_idx: usize,
    turn_id: Option<Arc<str>>,
    turn_started_ms: Option<i64>,
    model: Arc<str>,
    timestamp_ms: i64,
    usage: ParsedUsage,
    tps: Option<f64>,
    ttft_sec: Option<f64>,
}

struct CodexRollout {
    session_id: String,
    is_bridge_origin: bool,
    events: Vec<CodexUsageEvent>,
}

struct CachedCodexRollout {
    stamp: (u64, SystemTime),
    rollout: Arc<CodexRollout>,
}

static CODEX_ROLLOUT_CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedCodexRollout>>> = OnceLock::new();

fn codex_rollout_stamp(file: &File) -> Option<(u64, SystemTime)> {
    let metadata = file.metadata().ok()?;
    Some((metadata.len(), metadata.modified().ok()?))
}

fn load_codex_rollout(path: &Path) -> Option<Arc<CodexRollout>> {
    let file = File::open(path).ok()?;
    let stamp = codex_rollout_stamp(&file);
    let cache = CODEX_ROLLOUT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(entries) = cache.lock() {
        if let Some(cached) = entries.get(path).filter(|entry| Some(entry.stamp) == stamp) {
            return Some(Arc::clone(&cached.rollout));
        }
    }

    let file_stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("codex");
    let rollout = Arc::new(parse_codex_rollout(BufReader::new(&file), file_stem));
    // 写入中的文件可能在读取期间增长，下次刷新时重新读取。
    if let Some(stamp) = stamp.filter(|&before| codex_rollout_stamp(&file) == Some(before)) {
        if let Ok(mut entries) = cache.lock() {
            entries.insert(
                path.to_path_buf(),
                CachedCodexRollout {
                    stamp,
                    rollout: Arc::clone(&rollout),
                },
            );
        }
    }
    Some(rollout)
}

fn scan_single_codex_rollout(
    path: &Path,
    since_ts: i64,
    prices: &HashMap<String, ModelPrice>,
    turn_index: &BridgeTurnIndex,
) -> Vec<UsageCallRecord> {
    let Some(rollout) = load_codex_rollout(path) else {
        return Vec::new();
    };
    let session_id = &rollout.session_id;
    let is_bridge_origin = rollout.is_bridge_origin;
    let mut matched_legacy = HashSet::new();
    rollout
        .events
        .iter()
        .filter(|event| {
            let covered = turn_index.covers(session_id, event, &mut matched_legacy);
            event.timestamp_ms.div_euclid(1_000) >= since_ts && !covered
        })
        .map(|event| UsageCallRecord {
            id: format!("codex:{session_id}:{}", event.line_idx),
            conversation_id: session_id.clone(),
            source: if is_bridge_origin {
                "codex_bridge".to_string()
            } else {
                "codex_session".to_string()
            },
            workspace: if is_bridge_origin {
                "Codex 协同".to_string()
            } else {
                "Codex 会话".to_string()
            },
            timestamp: event.timestamp_ms.div_euclid(1_000),
            time_text: format_local_hms(event.timestamp_ms.div_euclid(1_000)),
            time_uncertain: false,
            model: event.model.to_string(),
            input_tokens: event.usage.input_tokens,
            output_tokens: event.usage.output_tokens,
            cache_read_tokens: event.usage.cache_read_tokens,
            cache_write_tokens: event.usage.cache_write_tokens,
            cost_usd: calc_cost_usd(&event.usage, resolve_price(&event.model, prices)),
            tps: event.tps,
            ttft_sec: event.ttft_sec,
        })
        .collect()
}

/// Codex rollout 单次请求耗时估算边界（防跨挂机/休眠与极低输出失真）
const CODEX_MIN_VALID_LATENCY_MS: i64 = 150;
const CODEX_MAX_VALID_LATENCY_MS: i64 = 600_000;
const CODEX_MIN_TPS_OUTPUT_TOKENS: u64 = 200;
const CODEX_MAX_REASONABLE_TPS: f64 = 2000.0;

fn parse_codex_rollout(reader: impl BufRead, file_stem: &str) -> CodexRollout {
    let mut events = Vec::new();
    let mut session_id = file_stem.to_string();
    let mut is_bridge_origin = false;
    let mut current_turn_id = None;
    let mut turn_started_ms = None;
    let mut current_model = Arc::<str>::from("codex");
    let mut prev_total: Option<CodexRawTokens> = None;

    // 跟踪单次模型请求的起止与首个输出项时间（毫秒），用于估算 TTFT 与平均速度
    let mut req_start_ms: Option<i64> = None;
    let mut first_output_ms: Option<i64> = None;
    let mut response_end_ms: Option<i64> = None;

    for (line_idx, line_res) in reader.lines().enumerate() {
        let Ok(line) = line_res else {
            continue;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // 先做轻量字符串过滤，跳过大量 tool output / delta 行，极大降低解析开销
        let is_meta = trimmed.contains("\"session_meta\"");
        let is_turn_ctx = trimmed.contains("\"turn_context\"");
        let is_token_count = trimmed.contains("\"token_count\"");
        let is_token_usage_record = trimmed.contains("\"token_usage_record\"");
        let is_task_started = trimmed.contains("\"task_started\"");
        let is_timing_item = trimmed.contains("\"item_completed\"")
            && (trimmed.contains("\"Reasoning\"")
                || trimmed.contains("\"AgentMessage\"")
                || trimmed.contains("\"UserMessage\""));
        if !is_meta
            && !is_turn_ctx
            && !is_token_count
            && !is_token_usage_record
            && !is_task_started
            && !is_timing_item
        {
            continue;
        }

        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let Some(row_type) = val.get("type").and_then(|v| v.as_str()) else {
            continue;
        };
        let row_ts_ms = val
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(parse_summary_utc_ts_ms);

        if row_type == "session_meta" {
            if let Some(payload) = val.get("payload").and_then(|v| v.as_object()) {
                if let Some(sid) = payload
                    .get("id")
                    .or_else(|| payload.get("session_id"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    session_id = sid.to_string();
                }
                if payload
                    .get("originator")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().eq_ignore_ascii_case("agy-codex-bridge"))
                    .unwrap_or(false)
                {
                    is_bridge_origin = true;
                }
            }
            continue;
        }

        if row_type == "turn_context" {
            let payload = val.get("payload").unwrap_or(&Value::Null);
            let next_turn_id = payload
                .get("turn_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(Arc::<str>::from);
            if next_turn_id != current_turn_id || next_turn_id.is_none() {
                turn_started_ms = row_ts_ms;
            }
            current_turn_id = next_turn_id;
            let model = payload.get("model").and_then(Value::as_str).or_else(|| {
                payload
                    .get("collaboration_mode")
                    .and_then(|c| c.get("settings"))
                    .and_then(|s| s.get("model"))
                    .and_then(Value::as_str)
            });
            if let Some(m) = model.map(str::trim).filter(|s| !s.is_empty()) {
                current_model = Arc::from(m);
            }
            if let Some(ms) = row_ts_ms {
                req_start_ms = Some(ms);
                first_output_ms = None;
                response_end_ms = None;
            }
            continue;
        }

        if row_type == "token_usage_record" {
            if let Some(ms) = row_ts_ms {
                response_end_ms = Some(ms);
            }
            continue;
        }

        if row_type == "event_msg" {
            let Some(payload) = val.get("payload").and_then(|v| v.as_object()) else {
                continue;
            };
            let Some(event_type) = payload.get("type").and_then(|v| v.as_str()) else {
                continue;
            };

            if event_type == "task_started" {
                let start_ms = row_ts_ms.or_else(|| {
                    payload
                        .get("started_at")
                        .and_then(Value::as_i64)
                        .map(|s| s * 1000)
                });
                if let Some(ms) = start_ms {
                    req_start_ms = Some(ms);
                    first_output_ms = None;
                    response_end_ms = None;
                }
                continue;
            }

            if event_type == "item_completed" {
                let item_type = payload
                    .get("item")
                    .and_then(|v| v.get("type"))
                    .and_then(Value::as_str);
                match item_type {
                    Some("UserMessage") => {
                        let msg_ms = payload
                            .get("completed_at_ms")
                            .and_then(Value::as_i64)
                            .or(row_ts_ms);
                        if let Some(ms) = msg_ms {
                            req_start_ms = Some(ms);
                            first_output_ms = None;
                            response_end_ms = None;
                        }
                    }
                    Some("Reasoning") | Some("AgentMessage") => {
                        if let (Some(start_ms), Some(item_start_ms)) = (
                            req_start_ms,
                            payload.get("started_at_ms").and_then(Value::as_i64),
                        ) {
                            if item_start_ms >= start_ms {
                                first_output_ms = Some(
                                    first_output_ms
                                        .map_or(item_start_ms, |prev| prev.min(item_start_ms)),
                                );
                            }
                        }
                    }
                    _ => {}
                }
                continue;
            }

            if event_type != "token_count" {
                continue;
            }
            let Some(info) = payload.get("info").and_then(|v| v.as_object()) else {
                continue;
            };
            let total_opt = info
                .get("total_token_usage")
                .and_then(CodexRawTokens::from_value);
            let last_opt = info
                .get("last_token_usage")
                .and_then(CodexRawTokens::from_value);

            // 每个快照都参与累计基准，之后才按轮次去重。
            let delta = match (prev_total, total_opt, last_opt) {
                (None, Some(total), Some(last)) => {
                    prev_total = Some(total);
                    last
                }
                (None, Some(total), None) => {
                    prev_total = Some(total);
                    total
                }
                (None, None, Some(last)) => {
                    prev_total = Some(last);
                    last
                }
                (Some(prev), Some(total), _) => {
                    let d = total.diff_from(prev);
                    prev_total = Some(total);
                    if !d.has_any() {
                        continue;
                    }
                    d
                }
                (Some(_), None, Some(last)) => last,
                _ => continue,
            };

            if !delta.has_any() {
                continue;
            }

            let Some(ts_ms) = row_ts_ms else {
                continue;
            };
            let end_ms = response_end_ms.unwrap_or(ts_ms);

            // 估算首字延迟（TTFT）：从本轮请求起点到首个 Reasoning/AgentMessage 开始时间
            let ttft_sec = match (req_start_ms, first_output_ms) {
                (Some(start_ms), Some(first_ms)) => {
                    let diff_ms = first_ms - start_ms;
                    if diff_ms > 0
                        && diff_ms <= CODEX_MAX_VALID_LATENCY_MS
                        && first_ms <= end_ms + 500
                    {
                        Some(diff_ms as f64 / 1000.0)
                    } else {
                        None
                    }
                }
                _ => None,
            };

            // 估算全程平均速度（TPS）：低输出量易受首字等待主导而失真，仅在输出 >= 200 tokens 时展示
            let tps = req_start_ms.and_then(|start_ms| {
                if delta.output_tokens < CODEX_MIN_TPS_OUTPUT_TOKENS {
                    return None;
                }
                let total_ms = end_ms - start_ms;
                if total_ms <= CODEX_MIN_VALID_LATENCY_MS || total_ms > CODEX_MAX_VALID_LATENCY_MS
                {
                    return None;
                }
                let speed = (delta.output_tokens as f64) / (total_ms as f64 / 1000.0);
                if speed > 0.0 && speed <= CODEX_MAX_REASONABLE_TPS {
                    Some(speed)
                } else {
                    None
                }
            });

            events.push(CodexUsageEvent {
                line_idx,
                turn_id: current_turn_id.clone(),
                turn_started_ms,
                model: Arc::clone(&current_model),
                timestamp_ms: ts_ms,
                usage: delta.to_parsed_usage(),
                tps,
                ttft_sec,
            });

            // 本轮工具回调后紧接着进入下一轮采样请求，以当前 token_count 时间作为下轮起点
            req_start_ms = Some(ts_ms);
            first_output_ms = None;
            response_end_ms = None;
        }
    }

    CodexRollout {
        session_id,
        is_bridge_origin,
        events,
    }
}

fn usage_sources(filter: Option<&str>) -> (bool, bool, bool) {
    match filter.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("ALL") => (true, true, true),
        Some("agy") => (true, false, false),
        Some("codex") => (false, true, true),
        Some("codex_session") => (false, false, true),
        Some("codex_bridge") => (false, true, false),
        Some(_) => (false, false, false),
    }
}

fn resolve_usage_range(range: &str, now: DateTime<Local>) -> (i64, String) {
    match range {
        "today" => {
            let start = now
                .date_naive()
                .and_hms_opt(0, 0, 0)
                .and_then(|dt| Local.from_local_datetime(&dt).single())
                .map(|dt| dt.timestamp())
                .unwrap_or(now.timestamp() - 86400);
            (start, "当天".to_string())
        }
        "24h" => (now.timestamp() - 86400, "最近 24 小时".to_string()),
        "7d" => (now.timestamp() - 7 * 86400, "最近 7 天".to_string()),
        "30d" => (now.timestamp() - 30 * 86400, "最近 30 天".to_string()),
        _ => (0, "全部记录".to_string()),
    }
}

pub fn build_usage_dashboard(
    range: &str,
    model_filter: Option<&str>,
    source_filter: Option<&str>,
    prices: &HashMap<String, ModelPrice>,
) -> Result<UsageDashboard, String> {
    let now = Local::now();
    let (since_ts, range_label) = resolve_usage_range(range, now);

    let (include_agy, include_bridge, include_codex_sessions) = usage_sources(source_filter);
    let need_codex_rollouts = include_codex_sessions || include_bridge;
    let agy_dir = include_agy.then(conversations_dir).flatten();
    let bridge_file = need_codex_rollouts.then(bridge_usage_file).flatten();
    let codex_dir = need_codex_rollouts.then(codex_sessions_dir).flatten();
    if include_agy
        && include_bridge
        && include_codex_sessions
        && agy_dir.is_none()
        && bridge_file.is_none()
        && codex_dir.is_none()
    {
        return Err("未找到本地 AGY 会话目录或 Codex 日志目录".to_string());
    }

    let mut all_records = Vec::new();
    let mut scanned_db_count = 0usize;
    let mut scanned_codex_session_count = 0usize;
    let mut scanned_bridge_usage_count = 0usize;

    // 1. 扫描 AGY 本地会话库
    if let Some(dir) = agy_dir {
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|s| s.to_str()) != Some("db") {
                    continue;
                }
                scanned_db_count += 1;
                let recs = scan_single_db(&p, since_ts, prices);
                all_records.extend(recs);
            }
        }
    }

    // 扫描 Codex rollout 前始终构建 Bridge 轮次索引，既能去重已落盘协同任务，又能把运行中的协同 rollout 实时归到 codex_bridge。
    let mut bridge_turn_index = BridgeTurnIndex::default();
    if let Some(path) = bridge_file {
        let (bridge_recs, scanned_count) = scan_bridge_usage_file(
            &path,
            need_codex_rollouts.then_some(&mut bridge_turn_index),
            include_bridge.then_some((since_ts, prices)),
        );
        if include_bridge {
            scanned_bridge_usage_count = scanned_count;
        }
        all_records.extend(bridge_recs);
    }

    if let Some(dir) = codex_dir {
        let mut rollout_files = Vec::new();
        collect_codex_rollout_files(&dir, since_ts, &mut rollout_files);
        if include_codex_sessions {
            scanned_codex_session_count = rollout_files.len();
        }
        // 丢弃已删除或不在当前扫描范围内的缓存项。
        if let Some(cache) = CODEX_ROLLOUT_CACHE.get() {
            let paths: HashSet<_> = rollout_files.iter().collect();
            if let Ok(mut entries) = cache.lock() {
                entries.retain(|path, _| paths.contains(path));
            }
        }
        for path in rollout_files {
            let recs = scan_single_codex_rollout(&path, since_ts, prices, &bridge_turn_index);
            for rec in recs {
                let wanted = (rec.source == "codex_session" && include_codex_sessions)
                    || (rec.source == "codex_bridge" && include_bridge);
                if wanted {
                    all_records.push(rec);
                }
            }
        }
    }

    let models_set: BTreeSet<String> = all_records.iter().map(|r| r.model.clone()).collect();
    let models: Vec<String> = models_set.into_iter().collect();

    // 按模型过滤
    if let Some(mf) = model_filter {
        if !mf.is_empty() && mf != "ALL" {
            all_records.retain(|r| r.model == mf);
        }
    }

    // 按时间倒序排列
    all_records.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));

    let mut total_cost_usd = 0.0;
    let mut total_input = 0u64;
    let mut total_output = 0u64;
    let mut total_cache_read = 0u64;
    let mut total_cache_write = 0u64;
    let mut hourly: Vec<HourlyBucket> = (0..24)
        .map(|h| HourlyBucket {
            hour: h,
            label: format!("{h:02}:00"),
            total_tokens: 0,
            calls: 0,
        })
        .collect();

    for r in &all_records {
        total_cost_usd += r.cost_usd;
        total_input += r.input_tokens;
        total_output += r.output_tokens;
        total_cache_read += r.cache_read_tokens;
        total_cache_write += r.cache_write_tokens;

        if !r.time_uncertain && r.timestamp > 0 {
            if let Some(dt) = Local.timestamp_opt(r.timestamp, 0).single() {
                let h = dt.hour() as usize;
                if h < 24 {
                    hourly[h].calls += 1;
                    hourly[h].total_tokens +=
                        r.input_tokens + r.output_tokens + r.cache_read_tokens + r.cache_write_tokens;
                }
            }
        }
    }

    let total_tokens = total_input + total_output + total_cache_read + total_cache_write;
    let denom = (total_input + total_cache_read + total_cache_write) as f64;
    let cache_hit_rate = if denom > 0.0 {
        (total_cache_read as f64 / denom) * 100.0
    } else {
        0.0
    };

    // 明细列表最多返回最近 300 条，保持 UI 渲染流畅
    let total_calls = all_records.len() as u64;
    if all_records.len() > 300 {
        all_records.truncate(300);
    }

    Ok(UsageDashboard {
        range_label,
        total_cost_usd,
        total_calls,
        total_tokens,
        total_input_tokens: total_input,
        total_output_tokens: total_output,
        total_cache_read_tokens: total_cache_read,
        total_cache_write_tokens: total_cache_write,
        cache_hit_rate,
        model_count: models.len(),
        models,
        hourly,
        records: all_records,
        last_updated: now.format("%Y-%m-%d %H:%M:%S").to_string(),
        scanned_db_count,
        scanned_codex_session_count,
        scanned_bridge_usage_count,
    })
}

/// 圣诞首页看板单日热力单元
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeHeatmapCell {
    pub date: String,
    pub tokens: u64,
    pub calls: u64,
    pub level: u8,
}

/// 圣诞首页看板主力模型分布项（纯本地统计，绝不探云端额度）
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeModelShare {
    pub model: String,
    pub tokens: u64,
    pub calls: u64,
    pub share_pct: f64,
}

/// 圣诞首页单个时间窗口统计快照
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeRangeStats {
    pub total_tokens: u64,
    pub total_calls: u64,
    pub cache_hit_rate: f64,
    pub conversation_count: usize,
    pub primary_model: String,
    pub books_equivalent: f64,
    pub active_days: u32,
    pub streak_days: u32,
    pub peak_hour_label: String,
    pub today_tokens: u64,
    pub today_calls: u64,
    pub heatmap: Vec<HomeHeatmapCell>,
    pub top_models: Vec<HomeModelShare>,
}

/// 圣诞首页全量只读本地统计摘要（today / 7d / 30d / all）
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChristmasHomeSummary {
    pub updated_at: String,
    pub rtoday: HomeRangeStats,
    pub r7d: HomeRangeStats,
    pub r30d: HomeRangeStats,
    pub rall: HomeRangeStats,
}

fn summarize_home_range(
    records: &[UsageCallRecord],
    since_ts: i64,
    now: DateTime<Local>,
    heatmap_days: usize,
) -> HomeRangeStats {
    let today = now.date_naive();
    let mut total_input = 0u64;
    let mut total_output = 0u64;
    let mut total_cache_read = 0u64;
    let mut total_cache_write = 0u64;
    let mut total_calls = 0u64;
    let mut convs: HashSet<&str> = HashSet::new();
    let mut model_map: HashMap<&str, (u64, u64)> = HashMap::new();
    let mut day_map: HashMap<NaiveDate, (u64, u64)> = HashMap::new();
    let mut hour_buckets = [0u64; 24];

    for r in records {
        if since_ts > 0 && r.timestamp < since_ts {
            continue;
        }
        let toks = r.input_tokens + r.output_tokens + r.cache_read_tokens + r.cache_write_tokens;
        total_input += r.input_tokens;
        total_output += r.output_tokens;
        total_cache_read += r.cache_read_tokens;
        total_cache_write += r.cache_write_tokens;
        total_calls += 1;
        if !r.conversation_id.is_empty() {
            convs.insert(r.conversation_id.as_str());
        }
        let m_entry = model_map.entry(r.model.as_str()).or_insert((0, 0));
        m_entry.0 += toks;
        m_entry.1 += 1;

        if !r.time_uncertain && r.timestamp > 0 {
            if let Some(dt) = Local.timestamp_opt(r.timestamp, 0).single() {
                let d_entry = day_map.entry(dt.date_naive()).or_insert((0, 0));
                d_entry.0 += toks;
                d_entry.1 += 1;
                let h = dt.hour() as usize;
                if h < 24 {
                    hour_buckets[h] += toks.max(1);
                }
            }
        }
    }

    let total_tokens = total_input + total_output + total_cache_read + total_cache_write;
    let denom = (total_input + total_cache_read + total_cache_write) as f64;
    let cache_hit_rate = if denom > 0.0 {
        ((total_cache_read as f64 / denom) * 1000.0).round() / 10.0
    } else {
        0.0
    };

    let mut top_models: Vec<HomeModelShare> = model_map
        .into_iter()
        .map(|(model, (tokens, calls))| {
            let share_pct = if total_tokens > 0 {
                ((tokens as f64 / total_tokens as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };
            HomeModelShare {
                model: model.to_string(),
                tokens,
                calls,
                share_pct,
            }
        })
        .collect();
    top_models.sort_by(|a, b| b.tokens.cmp(&a.tokens).then_with(|| b.calls.cmp(&a.calls)));
    let primary_model = top_models
        .first()
        .map(|m| m.model.clone())
        .unwrap_or_default();
    top_models.truncate(4);

    // 连续活跃天数（从今天起算，若今日尚无则兼容从昨天接续）
    let mut streak_days = 0u32;
    let mut cursor = if day_map.contains_key(&today) {
        today
    } else {
        today - ChronoDuration::days(1)
    };
    while day_map.contains_key(&cursor) {
        streak_days += 1;
        cursor -= ChronoDuration::days(1);
    }

    // 峰值两小时窗口
    let mut best_pair_start = 0usize;
    let mut best_pair_val = 0u64;
    for h in 0..24 {
        let pair_val = hour_buckets[h] + hour_buckets[(h + 1) % 24];
        if pair_val > best_pair_val {
            best_pair_val = pair_val;
            best_pair_start = h;
        }
    }
    let peak_hour_label = if best_pair_val > 0 {
        format!(
            "{:02}:00-{:02}:00",
            best_pair_start,
            (best_pair_start + 2) % 24
        )
    } else {
        "--:--".to_string()
    };

    let (today_tokens, today_calls) = day_map.get(&today).copied().unwrap_or((0, 0));

    // 生成近 heatmap_days 天热力矩阵（按最大单日 token 动态分级 0..4）
    let mut max_day_tokens = 0u64;
    let start_date = today - ChronoDuration::days((heatmap_days.saturating_sub(1)) as i64);
    for i in 0..heatmap_days {
        let d = start_date + ChronoDuration::days(i as i64);
        if let Some((toks, _)) = day_map.get(&d) {
            if *toks > max_day_tokens {
                max_day_tokens = *toks;
            }
        }
    }
    let mut heatmap = Vec::with_capacity(heatmap_days);
    for i in 0..heatmap_days {
        let d = start_date + ChronoDuration::days(i as i64);
        let (tokens, calls) = day_map.get(&d).copied().unwrap_or((0, 0));
        let level = if tokens == 0 || max_day_tokens == 0 {
            0
        } else {
            let ratio = (tokens as f64) / (max_day_tokens as f64);
            if ratio >= 0.75 {
                4
            } else if ratio >= 0.45 {
                3
            } else if ratio >= 0.18 {
                2
            } else {
                1
            }
        };
        heatmap.push(HomeHeatmapCell {
            date: d.format("%Y-%m-%d").to_string(),
            tokens,
            calls,
            level,
        });
    }

    let books_equivalent = ((total_tokens as f64 / 100_000.0) * 10.0).round() / 10.0;

    HomeRangeStats {
        total_tokens,
        total_calls,
        cache_hit_rate,
        conversation_count: convs.len(),
        primary_model,
        books_equivalent,
        active_days: day_map.len() as u32,
        streak_days,
        peak_hour_label,
        today_tokens,
        today_calls,
        heatmap,
        top_models,
    }
}

fn summarize_christmas_home_records(
    records: &[UsageCallRecord],
    now: DateTime<Local>,
) -> ChristmasHomeSummary {
    let since_today = resolve_usage_range("today", now).0;
    let since_7d = now.timestamp() - 7 * 86400;
    let since_30d = now.timestamp() - 30 * 86400;
    ChristmasHomeSummary {
        updated_at: now.format("%H:%M").to_string(),
        rtoday: summarize_home_range(records, since_today, now, 98),
        r7d: summarize_home_range(records, since_7d, now, 98),
        r30d: summarize_home_range(records, since_30d, now, 98),
        rall: summarize_home_range(records, 0, now, 98),
    }
}

#[derive(Default)]
struct ChristmasSummaryCache {
    completed: Option<(Instant, ChristmasHomeSummary)>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl ChristmasSummaryCache {
    fn read(
        cache: &'static Mutex<Self>,
        refresh: impl FnOnce() -> ChristmasHomeSummary + Send + 'static,
    ) -> Option<ChristmasHomeSummary> {
        let mut state = cache.lock().ok()?;
        let fresh = state.completed.as_ref().is_some_and(|(time, _)| {
            time.elapsed() < Duration::from_secs(25)
        });
        if !fresh && state.worker.as_ref().is_none_or(|worker| worker.is_finished()) {
            state.worker = std::thread::Builder::new().spawn(move || {
                let summary = refresh();
                if let Ok(mut state) = cache.lock() {
                    state.completed = Some((Instant::now(), summary));
                }
            }).ok();
        }
        state.completed.as_ref().map(|(_, summary)| summary.clone())
    }
}

/// 立即返回上一次完成的摘要，缓存过期时由单个后台线程刷新。
pub fn read_christmas_home_summary() -> Option<ChristmasHomeSummary> {
    static CACHE: OnceLock<Mutex<ChristmasSummaryCache>> = OnceLock::new();
    ChristmasSummaryCache::read(CACHE.get_or_init(Mutex::default), rebuild_christmas_home_summary)
}

fn rebuild_christmas_home_summary() -> ChristmasHomeSummary {
    let now = Local::now();
    let empty_prices = HashMap::new();
    let mut all_records = Vec::new();
    if let Some(dir) = conversations_dir() {
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|s| s.to_str()) == Some("db") {
                    all_records.extend(scan_single_db(&p, 0, &empty_prices));
                }
            }
        }
    }
    let mut bridge_turn_index = BridgeTurnIndex::default();
    if let Some(path) = bridge_usage_file() {
        let (bridge_recs, _) =
            scan_bridge_usage_file(&path, Some(&mut bridge_turn_index), Some((0, &empty_prices)));
        all_records.extend(bridge_recs);
    }
    if let Some(dir) = codex_sessions_dir() {
        let mut rollout_files = Vec::new();
        collect_codex_rollout_files(&dir, 0, &mut rollout_files);
        for path in rollout_files {
            all_records.extend(scan_single_codex_rollout(
                &path,
                0,
                &empty_prices,
                &bridge_turn_index,
            ));
        }
    }

    summarize_christmas_home_records(&all_records, now)
}

/// 从指定会话 SQLite 数据库中只读提取当前轮次进度（绝不依赖文件 mtime，也绝不读取其他会话）
pub fn read_turn_progress_from_db(db_path: &Path, conv_id: &str) -> Option<TurnProgress> {
    if conv_id.is_empty() || !db_path.exists() {
        return None;
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(db_path, flags).ok()?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(150));

    // 定位当前轮次起点：最后一个 USER_INPUT (step_type = 14) 的 idx
    let turn_user_idx: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(idx), -1) FROM steps WHERE step_type = 14",
            [],
            |row| row.get(0),
        )
        .ok()?;

    let (turn_step_count, max_step_idx, turn_payload_bytes, turn_meta_bytes, turn_status_checksum): (
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = conn
        .query_row(
            "SELECT COUNT(*), COALESCE(MAX(idx), -1), \
             COALESCE(SUM(COALESCE(length(step_payload), 0)), 0), \
             COALESCE(SUM(COALESCE(length(metadata), 0)), 0), \
             COALESCE(SUM((idx + 1) * COALESCE(status, 0)), 0) \
             FROM steps WHERE idx >= ?1",
            [turn_user_idx],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .ok()?;

    let (latest_step_type, latest_step_status, latest_payload_bytes): (i64, i64, i64) = conn
        .query_row(
            "SELECT COALESCE(step_type, 0), COALESCE(status, 0), COALESCE(length(step_payload), 0) \
             FROM steps WHERE idx >= ?1 ORDER BY idx DESC LIMIT 1",
            [turn_user_idx],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap_or((0, 0, 0));

    let signature = format!(
        "{conv_id}|u={turn_user_idx}|c={turn_step_count}|m={max_step_idx}|p={turn_payload_bytes}|md={turn_meta_bytes}|st={turn_status_checksum}|lt={latest_step_type}|ls={latest_step_status}|lp={latest_payload_bytes}"
    );

    Some(TurnProgress {
        conversation_id: conv_id.to_string(),
        turn_user_idx,
        max_step_idx,
        turn_step_count,
        turn_payload_bytes,
        turn_meta_bytes,
        turn_status_checksum,
        latest_step_type,
        latest_step_status,
        latest_payload_bytes,
        signature,
    })
}

/// 按当前会话 ID 只读检查该会话当前轮次的后台进度（严禁回退到其他会话 DB）
pub fn read_turn_progress(conv_id: &str) -> Option<TurnProgress> {
    if conv_id.is_empty()
        || !conv_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let dir = conversations_dir()?;
    let target_db = dir.join(format!("{conv_id}.db"));
    read_turn_progress_from_db(&target_db, conv_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_conv_db(path: &Path) -> Connection {
        let conn = Connection::open(path).expect("create temp db");
        conn.execute(
            "CREATE TABLE steps (
                idx integer PRIMARY KEY,
                step_type integer,
                status integer,
                metadata blob,
                step_payload blob
            )",
            [],
        )
        .expect("create steps table");
        conn
    }

    #[test]
    fn christmas_cache_returns_stale_summary_while_one_worker_refreshes() {
        use std::sync::mpsc;
        let cache = Box::leak(Box::new(Mutex::new(ChristmasSummaryCache::default())));
        let mut cached = summarize_christmas_home_records(&[], Local::now());
        cached.updated_at = "旧摘要".into();
        cache.lock().unwrap().completed = Some((Instant::now() - Duration::from_secs(30), cached));

        let (started, ready) = mpsc::channel();
        let (release, wait) = mpsc::channel();
        let stale = ChristmasSummaryCache::read(cache, move || {
            started.send(()).unwrap();
            wait.recv_timeout(Duration::from_secs(5)).unwrap();
            let mut summary = summarize_christmas_home_records(&[], Local::now());
            summary.updated_at = "新摘要".into();
            summary
        }).unwrap();
        assert_eq!(stale.updated_at, "旧摘要");
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            ChristmasSummaryCache::read(cache, || panic!("重复刷新")).unwrap().updated_at,
            "旧摘要"
        );
        release.send(()).unwrap();
        let worker = cache.lock().unwrap().worker.take().unwrap();
        worker.join().unwrap();
        assert_eq!(
            ChristmasSummaryCache::read(cache, || panic!("刷新了未过期缓存")).unwrap().updated_at,
            "新摘要"
        );
    }

    #[test]
    fn turn_progress_tracks_current_turn_and_isolates_history_and_other_convs() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "agyt_turn_prog_test_{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&tmp_dir);
        let db_a = tmp_dir.join("conv-a.db");
        let db_b = tmp_dir.join("conv-b.db");
        let _ = fs::remove_file(&db_a);
        let _ = fs::remove_file(&db_b);

        let conn_a = create_test_conv_db(&db_a);
        let conn_b = create_test_conv_db(&db_b);

        // 历史轮次（idx 0..1） + 当前轮次（idx 2..3，模拟 61KB 回复载荷）
        conn_a
            .execute(
                "INSERT INTO steps (idx, step_type, status, metadata, step_payload) VALUES (0, 14, 3, X'01', X'01')",
                [],
            )
            .unwrap();
        conn_a
            .execute(
                "INSERT INTO steps (idx, step_type, status, metadata, step_payload) VALUES (1, 15, 3, X'01', X'0102')",
                [],
            )
            .unwrap();
        conn_a
            .execute(
                "INSERT INTO steps (idx, step_type, status, metadata, step_payload) VALUES (2, 14, 3, X'01', X'01')",
                [],
            )
            .unwrap();
        let payload_61k = vec![b'a'; 61_571];
        conn_a
            .execute(
                "INSERT INTO steps (idx, step_type, status, metadata, step_payload) VALUES (3, 15, 8, X'01', ?1)",
                [&payload_61k],
            )
            .unwrap();

        let p1 = read_turn_progress_from_db(&db_a, "conv-a").expect("p1");
        assert_eq!(p1.turn_user_idx, 2);
        assert_eq!(p1.latest_payload_bytes, 61_571);

        // 1. 仅修改另一会话 conv-b，不影响 conv-a
        conn_b
            .execute(
                "INSERT INTO steps (idx, step_type, status, metadata, step_payload) VALUES (0, 14, 3, X'01', X'01020304')",
                [],
            )
            .unwrap();
        let p_after_other = read_turn_progress_from_db(&db_a, "conv-a").expect("p_after_other");
        assert_eq!(p1.signature, p_after_other.signature);

        // 2. 仅修改历史轮次（idx=1 < turn_user_idx=2，会导致整个 DB 文件 mtime 变化），不应改变当前轮指纹
        conn_a
            .execute(
                "UPDATE steps SET step_payload = X'0102030405060708' WHERE idx = 1",
                [],
            )
            .unwrap();
        let p_after_old_turn =
            read_turn_progress_from_db(&db_a, "conv-a").expect("p_after_old_turn");
        assert_eq!(p1.signature, p_after_old_turn.signature);

        // 3. 当前轮回复数据从 61KB 涨到 83KB -> 指纹必须变化
        let payload_83k = vec![b'b'; 83_000];
        conn_a
            .execute(
                "UPDATE steps SET step_payload = ?1 WHERE idx = 3",
                [&payload_83k],
            )
            .unwrap();
        let p2 = read_turn_progress_from_db(&db_a, "conv-a").expect("p2");
        assert_ne!(p1.signature, p2.signature);
        assert_eq!(p2.latest_payload_bytes, 83_000);

        // 4. 当前轮工具步骤推进（新增 idx=4） -> 指纹必须变化
        conn_a
            .execute(
                "INSERT INTO steps (idx, step_type, status, metadata, step_payload) VALUES (4, 132, 8, X'01', X'01')",
                [],
            )
            .unwrap();
        let p3 = read_turn_progress_from_db(&db_a, "conv-a").expect("p3");
        assert_ne!(p2.signature, p3.signature);
        assert_eq!(p3.max_step_idx, 4);

        // 5. 当前轮工具步骤状态由 RUNNING(8) -> DONE(3)（字节数未变） -> 指纹必须变化
        conn_a
            .execute("UPDATE steps SET status = 3 WHERE idx = 4", [])
            .unwrap();
        let p4 = read_turn_progress_from_db(&db_a, "conv-a").expect("p4");
        assert_ne!(p3.signature, p4.signature);

        drop(conn_a);
        drop(conn_b);
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn encode_len_field(field: u64, payload: &[u8], out: &mut Vec<u8>) {
        encode_varint((field << 3) | 2, out);
        encode_varint(payload.len() as u64, out);
        out.extend_from_slice(payload);
    }

    fn encode_varint_field(field: u64, v: u64, out: &mut Vec<u8>) {
        encode_varint((field << 3) | 0, out);
        encode_varint(v, out);
    }

    fn encode_duration(secs: u64, nanos: u64) -> Vec<u8> {
        let mut buf = Vec::new();
        encode_varint_field(1, secs, &mut buf);
        encode_varint_field(2, nanos, &mut buf);
        buf
    }

    fn encode_timestamp(secs: u64) -> Vec<u8> {
        let mut buf = Vec::new();
        encode_varint_field(1, secs, &mut buf);
        buf
    }

    fn build_step_metadata(created_ts: u64, gen_id: &str) -> Vec<u8> {
        let mut buf = Vec::new();
        let ts_blob = encode_timestamp(created_ts);
        encode_len_field(1, &ts_blob, &mut buf);
        encode_len_field(12, gen_id.as_bytes(), &mut buf);
        buf
    }

    fn build_gen_metadata_blob(
        gen_id: &str,
        step_indices: &[u64],
        model: &str,
        input: u64,
        output: u64,
        cache_read: u64,
        ttft: (u64, u64),
        stream: (u64, u64),
    ) -> Vec<u8> {
        let mut usage_blob = Vec::new();
        encode_varint_field(2, input, &mut usage_blob);
        encode_varint_field(3, output, &mut usage_blob);
        encode_varint_field(5, cache_read, &mut usage_blob);

        let mut chat_blob = Vec::new();
        encode_len_field(4, &usage_blob, &mut chat_blob);
        let ttft_blob = encode_duration(ttft.0, ttft.1);
        encode_len_field(11, &ttft_blob, &mut chat_blob);
        let stream_blob = encode_duration(stream.0, stream.1);
        encode_len_field(12, &stream_blob, &mut chat_blob);
        encode_len_field(21, model.as_bytes(), &mut chat_blob);

        let mut top = Vec::new();
        encode_len_field(1, &chat_blob, &mut top);
        if !step_indices.is_empty() {
            let mut packed = Vec::new();
            for &s in step_indices {
                encode_varint(s, &mut packed);
            }
            encode_len_field(2, &packed, &mut top);
        }
        if !gen_id.is_empty() {
            encode_len_field(4, gen_id.as_bytes(), &mut top);
        }
        top
    }

    #[test]
    fn live_metrics_read_only_the_requested_conversation() {
        let dir = std::env::temp_dir().join(format!("agyt_live_metrics_{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        for (cid, cached) in [("conversation-a", 300), ("conversation-b", 0)] {
            let conn = Connection::open(dir.join(format!("{cid}.db"))).unwrap();
            conn.execute("CREATE TABLE gen_metadata (idx integer, data blob)", [])
                .unwrap();
            let data = build_gen_metadata_blob("", &[], "Gemini", 100, 60, cached, (1, 0), (2, 0));
            conn.execute("INSERT INTO gen_metadata VALUES (1, ?1)", [data])
                .unwrap();
        }

        let first = read_live_metrics_from_dir(&dir, "conversation-a").unwrap();
        assert_eq!(first.conversation_id, "conversation-a");
        assert_eq!(first.cache_hit_pct, Some(75.0));
        let second = read_live_metrics_from_dir(&dir, "conversation-b").unwrap();
        assert_eq!(second.conversation_id, "conversation-b");
        assert_eq!(second.cache_hit_pct, Some(0.0));
        assert!(read_live_metrics_from_dir(&dir, "conversation-new").is_none());
        assert!(read_live_metrics_from_dir(&dir, "").is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn neon_pricing_and_end_to_end_avg_speed_match_acceptance_values() {
        let prices = crate::storage::default_model_prices();
        let high_price = resolve_price("Gemini 4 Neon (High)", &prices);
        let base_price = resolve_price("Gemini 4 Neon", &prices);
        assert_eq!(high_price.input_per_million, 3.00);
        assert_eq!(high_price.output_per_million, 15.00);
        assert_eq!(high_price.cache_read_per_million, 0.15);
        assert_eq!(base_price.input_per_million, 3.00);
        assert_eq!(base_price.output_per_million, 15.00);
        assert_eq!(base_price.cache_read_per_million, 0.15);

        let u = ParsedUsage {
            input_tokens: 3808,
            output_tokens: 765,
            cache_read_tokens: 179_595,
            cache_write_tokens: 0,
        };
        let cost = calc_cost_usd(&u, high_price);
        assert_eq!(format!("{cost:.4}"), "0.0498");

        let tps = calc_avg_tps(765, Some(8.15), Some(7.26)).expect("tps");
        assert_eq!(tps.round() as u64, 50);
    }

    #[test]
    fn shared_gen_id_resolves_per_request_step_times_and_marks_ambiguous_uncertain() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "agyt_usage_ts_test_{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&tmp_dir);
        let db_path = tmp_dir.join("conv-shared-gen.db");
        let _ = fs::remove_file(&db_path);

        let conn = create_test_conv_db(&db_path);
        conn.execute(
            "CREATE TABLE gen_metadata (idx integer PRIMARY KEY, data blob)",
            [],
        )
        .unwrap();

        let shared_gid = "57a0fde1-d1b3-4677-8bf5-1eaa7c18be00";
        // 模拟 19:53:17 (step 928) 与 19:53:29 (step 930) 两笔共用同一 gen_id 的请求
        conn.execute(
            "INSERT INTO steps (idx, step_type, status, metadata, step_payload) VALUES (928, 15, 3, ?1, X'01')",
            [build_step_metadata(1_795_780_397, shared_gid)],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO steps (idx, step_type, status, metadata, step_payload) VALUES (930, 15, 3, ?1, X'01')",
            [build_step_metadata(1_795_780_409, shared_gid)],
        )
        .unwrap();

        let g420 = build_gen_metadata_blob(
            shared_gid,
            &[928],
            "Gemini 4 Neon (High)",
            14940,
            745,
            13432,
            (4, 794_000_000),
            (3, 852_000_000),
        );
        let g421 = build_gen_metadata_blob(
            shared_gid,
            &[930],
            "Gemini 4 Neon (High)",
            2969,
            220,
            26323,
            (3, 406_000_000),
            (1, 388_000_000),
        );
        // 第 3 笔同样共用 shared_gid 但缺失 step_indices -> 必须明确标记时间无法确认
        let g422_ambiguous = build_gen_metadata_blob(
            shared_gid,
            &[],
            "Gemini 4 Neon (High)",
            1000,
            100,
            0,
            (2, 0),
            (1, 0),
        );

        conn.execute("INSERT INTO gen_metadata (idx, data) VALUES (420, ?1)", [&g420])
            .unwrap();
        conn.execute("INSERT INTO gen_metadata (idx, data) VALUES (421, ?1)", [&g421])
            .unwrap();
        conn.execute(
            "INSERT INTO gen_metadata (idx, data) VALUES (422, ?1)",
            [&g422_ambiguous],
        )
        .unwrap();
        drop(conn);

        let prices = crate::storage::default_model_prices();
        let records = scan_single_db(&db_path, 0, &prices);
        assert_eq!(records.len(), 3);

        let r420 = records.iter().find(|r| r.id.ends_with(":420")).unwrap();
        let r421 = records.iter().find(|r| r.id.ends_with(":421")).unwrap();
        let r422 = records.iter().find(|r| r.id.ends_with(":422")).unwrap();

        assert!(!r420.time_uncertain);
        assert_eq!(r420.timestamp, 1_795_780_397);

        assert!(!r421.time_uncertain);
        assert_eq!(r421.timestamp, 1_795_780_409);
        assert_ne!(r420.timestamp, r421.timestamp);

        assert!(r422.time_uncertain);
        assert_eq!(r422.timestamp, 0);
        assert_eq!(r422.time_text, "时间无法确认");

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn codex_rollout_and_bridge_usage_deduplicate_and_normalize_uncached_input() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "agyt_codex_usage_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();

        let bridge_usage = tmp_dir.join("usage.jsonl");
        fs::write(
            &bridge_usage,
            concat!(
                "{\"timestamp\":\"2026-11-30T03:40:00Z\",\"jobId\":\"exec_1\",\"kind\":\"execution\",\"mode\":\"codex-executes\",\"cwd\":\"D:\\\\repo\",\"threadId\":\"tid-bridge-1\",\"turnId\":\"turn-1\",\"model\":\"gpt-6.2-sol\",\"inputTokens\":1200,\"outputTokens\":300,\"cacheReadTokens\":8800,\"cacheWriteTokens\":0,\"reasoningOutputTokens\":50,\"totalTokens\":10300}\n"
            ),
        )
        .unwrap();

        // 1. Bridge 用量日志解析
        let prices = crate::storage::default_model_prices();
        let mut bridge_turns = BridgeTurnIndex::default();
        let (bridge_recs, scanned) =
            scan_bridge_usage_file(&bridge_usage, Some(&mut bridge_turns), Some((0, &prices)));
        assert_eq!(scanned, 1);
        assert_eq!(bridge_recs.len(), 1);
        assert!(bridge_turns.covers_turn("tid-bridge-1", Some("turn-1")));
        assert!(!bridge_turns.covers_turn("tid-bridge-1", Some("turn-2")));
        assert!(!bridge_turns.covers_turn("tid-native-1", Some("turn-1")));
        assert_eq!(bridge_recs[0].source, "codex_bridge");
        assert_eq!(bridge_recs[0].input_tokens, 1200);
        assert_eq!(bridge_recs[0].cache_read_tokens, 8800);

        // 2. 同线程中只去掉 turn-1，turn-2 仍按累计快照差值统计。
        let reused_rollout = tmp_dir.join("rollout-2026-11-30T03-40-00-tid-bridge-1.jsonl");
        fs::write(
            &reused_rollout,
            concat!(
                "{\"timestamp\":\"2026-11-30T03:40:00Z\",\"type\":\"session_meta\",\"payload\":{\"id\":\"tid-bridge-1\"}}\n",
                "{\"timestamp\":\"2026-11-30T03:40:01Z\",\"type\":\"turn_context\",\"payload\":{\"turn_id\":\"turn-1\",\"model\":\"gpt-6.2-sol\"}}\n",
                "{\"timestamp\":\"2026-11-30T03:40:05Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":10000,\"cached_input_tokens\":8800,\"output_tokens\":300}}}}\n",
                "{\"timestamp\":\"2026-11-30T03:41:01Z\",\"type\":\"turn_context\",\"payload\":{\"turn_id\":\"turn-2\",\"model\":\"gpt-6.2-astra\"}}\n",
                "{\"timestamp\":\"2026-11-30T03:41:05Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":15000,\"cached_input_tokens\":11800,\"output_tokens\":500}}}}\n",
                "{\"timestamp\":\"2026-11-30T03:41:06Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":15500,\"cached_input_tokens\":11800,\"output_tokens\":550}}}}\n",
            ),
        )
        .unwrap();
        let reused_recs = scan_single_codex_rollout(&reused_rollout, 0, &prices, &bridge_turns);
        assert_eq!(reused_recs.len(), 2);
        assert_eq!(reused_recs[0].source, "codex_session");
        assert_eq!(reused_recs[0].model, "gpt-6.2-astra");
        assert_eq!(reused_recs[0].input_tokens, 2000);
        assert_eq!(reused_recs[0].cache_read_tokens, 3000);
        assert_eq!(reused_recs[0].output_tokens, 200);
        assert_eq!(reused_recs[1].input_tokens, 500);
        assert_eq!(reused_recs[1].cache_read_tokens, 0);
        assert_eq!(reused_recs[1].output_tokens, 50);

        // 同一旧线程后来出现新的原生轮次。历史调用仍去重，后续轮次完整保留。
        fs::write(
            &bridge_usage,
            "{\"timestamp\":\"2026-11-30T03:40:06Z\",\"threadId\":\"tid-bridge-1\",\"model\":\"gpt-6.2-sol\",\"inputTokens\":1200,\"cacheReadTokens\":8800,\"outputTokens\":300}\n",
        ).unwrap();
        let mut legacy_index = BridgeTurnIndex::default();
        scan_bridge_usage_file(&bridge_usage, Some(&mut legacy_index), None);
        let legacy_recs = scan_single_codex_rollout(&reused_rollout, 0, &prices, &legacy_index);
        assert_eq!(legacy_recs.iter().map(|r| r.input_tokens).collect::<Vec<_>>(), [2000, 500]);

        // 账本裁剪 turn-1 并补录 turn-2 后，复用原生解析结果时也以新账本去重。
        fs::write(
            &bridge_usage,
            "{\"timestamp\":\"2026-11-30T03:41:07Z\",\"threadId\":\"tid-bridge-1\",\"turnId\":\"turn-2\",\"inputTokens\":2500}\n",
        )
        .unwrap();
        let mut trimmed_bridge_turns = BridgeTurnIndex::default();
        let (index_only_recs, scanned) =
            scan_bridge_usage_file(&bridge_usage, Some(&mut trimmed_bridge_turns), None);
        assert_eq!(scanned, 1);
        assert!(index_only_recs.is_empty());
        let history_recs =
            scan_single_codex_rollout(&reused_rollout, 0, &prices, &trimmed_bridge_turns);
        assert_eq!(history_recs.len(), 1);
        assert_eq!(history_recs[0].source, "codex_session");
        assert_eq!(history_recs[0].model, "gpt-6.2-sol");
        assert_eq!(history_recs[0].input_tokens, 1200);
        assert_eq!(history_recs[0].cache_read_tokens, 8800);
        assert_eq!(history_recs[0].output_tokens, 300);

        // 3. 原生 Codex 会话 rollout：扣减 cached_input_tokens + 跳过重复 total 快照
        let native_rollout = tmp_dir.join("rollout-2026-11-30T03-30-48-tid-native-1.jsonl");
        fs::write(
            &native_rollout,
            concat!(
                "{\"timestamp\":\"2026-11-30T03:30:48Z\",\"type\":\"session_meta\",\"payload\":{\"id\":\"tid-native-1\"}}\n",
                "{\"timestamp\":\"2026-11-30T03:30:49Z\",\"type\":\"turn_context\",\"payload\":{\"model\":\"gpt-6.2-astra\"}}\n",
                "{\"timestamp\":\"2026-11-30T03:30:59Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":31104,\"cached_input_tokens\":0,\"cache_write_input_tokens\":0,\"output_tokens\":233,\"total_tokens\":31337},\"last_token_usage\":{\"input_tokens\":31104,\"cached_input_tokens\":0,\"cache_write_input_tokens\":0,\"output_tokens\":233,\"total_tokens\":31337}}}}\n",
                // 重复的 total_token_usage 快照，应跳过
                "{\"timestamp\":\"2026-11-30T03:31:00Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":31104,\"cached_input_tokens\":0,\"cache_write_input_tokens\":0,\"output_tokens\":233,\"total_tokens\":31337},\"last_token_usage\":{\"input_tokens\":31104,\"cached_input_tokens\":0,\"cache_write_input_tokens\":0,\"output_tokens\":233,\"total_tokens\":31337}}}}\n",
                // 第 2 轮：delta input=32499, cached=31104 -> 纯新增输入=1395
                "{\"timestamp\":\"2026-11-30T03:31:14Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":63603,\"cached_input_tokens\":31104,\"cache_write_input_tokens\":0,\"output_tokens\":537,\"total_tokens\":64140},\"last_token_usage\":{\"input_tokens\":32499,\"cached_input_tokens\":31104,\"cache_write_input_tokens\":0,\"output_tokens\":304,\"total_tokens\":32803}}}}\n"
            ),
        )
        .unwrap();
        let native_recs = scan_single_codex_rollout(&native_rollout, 0, &prices, &bridge_turns);
        assert_eq!(native_recs.len(), 2);
        assert_eq!(native_recs[0].source, "codex_session");
        assert_eq!(native_recs[0].model, "gpt-6.2-astra");
        assert_eq!(native_recs[0].input_tokens, 31104);
        assert_eq!(native_recs[0].cache_read_tokens, 0);
        assert_eq!(native_recs[0].output_tokens, 233);

        assert_eq!(native_recs[1].input_tokens, 1395);
        assert_eq!(native_recs[1].cache_read_tokens, 31104);
        assert_eq!(native_recs[1].output_tokens, 304);

        // 4. 运行中的协同任务（originator = agy-codex-bridge，尚未写入 usage.jsonl）：
        // 应直接归类为 codex_bridge，而不是错算到 codex_session；待 usage.jsonl 落盘后自动去重。
        let running_bridge_rollout =
            tmp_dir.join("rollout-2026-12-18T03-04-46-tid-bridge-live.jsonl");
        fs::write(
            &running_bridge_rollout,
            concat!(
                "{\"timestamp\":\"2026-12-18T03:04:46Z\",\"type\":\"session_meta\",\"payload\":{\"id\":\"tid-bridge-live\",\"originator\":\"agy-codex-bridge\"}}\n",
                "{\"timestamp\":\"2026-12-18T03:04:47Z\",\"type\":\"turn_context\",\"payload\":{\"turn_id\":\"turn-live-1\",\"model\":\"gpt-6.3-astra\"}}\n",
                "{\"timestamp\":\"2026-12-18T03:05:10Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":5000,\"cached_input_tokens\":3000,\"output_tokens\":400}}}}\n",
            ),
        )
        .unwrap();
        let empty_bridge_idx = BridgeTurnIndex::default();
        let live_recs =
            scan_single_codex_rollout(&running_bridge_rollout, 0, &prices, &empty_bridge_idx);
        assert_eq!(live_recs.len(), 1);
        assert_eq!(live_recs[0].source, "codex_bridge");
        assert_eq!(live_recs[0].workspace, "Codex 协同");
        assert_eq!(live_recs[0].input_tokens, 2000);
        assert_eq!(live_recs[0].cache_read_tokens, 3000);
        assert_eq!(live_recs[0].output_tokens, 400);

        // 任务结束落盘到 usage.jsonl 后，rollout 同轮次自动去重不重复计算
        let mut flushed_idx = BridgeTurnIndex::default();
        let flushed_row = serde_json::json!({
            "timestamp": "2026-12-18T03:05:12Z",
            "threadId": "tid-bridge-live",
            "turnId": "turn-live-1",
            "inputTokens": 2000,
            "cacheReadTokens": 3000,
            "outputTokens": 400
        });
        flushed_idx.insert(
            "tid-bridge-live",
            Some("turn-live-1"),
            flushed_row.as_object().unwrap(),
        );
        let dedup_recs =
            scan_single_codex_rollout(&running_bridge_rollout, 0, &prices, &flushed_idx);
        assert!(dedup_recs.is_empty());

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn usage_source_filter_selects_only_requested_sources() {
        assert_eq!(usage_sources(None), (true, true, true));
        assert_eq!(usage_sources(Some(" ALL ")), (true, true, true));
        assert_eq!(usage_sources(Some("agy")), (true, false, false));
        assert_eq!(usage_sources(Some("codex")), (false, true, true));
        assert_eq!(usage_sources(Some("codex_session")), (false, false, true));
        assert_eq!(usage_sources(Some("codex_bridge")), (false, true, false));
    }

    #[test]
    fn legacy_usage_window_does_not_cover_a_new_turn_with_even_identical_tokens() {
        let mut index = BridgeTurnIndex::default();
        let row = serde_json::json!({
            "timestamp": "2026-11-30T03:40:06Z", "inputTokens": 12, "outputTokens": 3,
        });
        index.insert("thread", None, row.as_object().unwrap());
        let timestamp_ms = parse_summary_utc_ts_ms("2026-11-30T03:40:06Z").unwrap();
        let mut event = CodexUsageEvent {
            line_idx: 1,
            turn_id: Some(Arc::from("new-turn")),
            turn_started_ms: Some(timestamp_ms + 1000),
            timestamp_ms: timestamp_ms + 2000,
            model: Arc::from("codex"),
            usage: bridge_call_usage(row.as_object().unwrap()),
            tps: None,
            ttft_sec: None,
        };
        let mut matched = HashSet::new();
        assert!(!index.covers("thread", &event, &mut matched));
        event.turn_id = Some(Arc::from("old-turn"));
        event.turn_started_ms = Some(timestamp_ms - 5_000);
        assert!(index.covers("thread", &event, &mut matched));
        assert!(!index.covers("thread", &event, &mut matched));
    }

    #[test]
    fn codex_rollout_cache_reuses_unchanged_file_and_reloads_changed_file() {
        let path =
            std::env::temp_dir().join(format!("agyt_rollout_{}.jsonl", uuid::Uuid::new_v4()));
        fs::write(
            &path,
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"first\"}}\n",
        )
        .unwrap();
        let first = load_codex_rollout(&path).unwrap();
        assert!(Arc::ptr_eq(&first, &load_codex_rollout(&path).unwrap()));

        fs::write(
            &path,
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"second\"}}\n",
        )
        .unwrap();
        let second = load_codex_rollout(&path).unwrap();
        assert_eq!(second.session_id, "second");
        assert!(!Arc::ptr_eq(&first, &second));
        fs::remove_file(&path).unwrap();
        assert!(load_codex_rollout(&path).is_none());
    }

    #[test]
    fn latest_usage_mtime_only_considers_conversation_databases() {
        let dir = std::env::temp_dir().join(format!("agyt_usage_mtime_{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let epoch = SystemTime::UNIX_EPOCH;
        let newest_db = epoch + std::time::Duration::from_secs(200);
        for (name, modified) in [
            ("old.db", epoch + std::time::Duration::from_secs(100)),
            ("new.db", newest_db),
            ("usage.jsonl", epoch + std::time::Duration::from_secs(300)),
            ("new.db-wal", epoch + std::time::Duration::from_secs(400)),
        ] {
            File::create(dir.join(name))
                .unwrap()
                .set_modified(modified)
                .unwrap();
        }
        assert_eq!(latest_conversation_db_mtime(&dir), Some(newest_db));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn codex_rollout_estimates_ttft_tps_and_gpt62_sol_cost() {
        let rollout_text = concat!(
            "{\"timestamp\":\"2026-12-03T01:21:19.826Z\",\"type\":\"session_meta\",\"payload\":{\"id\":\"tid-timing\"}}\n",
            "{\"timestamp\":\"2026-12-03T01:21:19.826Z\",\"type\":\"turn_context\",\"payload\":{\"turn_id\":\"t1\",\"model\":\"gpt-6.2-sol\"}}\n",
            // 第 1 笔：Reasoning start=01:21:51.402Z (1796260911402), token_usage_record=01:21:56.949Z, token_count=01:21:57.825Z, out=236
            "{\"timestamp\":\"2026-12-03T01:21:55.913Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"item_completed\",\"item\":{\"type\":\"Reasoning\"},\"started_at_ms\":1796260911402,\"completed_at_ms\":1796260915913}}\n",
            "{\"timestamp\":\"2026-12-03T01:21:56.949Z\",\"type\":\"token_usage_record\",\"payload\":{}}\n",
            "{\"timestamp\":\"2026-12-03T01:21:57.825Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":276402,\"cached_input_tokens\":276224,\"output_tokens\":236}}}}\n",
            // 第 2 笔：输出 173 (<200) -> 有首字，无速度；且验证 gpt-6.2-sol 成本 $0.029754
            "{\"timestamp\":\"2026-12-03T01:22:34.717Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"item_completed\",\"item\":{\"type\":\"Reasoning\"},\"started_at_ms\":1796260949490,\"completed_at_ms\":1796260954717}}\n",
            "{\"timestamp\":\"2026-12-03T01:22:35.590Z\",\"type\":\"token_usage_record\",\"payload\":{}}\n",
            "{\"timestamp\":\"2026-12-03T01:22:35.594Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":553070,\"cached_input_tokens\":552704,\"output_tokens\":409}}}}\n",
            // 第 3 笔：无 Reasoning，高输出 851 -> 无首字，有速度
            "{\"timestamp\":\"2026-12-03T01:23:17.874Z\",\"type\":\"token_usage_record\",\"payload\":{}}\n",
            "{\"timestamp\":\"2026-12-03T01:23:18.000Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":830194,\"cached_input_tokens\":829440,\"output_tokens\":1260}}}}\n",
            // 第 4 笔：跨 30 分钟后用户发新消息 -> 起点应重置到 UserMessage.completed_at_ms (01:53:00.000Z = 1796262780000)
            "{\"timestamp\":\"2026-12-03T01:53:00.000Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"item_completed\",\"item\":{\"type\":\"UserMessage\"},\"started_at_ms\":1796262780000,\"completed_at_ms\":1796262780000}}\n",
            "{\"timestamp\":\"2026-12-03T01:53:12.000Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"item_completed\",\"item\":{\"type\":\"AgentMessage\"},\"started_at_ms\":1796262784500,\"completed_at_ms\":1796262792000}}\n",
            "{\"timestamp\":\"2026-12-03T01:53:12.100Z\",\"type\":\"token_usage_record\",\"payload\":{}}\n",
            "{\"timestamp\":\"2026-12-03T01:53:12.200Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":831194,\"cached_input_tokens\":830000,\"output_tokens\":1560}}}}\n",
        );

        let rollout = parse_codex_rollout(std::io::Cursor::new(rollout_text), "timing");
        assert_eq!(rollout.events.len(), 4);

        // 第 1 笔：ttft = 31.576s, latency = 37.123s, tps = 236 / 37.123 ≈ 6.357
        let e0 = &rollout.events[0];
        assert!((e0.ttft_sec.unwrap() - 31.576).abs() < 1e-3);
        assert!((e0.tps.unwrap() - (236.0 / 37.123)).abs() < 1e-2);

        // 第 2 笔：ttft = 31.665s, tps = None (173 < 200), cost = $0.029754
        let e1 = &rollout.events[1];
        assert!((e1.ttft_sec.unwrap() - 31.665).abs() < 1e-3);
        assert!(e1.tps.is_none());
        let prices = crate::storage::default_model_prices();
        let cost = calc_cost_usd(&e1.usage, resolve_price(&e1.model, &prices));
        assert!((cost - 0.029754).abs() < 1e-6);

        // 第 3 笔：无 Reasoning -> ttft = None, latency = 42.280s, tps = 851 / 42.280 ≈ 20.128
        let e2 = &rollout.events[2];
        assert!(e2.ttft_sec.is_none());
        assert!((e2.tps.unwrap() - (851.0 / 42.280)).abs() < 1e-2);

        // 第 4 笔：跨 30 分钟后起点被 UserMessage 重置 -> ttft = 4.5s, latency = 12.1s, tps = 300 / 12.1 ≈ 24.79
        let e3 = &rollout.events[3];
        assert!((e3.ttft_sec.unwrap() - 4.5).abs() < 1e-3);
        assert!((e3.tps.unwrap() - (300.0 / 12.1)).abs() < 1e-2);
    }

    #[test]
    fn resolve_usage_range_supports_24h_and_existing_presets() {
        let now = Local
            .with_ymd_and_hms(2026, 12, 4, 12, 30, 45)
            .single()
            .expect("valid local datetime");
        let today_start = Local
            .with_ymd_and_hms(2026, 12, 4, 0, 0, 0)
            .single()
            .expect("valid local midnight")
            .timestamp();

        assert_eq!(resolve_usage_range("today", now), (today_start, "当天".to_string()));
        assert_eq!(
            resolve_usage_range("24h", now),
            (now.timestamp() - 86400, "最近 24 小时".to_string())
        );
        assert_eq!(
            resolve_usage_range("7d", now),
            (now.timestamp() - 7 * 86400, "最近 7 天".to_string())
        );
        assert_eq!(
            resolve_usage_range("30d", now),
            (now.timestamp() - 30 * 86400, "最近 30 天".to_string())
        );
        assert_eq!(resolve_usage_range("all", now), (0, "全部记录".to_string()));
    }

    #[test]
    fn parse_summary_utc_ts_handles_invalid_multibyte_input() {
        assert_eq!(parse_summary_utc_ts("1234567890 123456中"), None);
        assert_eq!(parse_summary_utc_ts("  时间戳格式无效  "), None);
        assert_eq!(
            parse_summary_utc_ts("2026-11-27 09:03:03.7265181+00:00"),
            parse_summary_utc_ts("2026-11-27T09:03:03Z")
        );
    }

    #[test]
    fn summarize_christmas_home_records_aggregates_heatmap_streak_and_models() {
        let now = Local
            .with_ymd_and_hms(2026, 12, 4, 21, 15, 0)
            .single()
            .expect("valid local datetime");
        let ts_today = now.timestamp() - 600;
        let ts_yesterday = now.timestamp() - 86400;
        let ts_old = now.timestamp() - 20 * 86400;

        let mk = |id: &str, conv: &str, ts: i64, model: &str, inp: u64, out: u64, cr: u64| {
            UsageCallRecord {
                id: id.to_string(),
                conversation_id: conv.to_string(),
                source: "agy".to_string(),
                workspace: "ws".to_string(),
                timestamp: ts,
                time_text: String::new(),
                time_uncertain: false,
                model: model.to_string(),
                input_tokens: inp,
                output_tokens: out,
                cache_read_tokens: cr,
                cache_write_tokens: 0,
                cost_usd: 0.0,
                tps: None,
                ttft_sec: None,
            }
        };

        let recs = vec![
            mk("1", "c1", ts_today, "Gemini 4 Neon", 20_000, 10_000, 120_000),
            mk("2", "c1", ts_yesterday, "Gemini 4 Neon", 10_000, 5_000, 35_000),
            mk("3", "c2", ts_old, "Claude Sonnet", 40_000, 10_000, 50_000),
        ];

        let summary = summarize_christmas_home_records(&recs, now);
        assert_eq!(summary.rtoday.total_calls, 1);
        assert_eq!(summary.rtoday.total_tokens, 150_000);
        assert_eq!(summary.r7d.total_calls, 2);
        assert_eq!(summary.r7d.total_tokens, 200_000);
        assert_eq!(summary.r7d.books_equivalent, 2.0);
        assert_eq!(summary.r7d.streak_days, 2);
        assert_eq!(summary.r7d.today_calls, 1);
        assert_eq!(summary.r7d.today_tokens, 150_000);
        assert_eq!(summary.r7d.primary_model, "Gemini 4 Neon");
        assert_eq!(summary.r7d.heatmap.len(), 98);
        assert_eq!(summary.rall.total_calls, 3);
        assert_eq!(summary.rall.top_models.len(), 2);
    }
}

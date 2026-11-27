use crate::models::{HourlyBucket, ModelPrice, UsageCallRecord, UsageDashboard};
use chrono::{DateTime, Local, TimeZone, Timelike};
use rusqlite::{Connection, OpenFlags};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

fn antigravity_home_dir() -> Option<PathBuf> {
    let home = directories::UserDirs::new()?.home_dir().to_path_buf();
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

/// 从本地 conversation_summaries.db 只读提取的运行中顶层会话摘要
#[derive(Debug, Clone)]
pub struct RunningConversationSummary {
    pub conversation_id: String,
    pub title: String,
    pub project_id: String,
}

fn parse_summary_utc_ts(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.timestamp());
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
        return Some(dt.timestamp());
    }
    if trimmed.len() >= 19 {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(&trimmed[..19], "%Y-%m-%d %H:%M:%S")
        {
            return Some(naive.and_utc().timestamp());
        }
    }
    None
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
    let dir = conversations_dir()?;
    let mut newest: Option<std::time::SystemTime> = None;
    for entry in fs::read_dir(&dir).ok()?.flatten() {
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) != Some("db") {
            continue;
        }
        if let Ok(m) = fs::metadata(&p).and_then(|md| md.modified()) {
            if newest.map(|n| m > n).unwrap_or(true) {
                newest = Some(m);
            }
        }
    }
    newest.map(|t| {
        let dt: DateTime<Local> = DateTime::from(t);
        dt.format("%Y-%m-%d %H:%M:%S").to_string()
    })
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

#[derive(Default)]
struct ParsedUsage {
    input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
    cache_write_tokens: u64,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveMetrics {
    pub model: String,
    pub tps: Option<f64>,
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

/// 读取指定会话（或最新活跃会话）的实时指标：
/// - 缓存命中率同时提供「整个会话累计」与「最近一轮」
/// - 内置按 (db路径, 文件大小, 修改时间) 的内存缓存，避免 5 秒心跳重复全表扫描
pub fn read_live_metrics(conv_id: Option<&str>) -> Option<LiveMetrics> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (u64, u128, LiveMetrics)>>> = OnceLock::new();

    let dir = conversations_dir()?;
    let target_db = if let Some(cid) = conv_id {
        let exact = dir.join(format!("{cid}.db"));
        if exact.exists() {
            Some(exact)
        } else {
            None
        }
    } else {
        None
    }
    .or_else(|| {
        let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;
        for entry in fs::read_dir(&dir).ok()?.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("db") {
                continue;
            }
            if let Ok(m) = fs::metadata(&p).and_then(|md| md.modified()) {
                if newest.as_ref().map(|(t, _)| m > *t).unwrap_or(true) {
                    newest = Some((m, p));
                }
            }
        }
        newest.map(|(_, p)| p)
    })?;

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
        model: rec.model,
        tps,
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
            workspace: "会话日志".to_string(),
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

pub fn build_usage_dashboard(
    range: &str,
    model_filter: Option<&str>,
    prices: &HashMap<String, ModelPrice>,
) -> Result<UsageDashboard, String> {
    let now = Local::now();
    let (since_ts, range_label) = match range {
        "today" => {
            let start = now
                .date_naive()
                .and_hms_opt(0, 0, 0)
                .and_then(|dt| Local.from_local_datetime(&dt).single())
                .map(|dt| dt.timestamp())
                .unwrap_or(now.timestamp() - 86400);
            (start, "当天".to_string())
        }
        "7d" => (now.timestamp() - 7 * 86400, "最近 7 天".to_string()),
        "30d" => (now.timestamp() - 30 * 86400, "最近 30 天".to_string()),
        _ => (0, "全部记录".to_string()),
    };

    let Some(dir) = conversations_dir() else {
        return Err("未找到本地 ~/.gemini/antigravity/conversations 目录".to_string());
    };

    let mut all_records = Vec::new();
    let mut scanned_db_count = 0usize;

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
    })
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
}

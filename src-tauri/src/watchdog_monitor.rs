use crate::models::EnhancementConfig;
use crate::usage::{self, DbConversationStatus, RunningConversationSummary, TurnProgress};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const MAX_TOOL_PAUSE_SEC: u64 = 600;
/// 连续几次轮询未检测到运行态后再移出监控表（避免页面切换瞬间 DOM 抖动误清计时器）
const IDLE_GRACE_TICKS: u8 = 2;
/// 当 DB 仍残留 RUNNING 时，前台连续几次心跳均未检测到运行态即确认已结束并强制移出（约 6s）
const FG_IDLE_VETO_TICKS: u8 = 2;
/// 切入前台后前 4 秒内只对齐 DOM 基线，绝不因页面加载/汉化/思考翻译重置静默计时
const FG_DOM_SETTLE_SEC: u64 = 4;

/// 侧栏中检测到的运行中会话条目
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarRunningItem {
    pub conv_id: String,
    #[serde(default)]
    pub title: String,
}

/// 单个已打开 AGY 页面通过 CDP 上报的实时运行态摘要
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageWatchdogReport {
    #[serde(default)]
    pub conv_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub tool_stop_visible: bool,
    #[serde(default, alias = "toolRunning")]
    pub tool_running_badge: bool,
    #[serde(default)]
    pub dom_sig: String,
    #[serde(default)]
    pub dom_settling: bool,
    #[serde(default)]
    pub local_paused: bool,
    #[serde(default)]
    pub timer_reset_seq: u64,
    #[serde(default)]
    pub last_event: String,
    #[serde(default)]
    pub sidebar_running: Vec<SidebarRunningItem>,
}

impl PageWatchdogReport {
    fn is_tool_running(&self) -> bool {
        self.tool_stop_visible || self.tool_running_badge
    }

    fn is_running(&self) -> bool {
        self.running || self.is_tool_running()
    }
}

/// 暴露给工具箱前端与页面注入脚本的单个被监控会话状态视图
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitoredSessionView {
    pub conversation_id: String,
    pub short_id: String,
    pub title: String,
    pub turn_user_idx: i64,
    pub max_step_idx: i64,
    pub turn_payload_bytes: i64,
    pub signature: String,
    pub idle_sec: u64,
    pub idle_threshold_sec: u32,
    pub is_foreground: bool,
    pub in_sidebar: bool,
    pub tool_running: bool,
    pub is_stalled: bool,
    pub alerted: bool,
    pub last_progress_epoch_ms: i64,
    pub acked_timer_reset_seq: u64,
}

/// 全会话后台防卡死监控快照
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchdogMonitorSnapshot {
    pub watchdog_enabled: bool,
    pub idle_threshold_sec: u32,
    pub updated_at_epoch_ms: i64,
    pub sessions: Vec<MonitoredSessionView>,
    pub stalled_background: Vec<MonitoredSessionView>,
}

/// 新产生的卡顿提醒事件（按 conversation_id + turn_user_idx 去重）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StallAlert {
    pub conversation_id: String,
    pub short_id: String,
    pub title: String,
    pub turn_user_idx: i64,
    pub idle_sec: u64,
    pub is_foreground: bool,
    pub message: String,
}

#[derive(Debug, Clone)]
struct MonitoredSession {
    conv_id: String,
    title: String,
    turn_user_idx: i64,
    max_step_idx: i64,
    turn_payload_bytes: i64,
    last_signature: String,
    last_dom_sig: String,
    fg_entered_at: Option<Instant>,
    last_progress_instant: Instant,
    last_progress_epoch_ms: i64,
    is_foreground: bool,
    in_sidebar: bool,
    tool_running: bool,
    tool_running_since: Option<Instant>,
    stalled_alerted_turn: Option<i64>,
    missed_running_ticks: u8,
    /// 前端通过取消倒计时/手动重置上报的递增序号，用于同步从 0 重新计时
    last_timer_reset_seq: u64,
}

#[derive(Default)]
pub struct WatchdogMonitor {
    sessions: HashMap<String, MonitoredSession>,
    /// 记录已由前台确认结束的会话及其当时的进度指纹：切走后若 DB/侧栏仍误报，只要指纹未变则持续屏蔽
    confirmed_idle_sigs: HashMap<String, String>,
    /// 某会话在前台连续报告 `!running && !tool_running` 的心跳次数
    fg_idle_streaks: HashMap<String, u8>,
    last_snapshot: WatchdogMonitorSnapshot,
}

fn short_conv_id(cid: &str) -> String {
    cid.chars().take(8).collect()
}

fn clean_title(raw: &str, fallback_cid: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        format!("会话 {}", short_conv_id(fallback_cid))
    } else {
        t.to_string()
    }
}

impl WatchdogMonitor {
    pub fn snapshot(&self) -> WatchdogMonitorSnapshot {
        self.last_snapshot.clone()
    }

    /// 关闭防卡死时清空历史会话计时与内存快照，避免重新开启后闪现或沿用过期状态
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// 聚合本地数据库与所有 AGY 页面上报，按 (conversation_id, turn_user_idx) 独立推进计时器。
    /// 切换页面绝不清空计时器；同一轮次仅有本会话进展或工具执行时才重置静默计时。
    /// 同时以数据库权威 IDLE 状态与前台非运行态进行交叉核验，杜绝已结束会话被误判为侧栏卡顿。
    pub fn poll_with_inputs<FProg, FTitle, FStatus>(
        &mut self,
        now: Instant,
        now_epoch_ms: i64,
        cfg: &EnhancementConfig,
        db_running: &[RunningConversationSummary],
        page_reports: &[PageWatchdogReport],
        mut read_progress: FProg,
        mut lookup_title: FTitle,
        mut lookup_db_status: FStatus,
    ) -> (WatchdogMonitorSnapshot, Vec<StallAlert>)
    where
        FProg: FnMut(&str) -> Option<TurnProgress>,
        FTitle: FnMut(&str) -> Option<String>,
        FStatus: FnMut(&str) -> DbConversationStatus,
    {
        // 1. 整理数据库、前台与侧栏上报
        let mut db_running_map: HashMap<String, String> = HashMap::new();
        let mut fg_open_ids: HashSet<String> = HashSet::new();
        let mut fg_reports: HashMap<String, &PageWatchdogReport> = HashMap::new();
        let mut sidebar_map: HashMap<String, String> = HashMap::new();
        let mut candidate_titles: HashMap<String, String> = HashMap::new();

        for s in db_running {
            if !s.conversation_id.is_empty() {
                db_running_map.insert(s.conversation_id.clone(), s.title.clone());
                candidate_titles.insert(s.conversation_id.clone(), s.title.clone());
            }
        }

        for r in page_reports {
            if !r.conv_id.is_empty() {
                fg_open_ids.insert(r.conv_id.clone());
                fg_reports.insert(r.conv_id.clone(), r);
                if r.is_running() {
                    candidate_titles
                        .entry(r.conv_id.clone())
                        .and_modify(|t| {
                            if t.is_empty() && !r.title.trim().is_empty() {
                                *t = r.title.trim().to_string();
                            }
                        })
                        .or_insert_with(|| r.title.trim().to_string());
                }
            }
            for item in &r.sidebar_running {
                if item.conv_id.is_empty() {
                    continue;
                }
                sidebar_map.insert(item.conv_id.clone(), item.title.trim().to_string());
                candidate_titles
                    .entry(item.conv_id.clone())
                    .and_modify(|t| {
                        if t.is_empty() && !item.title.trim().is_empty() {
                            *t = item.title.trim().to_string();
                        }
                    })
                    .or_insert_with(|| item.title.trim().to_string());
            }
        }

        // 本轮内缓存 DB 状态与进度查询，避免重复读取 SQLite
        let mut db_status_cache: HashMap<String, DbConversationStatus> = HashMap::new();
        let mut get_db_status = |cid: &str| -> DbConversationStatus {
            if let Some(&st) = db_status_cache.get(cid) {
                return st;
            }
            let st = if db_running_map.contains_key(cid) {
                DbConversationStatus::Running
            } else {
                lookup_db_status(cid)
            };
            db_status_cache.insert(cid.to_string(), st);
            st
        };

        let mut progress_cache: HashMap<String, Option<TurnProgress>> = HashMap::new();
        let mut get_progress = |cid: &str| -> Option<TurnProgress> {
            if let Some(cached) = progress_cache.get(cid) {
                return cached.clone();
            }
            let p = read_progress(cid);
            progress_cache.insert(cid.to_string(), p.clone());
            p
        };

        // 1b. 更新前台空闲连击与确认结束指纹（不在前台的会话清空连击计数，但保留已确认结束指纹）
        self.fg_idle_streaks.retain(|cid, _| fg_open_ids.contains(cid));
        let mut definitely_idle_ids: HashSet<String> = HashSet::new();

        for (cid, &rep) in &fg_reports {
            if rep.is_running() {
                self.fg_idle_streaks.remove(cid);
                self.confirmed_idle_sigs.remove(cid);
            } else {
                let db_st = get_db_status(cid);
                let streak = if db_st == DbConversationStatus::Idle {
                    FG_IDLE_VETO_TICKS
                } else {
                    let e = self.fg_idle_streaks.entry(cid.clone()).or_insert(0);
                    *e = e.saturating_add(1);
                    *e
                };
                if streak >= FG_IDLE_VETO_TICKS {
                    self.fg_idle_streaks.insert(cid.clone(), FG_IDLE_VETO_TICKS);
                    definitely_idle_ids.insert(cid.clone());
                    let cur_sig = get_progress(cid).map(|p| p.signature).unwrap_or_default();
                    self.confirmed_idle_sigs.insert(cid.clone(), cur_sig);
                }
            }
        }

        // 1c. 对所有候选运行会话进行交叉核验与否决过滤
        let mut running_ids: HashMap<String, String> = HashMap::new();
        for (cid, hint_title) in candidate_titles {
            let fg_rep = fg_reports.get(&cid).copied();
            let fg_says_running = fg_rep.is_some_and(PageWatchdogReport::is_running);

            if fg_says_running {
                self.confirmed_idle_sigs.remove(&cid);
                running_ids.insert(cid, hint_title);
                continue;
            }

            // 规则 A：前台未报告运行中，且数据库明确标记该会话已结束（IDLE / killed），直接拒绝侧栏误报
            let db_st = get_db_status(&cid);
            if db_st == DbConversationStatus::Idle {
                definitely_idle_ids.insert(cid);
                continue;
            }

            // 规则 B：前台正在打开该会话且已确认非运行态，拒绝残留 DB/侧栏误报
            if definitely_idle_ids.contains(&cid) {
                continue;
            }

            // 规则 C：此前在前台已确认该会话结束；切走后若无新轮次/新进展（指纹未变），继续屏蔽防止复发
            if let Some(recorded_sig) = self.confirmed_idle_sigs.get(&cid).cloned() {
                let cur_sig = get_progress(&cid).map(|p| p.signature).unwrap_or_default();
                if cur_sig == recorded_sig || cur_sig.is_empty() {
                    definitely_idle_ids.insert(cid);
                    continue;
                } else {
                    // 该会话已产生新进展/新轮次，自动解除屏蔽并恢复正常监控
                    self.confirmed_idle_sigs.remove(&cid);
                }
            }

            running_ids.insert(cid, hint_title);
        }

        // 2. 更新所有处于运行态的会话
        let active_id_list: Vec<(String, String)> = running_ids.into_iter().collect();
        let active_set: HashSet<String> = active_id_list.iter().map(|(id, _)| id.clone()).collect();

        for (cid, hint_title) in active_id_list {
            let progress = get_progress(&cid);
            let is_fg = fg_open_ids.contains(&cid);
            let in_sb = sidebar_map.contains_key(&cid);
            let fg_rep = fg_reports.get(&cid).copied();
            let best_title = if !hint_title.trim().is_empty() {
                hint_title
            } else if let Some(st) = sidebar_map.get(&cid).filter(|s| !s.is_empty()) {
                st.clone()
            } else if let Some(lt) = lookup_title(&cid) {
                lt
            } else {
                String::new()
            };

            if let Some(sess) = self.sessions.get_mut(&cid) {
                let was_fg = sess.is_foreground;
                sess.missed_running_ticks = 0;
                sess.is_foreground = is_fg;
                sess.in_sidebar = in_sb;
                if is_fg && !was_fg {
                    sess.fg_entered_at = Some(now);
                } else if !is_fg {
                    sess.fg_entered_at = None;
                }
                if !best_title.is_empty() {
                    sess.title = best_title;
                }

                // 仅在“当前会话”本身推进时重置该会话的静默计时；切页（is_foreground 翻转）绝不重置！
                if let Some(p) = progress {
                    if p.turn_user_idx != sess.turn_user_idx {
                        // 开启了新一轮对话
                        sess.turn_user_idx = p.turn_user_idx;
                        sess.max_step_idx = p.max_step_idx;
                        sess.turn_payload_bytes = p.turn_payload_bytes;
                        sess.last_signature = p.signature;
                        sess.last_progress_instant = now;
                        sess.last_progress_epoch_ms = now_epoch_ms;
                        sess.stalled_alerted_turn = None;
                    } else if p.signature != sess.last_signature {
                        // 当前轮收到新内容 / 回复数据增长 / 工具步骤推进
                        sess.max_step_idx = p.max_step_idx;
                        sess.turn_payload_bytes = p.turn_payload_bytes;
                        sess.last_signature = p.signature;
                        sess.last_progress_instant = now;
                        sess.last_progress_epoch_ms = now_epoch_ms;
                        sess.stalled_alerted_turn = None;
                    }
                }

                // 前台页面针对该会话的 DOM 文本进展、命令执行态与手动取消/重置计时同步
                if let Some(rep) = fg_rep {
                    if rep.timer_reset_seq > sess.last_timer_reset_seq {
                        // 用户主动取消本次重试或触发手动重置：后端同步从 0 开始重新计时
                        sess.last_timer_reset_seq = rep.timer_reset_seq;
                        sess.last_progress_instant = now;
                        sess.last_progress_epoch_ms = now_epoch_ms;
                        sess.stalled_alerted_turn = None;
                    } else if rep.timer_reset_seq < sess.last_timer_reset_seq {
                        // 页面重载或脚本热升级导致本地序号归零时仅对齐基准，绝不误清静默计时
                        sess.last_timer_reset_seq = rep.timer_reset_seq;
                    }
                    let in_fg_settle = rep.dom_settling
                        || sess
                            .fg_entered_at
                            .map(|t| now.saturating_duration_since(t) < Duration::from_secs(FG_DOM_SETTLE_SEC))
                            .unwrap_or(false);
                    if !rep.dom_sig.is_empty() {
                        if sess.last_dom_sig.is_empty() || in_fg_settle {
                            // 刚切回前台或 DOM 渲染/汉化/翻译稳定期内仅对齐基线，绝不误清静默计时！
                            sess.last_dom_sig = rep.dom_sig.clone();
                        } else if rep.dom_sig != sess.last_dom_sig {
                            sess.last_dom_sig = rep.dom_sig.clone();
                            sess.last_progress_instant = now;
                            sess.last_progress_epoch_ms = now_epoch_ms;
                            sess.stalled_alerted_turn = None;
                        }
                    }
                    sess.tool_running = rep.is_tool_running();
                    if sess.tool_running {
                        let since = *sess.tool_running_since.get_or_insert(now);
                        if now.saturating_duration_since(since)
                            < Duration::from_secs(MAX_TOOL_PAUSE_SEC)
                        {
                            sess.last_progress_instant = now;
                            sess.last_progress_epoch_ms = now_epoch_ms;
                        }
                    } else {
                        sess.tool_running_since = None;
                    }
                } else {
                    // 切到后台时清空 last_dom_sig 基线（避免切回来时把旧 DOM 误算成“新变化”而清零计时！）
                    sess.last_dom_sig.clear();
                    sess.tool_running = false;
                    sess.tool_running_since = None;
                }
            } else {
                let (turn_user_idx, max_step_idx, turn_payload_bytes, last_signature) =
                    if let Some(p) = progress {
                        (
                            p.turn_user_idx,
                            p.max_step_idx,
                            p.turn_payload_bytes,
                            p.signature,
                        )
                    } else {
                        (-1, -1, 0, String::new())
                    };
                let initial_dom_sig = fg_rep
                    .map(|r| r.dom_sig.clone())
                    .unwrap_or_default();
                let tool_running = fg_rep.is_some_and(PageWatchdogReport::is_tool_running);
                self.sessions.insert(
                    cid.clone(),
                    MonitoredSession {
                        conv_id: cid.clone(),
                        title: clean_title(&best_title, &cid),
                        turn_user_idx,
                        max_step_idx,
                        turn_payload_bytes,
                        last_signature,
                        last_dom_sig: initial_dom_sig,
                        fg_entered_at: if is_fg { Some(now) } else { None },
                        last_progress_instant: now,
                        last_progress_epoch_ms: now_epoch_ms,
                        is_foreground: is_fg,
                        in_sidebar: in_sb,
                        tool_running,
                        tool_running_since: if tool_running { Some(now) } else { None },
                        stalled_alerted_turn: None,
                        missed_running_ticks: 0,
                        last_timer_reset_seq: fg_rep.map(|r| r.timer_reset_seq).unwrap_or(0),
                    },
                );
            }
        }

        // 3. 清理已不再运行的会话（明确已结束/IDLE 的立即移除；其他短暂丢失保留 2 个心跳宽限防切页闪烁）
        let mut to_remove = Vec::new();
        for (cid, sess) in self.sessions.iter_mut() {
            if !active_set.contains(cid) {
                sess.is_foreground = fg_open_ids.contains(cid);
                sess.in_sidebar = false;
                let confirmed_ended =
                    definitely_idle_ids.contains(cid) || get_db_status(cid) == DbConversationStatus::Idle;
                if confirmed_ended {
                    to_remove.push(cid.clone());
                } else {
                    sess.missed_running_ticks = sess.missed_running_ticks.saturating_add(1);
                    if sess.missed_running_ticks >= IDLE_GRACE_TICKS {
                        to_remove.push(cid.clone());
                    }
                }
            }
        }
        for cid in to_remove {
            self.sessions.remove(&cid);
        }

        // 当误报源（DB/侧栏/前台）已彻底不再提及某会话时，清理其结束指纹缓存防止内存累积
        self.confirmed_idle_sigs.retain(|cid, _| {
            db_running_map.contains_key(cid)
                || sidebar_map.contains_key(cid)
                || fg_open_ids.contains(cid)
        });

        // 4. 生成快照与去重卡顿提醒
        let threshold_sec = cfg.watchdog_idle_sec.max(10);
        let mut views = Vec::with_capacity(self.sessions.len());
        let mut stalled_bg = Vec::new();
        let mut new_alerts = Vec::new();

        for sess in self.sessions.values_mut() {
            let idle_sec = now
                .saturating_duration_since(sess.last_progress_instant)
                .as_secs();
            let is_stalled = cfg.watchdog_enabled && idle_sec >= threshold_sec as u64;
            let short_id = short_conv_id(&sess.conv_id);
            let display_title = clean_title(&sess.title, &sess.conv_id);

            if is_stalled && sess.stalled_alerted_turn != Some(sess.turn_user_idx) {
                sess.stalled_alerted_turn = Some(sess.turn_user_idx);
                let turn_label = if sess.turn_user_idx >= 0 {
                    format!("（步骤 #{} 轮次）", sess.turn_user_idx)
                } else {
                    String::new()
                };
                let message = if sess.is_foreground {
                    format!(
                        "当前会话「{display_title}」({short_id}){turn_label}已静默 {idle_sec}s，确认目标一致后将自动恢复"
                    )
                } else {
                    format!(
                        "侧栏会话「{display_title}」({short_id}){turn_label}已静默 {idle_sec}s，疑似卡住（请切入该会话确认）"
                    )
                };
                new_alerts.push(StallAlert {
                    conversation_id: sess.conv_id.clone(),
                    short_id: short_id.clone(),
                    title: display_title.clone(),
                    turn_user_idx: sess.turn_user_idx,
                    idle_sec,
                    is_foreground: sess.is_foreground,
                    message,
                });
            }

            let view = MonitoredSessionView {
                conversation_id: sess.conv_id.clone(),
                short_id,
                title: display_title,
                turn_user_idx: sess.turn_user_idx,
                max_step_idx: sess.max_step_idx,
                turn_payload_bytes: sess.turn_payload_bytes,
                signature: sess.last_signature.clone(),
                idle_sec,
                idle_threshold_sec: threshold_sec,
                is_foreground: sess.is_foreground,
                in_sidebar: sess.in_sidebar,
                tool_running: sess.tool_running,
                is_stalled,
                alerted: sess.stalled_alerted_turn == Some(sess.turn_user_idx),
                last_progress_epoch_ms: sess.last_progress_epoch_ms,
                acked_timer_reset_seq: sess.last_timer_reset_seq,
            };
            if view.is_stalled && !view.is_foreground {
                stalled_bg.push(view.clone());
            }
            views.push(view);
        }

        // 排序：疑似卡住置顶，其次按静默时长倒序
        views.sort_by(|a, b| {
            b.is_stalled
                .cmp(&a.is_stalled)
                .then_with(|| b.idle_sec.cmp(&a.idle_sec))
                .then_with(|| a.conversation_id.cmp(&b.conversation_id))
        });
        stalled_bg.sort_by(|a, b| b.idle_sec.cmp(&a.idle_sec));

        let snap = WatchdogMonitorSnapshot {
            watchdog_enabled: cfg.watchdog_enabled,
            idle_threshold_sec: threshold_sec,
            updated_at_epoch_ms: now_epoch_ms,
            sessions: views,
            stalled_background: stalled_bg,
        };
        self.last_snapshot = snap.clone();
        (snap, new_alerts)
    }
}

static GLOBAL_MONITOR: OnceLock<Mutex<WatchdogMonitor>> = OnceLock::new();

fn global_monitor() -> &'static Mutex<WatchdogMonitor> {
    GLOBAL_MONITOR.get_or_init(|| Mutex::new(WatchdogMonitor::default()))
}

/// 由后台心跳调用：读取本地运行中会话列表 + 页面上报，推进全会话独立计时并返回最新快照与新增卡顿提醒
pub fn poll_all_running_sessions(
    cfg: &EnhancementConfig,
    page_reports: &[PageWatchdogReport],
    is_current: impl FnOnce() -> bool,
) -> (WatchdogMonitorSnapshot, Vec<StallAlert>) {
    let db_running = usage::list_running_conversations();
    let now = Instant::now();
    let now_epoch_ms = chrono::Utc::now().timestamp_millis();
    let Ok(mut guard) = global_monitor().lock() else {
        return (WatchdogMonitorSnapshot::default(), Vec::new());
    };
    if !is_current() {
        return (guard.snapshot(), Vec::new());
    }
    guard.poll_with_inputs(
        now,
        now_epoch_ms,
        cfg,
        &db_running,
        page_reports,
        usage::read_turn_progress,
        usage::lookup_conversation_title,
        usage::lookup_conversation_run_status,
    )
}

/// 获取最近一次全会话监控快照（供工具箱前端 UI 展示）
pub fn get_latest_snapshot() -> WatchdogMonitorSnapshot {
    global_monitor()
        .lock()
        .map(|g| g.snapshot())
        .unwrap_or_default()
}

/// 关闭防卡死时重置全局监控状态，清理过期会话计时与快照
pub fn reset_global_monitor() {
    if let Ok(mut guard) = global_monitor().lock() {
        guard.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_progress(cid: &str, turn: i64, bytes: i64) -> TurnProgress {
        TurnProgress {
            conversation_id: cid.to_string(),
            turn_user_idx: turn,
            max_step_idx: turn + 1,
            turn_step_count: 2,
            turn_payload_bytes: bytes,
            turn_meta_bytes: 100,
            turn_status_checksum: 8,
            latest_step_type: 15,
            latest_step_status: 8,
            latest_payload_bytes: bytes,
            signature: format!("{cid}|u={turn}|p={bytes}"),
        }
    }

    #[test]
    fn independent_timers_survive_page_switch_and_alert_sidebar_stalls() {
        let mut mon = WatchdogMonitor::default();
        let mut cfg = EnhancementConfig::default();
        cfg.watchdog_enabled = true;
        cfg.watchdog_idle_sec = 30;

        let t0 = Instant::now();
        let db_running = vec![
            RunningConversationSummary {
                conversation_id: "conv-a-11111111".into(),
                title: "前端重构任务".into(),
                project_id: "p1".into(),
            },
            RunningConversationSummary {
                conversation_id: "conv-b-22222222".into(),
                title: "后端接口排查".into(),
                project_id: "p1".into(),
            },
        ];

        // T=0: 前台在 conv-a，侧栏有 conv-b
        let rep0 = vec![PageWatchdogReport {
            conv_id: "conv-a-11111111".into(),
            title: "前端重构任务".into(),
            running: true,
            dom_sig: "dom-a-1".into(),
            sidebar_running: vec![
                SidebarRunningItem {
                    conv_id: "conv-a-11111111".into(),
                    title: "前端重构任务".into(),
                },
                SidebarRunningItem {
                    conv_id: "conv-b-22222222".into(),
                    title: "后端接口排查".into(),
                },
            ],
            ..Default::default()
        }];
        let (snap0, alerts0) = mon.poll_with_inputs(
            t0,
            1_000_000,
            &cfg,
            &db_running,
            &rep0,
            |cid| match cid {
                "conv-a-11111111" => Some(mk_progress(cid, 10, 61000)),
                "conv-b-22222222" => Some(mk_progress(cid, 20, 5000)),
                _ => None,
            },
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert_eq!(snap0.sessions.len(), 2);
        assert!(alerts0.is_empty());

        // T=15s: 用户切换到 conv-b！此时 conv-a 变后台，conv-b 后台载荷增长（5000 -> 9000）
        // 预期：conv-a 计时绝不清空（保持 15s），conv-b 重置为 0s！
        let rep15 = vec![PageWatchdogReport {
            conv_id: "conv-b-22222222".into(),
            title: "后端接口排查".into(),
            running: true,
            dom_sig: "dom-b-1".into(),
            sidebar_running: rep0[0].sidebar_running.clone(),
            ..Default::default()
        }];
        let (snap15, alerts15) = mon.poll_with_inputs(
            t0 + Duration::from_secs(15),
            1_015_000,
            &cfg,
            &db_running,
            &rep15,
            |cid| match cid {
                "conv-a-11111111" => Some(mk_progress(cid, 10, 61000)),
                "conv-b-22222222" => Some(mk_progress(cid, 20, 9000)),
                _ => None,
            },
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert!(alerts15.is_empty());
        let sa15 = snap15
            .sessions
            .iter()
            .find(|s| s.conversation_id == "conv-a-11111111")
            .unwrap();
        let sb15 = snap15
            .sessions
            .iter()
            .find(|s| s.conversation_id == "conv-b-22222222")
            .unwrap();
        assert_eq!(sa15.idle_sec, 15, "切离 conv-a 后计时器绝不能清空");
        assert!(!sa15.is_foreground);
        assert_eq!(sb15.idle_sec, 0, "conv-b 有真实载荷进展应重置为 0");
        assert!(sb15.is_foreground);

        // T=32s: 用户仍在 conv-b；conv-a 已静默 32s >= 30s，应触发侧栏卡顿提醒且点名「前端重构任务」
        let (snap32, alerts32) = mon.poll_with_inputs(
            t0 + Duration::from_secs(32),
            1_032_000,
            &cfg,
            &db_running,
            &rep15,
            |cid| match cid {
                "conv-a-11111111" => Some(mk_progress(cid, 10, 61000)),
                "conv-b-22222222" => Some(mk_progress(cid, 20, 9000)),
                _ => None,
            },
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert_eq!(alerts32.len(), 1);
        assert_eq!(alerts32[0].conversation_id, "conv-a-11111111");
        assert!(!alerts32[0].is_foreground);
        assert!(alerts32[0].message.contains("前端重构任务"));
        assert_eq!(snap32.stalled_background.len(), 1);
        assert_eq!(snap32.stalled_background[0].conversation_id, "conv-a-11111111");

        // T=35s: 用户切回 conv-a（同一轮无新进展）-> 计时器必须继续累加至 35s，绝不清零，且不重复刷屏告警！
        let (snap35, alerts35) = mon.poll_with_inputs(
            t0 + Duration::from_secs(35),
            1_035_000,
            &cfg,
            &db_running,
            &rep0,
            |cid| match cid {
                "conv-a-11111111" => Some(mk_progress(cid, 10, 61000)),
                "conv-b-22222222" => Some(mk_progress(cid, 20, 9000)),
                _ => None,
            },
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert!(alerts35.is_empty(), "同一轮次已提醒过不应重复刷屏");
        let sa35 = snap35
            .sessions
            .iter()
            .find(|s| s.conversation_id == "conv-a-11111111")
            .unwrap();
        assert_eq!(sa35.idle_sec, 35, "切回 conv-a 时不能清零计时");
        assert!(sa35.is_foreground);

        // T=40s: conv-a 收到后台载荷增长（61000 -> 83000）-> 仅 conv-a 重置为 0，conv-b 继续涨至 25s
        let (snap40, _) = mon.poll_with_inputs(
            t0 + Duration::from_secs(40),
            1_040_000,
            &cfg,
            &db_running,
            &rep0,
            |cid| match cid {
                "conv-a-11111111" => Some(mk_progress(cid, 10, 83000)),
                "conv-b-22222222" => Some(mk_progress(cid, 20, 9000)),
                _ => None,
            },
            |_| None,
            |_| DbConversationStatus::Running,
        );
        let sa40 = snap40
            .sessions
            .iter()
            .find(|s| s.conversation_id == "conv-a-11111111")
            .unwrap();
        let sb40 = snap40
            .sessions
            .iter()
            .find(|s| s.conversation_id == "conv-b-22222222")
            .unwrap();
        assert_eq!(sa40.idle_sec, 0);
        assert_eq!(sb40.idle_sec, 25);
    }

    #[test]
    fn db_idle_immediately_vetoes_stale_sidebar_running_report() {
        let mut mon = WatchdogMonitor::default();
        let mut cfg = EnhancementConfig::default();
        cfg.watchdog_enabled = true;
        cfg.watchdog_idle_sec = 30;
        let t0 = Instant::now();

        // 侧栏误报已结束会话 conv-done，但数据库明确返回 Idle
        let rep = vec![PageWatchdogReport {
            conv_id: "conv-other-1111".into(),
            title: "当前窗口".into(),
            running: true,
            sidebar_running: vec![SidebarRunningItem {
                conv_id: "conv-done-5238".into(),
                title: "微信小程序电极柱伤害异常".into(),
            }],
            ..Default::default()
        }];

        let (snap, alerts) = mon.poll_with_inputs(
            t0 + Duration::from_secs(150),
            1_150_000,
            &cfg,
            &[],
            &rep,
            |cid| Some(mk_progress(cid, 10, 20000)),
            |_| None,
            |cid| match cid {
                "conv-done-5238" => DbConversationStatus::Idle,
                _ => DbConversationStatus::Running,
            },
        );
        assert!(
            snap.sessions
                .iter()
                .all(|s| s.conversation_id != "conv-done-5238"),
            "DB 已明确为 Idle 的会话绝不能被侧栏误报拉入监控"
        );
        assert!(snap.stalled_background.is_empty());
        assert!(alerts.is_empty());
    }

    #[test]
    fn foreground_idle_veto_persists_after_switching_away_until_new_progress() {
        let mut mon = WatchdogMonitor::default();
        let mut cfg = EnhancementConfig::default();
        cfg.watchdog_enabled = true;
        cfg.watchdog_idle_sec = 30;
        let t0 = Instant::now();

        // 模拟极端情况：conv-stale 在 DB 异常残留 RUNNING 且侧栏也上报
        let stale_db = vec![RunningConversationSummary {
            conversation_id: "conv-stale-9999".into(),
            title: "已结束但残留的会话".into(),
            project_id: "p1".into(),
        }];

        // T=0..35s: 用户在别的窗口，conv-stale 静默超 30s 触发侧栏卡顿
        let rep_other = vec![PageWatchdogReport {
            conv_id: "conv-other-1111".into(),
            title: "别的窗口".into(),
            running: true,
            sidebar_running: vec![SidebarRunningItem {
                conv_id: "conv-stale-9999".into(),
                title: "已结束但残留的会话".into(),
            }],
            ..Default::default()
        }];
        let _ = mon.poll_with_inputs(
            t0,
            1_000_000,
            &cfg,
            &stale_db,
            &rep_other,
            |cid| Some(mk_progress(cid, 5, 1000)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        let (snap35, _) = mon.poll_with_inputs(
            t0 + Duration::from_secs(35),
            1_035_000,
            &cfg,
            &stale_db,
            &rep_other,
            |cid| Some(mk_progress(cid, 5, 1000)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert_eq!(snap35.stalled_background.len(), 1);

        // T=38s & T=41s: 用户切进 conv-stale，前台连续 2 次未检测到生成或工具执行
        let rep_stale_fg_idle = vec![PageWatchdogReport {
            conv_id: "conv-stale-9999".into(),
            title: "已结束但残留的会话".into(),
            running: false,
            sidebar_running: vec![SidebarRunningItem {
                conv_id: "conv-stale-9999".into(),
                title: "已结束但残留的会话".into(),
            }],
            ..Default::default()
        }];
        let _ = mon.poll_with_inputs(
            t0 + Duration::from_secs(38),
            1_038_000,
            &cfg,
            &stale_db,
            &rep_stale_fg_idle,
            |cid| Some(mk_progress(cid, 5, 1000)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        let (snap41, _) = mon.poll_with_inputs(
            t0 + Duration::from_secs(41),
            1_041_000,
            &cfg,
            &stale_db,
            &rep_stale_fg_idle,
            |cid| Some(mk_progress(cid, 5, 1000)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert!(
            snap41
                .sessions
                .iter()
                .all(|s| s.conversation_id != "conv-stale-9999"),
            "前台连续确认未运行后，应立刻移出监控"
        );

        // T=44s: 用户切回别的窗口！虽然 DB 和侧栏仍残留，但进度指纹未变，绝不能死灰复燃
        let (snap44, alerts44) = mon.poll_with_inputs(
            t0 + Duration::from_secs(44),
            1_044_000,
            &cfg,
            &stale_db,
            &rep_other,
            |cid| Some(mk_progress(cid, 5, 1000)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert!(
            snap44
                .sessions
                .iter()
                .all(|s| s.conversation_id != "conv-stale-9999"),
            "切回别的窗口后不应再次复发侧栏卡顿"
        );
        assert!(snap44.stalled_background.is_empty());
        assert!(alerts44.is_empty());

        // T=50s: conv-stale 发起了新一轮对话（turn 5 -> 6），屏蔽自动解除并恢复正常监控
        let (snap50, _) = mon.poll_with_inputs(
            t0 + Duration::from_secs(50),
            1_050_000,
            &cfg,
            &stale_db,
            &rep_other,
            |cid| match cid {
                "conv-stale-9999" => Some(mk_progress(cid, 6, 1500)),
                _ => Some(mk_progress(cid, 5, 1000)),
            },
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert!(
            snap50
                .sessions
                .iter()
                .any(|s| s.conversation_id == "conv-stale-9999"),
            "发起新一轮后应自动恢复监控"
        );
    }

    #[test]
    fn switching_back_during_dom_settle_does_not_reset_stalled_timer() {
        let mut mon = WatchdogMonitor::default();
        let mut cfg = EnhancementConfig::default();
        cfg.watchdog_enabled = true;
        cfg.watchdog_idle_sec = 120;
        let t0 = Instant::now();

        let db_running = vec![RunningConversationSummary {
            conversation_id: "conv-stalled-c9ad".into(),
            title: "电脑性能优化指南".into(),
            project_id: "p1".into(),
        }];

        // T=0: 会话在后台
        let rep_bg = vec![PageWatchdogReport {
            conv_id: "conv-other-2ced".into(),
            title: "其他窗口".into(),
            running: true,
            sidebar_running: vec![SidebarRunningItem {
                conv_id: "conv-stalled-c9ad".into(),
                title: "电脑性能优化指南".into(),
            }],
            ..Default::default()
        }];
        let _ = mon.poll_with_inputs(
            t0,
            1_000_000,
            &cfg,
            &db_running,
            &rep_bg,
            |cid| Some(mk_progress(cid, 12, 43340)),
            |_| None,
            |_| DbConversationStatus::Running,
        );

        // T=121s: 切回 conv-stalled-c9ad，首帧 DOM 还在渲染中
        let rep_fg_1 = vec![PageWatchdogReport {
            conv_id: "conv-stalled-c9ad".into(),
            title: "电脑性能优化指南".into(),
            running: true,
            dom_sig: "100:2:partial-loading".into(),
            dom_settling: true,
            ..Default::default()
        }];
        let (snap121, _) = mon.poll_with_inputs(
            t0 + Duration::from_secs(121),
            1_121_000,
            &cfg,
            &db_running,
            &rep_fg_1,
            |cid| Some(mk_progress(cid, 12, 43340)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        let s121 = snap121
            .sessions
            .iter()
            .find(|s| s.conversation_id == "conv-stalled-c9ad")
            .unwrap();
        assert_eq!(s121.idle_sec, 121);
        assert!(s121.is_stalled);

        // T=124s（切入前台后 3s，仍在稳定期内）：页面渲染/汉化/翻译完成导致 dom_sig 变化
        let rep_fg_2 = vec![PageWatchdogReport {
            conv_id: "conv-stalled-c9ad".into(),
            title: "电脑性能优化指南".into(),
            running: true,
            dom_sig: "8500:40:full-rendered-localized".into(),
            dom_settling: false,
            ..Default::default()
        }];
        let (snap124, _) = mon.poll_with_inputs(
            t0 + Duration::from_secs(124),
            1_124_000,
            &cfg,
            &db_running,
            &rep_fg_2,
            |cid| Some(mk_progress(cid, 12, 43340)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        let s124 = snap124
            .sessions
            .iter()
            .find(|s| s.conversation_id == "conv-stalled-c9ad")
            .unwrap();
        assert_eq!(
            s124.idle_sec, 124,
            "切回卡死会话后稳定期内的 DOM 渲染/汉化变化绝不能把计时器清零"
        );
        assert!(s124.is_stalled);
    }

    #[test]
    fn latest_done_step_does_not_mask_parallel_tool_activity() {
        let mut cfg = EnhancementConfig::default();
        cfg.watchdog_enabled = true;
        cfg.watchdog_idle_sec = 120;
        let t0 = Instant::now();
        let cid = "conv-parallel-tools";
        let mut progress = mk_progress(cid, 12, 43340);
        progress.max_step_idx = 14;
        progress.turn_step_count = 3;
        progress.latest_step_status = 3; // Step 14 is DONE while step 13 is still running.
        progress.turn_status_checksum = 14 * 8 + 15 * 3;

        for (tool_stop_visible, tool_running_badge) in [(false, true), (true, false)] {
            let mut mon = WatchdogMonitor::default();
            let report = PageWatchdogReport {
                conv_id: cid.into(),
                tool_stop_visible,
                tool_running_badge,
                dom_sig: "stable-dom".into(),
                ..Default::default()
            };
            for elapsed in [0, 125] {
                let (snapshot, alerts) = mon.poll_with_inputs(
                    t0 + Duration::from_secs(elapsed),
                    1_000_000 + elapsed as i64 * 1000,
                    &cfg,
                    &[],
                    std::slice::from_ref(&report),
                    |_| Some(progress.clone()),
                    |_| None,
                    |_| DbConversationStatus::Running,
                );
                let [session] = snapshot.sessions.as_slice() else {
                    panic!("the page's tool activity should keep the session monitored");
                };
                assert!(session.tool_running);
                assert_eq!(session.idle_sec, 0);
                assert!(!session.is_stalled);
                assert!(alerts.is_empty());
            }
        }
    }

    #[test]
    fn user_cancel_timer_reset_seq_restarts_backend_idle_from_zero() {
        let mut mon = WatchdogMonitor::default();
        let mut cfg = EnhancementConfig::default();
        cfg.watchdog_enabled = true;
        cfg.watchdog_idle_sec = 120;
        let t0 = Instant::now();

        let db_running = vec![RunningConversationSummary {
            conversation_id: "conv-cancel-test".into(),
            title: "取消重试计时验证".into(),
            project_id: "p1".into(),
        }];

        let base_rep = PageWatchdogReport {
            conv_id: "conv-cancel-test".into(),
            title: "取消重试计时验证".into(),
            running: true,
            dom_sig: "stable-dom".into(),
            timer_reset_seq: 0,
            ..Default::default()
        };

        // T=0 -> T=125s：会话静默超时，进入 is_stalled
        let _ = mon.poll_with_inputs(
            t0,
            1_000_000,
            &cfg,
            &db_running,
            &[base_rep.clone()],
            |cid| Some(mk_progress(cid, 5, 1024)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        let (snap125, alerts125) = mon.poll_with_inputs(
            t0 + Duration::from_secs(125),
            1_125_000,
            &cfg,
            &db_running,
            &[base_rep.clone()],
            |cid| Some(mk_progress(cid, 5, 1024)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert_eq!(alerts125.len(), 1);
        assert!(snap125.sessions[0].is_stalled);
        assert_eq!(snap125.sessions[0].acked_timer_reset_seq, 0);

        // T=126s：用户点击「取消本次重试」，前端上报 timer_reset_seq = 1
        let mut cancel_rep = base_rep.clone();
        cancel_rep.timer_reset_seq = 1;
        let (snap126, alerts126) = mon.poll_with_inputs(
            t0 + Duration::from_secs(126),
            1_126_000,
            &cfg,
            &db_running,
            &[cancel_rep.clone()],
            |cid| Some(mk_progress(cid, 5, 1024)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert!(alerts126.is_empty());
        assert_eq!(snap126.sessions[0].idle_sec, 0, "取消后后端静默计时必须归零");
        assert!(!snap126.sessions[0].is_stalled);
        assert_eq!(snap126.sessions[0].acked_timer_reset_seq, 1);

        // T=131s（过 5 秒）：必须仅累计到 5s，绝不会再次触发卡顿或重试！
        let (snap131, alerts131) = mon.poll_with_inputs(
            t0 + Duration::from_secs(131),
            1_131_000,
            &cfg,
            &db_running,
            &[cancel_rep.clone()],
            |cid| Some(mk_progress(cid, 5, 1024)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert!(alerts131.is_empty());
        assert_eq!(snap131.sessions[0].idle_sec, 5);
        assert!(!snap131.sessions[0].is_stalled);

        // T=140s：若页面重载导致 timer_reset_seq 回落为 0，仅对齐基准，绝不误清计时
        let (snap140, _) = mon.poll_with_inputs(
            t0 + Duration::from_secs(140),
            1_140_000,
            &cfg,
            &db_running,
            &[base_rep.clone()],
            |cid| Some(mk_progress(cid, 5, 1024)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert_eq!(snap140.sessions[0].idle_sec, 14);
        assert_eq!(snap140.sessions[0].acked_timer_reset_seq, 0);

        // T=246s（自取消后再次满 120s）：应再次触发卡顿告警
        let (snap246, alerts246) = mon.poll_with_inputs(
            t0 + Duration::from_secs(246),
            1_246_000,
            &cfg,
            &db_running,
            &[base_rep],
            |cid| Some(mk_progress(cid, 5, 1024)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert_eq!(snap246.sessions[0].idle_sec, 120);
        assert!(snap246.sessions[0].is_stalled);
        assert_eq!(alerts246.len(), 1);
    }

    #[test]
    fn reset_clears_stale_sessions_and_snapshot_when_disabled() {
        let mut mon = WatchdogMonitor::default();
        let cfg = EnhancementConfig {
            watchdog_enabled: true,
            watchdog_idle_sec: 60,
            ..Default::default()
        };
        let t0 = Instant::now();
        let db_running = vec![RunningConversationSummary {
            conversation_id: "conv-reset".to_string(),
            title: "Reset Test".to_string(),
            project_id: String::new(),
        }];
        let rep = PageWatchdogReport {
            conv_id: "conv-reset".to_string(),
            title: "Reset Test".to_string(),
            running: true,
            ..Default::default()
        };

        let (snap0, _) = mon.poll_with_inputs(
            t0,
            1_000_000,
            &cfg,
            &db_running,
            &[rep.clone()],
            |cid| Some(mk_progress(cid, 1, 512)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert!(snap0.watchdog_enabled);
        assert_eq!(snap0.sessions.len(), 1);

        // 关闭防卡死后重置，快照应恢复空默认值
        mon.reset();
        let cleared = mon.snapshot();
        assert!(!cleared.watchdog_enabled);
        assert!(cleared.sessions.is_empty());
        assert!(cleared.stalled_background.is_empty());

        // 很久之后重新开启防卡死，旧会话应从 0s 重新计时而不是立刻超时
        let (snap_restarted, alerts) = mon.poll_with_inputs(
            t0 + Duration::from_secs(600),
            1_600_000,
            &cfg,
            &db_running,
            &[rep],
            |cid| Some(mk_progress(cid, 1, 512)),
            |_| None,
            |_| DbConversationStatus::Running,
        );
        assert!(alerts.is_empty());
        assert_eq!(snap_restarted.sessions.len(), 1);
        assert_eq!(snap_restarted.sessions[0].idle_sec, 0);
        assert!(!snap_restarted.sessions[0].is_stalled);
    }
}

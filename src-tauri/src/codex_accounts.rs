use crate::accounts::hidden_command;
use crate::models::{
    AppStateData, CcSwitchImportResult, CodexAccountProfile, CodexAccountQuota,
    CodexHistoryUnifyResult, CodexLiveStatus, CodexQuotaWindow, CodexSwitchResult,
};
use crate::proxy;
use crate::storage::{atomic_write, codex_backups_dir, codex_vaults_dir, save_state};
use base64::engine::general_purpose::{STANDARD as B64_STD, URL_SAFE_NO_PAD as B64_URL};
use base64::Engine;
use chrono::Utc;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use toml_edit::{value, DocumentMut, Item, Table};
use uuid::Uuid;

/// 统一写入 ~/.codex/config.toml 的固定 model_provider 名称（避免切换账号后因 provider 名不同隐藏历史对话）
pub const UNIFIED_PROVIDER_ID: &str = "custom";

const PRESET_COLORS: [&str; 6] = [
    "#38bdf8", "#34d399", "#a78bfa", "#f59e0b", "#f472b6", "#60a5fa",
];

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum CodexVaultPayload {
    OAuth {
        auth_json_raw: String,
        saved_at: String,
    },
    Api {
        api_key: String,
        saved_at: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct ParsedLiveAuth {
    pub auth_mode: String,
    pub email: Option<String>,
    pub plan_type: Option<String>,
    pub chatgpt_account_id: Option<String>,
    pub last_refresh_ms: Option<i64>,
    pub has_api_key: bool,
    pub raw: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct ParsedLiveConfig {
    model_provider: Option<String>,
    base_url: Option<String>,
    model: Option<String>,
    reasoning_effort: Option<String>,
    codex_cli_path: Option<String>,
}

pub fn codex_home_dir() -> PathBuf {
    if let Ok(env_home) = std::env::var("CODEX_HOME") {
        let trimmed = env_home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    home_dir().join(".codex")
}

pub fn cc_switch_dir() -> PathBuf {
    home_dir().join(".cc-switch")
}

fn home_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        if !profile.trim().is_empty() {
            return PathBuf::from(profile);
        }
    }
    directories::UserDirs::new()
        .map(|u| u.home_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn vault_file_path(vault_dir: &Path, account_id: &str) -> PathBuf {
    vault_dir.join(format!("{account_id}.bin"))
}

pub fn delete_vault_file(account_id: &str) {
    let p = vault_file_path(&codex_vaults_dir(), account_id);
    let _ = fs::remove_file(p);
}

#[cfg(windows)]
fn encrypt_vault_bytes(plain: &[u8]) -> Result<Vec<u8>, String> {
    crate::accounts::win_cred::dpapi_encrypt(plain)
}

#[cfg(windows)]
fn decrypt_vault_bytes(cipher: &[u8]) -> Result<Vec<u8>, String> {
    crate::accounts::win_cred::dpapi_decrypt(cipher)
}

#[cfg(not(windows))]
fn encrypt_vault_bytes(plain: &[u8]) -> Result<Vec<u8>, String> {
    Ok(plain.to_vec())
}

#[cfg(not(windows))]
fn decrypt_vault_bytes(cipher: &[u8]) -> Result<Vec<u8>, String> {
    Ok(cipher.to_vec())
}

fn save_vault_payload(
    vault_dir: &Path,
    account_id: &str,
    payload: &CodexVaultPayload,
) -> Result<(), String> {
    fs::create_dir_all(vault_dir).map_err(|e| format!("创建 Codex 保险箱目录失败: {e}"))?;
    let plain = serde_json::to_vec(payload).map_err(|e| format!("序列化 Codex 凭据失败: {e}"))?;
    let cipher = encrypt_vault_bytes(&plain)?;
    atomic_write(&vault_file_path(vault_dir, account_id), &cipher)
}

fn load_vault_payload(vault_dir: &Path, account_id: &str) -> Result<CodexVaultPayload, String> {
    let path = vault_file_path(vault_dir, account_id);
    if !path.exists() {
        return Err("该 Codex 账号尚未保存凭据快照".to_string());
    }
    let cipher = fs::read(&path).map_err(|e| format!("读取 Codex 加密凭据失败: {e}"))?;
    let plain = decrypt_vault_bytes(&cipher)?;
    serde_json::from_slice(&plain).map_err(|e| format!("解析 Codex 加密凭据失败: {e}"))
}

/// 纯本地解析 JWT（不联网、不验签，仅提取 email / chatgpt_plan_type / chatgpt_account_id 供界面展示与回写匹配）
fn decode_jwt_payload(jwt: &str) -> Option<Value> {
    let mut parts = jwt.split('.');
    let _header = parts.next()?;
    let payload_b64 = parts.next()?;
    let decoded = B64_URL
        .decode(payload_b64)
        .or_else(|_| {
            // 兼容带 padding 或标准 base64 的情况
            let normalized = payload_b64.replace('-', "+").replace('_', "/");
            let pad = (4 - normalized.len() % 4) % 4;
            let padded = format!("{normalized}{}", "=".repeat(pad));
            B64_STD.decode(padded)
        })
        .ok()?;
    serde_json::from_slice(&decoded).ok()
}

fn extract_jwt_identity(jwt: &str) -> (Option<String>, Option<String>, Option<String>) {
    let Some(payload) = decode_jwt_payload(jwt) else {
        return (None, None, None);
    };
    let auth_claim = payload.get("https://api.openai.com/auth");
    let profile_claim = payload.get("https://api.openai.com/profile");

    let email = payload
        .get("email")
        .and_then(Value::as_str)
        .or_else(|| {
            profile_claim
                .and_then(|p| p.get("email"))
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let plan_type = auth_claim
        .and_then(|a| a.get("chatgpt_plan_type"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let account_id = auth_claim
        .and_then(|a| a.get("chatgpt_account_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    (email, plan_type, account_id)
}

pub fn parse_auth_json_str(raw: &str) -> Result<ParsedLiveAuth, String> {
    let val: Value =
        serde_json::from_str(raw).map_err(|e| format!("解析 auth.json 失败: {e}"))?;
    let mut info = ParsedLiveAuth {
        auth_mode: "none".to_string(),
        raw: Some(raw.to_string()),
        ..Default::default()
    };

    let api_key = val
        .get("OPENAI_API_KEY")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    info.has_api_key = api_key.is_some();
    info.last_refresh_ms = val
        .get("last_refresh")
        .and_then(Value::as_str)
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s.trim()).ok())
        .map(|dt| dt.timestamp_millis());

    let auth_mode_raw = val
        .get("auth_mode")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_lowercase();

    let tokens = val.get("tokens").and_then(Value::as_object);
    if let Some(tok) = tokens {
        let mut acct = tok
            .get("account_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let mut email = None;
        let mut plan = None;

        if let Some(id_tok) = tok.get("id_token").and_then(Value::as_str) {
            let (e, p, a) = extract_jwt_identity(id_tok);
            if email.is_none() {
                email = e;
            }
            if plan.is_none() {
                plan = p;
            }
            if acct.is_none() {
                acct = a;
            }
        }
        if let Some(acc_tok) = tok.get("access_token").and_then(Value::as_str) {
            let (e, p, a) = extract_jwt_identity(acc_tok);
            if email.is_none() {
                email = e;
            }
            if plan.is_none() {
                plan = p;
            }
            if acct.is_none() {
                acct = a;
            }
        }

        info.email = email;
        info.plan_type = plan;
        info.chatgpt_account_id = acct;
    }

    let has_oauth_tokens = tokens
        .map(|t| {
            t.get("refresh_token")
                .and_then(Value::as_str)
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
                || t.get("access_token")
                    .and_then(Value::as_str)
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
                || t.get("id_token")
                    .and_then(Value::as_str)
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
        })
        .unwrap_or(false);

    if auth_mode_raw == "apikey" || (info.has_api_key && !has_oauth_tokens) {
        info.auth_mode = "apikey".to_string();
    } else if auth_mode_raw == "chatgpt" || has_oauth_tokens {
        info.auth_mode = "chatgpt".to_string();
    } else if info.has_api_key {
        info.auth_mode = "apikey".to_string();
    }

    Ok(info)
}

fn read_live_auth(codex_dir: &Path) -> ParsedLiveAuth {
    let path = codex_dir.join("auth.json");
    let Ok(raw) = fs::read_to_string(&path) else {
        return ParsedLiveAuth {
            auth_mode: "none".to_string(),
            ..Default::default()
        };
    };
    parse_auth_json_str(&raw).unwrap_or_else(|_| ParsedLiveAuth {
        auth_mode: "none".to_string(),
        ..Default::default()
    })
}

fn read_live_config(codex_dir: &Path) -> ParsedLiveConfig {
    let path = codex_dir.join("config.toml");
    let Ok(raw) = fs::read_to_string(&path) else {
        return ParsedLiveConfig::default();
    };
    let Ok(doc) = raw.parse::<DocumentMut>() else {
        return ParsedLiveConfig::default();
    };

    let model_provider = doc
        .get("model_provider")
        .and_then(Item::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let model = doc
        .get("model")
        .and_then(Item::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let reasoning_effort = doc
        .get("model_reasoning_effort")
        .and_then(Item::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let provider_key = model_provider.as_deref().unwrap_or(UNIFIED_PROVIDER_ID);
    let base_url = doc
        .get("model_providers")
        .and_then(Item::as_table)
        .and_then(|t| t.get(provider_key))
        .and_then(Item::as_table)
        .and_then(|p| p.get("base_url"))
        .and_then(Item::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let codex_cli_path = doc
        .get("mcp_servers")
        .and_then(Item::as_table)
        .and_then(|m| m.get("node_repl"))
        .and_then(Item::as_table)
        .and_then(|n| n.get("env"))
        .and_then(Item::as_table)
        .and_then(|e| e.get("CODEX_CLI_PATH"))
        .and_then(Item::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    ParsedLiveConfig {
        model_provider,
        base_url,
        model,
        reasoning_effort,
        codex_cli_path,
    }
}

fn normalize_url_opt(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_lowercase())
}

fn validate_api_base_url(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("API Base URL 不能为空".to_string());
    }
    let parsed = tauri::Url::parse(trimmed).map_err(|_| "API Base URL 格式无效".to_string())?;
    if !matches!(parsed.scheme(), "https" | "http") || !parsed.has_host() {
        return Err("API Base URL 必须是有效的 http:// 或 https:// 地址".to_string());
    }
    Ok(trimmed.trim_end_matches('/').to_string())
}

fn match_live_account_id(
    accounts: &[CodexAccountProfile],
    active_hint: Option<&str>,
    live_auth: &ParsedLiveAuth,
    live_cfg: &ParsedLiveConfig,
) -> Option<String> {
    if live_auth.auth_mode == "chatgpt" {
        if let Some(acct_id) = live_auth.chatgpt_account_id.as_deref() {
            if let Some(found) = accounts.iter().find(|a| {
                a.kind == "oauth" && a.chatgpt_account_id.as_deref() == Some(acct_id)
            }) {
                return Some(found.id.clone());
            }
        }
        if let Some(em) = live_auth.email.as_deref() {
            let em_lower = em.to_lowercase();
            if let Some(found) = accounts.iter().find(|a| {
                a.kind == "oauth"
                    && a.email
                        .as_deref()
                        .map(|x| x.to_lowercase() == em_lower)
                        .unwrap_or(false)
            }) {
                return Some(found.id.clone());
            }
        }
    } else if live_auth.auth_mode == "apikey" {
        let live_url = normalize_url_opt(live_cfg.base_url.as_deref());
        if let Some(hint) = active_hint {
            if let Some(found) = accounts.iter().find(|a| {
                a.id == hint
                    && a.kind == "api"
                    && normalize_url_opt(a.base_url.as_deref()) == live_url
            }) {
                return Some(found.id.clone());
            }
        }
        if let Some(ref url) = live_url {
            if let Some(found) = accounts.iter().find(|a| {
                a.kind == "api" && normalize_url_opt(a.base_url.as_deref()).as_deref() == Some(url)
            }) {
                return Some(found.id.clone());
            }
        }
    }
    active_hint
        .filter(|id| accounts.iter().any(|a| a.id == *id))
        .map(str::to_owned)
}

pub fn refresh_codex_vault_flags(state: &mut AppStateData) {
    refresh_codex_vault_flags_at(&codex_vaults_dir(), &codex_home_dir(), state);
}

fn refresh_codex_vault_flags_at(vault_dir: &Path, codex_dir: &Path, state: &mut AppStateData) {
    let live_auth = read_live_auth(codex_dir);
    let live_cfg = read_live_config(codex_dir);
    let matched = match_live_account_id(
        &state.codex_accounts,
        state.codex_active_account_id.as_deref(),
        &live_auth,
        &live_cfg,
    );
    if matched.is_some() {
        state.codex_active_account_id = matched;
    }
    let active_id = state.codex_active_account_id.clone();
    for acc in &mut state.codex_accounts {
        acc.has_vault = vault_file_path(vault_dir, &acc.id).exists();
        acc.is_active = active_id.as_deref() == Some(acc.id.as_str());
    }
}

fn locate_codex_cli_exe_at(codex_dir: &Path) -> Option<PathBuf> {
    let live_cfg = read_live_config(codex_dir);
    if let Some(p) = live_cfg.codex_cli_path {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }

    #[cfg(windows)]
    {
        let win_apps = PathBuf::from(r"C:\Program Files\WindowsApps");
        if let Ok(entries) = fs::read_dir(&win_apps) {
            let mut candidates: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.starts_with("OpenAI.Codex_"))
                        .unwrap_or(false)
                })
                .map(|p| p.join("app").join("resources").join("codex.exe"))
                .filter(|p| p.is_file())
                .collect();
            candidates.sort();
            if let Some(latest) = candidates.pop() {
                return Some(latest);
            }
        }
    }

    let bridge_exe = home_dir()
        .join(".agy-codex-bridge")
        .join("runtime")
        .join("node_modules")
        .join("@openai")
        .join("codex-win32-x64")
        .join("vendor")
        .join("x86_64-pc-windows-msvc")
        .join("bin")
        .join("codex.exe");
    if bridge_exe.is_file() {
        return Some(bridge_exe);
    }

    if let Some(path_os) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_os) {
            for name in ["codex.exe", "codex.cmd", "codex"] {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// 快速无黑框列出当前运行中的 Codex Desktop 进程 PID（精确匹配 OpenAI.Codex_ 安装路径下的 ChatGPT.exe / codex.exe，绝不误匹配独立 ChatGPT 或沙箱服务）
pub fn list_codex_app_pids() -> Vec<u32> {
    #[cfg(windows)]
    {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        };
        let mut pids = Vec::new();
        let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
            return pids;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        unsafe {
            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    let end = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name = String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase();
                    if name == "codex.exe" || name == "chatgpt.exe" {
                        if let Ok(handle) =
                            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, entry.th32ProcessID)
                        {
                            let mut buf = vec![0u16; 1024];
                            let mut len = buf.len() as u32;
                            let ok = QueryFullProcessImageNameW(
                                handle,
                                PROCESS_NAME_WIN32,
                                PWSTR(buf.as_mut_ptr()),
                                &mut len,
                            )
                            .is_ok();
                            let _ = CloseHandle(handle);
                            if ok {
                                let full_path =
                                    String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
                                if full_path.contains(r"\windowsapps\openai.codex_")
                                    || name == "codex.exe"
                                {
                                    pids.push(entry.th32ProcessID);
                                }
                            }
                        }
                    }
                    if Process32NextW(snap, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
        pids
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn get_live_status(state: &AppStateData) -> CodexLiveStatus {
    let codex_dir = codex_home_dir();
    let live_auth = read_live_auth(&codex_dir);
    let live_cfg = read_live_config(&codex_dir);
    let matched = match_live_account_id(
        &state.codex_accounts,
        state.codex_active_account_id.as_deref(),
        &live_auth,
        &live_cfg,
    );
    let cc_dir = cc_switch_dir();
    let cc_detected = cc_dir.join("cc-switch.db").is_file()
        || cc_dir.join("codex_oauth_auth.json").is_file()
        || cc_dir.join("codex-login-stash.json").is_file();

    CodexLiveStatus {
        auth_mode: live_auth.auth_mode,
        email: live_auth.email,
        plan_type: live_auth.plan_type,
        chatgpt_account_id: live_auth.chatgpt_account_id,
        model_provider: live_cfg.model_provider,
        base_url: live_cfg.base_url,
        model: live_cfg.model,
        reasoning_effort: live_cfg.reasoning_effort,
        codex_running: !list_codex_app_pids().is_empty(),
        codex_cli_available: locate_codex_cli_exe_at(&codex_dir).is_some(),
        cc_switch_detected: cc_detected,
        unify_history_on_switch: state.codex_unify_history_on_switch,
        auto_restart_on_switch: state.codex_auto_restart_on_switch,
        matched_account_id: matched,
    }
}

/// 捕获当前本机 ~/.codex/auth.json（与 config.toml）为新的 Codex 档位
pub fn capture_current_as_account(
    state_mutex: &Mutex<AppStateData>,
    name: Option<String>,
    note: String,
    color: String,
) -> Result<CodexAccountProfile, String> {
    capture_current_as_account_at(
        &codex_home_dir(),
        &codex_vaults_dir(),
        state_mutex,
        name,
        note,
        color,
    )
}

fn capture_current_as_account_at(
    codex_dir: &Path,
    vault_dir: &Path,
    state_mutex: &Mutex<AppStateData>,
    name: Option<String>,
    note: String,
    color: String,
) -> Result<CodexAccountProfile, String> {
    let live_auth = read_live_auth(codex_dir);
    let live_cfg = read_live_config(codex_dir);
    let raw = live_auth
        .raw
        .as_deref()
        .ok_or_else(|| "未检测到本机 ~/.codex/auth.json，请先在 Codex 登录".to_string())?;

    let now = Utc::now().to_rfc3339();
    let mut data = state_mutex
        .lock()
        .map_err(|_| "状态锁异常".to_string())?;

    if live_auth.auth_mode == "chatgpt" {
        // 如果已存在相同 chatgpt_account_id 的 OAuth 档位，直接更新快照避免重复建档
        if let Some(ref acct_id) = live_auth.chatgpt_account_id {
            if let Some(idx) = data.codex_accounts.iter().position(|a| {
                a.kind == "oauth" && a.chatgpt_account_id.as_deref() == Some(acct_id.as_str())
            }) {
                let id = data.codex_accounts[idx].id.clone();
                save_vault_payload(
                    vault_dir,
                    &id,
                    &CodexVaultPayload::OAuth {
                        auth_json_raw: raw.to_string(),
                        saved_at: now.clone(),
                    },
                )?;
                if let Some(n) = name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    data.codex_accounts[idx].name = n.to_string();
                }
                if !note.trim().is_empty() {
                    data.codex_accounts[idx].note = note.trim().to_string();
                }
                if live_auth.email.is_some() {
                    data.codex_accounts[idx].email = live_auth.email.clone();
                }
                if live_auth.plan_type.is_some() {
                    data.codex_accounts[idx].plan_type = live_auth.plan_type.clone();
                }
                data.codex_accounts[idx].last_used_at = Some(now);
                data.codex_active_account_id = Some(id);
                refresh_codex_vault_flags_at(vault_dir, codex_dir, &mut data);
                let updated = data.codex_accounts[idx].clone();
                save_state(&data)?;
                return Ok(updated);
            }
        }

        let id = Uuid::new_v4().to_string();
        let default_name = live_auth
            .email
            .as_deref()
            .and_then(|e| e.split('@').next())
            .filter(|s| !s.is_empty())
            .map(|prefix| format!("OpenAI ({prefix})"))
            .unwrap_or_else(|| "OpenAI 官方账号".to_string());
        let final_name = name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or(default_name);

        save_vault_payload(
            vault_dir,
            &id,
            &CodexVaultPayload::OAuth {
                auth_json_raw: raw.to_string(),
                saved_at: now.clone(),
            },
        )?;

        let profile = CodexAccountProfile {
            id: id.clone(),
            name: final_name,
            kind: "oauth".to_string(),
            email: live_auth.email,
            plan_type: live_auth.plan_type,
            chatgpt_account_id: live_auth.chatgpt_account_id,
            base_url: None,
            model: None,
            reasoning_effort: None,
            requires_openai_auth: true,
            disable_response_storage: None,
            note: note.trim().to_string(),
            color: if color.trim().is_empty() {
                PRESET_COLORS[0].to_string()
            } else {
                color
            },
            last_used_at: Some(now),
            has_vault: true,
            is_active: true,
            import_source_id: None,
            last_quota: None,
        };
        data.codex_accounts.push(profile);
        data.codex_active_account_id = Some(id.clone());
        refresh_codex_vault_flags_at(vault_dir, codex_dir, &mut data);
        save_state(&data)?;
        let saved = data
            .codex_accounts
            .iter()
            .find(|a| a.id == id)
            .cloned()
            .unwrap();
        Ok(saved)
    } else if live_auth.auth_mode == "apikey" {
        let val: Value =
            serde_json::from_str(raw).map_err(|e| format!("解析 auth.json 失败: {e}"))?;
        let api_key = val
            .get("OPENAI_API_KEY")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "当前 auth.json 中未包含有效 OPENAI_API_KEY".to_string())?
            .to_string();
        let base_url = live_cfg
            .base_url
            .ok_or_else(|| "当前 config.toml 未配置中转站 base_url".to_string())?;
        let validated_url = validate_api_base_url(&base_url)?;
        let id = Uuid::new_v4().to_string();
        let final_name = name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| "自定义 API 中转".to_string());

        save_vault_payload(
            vault_dir,
            &id,
            &CodexVaultPayload::Api {
                api_key,
                saved_at: now.clone(),
            },
        )?;

        let profile = CodexAccountProfile {
            id: id.clone(),
            name: final_name,
            kind: "api".to_string(),
            email: None,
            plan_type: None,
            chatgpt_account_id: None,
            base_url: Some(validated_url),
            model: live_cfg.model,
            reasoning_effort: live_cfg.reasoning_effort,
            requires_openai_auth: true,
            disable_response_storage: None,
            note: note.trim().to_string(),
            color: if color.trim().is_empty() {
                PRESET_COLORS[2].to_string()
            } else {
                color
            },
            last_used_at: Some(now),
            has_vault: true,
            is_active: true,
            import_source_id: None,
            last_quota: None,
        };
        data.codex_accounts.push(profile);
        data.codex_active_account_id = Some(id.clone());
        refresh_codex_vault_flags_at(vault_dir, codex_dir, &mut data);
        save_state(&data)?;
        let saved = data
            .codex_accounts
            .iter()
            .find(|a| a.id == id)
            .cloned()
            .unwrap();
        Ok(saved)
    } else {
        Err("当前 ~/.codex/auth.json 不包含有效的 ChatGPT 登录态或 API Key".to_string())
    }
}

/// 新增或更新自定义 API 中转站档位
#[allow(clippy::too_many_arguments)]
pub fn save_api_account(
    state_mutex: &Mutex<AppStateData>,
    id: Option<String>,
    name: String,
    base_url: String,
    api_key: Option<String>,
    model: Option<String>,
    reasoning_effort: Option<String>,
    requires_openai_auth: bool,
    disable_response_storage: Option<bool>,
    note: String,
    color: String,
) -> Result<CodexAccountProfile, String> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err("请填写账号/中转站名称".to_string());
    }
    let validated_url = validate_api_base_url(&base_url)?;
    let vault_dir = codex_vaults_dir();
    let codex_dir = codex_home_dir();
    let now = Utc::now().to_rfc3339();

    let mut data = state_mutex
        .lock()
        .map_err(|_| "状态锁异常".to_string())?;

    let clean_model = model
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let clean_effort = reasoning_effort
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let clean_key = api_key
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if let Some(existing_id) = id.filter(|s| !s.trim().is_empty()) {
        let idx = data
            .codex_accounts
            .iter()
            .position(|a| a.id == existing_id)
            .ok_or_else(|| "未找到该 Codex 账号".to_string())?;

        if let Some(key) = clean_key {
            save_vault_payload(
                &vault_dir,
                &existing_id,
                &CodexVaultPayload::Api {
                    api_key: key,
                    saved_at: now,
                },
            )?;
        }

        let acc = &mut data.codex_accounts[idx];
        acc.name = trimmed_name.to_string();
        acc.note = note.trim().to_string();
        if !color.trim().is_empty() {
            acc.color = color;
        }
        if acc.kind == "api" {
            acc.base_url = Some(validated_url);
            acc.model = clean_model;
            acc.reasoning_effort = clean_effort;
            acc.requires_openai_auth = requires_openai_auth;
            acc.disable_response_storage = disable_response_storage;
        }
        refresh_codex_vault_flags_at(&vault_dir, &codex_dir, &mut data);
        let updated = data.codex_accounts[idx].clone();
        save_state(&data)?;
        Ok(updated)
    } else {
        let key = clean_key.ok_or_else(|| "请填写 API Key".to_string())?;
        let new_id = Uuid::new_v4().to_string();
        save_vault_payload(
            &vault_dir,
            &new_id,
            &CodexVaultPayload::Api {
                api_key: key,
                saved_at: now,
            },
        )?;
        let profile = CodexAccountProfile {
            id: new_id.clone(),
            name: trimmed_name.to_string(),
            kind: "api".to_string(),
            email: None,
            plan_type: None,
            chatgpt_account_id: None,
            base_url: Some(validated_url),
            model: clean_model,
            reasoning_effort: clean_effort,
            requires_openai_auth,
            disable_response_storage,
            note: note.trim().to_string(),
            color: if color.trim().is_empty() {
                PRESET_COLORS[2].to_string()
            } else {
                color
            },
            last_used_at: None,
            has_vault: true,
            is_active: false,
            import_source_id: None,
            last_quota: None,
        };
        data.codex_accounts.push(profile);
        refresh_codex_vault_flags_at(&vault_dir, &codex_dir, &mut data);
        save_state(&data)?;
        Ok(data
            .codex_accounts
            .iter()
            .find(|a| a.id == new_id)
            .cloned()
            .unwrap())
    }
}

/// 修改已有 Codex 档位基础信息（兼容 OAuth 和 API 两种类型）
pub fn update_account_meta(
    state_mutex: &Mutex<AppStateData>,
    id: &str,
    name: String,
    note: String,
    color: String,
    model: Option<String>,
    reasoning_effort: Option<String>,
    base_url: Option<String>,
    api_key: Option<String>,
    requires_openai_auth: Option<bool>,
    disable_response_storage: Option<bool>,
) -> Result<CodexAccountProfile, String> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err("账号名称不能为空".to_string());
    }
    let vault_dir = codex_vaults_dir();
    let codex_dir = codex_home_dir();
    let mut data = state_mutex
        .lock()
        .map_err(|_| "状态锁异常".to_string())?;
    let idx = data
        .codex_accounts
        .iter()
        .position(|a| a.id == id)
        .ok_or_else(|| "未找到该 Codex 账号".to_string())?;

    let is_api = data.codex_accounts[idx].kind == "api";
    if is_api {
        if let Some(url) = base_url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let valid = validate_api_base_url(url)?;
            data.codex_accounts[idx].base_url = Some(valid);
        }
        if let Some(key) = api_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            save_vault_payload(
                &vault_dir,
                id,
                &CodexVaultPayload::Api {
                    api_key: key.to_string(),
                    saved_at: Utc::now().to_rfc3339(),
                },
            )?;
        }
        if let Some(req_auth) = requires_openai_auth {
            data.codex_accounts[idx].requires_openai_auth = req_auth;
        }
        data.codex_accounts[idx].disable_response_storage = disable_response_storage;
    }

    let acc = &mut data.codex_accounts[idx];
    acc.name = trimmed_name.to_string();
    acc.note = note.trim().to_string();
    if !color.trim().is_empty() {
        acc.color = color;
    }
    acc.model = model
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    acc.reasoning_effort = reasoning_effort
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    refresh_codex_vault_flags_at(&vault_dir, &codex_dir, &mut data);
    let updated = data.codex_accounts[idx].clone();
    save_state(&data)?;
    Ok(updated)
}

/// 为已有 OAuth 档位重新捕获当前本机 ~/.codex/auth.json
pub fn recapture_oauth_account(
    state_mutex: &Mutex<AppStateData>,
    id: &str,
) -> Result<CodexAccountProfile, String> {
    let codex_dir = codex_home_dir();
    let vault_dir = codex_vaults_dir();
    let live = read_live_auth(&codex_dir);
    if live.auth_mode != "chatgpt" {
        return Err("当前 ~/.codex/auth.json 不是 ChatGPT 官方 OAuth 登录态".to_string());
    }
    let raw = live
        .raw
        .ok_or_else(|| "无法读取 ~/.codex/auth.json".to_string())?;
    let now = Utc::now().to_rfc3339();
    let mut data = state_mutex
        .lock()
        .map_err(|_| "状态锁异常".to_string())?;
    let idx = data
        .codex_accounts
        .iter()
        .position(|a| a.id == id)
        .ok_or_else(|| "未找到该 Codex 账号".to_string())?;
    if data.codex_accounts[idx].kind != "oauth" {
        return Err("仅官方 OAuth 账号支持重新捕获 auth.json".to_string());
    }
    save_vault_payload(
        &vault_dir,
        id,
        &CodexVaultPayload::OAuth {
            auth_json_raw: raw,
            saved_at: now.clone(),
        },
    )?;
    if live.email.is_some() {
        data.codex_accounts[idx].email = live.email;
    }
    if live.plan_type.is_some() {
        data.codex_accounts[idx].plan_type = live.plan_type;
    }
    if live.chatgpt_account_id.is_some() {
        data.codex_accounts[idx].chatgpt_account_id = live.chatgpt_account_id;
    }
    data.codex_accounts[idx].last_used_at = Some(now);
    data.codex_active_account_id = Some(id.to_string());
    refresh_codex_vault_flags_at(&vault_dir, &codex_dir, &mut data);
    let updated = data.codex_accounts[idx].clone();
    save_state(&data)?;
    Ok(updated)
}

/// 切走前自动把当前 ~/.codex/auth.json 中 Codex 刷新出的最新 OAuth token 回写到对应加密快照
fn writeback_current_oauth_if_matched(
    codex_dir: &Path,
    vault_dir: &Path,
    data: &mut AppStateData,
    target_id: &str,
) -> Option<String> {
    let live = read_live_auth(codex_dir);
    if live.auth_mode != "chatgpt" {
        return None;
    }
    let raw = live.raw?;
    let matched_idx = if let Some(ref acct_id) = live.chatgpt_account_id {
        data.codex_accounts.iter().position(|a| {
            a.kind == "oauth" && a.chatgpt_account_id.as_deref() == Some(acct_id.as_str())
        })
    } else {
        data.codex_active_account_id.as_deref().and_then(|aid| {
            data.codex_accounts
                .iter()
                .position(|a| a.id == aid && a.kind == "oauth")
        })
    }?;

    if data.codex_accounts[matched_idx].id == target_id {
        // 目标正是当前登录号，仍然顺手回写一次保鲜，但不汇报为“旧账号回写”
        let _ = save_vault_payload(
            vault_dir,
            target_id,
            &CodexVaultPayload::OAuth {
                auth_json_raw: raw,
                saved_at: Utc::now().to_rfc3339(),
            },
        );
        return None;
    }

    let prev_id = data.codex_accounts[matched_idx].id.clone();
    let prev_name = data.codex_accounts[matched_idx].name.clone();

    // 防止已陈旧/损坏的 live auth.json 反过来覆盖保险箱中更新的凭据
    if let Ok(CodexVaultPayload::OAuth {
        auth_json_raw: existing_raw,
        ..
    }) = load_vault_payload(vault_dir, &prev_id)
    {
        if let Ok(existing_parsed) = parse_auth_json_str(&existing_raw) {
            if let (Some(live_ts), Some(existing_ts)) =
                (live.last_refresh_ms, existing_parsed.last_refresh_ms)
            {
                // 如果保险箱内是真实更新的时间戳，而当前 live 比它更旧（例如之前误切入的陈旧快照），则跳过回写
                if live_ts < existing_ts {
                    return None;
                }
            }
        }
    }

    if save_vault_payload(
        vault_dir,
        &prev_id,
        &CodexVaultPayload::OAuth {
            auth_json_raw: raw,
            saved_at: Utc::now().to_rfc3339(),
        },
    )
    .is_ok()
    {
        if live.email.is_some() {
            data.codex_accounts[matched_idx].email = live.email;
        }
        if live.plan_type.is_some() {
            data.codex_accounts[matched_idx].plan_type = live.plan_type;
        }
        data.codex_accounts[matched_idx].last_used_at = Some(Utc::now().to_rfc3339());
        return Some(prev_name);
    }
    None
}

/// 无损局部更新 ~/.codex/config.toml（保留用户原有注释、[projects]、[plugins]、[mcp_servers]、[desktop] 等全部设置）
pub fn apply_profile_to_config_toml(
    codex_dir: &Path,
    backup_dir: &Path,
    profile: &CodexAccountProfile,
) -> Result<(), String> {
    fs::create_dir_all(codex_dir).map_err(|e| format!("创建 ~/.codex 目录失败: {e}"))?;
    let config_path = codex_dir.join("config.toml");

    // 首次修改前保留一份原始 config.toml 安全备份
    if config_path.is_file() {
        let initial_backup = backup_dir.join("config.toml.initial.bak");
        if !initial_backup.exists() {
            let _ = fs::create_dir_all(backup_dir);
            let _ = fs::copy(&config_path, &initial_backup);
        }
    }

    let original = if config_path.is_file() {
        fs::read_to_string(&config_path).map_err(|e| format!("读取 config.toml 失败: {e}"))?
    } else {
        String::new()
    };

    let mut doc = original
        .parse::<DocumentMut>()
        .map_err(|e| format!("解析 ~/.codex/config.toml 失败（请检查 TOML 语法）: {e}"))?;

    doc["model_provider"] = value(UNIFIED_PROVIDER_ID);

    if let Some(ref model) = profile.model {
        if !model.trim().is_empty() {
            doc["model"] = value(model.trim());
        }
    }
    if let Some(ref effort) = profile.reasoning_effort {
        if !effort.trim().is_empty() {
            doc["model_reasoning_effort"] = value(effort.trim());
        }
    }

    if !doc.contains_key("model_providers") || !doc["model_providers"].is_table() {
        let mut tbl = Table::new();
        tbl.set_implicit(true);
        doc["model_providers"] = Item::Table(tbl);
    }
    let providers_tbl = doc["model_providers"]
        .as_table_mut()
        .ok_or_else(|| "config.toml 中 model_providers 结构异常".to_string())?;

    if !providers_tbl.contains_key(UNIFIED_PROVIDER_ID)
        || !providers_tbl[UNIFIED_PROVIDER_ID].is_table()
    {
        providers_tbl[UNIFIED_PROVIDER_ID] = Item::Table(Table::new());
    }
    let custom_tbl = providers_tbl[UNIFIED_PROVIDER_ID]
        .as_table_mut()
        .ok_or_else(|| "config.toml 中 model_providers.custom 结构异常".to_string())?;

    custom_tbl["name"] = value("OpenAI");
    custom_tbl["wire_api"] = value("responses");

    if profile.kind == "oauth" {
        custom_tbl.remove("base_url");
        custom_tbl["requires_openai_auth"] = value(true);
        custom_tbl["supports_websockets"] = value(true);
        doc.remove("disable_response_storage");
    } else {
        let url = profile
            .base_url
            .as_deref()
            .ok_or_else(|| "API 档位缺少 base_url".to_string())?;
        let valid_url = validate_api_base_url(url)?;
        custom_tbl["base_url"] = value(valid_url);
        custom_tbl["requires_openai_auth"] = value(profile.requires_openai_auth);
        // API 中转站通常只支持 HTTP Responses SSE，不强制开启 WebSocket 避免握手失败
        custom_tbl.remove("supports_websockets");
        if profile.disable_response_storage == Some(true) {
            doc["disable_response_storage"] = value(true);
        } else {
            doc.remove("disable_response_storage");
        }
    }

    atomic_write(&config_path, doc.to_string().as_bytes())
}

/// 统一 ~/.codex/state_5.sqlite 及对应 rollout 首行元数据，确保切换账号后全部历史对话在 Codex 侧栏可见且可续聊
pub fn unify_codex_history() -> Result<CodexHistoryUnifyResult, String> {
    unify_codex_history_at(&codex_home_dir(), &codex_backups_dir())
}

pub fn unify_codex_history_at(
    codex_dir: &Path,
    backup_dir: &Path,
) -> Result<CodexHistoryUnifyResult, String> {
    let db_path = codex_dir.join("state_5.sqlite");
    if !db_path.is_file() {
        return Ok(CodexHistoryUnifyResult {
            unified_threads: 0,
            unified_sessions: 0,
            backup_created: None,
        });
    }

    let mut conn = Connection::open_with_flags(
        &db_path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("打开 Codex 会话库 state_5.sqlite 失败: {e}"))?;
    let _ = conn.busy_timeout(Duration::from_secs(5));

    // 动态探测 threads 表结构，兼容新旧 Codex 版本
    let cols: HashSet<String> = {
        let mut stmt = conn
            .prepare("PRAGMA table_info(threads)")
            .map_err(|e| format!("检查 threads 表结构失败: {e}"))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|e| format!("读取 threads 列名失败: {e}"))?;
        rows.flatten().collect()
    };

    if !cols.contains("model_provider") {
        return Ok(CodexHistoryUnifyResult {
            unified_threads: 0,
            unified_sessions: 0,
            backup_created: None,
        });
    }

    let has_creator_acct = cols.contains("creator_account_id");
    let has_creator_user = cols.contains("creator_user_id");
    let has_rollout_path = cols.contains("rollout_path");

    // 查出待统一的线程记录与对应 rollout 文件路径
    let mut where_clauses = vec![format!(
        "(model_provider != '{UNIFIED_PROVIDER_ID}' AND model_provider NOT LIKE 'agy_%')"
    )];
    if has_creator_acct {
        where_clauses.push("(creator_account_id IS NOT NULL AND creator_account_id != '')".into());
    }
    if has_creator_user {
        where_clauses.push("(creator_user_id IS NOT NULL AND creator_user_id != '')".into());
    }
    let where_sql = where_clauses.join(" OR ");

    let affected_rollouts: Vec<PathBuf> = if has_rollout_path {
        let sql = format!("SELECT rollout_path FROM threads WHERE {where_sql}");
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("查询待统一会话列表失败: {e}"))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| format!("读取待统一会话路径失败: {e}"))?;
        rows.flatten().map(PathBuf::from).collect()
    } else {
        Vec::new()
    };

    let need_update_count: usize = {
        let sql = format!("SELECT COUNT(*) FROM threads WHERE {where_sql}");
        conn.query_row(&sql, [], |row| row.get::<_, i64>(0))
            .unwrap_or(0)
            .max(0) as usize
    };

    if need_update_count == 0 {
        return Ok(CodexHistoryUnifyResult {
            unified_threads: 0,
            unified_sessions: 0,
            backup_created: None,
        });
    }

    // 首次修改前使用 SQLite 在线备份 API 安全留存一份初始备份（WAL 模式安全）
    let mut backup_created = None;
    let initial_backup = backup_dir.join("state_5.sqlite.pre-unify.bak");
    if !initial_backup.exists() {
        let _ = fs::create_dir_all(backup_dir);
        if let Ok(mut dst) = Connection::open(&initial_backup) {
            if let Ok(backup) = rusqlite::backup::Backup::new(&conn, &mut dst) {
                if backup.run_to_completion(100, Duration::from_millis(10), None).is_ok() {
                    backup_created = Some(initial_backup.to_string_lossy().to_string());
                }
            }
        }
    }

    // 在单个事务内更新 threads 表
    let tx = conn
        .transaction()
        .map_err(|e| format!("开启 state_5.sqlite 事务失败: {e}"))?;
    let mut updated_total = 0usize;

    let provider_updated = tx
        .execute(
            "UPDATE threads SET model_provider = ?1 WHERE model_provider != ?1 AND model_provider NOT LIKE 'agy_%'",
            [UNIFIED_PROVIDER_ID],
        )
        .map_err(|e| format!("更新 threads.model_provider 失败: {e}"))?;
    updated_total = updated_total.max(provider_updated);

    if has_creator_acct && has_creator_user {
        let acct_updated = tx
            .execute(
                "UPDATE threads SET creator_account_id = NULL, creator_user_id = NULL WHERE creator_account_id IS NOT NULL OR creator_user_id IS NOT NULL",
                [],
            )
            .map_err(|e| format!("解除 threads 账号隔离字段失败: {e}"))?;
        updated_total = updated_total.max(acct_updated);
    } else if has_creator_acct {
        let acct_updated = tx
            .execute(
                "UPDATE threads SET creator_account_id = NULL WHERE creator_account_id IS NOT NULL",
                [],
            )
            .map_err(|e| format!("解除 threads.creator_account_id 失败: {e}"))?;
        updated_total = updated_total.max(acct_updated);
    }

    tx.commit()
        .map_err(|e| format!("提交 state_5.sqlite 事务失败: {e}"))?;

    // 同步修复对应 rollout 文件的首行 session_meta，避免未来 Codex 重建索引时回退
    let mut unified_sessions = 0usize;
    for rp in affected_rollouts {
        if rp.is_file() && unify_rollout_first_line(&rp).unwrap_or(false) {
            unified_sessions += 1;
        }
    }

    Ok(CodexHistoryUnifyResult {
        unified_threads: updated_total.max(need_update_count),
        unified_sessions,
        backup_created,
    })
}

/// 仅重写 rollout .jsonl 首行的 session_meta（不把整个大文件读入内存，逐行流式拷贝并原子替换）
fn unify_rollout_first_line(path: &Path) -> Result<bool, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(file);
    let mut first_line = String::new();
    let n = reader.read_line(&mut first_line).map_err(|e| e.to_string())?;
    if n == 0 {
        return Ok(false);
    }

    let trimmed = first_line.trim_end_matches(&['\r', '\n'][..]);
    let Ok(mut obj) = serde_json::from_str::<Value>(trimmed) else {
        return Ok(false);
    };
    if obj.get("type").and_then(Value::as_str) != Some("session_meta") {
        return Ok(false);
    }
    let Some(payload) = obj.get_mut("payload").and_then(Value::as_object_mut) else {
        return Ok(false);
    };

    let mut changed = false;
    let cur_provider = payload
        .get("model_provider")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if cur_provider != UNIFIED_PROVIDER_ID && !cur_provider.starts_with("agy_") {
        payload.insert("model_provider".to_string(), json!(UNIFIED_PROVIDER_ID));
        changed = true;
    }
    if payload.get("account_scoped").and_then(Value::as_bool) == Some(true) {
        payload.insert("account_scoped".to_string(), json!(false));
        changed = true;
    }
    if payload.remove("creator_account_id").is_some() {
        changed = true;
    }
    if payload.remove("creator_user_id").is_some() {
        changed = true;
    }
    if !changed {
        return Ok(false);
    }

    let new_first = serde_json::to_string(&obj).map_err(|e| e.to_string())?;
    let eol = if first_line.ends_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };

    let temp_path = path.with_extension(format!("jsonl.tmp.{}", Uuid::new_v4()));
    let write_res = (|| -> std::io::Result<()> {
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)?;
        out.write_all(new_first.as_bytes())?;
        out.write_all(eol.as_bytes())?;
        std::io::copy(&mut reader, &mut out)?;
        out.sync_all()?;
        Ok(())
    })();
    drop(reader);

    if let Err(err) = write_res {
        let _ = fs::remove_file(&temp_path);
        return Err(err.to_string());
    }

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };
        let src: Vec<u16> = temp_path.as_os_str().encode_wide().chain(Some(0)).collect();
        let dst: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mv = unsafe {
            MoveFileExW(
                PCWSTR(src.as_ptr()),
                PCWSTR(dst.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if let Err(err) = mv {
            let _ = fs::remove_file(&temp_path);
            return Err(err.to_string());
        }
    }
    #[cfg(not(windows))]
    {
        if let Err(err) = fs::rename(&temp_path, path) {
            let _ = fs::remove_file(&temp_path);
            return Err(err.to_string());
        }
    }

    Ok(true)
}

/// 切换 Codex 账号（切前自动回写旧 OAuth token -> 可选先优雅关闭 Codex Desktop 防覆写/锁库 -> 原子写入新 auth.json 与 config.toml -> 可选统一历史会话可见性 -> 可选自动重启 Codex Desktop）
pub fn switch_to_account(
    state_mutex: &Mutex<AppStateData>,
    target_id: &str,
    unify_history_override: Option<bool>,
    auto_restart_override: Option<bool>,
) -> Result<CodexSwitchResult, String> {
    switch_to_account_at(
        &codex_home_dir(),
        &codex_vaults_dir(),
        &codex_backups_dir(),
        state_mutex,
        target_id,
        unify_history_override,
        auto_restart_override,
    )
}

fn switch_to_account_at(
    codex_dir: &Path,
    vault_dir: &Path,
    backup_dir: &Path,
    state_mutex: &Mutex<AppStateData>,
    target_id: &str,
    unify_history_override: Option<bool>,
    auto_restart_override: Option<bool>,
) -> Result<CodexSwitchResult, String> {
    let mut data = state_mutex
        .lock()
        .map_err(|_| "状态锁异常".to_string())?;

    let target_idx = data
        .codex_accounts
        .iter()
        .position(|a| a.id == target_id)
        .ok_or_else(|| "未找到目标 Codex 账号".to_string())?;
    let target_profile = data.codex_accounts[target_idx].clone();
    let payload = load_vault_payload(vault_dir, target_id)?;
    let should_unify = unify_history_override.unwrap_or(data.codex_unify_history_on_switch);
    let should_auto_restart = auto_restart_override.unwrap_or(data.codex_auto_restart_on_switch);

    // 1. 切走前自动把当前最新的官方 OAuth token 回写到旧档位快照，防止 refresh_token 轮换后掉登录
    let written_back_previous =
        writeback_current_oauth_if_matched(codex_dir, vault_dir, &mut data, target_id);

    // 2. 如需自动重启且 Codex Desktop 正在运行，先优雅关闭旧进程（防止旧进程退出时回写旧 auth.json 或锁住 state_5.sqlite）
    let was_running = !list_codex_app_pids().is_empty();
    if should_auto_restart && was_running {
        stop_codex_desktop_processes()?;
    }

    // 3. 构造目标 auth.json 并原子写入
    fs::create_dir_all(codex_dir).map_err(|e| format!("创建 ~/.codex 目录失败: {e}"))?;
    let auth_path = codex_dir.join("auth.json");
    let auth_bytes = match payload {
        CodexVaultPayload::OAuth { auth_json_raw, .. } => {
            // 校验合法 JSON 后原样写入
            let _: Value = serde_json::from_str(&auth_json_raw)
                .map_err(|e| format!("快照内的 OAuth auth.json 损坏: {e}"))?;
            auth_json_raw.into_bytes()
        }
        CodexVaultPayload::Api { api_key, .. } => {
            let obj = json!({
                "auth_mode": "apikey",
                "OPENAI_API_KEY": api_key,
            });
            serde_json::to_vec_pretty(&obj).map_err(|e| format!("序列化 API auth.json 失败: {e}"))?
        }
    };
    atomic_write(&auth_path, &auth_bytes)?;

    // 4. 无损局部更新 ~/.codex/config.toml
    apply_profile_to_config_toml(codex_dir, backup_dir, &target_profile)?;

    // 5. 统一历史会话可见性（默认开启）
    let unify_res = if should_unify {
        unify_codex_history_at(codex_dir, backup_dir).unwrap_or(CodexHistoryUnifyResult {
            unified_threads: 0,
            unified_sessions: 0,
            backup_created: None,
        })
    } else {
        CodexHistoryUnifyResult {
            unified_threads: 0,
            unified_sessions: 0,
            backup_created: None,
        }
    };

    // 6. 更新状态与持久化
    data.codex_active_account_id = Some(target_id.to_string());
    data.codex_accounts[target_idx].last_used_at = Some(Utc::now().to_rfc3339());
    refresh_codex_vault_flags_at(vault_dir, codex_dir, &mut data);
    let updated = data.codex_accounts[target_idx].clone();
    save_state(&data)?;
    drop(data);

    // 7. 自动拉起官方 Codex Desktop
    let (restarted_codex, restart_message) = if should_auto_restart {
        match launch_codex_desktop() {
            Ok(msg) => (true, Some(msg)),
            Err(err) => (false, Some(err)),
        }
    } else {
        (false, None)
    };

    Ok(CodexSwitchResult {
        account: updated,
        written_back_previous,
        unified_threads: unify_res.unified_threads,
        unified_sessions: unify_res.unified_sessions,
        backup_created: unify_res.backup_created,
        codex_running: restarted_codex || !list_codex_app_pids().is_empty(),
        restarted_codex,
        restart_message,
    })
}

/// 一键调用官方 `codex.exe login` 完成官方 OAuth 浏览器授权，并自动捕获加密入库
pub fn login_new_oauth_account(
    state_mutex: &Mutex<AppStateData>,
    name: Option<String>,
    note: String,
    color: String,
) -> Result<CodexAccountProfile, String> {
    let codex_dir = codex_home_dir();
    let vault_dir = codex_vaults_dir();
    let backup_dir = codex_backups_dir();
    let codex_exe = locate_codex_cli_exe_at(&codex_dir).ok_or_else(|| {
        "未在本机找到官方 codex.exe，请先安装 Codex Desktop 或将 codex 加入 PATH".to_string()
    })?;

    // 登录前先回写保护当前已保存的 OAuth 账号，并留存当前 auth.json 原始字节以便失败/取消时恢复
    let auth_path = codex_dir.join("auth.json");
    let prev_auth_bytes = fs::read(&auth_path).ok();
    {
        if let Ok(mut data) = state_mutex.lock() {
            let _ = writeback_current_oauth_if_matched(&codex_dir, &vault_dir, &mut data, "");
            let _ = save_state(&data);
        }
    }

    let mut child = hidden_command(&codex_exe.to_string_lossy())
        .arg("login")
        .spawn()
        .map_err(|e| format!("启动官方 codex login 失败: {e}"))?;

    let deadline = Instant::now() + Duration::from_secs(300);
    let exit_status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err("官方登录超时（超过 5 分钟未完成），已自动恢复原凭据".to_string());
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(e) => break Err(format!("等待 codex login 进程异常: {e}")),
        }
    };

    let restore_prev = || {
        if let Some(ref prev) = prev_auth_bytes {
            let _ = atomic_write(&auth_path, prev);
        }
    };

    match exit_status {
        Ok(status) if status.success() => {}
        Ok(status) => {
            restore_prev();
            return Err(format!(
                "官方登录未完成或已取消（退出码 {:?}），已恢复原有凭据",
                status.code()
            ));
        }
        Err(msg) => {
            restore_prev();
            return Err(msg);
        }
    }

    let live = read_live_auth(&codex_dir);
    if live.auth_mode != "chatgpt" {
        restore_prev();
        return Err("登录结束后未检测到有效的 ChatGPT OAuth 凭据，已恢复原有凭据".to_string());
    }

    let created = capture_current_as_account_at(
        &codex_dir,
        &vault_dir,
        state_mutex,
        name,
        note,
        color,
    )?;

    // 将 config.toml 切换到官方 OAuth 模式并按配置统一历史会话
    let _ = apply_profile_to_config_toml(&codex_dir, &backup_dir, &created);
    let should_unify = state_mutex
        .lock()
        .map(|d| d.codex_unify_history_on_switch)
        .unwrap_or(true);
    if should_unify {
        let _ = unify_codex_history_at(&codex_dir, &backup_dir);
    }

    Ok(created)
}

/// 精确优雅关闭本机 Codex Desktop（仅关闭位于 WindowsApps\OpenAI.Codex_* 下的 ChatGPT.exe 及其 Codex 子进程，不碰沙箱服务和无关应用）
fn stop_codex_desktop_processes() -> Result<(), String> {
    #[cfg(windows)]
    {
        let stop_ps = r#"
$ErrorActionPreference = 'SilentlyContinue'
function Get-CodexDesktopProcs {
    Get-CimInstance Win32_Process | Where-Object {
        $_.ExecutablePath -and $_.ExecutablePath -like '*\WindowsApps\OpenAI.Codex_*'
    }
}
$targets = @(Get-CodexDesktopProcs)
if ($targets.Count -eq 0) { exit 0 }

# 先对主窗口进程优雅调用 CloseMainWindow，给 SQLite / auth.json 落盘时间
foreach ($t in $targets) {
    if ($t.Name -ieq 'ChatGPT.exe') {
        $p = Get-Process -Id $t.ProcessId -ErrorAction SilentlyContinue
        if ($p -and $p.MainWindowHandle -ne 0) {
            try { $null = $p.CloseMainWindow() } catch {}
        }
    }
}

$deadline = (Get-Date).AddMilliseconds(2500)
while ((Get-Date) -lt $deadline) {
    if (@(Get-CodexDesktopProcs).Count -eq 0) { exit 0 }
    Start-Sleep -Milliseconds 150
}

# 兜底强制结束仍在运行的 Codex Desktop 相关进程
foreach ($t in @(Get-CodexDesktopProcs)) {
    Stop-Process -Id $t.ProcessId -Force -ErrorAction SilentlyContinue
}
$deadline2 = (Get-Date).AddMilliseconds(1500)
while ((Get-Date) -lt $deadline2) {
    if (@(Get-CodexDesktopProcs).Count -eq 0) { break }
    Start-Sleep -Milliseconds 120
}
"#;
        let out = hidden_command("powershell.exe")
            .args(["-NoProfile", "-Command", stop_ps])
            .output()
            .map_err(|e| format!("关闭 Codex Desktop 进程失败: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "关闭 Codex Desktop 进程返回异常状态: {:?}",
                out.status.code()
            ));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

/// 精确拉起官方商店版 OpenAI.Codex Desktop（严格匹配包名 OpenAI.Codex，避免误匹配 OpenAI.CodexPrimaryRuntime）
fn launch_codex_desktop() -> Result<String, String> {
    #[cfg(windows)]
    {
        let start_ps = r#"
$app = Get-AppxPackage -Name 'OpenAI.Codex' | Select-Object -First 1
if ($app) {
    Start-Process "explorer.exe" "shell:AppsFolder\$($app.PackageFamilyName)!App"
    Write-Output "STARTED_APPX"
} else {
    Write-Output "NO_APPX"
}
"#;
        let out = hidden_command("powershell.exe")
            .args(["-NoProfile", "-Command", start_ps])
            .output()
            .map_err(|e| format!("启动 Codex Desktop 失败: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        if stdout.contains("STARTED_APPX") {
            Ok("已自动重启 Codex Desktop（官方应用）".to_string())
        } else {
            Err("未检测到商店版 OpenAI.Codex 安装包，请手动重新打开 Codex".to_string())
        }
    }
    #[cfg(not(windows))]
    {
        Err("当前平台暂不支持自动重启 Codex Desktop".to_string())
    }
}

/// 可选：优雅重启本机 Codex Desktop（手动点击或切号自动调用）
pub fn restart_codex_desktop() -> Result<String, String> {
    stop_codex_desktop_processes()?;
    launch_codex_desktop()
}

/// 从本机 ~/.cc-switch 一次性只读导入现有的 Codex 官方 OAuth 账号与自定义 API 中转站配置
pub fn import_from_cc_switch(
    state_mutex: &Mutex<AppStateData>,
) -> Result<CcSwitchImportResult, String> {
    import_from_cc_switch_at(
        &cc_switch_dir(),
        &codex_home_dir(),
        &codex_vaults_dir(),
        state_mutex,
    )
}

pub fn import_from_cc_switch_at(
    cc_dir: &Path,
    codex_dir: &Path,
    vault_dir: &Path,
    state_mutex: &Mutex<AppStateData>,
) -> Result<CcSwitchImportResult, String> {
    import_from_cc_switch_impl(cc_dir, codex_dir, vault_dir, state_mutex, true)
}

fn import_from_cc_switch_impl(
    cc_dir: &Path,
    codex_dir: &Path,
    vault_dir: &Path,
    state_mutex: &Mutex<AppStateData>,
    persist: bool,
) -> Result<CcSwitchImportResult, String> {
    let db_path = cc_dir.join("cc-switch.db");
    let oauth_file = cc_dir.join("codex_oauth_auth.json");
    let stash_file = cc_dir.join("codex-login-stash.json");

    if !db_path.is_file() && !oauth_file.is_file() && !stash_file.is_file() {
        return Err("未在本机检测到 ~/.cc-switch 配置目录或数据文件".to_string());
    }

    let mut result = CcSwitchImportResult {
        imported_oauth: 0,
        updated_oauth: 0,
        imported_api: 0,
        skipped_duplicates: 0,
        warnings: Vec::new(),
    };

    // 1. 收集 cc-switch 的官方 OAuth 凭据源，并严格按时间戳优先取最新 refresh_token（绝不用陈旧 stash 覆盖新 token）
    struct StashEntry {
        raw: String,
        last_refresh_ms: i64,
        access_token: Option<String>,
    }
    let mut stash_by_account: HashMap<String, StashEntry> = HashMap::new();
    if let Ok(raw) = fs::read_to_string(&stash_file) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            if let Some(logins) = val.get("logins").and_then(Value::as_object) {
                for (_key, auth_val) in logins {
                    if let Ok(auth_str) = serde_json::to_string_pretty(auth_val) {
                        if let Ok(parsed) = parse_auth_json_str(&auth_str) {
                            if let Some(acct_id) = parsed.chatgpt_account_id {
                                let ts = parsed.last_refresh_ms.unwrap_or(0);
                                let access_token = auth_val
                                    .get("tokens")
                                    .and_then(|t| t.get("access_token"))
                                    .and_then(Value::as_str)
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_owned);
                                let replace = stash_by_account
                                    .get(&acct_id)
                                    .map(|old| ts >= old.last_refresh_ms)
                                    .unwrap_or(true);
                                if replace {
                                    stash_by_account.insert(
                                        acct_id,
                                        StashEntry {
                                            raw: auth_str,
                                            last_refresh_ms: ts,
                                            access_token,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 构造一个最小已过期 JWT，用于在仅有 refresh_token+id_token 时让 Codex 启动即触发无感自动刷新
    let make_expired_placeholder_jwt = || -> String {
        let header = B64_URL.encode(r#"{"alg":"RS256","typ":"JWT"}"#);
        let payload = B64_URL.encode(r#"{"exp":946684800}"#);
        format!("{header}.{payload}.expired")
    };

    let live_auth = read_live_auth(codex_dir);
    // (account_id, email, plan_type, auth_json_raw, freshness_ms)
    let mut oauth_candidates: Vec<(String, Option<String>, Option<String>, String, i64)> = Vec::new();
    let mut seen_oauth_ids: HashSet<String> = HashSet::new();

    if let Ok(raw) = fs::read_to_string(&oauth_file) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            if let Some(accounts_map) = val.get("accounts").and_then(Value::as_object) {
                for (map_key, item) in accounts_map {
                    let acct_id = item
                        .get("chatgpt_account_id")
                        .and_then(Value::as_str)
                        .or_else(|| item.get("account_id").and_then(Value::as_str))
                        .unwrap_or(map_key.as_str())
                        .trim()
                        .to_string();
                    if acct_id.is_empty() || !seen_oauth_ids.insert(acct_id.clone()) {
                        continue;
                    }
                    let email = item
                        .get("email")
                        .and_then(Value::as_str)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());

                    let oauth_updated_ms = item
                        .get("token_updated_at_ms")
                        .and_then(Value::as_i64)
                        .or_else(|| {
                            item.get("authenticated_at")
                                .and_then(Value::as_i64)
                                .map(|sec| sec.saturating_mul(1000))
                        })
                        .unwrap_or(0);

                    let live_ts = if live_auth.auth_mode == "chatgpt"
                        && live_auth.chatgpt_account_id.as_deref() == Some(acct_id.as_str())
                        && live_auth.raw.is_some()
                    {
                        live_auth.last_refresh_ms.unwrap_or(0)
                    } else {
                        -1
                    };
                    let stash_entry = stash_by_account.get(&acct_id);
                    let stash_ts = stash_entry.map(|s| s.last_refresh_ms).unwrap_or(-1);

                    // 按实际更新时间择优：live >= oauth_auth & live >= stash 时用 live；否则如果 stash >= oauth_auth 用 stash；否则用更新的 oauth_auth
                    let (auth_json_str, freshness_ms) = if live_ts >= 0
                        && live_ts >= oauth_updated_ms
                        && live_ts >= stash_ts
                    {
                        (live_auth.raw.clone().unwrap(), live_ts)
                    } else if let Some(stashed) = stash_entry.filter(|_| stash_ts >= oauth_updated_ms && stash_ts > 0) {
                        (stashed.raw.clone(), stash_ts)
                    } else {
                        let refresh_token = item
                            .get("refresh_token")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        let id_token = item
                            .get("id_token")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        if refresh_token.is_empty() {
                            result
                                .warnings
                                .push(format!("官方账号 {acct_id} 缺少 refresh_token，已跳过"));
                            continue;
                        }
                        // access_token 使用已过期的合法 JWT 格式占位，并把 last_refresh 设为 2000-01-01，
                        // 确保 Codex Desktop 启动时立刻识别为需要刷新，并用最新 refresh_token 无感换取有效 access_token
                        let placeholder_access = stash_entry
                            .and_then(|s| s.access_token.clone())
                            .unwrap_or_else(make_expired_placeholder_jwt);
                        let constructed = json!({
                            "auth_mode": "chatgpt",
                            "OPENAI_API_KEY": Value::Null,
                            "tokens": {
                                "id_token": id_token,
                                "access_token": placeholder_access,
                                "refresh_token": refresh_token,
                                "account_id": acct_id,
                            },
                            "last_refresh": "2000-01-01T00:00:00Z",
                        });
                        (
                            serde_json::to_string_pretty(&constructed).unwrap_or_default(),
                            oauth_updated_ms,
                        )
                    };

                    let parsed = parse_auth_json_str(&auth_json_str).ok();
                    let final_email = email.or_else(|| parsed.as_ref().and_then(|p| p.email.clone()));
                    let plan_type = parsed.as_ref().and_then(|p| p.plan_type.clone());
                    oauth_candidates.push((acct_id, final_email, plan_type, auth_json_str, freshness_ms));
                }
            }
        }
    }

    // 补充仅出现在 stash 中但不在 codex_oauth_auth.json 中的官方账号
    for (acct_id, stashed) in &stash_by_account {
        if seen_oauth_ids.insert(acct_id.clone()) {
            let parsed = parse_auth_json_str(&stashed.raw).ok();
            oauth_candidates.push((
                acct_id.clone(),
                parsed.as_ref().and_then(|p| p.email.clone()),
                parsed.as_ref().and_then(|p| p.plan_type.clone()),
                stashed.raw.clone(),
                stashed.last_refresh_ms,
            ));
        }
    }

    // 2. 从 cc-switch.db 读取官方名称映射与自定义 API 中转站列表
    let mut official_name_by_acct: HashMap<String, String> = HashMap::new();
    struct CcApiCandidate {
        provider_id: String,
        name: String,
        api_key: String,
        base_url: String,
        model: Option<String>,
        reasoning_effort: Option<String>,
        requires_openai_auth: bool,
        disable_response_storage: Option<bool>,
        note: String,
    }
    let mut api_candidates: Vec<CcApiCandidate> = Vec::new();

    if db_path.is_file() {
        let conn = Connection::open_with_flags(
            &db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| format!("只读打开 cc-switch.db 失败: {e}"))?;

        let mut stmt = conn
            .prepare(
                "SELECT id, name, category, settings_config, notes, meta FROM providers WHERE lower(app_type) = 'codex' ORDER BY COALESCE(sort_index, 9999), created_at",
            )
            .map_err(|e| format!("查询 cc-switch providers 表失败: {e}"))?;

        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                ))
            })
            .map_err(|e| format!("读取 cc-switch providers 记录失败: {e}"))?;

        for row in rows.flatten() {
            let (pid, pname, category, settings_raw, notes, meta_raw) = row;
            if category.as_deref() == Some("official") {
                if let Some(m_str) = meta_raw {
                    if let Ok(m_val) = serde_json::from_str::<Value>(&m_str) {
                        if let Some(acct_id) = m_val
                            .get("authBinding")
                            .and_then(|b| b.get("accountId"))
                            .and_then(Value::as_str)
                        {
                            official_name_by_acct.insert(acct_id.to_string(), pname);
                        }
                    }
                }
                continue;
            }

            let Some(sc_str) = settings_raw else {
                continue;
            };
            let Ok(sc_val) = serde_json::from_str::<Value>(&sc_str) else {
                result
                    .warnings
                    .push(format!("配置「{pname}」settings_config 解析失败，已跳过"));
                continue;
            };
            let api_key = sc_val
                .get("auth")
                .and_then(|a| a.get("OPENAI_API_KEY"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let Some(api_key) = api_key else {
                result
                    .warnings
                    .push(format!("中转配置「{pname}」未包含 OPENAI_API_KEY，已跳过"));
                continue;
            };

            let cfg_toml = sc_val
                .get("config")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let parsed_cfg = parse_cc_switch_codex_toml(cfg_toml);
            let Some(raw_url) = parsed_cfg.base_url else {
                result
                    .warnings
                    .push(format!("中转配置「{pname}」未配置 base_url，已跳过"));
                continue;
            };
            let Ok(valid_url) = validate_api_base_url(&raw_url) else {
                result
                    .warnings
                    .push(format!("中转配置「{pname}」的 base_url 无效，已跳过"));
                continue;
            };

            api_candidates.push(CcApiCandidate {
                provider_id: pid,
                name: pname,
                api_key,
                base_url: valid_url,
                model: parsed_cfg.model,
                reasoning_effort: parsed_cfg.reasoning_effort,
                requires_openai_auth: parsed_cfg.requires_openai_auth,
                disable_response_storage: parsed_cfg.disable_response_storage,
                note: notes.unwrap_or_default().trim().to_string(),
            });
        }
    }

    // 3. 写入 AgyToolkit 状态与 DPAPI 保险箱（按 chatgpt_account_id / import_source_id 幂等去重）
    let mut data = state_mutex
        .lock()
        .map_err(|_| "状态锁异常".to_string())?;
    let now = Utc::now().to_rfc3339();
    let mut color_cursor = data.codex_accounts.len();

    for (acct_id, email, plan_type, auth_json_raw, freshness_ms) in oauth_candidates {
        if let Some(existing_idx) = data.codex_accounts.iter().position(|a| {
            a.kind == "oauth" && a.chatgpt_account_id.as_deref() == Some(acct_id.as_str())
        }) {
            // 若已有档位但保险箱内的快照比 cc-switch 更新时间更旧，则自动用较新的 refresh_token 原地刷新保险箱
            let existing_id = data.codex_accounts[existing_idx].id.clone();
            let existing_refresh_ms = load_vault_payload(vault_dir, &existing_id)
                .ok()
                .and_then(|p| match p {
                    CodexVaultPayload::OAuth { auth_json_raw, .. } => {
                        parse_auth_json_str(&auth_json_raw)
                            .ok()
                            .and_then(|x| x.last_refresh_ms)
                    }
                    _ => None,
                })
                .unwrap_or(0);
            let existing_same_rt = load_vault_payload(vault_dir, &existing_id)
                .ok()
                .and_then(|p| match p {
                    CodexVaultPayload::OAuth {
                        auth_json_raw: old_raw,
                        ..
                    } => {
                        let old_v: Option<Value> = serde_json::from_str(&old_raw).ok();
                        let new_v: Option<Value> = serde_json::from_str(&auth_json_raw).ok();
                        Some(
                            old_v
                                .as_ref()
                                .and_then(|v| v.pointer("/tokens/refresh_token"))
                                .and_then(Value::as_str)
                                == new_v
                                    .as_ref()
                                    .and_then(|v| v.pointer("/tokens/refresh_token"))
                                    .and_then(Value::as_str),
                        )
                    }
                    _ => None,
                })
                .unwrap_or(false);

            if !existing_same_rt && freshness_ms > existing_refresh_ms {
                save_vault_payload(
                    vault_dir,
                    &existing_id,
                    &CodexVaultPayload::OAuth {
                        auth_json_raw,
                        saved_at: now.clone(),
                    },
                )?;
                if email.is_some() {
                    data.codex_accounts[existing_idx].email = email;
                }
                if plan_type.is_some() {
                    data.codex_accounts[existing_idx].plan_type = plan_type;
                }
                result.updated_oauth += 1;
            } else {
                result.skipped_duplicates += 1;
            }
            continue;
        }
        let id = Uuid::new_v4().to_string();
        save_vault_payload(
            vault_dir,
            &id,
            &CodexVaultPayload::OAuth {
                auth_json_raw,
                saved_at: now.clone(),
            },
        )?;

        let display_name = official_name_by_acct
            .get(&acct_id)
            .cloned()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| {
                email
                    .as_deref()
                    .and_then(|e| e.split('@').next())
                    .map(|p| format!("OpenAI ({p})"))
                    .unwrap_or_else(|| "OpenAI 官方账号".to_string())
            });
        let color = PRESET_COLORS[color_cursor % PRESET_COLORS.len()].to_string();
        color_cursor += 1;

        data.codex_accounts.push(CodexAccountProfile {
            id,
            name: display_name,
            kind: "oauth".to_string(),
            email,
            plan_type,
            chatgpt_account_id: Some(acct_id.clone()),
            base_url: None,
            model: None,
            reasoning_effort: None,
            requires_openai_auth: true,
            disable_response_storage: None,
            note: "从 cc-switch 导入".to_string(),
            color,
            last_used_at: None,
            has_vault: true,
            is_active: false,
            import_source_id: Some(format!("cc-switch:oauth:{acct_id}")),
            last_quota: None,
        });
        result.imported_oauth += 1;
    }

    for item in api_candidates {
        let source_key = format!("cc-switch:api:{}", item.provider_id);
        let already = data
            .codex_accounts
            .iter()
            .any(|a| a.import_source_id.as_deref() == Some(source_key.as_str()));
        if already {
            result.skipped_duplicates += 1;
            continue;
        }
        let id = Uuid::new_v4().to_string();
        save_vault_payload(
            vault_dir,
            &id,
            &CodexVaultPayload::Api {
                api_key: item.api_key,
                saved_at: now.clone(),
            },
        )?;
        let color = PRESET_COLORS[color_cursor % PRESET_COLORS.len()].to_string();
        color_cursor += 1;
        let note = if item.note.is_empty() {
            "从 cc-switch 导入".to_string()
        } else {
            item.note
        };

        data.codex_accounts.push(CodexAccountProfile {
            id,
            name: item.name,
            kind: "api".to_string(),
            email: None,
            plan_type: None,
            chatgpt_account_id: None,
            base_url: Some(item.base_url),
            model: item.model,
            reasoning_effort: item.reasoning_effort,
            requires_openai_auth: item.requires_openai_auth,
            disable_response_storage: item.disable_response_storage,
            note,
            color,
            last_used_at: None,
            has_vault: true,
            is_active: false,
            import_source_id: Some(source_key),
            last_quota: None,
        });
        result.imported_api += 1;
    }

    refresh_codex_vault_flags_at(vault_dir, codex_dir, &mut data);
    if persist {
        save_state(&data)?;
    }
    Ok(result)
}

struct ParsedCcCodexToml {
    base_url: Option<String>,
    model: Option<String>,
    reasoning_effort: Option<String>,
    requires_openai_auth: bool,
    disable_response_storage: Option<bool>,
}

fn parse_cc_switch_codex_toml(raw: &str) -> ParsedCcCodexToml {
    let mut out = ParsedCcCodexToml {
        base_url: None,
        model: None,
        reasoning_effort: None,
        requires_openai_auth: true,
        disable_response_storage: None,
    };
    let Ok(doc) = raw.parse::<DocumentMut>() else {
        return out;
    };

    out.model = doc
        .get("model")
        .and_then(Item::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    out.reasoning_effort = doc
        .get("model_reasoning_effort")
        .and_then(Item::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    out.disable_response_storage = doc.get("disable_response_storage").and_then(Item::as_bool);

    let active_provider = doc
        .get("model_provider")
        .and_then(Item::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(providers_tbl) = doc.get("model_providers").and_then(Item::as_table) {
        let selected = active_provider
            .and_then(|k| providers_tbl.get(k))
            .and_then(Item::as_table)
            .or_else(|| {
                providers_tbl
                    .iter()
                    .find_map(|(_, item)| item.as_table())
            });

        if let Some(pt) = selected {
            out.base_url = pt
                .get("base_url")
                .and_then(Item::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if let Some(req) = pt.get("requires_openai_auth").and_then(Item::as_bool) {
                out.requires_openai_auth = req;
            }
        }
    }

    out
}

const CODEX_WHAM_USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
const OPENAI_OAUTH_TOKEN_URL: &str = "https://auth.openai.com/oauth/token";
const CODEX_PUBLIC_CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";

fn build_quota_http_agents(proxy_url: Option<&str>) -> Vec<ureq::Agent> {
    let mut agents = Vec::with_capacity(2);
    if let Some(raw_proxy) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = raw_proxy.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            if let Ok(proxy) = ureq::Proxy::new(raw_proxy) {
                agents.push(
                    ureq::AgentBuilder::new()
                        .proxy(proxy)
                        .timeout_connect(Duration::from_secs(8))
                        .timeout_read(Duration::from_secs(15))
                        .timeout_write(Duration::from_secs(8))
                        .build(),
                );
            }
        }
    }
    agents.push(
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(8))
            .timeout_read(Duration::from_secs(15))
            .timeout_write(Duration::from_secs(8))
            .build(),
    );
    agents
}

fn resolve_effective_proxy_url(state: &AppStateData) -> Option<String> {
    proxy::resolve_launch_proxy_url(&state.enhancement).or_else(|| {
        let (sys_enabled, sys_raw) = proxy::read_windows_system_proxy();
        if sys_enabled {
            sys_raw.as_deref().and_then(proxy::normalize_proxy_url)
        } else {
            None
        }
    })
}

fn jwt_is_expired_or_missing(jwt: &str) -> bool {
    let trimmed = jwt.trim();
    if trimmed.is_empty() {
        return true;
    }
    let Some(payload) = decode_jwt_payload(trimmed) else {
        return true;
    };
    match payload.get("exp").and_then(Value::as_i64) {
        Some(exp) => exp <= Utc::now().timestamp() + 60,
        None => false,
    }
}

/// 纯本地解析官方 `chatgpt.com/backend-api/wham/usage` JSON 响应
pub fn parse_wham_usage_json(val: &Value, fetched_at: String) -> CodexAccountQuota {
    let parse_window = |w: Option<&Value>| -> Option<CodexQuotaWindow> {
        let obj = w?.as_object()?;
        let used = obj.get("used_percent").and_then(Value::as_f64)?;
        Some(CodexQuotaWindow {
            used_percent: used.clamp(0.0, 100.0),
            limit_window_seconds: obj.get("limit_window_seconds").and_then(Value::as_i64),
            reset_after_seconds: obj.get("reset_after_seconds").and_then(Value::as_i64),
            reset_at: obj.get("reset_at").and_then(Value::as_i64),
        })
    };

    let rl = val.get("rate_limit");
    let primary = parse_window(rl.and_then(|r| r.get("primary_window")));
    let secondary = parse_window(rl.and_then(|r| r.get("secondary_window")));
    let allowed = rl
        .and_then(|r| r.get("allowed"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let limit_reached = rl
        .and_then(|r| r.get("limit_reached"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let credits = val.get("credits");
    let has_credits = credits
        .and_then(|c| c.get("has_credits"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let unlimited_credits = credits
        .and_then(|c| c.get("unlimited"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let credits_balance = credits.and_then(|c| c.get("balance")).and_then(|b| match b {
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    });

    let plan_type = val
        .get("plan_type")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    CodexAccountQuota {
        plan_type,
        allowed,
        limit_reached,
        primary,
        secondary,
        has_credits,
        unlimited_credits,
        credits_balance,
        fetched_at,
        error: None,
    }
}

enum WhamCallError {
    Unauthorized,
    Other(String),
}

fn call_wham_usage(
    agents: &[ureq::Agent],
    access_token: &str,
    account_id: Option<&str>,
) -> Result<Value, WhamCallError> {
    let mut last_err = String::new();
    for (idx, agent) in agents.iter().enumerate() {
        let mut req = agent
            .get(CODEX_WHAM_USAGE_URL)
            .set("Authorization", &format!("Bearer {access_token}"))
            .set("Accept", "application/json")
            .set("User-Agent", "codex_cli_rs/0.0.0");
        if let Some(aid) = account_id.map(str::trim).filter(|s| !s.is_empty()) {
            req = req.set("ChatGPT-Account-Id", aid);
        }
        match req.call() {
            Ok(resp) => {
                let body = resp
                    .into_string()
                    .map_err(|e| WhamCallError::Other(format!("读取额度响应失败: {e}")))?;
                return serde_json::from_str::<Value>(&body)
                    .map_err(|e| WhamCallError::Other(format!("解析额度 JSON 失败: {e}")));
            }
            Err(ureq::Error::Status(401, _)) => return Err(WhamCallError::Unauthorized),
            Err(ureq::Error::Status(code, _)) => {
                return Err(WhamCallError::Other(format!(
                    "官方额度接口返回 HTTP {code}"
                )));
            }
            Err(ureq::Error::Transport(t)) => {
                last_err = format!("连接官方额度接口失败: {t}");
                if idx + 1 < agents.len() {
                    continue;
                }
            }
        }
    }
    Err(WhamCallError::Other(if last_err.is_empty() {
        "连接官方额度接口失败".to_string()
    } else {
        last_err
    }))
}

/// 仅在按需查额度遇到 access_token 过期 / HTTP 401 时，用 refresh_token 向 OpenAI 官方接口换取新 token
fn refresh_oauth_auth_json(
    agents: &[ureq::Agent],
    auth_raw: &str,
) -> Result<(String, String, Option<String>), String> {
    let mut val: Value =
        serde_json::from_str(auth_raw).map_err(|e| format!("解析本地 OAuth 快照失败: {e}"))?;
    let refresh_token = val
        .pointer("/tokens/refresh_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "快照缺少 refresh_token，无法刷新登录态".to_string())?
        .to_string();

    let payload = json!({
        "client_id": CODEX_PUBLIC_CLIENT_ID,
        "grant_type": "refresh_token",
        "refresh_token": refresh_token,
        "scope": "openid profile email",
    });

    let mut last_err = String::new();
    let mut refreshed_val: Option<Value> = None;
    for (idx, agent) in agents.iter().enumerate() {
        match agent
            .post(OPENAI_OAUTH_TOKEN_URL)
            .set("Accept", "application/json")
            .set("User-Agent", "codex_cli_rs/0.0.0")
            .send_json(payload.clone())
        {
            Ok(resp) => {
                let body = resp
                    .into_string()
                    .map_err(|e| format!("读取刷新响应失败: {e}"))?;
                let parsed = serde_json::from_str::<Value>(&body)
                    .map_err(|e| format!("解析刷新响应失败: {e}"))?;
                refreshed_val = Some(parsed);
                break;
            }
            Err(ureq::Error::Status(code, _)) => {
                return Err(format!(
                    "该账号登录已失效（刷新返回 HTTP {code}），请切入重新登录或使用「官方授权登录新增」更新"
                ));
            }
            Err(ureq::Error::Transport(t)) => {
                last_err = format!("连接 OpenAI 刷新接口失败: {t}");
                if idx + 1 < agents.len() {
                    continue;
                }
            }
        }
    }

    let resp_val = refreshed_val.ok_or_else(|| {
        if last_err.is_empty() {
            "连接 OpenAI 刷新接口失败".to_string()
        } else {
            last_err
        }
    })?;

    let new_access = resp_val
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "刷新接口未返回有效 access_token".to_string())?
        .to_string();
    let new_refresh = resp_val
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let new_id = resp_val
        .get("id_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    if !val.get("tokens").map(Value::is_object).unwrap_or(false) {
        val["tokens"] = json!({});
    }
    if let Some(tokens_obj) = val.get_mut("tokens").and_then(Value::as_object_mut) {
        tokens_obj.insert("access_token".to_string(), json!(new_access));
        if let Some(ref rt) = new_refresh {
            tokens_obj.insert("refresh_token".to_string(), json!(rt));
        }
        if let Some(ref idt) = new_id {
            tokens_obj.insert("id_token".to_string(), json!(idt));
        }
    }
    val["last_refresh"] = json!(Utc::now().to_rfc3339());
    let updated_raw =
        serde_json::to_string_pretty(&val).map_err(|e| format!("序列化更新后 auth.json 失败: {e}"))?;
    let acct_id = val
        .pointer("/tokens/account_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Ok((updated_raw, new_access, acct_id))
}

/// 按需手动查询单个官方 OAuth Codex 账号的实时额度（5h / 7d 窗口与重置时间）
pub fn fetch_account_quota(
    state_mutex: &Mutex<AppStateData>,
    account_id: &str,
) -> Result<CodexAccountProfile, String> {
    let codex_dir = codex_home_dir();
    let vault_dir = codex_vaults_dir();

    // 1. 短暂持锁读取账号元信息与代理配置
    let (profile, proxy_url) = {
        let data = state_mutex
            .lock()
            .map_err(|_| "状态锁异常".to_string())?;
        let found = data
            .codex_accounts
            .iter()
            .find(|a| a.id == account_id)
            .cloned()
            .ok_or_else(|| "未找到该 Codex 账号".to_string())?;
        if found.kind != "oauth" {
            return Err("仅官方 ChatGPT OAuth 账号支持查询官方额度".to_string());
        }
        (found, resolve_effective_proxy_url(&data))
    };

    // 2. 准备最新 auth.json（若本机 live 正是该账号且更新，则优先采用 live）
    let mut auth_raw = match load_vault_payload(&vault_dir, account_id)? {
        CodexVaultPayload::OAuth { auth_json_raw, .. } => auth_json_raw,
        _ => return Err("该账号不是官方 OAuth 凭据".to_string()),
    };
    let live = read_live_auth(&codex_dir);
    let is_live_same = live.auth_mode == "chatgpt"
        && profile.chatgpt_account_id.is_some()
        && live.chatgpt_account_id == profile.chatgpt_account_id;
    let mut vault_needs_save = false;
    let mut live_needs_save = false;

    if is_live_same {
        if let Some(ref live_raw) = live.raw {
            let vault_ts = parse_auth_json_str(&auth_raw)
                .ok()
                .and_then(|p| p.last_refresh_ms)
                .unwrap_or(0);
            let live_ts = live.last_refresh_ms.unwrap_or(0);
            if live_ts >= vault_ts {
                auth_raw = live_raw.clone();
                vault_needs_save = true;
            }
        }
    }

    let agents = build_quota_http_agents(proxy_url.as_deref());
    let auth_val: Value =
        serde_json::from_str(&auth_raw).map_err(|e| format!("解析 OAuth 凭据失败: {e}"))?;
    let mut access_token = auth_val
        .pointer("/tokens/access_token")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let mut chatgpt_acct = auth_val
        .pointer("/tokens/account_id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| profile.chatgpt_account_id.clone());

    // 若 access_token 缺失或已过期，直接先安全刷新一次并立即保存新 refresh_token
    if jwt_is_expired_or_missing(&access_token) {
        let (new_raw, new_acc, new_acct_id) = refresh_oauth_auth_json(&agents, &auth_raw)?;
        auth_raw = new_raw;
        access_token = new_acc;
        if new_acct_id.is_some() {
            chatgpt_acct = new_acct_id;
        }
        vault_needs_save = true;
        if is_live_same {
            live_needs_save = true;
        }
    }

    // 3. 请求官方 wham/usage；如遇 401 再尝试刷新一次重试
    let usage_json = match call_wham_usage(&agents, &access_token, chatgpt_acct.as_deref()) {
        Ok(val) => val,
        Err(WhamCallError::Unauthorized) => {
            let (new_raw, new_acc, new_acct_id) = refresh_oauth_auth_json(&agents, &auth_raw)?;
            auth_raw = new_raw;
            access_token = new_acc;
            if new_acct_id.is_some() {
                chatgpt_acct = new_acct_id;
            }
            vault_needs_save = true;
            if is_live_same {
                live_needs_save = true;
            }
            call_wham_usage(&agents, &access_token, chatgpt_acct.as_deref()).map_err(|e| match e {
                WhamCallError::Unauthorized => {
                    "刷新后仍返回 401，请重新登录该官方账号".to_string()
                }
                WhamCallError::Other(msg) => msg,
            })?
        }
        Err(WhamCallError::Other(msg)) => return Err(msg),
    };

    // 4. 若期间刷新或同步了最新 token，第一时间原子回写保险箱（与 live auth.json）
    let now_iso = Utc::now().to_rfc3339();
    if vault_needs_save {
        save_vault_payload(
            &vault_dir,
            account_id,
            &CodexVaultPayload::OAuth {
                auth_json_raw: auth_raw.clone(),
                saved_at: now_iso.clone(),
            },
        )?;
    }
    if live_needs_save {
        let _ = atomic_write(&codex_dir.join("auth.json"), auth_raw.as_bytes());
    }

    let quota = parse_wham_usage_json(&usage_json, now_iso);

    // 5. 短暂持锁更新持久化状态
    let mut data = state_mutex
        .lock()
        .map_err(|_| "状态锁异常".to_string())?;
    let idx = data
        .codex_accounts
        .iter()
        .position(|a| a.id == account_id)
        .ok_or_else(|| "账号已被删除".to_string())?;
    if quota.plan_type.is_some() {
        data.codex_accounts[idx].plan_type = quota.plan_type.clone();
    }
    data.codex_accounts[idx].last_quota = Some(quota);
    refresh_codex_vault_flags_at(&vault_dir, &codex_dir, &mut data);
    let updated = data.codex_accounts[idx].clone();
    save_state(&data)?;
    Ok(updated)
}

/// 批量按需查询所有已保存官方 OAuth 账号的额度（单号失败不阻断其它账号）
pub fn fetch_all_oauth_quotas(
    state_mutex: &Mutex<AppStateData>,
) -> Result<Vec<CodexAccountProfile>, String> {
    let oauth_ids: Vec<String> = {
        let data = state_mutex
            .lock()
            .map_err(|_| "状态锁异常".to_string())?;
        data.codex_accounts
            .iter()
            .filter(|a| a.kind == "oauth" && a.has_vault)
            .map(|a| a.id.clone())
            .collect()
    };

    for id in oauth_ids {
        if let Err(err_msg) = fetch_account_quota(state_mutex, &id) {
            if let Ok(mut data) = state_mutex.lock() {
                if let Some(acc) = data.codex_accounts.iter_mut().find(|a| a.id == id) {
                    let prev_plan = acc.plan_type.clone();
                    let mut q = acc.last_quota.clone().unwrap_or(CodexAccountQuota {
                        plan_type: prev_plan,
                        allowed: true,
                        limit_reached: false,
                        primary: None,
                        secondary: None,
                        has_credits: false,
                        unlimited_credits: false,
                        credits_balance: None,
                        fetched_at: Utc::now().to_rfc3339(),
                        error: None,
                    });
                    q.fetched_at = Utc::now().to_rfc3339();
                    q.error = Some(err_msg);
                    acc.last_quota = Some(q);
                    let _ = save_state(&data);
                }
            }
        }
    }

    let mut data = state_mutex
        .lock()
        .map_err(|_| "状态锁异常".to_string())?;
    refresh_codex_vault_flags(&mut data);
    Ok(data.codex_accounts.clone())
}

struct TempDirCleanup(PathBuf);

impl Drop for TempDirCleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// 手动按需唤醒单个官方 OAuth 账号的 5h 额度计时：
/// 使用一次性临时 CODEX_HOME + 官方 `codex.exe exec --ephemeral --ignore-user-config` 发送极简短消息，
/// 不切换当前主账号、不重启 Codex Desktop、不落盘聊天记录，结束后回写可能刷新的 token、彻底清理临时目录并刷新额度。
pub fn warmup_oauth_account(
    state_mutex: &Mutex<AppStateData>,
    account_id: &str,
) -> Result<CodexAccountProfile, String> {
    let codex_dir = codex_home_dir();
    let vault_dir = codex_vaults_dir();

    let codex_exe = locate_codex_cli_exe_at(&codex_dir).ok_or_else(|| {
        "未在本机找到官方 codex.exe，请先安装 Codex Desktop 或将 codex 加入 PATH".to_string()
    })?;

    let (profile, proxy_url) = {
        let data = state_mutex
            .lock()
            .map_err(|_| "状态锁异常".to_string())?;
        let found = data
            .codex_accounts
            .iter()
            .find(|a| a.id == account_id)
            .cloned()
            .ok_or_else(|| "未找到该 Codex 账号".to_string())?;
        if found.kind != "oauth" {
            return Err("仅官方 ChatGPT OAuth 账号支持唤醒 5h 额度计时".to_string());
        }
        (found, resolve_effective_proxy_url(&data))
    };

    // 读取最新凭据（若目标正是当前 live 账号且更新，优先取 live 防止使用旧 refresh_token）
    let mut auth_raw = match load_vault_payload(&vault_dir, account_id)? {
        CodexVaultPayload::OAuth { auth_json_raw, .. } => auth_json_raw,
        _ => return Err("该账号不是官方 OAuth 凭据".to_string()),
    };
    let live = read_live_auth(&codex_dir);
    let is_live_same = live.auth_mode == "chatgpt"
        && profile.chatgpt_account_id.is_some()
        && live.chatgpt_account_id == profile.chatgpt_account_id;
    if is_live_same {
        if let Some(ref live_raw) = live.raw {
            let vault_ts = parse_auth_json_str(&auth_raw)
                .ok()
                .and_then(|p| p.last_refresh_ms)
                .unwrap_or(0);
            if live.last_refresh_ms.unwrap_or(0) >= vault_ts {
                auth_raw = live_raw.clone();
            }
        }
    }

    // 准备一次性隔离目录（RAII Drop 确保无论成功/失败/超时都立刻删除临时目录及明文 auth.json）
    let temp_dir = std::env::temp_dir().join(format!("agy-codex-warmup-{}", Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).map_err(|e| format!("创建隔离临时目录失败: {e}"))?;
    let _cleanup = TempDirCleanup(temp_dir.clone());

    let temp_auth_path = temp_dir.join("auth.json");
    atomic_write(&temp_auth_path, auth_raw.as_bytes())?;
    let temp_stderr_path = temp_dir.join("stderr.log");
    let stderr_file = fs::File::create(&temp_stderr_path)
        .map_err(|e| format!("创建临时日志失败: {e}"))?;

    let mut cmd = hidden_command(&codex_exe.to_string_lossy());
    cmd.current_dir(&temp_dir)
        .env("CODEX_HOME", &temp_dir)
        .args([
            "exec",
            "--ephemeral",
            "--ignore-user-config",
            "--ignore-rules",
            "--skip-git-repo-check",
            "-s",
            "read-only",
            "-c",
            "model_reasoning_effort=low",
            "Reply OK.",
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::from(stderr_file));

    if let Some(ref proxy_str) = proxy_url {
        if std::env::var_os("HTTPS_PROXY").is_none() && std::env::var_os("https_proxy").is_none() {
            cmd.env("HTTPS_PROXY", proxy_str);
        }
        if std::env::var_os("HTTP_PROXY").is_none() && std::env::var_os("http_proxy").is_none() {
            cmd.env("HTTP_PROXY", proxy_str);
        }
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动官方 codex exec 唤醒进程失败: {e}"))?;

    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Ok(st),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err("唤醒请求超时（超过 60 秒），请检查网络或代理状态".to_string());
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(e) => break Err(format!("等待唤醒进程异常: {e}")),
        }
    };

    // 无论成功或失败，只要官方 codex.exe 在临时目录刷新了更新的 auth.json，立刻回写加密保险箱防止 refresh_token 丢失
    if let Ok(after_raw) = fs::read_to_string(&temp_auth_path) {
        if after_raw != auth_raw {
            if let Ok(parsed_after) = parse_auth_json_str(&after_raw) {
                if parsed_after.auth_mode == "chatgpt" {
                    let now_iso = Utc::now().to_rfc3339();
                    let _ = save_vault_payload(
                        &vault_dir,
                        account_id,
                        &CodexVaultPayload::OAuth {
                            auth_json_raw: after_raw.clone(),
                            saved_at: now_iso,
                        },
                    );
                    if is_live_same {
                        let _ = atomic_write(&codex_dir.join("auth.json"), after_raw.as_bytes());
                    }
                }
            }
        }
    }

    let exit_status = status?;
    if !exit_status.success() {
        let stderr_buf = fs::read_to_string(&temp_stderr_path).unwrap_or_default();
        let hint = stderr_buf
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim().chars().take(180).collect::<String>())
            .unwrap_or_else(|| format!("退出码 {:?}", exit_status.code()));
        return Err(format!("唤醒计时失败：{hint}"));
    }

    drop(_cleanup);

    // 唤醒成功后顺手刷新一次该账号官方额度，立刻更新 5h 倒计时
    match fetch_account_quota(state_mutex, account_id) {
        Ok(updated) => Ok(updated),
        Err(_) => {
            let data = state_mutex
                .lock()
                .map_err(|_| "状态锁异常".to_string())?;
            data.codex_accounts
                .iter()
                .find(|a| a.id == account_id)
                .cloned()
                .ok_or_else(|| "未找到该 Codex 账号".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::EnhancementConfig;

    fn make_jwt(payload_json: &Value) -> String {
        let header = B64_URL.encode(r#"{"alg":"RS256","typ":"JWT"}"#);
        let payload = B64_URL.encode(payload_json.to_string().as_bytes());
        format!("{header}.{payload}.sig")
    }

    fn empty_state() -> AppStateData {
        AppStateData {
            active_account_id: None,
            accounts: Vec::new(),
            switch_logs: Vec::new(),
            enhancement: EnhancementConfig::default(),
            model_prices: HashMap::new(),
            last_watchdog_event: None,
            codex_active_account_id: None,
            codex_accounts: Vec::new(),
            codex_unify_history_on_switch: true,
            codex_auto_restart_on_switch: true,
        }
    }

    #[test]
    fn parses_oauth_jwt_email_plan_and_account_id_locally() {
        let jwt = make_jwt(&json!({
            "email": "tester@example.com",
            "https://api.openai.com/auth": {
                "chatgpt_plan_type": "plus",
                "chatgpt_account_id": "acct-123"
            }
        }));
        let auth_raw = json!({
            "auth_mode": "chatgpt",
            "OPENAI_API_KEY": null,
            "tokens": {
                "id_token": jwt,
                "access_token": "acc",
                "refresh_token": "ref",
                "account_id": "acct-123"
            }
        })
        .to_string();

        let parsed = parse_auth_json_str(&auth_raw).unwrap();
        assert_eq!(parsed.auth_mode, "chatgpt");
        assert_eq!(parsed.email.as_deref(), Some("tester@example.com"));
        assert_eq!(parsed.plan_type.as_deref(), Some("plus"));
        assert_eq!(parsed.chatgpt_account_id.as_deref(), Some("acct-123"));
    }

    #[test]
    fn config_toml_partial_update_preserves_projects_mcp_and_comments() {
        let dir = std::env::temp_dir().join(format!("agy-codex-toml-{}", Uuid::new_v4()));
        let backup = dir.join("backups");
        fs::create_dir_all(&dir).unwrap();

        let original = r#"# 保留用户注释
model_context_window = 500000
model_provider = "OpenAI"
model = "gpt-5.4"

[model_providers.custom]
name = "OpenAI"
requires_openai_auth = true
supports_websockets = true
wire_api = "responses"

[projects.'d:\work\demo']
trust_level = "trusted"

[mcp_servers.node_repl]
command = "node_repl.exe"
"#;
        fs::write(dir.join("config.toml"), original).unwrap();

        let api_profile = CodexAccountProfile {
            id: "api-1".into(),
            name: "中转站".into(),
            kind: "api".into(),
            email: None,
            plan_type: None,
            chatgpt_account_id: None,
            base_url: Some("https://relay.example.com/v1".into()),
            model: Some("gpt-6.3-astra".into()),
            reasoning_effort: Some("high".into()),
            requires_openai_auth: false,
            disable_response_storage: Some(true),
            note: String::new(),
            color: "#38bdf8".into(),
            last_used_at: None,
            has_vault: true,
            is_active: false,
            import_source_id: None,
            last_quota: None,
        };
        apply_profile_to_config_toml(&dir, &backup, &api_profile).unwrap();

        let after_api = fs::read_to_string(dir.join("config.toml")).unwrap();
        assert!(after_api.contains("# 保留用户注释"));
        assert!(after_api.contains("model_context_window = 500000"));
        assert!(after_api.contains(r#"[projects.'d:\work\demo']"#));
        assert!(after_api.contains("[mcp_servers.node_repl]"));
        assert!(after_api.contains(r#"model_provider = "custom""#));
        assert!(after_api.contains(r#"base_url = "https://relay.example.com/v1""#));
        assert!(after_api.contains("requires_openai_auth = false"));
        assert!(after_api.contains("disable_response_storage = true"));
        assert!(!after_api.contains("supports_websockets"));
        assert!(backup.join("config.toml.initial.bak").is_file());

        // 切回官方 OAuth 后移除 base_url 和 disable_response_storage，恢复 supports_websockets
        let oauth_profile = CodexAccountProfile {
            kind: "oauth".into(),
            base_url: None,
            model: None,
            reasoning_effort: None,
            requires_openai_auth: true,
            disable_response_storage: None,
            ..api_profile
        };
        apply_profile_to_config_toml(&dir, &backup, &oauth_profile).unwrap();
        let after_oauth = fs::read_to_string(dir.join("config.toml")).unwrap();
        assert!(!after_oauth.contains("base_url"));
        assert!(!after_oauth.contains("disable_response_storage"));
        assert!(after_oauth.contains("requires_openai_auth = true"));
        assert!(after_oauth.contains("supports_websockets = true"));
        assert!(after_oauth.contains(r#"[projects.'d:\work\demo']"#));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unify_history_updates_sqlite_and_rollout_first_line_and_backs_up() {
        let dir = std::env::temp_dir().join(format!("agy-codex-hist-{}", Uuid::new_v4()));
        let backup = dir.join("backups");
        fs::create_dir_all(dir.join("sessions")).unwrap();

        let rollout_path = dir.join("sessions").join("r1.jsonl");
        let line1 = json!({
            "timestamp": "2026-12-18T00:00:00Z",
            "type": "session_meta",
            "payload": {
                "id": "t1",
                "model_provider": "OpenAI",
                "account_scoped": true,
                "creator_account_id": "acct-a",
                "creator_user_id": "user-a"
            }
        })
        .to_string();
        let line2 = r#"{"type":"message","text":"hello world"}"#;
        fs::write(&rollout_path, format!("{line1}\n{line2}\n")).unwrap();

        let db_path = dir.join("state_5.sqlite");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "CREATE TABLE threads (id TEXT PRIMARY KEY, rollout_path TEXT NOT NULL, model_provider TEXT NOT NULL, creator_user_id TEXT, creator_account_id TEXT)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO threads (id, rollout_path, model_provider, creator_user_id, creator_account_id) VALUES (?1, ?2, 'OpenAI', 'user-a', 'acct-a')",
            rusqlite::params!["t1", rollout_path.to_string_lossy().to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO threads (id, rollout_path, model_provider, creator_user_id, creator_account_id) VALUES ('t2', '', 'custom', NULL, 'acct-b')",
            [],
        )
        .unwrap();
        drop(conn);

        let res = unify_codex_history_at(&dir, &backup).unwrap();
        assert_eq!(res.unified_threads, 2);
        assert_eq!(res.unified_sessions, 1);
        assert!(backup.join("state_5.sqlite.pre-unify.bak").is_file());

        let conn2 = Connection::open(&db_path).unwrap();
        let rows: Vec<(String, Option<String>, Option<String>)> = conn2
            .prepare("SELECT model_provider, creator_account_id, creator_user_id FROM threads ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(
            rows,
            vec![
                ("custom".to_string(), None, None),
                ("custom".to_string(), None, None),
            ]
        );

        let updated_lines: Vec<String> = fs::read_to_string(&rollout_path)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(updated_lines.len(), 2);
        assert_eq!(updated_lines[1], line2);
        let meta: Value = serde_json::from_str(&updated_lines[0]).unwrap();
        assert_eq!(meta["payload"]["model_provider"], "custom");
        assert_eq!(meta["payload"]["account_scoped"], false);
        assert!(meta["payload"].get("creator_account_id").is_none());

        // 幂等：再执行一次应为 0 更新
        let res2 = unify_codex_history_at(&dir, &backup).unwrap();
        assert_eq!(res2.unified_threads, 0);
        assert_eq!(res2.unified_sessions, 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn switch_writes_back_refreshed_oauth_token_before_replacing() {
        let dir = std::env::temp_dir().join(format!("agy-codex-switch-{}", Uuid::new_v4()));
        let codex_dir = dir.join(".codex");
        let vault_dir = dir.join("vaults");
        fs::create_dir_all(&codex_dir).unwrap();
        fs::create_dir_all(&vault_dir).unwrap();

        let jwt_a = make_jwt(&json!({
            "email": "a@example.com",
            "https://api.openai.com/auth": { "chatgpt_plan_type": "plus", "chatgpt_account_id": "acct-a" }
        }));
        let auth_a_old = json!({
            "auth_mode": "chatgpt",
            "tokens": { "id_token": jwt_a, "access_token": "old-acc", "refresh_token": "old-ref", "account_id": "acct-a" }
        })
        .to_string();
        let auth_a_fresh = json!({
            "auth_mode": "chatgpt",
            "tokens": { "id_token": jwt_a, "access_token": "fresh-acc", "refresh_token": "fresh-ref", "account_id": "acct-a" }
        })
        .to_string();
        fs::write(codex_dir.join("auth.json"), &auth_a_fresh).unwrap();

        save_vault_payload(
            &vault_dir,
            "id-a",
            &CodexVaultPayload::OAuth {
                auth_json_raw: auth_a_old,
                saved_at: Utc::now().to_rfc3339(),
            },
        )
        .unwrap();
        save_vault_payload(
            &vault_dir,
            "id-b",
            &CodexVaultPayload::Api {
                api_key: "sk-test-relay".into(),
                saved_at: Utc::now().to_rfc3339(),
            },
        )
        .unwrap();

        let mut st = empty_state();
        st.codex_active_account_id = Some("id-a".into());
        st.codex_accounts = vec![
            CodexAccountProfile {
                id: "id-a".into(),
                name: "Official A".into(),
                kind: "oauth".into(),
                email: Some("a@example.com".into()),
                plan_type: Some("plus".into()),
                chatgpt_account_id: Some("acct-a".into()),
                base_url: None,
                model: None,
                reasoning_effort: None,
                requires_openai_auth: true,
                disable_response_storage: None,
                note: String::new(),
                color: "#38bdf8".into(),
                last_used_at: None,
                has_vault: true,
                is_active: true,
                import_source_id: None,
                last_quota: None,
            },
            CodexAccountProfile {
                id: "id-b".into(),
                name: "Relay B".into(),
                kind: "api".into(),
                email: None,
                plan_type: None,
                chatgpt_account_id: None,
                base_url: Some("https://relay.example.com/v1".into()),
                model: Some("gpt-5.4".into()),
                reasoning_effort: Some("medium".into()),
                requires_openai_auth: true,
                disable_response_storage: None,
                note: String::new(),
                color: "#a78bfa".into(),
                last_used_at: None,
                has_vault: true,
                is_active: false,
                import_source_id: None,
                last_quota: None,
            },
        ];

        // 直接调用核心内部逻辑（不触碰真实 APPDATA state.json）
        let wb = writeback_current_oauth_if_matched(&codex_dir, &vault_dir, &mut st, "id-b");
        assert_eq!(wb.as_deref(), Some("Official A"));
        match load_vault_payload(&vault_dir, "id-a").unwrap() {
            CodexVaultPayload::OAuth { auth_json_raw, .. } => {
                assert!(auth_json_raw.contains("fresh-ref"));
            }
            _ => panic!("expected oauth payload"),
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn imports_cc_switch_oauth_and_api_idempotently() {
        let dir = std::env::temp_dir().join(format!("agy-cc-import-{}", Uuid::new_v4()));
        let cc_dir = dir.join(".cc-switch");
        let codex_dir = dir.join(".codex");
        let vault_dir = dir.join("vaults");
        fs::create_dir_all(&cc_dir).unwrap();
        fs::create_dir_all(&codex_dir).unwrap();
        fs::create_dir_all(&vault_dir).unwrap();

        let jwt = make_jwt(&json!({
            "email": "pro@example.com",
            "https://api.openai.com/auth": { "chatgpt_plan_type": "pro", "chatgpt_account_id": "acct-pro" }
        }));
        fs::write(
            cc_dir.join("codex_oauth_auth.json"),
            json!({
                "version": 1,
                "accounts": {
                    "acct-pro": {
                        "account_id": "acct-pro",
                        "chatgpt_account_id": "acct-pro",
                        "email": "pro@example.com",
                        "refresh_token": "ref-pro-fresh-20261217",
                        "id_token": jwt,
                        "token_updated_at_ms": 1797482808000_i64
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
        // 模拟陈年旧 stash（2026-08-03），验证导入绝不会被旧 stash 覆盖新 refresh_token
        fs::write(
            cc_dir.join("codex-login-stash.json"),
            json!({
                "version": 1,
                "logins": {
                    "sub:old|account:acct-pro": {
                        "auth_mode": "chatgpt",
                        "last_refresh": "2026-08-03T12:00:00Z",
                        "tokens": {
                            "account_id": "acct-pro",
                            "access_token": "hdr.oldexp.sig",
                            "id_token": jwt,
                            "refresh_token": "ref-pro-stale-20260803"
                        }
                    }
                }
            })
            .to_string(),
        )
        .unwrap();

        let db = Connection::open(cc_dir.join("cc-switch.db")).unwrap();
        db.execute(
            "CREATE TABLE providers (id TEXT PRIMARY KEY, app_type TEXT, name TEXT, settings_config TEXT, category TEXT, created_at INTEGER, sort_index INTEGER, notes TEXT, meta TEXT)",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO providers VALUES ('p-off', 'codex', 'OpenAI 主号', '{}', 'official', 1, 1, '', ?1)",
            [json!({"authBinding": {"accountId": "acct-pro"}}).to_string()],
        )
        .unwrap();
        db.execute(
            "INSERT INTO providers VALUES ('p-api', 'codex', '自建中转', ?1, NULL, 2, 2, '测试备注', '{}')",
            [json!({
                "auth": { "OPENAI_API_KEY": "sk-relay-123" },
                "config": "model_provider = \"OpenAI\"\nmodel = \"gpt-5.5\"\ndisable_response_storage = true\n[model_providers.OpenAI]\nbase_url = \"https://api.relay.test/v1\"\nrequires_openai_auth = false\n"
            })
            .to_string()],
        )
        .unwrap();
        drop(db);

        // 完整跑一遍导入 + 二次幂等去重校验（persist = false 不触碰真实 state.json）
        let state_mutex = Mutex::new(empty_state());
        let first =
            import_from_cc_switch_impl(&cc_dir, &codex_dir, &vault_dir, &state_mutex, false)
                .unwrap();
        assert_eq!(first.imported_oauth, 1);
        assert_eq!(first.imported_api, 1);
        assert_eq!(first.skipped_duplicates, 0);

        let second =
            import_from_cc_switch_impl(&cc_dir, &codex_dir, &vault_dir, &state_mutex, false)
                .unwrap();
        assert_eq!(second.imported_oauth, 0);
        assert_eq!(second.updated_oauth, 0);
        assert_eq!(second.imported_api, 0);
        assert_eq!(second.skipped_duplicates, 2);

        let st = state_mutex.lock().unwrap();
        assert_eq!(st.codex_accounts.len(), 2);
        let off = st.codex_accounts.iter().find(|a| a.kind == "oauth").unwrap();
        assert_eq!(off.name, "OpenAI 主号");
        assert_eq!(off.email.as_deref(), Some("pro@example.com"));
        assert_eq!(off.plan_type.as_deref(), Some("pro"));
        assert!(off.has_vault);
        match load_vault_payload(&vault_dir, &off.id).unwrap() {
            CodexVaultPayload::OAuth { auth_json_raw, .. } => {
                assert!(auth_json_raw.contains("ref-pro-fresh-20261217"));
                assert!(!auth_json_raw.contains("ref-pro-stale-20260803"));
                assert!(auth_json_raw.contains("2000-01-01T00:00:00Z"));
            }
            _ => panic!("expected oauth payload"),
        }
        let off_id = off.id.clone();
        drop(st);

        // 模拟用户之前误导入了旧 stash 快照，再次导入应自动原地刷新为最新 refresh_token
        save_vault_payload(
            &vault_dir,
            &off_id,
            &CodexVaultPayload::OAuth {
                auth_json_raw: json!({
                    "auth_mode": "chatgpt",
                    "last_refresh": "2026-08-03T12:00:00Z",
                    "tokens": { "account_id": "acct-pro", "refresh_token": "ref-pro-stale-20260803", "id_token": jwt, "access_token": "hdr.oldexp.sig" }
                })
                .to_string(),
                saved_at: Utc::now().to_rfc3339(),
            },
        )
        .unwrap();
        let refreshed =
            import_from_cc_switch_impl(&cc_dir, &codex_dir, &vault_dir, &state_mutex, false)
                .unwrap();
        assert_eq!(refreshed.updated_oauth, 1);
        match load_vault_payload(&vault_dir, &off_id).unwrap() {
            CodexVaultPayload::OAuth { auth_json_raw, .. } => {
                assert!(auth_json_raw.contains("ref-pro-fresh-20261217"));
            }
            _ => panic!("expected refreshed oauth payload"),
        }

        let st = state_mutex.lock().unwrap();

        let api = st.codex_accounts.iter().find(|a| a.kind == "api").unwrap();
        assert_eq!(api.name, "自建中转");
        assert_eq!(api.base_url.as_deref(), Some("https://api.relay.test/v1"));
        assert_eq!(api.model.as_deref(), Some("gpt-5.5"));
        assert!(!api.requires_openai_auth);
        assert_eq!(api.disable_response_storage, Some(true));
        assert!(api.has_vault);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_wham_usage_quota_windows_and_credits() {
        let sample = json!({
            "plan_type": "plus",
            "rate_limit": {
                "allowed": true,
                "limit_reached": false,
                "primary_window": {
                    "used_percent": 85,
                    "limit_window_seconds": 18000,
                    "reset_after_seconds": 3301,
                    "reset_at": 1797535893
                },
                "secondary_window": {
                    "used_percent": 94,
                    "limit_window_seconds": 604800,
                    "reset_after_seconds": 141834,
                    "reset_at": 1797674426
                }
            },
            "credits": {
                "has_credits": true,
                "unlimited": false,
                "balance": "12.50"
            }
        });

        let q = parse_wham_usage_json(&sample, "2026-12-18T02:36:00Z".into());
        assert_eq!(q.plan_type.as_deref(), Some("plus"));
        assert!(q.allowed);
        assert!(!q.limit_reached);
        assert!(q.has_credits);
        assert!(!q.unlimited_credits);
        assert_eq!(q.credits_balance.as_deref(), Some("12.50"));
        let p = q.primary.unwrap();
        assert!((p.used_percent - 85.0).abs() < 1e-6);
        assert_eq!(p.limit_window_seconds, Some(18000));
        assert_eq!(p.reset_at, Some(1797535893));
        let s = q.secondary.unwrap();
        assert!((s.used_percent - 94.0).abs() < 1e-6);
        assert_eq!(s.limit_window_seconds, Some(604800));
    }
}

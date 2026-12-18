mod accounts;
mod cdp;
mod codex_accounts;
mod codex_review;
mod file_opener;
mod models;
mod proxy;
mod storage;
mod translate;
mod usage;
mod watchdog_monitor;

use models::{
    AccountProfile, AppStateData, CcSwitchImportResult, CodexAccountProfile,
    CodexHistoryUnifyResult, CodexLiveStatus, CodexSwitchResult, DetectedOpenApp,
    EnhancementConfig, ModelPrice, ProxyDiagnostic, SystemStatus, UsageDashboard,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, State, WindowEvent};
use uuid::Uuid;

struct ToolkitState {
    data: Mutex<AppStateData>,
    account_operation: Mutex<()>,
}

async fn run_account_operation<T: Send + 'static>(
    app: tauri::AppHandle,
    operation: impl FnOnce(&ToolkitState) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<ToolkitState>();
        // 排队、凭据读写和状态提交均在同一个阻塞任务内，命令等待被取消时也不会提前释放锁。
        let _guard = state
            .account_operation
            .lock()
            .map_err(|_| "账号操作锁异常".to_string())?;
        operation(&state)
    })
    .await
    .map_err(|e| format!("账号操作任务异常: {e}"))?
}

#[tauri::command]
fn get_monitored_sessions() -> watchdog_monitor::WatchdogMonitorSnapshot {
    watchdog_monitor::get_latest_snapshot()
}

#[tauri::command]
async fn get_accounts(state: State<'_, ToolkitState>) -> Result<Vec<AccountProfile>, String> {
    let mut snapshot = {
        let data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
        data.clone()
    };
    let (accounts, backfilled_emails) =
        tauri::async_runtime::spawn_blocking(move || {
            let changed = accounts::refresh_vault_flags(&mut snapshot);
            let pairs: Vec<(String, Option<String>)> = if changed {
                snapshot
                    .accounts
                    .iter()
                    .map(|a| (a.id.clone(), a.email.clone()))
                    .collect()
            } else {
                Vec::new()
            };
            (snapshot.accounts, pairs)
        })
        .await
        .map_err(|e| format!("读取账号列表失败: {e}"))?;

    if !backfilled_emails.is_empty() {
        if let Ok(mut data) = state.data.lock() {
            for (id, em) in backfilled_emails {
                if let Some(a) = data.accounts.iter_mut().find(|x| x.id == id) {
                    if a.email.is_none() && em.is_some() {
                        a.email = em;
                    }
                }
            }
            let _ = storage::save_state(&data);
        }
    }
    Ok(accounts)
}

#[tauri::command]
async fn get_current_login_email(app: tauri::AppHandle) -> Option<String> {
    run_account_operation(app, |_| Ok(accounts::read_current_login_email()))
        .await
        .ok()
        .flatten()
}

#[tauri::command]
async fn add_account(
    app: tauri::AppHandle,
    name: String,
    note: String,
    color: String,
    capture_now: bool,
) -> Result<AccountProfile, String> {
    run_account_operation(app, move |state| {
        add_account_profile(state, name, note, color, capture_now)
    })
    .await
}

fn add_account_profile(
    state: &ToolkitState,
    name: String,
    note: String,
    color: String,
    capture_now: bool,
) -> Result<AccountProfile, String> {
    let id = Uuid::new_v4().to_string();
    let captured_email = if capture_now {
        accounts::snapshot_current_credential(&id)?
    } else {
        None
    };

    let mut data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
    let mut has_vault = false;
    let mut is_active = false;
    let mut last_used_at = None;
    if capture_now {
        has_vault = true;
        is_active = true;
        last_used_at = Some(chrono::Utc::now().to_rfc3339());
        data.active_account_id = Some(id.clone());
    }

    let profile = AccountProfile {
        id: id.clone(),
        name: name.trim().to_string(),
        email: captured_email,
        note: note.trim().to_string(),
        color,
        retry_after: None,
        last_used_at,
        has_vault,
        is_active,
    };
    data.accounts.push(profile.clone());
    let _ = accounts::refresh_vault_flags(&mut data);
    storage::save_state(&data)?;
    Ok(profile)
}

#[tauri::command]
fn update_account(
    state: State<ToolkitState>,
    id: String,
    name: String,
    note: String,
    color: String,
    retry_after: Option<String>,
) -> Result<AccountProfile, String> {
    let mut data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
    let idx = data
        .accounts
        .iter()
        .position(|a| a.id == id)
        .ok_or_else(|| "未找到该账号".to_string())?;
    data.accounts[idx].name = name.trim().to_string();
    data.accounts[idx].note = note.trim().to_string();
    data.accounts[idx].color = color;
    data.accounts[idx].retry_after = retry_after;
    let updated = data.accounts[idx].clone();
    storage::save_state(&data)?;
    Ok(updated)
}

#[tauri::command]
async fn capture_account_credential(
    app: tauri::AppHandle,
    id: String,
) -> Result<AccountProfile, String> {
    run_account_operation(app, move |state| capture_account_profile(state, id)).await
}

fn capture_account_profile(state: &ToolkitState, id: String) -> Result<AccountProfile, String> {
    let mut data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
    let idx = data
        .accounts
        .iter()
        .position(|a| a.id == id)
        .ok_or_else(|| "未找到该账号".to_string())?;
    let detected_email = accounts::snapshot_current_credential(&id)?;
    if detected_email.is_some() {
        data.accounts[idx].email = detected_email;
    }
    data.active_account_id = Some(id.clone());
    data.accounts[idx].last_used_at = Some(chrono::Utc::now().to_rfc3339());
    let _ = accounts::refresh_vault_flags(&mut data);
    let updated = data.accounts[idx].clone();
    storage::save_state(&data)?;
    Ok(updated)
}

#[tauri::command]
async fn switch_account(app: tauri::AppHandle, id: String) -> Result<AccountProfile, String> {
    run_account_operation(app, move |state| accounts::switch_to_account(&state.data, &id)).await
}

#[tauri::command]
fn delete_account(state: State<ToolkitState>, id: String) -> Result<(), String> {
    let mut data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
    data.accounts.retain(|a| a.id != id);
    if data.active_account_id.as_deref() == Some(id.as_str()) {
        data.active_account_id = None;
    }
    accounts::delete_vault_file(&id);
    storage::save_state(&data)?;
    Ok(())
}

// ==================== Codex 轻量账号切换命令 ====================

#[tauri::command]
async fn get_codex_accounts(
    state: State<'_, ToolkitState>,
) -> Result<Vec<CodexAccountProfile>, String> {
    let mut snapshot = {
        let data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
        data.clone()
    };
    let (accounts, matched_active) = tauri::async_runtime::spawn_blocking(move || {
        codex_accounts::refresh_codex_vault_flags(&mut snapshot);
        (snapshot.codex_accounts, snapshot.codex_active_account_id)
    })
    .await
    .map_err(|e| format!("读取 Codex 账号列表失败: {e}"))?;

    if let Ok(mut data) = state.data.lock() {
        if data.codex_active_account_id != matched_active {
            data.codex_active_account_id = matched_active;
            let _ = storage::save_state(&data);
        }
    }
    Ok(accounts)
}

#[tauri::command]
async fn get_codex_live_status(state: State<'_, ToolkitState>) -> Result<CodexLiveStatus, String> {
    let snapshot = {
        let data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
        data.clone()
    };
    tauri::async_runtime::spawn_blocking(move || codex_accounts::get_live_status(&snapshot))
        .await
        .map_err(|e| format!("读取 Codex 实时状态失败: {e}"))
}

#[tauri::command]
fn set_codex_unify_history_on_switch(
    state: State<ToolkitState>,
    enabled: bool,
) -> Result<bool, String> {
    let mut data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
    data.codex_unify_history_on_switch = enabled;
    storage::save_state(&data)?;
    Ok(enabled)
}

#[tauri::command]
fn set_codex_auto_restart_on_switch(
    state: State<ToolkitState>,
    enabled: bool,
) -> Result<bool, String> {
    let mut data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
    data.codex_auto_restart_on_switch = enabled;
    storage::save_state(&data)?;
    Ok(enabled)
}

#[tauri::command]
async fn capture_current_codex_account(
    app: tauri::AppHandle,
    name: Option<String>,
    note: String,
    color: String,
) -> Result<CodexAccountProfile, String> {
    run_account_operation(app, move |state| {
        codex_accounts::capture_current_as_account(&state.data, name, note, color)
    })
    .await
}

#[tauri::command]
async fn recapture_codex_oauth_account(
    app: tauri::AppHandle,
    id: String,
) -> Result<CodexAccountProfile, String> {
    run_account_operation(app, move |state| {
        codex_accounts::recapture_oauth_account(&state.data, &id)
    })
    .await
}

#[tauri::command]
async fn login_new_codex_oauth_account(
    app: tauri::AppHandle,
    name: Option<String>,
    note: String,
    color: String,
) -> Result<CodexAccountProfile, String> {
    run_account_operation(app, move |state| {
        codex_accounts::login_new_oauth_account(&state.data, name, note, color)
    })
    .await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn save_codex_api_account(
    app: tauri::AppHandle,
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
    run_account_operation(app, move |state| {
        codex_accounts::save_api_account(
            &state.data,
            id,
            name,
            base_url,
            api_key,
            model,
            reasoning_effort,
            requires_openai_auth,
            disable_response_storage,
            note,
            color,
        )
    })
    .await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn update_codex_account(
    app: tauri::AppHandle,
    id: String,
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
    run_account_operation(app, move |state| {
        codex_accounts::update_account_meta(
            &state.data,
            &id,
            name,
            note,
            color,
            model,
            reasoning_effort,
            base_url,
            api_key,
            requires_openai_auth,
            disable_response_storage,
        )
    })
    .await
}

#[tauri::command]
async fn switch_codex_account(
    app: tauri::AppHandle,
    id: String,
    unify_history: Option<bool>,
    auto_restart: Option<bool>,
) -> Result<CodexSwitchResult, String> {
    run_account_operation(app, move |state| {
        codex_accounts::switch_to_account(&state.data, &id, unify_history, auto_restart)
    })
    .await
}

#[tauri::command]
fn delete_codex_account(state: State<ToolkitState>, id: String) -> Result<(), String> {
    let mut data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
    data.codex_accounts.retain(|a| a.id != id);
    if data.codex_active_account_id.as_deref() == Some(id.as_str()) {
        data.codex_active_account_id = None;
    }
    codex_accounts::delete_vault_file(&id);
    storage::save_state(&data)?;
    Ok(())
}

#[tauri::command]
async fn unify_codex_history_now(app: tauri::AppHandle) -> Result<CodexHistoryUnifyResult, String> {
    run_account_operation(app, |_| codex_accounts::unify_codex_history()).await
}

#[tauri::command]
async fn import_codex_from_cc_switch(
    app: tauri::AppHandle,
) -> Result<CcSwitchImportResult, String> {
    run_account_operation(app, |state| codex_accounts::import_from_cc_switch(&state.data)).await
}

#[tauri::command]
async fn restart_codex_desktop(app: tauri::AppHandle) -> Result<String, String> {
    run_account_operation(app, |_| codex_accounts::restart_codex_desktop()).await
}

#[tauri::command]
async fn fetch_codex_account_quota(
    app: tauri::AppHandle,
    id: String,
) -> Result<CodexAccountProfile, String> {
    run_account_operation(app, move |state| {
        codex_accounts::fetch_account_quota(&state.data, &id)
    })
    .await
}

#[tauri::command]
async fn fetch_all_codex_quotas(
    app: tauri::AppHandle,
) -> Result<Vec<CodexAccountProfile>, String> {
    run_account_operation(app, |state| {
        codex_accounts::fetch_all_oauth_quotas(&state.data)
    })
    .await
}

#[tauri::command]
async fn warmup_codex_account(
    app: tauri::AppHandle,
    id: String,
) -> Result<CodexAccountProfile, String> {
    run_account_operation(app, move |state| {
        codex_accounts::warmup_oauth_account(&state.data, &id)
    })
    .await
}

#[tauri::command]
async fn get_usage_dashboard(
    state: State<'_, ToolkitState>,
    range: String,
    model_filter: Option<String>,
    source_filter: Option<String>,
) -> Result<UsageDashboard, String> {
    // 只短暂持有锁拷贝单价表，SQLite / JSONL 全盘扫描放到后台线程池，绝不阻塞 UI 与其他 Tab
    let prices = {
        let data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
        data.model_prices.clone()
    };
    tauri::async_runtime::spawn_blocking(move || {
        usage::build_usage_dashboard(
            &range,
            model_filter.as_deref(),
            source_filter.as_deref(),
            &prices,
        )
    })
    .await
    .map_err(|e| format!("用量统计计算异常: {e}"))?
}

#[tauri::command]
fn get_model_prices(state: State<ToolkitState>) -> Result<HashMap<String, ModelPrice>, String> {
    let data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
    Ok(data.model_prices.clone())
}

#[tauri::command]
fn save_model_prices(
    state: State<ToolkitState>,
    prices: HashMap<String, ModelPrice>,
) -> Result<(), String> {
    let mut data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
    data.model_prices = prices;
    storage::save_state(&data)
}

#[tauri::command]
fn get_enhancement_config(state: State<ToolkitState>) -> Result<EnhancementConfig, String> {
    let data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
    Ok(data.enhancement.clone())
}

#[tauri::command]
async fn save_enhancement_config(
    app: tauri::AppHandle,
    state: State<'_, ToolkitState>,
    config: EnhancementConfig,
) -> Result<String, String> {
    let version = {
        let mut data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
        let previous = std::mem::replace(&mut data.enhancement, config.clone());
        if let Err(err) = storage::save_state(&data) {
            data.enhancement = previous;
            return Err(err);
        }
        let version = cdp::CONFIG_VERSION.fetch_add(1, Ordering::SeqCst) + 1;
        if !config.watchdog_enabled {
            watchdog_monitor::reset_global_monitor();
        }
        let _ = app.emit("enhancements:saved", &config);
        version
    };
    let res = tauri::async_runtime::spawn_blocking(move || cdp::sync_inject_enhancements(&config, version))
        .await
        .map_err(|e| format!("同步配置异常: {e}"))?;
    match res {
        Ok(msg) => Ok(msg),
        Err(_) => Ok("配置已保存（待 Antigravity 启动后自动生效）".to_string()),
    }
}

#[tauri::command]
async fn apply_enhancements_now(state: State<'_, ToolkitState>) -> Result<String, String> {
    let (cfg, version) = {
        let data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
        (data.enhancement.clone(), cdp::CONFIG_VERSION.load(Ordering::SeqCst))
    };
    tauri::async_runtime::spawn_blocking(move || cdp::sync_inject_enhancements(&cfg, version))
        .await
        .map_err(|e| format!("同步增强配置异常: {e}"))?
}

#[tauri::command]
async fn get_detected_open_apps(
    state: State<'_, ToolkitState>,
) -> Result<Vec<DetectedOpenApp>, String> {
    let custom_apps = {
        let data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
        data.enhancement.custom_open_apps.clone()
    };
    tauri::async_runtime::spawn_blocking(move || file_opener::detect_installed_apps(&custom_apps))
        .await
        .map_err(|e| format!("探测本地可用程序失败: {e}"))
}

#[tauri::command]
async fn get_system_status(state: State<'_, ToolkitState>) -> Result<SystemStatus, String> {
    let (active_account_name, last_watchdog_event) = {
        let data = state.data.lock().map_err(|_| "状态锁异常".to_string())?;
        let active_name = data.active_account_id.as_ref().and_then(|aid| {
            data.accounts
                .iter()
                .find(|a| &a.id == aid)
                .map(|a| a.name.clone())
        });
        (active_name, data.last_watchdog_event.clone())
    };

    // 将 PowerShell 进程枚举与本地 CDP 探测全部放进后台线程池，彻底消除切换卡顿
    tauri::async_runtime::spawn_blocking(move || {
        let exe_path = accounts::agy_exe_path().map(|p| p.to_string_lossy().to_string());
        let agy_version = accounts::read_agy_version();
        let pids = accounts::list_my_agy_pids();
        let cdp_res = cdp::find_hub_ws_urls();
        let (cdp_connected, cdp_port) = match cdp_res {
            Ok((port, _)) => (true, Some(port)),
            Err(_) => (false, cdp::read_cdp_port()),
        };

        Ok(SystemStatus {
            agy_exe_path: exe_path,
            agy_version,
            agy_running: !pids.is_empty(),
            agy_pid_count: pids.len(),
            cdp_connected,
            cdp_port,
            usage_last_updated: usage::latest_usage_mtime(),
            last_watchdog_event,
            active_account_name,
        })
    })
    .await
    .map_err(|e| format!("获取状态异常: {e}"))?
}

#[tauri::command]
async fn inspect_proxy_status(mode: String, manual_url: String) -> Result<ProxyDiagnostic, String> {
    tauri::async_runtime::spawn_blocking(move || proxy::inspect_proxy_status(&mode, &manual_url))
        .await
        .map_err(|e| format!("检测代理状态异常: {e}"))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct RestartAgyResult {
    applied_proxy_url: Option<String>,
}

#[tauri::command]
async fn restart_current_agy(app: tauri::AppHandle) -> Result<RestartAgyResult, String> {
    run_account_operation(app, |state| {
        accounts::stop_my_agy_instance()?;
        let cfg = state
            .data
            .lock()
            .map_err(|_| "状态锁异常".to_string())?
            .enhancement
            .clone();
        let applied_proxy_url = accounts::launch_official_agy(&cfg)?;
        Ok(RestartAgyResult { applied_proxy_url })
    })
    .await
}

fn needs_background_enhancement_sync(cfg: &EnhancementConfig) -> bool {
    cfg.localize_zh
        || cfg.translate_thought_zh
        || cfg.show_metrics_bar
        || cfg.file_context_menu
        || cfg.christmas_theme_enabled
        || (cfg.quick_phrases_enabled && !cfg.quick_phrases.is_empty())
}

#[cfg(test)]
#[test]
fn christmas_theme_alone_needs_background_enhancement_sync() {
    let mut cfg = EnhancementConfig {
        show_metrics_bar: false,
        ..Default::default()
    };
    assert!(!cfg.watchdog_enabled);
    assert!(!needs_background_enhancement_sync(&cfg));
    cfg.christmas_theme_enabled = true;
    assert!(needs_background_enhancement_sync(&cfg));
}

fn exit_toolkit(app: tauri::AppHandle) {
    static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);
    if !EXIT_REQUESTED.swap(true, Ordering::SeqCst) {
        std::thread::spawn(move || {
            cdp::notify_host_offline();
            app.exit(0);
        });
    }
}

fn notify_windows_balloon(title: &str, body: &str) {
    #[cfg(windows)]
    {
        let t = title.replace('\'', "''");
        let b = body.replace('\'', "''");
        let ps = format!(
            r#"Add-Type -AssemblyName System.Windows.Forms;
$n = New-Object System.Windows.Forms.NotifyIcon;
$n.Icon = [System.Drawing.SystemIcons]::Information;
$n.Visible = $true;
$n.ShowBalloonTip(6000, '{t}', '{b}', [System.Windows.Forms.ToolTipIcon]::Info);
Start-Sleep -Seconds 6;
$n.Dispose();"#
        );
        std::thread::spawn(move || {
            let _ = accounts::hidden_command("powershell.exe")
                .args(["-NoProfile", "-Command", &ps])
                .output();
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (title, body);
    }
}

#[cfg(windows)]
fn acquire_single_instance_or_focus_existing() -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let mutex_name = to_wide("Local\\AgyToolkit_SingleInstance_Mutex_v1");
    unsafe {
        let handle = CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            for title in [
                "AgyToolkit · AGY 工具箱",
                "AgyToolkit · Antigravity Companion",
            ] {
                let title_w = to_wide(title);
                if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title_w.as_ptr())) {
                    if !hwnd.is_invalid() {
                        let _ = ShowWindow(hwnd, SW_SHOW);
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                        let _ = SetForegroundWindow(hwnd);
                        break;
                    }
                }
            }
            return None;
        }
        Some(handle)
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    std::panic::set_hook(Box::new(|info| {
        let log_path = storage::toolkit_data_dir().join("crash.log");
        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let bt = std::backtrace::Backtrace::force_capture();
        let entry = format!("[{ts}] PANIC: {info}\n{bt}\n\n");
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, entry.as_bytes()));
    }));

    #[cfg(windows)]
    let _single_instance_guard = match acquire_single_instance_or_focus_existing() {
        Some(h) => h,
        None => return,
    };

    let initial = match storage::load_state() {
        Ok(state) => state,
        Err(err) => {
            eprintln!("{err}");
            #[cfg(windows)]
            {
                use windows::core::{w, PCWSTR};
                use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};
                let message: Vec<_> = err.encode_utf16().chain(Some(0)).collect();
                unsafe { MessageBoxW(None, PCWSTR(message.as_ptr()), w!("AgyToolkit"), MB_ICONERROR) };
            }
            return;
        }
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(ToolkitState {
            data: Mutex::new(initial),
            account_operation: Mutex::new(()),
        })
        .setup(|app| {
            // 系统托盘菜单：打开主界面 / 暂停或恢复防卡死 / 退出
            let open_item = MenuItem::with_id(app, "open", "打开 AgyToolkit", true, None::<&str>)?;
            let toggle_wd_item =
                MenuItem::with_id(app, "toggle_watchdog", "暂停 / 恢复防卡死", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出 AgyToolkit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_item, &toggle_wd_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("AgyToolkit · AGY 工具箱")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.unminimize();
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "toggle_watchdog" => {
                        let state = app.state::<ToolkitState>();
                        let cfg_opt = {
                            if let Ok(mut data) = state.data.lock() {
                                let enabled = !data.enhancement.watchdog_enabled;
                                data.enhancement.watchdog_enabled = enabled;
                                if storage::save_state(&data).is_ok() {
                                    let version = cdp::CONFIG_VERSION.fetch_add(1, Ordering::SeqCst) + 1;
                                    if !enabled {
                                        watchdog_monitor::reset_global_monitor();
                                    }
                                    if let Some(w) = app.get_webview_window("main") {
                                        let _ = w.emit("tray:watchdog-toggled", enabled);
                                    }
                                    Some((data.enhancement.clone(), version))
                                } else {
                                    data.enhancement.watchdog_enabled = !enabled;
                                    None
                                }
                            } else {
                                None
                            }
                        };
                        if let Some((cfg, version)) = cfg_opt {
                            std::thread::spawn(move || {
                                let _ = cdp::sync_inject_enhancements(&cfg, version);
                            });
                        }
                    }
                    "quit" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.hide();
                        }
                        exit_toolkit(app.clone());
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.unminimize();
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app)?;

            // 后台保活线程 1：每 3 秒同步增强注入、全会话独立计时防卡死监控、侧栏卡顿提醒与账号预计重试提醒
            let app_handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut notified_retry_keys: std::collections::HashSet<String> =
                    std::collections::HashSet::new();
                let mut last_seen_page_event: Option<String> = None;
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    let state = app_handle.state::<ToolkitState>();
                    let snapshot = state
                        .data
                        .lock()
                        .ok()
                        .map(|d| (d.enhancement.clone(), d.accounts.clone(), cdp::CONFIG_VERSION.load(Ordering::SeqCst)));
                    if let Some((cfg, accounts, version)) = snapshot {
                        if cfg.watchdog_enabled {
                            let (evt_opt, monitor_snap, new_alerts) =
                                cdp::sync_inject_and_monitor(&cfg, version);
                            // CDP 同步期间可能已通过托盘或设置页修改/关闭防卡死，版本号变更时放弃回写旧快照。
                            if let Some(mut data) = state
                                .data
                                .lock()
                                .ok()
                                .filter(|d| {
                                    d.enhancement.watchdog_enabled
                                        && cdp::CONFIG_VERSION.load(Ordering::SeqCst) == version
                                })
                            {
                                let window = app_handle.get_webview_window("main");
                                if let Some(w) = &window {
                                    let _ = w.emit("watchdog:monitor-update", &monitor_snap);
                                }
                                let mut event_to_save = evt_opt.filter(|evt| {
                                    last_seen_page_event.as_deref() != Some(evt.as_str())
                                });
                                if let Some(evt) = &event_to_save {
                                    last_seen_page_event = Some(evt.clone());
                                }
                                for alert in new_alerts {
                                    event_to_save.get_or_insert_with(|| alert.message.clone());
                                    if let Some(w) = &window {
                                        let _ = w.emit("watchdog:stall-alert", &alert);
                                    }
                                    notify_windows_balloon("AgyToolkit 防卡死提醒", &alert.message);
                                }
                                if let Some(evt) = event_to_save {
                                    if data.last_watchdog_event.as_deref() != Some(evt.as_str()) {
                                        data.last_watchdog_event = Some(evt);
                                        let _ = storage::save_state(&data);
                                    }
                                }
                            }
                        } else if needs_background_enhancement_sync(&cfg) {
                            let _ = cdp::sync_inject_enhancements(&cfg, version);
                        }

                        let now = chrono::Utc::now();
                        for acc in accounts {
                            if let Some(ref iso) = acc.retry_after {
                                if let Ok(target) = chrono::DateTime::parse_from_rfc3339(iso) {
                                    if target.with_timezone(&chrono::Utc) <= now {
                                        let key = format!("{}:{}", acc.id, iso);
                                        if notified_retry_keys.insert(key) {
                                            let msg = format!(
                                                "账号「{}」已到达预计重试时间，可切回使用",
                                                acc.name
                                            );
                                            if let Some(w) = app_handle.get_webview_window("main") {
                                                let _ = w.emit(
                                                    "account:retry-ready",
                                                    serde_json::json!({
                                                        "accountId": acc.id,
                                                        "accountName": acc.name,
                                                        "message": msg,
                                                    }),
                                                );
                                            }
                                            notify_windows_balloon("AgyToolkit 账号提醒", &msg);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            });

            // 后台保活线程 2：每 1.2 秒纯 CDP 桥接思考过程翻译（绕过任何 CSP/CORS，关闭开关时 0 请求）
            let app_handle2 = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_millis(1200));
                let cfg_opt = app_handle2
                    .state::<ToolkitState>()
                    .data
                    .lock()
                    .ok()
                    .and_then(|d| {
                        d.enhancement
                            .translate_thought_zh
                            .then(|| d.enhancement.clone())
                    });
                if let Some(cfg) = cfg_opt {
                    // 优先使用工具箱配置的代理，其次回退读取当前 Windows 系统代理（代理不可达时内部自动降级直连）
                    let proxy_url = proxy::resolve_launch_proxy_url(&cfg).or_else(|| {
                        let (sys_enabled, sys_raw) = proxy::read_windows_system_proxy();
                        if sys_enabled {
                            sys_raw.as_deref().and_then(proxy::normalize_proxy_url)
                        } else {
                            None
                        }
                    });
                    let _ = cdp::process_pending_thought_translations(proxy_url.as_deref());
                }
            });

            // 后台保活线程 3：持久 CDP Runtime.addBinding 桥接，即时响应文件右键「打开方式 / 文件管理器」动作
            let app_handle3 = app.handle().clone();
            let app_handle4 = app.handle().clone();
            std::thread::spawn(move || {
                cdp::run_file_action_bridge_supervisor(
                    move || {
                        app_handle3
                            .state::<ToolkitState>()
                            .data
                            .lock()
                            .ok()
                            .map(|d| d.enhancement.file_context_menu)
                            .unwrap_or(false)
                    },
                    move || {
                        app_handle4
                            .state::<ToolkitState>()
                            .data
                            .lock()
                            .ok()
                            .map(|d| d.enhancement.custom_open_apps.clone())
                            .unwrap_or_default()
                    },
                );
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            static NOTIFIED_TRAY_HIDE: AtomicBool = AtomicBool::new(false);
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<ToolkitState>();
                let minimize = state
                    .data
                    .lock()
                    .ok()
                    .map(|d| d.enhancement.minimize_to_tray)
                    .unwrap_or(false);
                if minimize {
                    api.prevent_close();
                    let _ = window.hide();
                    if !NOTIFIED_TRAY_HIDE.swap(true, Ordering::SeqCst) {
                        notify_windows_balloon(
                            "AgyToolkit",
                            "窗口已最小化到系统托盘，点击托盘图标可恢复，右键可彻底退出。",
                        );
                    }
                } else {
                    api.prevent_close();
                    let _ = window.hide();
                    exit_toolkit(window.app_handle().clone());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            codex_review::detect_codex_review_available,
            codex_review::get_codex_review_settings,
            codex_review::provider::fetch_codex_models,
            codex_review::write_codex_review_settings,
            codex_review::get_codex_review_history,
            codex_review::run_codex_review_health,
            get_accounts,
            get_current_login_email,
            add_account,
            update_account,
            capture_account_credential,
            switch_account,
            delete_account,
            get_codex_accounts,
            get_codex_live_status,
            set_codex_unify_history_on_switch,
            set_codex_auto_restart_on_switch,
            capture_current_codex_account,
            recapture_codex_oauth_account,
            login_new_codex_oauth_account,
            save_codex_api_account,
            update_codex_account,
            switch_codex_account,
            delete_codex_account,
            unify_codex_history_now,
            import_codex_from_cc_switch,
            restart_codex_desktop,
            fetch_codex_account_quota,
            fetch_all_codex_quotas,
            warmup_codex_account,
            get_usage_dashboard,
            get_model_prices,
            save_model_prices,
            get_enhancement_config,
            save_enhancement_config,
            apply_enhancements_now,
            get_detected_open_apps,
            inspect_proxy_status,
            get_monitored_sessions,
            get_system_status,
            restart_current_agy,
        ])
        .run(tauri::generate_context!())
        .expect("error while running AgyToolkit");
}

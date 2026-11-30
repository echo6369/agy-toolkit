use crate::models::{AccountProfile, SwitchLogEntry};
use crate::storage::{save_state, vaults_dir};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 构造无控制台黑框的外部命令（Windows 下自动附加 CREATE_NO_WINDOW）
pub fn hidden_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[allow(dead_code)]
pub fn hidden_command_path(program: &std::path::Path) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

const CRED_TARGET_NAME: &str = "gemini:antigravity";

#[derive(Debug, Serialize, Deserialize)]
struct CredentialVaultPayload {
    /// Windows Credential Manager 中的原始凭据字节（Base64）
    credential_blob_b64: String,
    credential_user_name: Option<String>,
    /// %APPDATA%\Antigravity\credential-user-scope 内容
    user_scope: Option<String>,
    saved_at: String,
}

pub fn agy_roaming_dir() -> PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(appdata).join("Antigravity")
}

pub fn agy_exe_path() -> Option<PathBuf> {
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let candidates = [
        PathBuf::from(&local).join("Programs").join("antigravity").join("Antigravity.exe"),
        PathBuf::from(r"C:\Program Files\Antigravity\Antigravity.exe"),
    ];
    candidates.into_iter().find(|p| p.exists())
}

pub fn read_agy_version() -> String {
    if let Some(exe) = agy_exe_path() {
        if let Some(dir) = exe.parent() {
            if let Ok(v) = fs::read_to_string(dir.join("version")) {
                return v.trim().to_string();
            }
        }
    }
    "未知".to_string()
}

/// 列出当前用户且路径严格匹配当前官方 Antigravity.exe 的进程 PID
/// （采用原生 Win32 ToolHelp + TokenUser SID 校验，耗时 <2ms，绝不触碰其他 Windows 用户或其他目录客户端）
pub fn list_my_agy_pids() -> Vec<u32> {
    let Some(exe) = agy_exe_path() else {
        return Vec::new();
    };
    let target_lower = exe.to_string_lossy().to_lowercase();

    #[cfg(windows)]
    {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::Security::{
            EqualSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER,
        };
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };
        use windows::Win32::System::Threading::{
            GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
            PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        };

        fn read_token_user_buf(proc_handle: HANDLE) -> Option<Vec<u8>> {
            unsafe {
                let mut token = HANDLE::default();
                if OpenProcessToken(proc_handle, TOKEN_QUERY, &mut token).is_err() {
                    return None;
                }
                let mut len: u32 = 0;
                let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
                if len == 0 {
                    let _ = CloseHandle(token);
                    return None;
                }
                let mut buf = vec![0u8; len as usize];
                let ok = GetTokenInformation(
                    token,
                    TokenUser,
                    Some(buf.as_mut_ptr() as *mut _),
                    len,
                    &mut len,
                )
                .is_ok();
                let _ = CloseHandle(token);
                if ok {
                    Some(buf)
                } else {
                    None
                }
            }
        }

        let Some(my_user_buf) = (unsafe { read_token_user_buf(GetCurrentProcess()) }) else {
            return Vec::new();
        };
        let my_sid = unsafe { (*(my_user_buf.as_ptr() as *const TOKEN_USER)).User.Sid };

        let mut pids = Vec::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return Vec::new();
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut path_buf = vec![0u16; 1024];

            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    let name_len = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let exe_name = String::from_utf16_lossy(&entry.szExeFile[..name_len]);
                    if exe_name.eq_ignore_ascii_case("Antigravity.exe") {
                        if let Ok(hproc) = OpenProcess(
                            PROCESS_QUERY_LIMITED_INFORMATION,
                            false,
                            entry.th32ProcessID,
                        ) {
                            let mut size = path_buf.len() as u32;
                            if QueryFullProcessImageNameW(
                                hproc,
                                PROCESS_NAME_WIN32,
                                PWSTR(path_buf.as_mut_ptr()),
                                &mut size,
                            )
                            .is_ok()
                            {
                                let proc_path =
                                    String::from_utf16_lossy(&path_buf[..size as usize])
                                        .to_lowercase();
                                if proc_path == target_lower {
                                    if let Some(p_user_buf) = read_token_user_buf(hproc) {
                                        let p_sid =
                                            (*(p_user_buf.as_ptr() as *const TOKEN_USER)).User.Sid;
                                        if EqualSid(my_sid, p_sid).is_ok() {
                                            pids.push(entry.th32ProcessID);
                                        }
                                    }
                                }
                            }
                            let _ = CloseHandle(hproc);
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
        let _ = target_lower;
        Vec::new()
    }
}

/// 优雅关闭当前用户的 Antigravity 实例及其归属子进程树（严禁波及其他用户或其他 IDE）
pub fn stop_my_agy_instance() -> Result<(), String> {
    let Some(exe) = agy_exe_path() else {
        return Ok(());
    };
    let pids = list_my_agy_pids();
    if pids.is_empty() {
        return Ok(());
    }

    let target_exe = exe.to_string_lossy().replace('\'', "''");

    // 1. 先向当前用户匹配路径的主窗口发送优雅关闭信号（严禁使用 taskkill /IM 全局查杀）
    let graceful_ps = format!(
        r#"$target = '{target_exe}'.ToLowerInvariant();
$me = $env:USERNAME;
$myPids = @();
Get-CimInstance Win32_Process -Filter "Name='Antigravity.exe'" -ErrorAction SilentlyContinue | ForEach-Object {{
    if ($_.ExecutablePath -and $_.ExecutablePath.ToLowerInvariant() -eq $target) {{
        $owner = try {{ (Invoke-CimMethod -InputObject $_ -MethodName GetOwner -ErrorAction Stop).User }} catch {{ $null }};
        if ($owner -and $owner.Equals($me, [System.StringComparison]::OrdinalIgnoreCase)) {{
            $myPids += [int]$_.ProcessId
        }}
    }}
}};
foreach ($pidVal in $myPids) {{
    $p = Get-Process -Id $pidVal -ErrorAction SilentlyContinue;
    if ($p -and $p.MainWindowHandle -ne 0) {{
        try {{ $null = $p.CloseMainWindow() }} catch {{}}
    }}
}}"#
    );
    let _ = hidden_command("powershell.exe")
        .args(["-NoProfile", "-Command", &graceful_ps])
        .output();

    // 最多等待 2.4 秒观察其是否优雅退出
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(300));
        if list_my_agy_pids().is_empty() {
            return Ok(());
        }
    }

    // 2. 若仍有残留，仅沿精确匹配的主进程 PID 树自底向上清理（涵盖其专属 language_server 子进程）
    let tree_kill_ps = format!(
        r#"$target = '{target_exe}'.ToLowerInvariant();
$me = $env:USERNAME;
$allProcs = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue;
$roots = New-Object 'System.Collections.Generic.HashSet[int]';
foreach ($p in $allProcs) {{
    if ($p.Name -eq 'Antigravity.exe' -and $p.ExecutablePath -and $p.ExecutablePath.ToLowerInvariant() -eq $target) {{
        $owner = try {{ (Invoke-CimMethod -InputObject $p -MethodName GetOwner -ErrorAction Stop).User }} catch {{ $null }};
        if ($owner -and $owner.Equals($me, [System.StringComparison]::OrdinalIgnoreCase)) {{
            $null = $roots.Add([int]$p.ProcessId)
        }}
    }}
}}
if ($roots.Count -gt 0) {{
    $childrenByParent = @{{}};
    foreach ($p in $allProcs) {{
        $ppid = [int]$p.ParentProcessId;
        if (-not $childrenByParent.ContainsKey($ppid)) {{ $childrenByParent[$ppid] = New-Object System.Collections.ArrayList }}
        $null = $childrenByParent[$ppid].Add([int]$p.ProcessId)
    }}
    $toKill = New-Object 'System.Collections.Generic.HashSet[int]';
    $queue = New-Object 'System.Collections.Generic.Queue[int]';
    foreach ($r in $roots) {{
        if ($toKill.Add($r)) {{ $queue.Enqueue($r) }}
    }}
    while ($queue.Count -gt 0) {{
        $cur = $queue.Dequeue();
        if ($childrenByParent.ContainsKey($cur)) {{
            foreach ($child in $childrenByParent[$cur]) {{
                if ($toKill.Add($child)) {{ $queue.Enqueue($child) }}
            }}
        }}
    }}
    foreach ($killPid in $toKill) {{
        Stop-Process -Id $killPid -Force -ErrorAction SilentlyContinue
    }}
}}"#
    );
    let _ = hidden_command("powershell.exe")
        .args(["-NoProfile", "-Command", &tree_kill_ps])
        .output();
    std::thread::sleep(Duration::from_millis(700));
    Ok(())
}

/// 启动本地官方原版 Antigravity.exe（带 --remote-debugging-port=0，并按配置注入免 TUN 本地代理）
pub fn launch_official_agy(cfg: &crate::models::EnhancementConfig) -> Result<Option<String>, String> {
    let exe = agy_exe_path().ok_or_else(|| "未找到本地官方 Antigravity.exe 安装路径".to_string())?;
    let mut cmd = Command::new(&exe);
    cmd.arg("--remote-debugging-port=0");
    let applied_proxy = crate::proxy::apply_proxy_to_command(&mut cmd, cfg);
    cmd.spawn()
        .map_err(|e| format!("启动官方 Antigravity 失败: {e}"))?;
    Ok(applied_proxy)
}

#[cfg(windows)]
pub(crate) mod win_cred {
    use super::*;
    use std::ptr;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::LocalFree;
    use windows::Win32::Security::Credentials::{
        CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn read_system_credential() -> Result<(Vec<u8>, Option<String>), String> {
        let target_w = to_wide(CRED_TARGET_NAME);
        let mut pcred: *mut CREDENTIALW = ptr::null_mut();
        unsafe {
            CredReadW(PCWSTR(target_w.as_ptr()), CRED_TYPE_GENERIC, 0, &mut pcred)
                .map_err(|e| format!("读取 Windows 凭据 ({CRED_TARGET_NAME}) 失败（请确认 Antigravity 已登录）: {e}"))?;
            let cred = &*pcred;
            let blob = if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
                    .to_vec()
            };
            let user_name = if cred.UserName.is_null() {
                None
            } else {
                cred.UserName.to_string().ok()
            };
            CredFree(pcred as *const _);
            Ok((blob, user_name))
        }
    }

    pub fn write_system_credential(blob: &[u8], user_name: Option<&str>) -> Result<(), String> {
        let mut target_w = to_wide(CRED_TARGET_NAME);
        let mut user_w = user_name.map(to_wide);
        let mut blob_buf = blob.to_vec();

        let cred = CREDENTIALW {
            Flags: CRED_FLAGS(0),
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target_w.as_mut_ptr()),
            Comment: PWSTR::null(),
            LastWritten: Default::default(),
            CredentialBlobSize: blob_buf.len() as u32,
            CredentialBlob: blob_buf.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: ptr::null_mut(),
            TargetAlias: PWSTR::null(),
            UserName: user_w
                .as_mut()
                .map(|v| PWSTR(v.as_mut_ptr()))
                .unwrap_or(PWSTR::null()),
        };

        unsafe {
            CredWriteW(&cred, 0).map_err(|e| format!("写入 Windows 凭据失败: {e}"))?;
        }
        Ok(())
    }

    pub fn dpapi_encrypt(plain: &[u8]) -> Result<Vec<u8>, String> {
        let mut input_buf = plain.to_vec();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: input_buf.len() as u32,
            pbData: input_buf.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(
                &in_blob,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
            .map_err(|e| format!("DPAPI 加密凭据失败: {e}"))?;
            let result =
                std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec();
            let _ = LocalFree(windows::Win32::Foundation::HLOCAL(out_blob.pbData as _));
            Ok(result)
        }
    }

    pub fn dpapi_decrypt(cipher: &[u8]) -> Result<Vec<u8>, String> {
        let mut input_buf = cipher.to_vec();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: input_buf.len() as u32,
            pbData: input_buf.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptUnprotectData(
                &in_blob,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
            .map_err(|e| format!("DPAPI 解密凭据失败: {e}"))?;
            let result =
                std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec();
            let _ = LocalFree(windows::Win32::Foundation::HLOCAL(out_blob.pbData as _));
            Ok(result)
        }
    }
}

fn vault_file_path(account_id: &str) -> PathBuf {
    vaults_dir().join(format!("{account_id}.vault"))
}

/// 从凭据原始 JSON 字节中纯本地提取 id_token_email（绝不联网）
fn extract_email_from_blob(blob: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(blob).ok()?;
    for key in ["id_token_email", "email"] {
        if let Some(s) = v.get(key).and_then(|x| x.as_str()) {
            let trimmed = s.trim();
            if trimmed.contains('@') && trimmed.len() <= 160 {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// 纯本地读取当前系统 Antigravity 已登录的账号邮箱
pub fn read_current_login_email() -> Option<String> {
    #[cfg(windows)]
    {
        if let Ok((blob, _)) = win_cred::read_system_credential() {
            if let Some(email) = extract_email_from_blob(&blob) {
                return Some(email);
            }
        }
    }
    // 兜底：读取 %APPDATA%\Antigravity\app_storage.json 中的 lastLoginUsername
    let app_storage = agy_roaming_dir().join("app_storage.json");
    if let Ok(raw) = fs::read_to_string(app_storage) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(s) = v
                .get("agy.onboarding.lastLoginUsername")
                .and_then(|x| x.as_str())
            {
                let trimmed = s.trim();
                if trimmed.contains('@') {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

/// 从已加密保存的 .vault 文件中纯本地读取邮箱（用于给旧档位自动回填邮箱）
pub fn read_vault_email(account_id: &str) -> Option<String> {
    #[cfg(windows)]
    {
        let path = vault_file_path(account_id);
        let cipher = fs::read(path).ok()?;
        let plain = win_cred::dpapi_decrypt(&cipher).ok()?;
        let payload: CredentialVaultPayload = serde_json::from_slice(&plain).ok()?;
        let blob = B64.decode(&payload.credential_blob_b64).ok()?;
        extract_email_from_blob(&blob)
    }
    #[cfg(not(windows))]
    {
        let _ = account_id;
        None
    }
}

/// 将当前系统凭据快照加密保存到指定账号的 .vault 文件，并返回解析出的账号邮箱
pub fn snapshot_current_credential(account_id: &str) -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        let (blob, user_name) = win_cred::read_system_credential()?;
        let detected_email = extract_email_from_blob(&blob);
        let scope_path = agy_roaming_dir().join("credential-user-scope");
        let user_scope = fs::read_to_string(&scope_path).ok();

        let payload = CredentialVaultPayload {
            credential_blob_b64: B64.encode(&blob),
            credential_user_name: user_name,
            user_scope,
            saved_at: Utc::now().to_rfc3339(),
        };
        let plain =
            serde_json::to_vec(&payload).map_err(|e| format!("序列化凭据快照失败: {e}"))?;
        let encrypted = win_cred::dpapi_encrypt(&plain)?;
        fs::write(vault_file_path(account_id), encrypted)
            .map_err(|e| format!("写入加密快照文件失败: {e}"))?;
        Ok(detected_email)
    }
    #[cfg(not(windows))]
    {
        let _ = account_id;
        Err("当前 V1 仅实现 Windows DPAPI 凭据快照".to_string())
    }
}

/// 从指定账号的 .vault 文件解密并写回系统凭据管理器
pub fn restore_credential_snapshot(account_id: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let path = vault_file_path(account_id);
        let cipher = fs::read(&path)
            .map_err(|_| "该账号尚未保存凭据快照，请先登录该账号后点击「捕获当前凭据」".to_string())?;
        let plain = win_cred::dpapi_decrypt(&cipher)?;
        let payload: CredentialVaultPayload =
            serde_json::from_slice(&plain).map_err(|e| format!("解析凭据快照失败: {e}"))?;
        let blob = B64
            .decode(&payload.credential_blob_b64)
            .map_err(|e| format!("解码凭据数据失败: {e}"))?;

        win_cred::write_system_credential(&blob, payload.credential_user_name.as_deref())?;

        if let Some(scope) = payload.user_scope {
            let scope_path = agy_roaming_dir().join("credential-user-scope");
            let _ = fs::create_dir_all(agy_roaming_dir());
            fs::write(&scope_path, scope)
                .map_err(|e| format!("写入 credential-user-scope 失败: {e}"))?;
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = account_id;
        Err("当前 V1 仅实现 Windows DPAPI 凭据快照".to_string())
    }
}

/// 完整安全切号流程：
/// 1. 优雅关闭当前官方 Antigravity
/// 2. 回写当前激活账号的最新 token（防止旧快照过期导致 invalid_grant）
/// 3. 恢复目标账号的加密凭据快照
/// 4. 启动官方原版 Antigravity.exe
pub fn switch_to_account(
    state: &mut crate::models::AppStateData,
    target_id: &str,
) -> Result<AccountProfile, String> {
    let target_idx = state
        .accounts
        .iter()
        .position(|a| a.id == target_id)
        .ok_or_else(|| "未找到目标账号".to_string())?;

    if !vault_file_path(target_id).exists() {
        return Err("目标账号尚未捕获凭据快照，请先登录该账号并点击「捕获当前登录」".to_string());
    }

    // 1. 优雅停止当前实例
    stop_my_agy_instance()?;

    // 2. 切走前自动回写当前激活账号的最新凭据
    if let Some(prev_id) = state.active_account_id.clone() {
        if prev_id != target_id {
            if let Ok(Some(em)) = snapshot_current_credential(&prev_id) {
                if let Some(prev) = state.accounts.iter_mut().find(|a| a.id == prev_id) {
                    prev.email = Some(em);
                }
            }
        }
    }

    // 3. 写回目标账号凭据
    restore_credential_snapshot(target_id)?;

    // 4. 更新本地激活状态与切号时间线
    let now = Utc::now().to_rfc3339();
    state.active_account_id = Some(target_id.to_string());
    for a in &mut state.accounts {
        a.is_active = a.id == target_id;
        a.has_vault = vault_file_path(&a.id).exists();
        if a.is_active {
            a.last_used_at = Some(now.clone());
        }
    }
    let target_name = state.accounts[target_idx].name.clone();
    state.switch_logs.push(SwitchLogEntry {
        timestamp: now,
        account_id: target_id.to_string(),
        account_name: target_name,
    });
    // 最多保留最近 500 条切号日志
    if state.switch_logs.len() > 500 {
        let drain_count = state.switch_logs.len() - 500;
        state.switch_logs.drain(0..drain_count);
    }
    save_state(state)?;

    // 5. 启动官方原版客户端（若已启用免 TUN 本地代理则自动注入进程树）
    launch_official_agy(&state.enhancement)?;

    Ok(state.accounts[target_idx].clone())
}

pub fn refresh_vault_flags(state: &mut crate::models::AppStateData) -> bool {
    let active = state.active_account_id.clone();
    let mut changed = false;
    for a in &mut state.accounts {
        a.has_vault = vault_file_path(&a.id).exists();
        a.is_active = active.as_deref() == Some(a.id.as_str());
        // 自动为已有加密快照但尚未记录邮箱的旧档位回填本地邮箱
        if a.has_vault && a.email.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true) {
            if let Some(em) = read_vault_email(&a.id) {
                a.email = Some(em);
                changed = true;
            }
        }
    }
    changed
}

pub fn delete_vault_file(account_id: &str) {
    let _ = fs::remove_file(vault_file_path(account_id));
}

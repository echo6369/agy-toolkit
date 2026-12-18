use crate::models::{AccountProfile, AppStateData, SwitchLogEntry};
use crate::storage::{save_state, vaults_dir};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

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

const CRED_TARGET_UNIFIED: &str = "gemini:antigravity-unified";
const CRED_TARGET_LEGACY: &str = "gemini:antigravity";
const CRED_TARGET_CANDIDATES: [&str; 2] = [CRED_TARGET_UNIFIED, CRED_TARGET_LEGACY];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SystemCredential {
    pub target_name: String,
    pub blob: Vec<u8>,
    pub user_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CredentialVaultPayload {
    /// Windows Credential Manager 的目标名称（新版为 gemini:antigravity-unified，旧快照缺省为 gemini:antigravity）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    credential_target_name: Option<String>,
    /// Windows Credential Manager 中的原始凭据字节（Base64）
    credential_blob_b64: String,
    credential_user_name: Option<String>,
    /// %APPDATA%\Antigravity\credential-user-scope 内容
    user_scope: Option<String>,
    saved_at: String,
}

fn resolve_credential_target_name(target_name: Option<&str>) -> Result<&'static str, String> {
    match target_name.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(CRED_TARGET_LEGACY),
        Some(name) => CRED_TARGET_CANDIDATES
            .iter()
            .copied()
            .find(|&candidate| candidate == name)
            .ok_or_else(|| format!("不支持的凭据目标名称: {name}")),
    }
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
    checked_my_agy_pids().unwrap_or_default()
}

fn checked_my_agy_pids() -> Result<Vec<u32>, String> {
    let Some(exe) = agy_exe_path() else {
        return Ok(Vec::new());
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

        fn read_token_user_buf(proc_handle: HANDLE) -> Option<Vec<usize>> {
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
                let mut buf = vec![0usize; (len as usize).div_ceil(std::mem::size_of::<usize>())];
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
            return Err("无法读取当前 Windows 用户 SID".to_string());
        };
        let my_sid = unsafe { (*(my_user_buf.as_ptr() as *const TOKEN_USER)).User.Sid };

        let mut pids = Vec::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return Err("无法枚举 Antigravity 进程".to_string());
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut path_buf = vec![0u16; 1024];

            if let Err(e) = Process32FirstW(snap, &mut entry) {
                let _ = CloseHandle(snap);
                return Err(format!("无法读取进程列表: {e}"));
            }
            {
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
                    if let Err(e) = Process32NextW(snap, &mut entry) {
                        if e.code() != windows::Win32::Foundation::ERROR_NO_MORE_FILES.to_hresult() {
                            let _ = CloseHandle(snap);
                            return Err(format!("无法继续枚举进程: {e}"));
                        }
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
        Ok(pids)
    }
    #[cfg(not(windows))]
    {
        let _ = target_lower;
        Ok(Vec::new())
    }
}

fn run_stop_powershell(script: &str, phase: &str, timeout: Duration) -> Result<(), String> {
    use std::process::Stdio;
    let mut child = hidden_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{phase}启动 PowerShell 失败: {e}"))?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("{phase} PowerShell 退出状态: {status}")),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            result => {
                if child.kill().is_ok() {
                    let _ = child.wait();
                }
                return Err(match result {
                    Err(e) => format!("{phase}读取 PowerShell 状态失败: {e}"),
                    _ => format!("{phase} PowerShell 超时"),
                });
            }
        }
    }
}

/// 优雅关闭当前用户的 Antigravity 实例及其归属子进程树（严禁波及其他用户或其他 IDE）
pub fn stop_my_agy_instance() -> Result<(), String> {
    let Some(exe) = agy_exe_path() else {
        return Ok(());
    };
    if checked_my_agy_pids()?.is_empty() {
        return Ok(());
    }

    let target_exe = exe.to_string_lossy().replace('\'', "''");

    // 1. 先向当前用户匹配路径的主窗口发送优雅关闭信号（严禁使用 taskkill /IM 全局查杀）
    let graceful_ps = format!(
        r#"$target = '{target_exe}'.ToLowerInvariant();
$ErrorActionPreference = "Stop";
$me = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value;
$myPids = @();
Get-CimInstance Win32_Process -Filter "Name='Antigravity.exe'" | ForEach-Object {{
    if ($_.ExecutablePath -and $_.ExecutablePath.ToLowerInvariant() -eq $target) {{
        $owner = try {{ (Invoke-CimMethod -InputObject $_ -MethodName GetOwnerSid -ErrorAction Stop).Sid }} catch {{ $null }};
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
    let command_timeout = Duration::from_secs(5);
    let graceful_error = run_stop_powershell(&graceful_ps, "优雅关闭", command_timeout).err();

    // 最多等待 2.4 秒观察其是否优雅退出
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(300));
        if checked_my_agy_pids()?.is_empty() {
            return Ok(());
        }
    }

    // 2. 若仍有残留，仅沿精确匹配的主进程 PID 树自底向上清理（涵盖其专属 language_server 子进程）
    let tree_kill_ps = format!(
        r#"$target = '{target_exe}'.ToLowerInvariant();
$ErrorActionPreference = "Stop";
$me = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value;
$allProcs = Get-CimInstance Win32_Process;
$roots = New-Object 'System.Collections.Generic.HashSet[int]';
foreach ($p in $allProcs) {{
    if ($p.Name -eq 'Antigravity.exe' -and $p.ExecutablePath -and $p.ExecutablePath.ToLowerInvariant() -eq $target) {{
        $owner = try {{ (Invoke-CimMethod -InputObject $p -MethodName GetOwnerSid -ErrorAction Stop).Sid }} catch {{ $null }};
        if ($owner -and $owner.Equals($me, [System.StringComparison]::OrdinalIgnoreCase)) {{
            $null = $roots.Add([int]$p.ProcessId)
        }}
    }}
}}
if ($roots.Count -gt 0) {{
    $childrenByParent = @{{}};
    $processById = @{{}};
    foreach ($p in $allProcs) {{
        $processById[[int]$p.ProcessId] = $p;
        $ppid = [int]$p.ParentProcessId;
        if (-not $childrenByParent.ContainsKey($ppid)) {{ $childrenByParent[$ppid] = New-Object System.Collections.ArrayList }}
        $null = $childrenByParent[$ppid].Add([int]$p.ProcessId)
    }}
    $toKill = New-Object 'System.Collections.Generic.HashSet[int]';
    $queue = New-Object 'System.Collections.Generic.Queue[int]';
    foreach ($r in $roots) {{
        if ($toKill.Add($r)) {{ $queue.Enqueue($r) }}
    }}
    $order = New-Object 'System.Collections.Generic.List[int]';
    while ($queue.Count -gt 0) {{
        $cur = $queue.Dequeue();
        $order.Add($cur);
        if ($childrenByParent.ContainsKey($cur)) {{
            foreach ($child in $childrenByParent[$cur]) {{
                if ($toKill.Add($child)) {{ $queue.Enqueue($child) }}
            }}
        }}
    }}
    $order.Reverse();
    foreach ($killPid in $order) {{
        $original = $processById[$killPid];
        $running = Get-CimInstance Win32_Process -Filter "ProcessId=$killPid";
        if ($running -and $running.CreationDate -eq $original.CreationDate) {{
            $owner = try {{ (Invoke-CimMethod -InputObject $running -MethodName GetOwnerSid).Sid }} catch {{ $null }};
            if ($owner -eq $me) {{
                Stop-Process -Id $killPid -Force -ErrorAction Continue
            }}
        }}
    }}
    if ($Error.Count -gt 0) {{ exit 1 }}
}}"#
    );
    let force_error = run_stop_powershell(&tree_kill_ps, "强制关闭", command_timeout).err();
    confirm_agy_exit(Duration::from_secs(3), checked_my_agy_pids, [graceful_error, force_error])
}

fn confirm_agy_exit(
    timeout: Duration,
    mut list: impl FnMut() -> Result<Vec<u32>, String>,
    command_errors: [Option<String>; 2],
) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = list()?;
        if remaining.is_empty() {
            return Ok(());
        }
        let wait = deadline.saturating_duration_since(Instant::now());
        if wait.is_zero() {
            let mut details = vec![format!("Antigravity 仍在运行，残留 PID: {remaining:?}")];
            details.extend(command_errors.into_iter().flatten());
            return Err(details.join("，"));
        }
        std::thread::sleep(wait.min(Duration::from_millis(200)));
    }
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

    pub fn read_system_credential() -> Result<SystemCredential, String> {
        read_optional_system_credential()?
            .ok_or_else(|| "找不到 Antigravity 的 Windows 凭据，请确认已登录".to_string())
    }

    fn read_system_credential_target(target_name: &str) -> Result<Option<SystemCredential>, String> {
        let target_w = to_wide(target_name);
        let mut pcred: *mut CREDENTIALW = ptr::null_mut();
        unsafe {
            if let Err(e) = CredReadW(PCWSTR(target_w.as_ptr()), CRED_TYPE_GENERIC, 0, &mut pcred) {
                if e.code() == windows::Win32::Foundation::ERROR_NOT_FOUND.to_hresult() {
                    return Ok(None);
                }
                return Err(format!("读取 Windows 凭据失败: {e}"));
            }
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
            Ok(Some(SystemCredential {
                target_name: target_name.to_string(),
                blob,
                user_name,
            }))
        }
    }

    pub fn read_optional_system_credential() -> Result<Option<SystemCredential>, String> {
        for target_name in CRED_TARGET_CANDIDATES {
            if let Some(cred) = read_system_credential_target(target_name)? {
                return Ok(Some(cred));
            }
        }
        Ok(None)
    }

    pub fn read_all_system_credentials() -> Result<Vec<SystemCredential>, String> {
        let mut creds = Vec::new();
        for target_name in CRED_TARGET_CANDIDATES {
            if let Some(cred) = read_system_credential_target(target_name)? {
                creds.push(cred);
            }
        }
        Ok(creds)
    }

    pub fn clear_system_credential_target(target_name: &str) -> Result<(), String> {
        let target_name = resolve_credential_target_name(Some(target_name))?;
        let target = to_wide(target_name);
        match unsafe {
            windows::Win32::Security::Credentials::CredDeleteW(
                PCWSTR(target.as_ptr()),
                CRED_TYPE_GENERIC,
                0,
            )
        } {
            Ok(()) => Ok(()),
            Err(e) if e.code() == windows::Win32::Foundation::ERROR_NOT_FOUND.to_hresult() => Ok(()),
            Err(e) => Err(format!("删除 Windows 凭据失败: {e}")),
        }
    }

    pub fn write_system_credential(cred_data: &SystemCredential) -> Result<(), String> {
        let target_name = resolve_credential_target_name(Some(&cred_data.target_name))?;
        let mut target_w = to_wide(target_name);
        let mut user_w = cred_data.user_name.as_deref().map(to_wide);
        let mut blob_buf = cred_data.blob.clone();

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

    /// 按传入集合同步候选目标名：写入目标凭据并清理其他候选目标名，避免新旧凭据并存引发客户端读取错乱
    pub fn apply_system_credentials(creds: &[SystemCredential]) -> Result<(), String> {
        for cred in creds {
            write_system_credential(cred)?;
        }
        for candidate in CRED_TARGET_CANDIDATES {
            if !creds.iter().any(|cred| cred.target_name == candidate) {
                clear_system_credential_target(candidate)?;
            }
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

#[cfg(windows)]
fn read_vault_payload(account_id: &str) -> Result<CredentialVaultPayload, String> {
    let cipher = fs::read(vault_file_path(account_id))
        .map_err(|_| "该账号尚未保存凭据快照，请先登录该账号后点击「捕获当前凭据」".to_string())?;
    let plain = win_cred::dpapi_decrypt(&cipher)?;
    serde_json::from_slice(&plain).map_err(|e| format!("解析凭据快照失败: {e}"))
}

#[cfg(windows)]
fn current_credential_payload() -> Result<CredentialVaultPayload, String> {
    let cred = win_cred::read_system_credential()?;
    Ok(CredentialVaultPayload {
        credential_target_name: Some(cred.target_name),
        credential_blob_b64: B64.encode(&cred.blob),
        credential_user_name: cred.user_name,
        user_scope: read_user_scope(&agy_roaming_dir().join("credential-user-scope"))?,
        saved_at: Utc::now().to_rfc3339(),
    })
}

#[cfg(windows)]
fn write_vault_payload(account_id: &str, payload: &CredentialVaultPayload) -> Result<(), String> {
    let plain = serde_json::to_vec(payload).map_err(|e| format!("序列化凭据快照失败: {e}"))?;
    let encrypted = win_cred::dpapi_encrypt(&plain)?;
    fs::write(vault_file_path(account_id), encrypted)
        .map_err(|e| format!("写入加密快照文件失败: {e}"))
}

fn vault_payload_email(payload: &CredentialVaultPayload) -> Option<String> {
    let blob = B64.decode(&payload.credential_blob_b64).ok()?;
    extract_email_from_blob(&blob)
}

fn refresh_matching_credential(
    previous: &CredentialVaultPayload,
    current: &CredentialVaultPayload,
    save: impl FnOnce(&CredentialVaultPayload) -> Result<(), String>,
) -> Result<Option<String>, String> {
    // 以两份凭据自身的邮箱为准，避免使用可能滞后的界面邮箱或上次登录缓存。
    let (Some(previous_email), Some(current_email)) =
        (vault_payload_email(previous), vault_payload_email(current))
    else {
        return Ok(None);
    };
    if !previous_email.eq_ignore_ascii_case(&current_email) {
        return Ok(None);
    }
    save(current)?;
    Ok(Some(current_email))
}

#[cfg(windows)]
fn refresh_active_vault(account_id: &str) -> Result<Option<String>, String> {
    let previous = read_vault_payload(account_id)?;
    let current = current_credential_payload()?;
    refresh_matching_credential(&previous, &current, |payload| {
        write_vault_payload(account_id, payload)
    })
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
        if let Ok(cred) = win_cred::read_system_credential() {
            if let Some(email) = extract_email_from_blob(&cred.blob) {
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
        vault_payload_email(&read_vault_payload(account_id).ok()?)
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
        let payload = current_credential_payload()?;
        let detected_email = vault_payload_email(&payload);
        write_vault_payload(account_id, &payload)?;
        Ok(detected_email)
    }
    #[cfg(not(windows))]
    {
        let _ = account_id;
        Err("当前 V1 仅实现 Windows DPAPI 凭据快照".to_string())
    }
}

fn read_user_scope(path: &std::path::Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(scope) => Ok(Some(scope)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("读取 credential-user-scope 失败: {e}")),
    }
}

fn set_user_scope(path: &std::path::Path, scope: Option<&str>) -> Result<(), String> {
    if let Some(scope) = scope {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("创建账号配置目录失败: {e}"))?;
        }
        return crate::storage::atomic_write(path, scope.as_bytes());
    }
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("删除 credential-user-scope 失败: {e}")),
    }
}

fn commit_account_switch(
    target: &SystemCredential,
    target_scope: Option<&str>,
    previous: &[SystemCredential],
    previous_scope: Option<&str>,
    apply_credentials: impl Fn(&[SystemCredential]) -> Result<(), String>,
    write_scope: impl Fn(Option<&str>) -> Result<(), String>,
    save: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let result = apply_credentials(std::slice::from_ref(target))
        .and_then(|()| write_scope(target_scope))
        .and_then(|()| save());
    if let Err(err) = result {
        let rollback_errors: Vec<_> = [apply_credentials(previous), write_scope(previous_scope)]
            .into_iter()
            .filter_map(Result::err)
            .collect();
        return if rollback_errors.is_empty() {
            Err(format!("{err}，已恢复切换前的凭据和账号 scope"))
        } else {
            Err(format!("{err}，回滚失败: {}", rollback_errors.join("，")))
        };
    }
    Ok(())
}

fn validate_switch_target(state: &AppStateData, target_id: &str) -> Result<(), String> {
    if !state.accounts.iter().any(|a| a.id == target_id) {
        return Err("未找到目标账号".to_string());
    }
    if !vault_file_path(target_id).exists() {
        return Err("目标账号尚未捕获凭据快照，请先登录该账号并点击「捕获当前登录」".to_string());
    }
    Ok(())
}

#[cfg(windows)]
pub fn switch_to_account(
    state: &Mutex<AppStateData>,
    target_id: &str,
) -> Result<AccountProfile, String> {
    {
        let latest = state.lock().map_err(|_| "状态锁异常".to_string())?;
        validate_switch_target(&latest, target_id)?;
    }
    let payload = read_vault_payload(target_id)?;
    let target_name = resolve_credential_target_name(payload.credential_target_name.as_deref())?;
    let blob = B64.decode(&payload.credential_blob_b64)
        .map_err(|e| format!("解码凭据数据失败: {e}"))?;
    if blob.is_empty() || blob.len() > windows::Win32::Security::Credentials::CRED_MAX_CREDENTIAL_BLOB_SIZE as usize
        || payload.credential_user_name.as_ref().is_some_and(|name| name.contains('\0'))
    {
        return Err("目标凭据快照内容无效".to_string());
    }
    let target = SystemCredential {
        target_name: target_name.to_string(),
        blob,
        user_name: payload.credential_user_name,
    };

    // 客户端退出可能耗时，期间允许保存设置或编辑账号资料。
    let was_running = !checked_my_agy_pids()?.is_empty();
    stop_my_agy_instance()?;
    let mut latest = state.lock().map_err(|_| "状态锁异常".to_string())?;
    let cfg = latest.enhancement.clone();
    let result = (|| {
        validate_switch_target(&latest, target_id)?;
        let previous = win_cred::read_all_system_credentials()?;
        let scope_path = agy_roaming_dir().join("credential-user-scope");
        let previous_scope = read_user_scope(&scope_path)?;
        let mut updated = latest.clone();
        if let Some(account) = updated.accounts.iter_mut().find(|a| {
            a.id != target_id && latest.active_account_id.as_deref() == Some(a.id.as_str())
        }) {
            if let Ok(Some(email)) = refresh_active_vault(&account.id) {
                account.email = Some(email);
            }
        }
        let profile =
            merge_account_switch(&mut updated, target_id, |id| vault_file_path(id).exists())?;
        commit_account_switch(
            &target,
            payload.user_scope.as_deref(),
            &previous,
            previous_scope.as_deref(),
            win_cred::apply_system_credentials,
            |scope| set_user_scope(&scope_path, scope),
            || save_state(&updated),
        )?;
        *latest = updated;
        Ok(profile)
    })();
    drop(latest);
    match result {
        Ok(profile) => {
            launch_official_agy(&cfg)?;
            Ok(profile)
        }
        Err(err) if was_running => match launch_official_agy(&cfg) {
            Ok(_) => Err(format!("{err}，已尝试重新启动切换前的客户端")),
            Err(e) => Err(format!("{err}，重新启动客户端失败: {e}")),
        },
        Err(err) => Err(err),
    }
}

#[cfg(not(windows))]
pub fn switch_to_account(_: &Mutex<AppStateData>, _: &str) -> Result<AccountProfile, String> {
    Err("当前仅支持 Windows 切换账号".to_string())
}

fn merge_account_switch(
    state: &mut AppStateData,
    target_id: &str,
    has_vault: impl Fn(&str) -> bool,
) -> Result<AccountProfile, String> {
    let target_idx = state
        .accounts
        .iter()
        .position(|a| a.id == target_id)
        .ok_or_else(|| "未找到目标账号".to_string())?;
    let now = Utc::now().to_rfc3339();
    state.active_account_id = Some(target_id.to_string());
    for a in &mut state.accounts {
        a.is_active = a.id == target_id;
        a.has_vault = has_vault(&a.id);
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn payload(email: Option<&str>, token: &str) -> CredentialVaultPayload {
        CredentialVaultPayload {
            credential_target_name: Some(CRED_TARGET_UNIFIED.into()),
            credential_blob_b64: B64
                .encode(json!({"id_token_email": email, "token": token}).to_string()),
            credential_user_name: None,
            user_scope: Some("same-scope".into()),
            saved_at: String::new(),
        }
    }

    #[test]
    fn credential_target_name_resolves_unified_legacy_and_rejects_unknown() {
        assert_eq!(CRED_TARGET_CANDIDATES, [CRED_TARGET_UNIFIED, CRED_TARGET_LEGACY]);
        assert_eq!(resolve_credential_target_name(None).unwrap(), CRED_TARGET_LEGACY);
        assert_eq!(resolve_credential_target_name(Some("  ")).unwrap(), CRED_TARGET_LEGACY);
        assert_eq!(
            resolve_credential_target_name(Some(CRED_TARGET_UNIFIED)).unwrap(),
            CRED_TARGET_UNIFIED
        );
        assert_eq!(
            resolve_credential_target_name(Some(CRED_TARGET_LEGACY)).unwrap(),
            CRED_TARGET_LEGACY
        );
        assert!(resolve_credential_target_name(Some("gemini:other")).is_err());
    }

    #[test]
    fn legacy_vault_json_deserializes_without_target_name_and_parses_unified_email() {
        let legacy_json = json!({
            "credential_blob_b64": B64.encode(r#"{"id_token_email":"old@example.com"}"#),
            "credential_user_name": null,
            "user_scope": "scope-1",
            "saved_at": "2026-01-01T00:00:00Z"
        });
        let parsed: CredentialVaultPayload = serde_json::from_value(legacy_json).unwrap();
        assert_eq!(parsed.credential_target_name, None);
        assert_eq!(
            resolve_credential_target_name(parsed.credential_target_name.as_deref()).unwrap(),
            CRED_TARGET_LEGACY
        );
        assert_eq!(vault_payload_email(&parsed).as_deref(), Some("old@example.com"));

        let unified_blob = json!({
            "token": {"access_token": "a", "token_type": "Bearer", "refresh_token": "r", "expiry": "2026-12-18T00:00:00Z"},
            "auth_method": "oauth",
            "unified": true,
            "id_token_email": "unified@example.com",
            "writer_id": "writer-1"
        })
        .to_string();
        assert_eq!(
            extract_email_from_blob(unified_blob.as_bytes()).as_deref(),
            Some("unified@example.com")
        );
    }

    #[test]
    fn matching_credential_email_allows_refresh() {
        let previous = payload(Some("saved@example.com"), "old");
        let current = payload(Some("Saved@example.com"), "new");
        let mut saved = previous.credential_blob_b64.clone();
        let email = refresh_matching_credential(&previous, &current, |value| {
            saved.clone_from(&value.credential_blob_b64);
            Ok(())
        })
        .unwrap();
        assert_eq!(email.as_deref(), Some("Saved@example.com"));
        assert_eq!(saved, current.credential_blob_b64);
    }

    #[test]
    fn different_credential_email_preserves_vault() {
        let previous = payload(Some("saved@example.com"), "old");
        let current = payload(Some("other@example.com"), "new");
        let email = refresh_matching_credential(&previous, &current, |_| panic!("覆盖了原快照"));
        assert_eq!(email.unwrap(), None);
    }

    #[test]
    fn unverifiable_credential_email_preserves_vault() {
        let known = payload(Some("saved@example.com"), "old");
        let unknown = payload(None, "new");
        for (previous, current) in [(&known, &unknown), (&unknown, &known)] {
            let email = refresh_matching_credential(previous, current, |_| panic!("覆盖了原快照"));
            assert_eq!(email.unwrap(), None);
        }
    }

    #[test]
    fn requires_process_exit_even_when_force_command_succeeded() {
        let residual = confirm_agy_exit(Duration::ZERO, || Ok(vec![17]), [None, None]);
        assert!(residual.unwrap_err().contains("残留 PID: [17]"));

        let command_error = Some("PowerShell 退出状态: 7".to_string());
        let failed = confirm_agy_exit(Duration::ZERO, || Ok(vec![17]), [None, command_error.clone()]);
        assert!(failed.unwrap_err().contains("PowerShell 退出状态"));
        assert!(confirm_agy_exit(Duration::ZERO, || Ok(Vec::new()), [None, command_error]).is_ok());

        let scan_error = confirm_agy_exit(Duration::ZERO, || Err("枚举失败".into()), [None, None]);
        assert_eq!(scan_error.unwrap_err(), "枚举失败");
    }

    #[cfg(windows)]
    #[test]
    fn stop_command_reports_nonzero_exit_and_times_out() {
        let err = run_stop_powershell("exit 7", "测试关闭", Duration::from_secs(5)).unwrap_err();
        assert!(err.contains("退出状态") && err.contains('7'), "{err}");
        let err = run_stop_powershell(
            "Start-Sleep -Seconds 10", "测试关闭", Duration::from_millis(100),
        ).unwrap_err();
        assert!(err.contains("超时"), "{err}");
    }

    #[test]
    fn account_switch_clears_missing_scope_and_rolls_back_after_write_failure() {
        use std::cell::RefCell;
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let scope = dir.join("credential-user-scope");
        let previous = vec![SystemCredential {
            target_name: CRED_TARGET_UNIFIED.to_string(),
            blob: vec![1],
            user_name: Some("antigravity-unified".to_string()),
        }];
        let target = SystemCredential {
            target_name: CRED_TARGET_LEGACY.to_string(),
            blob: vec![2],
            user_name: Some("新账号".to_string()),
        };
        let credentials = RefCell::new(previous.clone());

        for failure in ["scope", "state", "none"] {
            fs::write(&scope, "旧 scope").unwrap();
            let err = commit_account_switch(
                &target,
                None,
                &previous,
                Some("旧 scope"),
                |value| {
                    *credentials.borrow_mut() = value.to_vec();
                    Ok(())
                },
                |value| {
                    set_user_scope(&scope, value)?;
                    if failure == "scope" && value.is_none() {
                        return Err("模拟写入 scope 失败".into());
                    }
                    Ok(())
                },
                || {
                    assert_eq!(read_user_scope(&scope).unwrap(), None);
                    if failure == "state" {
                        return Err("模拟保存状态失败".into());
                    }
                    Ok(())
                },
            );
            if failure == "none" {
                err.unwrap();
                assert_eq!(*credentials.borrow(), vec![target.clone()]);
                assert_eq!(read_user_scope(&scope).unwrap(), None);
            } else {
                assert!(err.unwrap_err().contains("已恢复"));
                assert_eq!(*credentials.borrow(), previous);
                assert_eq!(read_user_scope(&scope).unwrap().as_deref(), Some("旧 scope"));
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn account_switch_attempts_both_rollbacks_and_reports_errors() {
        let scope_restored = std::cell::Cell::new(false);
        let target = SystemCredential {
            target_name: CRED_TARGET_UNIFIED.to_string(),
            blob: vec![2],
            user_name: None,
        };
        let err = commit_account_switch(
            &target,
            None,
            &[],
            Some("旧 scope"),
            |value| if value.is_empty() { Err("模拟删除凭据失败".into()) } else { Ok(()) },
            |value| {
                scope_restored.set(value == Some("旧 scope"));
                Ok(())
            },
            || Err("模拟保存状态失败".into()),
        ).unwrap_err();
        assert!(scope_restored.get());
        assert!(err.contains("模拟保存状态失败"));
        assert!(err.contains("回滚失败: 模拟删除凭据失败"));
    }

    fn account_state() -> AppStateData {
        let accounts = ["old", "target", "other"].map(|id| AccountProfile {
            id: id.into(),
            name: id.into(),
            email: None,
            note: String::new(),
            color: String::new(),
            retry_after: None,
            last_used_at: None,
            has_vault: true,
            is_active: id == "old",
        });
        AppStateData {
            active_account_id: Some("old".into()),
            accounts: accounts.into(),
            switch_logs: Vec::new(),
            enhancement: Default::default(),
            model_prices: Default::default(),
            last_watchdog_event: None,
            codex_active_account_id: None,
            codex_accounts: Vec::new(),
            codex_unify_history_on_switch: true,
            codex_auto_restart_on_switch: true,
        }
    }

    #[test]
    fn switch_merge_keeps_settings_and_account_edits_made_while_client_stops() {
        let mut latest = account_state();
        let target_id = latest.accounts[1].id.clone();
        latest.enhancement.watchdog_idle_sec = 42;
        latest.accounts[1].name = "renamed".into();
        latest.accounts[2].note = "new note".into();
        latest.model_prices.insert(
            "custom".into(),
            crate::models::ModelPrice {
                input_per_million: 9.0,
                output_per_million: 0.0,
                cache_read_per_million: 0.0,
                cache_write_per_million: 0.0,
            },
        );

        let switched = merge_account_switch(&mut latest, &target_id, |id| id != "other").unwrap();
        assert_eq!(latest.enhancement.watchdog_idle_sec, 42);
        assert_eq!(latest.model_prices["custom"].input_per_million, 9.0);
        assert_eq!(latest.accounts[2].note, "new note");
        assert!(!latest.accounts[0].is_active);
        assert!(!latest.accounts[2].has_vault);
        assert_eq!(latest.active_account_id.as_deref(), Some("target"));
        assert!(switched.is_active && switched.last_used_at.is_some());
        assert_eq!(latest.switch_logs[0].account_name, "renamed");
    }

    #[test]
    fn deleted_switch_target_is_rejected_without_state_changes() {
        let mut latest = account_state();
        let target_id = latest.accounts.remove(1).id;
        let before = serde_json::to_value(&latest).unwrap();
        assert!(validate_switch_target(&latest, &target_id).is_err());
        assert!(merge_account_switch(&mut latest, &target_id, |_| panic!("提交了已删除档位")).is_err());
        assert_eq!(serde_json::to_value(&latest).unwrap(), before);
    }
}

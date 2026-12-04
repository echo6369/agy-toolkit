use crate::accounts::{agy_exe_path, hidden_command};
use crate::models::{CustomOpenApp, DetectedOpenApp};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileActionRequest {
    pub id: Option<u64>,
    pub action: String,
    pub path: String,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub workspace_hint: Option<String>,
    #[serde(default)]
    pub line_start: Option<u32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileActionResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_path: Option<String>,
}

impl FileActionResponse {
    fn ok_msg(msg: impl Into<String>) -> Self {
        Self {
            ok: true,
            message: Some(msg.into()),
            error: None,
            resolved_path: None,
        }
    }
    fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            message: None,
            error: Some(msg.into()),
            resolved_path: None,
        }
    }
}

/// 在 PATH 环境变量中快速定位可执行文件（纯内存路径查找，零子进程开销）
fn find_in_path(candidates: &[&str]) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for name in candidates {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// 从 %LOCALAPPDATA%\JetBrains\<Prefix>*\.home 读取 JetBrains IDE 真实安装目录
fn find_jetbrains_exe(product_prefixes: &[&str], exe_name: &str, cmd_names: &[&str]) -> Option<PathBuf> {
    // 1. 优先查 PATH（例如 pycharm64.exe / idea64.exe）
    if let Some(p) = find_in_path(cmd_names) {
        // 如果 PATH 中是 .bat/.cmd，尝试找同目录的 .exe
        if let Some(parent) = p.parent() {
            let sibling_exe = parent.join(exe_name);
            if sibling_exe.is_file() {
                return Some(sibling_exe);
            }
        }
        return Some(p);
    }

    // 2. 查 %LOCALAPPDATA%\JetBrains\*\.home（涵盖任意盘符自定义安装位置）
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let jb_dir = PathBuf::from(&local).join("JetBrains");
        if let Ok(entries) = fs::read_dir(&jb_dir) {
            let mut matched_dirs: Vec<PathBuf> = Vec::new();
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let low = name.to_lowercase();
                if product_prefixes.iter().any(|pre| low.starts_with(&pre.to_lowercase())) {
                    matched_dirs.push(entry.path());
                }
            }
            // 按目录名倒序优先命中最新版本（如 PyCharm2026.1 > PyCharm2025.2）
            matched_dirs.sort();
            matched_dirs.reverse();
            for dir in matched_dirs {
                let home_file = dir.join(".home");
                if let Ok(home_str) = fs::read_to_string(&home_file) {
                    let home = PathBuf::from(home_str.trim());
                    let exe = home.join("bin").join(exe_name);
                    if exe.is_file() {
                        return Some(exe);
                    }
                }
            }
        }

        // 3. JetBrains Toolbox 默认目录
        let tb_apps = PathBuf::from(&local).join("Programs");
        for pre in product_prefixes {
            let candidate = tb_apps.join(pre).join("bin").join(exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    // 4. 常见 Program Files\JetBrains 目录
    for base in [r"C:\Program Files\JetBrains", r"D:\Program Files\JetBrains"] {
        let jb = Path::new(base);
        if let Ok(entries) = fs::read_dir(jb) {
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    product_prefixes.iter().any(|pre| name.contains(&pre.to_lowercase()))
                })
                .collect();
            dirs.sort();
            dirs.reverse();
            for d in dirs {
                let exe = d.join("bin").join(exe_name);
                if exe.is_file() {
                    return Some(exe);
                }
            }
        }
    }

    None
}

fn find_first_existing(paths: &[PathBuf]) -> Option<PathBuf> {
    paths.iter().find(|p| p.is_file()).cloned()
}

fn find_vscode_like(cmd_names: &[&str], exe_rel_candidates: &[PathBuf]) -> Option<PathBuf> {
    if let Some(p) = find_first_existing(exe_rel_candidates) {
        return Some(p);
    }
    find_in_path(cmd_names)
}

fn find_git_bash() -> Option<PathBuf> {
    let mut candidates = vec![
        PathBuf::from(r"C:\Program Files\Git\git-bash.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Git\git-bash.exe"),
    ];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join("Programs").join("Git").join("git-bash.exe"));
    }
    if let Some(p) = find_first_existing(&candidates) {
        return Some(p);
    }
    if let Some(git_exe) = find_in_path(&["git.exe"]) {
        // git.exe 通常位于 <GitRoot>\cmd\git.exe 或 <GitRoot>\bin\git.exe
        if let Some(parent) = git_exe.parent().and_then(|p| p.parent()) {
            let bash = parent.join("git-bash.exe");
            if bash.is_file() {
                return Some(bash);
            }
        }
    }
    None
}

fn find_windows_terminal() -> Option<PathBuf> {
    if let Some(p) = find_in_path(&["wt.exe"]) {
        return Some(p);
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local)
            .join("Microsoft")
            .join("WindowsApps")
            .join("wt.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn find_wsl() -> Option<PathBuf> {
    let sys = PathBuf::from(r"C:\Windows\System32\wsl.exe");
    if sys.is_file() {
        return Some(sys);
    }
    find_in_path(&["wsl.exe"])
}

/// 自动探测本机已安装的编辑器、终端与默认打开方式（兼顾自定义程序）
pub fn detect_installed_apps(custom_apps: &[CustomOpenApp]) -> Vec<DetectedOpenApp> {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let prog_files = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
    let prog_x86 =
        std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".to_string());

    let mut apps: Vec<DetectedOpenApp> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    // 1. Antigravity（若已安装）
    if let Some(agy) = agy_exe_path() {
        seen_ids.insert("antigravity".to_string());
        apps.push(DetectedOpenApp {
            id: "antigravity".to_string(),
            name: "Antigravity".to_string(),
            icon: "antigravity".to_string(),
            kind: "editor".to_string(),
            exe_path: agy.to_string_lossy().to_string(),
            is_custom: false,
        });
    }

    // 2. 系统默认应用 & 文件资源管理器（始终可用）
    seen_ids.insert("default".to_string());
    apps.push(DetectedOpenApp {
        id: "default".to_string(),
        name: "默认应用".to_string(),
        icon: "default".to_string(),
        kind: "system".to_string(),
        exe_path: String::new(),
        is_custom: false,
    });

    seen_ids.insert("explorer".to_string());
    apps.push(DetectedOpenApp {
        id: "explorer".to_string(),
        name: "文件资源管理器".to_string(),
        icon: "explorer".to_string(),
        kind: "explorer".to_string(),
        exe_path: "explorer.exe".to_string(),
        is_custom: false,
    });

    // 3. 终端类（Terminal / Git Bash / WSL）
    if let Some(wt) = find_windows_terminal() {
        seen_ids.insert("terminal".to_string());
        apps.push(DetectedOpenApp {
            id: "terminal".to_string(),
            name: "Terminal".to_string(),
            icon: "terminal".to_string(),
            kind: "terminal".to_string(),
            exe_path: wt.to_string_lossy().to_string(),
            is_custom: false,
        });
    }
    if let Some(gb) = find_git_bash() {
        seen_ids.insert("git-bash".to_string());
        apps.push(DetectedOpenApp {
            id: "git-bash".to_string(),
            name: "Git Bash".to_string(),
            icon: "git-bash".to_string(),
            kind: "terminal".to_string(),
            exe_path: gb.to_string_lossy().to_string(),
            is_custom: false,
        });
    }
    if let Some(wsl) = find_wsl() {
        seen_ids.insert("wsl".to_string());
        apps.push(DetectedOpenApp {
            id: "wsl".to_string(),
            name: "WSL".to_string(),
            icon: "wsl".to_string(),
            kind: "terminal".to_string(),
            exe_path: wsl.to_string_lossy().to_string(),
            is_custom: false,
        });
    }

    // 4. VS Code 家族编辑器
    let vscode_specs: Vec<(&str, &str, &str, Vec<&str>, Vec<PathBuf>)> = vec![
        (
            "vscode",
            "VS Code",
            "vscode",
            vec!["code.cmd", "code.exe"],
            vec![
                PathBuf::from(&local).join("Programs").join("Microsoft VS Code").join("Code.exe"),
                PathBuf::from(&prog_files).join("Microsoft VS Code").join("Code.exe"),
            ],
        ),
        (
            "cursor",
            "Cursor",
            "cursor",
            vec!["cursor.cmd", "cursor.exe"],
            vec![
                PathBuf::from(&local).join("Programs").join("cursor").join("Cursor.exe"),
                PathBuf::from(&prog_files).join("cursor").join("Cursor.exe"),
            ],
        ),
        (
            "windsurf",
            "Windsurf",
            "code",
            vec!["windsurf.cmd", "windsurf.exe"],
            vec![
                PathBuf::from(&local).join("Programs").join("Windsurf").join("Windsurf.exe"),
            ],
        ),
        (
            "trae",
            "Trae",
            "code",
            vec!["trae.cmd", "trae.exe"],
            vec![
                PathBuf::from(&local).join("Programs").join("Trae").join("Trae.exe"),
            ],
        ),
    ];
    for (id, name, icon, cmds, paths) in vscode_specs {
        if let Some(exe) = find_vscode_like(&cmds, &paths) {
            seen_ids.insert(id.to_string());
            apps.push(DetectedOpenApp {
                id: id.to_string(),
                name: name.to_string(),
                icon: icon.to_string(),
                kind: "vscode".to_string(),
                exe_path: exe.to_string_lossy().to_string(),
                is_custom: false,
            });
        }
    }

    // 5. JetBrains 全家桶
    let jb_specs: Vec<(&str, &str, &str, &[&str], &str, &[&str])> = vec![
        (
            "idea",
            "IntelliJ IDEA",
            "idea",
            &["IntelliJIdea", "IdeaIC", "IntelliJ IDEA"],
            "idea64.exe",
            &["idea64.exe", "idea.bat", "idea.cmd"],
        ),
        (
            "pycharm",
            "PyCharm",
            "pycharm",
            &["PyCharm", "PyCharmCE"],
            "pycharm64.exe",
            &["pycharm64.exe", "pycharm.bat", "pycharm.cmd"],
        ),
        (
            "webstorm",
            "WebStorm",
            "jetbrains",
            &["WebStorm"],
            "webstorm64.exe",
            &["webstorm64.exe", "webstorm.bat"],
        ),
        (
            "clion",
            "CLion",
            "jetbrains",
            &["CLion"],
            "clion64.exe",
            &["clion64.exe", "clion.bat"],
        ),
        (
            "goland",
            "GoLand",
            "jetbrains",
            &["GoLand"],
            "goland64.exe",
            &["goland64.exe", "goland.bat"],
        ),
        (
            "rustrover",
            "RustRover",
            "jetbrains",
            &["RustRover"],
            "rustrover64.exe",
            &["rustrover64.exe", "rustrover.bat"],
        ),
        (
            "datagrip",
            "DataGrip",
            "jetbrains",
            &["DataGrip"],
            "datagrip64.exe",
            &["datagrip64.exe", "datagrip.bat"],
        ),
    ];
    for (id, name, icon, prefixes, exe_name, cmds) in jb_specs {
        if let Some(exe) = find_jetbrains_exe(prefixes, exe_name, cmds) {
            seen_ids.insert(id.to_string());
            apps.push(DetectedOpenApp {
                id: id.to_string(),
                name: name.to_string(),
                icon: icon.to_string(),
                kind: "jetbrains".to_string(),
                exe_path: exe.to_string_lossy().to_string(),
                is_custom: false,
            });
        }
    }

    // 6. 轻量文本编辑器（Notepad++ / Sublime Text / 记事本）
    if let Some(npp) = find_first_existing(&[
        PathBuf::from(&prog_files).join("Notepad++").join("notepad++.exe"),
        PathBuf::from(&prog_x86).join("Notepad++").join("notepad++.exe"),
    ])
    .or_else(|| find_in_path(&["notepad++.exe"]))
    {
        seen_ids.insert("notepadpp".to_string());
        apps.push(DetectedOpenApp {
            id: "notepadpp".to_string(),
            name: "Notepad++".to_string(),
            icon: "editor".to_string(),
            kind: "notepadpp".to_string(),
            exe_path: npp.to_string_lossy().to_string(),
            is_custom: false,
        });
    }

    if let Some(subl) = find_first_existing(&[
        PathBuf::from(&prog_files).join("Sublime Text").join("sublime_text.exe"),
        PathBuf::from(&prog_files).join("Sublime Text 3").join("sublime_text.exe"),
    ])
    .or_else(|| find_in_path(&["subl.exe", "sublime_text.exe"]))
    {
        seen_ids.insert("sublime".to_string());
        apps.push(DetectedOpenApp {
            id: "sublime".to_string(),
            name: "Sublime Text".to_string(),
            icon: "editor".to_string(),
            kind: "sublime".to_string(),
            exe_path: subl.to_string_lossy().to_string(),
            is_custom: false,
        });
    }

    let notepad = PathBuf::from(r"C:\Windows\System32\notepad.exe");
    if notepad.is_file() {
        seen_ids.insert("notepad".to_string());
        apps.push(DetectedOpenApp {
            id: "notepad".to_string(),
            name: "记事本".to_string(),
            icon: "notepad".to_string(),
            kind: "editor".to_string(),
            exe_path: notepad.to_string_lossy().to_string(),
            is_custom: false,
        });
    }

    // 7. 用户自定义程序
    for c in custom_apps {
        let name = c.name.trim();
        let exe = c.exe_path.trim();
        if name.is_empty() || exe.is_empty() {
            continue;
        }
        let cid = format!("custom:{}", c.id);
        if seen_ids.insert(cid.clone()) {
            apps.push(DetectedOpenApp {
                id: cid,
                name: name.to_string(),
                icon: "custom".to_string(),
                kind: "custom".to_string(),
                exe_path: exe.to_string(),
                is_custom: true,
            });
        }
    }

    // 8. Windows 原生「选择其他应用...」系统弹窗（兜底可任选本机任意程序）
    apps.push(DetectedOpenApp {
        id: "open-with-dialog".to_string(),
        name: "选择其他应用...".to_string(),
        icon: "more".to_string(),
        kind: "system-dialog".to_string(),
        exe_path: String::new(),
        is_custom: false,
    });

    apps
}

/// 拦截远程 UNC / SMB 路径（防止 NetNTLMv2 泄露，仅放行本地盘符或 WSL 回路）
fn is_blocked_unc(raw: &str) -> bool {
    let s = raw.trim();
    if s.is_empty() {
        return false;
    }
    let low = s.to_lowercase();
    if let Some(after) = low.strip_prefix("file://") {
        if !after.starts_with('/') {
            let host = after.split(['/', '?', '#', '\\']).next().unwrap_or("");
            if !host.is_empty()
                && host != "localhost"
                && host != "127.0.0.1"
                && host != "wsl.localhost"
                && host != "wsl$"
                && !(host.len() == 2 && host.ends_with(':') && host.as_bytes()[0].is_ascii_alphabetic())
            {
                return true;
            }
        }
    }
    if low.starts_with(r"\\") || low.starts_with("//") {
        let rest = low.trim_start_matches(['\\', '/']);
        if rest.starts_with("?\\") || rest.starts_with(".\\") {
            let inner = rest[2..].trim_start_matches(['\\', '/']);
            if inner.len() >= 2 && inner.as_bytes()[0].is_ascii_alphabetic() && inner.as_bytes()[1] == b':' {
                return false;
            }
            return true;
        }
        let host = rest.split(['\\', '/']).next().unwrap_or("");
        if host != "localhost" && host != "127.0.0.1" && host != "wsl.localhost" && host != "wsl$" {
            return true;
        }
    }
    false
}

/// 简易 percent-decode（支持 UTF-8 中文路径及 Windows 盘符 %3A）
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// 解析 file:// URI、行号后缀及相对路径为本地绝对路径
pub fn resolve_local_path(
    raw_input: &str,
    workspace_hint: Option<&str>,
) -> Result<(PathBuf, Option<u32>), String> {
    if workspace_hint.is_some_and(is_blocked_unc) {
        return Err("已拦截非本机远程 UNC 工作区路径".to_string());
    }
    let mut s = raw_input.trim().to_string();
    if s.is_empty() || s.contains('\0') {
        return Err("文件路径为空或包含非法字符".to_string());
    }
    if is_blocked_unc(&s) {
        return Err("已拦截非本机远程 UNC 路径".to_string());
    }
    if s.starts_with('@') && s.len() > 1 && !s.starts_with("@/") {
        s = s[1..].trim().to_string();
    }
    if (s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')) {
        if s.len() >= 2 {
            s = s[1..s.len() - 1].trim().to_string();
        }
    }

    // 处理 antigravity-ide://file/... 或 vscode-file://vscode-app/...
    let low = s.to_lowercase();
    if low.starts_with("antigravity-ide://file") {
        s = format!("file://{}", &s["antigravity-ide://file".len()..]);
    } else if low.starts_with("vscode-file://vscode-app") {
        s = format!("file://{}", &s["vscode-file://vscode-app".len()..]);
    }

    if is_blocked_unc(&s) {
        return Err("已拦截非本机远程 UNC 路径".to_string());
    }

    // 剥离 #L12-L34
    let mut line_start: Option<u32> = None;
    if let Some(hash_idx) = s.rfind('#') {
        let frag = &s[hash_idx + 1..];
        let trimmed = frag.trim_start_matches(['L', 'l']);
        let num_str = trimmed.split(['-', ',']).next().unwrap_or("");
        if let Ok(n) = num_str.parse::<u32>() {
            line_start = Some(n);
            s.truncate(hash_idx);
        }
    }

    // 处理 file:// URI
    let is_file_uri = s.to_lowercase().starts_with("file://");
    if is_file_uri {
        let mut rest = s[7..].to_string();
        if rest.to_lowercase().starts_with("localhost/") {
            rest = rest["localhost".len()..].to_string();
        }
        rest = percent_decode(&rest);
        if rest.starts_with('/')
            && rest.len() >= 3
            && rest.as_bytes()[1].is_ascii_alphabetic()
            && rest.as_bytes()[2] == b':'
        {
            rest = rest[1..].to_string();
        }
        s = rest;
    } else if s.contains('%') {
        s = percent_decode(&s);
    }

    // 剥离 :12 或 :12:5（避开 Windows 盘符 C:）
    if line_start.is_none() && s.len() > 3 {
        if let Some(colon_idx) = s.rfind(':') {
            if colon_idx > 2 {
                let tail = &s[colon_idx + 1..];
                if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
                    // 可能是 path:line:col，检查前一段是否也是数字
                    let before = &s[..colon_idx];
                    if let Some(prev_colon) = before.rfind(':') {
                        let mid = &before[prev_colon + 1..];
                        if prev_colon > 2 && !mid.is_empty() && mid.chars().all(|c| c.is_ascii_digit()) {
                            line_start = mid.parse::<u32>().ok();
                            s = before[..prev_colon].to_string();
                        } else {
                            line_start = tail.parse::<u32>().ok();
                            s = before.to_string();
                        }
                    } else {
                        line_start = tail.parse::<u32>().ok();
                        s = before.to_string();
                    }
                }
            }
        }
    }

    let clean = s.trim().replace('/', "\\");
    if clean.is_empty() || clean.contains('\0') {
        return Err("无效的文件路径".to_string());
    }
    if is_blocked_unc(&clean) {
        return Err("已拦截非本机远程 UNC 路径".to_string());
    }

    let p = PathBuf::from(&clean);
    if is_file_uri && !p.is_absolute() {
        return Err("文件 URI 缺少绝对路径".to_string());
    }
    let abs = if p.is_absolute() {
        p
    } else if let Some(ws) = workspace_hint.filter(|w| !w.trim().is_empty()) {
        let lower = ws.trim().to_lowercase();
        let ws_clean = if ["file://", "antigravity-ide://file", "vscode-file://vscode-app"]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
        {
            resolve_local_path(ws, None)?.0
        } else {
            PathBuf::from(ws.trim())
        };
        ws_clean.join(&clean)
    } else {
        p
    };

    if is_blocked_unc(&abs.to_string_lossy()) {
        return Err("已拦截非本机远程 UNC 路径".to_string());
    }

    // 规范化路径（去掉 Windows \\?\ 前缀，确保外部程序与资源管理器完全兼容）
    let final_path = fs::canonicalize(&abs)
        .map_err(|e| format!("无法访问文件或目录 {}: {e}", abs.display()))?;
    let final_str = final_path.to_string_lossy();
    let normalized = if let Some(stripped) = final_str.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{stripped}"))
    } else if let Some(stripped) = final_str.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        final_path
    };

    if is_blocked_unc(&normalized.to_string_lossy()) {
        return Err("已拦截非本机远程 UNC 目标".to_string());
    }

    Ok((normalized, line_start))
}

fn spawn_reveal_in_explorer(target: &Path) -> Result<(), String> {
    let win_path = target.to_string_lossy().replace('/', "\\");
    if win_path.contains('"') || win_path.contains('\r') || win_path.contains('\n') {
        return Err("路径包含非法字符".to_string());
    }
    if target.is_dir() {
        Command::new("explorer.exe")
            .arg(&win_path)
            .spawn()
            .map_err(|e| format!("打开资源管理器失败: {e}"))?;
    } else {
        let mut cmd = Command::new("explorer.exe");
        #[cfg(windows)]
        {
            cmd.raw_arg(format!("/select,\"{win_path}\""));
        }
        #[cfg(not(windows))]
        {
            cmd.arg(format!("/select,{win_path}"));
        }
        cmd.spawn()
            .map_err(|e| format!("在资源管理器中定位文件失败: {e}"))?;
    }
    Ok(())
}

fn is_dangerous_file(target: &Path) -> bool {
    let Some(name) = target.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let name = name.split(':').next().unwrap_or_default().trim_end_matches([' ', '.']);
    let Some((_, extension)) = name.rsplit_once('.') else {
        return false;
    };
    matches!(extension.to_ascii_lowercase().as_str(),
        "exe" | "bat" | "cmd" | "ps1" | "vbs" | "vbe" | "js" | "jse" | "wsf" |
        "wsh" | "msi" | "msp" | "scr" | "com" | "pif" | "lnk" | "hta" | "reg" | "cpl")
}

const UNSAFE_OPEN: &str = "已拦截高危文件关联，请在资源管理器中定位，或指定编辑器或 IDE 打开";

fn spawn_open_default(target: &Path) -> Result<(), String> {
    if is_dangerous_file(target) && !target.is_dir() {
        return Err(UNSAFE_OPEN.to_string());
    }
    let win_path = target.to_string_lossy().replace('/', "\\");
    // 使用 explorer.exe 打开目标文件/文件夹，会直接调用 Windows 文件关联的默认应用
    Command::new("explorer.exe")
        .arg(&win_path)
        .spawn()
        .map_err(|e| format!("使用默认应用打开失败: {e}"))?;
    Ok(())
}

fn spawn_open_with_dialog(target: &Path) -> Result<(), String> {
    let win_path = target.to_string_lossy().replace('/', "\\");
    if win_path.contains('\r') || win_path.contains('\n') {
        return Err("路径包含非法字符".to_string());
    }
    let mut cmd = Command::new("rundll32.exe");
    #[cfg(windows)]
    {
        // OpenAs_RunDLL 接收不带引号的完整路径作为尾部参数
        cmd.raw_arg(format!("shell32.dll,OpenAs_RunDLL {win_path}"));
    }
    #[cfg(not(windows))]
    {
        cmd.args(["shell32.dll,OpenAs_RunDLL", &win_path]);
    }
    cmd.spawn()
        .map_err(|e| format!("调起系统「打开方式」弹窗失败: {e}"))?;
    Ok(())
}

fn spawn_exe_or_script(exe_path: &str, args: &[String]) -> Result<(), String> {
    // 由标准库处理 Windows 批处理脚本的参数转义，.cmd/.bat 启动时附加 CREATE_NO_WINDOW 避免闪现控制台黑框。
    let low = exe_path.to_ascii_lowercase();
    let mut cmd = if low.ends_with(".cmd") || low.ends_with(".bat") {
        hidden_command(exe_path)
    } else {
        Command::new(exe_path)
    };
    cmd.args(args)
        .spawn()
        .map_err(|e| format!("启动程序失败 ({exe_path}): {e}"))?;
    Ok(())
}

fn spawn_open_with_app(
    target: &Path,
    app_id: &str,
    line_start: Option<u32>,
    custom_apps: &[CustomOpenApp],
) -> Result<String, String> {
    if app_id == "default" {
        spawn_open_default(target)?;
        return Ok("已使用默认应用打开".to_string());
    }
    if app_id == "explorer" {
        spawn_reveal_in_explorer(target)?;
        return Ok("已在文件资源管理器中打开".to_string());
    }
    if app_id == "open-with-dialog" {
        if is_dangerous_file(target) && !target.is_dir() {
            return Err(UNSAFE_OPEN.to_string());
        }
        spawn_open_with_dialog(target)?;
        return Ok("已打开系统「选择应用」窗口".to_string());
    }

    let detected = detect_installed_apps(custom_apps);
    let app = detected
        .iter()
        .find(|a| a.id == app_id)
        .ok_or_else(|| format!("未找到目标程序: {app_id}"))?;

    let win_path = target.to_string_lossy().replace('/', "\\");
    let target_dir = if target.is_dir() {
        win_path.clone()
    } else {
        target
            .parent()
            .map(|p| p.to_string_lossy().replace('/', "\\"))
            .unwrap_or_else(|| win_path.clone())
    };

    let is_editor = matches!(app.kind.as_str(), "editor" | "vscode" | "jetbrains" | "sublime" | "notepadpp");
    if !is_editor && is_dangerous_file(target) && !target.is_dir() {
        return Err(UNSAFE_OPEN.to_string());
    }

    match app.kind.as_str() {
        "vscode" => {
            let args = if !target.is_dir() {
                if let Some(ln) = line_start {
                    vec!["-g".to_string(), format!("{win_path}:{ln}")]
                } else {
                    vec![win_path]
                }
            } else {
                vec![win_path]
            };
            spawn_exe_or_script(&app.exe_path, &args)?;
        }
        "jetbrains" => {
            let args = if !target.is_dir() {
                if let Some(ln) = line_start {
                    vec!["--line".to_string(), ln.to_string(), win_path]
                } else {
                    vec![win_path]
                }
            } else {
                vec![win_path]
            };
            spawn_exe_or_script(&app.exe_path, &args)?;
        }
        "sublime" => {
            let arg = if !target.is_dir() {
                if let Some(ln) = line_start {
                    format!("{win_path}:{ln}")
                } else {
                    win_path
                }
            } else {
                win_path
            };
            spawn_exe_or_script(&app.exe_path, &[arg])?;
        }
        "notepadpp" => {
            let args = if !target.is_dir() {
                if let Some(ln) = line_start {
                    vec![format!("-n{ln}"), win_path]
                } else {
                    vec![win_path]
                }
            } else {
                vec![win_path]
            };
            spawn_exe_or_script(&app.exe_path, &args)?;
        }
        "terminal" => match app.id.as_str() {
            "terminal" => {
                Command::new(&app.exe_path)
                    .args(["-d", &target_dir])
                    .spawn()
                    .map_err(|e| format!("启动 Windows Terminal 失败: {e}"))?;
            }
            "git-bash" => {
                Command::new(&app.exe_path)
                    .arg(format!("--cd={target_dir}"))
                    .spawn()
                    .map_err(|e| format!("启动 Git Bash 失败: {e}"))?;
            }
            "wsl" => {
                if let Some(wt) = find_windows_terminal() {
                    Command::new(wt)
                        .args(["-d", &target_dir, "wsl.exe"])
                        .spawn()
                        .map_err(|e| format!("在 Terminal 中启动 WSL 失败: {e}"))?;
                } else {
                    Command::new(&app.exe_path)
                        .args(["--cd", &target_dir])
                        .spawn()
                        .map_err(|e| format!("启动 WSL 失败: {e}"))?;
                }
            }
            _ => {
                spawn_exe_or_script(&app.exe_path, &[target_dir])?;
            }
        },
        "custom" => {
            let raw_id = app_id.strip_prefix("custom:").unwrap_or(app_id);
            let tpl = custom_apps
                .iter()
                .find(|c| c.id == raw_id)
                .map(|c| c.args_template.trim().to_string())
                .unwrap_or_default();
            let args = if tpl.is_empty() {
                vec![win_path]
            } else {
                let ln_str = line_start.unwrap_or(1).to_string();
                tpl.split_whitespace()
                    .map(|tok| {
                        tok.replace("{path}", &win_path)
                            .replace("{dir}", &target_dir)
                            .replace("{line}", &ln_str)
                    })
                    .collect()
            };
            spawn_exe_or_script(&app.exe_path, &args)?;
        }
        _ => {
            spawn_exe_or_script(&app.exe_path, &[win_path])?;
        }
    }

    Ok(format!("已使用 {} 打开", app.name))
}

fn handle_copy_content(target: &Path) -> FileActionResponse {
    if target.is_dir() {
        return FileActionResponse::err("目标是文件夹，无法复制文件内容");
    }
    let meta = match fs::metadata(target) {
        Ok(m) => m,
        Err(e) => return FileActionResponse::err(format!("读取文件信息失败: {e}")),
    };
    const MAX_BYTES: u64 = 2 * 1024 * 1024;
    if meta.len() > MAX_BYTES {
        return FileActionResponse::err("文件超过 2MB，跳过直接复制内容");
    }
    use std::io::Read;
    let bytes = match fs::File::open(target).and_then(|file| {
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        Ok(bytes)
    }) {
        Ok(b) => b,
        Err(e) => return FileActionResponse::err(format!("读取文件失败: {e}")),
    };
    if bytes.len() as u64 > MAX_BYTES {
        return FileActionResponse::err("文件超过 2MB，跳过直接复制内容");
    }
    if bytes.contains(&0) {
        return FileActionResponse::err("二进制文件无法作为文本复制");
    }
    match copy_to_system_clipboard(&String::from_utf8_lossy(&bytes)) {
        Ok(()) => FileActionResponse::ok_msg("已复制文件内容"),
        Err(e) => FileActionResponse::err(e),
    }
}

#[cfg(windows)]
fn copy_to_system_clipboard(text: &str) -> Result<(), String> {
    use windows::core::w;
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
    };

    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<_> = text.encode_utf16().chain(Some(0)).collect();
    unsafe {
        // EmptyClipboard 需要调用方持有窗口，使用不可见的消息窗口作为所有者。
        let owner = CreateWindowExW(
            WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WINDOW_STYLE(0),
            0, 0, 0, 0, HWND_MESSAGE, None, None, None,
        ).map_err(|e| format!("创建剪贴板窗口失败: {e}"))?;
        let result = (|| -> windows::core::Result<()> {
            OpenClipboard(owner)?;
            let write = (|| -> windows::core::Result<()> {
                let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * std::mem::size_of::<u16>())?;
                let address = GlobalLock(memory).cast::<u16>();
                let transfer = if address.is_null() {
                    Err(windows::core::Error::from_win32())
                } else {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), address, wide.len());
                    let _ = GlobalUnlock(memory);
                    EmptyClipboard().and_then(|()| {
                        SetClipboardData(CF_UNICODETEXT, HANDLE(memory.0)).map(|_| ())
                    })
                };
                if transfer.is_err() {
                    let _ = GlobalFree(memory);
                }
                transfer
            })();
            let _ = CloseClipboard();
            write
        })();
        let _ = DestroyWindow(owner);
        result.map_err(|e| format!("写入系统剪贴板失败: {e}"))
    }
}

#[cfg(not(windows))]
fn copy_to_system_clipboard(_: &str) -> Result<(), String> {
    Err("当前仅支持 Windows 系统剪贴板".to_string())
}

#[cfg(windows)]
fn save_as_with_dialog(source: &Path) -> Result<(), String> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows::core::{w, PWSTR};
    use windows::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, GetSaveFileNameW, OPENFILENAMEW, OFN_EXPLORER, OFN_NOCHANGEDIR,
        OFN_NODEREFERENCELINKS, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
    };
    let mut buffer = vec![0u16; 32768];
    if let Some(name) = source.file_name() {
        for (slot, ch) in buffer.iter_mut().take(32767).zip(name.encode_wide()) {
            *slot = ch;
        }
    }
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: w!("所有文件 (*.*)\0*.*\0"),
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        lpstrTitle: w!("另存为 - AgyToolkit"),
        Flags: OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR |
            OFN_NODEREFERENCELINKS | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    if !unsafe { GetSaveFileNameW(&mut dialog) }.as_bool() {
        let error = unsafe { CommDlgExtendedError() }.0;
        return if error == 0 { Ok(()) } else { Err(format!("打开「另存为」失败: {error}")) };
    }
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let destination = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..end]));
    if destination.exists() {
        if let (Ok(src_canon), Ok(dst_canon)) = (fs::canonicalize(source), fs::canonicalize(&destination)) {
            if src_canon == dst_canon {
                return Ok(());
            }
        }
    }
    fs::copy(source, destination).map(|_| ()).map_err(|e| format!("另存为失败: {e}"))
}

fn handle_save_as(target: &Path) -> FileActionResponse {
    if target.is_dir() {
        return FileActionResponse::err("文件夹不支持「另存为」");
    }
    #[cfg(windows)]
    {
        let source = target.to_path_buf();
        std::thread::spawn(move || {
            if let Err(err) = save_as_with_dialog(&source) {
                use windows::core::{w, PCWSTR};
                use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};
                let message: Vec<_> = err.encode_utf16().chain(Some(0)).collect();
                unsafe { MessageBoxW(None, PCWSTR(message.as_ptr()), w!("AgyToolkit"), MB_ICONERROR) };
            }
        });
        FileActionResponse::ok_msg("已打开「另存为」保存窗口")
    }
    #[cfg(not(windows))]
    FileActionResponse::err("当前仅支持 Windows「另存为」")
}

/// 统一执行来自 Antigravity 页面右键菜单的本地文件操作
pub fn execute_file_action(
    req: &FileActionRequest,
    custom_apps: &[CustomOpenApp],
) -> FileActionResponse {
    let (resolved, parsed_line) =
        match resolve_local_path(&req.path, req.workspace_hint.as_deref()) {
            Ok(v) => v,
            Err(e) => return FileActionResponse::err(e),
        };
    let line = req.line_start.or(parsed_line);

    match req.action.as_str() {
        "reveal" => match spawn_reveal_in_explorer(&resolved) {
            Ok(()) => {
                let mut r = FileActionResponse::ok_msg("已在文件资源管理器中打开");
                r.resolved_path = Some(resolved.to_string_lossy().to_string());
                r
            }
            Err(e) => FileActionResponse::err(e),
        },
        "openDefault" => match spawn_open_default(&resolved) {
            Ok(()) => {
                let mut r = FileActionResponse::ok_msg("已使用默认应用打开");
                r.resolved_path = Some(resolved.to_string_lossy().to_string());
                r
            }
            Err(e) => FileActionResponse::err(e),
        },
        "openWith" => {
            let app_id = req.app_id.as_deref().unwrap_or("default");
            match spawn_open_with_app(&resolved, app_id, line, custom_apps) {
                Ok(msg) => {
                    let mut r = FileActionResponse::ok_msg(msg);
                    r.resolved_path = Some(resolved.to_string_lossy().to_string());
                    r
                }
                Err(e) => FileActionResponse::err(e),
            }
        }
        "copyContent" => handle_copy_content(&resolved),
        "saveAs" => handle_save_as(&resolved),
        "resolvePath" => {
            let mut r = FileActionResponse::ok_msg("ok");
            r.resolved_path = Some(resolved.to_string_lossy().to_string());
            r
        }
        other => FileActionResponse::err(format!("不支持的文件操作: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_remote_workspace_before_path_resolution() {
        for workspace in [
            r"\\server\share",
            "file://server/share",
            "antigravity-ide://file////server/share",
            "vscode-file://vscode-app/%5C%5Cserver/share",
        ] {
            let error = resolve_local_path("README.md", Some(workspace)).unwrap_err();
            assert!(error.contains("UNC"), "{workspace}: {error}");
        }
        assert!(resolve_local_path("README.md", Some("file://")).is_err());
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let (file, line) = resolve_local_path("README.md:42", root.to_str()).unwrap();
        assert!(file.ends_with("README.md"));
        assert_eq!(line, Some(42));
    }

    #[test]
    fn dangerous_extensions_are_blocked_before_default_launch() {
        for name in ["a.ExE", "b.cmd", "c.ps1", "link.LNK", "a.Js. ", "a.reg:stream"] {
            assert!(is_dangerous_file(Path::new(name)), "{name}");
            assert_eq!(spawn_open_default(Path::new(name)).unwrap_err(), UNSAFE_OPEN);
            assert_eq!(spawn_open_with_app(Path::new(name), "default", None, &[]).unwrap_err(), UNSAFE_OPEN);
        }
        assert!(!is_dangerous_file(Path::new("script.cmd.txt")));
        assert!(serde_json::to_value(FileActionResponse::ok_msg("已复制文件内容"))
            .unwrap().get("content").is_none());
    }

    #[test]
    fn test_resolve_file_uri_and_line_and_unc_block() {
        let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("src-tauri should have repo root parent");
        let readme_path = repo_root.join("README.md");
        let normalized_readme = readme_path
            .to_string_lossy()
            .replace('\\', "/")
            .replacen(":/", "%3A/", 1);
        let readme_uri = format!(
            "file:///{}#L12-L20",
            normalized_readme.trim_start_matches('/')
        );

        let (p, line) = resolve_local_path(&readme_uri, None)
            .expect("should resolve file:// URI with line range");
        assert!(p.ends_with("README.md"));
        assert_eq!(line, Some(12));

        let repo_root_str = repo_root.to_string_lossy();
        let (p2, line2) = resolve_local_path(
            "src-tauri/src/file_opener.rs:42:3",
            Some(repo_root_str.as_ref()),
        )
        .expect("should resolve relative path with workspace hint");
        assert!(p2.ends_with("file_opener.rs"));
        assert_eq!(line2, Some(42));

        assert!(resolve_local_path(r"\\attacker.example\share\secret.txt", None).is_err());
        assert!(resolve_local_path("file://attacker.example/share/a.txt", None).is_err());
    }

    #[test]
    fn test_detect_installed_apps_lists_core_and_detected() {
        let apps = detect_installed_apps(&[]);
        let ids: Vec<&str> = apps.iter().map(|a| a.id.as_str()).collect();
        assert!(ids.contains(&"default"));
        assert!(ids.contains(&"explorer"));
        assert!(ids.contains(&"open-with-dialog"));
        println!("Detected apps: {:?}", apps.iter().map(|a| (&a.id, &a.name)).collect::<Vec<_>>());
    }
}

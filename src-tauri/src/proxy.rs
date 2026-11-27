use crate::models::{EnhancementConfig, ProxyDiagnostic};
use std::net::{TcpStream, ToSocketAddrs};
use std::process::Command;
use std::time::{Duration, Instant};

const NO_PROXY_LIST: &str = "127.0.0.1,localhost,::1,*.local";
const CHROMIUM_BYPASS_LIST: &str = "<-loopback>;127.0.0.1;localhost;[::1]";

/// 读取 Windows 注册表中的系统代理状态（ProxyEnable 与 ProxyServer）
pub fn read_windows_system_proxy() -> (bool, Option<String>) {
    #[cfg(windows)]
    {
        let out = crate::accounts::hidden_command("reg.exe")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
            ])
            .output();
        let Ok(output) = out else {
            return (false, None);
        };
        if !output.status.success() {
            return (false, None);
        }
        let text = String::from_utf8_lossy(&output.stdout);
        parse_reg_proxy_output(&text)
    }
    #[cfg(not(windows))]
    {
        (false, None)
    }
}

/// 解析 `reg query` 输出中的 ProxyEnable 与 ProxyServer
fn parse_reg_proxy_output(text: &str) -> (bool, Option<String>) {
    let mut enabled = false;
    let mut server: Option<String> = None;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let key = parts[0];
        if key.eq_ignore_ascii_case("ProxyEnable") {
            let val = parts[2].to_lowercase();
            enabled = val == "0x1" || val == "1";
        } else if key.eq_ignore_ascii_case("ProxyServer") {
            // 值中可能包含空格（极少见），拼接第 3 段及之后内容
            if let Some(pos) = trimmed.find(parts[1]) {
                let after_type = &trimmed[pos + parts[1].len()..];
                let val = after_type.trim();
                if !val.is_empty() {
                    server = Some(val.to_string());
                }
            }
        }
    }

    (enabled, server)
}

/// 将用户输入或 Windows 注册表 ProxyServer 规范化为标准代理 URL（如 http://127.0.0.1:7897）
pub fn normalize_proxy_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // 处理 Windows 多协议格式：http=127.0.0.1:7897;https=127.0.0.1:7897;socks=127.0.0.1:7898
    let candidate = if trimmed.contains('=') && !trimmed.contains("://") {
        let mut https_val: Option<String> = None;
        let mut http_val: Option<String> = None;
        let mut socks_val: Option<String> = None;

        for seg in trimmed.split(';') {
            let seg = seg.trim();
            if let Some((k, v)) = seg.split_once('=') {
                let key = k.trim().to_ascii_lowercase();
                let val = v.trim();
                if val.is_empty() {
                    continue;
                }
                match key.as_str() {
                    "https" => https_val = Some(val.to_string()),
                    "http" => http_val = Some(val.to_string()),
                    "socks" | "socks5" => socks_val = Some(val.to_string()),
                    _ => {}
                }
            }
        }

        if let Some(v) = https_val.or(http_val) {
            if v.contains("://") {
                v
            } else {
                format!("http://{v}")
            }
        } else if let Some(v) = socks_val {
            if v.contains("://") {
                v
            } else {
                format!("socks5://{v}")
            }
        } else {
            return None;
        }
    } else if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    };

    let (scheme, rest) = candidate.split_once("://")?;
    let scheme_low = scheme.to_ascii_lowercase();
    if !matches!(
        scheme_low.as_str(),
        "http" | "https" | "socks5" | "socks5h" | "socks4"
    ) {
        return None;
    }

    // 校验 host 与 port 合法性
    let authority = rest.split('/').next().unwrap_or("").trim();
    if authority.is_empty() {
        return None;
    }
    let _ = extract_host_port(&format!("{scheme_low}://{authority}"))?;
    Some(format!("{scheme_low}://{authority}"))
}

/// 提取标准代理 URL 中的 (host, port)
pub fn extract_host_port(url: &str) -> Option<(String, u16)> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split('/').next()?.trim();
    // 兼容可选认证信息 user:pass@host:port
    let host_port = authority.rsplit('@').next()?.trim();
    if host_port.is_empty() {
        return None;
    }

    if let Some(stripped) = host_port.strip_prefix('[') {
        let (host, port_part) = stripped.split_once("]:")?;
        let port: u16 = port_part.parse().ok()?;
        if host.is_empty() || port == 0 {
            return None;
        }
        return Some((host.to_string(), port));
    }

    let (host, port_str) = host_port.rsplit_once(':')?;
    let host = host.trim();
    let port: u16 = port_str.trim().parse().ok()?;
    if host.is_empty() || host.contains(char::is_whitespace) || port == 0 {
        return None;
    }
    Some((host.to_string(), port))
}

/// 仅对本地/指定代理端口执行 TCP 握手连通性检测（不发任何外网请求）
fn test_tcp_reachable(host: &str, port: u16) -> (bool, Option<u64>) {
    let target = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let Ok(addrs) = target.to_socket_addrs() else {
        return (false, None);
    };
    let timeout = Duration::from_millis(1500);
    for addr in addrs {
        let start = Instant::now();
        if TcpStream::connect_timeout(&addr, timeout).is_ok() {
            let ms = start.elapsed().as_millis() as u64;
            return (true, Some(ms.max(1)));
        }
    }
    (false, None)
}

/// 根据当前模式解析生效代理地址并执行本地端口探测
pub fn inspect_proxy_status(mode: &str, manual_url: &str) -> ProxyDiagnostic {
    let (sys_enabled, sys_raw) = read_windows_system_proxy();
    let is_manual = mode.eq_ignore_ascii_case("manual");

    let resolved_opt = if is_manual {
        let trimmed = manual_url.trim();
        if trimmed.is_empty() {
            return ProxyDiagnostic {
                system_proxy_enabled: sys_enabled,
                system_proxy_raw: sys_raw,
                resolved_proxy_url: None,
                host_port: None,
                reachable: false,
                latency_ms: None,
                status_code: "empty_manual".to_string(),
            };
        }
        match normalize_proxy_url(trimmed) {
            Some(u) => Some(u),
            None => {
                return ProxyDiagnostic {
                    system_proxy_enabled: sys_enabled,
                    system_proxy_raw: sys_raw,
                    resolved_proxy_url: None,
                    host_port: None,
                    reachable: false,
                    latency_ms: None,
                    status_code: "invalid_url".to_string(),
                };
            }
        }
    } else {
        if !sys_enabled {
            return ProxyDiagnostic {
                system_proxy_enabled: false,
                system_proxy_raw: sys_raw,
                resolved_proxy_url: None,
                host_port: None,
                reachable: false,
                latency_ms: None,
                status_code: "system_disabled".to_string(),
            };
        }
        sys_raw.as_deref().and_then(normalize_proxy_url)
    };

    let Some(resolved) = resolved_opt else {
        return ProxyDiagnostic {
            system_proxy_enabled: sys_enabled,
            system_proxy_raw: sys_raw,
            resolved_proxy_url: None,
            host_port: None,
            reachable: false,
            latency_ms: None,
            status_code: "invalid_url".to_string(),
        };
    };

    let Some((host, port)) = extract_host_port(&resolved) else {
        return ProxyDiagnostic {
            system_proxy_enabled: sys_enabled,
            system_proxy_raw: sys_raw,
            resolved_proxy_url: Some(resolved),
            host_port: None,
            reachable: false,
            latency_ms: None,
            status_code: "invalid_url".to_string(),
        };
    };

    let (reachable, latency_ms) = test_tcp_reachable(&host, port);
    ProxyDiagnostic {
        system_proxy_enabled: sys_enabled,
        system_proxy_raw: sys_raw,
        resolved_proxy_url: Some(resolved),
        host_port: Some(format!("{host}:{port}")),
        reachable,
        latency_ms,
        status_code: if reachable {
            "ok".to_string()
        } else {
            "unreachable".to_string()
        },
    }
}

/// 解析启动 Antigravity 时应注入的代理地址（未开启或无有效代理时返回 None）
pub fn resolve_launch_proxy_url(cfg: &EnhancementConfig) -> Option<String> {
    if !cfg.proxy_enabled {
        return None;
    }
    if cfg.proxy_mode.eq_ignore_ascii_case("manual") {
        normalize_proxy_url(&cfg.proxy_url)
    } else {
        let (sys_enabled, sys_raw) = read_windows_system_proxy();
        if !sys_enabled {
            return None;
        }
        sys_raw.as_deref().and_then(normalize_proxy_url)
    }
}

/// 为即将拉起的官方 Antigravity 进程树注入免 TUN 代理环境变量与 Chromium 参数
pub fn apply_proxy_to_command(cmd: &mut Command, cfg: &EnhancementConfig) -> Option<String> {
    let proxy_url = resolve_launch_proxy_url(cfg)?;

    // 1. 注入大小写代理环境变量，供 Electron 主进程及 Go/gRPC Language Server 子进程树继承
    for key in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
        "GRPC_PROXY",
    ] {
        cmd.env(key, &proxy_url);
    }
    // 2. 强制放行本地回环，保护 CDP 127.0.0.1 调试端口与 Language Server 本机 IPC
    cmd.env("NO_PROXY", NO_PROXY_LIST);
    cmd.env("no_proxy", NO_PROXY_LIST);

    // 3. 注入 Chromium 代理参数与回环排除规则
    cmd.arg(format!("--proxy-server={proxy_url}"));
    cmd.arg(format!("--proxy-bypass-list={CHROMIUM_BYPASS_LIST}"));
    if cfg.proxy_disable_quic {
        cmd.arg("--disable-quic");
    }

    Some(proxy_url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_proxy_urls() {
        assert_eq!(
            normalize_proxy_url("127.0.0.1:7897").as_deref(),
            Some("http://127.0.0.1:7897")
        );
        assert_eq!(
            normalize_proxy_url("http://127.0.0.1:7890/").as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            normalize_proxy_url("socks5://127.0.0.1:10808").as_deref(),
            Some("socks5://127.0.0.1:10808")
        );
        assert_eq!(
            normalize_proxy_url("http=127.0.0.1:7890;https=127.0.0.1:7897;socks=127.0.0.1:7898")
                .as_deref(),
            Some("http://127.0.0.1:7897")
        );
        assert_eq!(
            normalize_proxy_url("socks=127.0.0.1:10808").as_deref(),
            Some("socks5://127.0.0.1:10808")
        );
        assert_eq!(normalize_proxy_url("not-a-proxy"), None);
        assert_eq!(normalize_proxy_url("ftp://127.0.0.1:21"), None);
    }

    #[test]
    fn test_parse_reg_proxy_output() {
        let sample = r#"
HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Internet Settings
    ProxyEnable    REG_DWORD    0x1
    ProxyServer    REG_SZ    127.0.0.1:7897
"#;
        let (enabled, server) = parse_reg_proxy_output(sample);
        assert!(enabled);
        assert_eq!(server.as_deref(), Some("127.0.0.1:7897"));
    }
}

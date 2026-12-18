use crate::models::{default_quick_phrases, AppStateData, EnhancementConfig, ModelPrice};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub fn toolkit_data_dir() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            directories::UserDirs::new()
                .map(|u| u.home_dir().to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."))
        });
    let dir = base.join("AgyToolkit");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn vaults_dir() -> PathBuf {
    let dir = toolkit_data_dir().join("vaults");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn codex_vaults_dir() -> PathBuf {
    let dir = toolkit_data_dir().join("codex_vaults");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn codex_backups_dir() -> PathBuf {
    let dir = toolkit_data_dir().join("codex_backups");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn state_file_path() -> PathBuf {
    toolkit_data_dir().join("state.json")
}

pub fn default_model_prices() -> HashMap<String, ModelPrice> {
    let mut m = HashMap::new();
    // Google Gemini API Standard 官方定价：Gemini 4 Neon（Neon High 为推理档位，按 Neon 基础模型定价）
    m.insert(
        "gemini-4-neon-high".to_string(),
        ModelPrice {
            input_per_million: 3.00,
            output_per_million: 15.00,
            cache_read_per_million: 0.15,
            cache_write_per_million: 0.0,
        },
    );
    m.insert(
        "gemini-4-neon".to_string(),
        ModelPrice {
            input_per_million: 3.00,
            output_per_million: 15.00,
            cache_read_per_million: 0.15,
            cache_write_per_million: 0.0,
        },
    );
    m.insert(
        "gemini-3.8-flash".to_string(),
        ModelPrice {
            input_per_million: 0.30,
            output_per_million: 2.50,
            cache_read_per_million: 0.03,
            cache_write_per_million: 0.0,
        },
    );
    m.insert(
        "gemini-2.5-pro".to_string(),
        ModelPrice {
            input_per_million: 1.25,
            output_per_million: 10.00,
            cache_read_per_million: 0.125,
            cache_write_per_million: 0.0,
        },
    );
    m.insert(
        "claude-sonnet".to_string(),
        ModelPrice {
            input_per_million: 3.00,
            output_per_million: 15.00,
            cache_read_per_million: 0.30,
            cache_write_per_million: 3.75,
        },
    );
    m.insert(
        "claude-opus".to_string(),
        ModelPrice {
            input_per_million: 15.00,
            output_per_million: 75.00,
            cache_read_per_million: 1.50,
            cache_write_per_million: 18.75,
        },
    );
    // OpenAI / Codex 本地参考单价（美元 / 1M tokens，按标准单价直算，用户可在单价表随时修改）
    for (key, inp, out, cr) in [
        ("gpt-6.2-astra", 8.00, 40.00, 0.40),
        ("gpt-6.2-sol", 2.00, 10.00, 0.10),
        ("gpt-6.1-sol", 2.00, 10.00, 0.10),
        ("gpt-6.1-terra", 1.00, 5.00, 0.05),
        ("gpt-6-astra", 10.00, 50.00, 1.00),
        ("gpt-6-sol", 2.00, 10.00, 0.20),
        ("gpt-5.6-sol", 4.00, 20.00, 0.40),
        ("gpt-5.5", 5.00, 30.00, 0.50),
        ("gpt-5.4", 2.50, 15.00, 0.25),
        ("gpt-5.3-codex", 1.75, 14.00, 0.175),
        ("gpt-5.2-codex", 1.75, 14.00, 0.175),
        ("gpt-5-codex", 1.25, 10.00, 0.125),
        ("gpt-5", 1.25, 10.00, 0.125),
        ("o3", 2.00, 8.00, 0.50),
        ("o4-mini", 1.10, 4.40, 0.275),
    ] {
        m.insert(
            key.to_string(),
            ModelPrice {
                input_per_million: inp,
                output_per_million: out,
                cache_read_per_million: cr,
                cache_write_per_million: 0.0,
            },
        );
    }
    m.insert(
        "default".to_string(),
        ModelPrice {
            input_per_million: 2.00,
            output_per_million: 12.00,
            cache_read_per_million: 0.20,
            cache_write_per_million: 2.50,
        },
    );
    m
}

fn approx_eq(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn is_legacy_neon_high_default(p: &ModelPrice) -> bool {
    approx_eq(p.input_per_million, 2.50)
        && approx_eq(p.output_per_million, 15.00)
        && approx_eq(p.cache_read_per_million, 0.25)
        && (approx_eq(p.cache_write_per_million, 3.125) || approx_eq(p.cache_write_per_million, 0.0))
}

fn is_legacy_neon_default(p: &ModelPrice) -> bool {
    approx_eq(p.input_per_million, 2.00)
        && approx_eq(p.output_per_million, 12.00)
        && approx_eq(p.cache_read_per_million, 0.20)
        && (approx_eq(p.cache_write_per_million, 2.50) || approx_eq(p.cache_write_per_million, 0.0))
}

fn is_legacy_gpt62_sol_default(p: &ModelPrice) -> bool {
    approx_eq(p.input_per_million, 1.75)
        && approx_eq(p.output_per_million, 14.00)
        && approx_eq(p.cache_read_per_million, 0.175)
        && approx_eq(p.cache_write_per_million, 0.0)
}

fn is_legacy_gpt62_astra_default(p: &ModelPrice) -> bool {
    approx_eq(p.input_per_million, 2.50)
        && approx_eq(p.output_per_million, 15.00)
        && approx_eq(p.cache_read_per_million, 0.25)
        && approx_eq(p.cache_write_per_million, 0.0)
}

/// 仅对仍停留在旧内置默认值的条目做无感迁移，严格保留用户手动设置的价格
pub fn migrate_legacy_builtin_prices(prices: &mut HashMap<String, ModelPrice>) -> bool {
    if prices.is_empty() {
        *prices = default_model_prices();
        return true;
    }
    let defaults = default_model_prices();
    let mut changed = false;

    if let Some(p) = prices.get_mut("gemini-4-neon-high") {
        if is_legacy_neon_high_default(p) {
            if let Some(d) = defaults.get("gemini-4-neon-high") {
                *p = d.clone();
                changed = true;
            }
        }
    } else if let Some(d) = defaults.get("gemini-4-neon-high") {
        prices.insert("gemini-4-neon-high".to_string(), d.clone());
        changed = true;
    }

    if let Some(p) = prices.get_mut("gemini-4-neon") {
        if is_legacy_neon_default(p) {
            if let Some(d) = defaults.get("gemini-4-neon") {
                *p = d.clone();
                changed = true;
            }
        }
    } else if let Some(d) = defaults.get("gemini-4-neon") {
        prices.insert("gemini-4-neon".to_string(), d.clone());
        changed = true;
    }

    // 迁移停留在旧内置占位价的 GPT-6.2 模型，严格保留用户自定义价格
    if let Some(p) = prices.get_mut("gpt-6.2-sol") {
        if is_legacy_gpt62_sol_default(p) {
            if let Some(d) = defaults.get("gpt-6.2-sol") {
                *p = d.clone();
                changed = true;
            }
        }
    }
    if let Some(p) = prices.get_mut("gpt-6.2-astra") {
        if is_legacy_gpt62_astra_default(p) {
            if let Some(d) = defaults.get("gpt-6.2-astra") {
                *p = d.clone();
                changed = true;
            }
        }
    }

    // 为老配置无感补齐新增的 Codex 默认单价键，严格保留用户手动修改过的已有条目
    for key in [
        "gpt-6.2-astra",
        "gpt-6.2-sol",
        "gpt-6.1-sol",
        "gpt-6.1-terra",
        "gpt-6-astra",
        "gpt-6-sol",
        "gpt-5.6-sol",
        "gpt-5.5",
        "gpt-5.4",
        "gpt-5.3-codex",
        "gpt-5.2-codex",
        "gpt-5-codex",
        "gpt-5",
        "o3",
        "o4-mini",
    ] {
        if !prices.contains_key(key) {
            if let Some(d) = defaults.get(key) {
                prices.insert(key.to_string(), d.clone());
                changed = true;
            }
        }
    }

    changed
}

/// 仅当本地快捷语仍停留在旧内置 7 条默认值时无感迁移为新版 3 条，保留用户手动修改内容
pub fn migrate_legacy_builtin_quick_phrases(phrases: &mut Vec<String>) -> bool {
    const LEGACY_DEFAULT_QUICK_PHRASES: &[&str] = &[
        "必须继续",
        "按你的方案执行",
        "先给我方案",
        "检查并修复问题",
        "总结本次改动",
        "让 Codex 审核当前改动",
        "让 Codex 按方案执行",
    ];
    if phrases.len() == LEGACY_DEFAULT_QUICK_PHRASES.len()
        && phrases
            .iter()
            .zip(LEGACY_DEFAULT_QUICK_PHRASES.iter())
            .all(|(cur, old)| cur == old)
    {
        *phrases = default_quick_phrases();
        return true;
    }
    false
}

pub fn load_state() -> Result<AppStateData, String> {
    let path = state_file_path();
    let mut state = load_state_at(&path)?;
    let prices_changed = migrate_legacy_builtin_prices(&mut state.model_prices);
    let phrases_changed =
        migrate_legacy_builtin_quick_phrases(&mut state.enhancement.quick_phrases);
    if prices_changed || phrases_changed {
        if let Err(err) = save_state_at(&path, &state) {
            eprintln!("自动迁移配置写回失败（不影响启动，将于下次保存重试）: {err}");
        }
    }
    Ok(state)
}

fn default_state() -> AppStateData {
    AppStateData {
        active_account_id: None,
        accounts: Vec::new(),
        switch_logs: Vec::new(),
        enhancement: EnhancementConfig::default(),
        model_prices: default_model_prices(),
        last_watchdog_event: None,
        codex_active_account_id: None,
        codex_accounts: Vec::new(),
        codex_unify_history_on_switch: true,
        codex_auto_restart_on_switch: true,
    }
}

fn read_optional(path: &std::path::Path) -> std::io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn load_state_at(path: &std::path::Path) -> Result<AppStateData, String> {
    let primary = read_optional(path).map_err(|e| format!("读取主配置失败: {e}"))?;
    if let Some(bytes) = &primary {
        match serde_json::from_slice(bytes) {
            Ok(state) => return Ok(state),
            Err(e) => {
                let corrupt = path.with_extension(format!(
                    "json.corrupt.{}.{}",
                    chrono::Utc::now().timestamp_millis(),
                    uuid::Uuid::new_v4()
                ));
                atomic_write(&corrupt, bytes)?;
                eprintln!("主配置损坏，已保留到 {}: {e}", corrupt.display());
            }
        }
    }

    let backup = path.with_extension("json.bak");
    match read_optional(&backup).map_err(|e| format!("读取配置备份失败: {e}"))? {
        Some(bytes) => {
            let state = serde_json::from_slice(&bytes)
                .map_err(|e| format!("配置备份损坏: {e}"))?;
            atomic_write(path, &bytes)?;
            eprintln!("已从 {} 恢复配置", backup.display());
            Ok(state)
        }
        None if primary.is_none() => Ok(default_state()),
        None => Err("主配置损坏，找不到有效备份".to_string()),
    }
}

pub fn save_state(state: &AppStateData) -> Result<(), String> {
    save_state_at(&state_file_path(), state)
}

fn save_state_at(path: &std::path::Path, state: &AppStateData) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(state).map_err(|e| format!("序列化配置失败: {e}"))?;
    if let Some(previous) = read_optional(path).map_err(|e| format!("读取旧配置失败: {e}"))? {
        if serde_json::from_slice::<AppStateData>(&previous).is_ok() {
            atomic_write(&path.with_extension("json.bak"), &previous)?;
        }
    }
    atomic_write(path, &bytes)
}

pub(crate) fn atomic_write(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let temp = path.with_extension(format!("tmp.{}", uuid::Uuid::new_v4()));
    let result = (|| -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        replace_file(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|e| format!("写入 {} 失败: {e}", path.display()))
}

#[cfg(windows)]
fn replace_file(source: &std::path::Path, target: &std::path::Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let source: Vec<_> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let target: Vec<_> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        MoveFileExW(
            PCWSTR(source.as_ptr()),
            PCWSTR(target.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
        .map_err(std::io::Error::other)
    }
}

#[cfg(not(windows))]
fn replace_file(source: &std::path::Path, target: &std::path::Path) -> std::io::Result<()> {
    fs::rename(source, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_write_keeps_previous_valid_copy_and_recovers_corruption() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let path = dir.join("state.json");
        let mut state = load_state_at(&path).unwrap();
        state.last_watchdog_event = Some("第一次保存".into());
        save_state_at(&path, &state).unwrap();
        let original = fs::read(&path).unwrap();
        state.last_watchdog_event = Some("第二次保存".into());
        save_state_at(&path, &state).unwrap();
        let backup = dir.join("state.json.bak");
        assert_eq!(fs::read(&backup).unwrap(), original);
        assert_eq!(load_state_at(&path).unwrap().last_watchdog_event, state.last_watchdog_event);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);

        fs::write(&path, b"invalid").unwrap();
        let recovered = load_state_at(&path).unwrap();
        assert_eq!(recovered.last_watchdog_event.as_deref(), Some("第一次保存"));
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(fs::read(&backup).unwrap(), original);
        let corrupt = fs::read_dir(&dir).unwrap().flatten().find(|entry| {
            entry.file_name().to_string_lossy().starts_with("state.json.corrupt.")
        }).unwrap();
        assert_eq!(fs::read(corrupt.path()).unwrap(), b"invalid");

        fs::write(&path, b"invalid again").unwrap();
        fs::remove_file(backup).unwrap();
        assert!(load_state_at(&path).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn migrate_updates_only_legacy_builtin_neon_prices_and_preserves_manual() {
        let mut prices = HashMap::new();
        // 旧内置默认价 -> 应迁移到 3.00 / 15.00 / 0.15 / 0.0
        prices.insert(
            "gemini-4-neon-high".to_string(),
            ModelPrice {
                input_per_million: 2.50,
                output_per_million: 15.00,
                cache_read_per_million: 0.25,
                cache_write_per_million: 3.125,
            },
        );
        // 用户手动修改过的价格 -> 必须保留
        prices.insert(
            "gemini-4-neon".to_string(),
            ModelPrice {
                input_per_million: 4.20,
                output_per_million: 18.00,
                cache_read_per_million: 0.22,
                cache_write_per_million: 0.0,
            },
        );

        let changed = migrate_legacy_builtin_prices(&mut prices);
        assert!(changed);

        let high = prices.get("gemini-4-neon-high").unwrap();
        assert!(approx_eq(high.input_per_million, 3.00));
        assert!(approx_eq(high.output_per_million, 15.00));
        assert!(approx_eq(high.cache_read_per_million, 0.15));
        assert!(approx_eq(high.cache_write_per_million, 0.0));

        let base = prices.get("gemini-4-neon").unwrap();
        assert!(approx_eq(base.input_per_million, 4.20));
        assert!(approx_eq(base.output_per_million, 18.00));
        assert!(approx_eq(base.cache_read_per_million, 0.22));
    }

    #[test]
    fn migrate_updates_only_legacy_builtin_gpt62_prices_and_preserves_manual() {
        let mut prices = HashMap::new();
        // 旧内置占位默认价 -> 应迁移到 2.00 / 10.00 / 0.10 / 0.0
        prices.insert(
            "gpt-6.2-sol".to_string(),
            ModelPrice {
                input_per_million: 1.75,
                output_per_million: 14.00,
                cache_read_per_million: 0.175,
                cache_write_per_million: 0.0,
            },
        );
        // 用户手动设置的价格 -> 必须保留
        prices.insert(
            "gpt-6.2-astra".to_string(),
            ModelPrice {
                input_per_million: 9.50,
                output_per_million: 45.00,
                cache_read_per_million: 0.50,
                cache_write_per_million: 0.0,
            },
        );

        assert!(migrate_legacy_builtin_prices(&mut prices));

        let sol = prices.get("gpt-6.2-sol").unwrap();
        assert!(approx_eq(sol.input_per_million, 2.00));
        assert!(approx_eq(sol.output_per_million, 10.00));
        assert!(approx_eq(sol.cache_read_per_million, 0.10));
        assert!(approx_eq(sol.cache_write_per_million, 0.0));

        let astra = prices.get("gpt-6.2-astra").unwrap();
        assert!(approx_eq(astra.input_per_million, 9.50));
        assert!(approx_eq(astra.output_per_million, 45.00));
        assert!(approx_eq(astra.cache_read_per_million, 0.50));
    }

    #[test]
    fn migrate_updates_only_legacy_builtin_quick_phrases() {
        let mut legacy: Vec<String> = [
            "必须继续",
            "按你的方案执行",
            "先给我方案",
            "检查并修复问题",
            "总结本次改动",
            "让 Codex 审核当前改动",
            "让 Codex 按方案执行",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        assert!(migrate_legacy_builtin_quick_phrases(&mut legacy));
        assert_eq!(
            legacy,
            vec![
                "让 Codex 审核方案",
                "让 Codex 审核当前改动",
                "让 Codex 按方案执行",
            ]
        );

        let mut custom = vec!["只留我自己的快捷语".to_string()];
        assert!(!migrate_legacy_builtin_quick_phrases(&mut custom));
        assert_eq!(custom, vec!["只留我自己的快捷语"]);
    }
}

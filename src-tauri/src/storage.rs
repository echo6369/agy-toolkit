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

/// 仅对仍停留在旧内置默认值的 Neon 条目做无感迁移，严格保留用户手动设置的价格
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

pub fn load_state() -> AppStateData {
    let path = state_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut parsed) = serde_json::from_str::<AppStateData>(&raw) {
            let mut changed = migrate_legacy_builtin_prices(&mut parsed.model_prices);
            if migrate_legacy_builtin_quick_phrases(&mut parsed.enhancement.quick_phrases) {
                changed = true;
            }
            if changed {
                let _ = save_state(&parsed);
            }
            return parsed;
        }
    }
    AppStateData {
        active_account_id: None,
        accounts: Vec::new(),
        switch_logs: Vec::new(),
        enhancement: EnhancementConfig::default(),
        model_prices: default_model_prices(),
        last_watchdog_event: None,
    }
}

pub fn save_state(state: &AppStateData) -> Result<(), String> {
    let path = state_file_path();
    let json = serde_json::to_string_pretty(state).map_err(|e| format!("序列化配置失败: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("写入配置失败: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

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

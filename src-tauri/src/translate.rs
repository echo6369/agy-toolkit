use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// 纯本地内存缓存（思考文本哈希 -> 中文译文），避免重复请求
fn translation_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 简易 URL 百分号编码（UTF-8）
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

/// 保护反引号包裹的代码标识符（如 `read_file`、`cdp.rs`），防止机翻破坏专有名词
fn protect_inline_code(text: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(text.len());
    let mut tokens = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            if let Some(end_rel) = text[i + 1..].find('`') {
                let end = i + 1 + end_rel;
                let snippet = &text[i..=end];
                if !snippet.contains('\n') && snippet.len() <= 120 {
                    let idx = tokens.len();
                    tokens.push(snippet.to_string());
                    out.push_str(&format!("__AGYCODE{idx}__"));
                    i = end + 1;
                    continue;
                }
            }
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, tokens)
}

fn restore_inline_code(mut text: String, tokens: &[String]) -> String {
    for (idx, tok) in tokens.iter().enumerate() {
        let placeholder = format!("__AGYCODE{idx}__");
        text = text.replace(&placeholder, tok);
        // 兼容部分情况下机翻在占位符两侧插入空格或小写化
        let lower_ph = format!("__agycode{idx}__");
        text = text.replace(&lower_ph, tok);
    }
    text
}

/// 调用免费 Google Translate GTX 端点翻译单个分片（<= 1600 字符）
fn translate_chunk_gtx(chunk: &str) -> Result<String, String> {
    let encoded = url_encode(chunk);
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=zh-CN&dt=t&q={encoded}"
    );
    let resp = ureq::get(&url)
        .set("User-Agent", "Mozilla/5.0")
        .timeout(std::time::Duration::from_secs(8))
        .call()
        .map_err(|e| format!("翻译请求失败: {e}"))?;

    let v: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("解析翻译响应失败: {e}"))?;

    let mut result = String::new();
    if let Some(arr) = v.get(0).and_then(|x| x.as_array()) {
        for seg in arr {
            if let Some(part) = seg.get(0).and_then(|x| x.as_str()) {
                result.push_str(part);
            }
        }
    }
    if result.trim().is_empty() {
        Err("翻译结果为空".to_string())
    } else {
        Ok(result)
    }
}

/// 将英文思考过程按段落安全切分并翻译为简体中文（带内存缓存与代码标识符保护）
pub fn translate_thought_to_zh(sig: &str, raw_text: &str) -> Result<String, String> {
    if let Ok(guard) = translation_cache().lock() {
        if let Some(hit) = guard.get(sig) {
            return Ok(hit.clone());
        }
    }

    let trimmed = raw_text.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }

    let (protected, code_tokens) = protect_inline_code(trimmed);

    // 按段落切分，每片不超过 1400 字符，避免 URL 过长
    let mut chunks: Vec<String> = Vec::new();
    let mut current = String::new();
    for para in protected.split("\n\n") {
        let piece = para.trim();
        if piece.is_empty() {
            continue;
        }
        if !current.is_empty() && current.chars().count() + piece.chars().count() + 2 > 1400 {
            chunks.push(std::mem::take(&mut current));
        }
        if piece.chars().count() > 1400 {
            if !current.is_empty() {
                chunks.push(std::mem::take(&mut current));
            }
            let mut buf = String::new();
            for ch in piece.chars() {
                buf.push(ch);
                if buf.chars().count() >= 1350 && (ch == '.' || ch == '\n' || ch == ' ') {
                    chunks.push(std::mem::take(&mut buf));
                }
            }
            if !buf.trim().is_empty() {
                chunks.push(buf);
            }
        } else {
            if !current.is_empty() {
                current.push_str("\n\n");
            }
            current.push_str(piece);
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }

    let mut translated_parts = Vec::with_capacity(chunks.len());
    for ch in chunks {
        let part = translate_chunk_gtx(&ch)?;
        translated_parts.push(part);
    }

    let merged = restore_inline_code(translated_parts.join("\n\n"), &code_tokens);

    if let Ok(mut guard) = translation_cache().lock() {
        if guard.len() > 2400 {
            guard.clear();
        }
        guard.insert(sig.to_string(), merged.clone());
    }

    Ok(merged)
}

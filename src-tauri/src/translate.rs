use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const ANDROID_TRANSLATE_UA: &str = "AndroidTranslate/5.3.0.RC02.130475354-53000263 5.1 phone TRANSLATE_OPM5_TEST_1";
const RATE_LIMIT_COOLDOWN_SECS: u64 = 180;
const CHUNK_CHAR_LIMIT: usize = 1400;
const BATCH_CHAR_LIMIT: usize = 3600;

/// 纯本地内存缓存（思考文本签名 -> 中文译文），避免重复请求
fn translation_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 各翻译端点的限流冷却到期时间，避免某个端点 429 后反复撞墙
fn endpoint_cooldowns() -> &'static Mutex<HashMap<&'static str, Instant>> {
    static COOLDOWNS: OnceLock<Mutex<HashMap<&'static str, Instant>>> = OnceLock::new();
    COOLDOWNS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Debug, Default)]
pub struct BatchTranslateResult {
    pub translations: HashMap<String, String>,
    pub errors: HashMap<String, String>,
}

#[derive(Debug)]
struct EndpointError {
    message: String,
    rate_limited: bool,
    transport_failed: bool,
}

impl EndpointError {
    fn other(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
            rate_limited: false,
            transport_failed: false,
        }
    }

    fn from_ureq(endpoint: &str, err: ureq::Error) -> Self {
        match err {
            ureq::Error::Status(code, _) => {
                let rate_limited = code == 429 || code == 403;
                let message = if code == 429 {
                    "翻译服务暂时限流 (HTTP 429)".to_string()
                } else {
                    format!("{endpoint} 返回 HTTP {code}")
                };
                Self {
                    message,
                    rate_limited,
                    transport_failed: false,
                }
            }
            ureq::Error::Transport(t) => Self {
                message: format!("{endpoint} 网络连接失败: {t}"),
                rate_limited: false,
                transport_failed: true,
            },
        }
    }
}

fn is_endpoint_cooling_down(id: &'static str) -> bool {
    let now = Instant::now();
    endpoint_cooldowns()
        .lock()
        .ok()
        .and_then(|map| map.get(id).copied())
        .map(|until| until > now)
        .unwrap_or(false)
}

fn mark_endpoint_cooldown(id: &'static str, secs: u64) {
    if let Ok(mut map) = endpoint_cooldowns().lock() {
        map.insert(id, Instant::now() + Duration::from_secs(secs));
    }
}

fn clear_endpoint_cooldown(id: &'static str) {
    if let Ok(mut map) = endpoint_cooldowns().lock() {
        map.remove(id);
    }
}

/// 根据可选代理 URL 构建 ureq Agent 列表：优先使用 HTTP(S) 代理，传输失败时自动降级直连
fn build_candidate_agents(proxy_url: Option<&str>) -> Vec<ureq::Agent> {
    let mut agents = Vec::with_capacity(2);
    if let Some(raw_proxy) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        // ureq 未启用 socks-proxy 特性时仅原生支持 HTTP/HTTPS 代理，遇到 socks 协议安全跳过
        let lower = raw_proxy.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            if let Ok(proxy) = ureq::Proxy::new(raw_proxy) {
                let proxied = ureq::AgentBuilder::new()
                    .proxy(proxy)
                    .timeout_connect(Duration::from_secs(5))
                    .timeout_read(Duration::from_secs(10))
                    .timeout_write(Duration::from_secs(5))
                    .build();
                agents.push(proxied);
            }
        }
    }
    let direct = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(10))
        .timeout_write(Duration::from_secs(5))
        .build();
    agents.push(direct);
    agents
}

/// 简易 URL 百分号编码（UTF-8，适用于 application/x-www-form-urlencoded 与 query）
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
        let variants = [
            format!("__AGYCODE{idx}__"),
            format!("__agycode{idx}__"),
            format!("__AGYCODE {idx}__"),
            format!("__agycode {idx}__"),
            format!("__ AGYCODE{idx} __"),
            format!("__ agycode{idx} __"),
            format!("__ AGYCODE {idx} __"),
            format!("__ agycode {idx} __"),
        ];
        for ph in variants {
            if text.contains(&ph) {
                text = text.replace(&ph, tok);
            }
        }
    }
    text
}

/// 按 Unicode 字符切分，接近上限时优先选择自然边界。
fn split_into_chunks(protected: &str) -> Vec<String> {
    const SOFT_LIMIT: usize = CHUNK_CHAR_LIMIT - 50;
    const PLACEHOLDER_PREFIX: &str = "__AGYCODE";
    let mut chunks = Vec::new();
    let text = protected.trim();
    let mut chunk_start = 0;
    let mut pos = 0;
    let mut count = 0;
    while pos < text.len() {
        let tail = &text[pos..];
        let ch = tail.chars().next().unwrap();
        let placeholder = tail.strip_prefix(PLACEHOLDER_PREFIX).and_then(|after_prefix| {
            let digits = after_prefix.as_bytes().iter().take_while(|b| b.is_ascii_digit()).count();
            (digits > 0 && after_prefix[digits..].starts_with("__"))
                .then_some(PLACEHOLDER_PREFIX.len() + digits + 2)
        });
        if let Some(len) = placeholder.filter(|&len| len <= CHUNK_CHAR_LIMIT) {
            if count + len > CHUNK_CHAR_LIMIT {
                chunks.push(text[chunk_start..pos].to_string());
                chunk_start = pos;
                count = 0;
            }
            pos += len;
            count += len;
        } else {
            pos += ch.len_utf8();
            count += 1;
        }

        let natural = placeholder.is_none()
            && matches!(ch, '.' | '。' | '!' | '！' | '?' | '？' | '\n' | ' ');
        if count == CHUNK_CHAR_LIMIT || (count >= SOFT_LIMIT && natural) {
            chunks.push(text[chunk_start..pos].to_string());
            chunk_start = pos;
            count = 0;
        }
    }
    if chunk_start < text.len() {
        chunks.push(text[chunk_start..].to_string());
    }
    chunks
}

/// 解析 clients5.google.com/translate_a/t 的 JSON 响应（支持单段与多段数组）
fn parse_clients5_response(v: &serde_json::Value, expected_len: usize) -> Result<Vec<String>, String> {
    let Some(arr) = v.as_array() else {
        return Err("clients5 响应非数组格式".to_string());
    };
    if arr.len() != expected_len {
        return Err(format!(
            "clients5 响应段落数不匹配（期望 {expected_len}，实际 {}）",
            arr.len()
        ));
    }
    let mut out = Vec::with_capacity(expected_len);
    for item in arr {
        let translated = if let Some(s) = item.as_str() {
            s.to_string()
        } else if let Some(pair) = item.as_array() {
            pair.first()
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string()
        } else {
            String::new()
        };
        if translated.trim().is_empty() {
            return Err("clients5 返回了空译文".to_string());
        }
        out.push(translated);
    }
    Ok(out)
}

/// 解析 translate_a/single 的嵌套数组响应
fn parse_single_response(v: &serde_json::Value) -> Result<String, String> {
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

fn post_form_json(
    agents: &[ureq::Agent],
    endpoint_name: &str,
    url: &str,
    ua: &str,
    form_body: &str,
) -> Result<serde_json::Value, EndpointError> {
    let mut last_err: Option<EndpointError> = None;
    for (idx, agent) in agents.iter().enumerate() {
        let resp = agent
            .post(url)
            .set("User-Agent", ua)
            .set("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8")
            .send_string(form_body);
        match resp {
            Ok(ok_resp) => {
                return ok_resp
                    .into_json()
                    .map_err(|e| EndpointError::other(format!("{endpoint_name} 解析响应失败: {e}")));
            }
            Err(e) => {
                let ep_err = EndpointError::from_ureq(endpoint_name, e);
                let can_try_next_agent = ep_err.transport_failed && idx + 1 < agents.len();
                last_err = Some(ep_err);
                if can_try_next_agent {
                    continue;
                }
                break;
            }
        }
    }
    Err(last_err.unwrap_or_else(|| EndpointError::other("翻译请求未执行")))
}

/// 端点 1（主通道）：clients5.google.com/translate_a/t，原生支持一次 POST 批量翻译多个段落
fn translate_batch_clients5(
    chunks: &[String],
    agents: &[ureq::Agent],
) -> Result<Vec<String>, EndpointError> {
    const ID: &str = "clients5_dict";
    let mut body = String::new();
    for (idx, ch) in chunks.iter().enumerate() {
        if idx > 0 {
            body.push('&');
        }
        body.push_str("q=");
        body.push_str(&url_encode(ch));
    }
    let url = "https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl=auto&tl=zh-CN";
    let json = post_form_json(agents, ID, url, BROWSER_UA, &body)?;
    parse_clients5_response(&json, chunks.len()).map_err(EndpointError::other)
}

#[derive(Clone, Copy)]
struct SingleEndpoint {
    id: &'static str,
    url: &'static str,
    ua: &'static str,
}

const SINGLE_ENDPOINTS: [SingleEndpoint; 3] = [
    SingleEndpoint {
        id: "googleapis_dict",
        url: "https://translate.googleapis.com/translate_a/single?client=dict-chrome-ex&sl=auto&tl=zh-CN&dt=t",
        ua: BROWSER_UA,
    },
    SingleEndpoint {
        id: "google_at",
        url: "https://translate.google.com/translate_a/single?client=at&sl=auto&tl=zh-CN&dt=t",
        ua: ANDROID_TRANSLATE_UA,
    },
    SingleEndpoint {
        id: "googleapis_gtx",
        url: "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=zh-CN&dt=t",
        ua: BROWSER_UA,
    },
];

/// 单片多端点自动降级翻译（优先跳过处于限流冷却中的端点；若全部冷却则兜底探测）
fn translate_chunk_with_fallback(chunk: &str, agents: &[ureq::Agent]) -> Result<String, String> {
    let mut last_err = String::from("所有翻译端点均不可用");
    let form_body = format!("q={}", url_encode(chunk));

    // 先尝试所有未处于冷却的端点，最后再按顺序兜底尝试冷却中的端点
    let mut order: Vec<(&'static str, Option<SingleEndpoint>)> = Vec::with_capacity(4);
    let mut cooling: Vec<(&'static str, Option<SingleEndpoint>)> = Vec::with_capacity(4);

    if is_endpoint_cooling_down("clients5_dict") {
        cooling.push(("clients5_dict", None));
    } else {
        order.push(("clients5_dict", None));
    }
    for ep in SINGLE_ENDPOINTS {
        if is_endpoint_cooling_down(ep.id) {
            cooling.push((ep.id, Some(ep)));
        } else {
            order.push((ep.id, Some(ep)));
        }
    }
    // 只有当所有非冷却端点全部失败时，才尝试首个冷却端点作为恢复探测（避免全量撞墙）
    if let Some(probe) = cooling.into_iter().next() {
        order.push(probe);
    }

    for (id, single_opt) in order {
        let res = match single_opt {
            None => translate_batch_clients5(&[chunk.to_string()], agents)
                .map(|mut v| v.pop().unwrap_or_default()),
            Some(ep) => post_form_json(agents, ep.id, ep.url, ep.ua, &form_body)
                .and_then(|json| parse_single_response(&json).map_err(EndpointError::other)),
        };
        match res {
            Ok(zh) if !zh.trim().is_empty() => {
                clear_endpoint_cooldown(id);
                return Ok(zh);
            }
            Ok(_) => {
                last_err = format!("{id} 返回空译文");
            }
            Err(err) => {
                if err.rate_limited {
                    mark_endpoint_cooldown(id, RATE_LIMIT_COOLDOWN_SECS);
                }
                last_err = err.message;
            }
        }
    }

    Err(last_err)
}

fn cache_get(sig: &str) -> Option<String> {
    translation_cache()
        .lock()
        .ok()
        .and_then(|guard| guard.get(sig).cloned())
}

fn cache_put(sig: &str, zh: &str) {
    if let Ok(mut guard) = translation_cache().lock() {
        if guard.len() > 2400 {
            guard.clear();
        }
        guard.insert(sig.to_string(), zh.to_string());
    }
}

/// 将单条思考文本翻译为简体中文（带内存缓存、代码标识符保护、多端点自动降级与代理适配）
pub fn translate_thought_to_zh_with_proxy(
    sig: &str,
    raw_text: &str,
    proxy_url: Option<&str>,
) -> Result<String, String> {
    if let Some(hit) = cache_get(sig) {
        return Ok(hit);
    }
    let trimmed = raw_text.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }

    let agents = build_candidate_agents(proxy_url);
    let (protected, code_tokens) = protect_inline_code(trimmed);
    let chunks = split_into_chunks(&protected);

    let mut translated_parts = Vec::with_capacity(chunks.len());
    for ch in chunks {
        let part = translate_chunk_with_fallback(&ch, &agents)?;
        translated_parts.push(part);
    }

    let merged = restore_inline_code(translated_parts.join("\n\n"), &code_tokens);
    cache_put(sig, &merged);
    Ok(merged)
}

/// 兼容旧签名：默认直连翻译单条思考文本
#[allow(dead_code)]
pub fn translate_thought_to_zh(sig: &str, raw_text: &str) -> Result<String, String> {
    translate_thought_to_zh_with_proxy(sig, raw_text, None)
}

struct PreparedItem {
    sig: String,
    protected: String,
    tokens: Vec<String>,
    char_len: usize,
}

/// 批量翻译页面待译思考段落：优先合并为单次 clients5 批量请求，大幅降低请求频次与 429 概率；失败时自动切换备用端点
pub fn translate_thoughts_batch(
    items: &[(String, String)],
    proxy_url: Option<&str>,
) -> BatchTranslateResult {
    let mut out = BatchTranslateResult::default();
    if items.is_empty() {
        return out;
    }

    let mut short_items: Vec<PreparedItem> = Vec::new();
    let mut long_items: Vec<(String, String)> = Vec::new();

    for (sig, raw_text) in items {
        if sig.is_empty() {
            continue;
        }
        if let Some(hit) = cache_get(sig) {
            out.translations.insert(sig.clone(), hit);
            continue;
        }
        let trimmed = raw_text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (protected, tokens) = protect_inline_code(trimmed);
        let char_len = protected.chars().count();
        if char_len <= CHUNK_CHAR_LIMIT {
            short_items.push(PreparedItem {
                sig: sig.clone(),
                protected,
                tokens,
                char_len,
            });
        } else {
            long_items.push((sig.clone(), trimmed.to_string()));
        }
    }

    let agents = build_candidate_agents(proxy_url);

    // 1. 短段落优先按总长度分组，通过 clients5 一次 POST 批量翻译
    let mut fallback_shorts: Vec<PreparedItem> = Vec::new();
    if !short_items.is_empty() && !is_endpoint_cooling_down("clients5_dict") {
        let mut cursor = 0;
        let mut batch_failed = false;
        while cursor < short_items.len() {
            if batch_failed {
                break;
            }
            let start = cursor;
            let mut sum_chars = 0usize;
            while cursor < short_items.len() {
                let next_len = short_items[cursor].char_len;
                if cursor > start && sum_chars + next_len > BATCH_CHAR_LIMIT {
                    break;
                }
                sum_chars += next_len;
                cursor += 1;
            }
            let slice = &short_items[start..cursor];
            let texts: Vec<String> = slice.iter().map(|it| it.protected.clone()).collect();
            match translate_batch_clients5(&texts, &agents) {
                Ok(translated) => {
                    clear_endpoint_cooldown("clients5_dict");
                    for (item, raw_zh) in slice.iter().zip(translated.into_iter()) {
                        let zh = restore_inline_code(raw_zh, &item.tokens);
                        cache_put(&item.sig, &zh);
                        out.translations.insert(item.sig.clone(), zh);
                    }
                }
                Err(err) => {
                    if err.rate_limited {
                        mark_endpoint_cooldown("clients5_dict", RATE_LIMIT_COOLDOWN_SECS);
                    }
                    // 当前分组及后续分组统一降级至多端点单段通道
                    batch_failed = true;
                    cursor = start;
                }
            }
        }
        if batch_failed {
            fallback_shorts.extend(short_items.into_iter().skip(cursor));
        }
    } else {
        fallback_shorts = short_items;
    }

    // 2. 降级短段落逐个走多端点 fallback（googleapis_dict -> google_at -> googleapis_gtx）
    for item in fallback_shorts {
        match translate_chunk_with_fallback(&item.protected, &agents) {
            Ok(raw_zh) => {
                let zh = restore_inline_code(raw_zh, &item.tokens);
                cache_put(&item.sig, &zh);
                out.translations.insert(item.sig, zh);
            }
            Err(err) => {
                out.errors.insert(item.sig, err);
            }
        }
    }

    // 3. 超长段落走切片 + 多端点 fallback
    for (sig, trimmed) in long_items {
        match translate_thought_to_zh_with_proxy(&sig, &trimmed, proxy_url) {
            Ok(zh) => {
                out.translations.insert(sig, zh);
            }
            Err(err) => {
                out.errors.insert(sig, err);
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_protect_and_restore_inline_code_variants() {
        let raw = "Check `syncComposerStageRoot` and `cdp.rs` carefully.";
        let (protected, tokens) = protect_inline_code(raw);
        assert_eq!(protected, "Check __AGYCODE0__ and __AGYCODE1__ carefully.");
        assert_eq!(tokens, vec!["`syncComposerStageRoot`", "`cdp.rs`"]);

        let simulated_zh = "仔细检查 __AGYCODE 0__ 和 __agycode1__。".to_string();
        let restored = restore_inline_code(simulated_zh, &tokens);
        assert_eq!(restored, "仔细检查 `syncComposerStageRoot` 和 `cdp.rs`。");
    }

    #[test]
    fn test_parse_clients5_response_single_and_batch() {
        let single = json!([["你好世界。", "en"]]);
        assert_eq!(
            parse_clients5_response(&single, 1).unwrap(),
            vec!["你好世界。".to_string()]
        );

        let batch = json!([["第一段。", "en"], ["第二段。", "en"]]);
        assert_eq!(
            parse_clients5_response(&batch, 2).unwrap(),
            vec!["第一段。".to_string(), "第二段。".to_string()]
        );

        let plain_arr = json!(["纯文本译文"]);
        assert_eq!(
            parse_clients5_response(&plain_arr, 1).unwrap(),
            vec!["纯文本译文".to_string()]
        );

        assert!(parse_clients5_response(&batch, 3).is_err());
    }

    #[test]
    fn test_parse_single_response() {
        let resp = json!([
            [
                ["第一句。", "First sentence.", null, null, 3],
                ["第二句。", "Second sentence.", null, null, 3]
            ],
            null,
            "en"
        ]);
        assert_eq!(parse_single_response(&resp).unwrap(), "第一句。第二句。");
    }

    #[test]
    fn test_split_into_chunks_respects_limit() {
        let long_para = "word ".repeat(400); // 2000 chars
        let chunks = split_into_chunks(&long_para);
        assert!(chunks.len() >= 2);
        for c in &chunks {
            assert!(c.chars().count() <= CHUNK_CHAR_LIMIT);
        }
    }
    #[test]
    fn split_handles_long_url_and_chinese_punctuation() {
        let url = format!("https://localhost/{}", "x".repeat(4_500));
        let chunks = split_into_chunks(&url);
        assert_eq!(chunks.concat(), url);
        assert!(chunks.iter().all(|chunk| chunk.chars().count() <= CHUNK_CHAR_LIMIT));

        let sentence = format!("{}。", "测".repeat(149));
        let paragraph = sentence.repeat(20);
        let chunks = split_into_chunks(&paragraph);
        assert_eq!(chunks.concat(), paragraph);
        assert!(chunks.iter().all(|chunk| chunk.ends_with('。') && chunk.chars().count() <= CHUNK_CHAR_LIMIT));
    }

    #[test]
    fn split_preserves_inline_code_at_hard_boundary() {
        let prefix = "字".repeat(CHUNK_CHAR_LIMIT - 4);
        let sample = format!("{prefix}__AGYCODE0__完");
        let chunks = split_into_chunks(&sample);
        assert_eq!(chunks, [prefix, "__AGYCODE0__完".to_string()]);
    }

}

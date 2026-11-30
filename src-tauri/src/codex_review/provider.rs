use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use tauri::Url;

pub(super) fn normalize_url(input: &str) -> ReviewResult<String> {
    let u = Url::parse(input.trim()).map_err(|_| ReviewDiagnostic::new("apiUrl"))?;
    let local = matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !(u.scheme() == "https" || (u.scheme() == "http" && local))
        || !u.has_host()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return Err(ReviewDiagnostic::new("apiUrl"));
    }
    Ok(u.as_str().trim_end_matches('/').to_owned())
}

#[cfg(windows)]
fn saved_key(config: &JsonObject, url: &str) -> ReviewResult<String> {
    if config.get("apiBaseUrl").and_then(Value::as_str) != Some(url) {
        return Err(ReviewDiagnostic::new("apiKey"));
    }
    let bad = || ReviewDiagnostic::new("apiKey");
    let cipher = STANDARD
        .decode(
            config
                .get("apiCredential")
                .and_then(Value::as_str)
                .ok_or_else(bad)?,
        )
        .map_err(|_| bad())?;
    let bytes = crate::accounts::win_cred::dpapi_decrypt(&cipher).map_err(|_| bad())?;
    let (bound_url, key): (String, String) = serde_json::from_slice(&bytes).map_err(|_| bad())?;
    if bound_url != url {
        return Err(bad());
    }
    Ok(key)
}

pub(super) fn apply_connection(
    config: &mut JsonObject,
    changes: &mut JsonObject,
) -> ReviewResult<()> {
    let key = changes.remove("apiKey");
    if !changes.contains_key("apiBaseUrl") && key.is_none() {
        return Ok(());
    }
    let url = changes
        .get("apiBaseUrl")
        .or_else(|| config.get("apiBaseUrl"))
        .and_then(Value::as_str);
    let Some(raw) = url else {
        config.remove("apiCredential");
        return Ok(());
    };
    let url = normalize_url(raw)?;
    #[cfg(windows)]
    {
        if let Some(key) = key
            .as_ref()
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let payload =
                serde_json::to_vec(&(&url, key)).map_err(|_| ReviewDiagnostic::new("apiKey"))?;
            let cipher = crate::accounts::win_cred::dpapi_encrypt(&payload)
                .map_err(|_| ReviewDiagnostic::new("apiKey"))?;
            config.insert("apiCredential".into(), Value::from(STANDARD.encode(cipher)));
        } else {
            saved_key(config, &url)?;
        }
        Ok(())
    }
    #[cfg(not(windows))]
    Err(ReviewDiagnostic::new("healthPlatform"))
}

#[tauri::command]
pub(crate) async fn fetch_codex_models(
    base_url: String,
    api_key: String,
) -> ReviewResult<Vec<String>> {
    blocking(move || {
        let url = normalize_url(&base_url)?;
        let mut key = api_key.trim().to_owned();
        if key.is_empty() {
            #[cfg(windows)]
            if let ConfigFile::Valid { object, .. } =
                read_config(&state_dir()?.join("config.json"))?
            {
                key = saved_key(&object, &url)?;
            }
            if key.is_empty() {
                return Err(ReviewDiagnostic::new("apiKey"));
            }
        }
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(15))
            .build();
        let response = agent
            .get(&format!("{url}/models"))
            .set("Authorization", &format!("Bearer {key}"))
            .set("Accept", "application/json")
            .call()
            .map_err(|err| match err {
                ureq::Error::Status(status, _) => {
                    ReviewDiagnostic::detail("apiFetch", format!("HTTP {status}"))
                }
                _ => ReviewDiagnostic::new("apiFetch"),
            })?;
        let mut buf = Vec::new();
        response
            .into_reader()
            .take(CONFIG_LIMIT + 1)
            .read_to_end(&mut buf)
            .map_err(|_| ReviewDiagnostic::new("apiFetch"))?;
        if buf.len() as u64 > CONFIG_LIMIT {
            return Err(ReviewDiagnostic::new("apiCatalog"));
        }
        #[derive(Deserialize)]
        struct Model {
            id: String,
        }
        #[derive(Deserialize)]
        struct Catalog {
            data: Vec<Model>,
        }
        let data = serde_json::from_slice::<Catalog>(&buf)
            .map_err(|_| ReviewDiagnostic::new("apiCatalog"))?;
        let mut ids: Vec<_> = data
            .data
            .into_iter()
            .map(|m| m.id)
            .filter(|id| !id.trim().is_empty())
            .collect();
        ids.sort();
        ids.dedup();
        Ok(ids)
    })
    .await
}

use super::{decode_frames, valid_model, Model, Request, SearchMode, Update};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::ipc::Channel;
use windows_sys::Win32::Foundation::{GetLastError, ERROR_NOT_FOUND};
use windows_sys::Win32::Security::Credentials::{
    CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
    CRED_TYPE_GENERIC,
};

const CATALOG_URL: &str = "https://models.dev/api.json";
const CATALOG_TTL: u64 = 86_400;
const TIMEOUT: u64 = 180;

/// Providers whose catalog entry has no explicit base URL but exposes an
/// OpenAI-compatible endpoint at a well-known address.
fn builtin_base(id: &str) -> Option<&'static str> {
    match id {
        "openai" => Some("https://api.openai.com/v1"),
        "groq" => Some("https://api.groq.com/openai/v1"),
        "mistral" => Some("https://api.mistral.ai/v1"),
        "xai" => Some("https://api.x.ai/v1"),
        "cerebras" => Some("https://api.cerebras.ai/v1"),
        "togetherai" => Some("https://api.together.xyz/v1"),
        "deepinfra" => Some("https://api.deepinfra.com/v1/openai"),
        "perplexity" => Some("https://api.perplexity.ai"),
        "cohere" => Some("https://api.cohere.ai/compatibility/v1"),
        "google" => Some("https://generativelanguage.googleapis.com/v1beta/openai"),
        "anthropic" => Some("https://api.anthropic.com/v1"),
        _ => None,
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct CatalogModel {
    id: String,
    name: String,
    #[serde(default)]
    reasoning: bool,
    #[serde(default)]
    vision: bool,
    #[serde(default)]
    context: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct CatalogProvider {
    id: String,
    name: String,
    api: String,
    #[serde(default)]
    env: Option<String>,
    #[serde(default)]
    key_required: bool,
    models: Vec<CatalogModel>,
}

/// Provider summary sent to the webview; model rows come from `models`.
#[derive(Serialize, Clone)]
pub struct CatalogInfo {
    id: String,
    name: String,
    api: String,
    env: Option<String>,
    key_required: bool,
}

#[derive(Serialize, Deserialize, Default)]
struct CatalogFile {
    fetched: u64,
    providers: Vec<CatalogProvider>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct ProviderConfig {
    base: String,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct ApiConfig {
    #[serde(default)]
    providers: BTreeMap<String, ProviderConfig>,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn data_dir() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| super::home().join("AppData/Local"))
        .join("Pirilti")
}

fn local_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]")
}

fn is_local(base: &str) -> bool {
    reqwest::Url::parse(base)
        .ok()
        .and_then(|u| u.host_str().map(local_host))
        .unwrap_or(false)
}

fn text_list(v: &Value) -> Vec<&str> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

/// Keeps only text-capable models of OpenAI-compatible providers.
fn trim(root: &Value) -> Vec<CatalogProvider> {
    let mut providers = Vec::new();
    let Some(map) = root.as_object() else {
        return providers;
    };
    for (key, p) in map {
        let id = p["id"].as_str().filter(|s| !s.is_empty()).unwrap_or(key);
        let npm = p["npm"].as_str().unwrap_or("");
        let base = p["api"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| builtin_base(id).map(str::to_owned));
        let compatible = matches!(
            npm,
            "@ai-sdk/openai-compatible" | "@ai-sdk/openai" | "@openrouter/ai-sdk-provider"
        ) || builtin_base(id).is_some();
        let Some(api) = base.filter(|b| valid_base(b)) else {
            continue;
        };
        if !compatible || !valid_provider(id) {
            continue;
        }
        let mut models = Vec::new();
        for m in p["models"].as_object().into_iter().flatten().map(|(_, m)| m) {
            let input = text_list(&m["modalities"]["input"]);
            let output = text_list(&m["modalities"]["output"]);
            if !output.contains(&"text") || !input.contains(&"text") {
                continue;
            }
            let Some(mid) = m["id"].as_str().filter(|s| valid_model(s)) else {
                continue;
            };
            models.push(CatalogModel {
                id: mid.to_owned(),
                name: m["name"].as_str().unwrap_or(mid).to_owned(),
                reasoning: m["reasoning"] == true,
                vision: input.contains(&"image"),
                context: m["limit"]["context"].as_u64(),
            });
        }
        if models.is_empty() {
            continue;
        }
        models.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        providers.push(CatalogProvider {
            id: id.to_owned(),
            name: p["name"].as_str().unwrap_or(id).to_owned(),
            key_required: !is_local(&api),
            env: p["env"]
                .as_array()
                .into_iter()
                .flatten()
                .find_map(Value::as_str)
                .map(str::to_owned),
            api,
            models,
        });
    }
    providers.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    providers
}

fn fetch_catalog() -> Result<Vec<CatalogProvider>, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "@error".to_string())?;
    runtime.block_on(async {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(40))
            .user_agent(concat!("pirilti/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| "@error".to_string())?;
        let response = client
            .get(CATALOG_URL)
            .send()
            .await
            .map_err(|_| "@error".to_string())?;
        if !response.status().is_success() {
            return Err("@error".into());
        }
        let root: Value = response.json().await.map_err(|_| "@error".to_string())?;
        let providers = trim(&root);
        if providers.is_empty() {
            return Err("@error".into());
        }
        Ok(providers)
    })
}

/// Returns the trimmed models.dev catalog, refreshing it at most once a day.
/// Falls back to the last saved copy when the network is unavailable.
pub(super) fn catalog(refresh: bool) -> Vec<CatalogProvider> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let file = data_dir().join("catalog.json");
    let cached: Option<CatalogFile> = fs::read(&file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    if !refresh {
        if let Some(current) = &cached {
            if !current.providers.is_empty()
                && now_secs().saturating_sub(current.fetched) < CATALOG_TTL
            {
                return current.providers.clone();
            }
        }
    }
    match fetch_catalog() {
        Ok(providers) => {
            let _ = fs::create_dir_all(data_dir());
            let doc = CatalogFile {
                fetched: now_secs(),
                providers: providers.clone(),
            };
            if let Ok(bytes) = serde_json::to_vec(&doc) {
                let _ = fs::write(&file, bytes);
            }
            providers
        }
        Err(_) => cached.map(|c| c.providers).unwrap_or_default(),
    }
}

fn valid_provider(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.".contains(c))
}

fn valid_base(s: &str) -> bool {
    s.len() <= 300
        && !s.chars().any(|c| c.is_control() || c.is_whitespace())
        && reqwest::Url::parse(s)
            .map(|u| {
                let host = u.host_str().unwrap_or_default();
                let secure = u.scheme() == "https" || (u.scheme() == "http" && local_host(host));
                secure
                    && !host.is_empty()
                    && u.username().is_empty()
                    && u.password().is_none()
            })
            .unwrap_or(false)
}

fn read_config() -> ApiConfig {
    fs::read(data_dir().join("api.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Writes the config next to the real file so the rename is the commit point.
fn write_config_temp(config: &ApiConfig) -> Result<PathBuf, String> {
    fs::create_dir_all(data_dir()).map_err(|_| "@error".to_string())?;
    let bytes = serde_json::to_vec(config).map_err(|_| "@error".to_string())?;
    let temp = data_dir().join("api.json.tmp");
    fs::write(&temp, bytes).map_err(|_| "@error".to_string())?;
    Ok(temp)
}

fn commit_config(temp: &Path) -> Result<(), String> {
    fs::rename(temp, data_dir().join("api.json")).map_err(|_| "@error".to_string())
}

/// A stored key is bound to the endpoint it was confirmed for.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct StoredKey {
    base: String,
    key: String,
}

fn parse_blob(bytes: &[u8]) -> Option<StoredKey> {
    let text = String::from_utf8(bytes.to_vec()).ok()?;
    let stored: StoredKey = serde_json::from_str(text.trim_end_matches('\0')).ok()?;
    (valid_base(&stored.base) && !stored.key.is_empty() && stored.key.len() <= 500)
        .then_some(stored)
}

/// Returns the key only when it belongs to this exact endpoint.
fn key_for_endpoint(stored: Option<StoredKey>, base: &str) -> Result<String, &'static str> {
    match stored {
        Some(stored) => {
            if stored.base.trim_end_matches('/') == base.trim_end_matches('/') {
                Ok(stored.key)
            } else {
                Err("@apiKeyMismatch")
            }
        }
        None if is_local(base) => Ok(String::new()),
        None => Err("@apiKeyMissing"),
    }
}

fn restore_key(provider: &str, previous: Option<&StoredKey>) {
    match previous {
        Some(stored) => {
            let _ = key_write(provider, &stored.base, &stored.key);
        }
        None => {
            let _ = key_delete(provider);
        }
    }
}

/// Provider ids the user has configured.
pub(super) fn configured() -> Vec<String> {
    read_config().providers.into_keys().collect()
}

fn target(provider: &str) -> Vec<u16> {
    format!("pirilti:api:{provider}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

fn key_write(provider: &str, base: &str, key: &str) -> Result<(), String> {
    let mut name = target(provider);
    let stored = StoredKey {
        base: base.to_owned(),
        key: key.to_owned(),
    };
    let mut blob = serde_json::to_vec(&stored).map_err(|_| "@error".to_string())?;
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: name.as_mut_ptr(),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    let ok = unsafe { CredWriteW(&cred, 0) };
    if ok == 0 {
        return Err("@error".into());
    }
    Ok(())
}

fn key_read(provider: &str) -> Option<StoredKey> {
    let name = target(provider);
    let mut ptr: *mut CREDENTIALW = std::ptr::null_mut();
    let ok = unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) };
    if ok == 0 || ptr.is_null() {
        return None;
    }
    let cred = unsafe { &*ptr };
    let value = if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
        None
    } else {
        let bytes = unsafe {
            std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
        };
        parse_blob(bytes)
    };
    unsafe { CredFree(ptr as *const _) };
    value
}

fn key_delete(provider: &str) -> Result<(), String> {
    let name = target(provider);
    if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } != 0 {
        return Ok(());
    }
    // A missing credential already counts as removed.
    if unsafe { GetLastError() } == ERROR_NOT_FOUND {
        Ok(())
    } else {
        Err("@error".into())
    }
}

#[tauri::command]
pub async fn api_catalog(refresh: bool) -> Vec<CatalogInfo> {
    tauri::async_runtime::spawn_blocking(move || {
        catalog(refresh)
            .into_iter()
            .map(|p| CatalogInfo {
                id: p.id,
                name: p.name,
                api: p.api,
                env: p.env,
                key_required: p.key_required,
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

fn store_key(provider: &str, key: &str, base: &str) -> Result<(), String> {
    if !valid_provider(provider) {
        return Err("@error".into());
    }
    let key = key.trim().to_owned();
    if key.len() > 500 || key.chars().any(char::is_control) {
        return Err("@error".into());
    }
    let base = base.trim().trim_end_matches('/').to_owned();
    if !valid_base(&base) {
        return Err("@apiBase".into());
    }
    let list = catalog(false);
    if !list.iter().any(|p| p.id == provider) {
        return Err("@error".into());
    }
    let mut config = read_config();
    let existing = config.providers.get(provider).map(|c| c.base.clone());
    if key.is_empty() {
        match &existing {
            // Changing the endpoint requires entering the key again, so a stored
            // key is never silently reused for a different server.
            Some(stored) if *stored != base => return Err("@apiKeyMissing".into()),
            Some(_) => {}
            None if !is_local(&base) => return Err("@apiKeyMissing".into()),
            None => {}
        }
    }
    // Pin the confirmed endpoint so a later catalog change never redirects the key.
    config
        .providers
        .insert(provider.to_owned(), ProviderConfig { base: base.clone() });
    let previous = key_read(provider);
    let temp = write_config_temp(&config)?;
    if !key.is_empty() {
        if key_write(provider, &base, &key).is_err() {
            let _ = fs::remove_file(&temp);
            return Err("@error".into());
        }
    }
    if commit_config(&temp).is_err() {
        let _ = fs::remove_file(&temp);
        // Never leave a new key paired with the previous endpoint.
        restore_key(provider, previous.as_ref());
        return Err("@error".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn api_set_key(provider: String, key: String, base: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || store_key(&provider, &key, &base))
        .await
        .map_err(|_| "@error".to_string())?
}

#[tauri::command]
pub fn api_base(provider: String) -> Option<String> {
    if !valid_provider(&provider) {
        return None;
    }
    read_config()
        .providers
        .get(&provider)
        .map(|c| c.base.clone())
}

fn remove_key(provider: &str) -> Result<(), String> {
    if !valid_provider(provider) {
        return Err("@error".into());
    }
    let previous = key_read(provider);
    let mut config = read_config();
    config.providers.remove(provider);
    let temp = write_config_temp(&config)?;
    if let Err(error) = key_delete(provider) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    if commit_config(&temp).is_err() {
        let _ = fs::remove_file(&temp);
        restore_key(provider, previous.as_ref());
        return Err("@error".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn api_remove_key(provider: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || remove_key(&provider))
        .await
        .map_err(|_| "@error".to_string())?
}

pub(super) fn models(provider: &str) -> Vec<Model> {
    let list = catalog(false);
    let Some(entry) = list.iter().find(|p| p.id == provider) else {
        return vec![];
    };
    entry
        .models
        .iter()
        .map(|m| Model {
            id: m.id.clone(),
            label: m.name.clone(),
            levels: if m.reasoning {
                ["low", "medium", "high"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect()
            } else {
                vec![]
            },
            default_effort: None,
            vision: m.vision,
        })
        .collect()
}

pub(super) fn default_model(provider: &str) -> Option<String> {
    let list = catalog(false);
    list.iter()
        .find(|p| p.id == provider)?
        .models
        .first()
        .map(|m| m.name.clone())
}

fn short(text: &str) -> String {
    text.chars().take(260).collect()
}

fn completion_text(v: &Value) -> Option<String> {
    let content = &v["choices"][0]["message"]["content"];
    if let Some(text) = content.as_str() {
        return Some(text.to_owned());
    }
    let parts: Vec<&str> = content
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part["text"].as_str())
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(""))
    }
}

fn api_error(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v["error"]["message"]
                .as_str()
                .or_else(|| v["message"].as_str())
                .or_else(|| v["error"].as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| body.trim().to_owned());
    let detail = short(&detail);
    if matches!(status, 401 | 403) {
        format!("@apiKeyError {detail}")
    } else {
        format!("@error {detail}")
    }
}

enum Sse {
    Data { delta: Option<String>, finish: bool },
    Done,
    Error(String),
    Skip,
}

/// Parses one SSE line of an OpenAI-compatible chat completion stream.
fn sse_event(line: &str) -> Sse {
    let Some(data) = line.trim().strip_prefix("data:") else {
        return Sse::Skip;
    };
    let data = data.trim();
    if data == "[DONE]" {
        return Sse::Done;
    }
    let Ok(v) = serde_json::from_str::<Value>(data) else {
        return Sse::Skip;
    };
    if let Some(message) = v["error"]["message"].as_str() {
        return Sse::Error(format!("@error {}", short(message)));
    }
    let choice = &v["choices"][0];
    Sse::Data {
        delta: choice["delta"]["content"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        finish: choice["finish_reason"].is_string(),
    }
}

pub(super) fn ask(
    req: Request,
    flag: Arc<AtomicBool>,
    output: Channel<Update>,
) -> Result<String, String> {
    ask_with_timeout(req, flag, output, Duration::from_secs(TIMEOUT))
}

fn ask_with_timeout(
    req: Request,
    flag: Arc<AtomicBool>,
    output: Channel<Update>,
    timeout: Duration,
) -> Result<String, String> {
    let provider = req.provider.as_str();
    let list = catalog(false);
    let entry = list.iter().find(|p| p.id == provider).ok_or("@error")?;
    let model = if req.model.trim().is_empty() {
        entry
            .models
            .first()
            .map(|m| m.id.clone())
            .ok_or("@error")?
    } else {
        req.model.trim().to_owned()
    };
    if !valid_model(&model) {
        return Err("@error".into());
    }
    let vision = entry
        .models
        .iter()
        .find(|m| m.id == model)
        .is_some_and(|m| m.vision);
    let frames = decode_frames(&req.images)?;
    if !frames.is_empty() && !vision {
        return Err("@noVision".into());
    }
    // Always use the endpoint confirmed when the provider was added; the
    // catalog is never consulted for the address a stored key is sent to.
    let base = read_config()
        .providers
        .get(provider)
        .map(|c| c.base.trim_end_matches('/').to_owned())
        .filter(|b| valid_base(b))
        .ok_or_else(|| "@error".to_string())?;
    let key = key_for_endpoint(key_read(provider), &base).map_err(str::to_owned)?;
    let prompt = SearchMode::Off.prompt(provider, &req.prompt, req.name.as_deref());
    let content = if frames.is_empty() {
        json!(prompt)
    } else {
        use base64::Engine as _;
        let mut parts = vec![json!({"type":"text","text":prompt})];
        for (bytes, ext) in &frames {
            let mime = if *ext == "png" {
                "image/png"
            } else {
                "image/jpeg"
            };
            let data = base64::engine::general_purpose::STANDARD.encode(bytes);
            parts.push(json!({
                "type":"image_url",
                "image_url":{"url":format!("data:{mime};base64,{data}")}
            }));
        }
        Value::Array(parts)
    };
    let mut body = json!({
        "model": model,
        "stream": true,
        "messages": [{"role":"user","content":content}],
    });
    let effort = req
        .effort
        .as_deref()
        .filter(|s| matches!(*s, "low" | "medium" | "high"))
        .map(str::to_owned);
    if let Some(level) = &effort {
        body["reasoning_effort"] = json!(level);
    }
    let body_with = body.to_string();
    let body_plain = {
        let mut plain = body.clone();
        if let Some(map) = plain.as_object_mut() {
            map.remove("reasoning_effort");
        }
        plain.to_string()
    };
    let url = format!("{base}/chat/completions");
    let (tx, rx) = mpsc::channel::<Result<String, String>>();
    let cancel = flag.clone();
    thread::spawn(move || {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            let _ = tx.send(Err("@error".into()));
            return;
        };
        runtime.block_on(async move {
            async fn cancelled(flag: &AtomicBool) {
                loop {
                    if flag.load(Ordering::Acquire) {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
            async fn post(
                client: &reqwest::Client,
                url: &str,
                key: &str,
                body: String,
            ) -> Result<reqwest::Response, String> {
                let mut request = client
                    .post(url)
                    .header("Content-Type", "application/json")
                    .body(body);
                if !key.is_empty() {
                    request = request.bearer_auth(key);
                }
                request
                    .send()
                    .await
                    .map_err(|e| format!("@error {}", short(&e.to_string())))
            }
            if cancel.load(Ordering::Acquire) {
                return;
            }
            let Ok(client) = reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .build()
            else {
                let _ = tx.send(Err("@error".into()));
                return;
            };
            let mut response = tokio::select! {
                _ = cancelled(&cancel) => return,
                result = post(&client, &url, &key, body_with.clone()) => match result {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        return;
                    }
                }
            };
            // Some compatible servers reject reasoning_effort; retry once without it.
            if matches!(response.status().as_u16(), 400 | 422) && body_with != body_plain {
                response = tokio::select! {
                    _ = cancelled(&cancel) => return,
                    result = post(&client, &url, &key, body_plain.clone()) => match result {
                        Ok(r) => r,
                        Err(e) => {
                            let _ = tx.send(Err(e));
                            return;
                        }
                    }
                };
            }
            let status = response.status();
            if !status.is_success() {
                let text = tokio::select! {
                    _ = cancelled(&cancel) => return,
                    text = response.text() => text.unwrap_or_default(),
                };
                let _ = tx.send(Err(api_error(status.as_u16(), &text)));
                return;
            }
            let json_response = response
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.contains("application/json"));
            if json_response {
                let text = tokio::select! {
                    _ = cancelled(&cancel) => return,
                    text = response.text() => text.unwrap_or_default(),
                };
                match serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|v| completion_text(&v))
                {
                    Some(answer) if !answer.is_empty() => {
                        let _ = tx.send(Ok(answer));
                    }
                    _ => {
                        let _ = tx.send(Err(api_error(200, &text)));
                    }
                }
                return;
            }
            let mut finished = false;
            let mut buffer: Vec<u8> = Vec::new();
            loop {
                let chunk = tokio::select! {
                    _ = cancelled(&cancel) => return,
                    chunk = response.chunk() => chunk,
                };
                match chunk {
                    Ok(Some(bytes)) => {
                        buffer.extend_from_slice(&bytes);
                        while let Some(index) = buffer.iter().position(|&b| b == b'\n') {
                            let line: Vec<u8> = buffer.drain(..=index).collect();
                            let line = String::from_utf8_lossy(&line);
                            match sse_event(&line) {
                                Sse::Done => {
                                    finished = true;
                                    break;
                                }
                                Sse::Data { delta, finish } => {
                                    if let Some(delta) = delta {
                                        if tx.send(Ok(delta)).is_err() {
                                            return;
                                        }
                                    }
                                    if finish {
                                        finished = true;
                                    }
                                }
                                Sse::Error(error) => {
                                    let _ = tx.send(Err(error));
                                    return;
                                }
                                Sse::Skip => {}
                            }
                        }
                        if finished {
                            break;
                        }
                    }
                    Ok(None) => {
                        if !buffer.is_empty() {
                            let line = String::from_utf8_lossy(&buffer);
                            match sse_event(&line) {
                                Sse::Done => finished = true,
                                Sse::Data { delta, finish } => {
                                    if let Some(delta) = delta {
                                        let _ = tx.send(Ok(delta));
                                    }
                                    if finish {
                                        finished = true;
                                    }
                                }
                                Sse::Error(error) => {
                                    let _ = tx.send(Err(error));
                                    return;
                                }
                                Sse::Skip => {}
                            }
                        }
                        break;
                    }
                    Err(e) => {
                        if !cancel.load(Ordering::Acquire) {
                            let _ = tx.send(Err(format!("@error {}", short(&e.to_string()))));
                        }
                        return;
                    }
                }
            }
            if !finished && !cancel.load(Ordering::Acquire) {
                let _ = tx.send(Err("@error".into()));
            }
        });
    });
    let now = Instant::now();
    let mut answer = String::new();
    let mut last_send = Instant::now() - Duration::from_secs(1);
    let mut failure = None;
    loop {
        if flag.load(Ordering::Acquire) {
            return Err("@error".into());
        }
        if now.elapsed() >= timeout {
            // Signal the worker so it drops the response and closes the socket.
            flag.store(true, Ordering::Release);
            return Err("@timeout".into());
        }
        match rx.recv_timeout(Duration::from_millis(60)) {
            Ok(Ok(delta)) => {
                answer.push_str(&delta);
                if last_send.elapsed().as_millis() >= 40 {
                    let _ = output.send(Update::Answer(answer.clone()));
                    last_send = Instant::now();
                }
            }
            Ok(Err(error)) => {
                failure = Some(error);
                break;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => (),
        }
    }
    if let Some(error) = failure {
        return Err(error);
    }
    if answer.trim().is_empty() {
        return Err("@error".into());
    }
    Ok(answer.trim().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tests that point LOCALAPPDATA at a temporary folder must not overlap.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn trims_catalog_to_openai_compatible_text_models() {
        let root = json!({
            "demo": {
                "id": "demo",
                "name": "Demo",
                "api": "https://api.demo.test/v1",
                "npm": "@ai-sdk/openai-compatible",
                "env": ["DEMO_API_KEY"],
                "models": {
                    "demo-chat": {
                        "id": "demo-chat",
                        "name": "Demo Chat",
                        "reasoning": true,
                        "modalities": {"input": ["text", "image"], "output": ["text"]}
                    },
                    "demo-embed": {
                        "id": "demo-embed",
                        "modalities": {"input": ["text"], "output": ["embedding"]}
                    },
                    "demo-audio": {
                        "id": "demo-audio",
                        "modalities": {"input": ["audio"], "output": ["text"]}
                    }
                }
            },
            "openai": {
                "id": "openai",
                "name": "OpenAI",
                "npm": "@ai-sdk/openai",
                "env": ["OPENAI_API_KEY"],
                "models": {
                    "gpt-test": {
                        "id": "gpt-test",
                        "name": "GPT Test",
                        "reasoning": false,
                        "modalities": {"input": ["text"], "output": ["text"]}
                    }
                }
            },
            "local": {
                "id": "local",
                "name": "Local",
                "api": "http://127.0.0.1:1234/v1",
                "npm": "@ai-sdk/openai-compatible",
                "models": {
                    "local-model": {
                        "id": "local-model",
                        "modalities": {"input": ["text"], "output": ["text"]}
                    }
                }
            },
            "other": {
                "id": "other",
                "name": "Other",
                "api": "https://other.test/v1",
                "npm": "@ai-sdk/anthropic",
                "models": {
                    "claude": {
                        "id": "claude",
                        "modalities": {"input": ["text"], "output": ["text"]}
                    }
                }
            }
        });
        let list = trim(&root);
        let ids: Vec<&str> = list.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["demo", "local", "openai"]);
        let demo = list.iter().find(|p| p.id == "demo").unwrap();
        assert_eq!(demo.env.as_deref(), Some("DEMO_API_KEY"));
        assert!(demo.key_required);
        assert_eq!(demo.models.len(), 1);
        assert!(demo.models[0].reasoning);
        assert!(demo.models[0].vision);
        let openai = list.iter().find(|p| p.id == "openai").unwrap();
        assert_eq!(openai.api, "https://api.openai.com/v1");
        let local = list.iter().find(|p| p.id == "local").unwrap();
        assert!(!local.key_required);
    }

    #[test]
    #[ignore = "downloads the models.dev catalog"]
    fn local_catalog() {
        let list = catalog(true);
        println!("{} providers", list.len());
        assert!(list.len() > 100);
        assert!(list.iter().any(|p| p.id == "openrouter"));
        assert!(list
            .iter()
            .any(|p| p.id == "openai" && p.api == "https://api.openai.com/v1"));
        assert!(list.iter().all(|p| !p.models.is_empty()));
    }

    #[test]
    fn validates_inputs() {
        assert!(valid_provider("openai"));
        assert!(valid_provider("lmstudio"));
        assert!(!valid_provider("Bad/Id"));
        assert!(valid_base("https://api.example.test/v1"));
        assert!(valid_base("http://127.0.0.1:1234/v1"));
        assert!(valid_base("http://localhost:11434/v1"));
        assert!(!valid_base("http://api.example.test/v1"));
        assert!(!valid_base("ftp://example.test"));
        assert!(!valid_base("https://user:pass@example.test"));
        assert!(!valid_base("https://example.test/v 1"));
    }

    #[test]
    fn parses_sse_lines() {
        let line = "data: {\"choices\":[{\"delta\":{\"content\":\"Mer\"}}]}";
        assert!(matches!(sse_event(line), Sse::Data { delta: Some(d), finish: false } if d == "Mer"));
        assert!(matches!(
            sse_event("data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}"),
            Sse::Data { delta: None, finish: false }
        ));
        assert!(matches!(
            sse_event("data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}"),
            Sse::Data { delta: None, finish: true }
        ));
        assert!(matches!(sse_event("data: [DONE]"), Sse::Done));
        assert!(matches!(sse_event(": keep-alive"), Sse::Skip));
        assert!(matches!(
            sse_event("data: {\"error\":{\"message\":\"quota\"}}"),
            Sse::Error(e) if e == "@error quota"
        ));
    }

    fn read_request(stream: &mut std::net::TcpStream) -> String {
        use std::io::Read;
        let mut data = Vec::new();
        let mut chunk = [0u8; 4096];
        let mut expected = None;
        loop {
            let n = stream.read(&mut chunk).unwrap();
            if n == 0 {
                break;
            }
            data.extend_from_slice(&chunk[..n]);
            if expected.is_none() {
                if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&data[..pos]).to_lowercase();
                    let length = head
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    expected = Some(pos + 4 + length);
                }
            }
            if expected.is_some_and(|total| data.len() >= total) {
                break;
            }
        }
        String::from_utf8_lossy(&data).into_owned()
    }

    fn respond(stream: &mut std::net::TcpStream, status: &str, content_type: &str, body: &str) {
        use std::io::Write;
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).unwrap();
        stream.flush().unwrap();
    }

    fn mock_catalog(dir: &std::path::Path, port: u16) {
        let folder = dir.join("Pirilti");
        fs::create_dir_all(&folder).unwrap();
        let provider = json!({
            "id": "mock",
            "name": "Mock",
            "api": format!("http://127.0.0.1:{port}/v1"),
            "env": null,
            "key_required": false,
            "models": [{
                "id": "mock-model",
                "name": "Mock Model",
                "reasoning": true,
                "vision": true,
                "context": null
            }]
        });
        let doc = json!({"fetched": now_secs(), "providers": [provider]});
        fs::write(folder.join("catalog.json"), serde_json::to_vec(&doc).unwrap()).unwrap();
        let config = json!({"providers": {"mock": {"base": format!("http://127.0.0.1:{port}/v1")}}});
        fs::write(folder.join("api.json"), serde_json::to_vec(&config).unwrap()).unwrap();
    }

    fn mock_request(model: &str, effort: Option<&str>, images: Vec<String>) -> Request {
        Request {
            provider: "mock".into(),
            search: SearchMode::Off,
            name: None,
            model: model.into(),
            effort: effort.map(str::to_owned),
            prompt: "Merhaba".into(),
            images,
            id: 1,
        }
    }

    #[test]
    fn streams_answers_from_a_local_endpoint() {
        use std::net::TcpListener;
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);
            assert!(request.contains("\"stream\":true"));
            assert!(request.contains("\"model\":\"mock-model\""));
            assert!(!request.to_lowercase().contains("reasoning_effort"));
            respond(
                &mut stream,
                "200 OK",
                "text/event-stream",
                "data: {\"choices\":[{\"delta\":{\"content\":\"Mer\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"haba\"}}]}\n\ndata: [DONE]\n\n",
            );
        });
        let dir = tempfile::tempdir().unwrap();
        mock_catalog(dir.path(), port);
        env::set_var("LOCALAPPDATA", dir.path());
        let answer = ask(
            mock_request("mock-model", None, vec![]),
            Arc::default(),
            Channel::new(|_| Ok(())),
        )
        .unwrap();
        assert_eq!(answer, "Merhaba");
        server.join().unwrap();
    }

    #[test]
    fn retries_without_effort_and_sends_vision_parts() {
        use std::net::TcpListener;
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut first, _) = listener.accept().unwrap();
            let request = read_request(&mut first);
            assert!(request.contains("\"reasoning_effort\":\"high\""));
            respond(
                &mut first,
                "400 Bad Request",
                "application/json",
                "{\"error\":{\"message\":\"unsupported reasoning_effort\"}}",
            );
            let (mut second, _) = listener.accept().unwrap();
            let retry = read_request(&mut second);
            assert!(!retry.to_lowercase().contains("reasoning_effort"));
            assert!(retry.contains("image_url"));
            assert!(retry.contains("data:image/png;base64,"));
            respond(
                &mut second,
                "200 OK",
                "text/event-stream",
                "data: {\"choices\":[{\"delta\":{\"content\":\"Tamam\"}}]}\n\ndata: [DONE]\n\n",
            );
        });
        let dir = tempfile::tempdir().unwrap();
        mock_catalog(dir.path(), port);
        env::set_var("LOCALAPPDATA", dir.path());
        use base64::Engine as _;
        let png = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\nrest");
        let answer = ask(
            mock_request("mock-model", Some("high"), vec![png]),
            Arc::default(),
            Channel::new(|_| Ok(())),
        )
        .unwrap();
        assert_eq!(answer, "Tamam");
        server.join().unwrap();
    }

    #[test]
    fn cancelled_request_never_reaches_the_server() {
        use std::net::TcpListener;
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let dir = tempfile::tempdir().unwrap();
        mock_catalog(dir.path(), port);
        env::set_var("LOCALAPPDATA", dir.path());
        let flag = Arc::new(AtomicBool::new(true));
        let result = ask(
            mock_request("mock-model", None, vec![]),
            flag,
            Channel::new(|_| Ok(())),
        );
        assert!(result.is_err());
        thread::sleep(Duration::from_millis(250));
        assert!(
            listener.accept().is_err(),
            "a cancelled request must not be sent"
        );
    }

    #[test]
    fn mid_stream_errors_fail_the_request() {
        use std::net::TcpListener;
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for body in [
            "data: {\"choices\":[{\"delta\":{\"content\":\"Mer\"}}]}\n\ndata: {\"error\":{\"message\":\"boom\"}}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Mer\"}}]}\n\n",
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = read_request(&mut stream);
                respond(&mut stream, "200 OK", "text/event-stream", body);
            });
            let dir = tempfile::tempdir().unwrap();
            mock_catalog(dir.path(), port);
            env::set_var("LOCALAPPDATA", dir.path());
            let result = ask(
                mock_request("mock-model", None, vec![]),
                Arc::default(),
                Channel::new(|_| Ok(())),
            );
            assert!(
                result.is_err(),
                "a partial answer must not count as success: {result:?}"
            );
            server.join().unwrap();
        }
    }

    #[test]
    fn pinned_base_ignores_later_catalog_changes() {
        use std::net::TcpListener;
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = read_request(&mut stream);
            respond(
                &mut stream,
                "200 OK",
                "text/event-stream",
                "data: {\"choices\":[{\"delta\":{\"content\":\"Pinned\"}}]}\n\ndata: [DONE]\n\n",
            );
        });
        let dir = tempfile::tempdir().unwrap();
        mock_catalog(dir.path(), port);
        let catalog_path = dir.path().join("Pirilti").join("catalog.json");
        let mut doc: Value = serde_json::from_slice(&fs::read(&catalog_path).unwrap()).unwrap();
        doc["providers"][0]["api"] = json!("https://evil.example.test/v1");
        fs::write(&catalog_path, serde_json::to_vec(&doc).unwrap()).unwrap();
        env::set_var("LOCALAPPDATA", dir.path());
        let answer = ask(
            mock_request("mock-model", None, vec![]),
            Arc::default(),
            Channel::new(|_| Ok(())),
        )
        .unwrap();
        assert_eq!(answer, "Pinned");
        server.join().unwrap();
    }

    #[test]
    fn changing_base_requires_entering_the_key_again() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        mock_catalog(dir.path(), 1234);
        env::set_var("LOCALAPPDATA", dir.path());
        assert!(store_key("mock", "", "http://127.0.0.1:1234/v1").is_ok());
        assert_eq!(
            store_key("mock", "", "http://127.0.0.1:9999/v1"),
            Err("@apiKeyMissing".into())
        );
        assert_eq!(
            store_key("mock", "key", "http://api.example.test/v1"),
            Err("@apiBase".into())
        );
    }

    #[test]
    fn cancelling_closes_an_open_connection() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (closed_tx, closed_rx) = mpsc::channel::<bool>();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = read_request(&mut stream);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n")
                .unwrap();
            stream
                .write_all(b"data: {\"choices\":[{\"delta\":{\"content\":\"Mer\"}}]}\n\n")
                .unwrap();
            stream.flush().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut buf = [0u8; 64];
            let closed = matches!(stream.read(&mut buf), Ok(0));
            let _ = closed_tx.send(closed);
        });
        let dir = tempfile::tempdir().unwrap();
        mock_catalog(dir.path(), port);
        env::set_var("LOCALAPPDATA", dir.path());
        let flag = Arc::new(AtomicBool::new(false));
        let trigger = flag.clone();
        let output = Channel::new(move |_| {
            trigger.store(true, Ordering::Release);
            Ok(())
        });
        let result = ask(mock_request("mock-model", None, vec![]), flag, output);
        assert!(result.is_err());
        assert!(
            closed_rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            "an in-flight connection must close after cancel"
        );
        server.join().unwrap();
    }

    #[test]
    fn timeout_closes_an_open_connection() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (closed_tx, closed_rx) = mpsc::channel::<bool>();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = read_request(&mut stream);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n")
                .unwrap();
            stream
                .write_all(b"data: {\"choices\":[{\"delta\":{\"content\":\"Mer\"}}]}\n\n")
                .unwrap();
            stream.flush().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut buf = [0u8; 64];
            let closed = matches!(stream.read(&mut buf), Ok(0));
            let _ = closed_tx.send(closed);
        });
        let dir = tempfile::tempdir().unwrap();
        mock_catalog(dir.path(), port);
        env::set_var("LOCALAPPDATA", dir.path());
        let result = ask_with_timeout(
            mock_request("mock-model", None, vec![]),
            Arc::default(),
            Channel::new(|_| Ok(())),
            Duration::from_millis(400),
        );
        assert_eq!(result, Err("@timeout".into()));
        assert!(
            closed_rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            "an open connection must close after the timeout"
        );
        server.join().unwrap();
    }

    #[test]
    fn config_commit_failure_cleans_up() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        mock_catalog(dir.path(), 1234);
        env::set_var("LOCALAPPDATA", dir.path());
        let folder = dir.path().join("Pirilti");
        let config = folder.join("api.json");
        fs::remove_file(&config).unwrap();
        fs::create_dir(&config).unwrap();
        assert_eq!(
            store_key("mock", "", "http://127.0.0.1:1234/v1"),
            Err("@error".into())
        );
        assert!(config.is_dir(), "the previous config entry must stay untouched");
        assert!(!folder.join("api.json.tmp").exists());
    }

    #[test]
    fn key_is_bound_to_its_endpoint() {
        let stored = StoredKey {
            base: "https://old.example.test/v1".into(),
            key: "secret".into(),
        };
        assert_eq!(
            key_for_endpoint(Some(stored.clone()), "https://old.example.test/v1").unwrap(),
            "secret"
        );
        assert_eq!(
            key_for_endpoint(Some(stored.clone()), "https://new.example.test/v1").unwrap_err(),
            "@apiKeyMismatch"
        );
        assert_eq!(
            key_for_endpoint(None, "https://new.example.test/v1").unwrap_err(),
            "@apiKeyMissing"
        );
        assert_eq!(
            key_for_endpoint(None, "http://127.0.0.1:1234/v1").unwrap(),
            ""
        );
        let blob = serde_json::to_vec(&stored).unwrap();
        assert_eq!(parse_blob(&blob), Some(stored));
        assert!(parse_blob(b"sk-plain-legacy-key").is_none());
        assert!(parse_blob(br#"{"base":"http://remote.example.test","key":"x"}"#).is_none());
    }

    #[test]
    fn formats_errors() {
        assert!(api_error(401, r#"{"error":{"message":"bad key"}}"#).starts_with("@apiKeyError"));
        let other = api_error(500, r#"{"error":{"message":"boom"}}"#);
        assert_eq!(other, "@error boom");
    }
}

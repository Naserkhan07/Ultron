//! Model providers, in three layers: the built-in list, then QwenPaw's files
//! (read only), then this app's own changes in `<data-dir>/providers`.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    time::SystemTime,
};

use axum::http::StatusCode;
use base64::{Engine, engine::general_purpose::URL_SAFE};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::wire::Protocol;

const PROVIDER_TEMPLATE: &str = include_str!("../assets/provider_template.json");
const MODEL_TEMPLATE: &str = include_str!("../assets/model_template.json");
const BUILTIN: &str = include_str!("../assets/builtin_providers.json");

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct ModelSlot {
    pub provider_id: String,
    pub model: String,
}

/// Where and how to call a provider.
pub struct Endpoint {
    pub base: String,
    pub url: String,
    pub api_key: Option<String>,
    pub protocol: Protocol,
    auth_token: bool,
    headers: Vec<(String, String)>,
    params: serde_json::Map<String, Value>,
}

impl Endpoint {
    fn authorize(&self, mut request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        self.protocol.authorize(&self.base, self.api_key.as_deref(), self.auth_token, request)
    }

    /// A chat request given in the OpenAI format. The provider's generation
    /// settings fill in around `body` but cannot replace anything in it.
    pub fn chat(&self, http: &reqwest::Client, body: Value) -> reqwest::RequestBuilder {
        let (url, body, header) = self.protocol.request(&self.base, body, &self.params);
        let request = self.authorize(http.post(url)).json(&body);
        match header {
            Some((name, value)) => request.header(name, value),
            None => request,
        }
    }

    pub fn models(&self, http: &reqwest::Client) -> reqwest::RequestBuilder {
        self.authorize(http.get(self.protocol.models_url(&self.base)))
    }
}

pub type Rejected = (StatusCode, String);

fn rejected(status: StatusCode, detail: impl Into<String>) -> Rejected {
    (status, detail.into())
}

fn storage(error: impl std::fmt::Display) -> Rejected {
    rejected(StatusCode::INTERNAL_SERVER_ERROR, format!("could not save: {error}"))
}

pub struct Providers {
    secret_dir: PathBuf,
    data_dir: PathBuf,
    /// Parsed provider files. They reach megabytes, so each is parsed again
    /// only after it changes on disk.
    cache: Mutex<HashMap<PathBuf, Cached>>,
    /// The layers last combined, and the result.
    merged: Mutex<(Vec<Arc<Value>>, Listing)>,
    writing: Mutex<()>,
    read_only: bool,
}

type Cached = (SystemTime, u64, Arc<Value>);
type Listing = Arc<Vec<Arc<Value>>>;

static BUILTINS: LazyLock<Vec<Arc<Value>>> = LazyLock::new(|| {
    let mut list: Vec<Value> = serde_json::from_str(BUILTIN).expect("valid built-in providers");
    list.extend(crate::lineup::WITH_KEY.iter().cloned());
    list.into_iter().map(Arc::new).collect()
});

static MODEL: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(MODEL_TEMPLATE).expect("valid model template"));

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Overlay the fields of `over` on top of `base`, ignoring nulls.
fn overlay(mut base: Value, over: &Value) -> Value {
    if let (Some(base), Some(over)) = (base.as_object_mut(), over.as_object()) {
        for (key, value) in over {
            if !value.is_null() {
                base.insert(key.clone(), value.clone());
            }
        }
    }
    base
}

fn array<'a>(raw: &'a Value, key: &str) -> &'a [Value] {
    raw[key].as_array().map_or(&[], Vec::as_slice)
}

/// Models under `keys`, each id once, with every field the console expects.
fn model_list(raw: &Value, keys: &[&str], seen: &mut HashSet<String>) -> Vec<Value> {
    keys.iter()
        .flat_map(|key| array(raw, key))
        .filter(|model| model["id"].as_str().is_some_and(|id| seen.insert(id.to_string())))
        .map(|model| overlay(MODEL.clone(), model))
        .collect()
}

/// A provider as the console sees it. The key is masked.
fn view(raw: &Value) -> Value {
    let template: Value = serde_json::from_str(PROVIDER_TEMPLATE).expect("valid provider template");
    let mut view = overlay(template, raw);
    let has_key = raw["api_key"].as_str().is_some_and(|k| !k.is_empty());
    view["api_key"] = json!(if has_key { "******" } else { "" });
    let mut seen = HashSet::new();
    view["models"] = json!(model_list(raw, &["models"], &mut seen));
    view["extra_models"] = json!(model_list(raw, &["extra_models"], &mut seen));
    // The catalog can hold thousands of models; the console pages through it.
    let found = array(raw, "discovered_models").len();
    view["model_count"] = if found > 0 { json!(found) } else { Value::Null };
    view["discovered_models"] = json!([]);
    view
}

fn valid_id(id: &str) -> bool {
    id.len() <= 64
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, bytes)?;
    fs::rename(temporary, path)
}

/// Decrypt an `ENC:` value written by QwenPaw (Fernet, 32-byte hex master key).
fn decrypt(value: &str, master_key_hex: &str) -> Option<String> {
    let Some(token) = value.strip_prefix("ENC:") else {
        return Some(value.to_string());
    };
    let key = hex::decode(master_key_hex.trim()).ok()?;
    let fernet = fernet::Fernet::new(&URL_SAFE.encode(key))?;
    String::from_utf8(fernet.decrypt(token).ok()?).ok()
}

impl Providers {
    pub fn new(secret_dir: PathBuf, data_dir: &Path) -> Self {
        Self {
            secret_dir,
            data_dir: data_dir.to_path_buf(),
            cache: Mutex::default(),
            merged: Mutex::default(),
            writing: Mutex::default(),
            read_only: false,
        }
    }

    /// For a test beside the program somebody uses: nothing of it is changed.
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    fn parsed(&self, path: &Path) -> Option<Arc<Value>> {
        let meta = fs::metadata(path).ok()?;
        let stamp = (meta.modified().ok()?, meta.len());
        if let Some((time, size, value)) = self.cache.lock().unwrap().get(path)
            && (*time, *size) == stamp
        {
            return Some(value.clone());
        }
        let value = Arc::new(read_json(path)?);
        self.cache.lock().unwrap().insert(path.into(), (stamp.0, stamp.1, value.clone()));
        Some(value)
    }

    fn files(&self, folder: &Path) -> Vec<Arc<Value>> {
        let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
        let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        paths
            .iter()
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .filter_map(|p| self.parsed(p))
            .filter(|v| v["id"].is_string())
            .collect()
    }

    /// Built-ins and QwenPaw's files.
    fn inherited(&self) -> Vec<Arc<Value>> {
        let mut layers = BUILTINS.clone();
        for kind in ["builtin", "custom", "plugin"] {
            layers.extend(self.files(&self.secret_dir.join("providers").join(kind)));
        }
        layers
    }

    fn raw(&self) -> Listing {
        let mut layers = self.inherited();
        layers.extend(self.files(&self.data_dir.join("providers")));
        let mut merged = self.merged.lock().unwrap();
        let unchanged = merged.0.len() == layers.len()
            && merged.0.iter().zip(&layers).all(|(a, b)| Arc::ptr_eq(a, b));
        if !unchanged {
            let found = combine(&layers);
            *merged = (layers, Arc::new(found));
        }
        merged.1.clone()
    }

    fn find(&self, provider_id: &str) -> Option<Arc<Value>> {
        self.raw().iter().find(|p| p["id"] == provider_id).cloned()
    }

    pub fn stored(&self, provider_id: &str) -> Result<Arc<Value>, Rejected> {
        self.find(provider_id)
            .ok_or_else(|| rejected(StatusCode::NOT_FOUND, format!("Provider '{provider_id}' not found")))
    }

    /// Provider list in the shape the console expects. Keys are masked.
    pub fn list(&self) -> Vec<Value> {
        self.raw().iter().map(|raw| view(raw)).collect()
    }

    pub fn view(&self, provider_id: &str) -> Result<Value, Rejected> {
        Ok(view(self.stored(provider_id)?.as_ref()))
    }

    pub fn model_info(&self, provider_id: &str, model_id: &str) -> Option<Value> {
        let raw = self.find(provider_id)?;
        ["models", "extra_models"]
            .iter()
            .flat_map(|key| array(&raw, key))
            .find(|model| model["id"] == model_id)
            .map(|model| overlay(MODEL.clone(), model))
    }

    /// Save whatever now differs from the layers underneath.
    fn save(&self, provider: &Value) -> Result<(), Rejected> {
        let id = provider["id"].as_str().filter(|id| valid_id(id));
        let id = id.ok_or_else(|| rejected(StatusCode::BAD_REQUEST, "Invalid provider ID"))?;
        let below = combine(&self.inherited()).into_iter().find(|p| p["id"] == id);
        let mut own = serde_json::Map::new();
        own.insert("id".into(), json!(id));
        for (key, value) in provider.as_object().into_iter().flatten() {
            if below.as_ref().is_none_or(|b| &b[key] != value) {
                own.insert(key.clone(), value.clone());
            }
        }
        self.write(id, Some(&Value::Object(own)))
    }

    fn write(&self, id: &str, content: Option<&Value>) -> Result<(), Rejected> {
        if self.read_only {
            return Ok(());
        }
        let folder = self.data_dir.join("providers");
        let path = folder.join(format!("{id}.json"));
        fs::create_dir_all(&folder).map_err(storage)?;
        match content {
            Some(content) => {
                let bytes = serde_json::to_vec_pretty(content).map_err(storage)?;
                write_atomically(&path, &bytes).map_err(storage)?;
            }
            None => fs::remove_file(&path).map_err(storage)?,
        }
        self.cache.lock().unwrap().remove(&path);
        Ok(())
    }

    pub fn update(
        &self,
        provider_id: &str,
        change: impl FnOnce(&mut Value) -> Result<(), Rejected>,
    ) -> Result<(), Rejected> {
        let _lock = self.writing.lock().unwrap();
        let mut provider = self.stored(provider_id)?.as_ref().clone();
        change(&mut provider)?;
        self.save(&provider)
    }

    /// Stores a key encrypted; an empty one removes it.
    pub fn set_key(&self, provider_id: &str, key: &str, address: Option<String>) -> Result<(), Rejected> {
        let stored = if key.is_empty() { String::new() } else { self.encrypt(key)? };
        self.update(provider_id, |p| {
            p["api_key"] = json!(stored);
            if let Some(address) = address {
                p["base_url"] = json!(address);
            }
            Ok(())
        })
    }

    /// Add a custom provider and return its id. A taken id gets "-new".
    pub fn create(&self, mut provider: Value) -> Result<String, Rejected> {
        let _lock = self.writing.lock().unwrap();
        let mut id = provider["id"].as_str().unwrap_or_default().to_string();
        if !valid_id(&id) {
            return Err(rejected(StatusCode::BAD_REQUEST,
                "Provider ID must start with a letter or digit and use only letters, digits, dots, \
                 underscores or hyphens (64 at most)"));
        }
        let taken = |id: &str| {
            self.inherited().iter().chain(&self.files(&self.data_dir.join("providers")))
                .any(|p| p["id"].as_str().is_some_and(|other| other.eq_ignore_ascii_case(id)))
        };
        while taken(&id) {
            id.push_str("-new");
        }
        provider["id"] = json!(id);
        self.save(&provider)?;
        Ok(id)
    }

    pub fn delete(&self, provider_id: &str) -> Result<(), Rejected> {
        let _lock = self.writing.lock().unwrap();
        let custom = self.find(provider_id).is_some_and(|p| p["is_custom"] == true);
        if !custom {
            return Err(rejected(StatusCode::BAD_REQUEST, format!("Custom Provider '{provider_id}' not found")));
        }
        // QwenPaw's copy stays on disk, so record that it is gone from here.
        if self.inherited().iter().any(|p| p["id"] == provider_id) {
            self.write(provider_id, Some(&json!({"id": provider_id, "deleted": true})))
        } else {
            self.write(provider_id, None)
        }
    }

    /// Encrypt a key with this app's own master key, made on first use.
    pub fn encrypt(&self, value: &str) -> Result<String, Rejected> {
        if value.is_empty() {
            return Ok(String::new());
        }
        let path = self.data_dir.join(".master_key");
        let key = match fs::read_to_string(&path) {
            Ok(key) => key,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !self.read_only => {
                let key = fernet::Fernet::generate_key();
                fs::create_dir_all(&self.data_dir).map_err(storage)?;
                write_atomically(&path, key.as_bytes()).map_err(storage)?;
                key
            }
            Err(e) => return Err(storage(e)),
        };
        let fernet = fernet::Fernet::new(key.trim()).ok_or_else(|| storage("the master key file is damaged"))?;
        Ok(format!("ENC:{}", fernet.encrypt(value.as_bytes())))
    }

    /// A stored key in the clear: saved by this app, else by QwenPaw.
    pub fn reveal(&self, stored: &str) -> Option<String> {
        let Some(token) = stored.strip_prefix("ENC:") else {
            return Some(stored.to_string());
        };
        let own = fs::read_to_string(self.data_dir.join(".master_key"))
            .ok()
            .and_then(|key| fernet::Fernet::new(key.trim()))
            .and_then(|fernet| String::from_utf8(fernet.decrypt(token).ok()?).ok());
        own.or_else(|| {
            let master = fs::read_to_string(self.secret_dir.join(".master_key")).ok()?;
            decrypt(stored, &master)
        })
    }

    /// Print each provider's status. Key values are never printed.
    pub fn report(&self) {
        for raw in self.raw().iter() {
            let id = raw["id"].as_str().unwrap_or_default();
            let key = raw["api_key"].as_str().is_some_and(|k| !k.is_empty());
            let status = match self.endpoint(id) {
                Ok(_) if key => "ready (API key readable)".to_string(),
                Ok(_) => "ready (no API key)".to_string(),
                Err(e) => e.to_string(),
            };
            println!("{id:<14} {status}");
        }
    }

    pub fn endpoint(&self, provider_id: &str) -> anyhow::Result<Endpoint> {
        let raw = self
            .find(provider_id)
            .ok_or_else(|| anyhow::anyhow!("provider '{provider_id}' is not configured"))?;
        anyhow::ensure!(raw["enabled"] != false, "provider '{provider_id}' is turned off");
        self.endpoint_of(&raw)
    }

    pub fn endpoint_of(&self, raw: &Value) -> anyhow::Result<Endpoint> {
        let id = raw["id"].as_str().unwrap_or_default();
        let protocol = raw["chat_model"].as_str().unwrap_or("OpenAIChatModel");
        let protocol = Protocol::of(protocol)
            .ok_or_else(|| anyhow::anyhow!("provider '{id}' uses the {protocol} protocol, which is not ported yet"))?;
        let mut base = raw["base_url"].as_str().unwrap_or_default().trim().trim_end_matches('/').to_string();
        anyhow::ensure!(!base.is_empty(), "provider '{id}' has no base URL");
        // Ollama's OpenAI-compatible API lives under /v1.
        if id == "ollama" && !base.ends_with("/v1") {
            base.push_str("/v1");
        }
        let api_key = match raw["api_key"].as_str().filter(|k| !k.is_empty()) {
            None => None,
            Some(stored) => Some(
                self.reveal(stored)
                    .ok_or_else(|| anyhow::anyhow!("could not decrypt the API key for '{id}'"))?,
            ),
        };
        let headers = raw["custom_headers"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_string())))
            .collect();
        let base = protocol.root(&base);
        Ok(Endpoint {
            url: match protocol {
                Protocol::OpenAi => format!("{base}/chat/completions"),
                Protocol::Claude => format!("{base}/v1/messages"),
                Protocol::Gemini => format!("{base}/models"),
            },
            auth_token: raw["auth_mode"] == "auth_token",
            protocol,
            base,
            api_key,
            headers,
            params: raw["generate_kwargs"].as_object().cloned().unwrap_or_default(),
        })
    }

    /// Like `endpoint`, with the model's own generation settings on top.
    pub fn endpoint_for(&self, slot: &ModelSlot) -> anyhow::Result<Endpoint> {
        let mut endpoint = self.endpoint(&slot.provider_id)?;
        let model = self.model_info(&slot.provider_id, &slot.model).unwrap_or_default();
        if let Some(Value::Object(own)) = model.get("generate_kwargs") {
            endpoint.params.extend(own.clone());
        }
        // Claude requires a reply limit; use the model's own where it is known.
        if endpoint.protocol == Protocol::Claude
            && let Some(limit) = model["max_output_length"].as_u64().filter(|n| *n > 0)
        {
            endpoint.params.entry("max_tokens").or_insert_with(|| json!(limit.min(64_000)));
        }
        Ok(endpoint)
    }
}

/// Later layers win field by field; `deleted` removes a provider.
fn combine(layers: &[Arc<Value>]) -> Vec<Arc<Value>> {
    let mut found: Vec<Arc<Value>> = Vec::new();
    for layer in layers {
        match found.iter_mut().find(|p| p["id"] == layer["id"]) {
            Some(below) => *below = Arc::new(overlay(below.as_ref().clone(), layer)),
            None => found.push(layer.clone()),
        }
    }
    found.retain(|p| p["deleted"] != true);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decrypts_fernet_values_with_the_hex_master_key() {
        let master = "11".repeat(32);
        let fernet = fernet::Fernet::new(&URL_SAFE.encode([0x11u8; 32])).unwrap();
        let stored = format!("ENC:{}", fernet.encrypt(b"test-key"));
        assert_eq!(decrypt(&stored, &master).as_deref(), Some("test-key"));
        assert_eq!(decrypt(&stored, &"22".repeat(32)), None);
        assert_eq!(decrypt("plain", &master).as_deref(), Some("plain"));
    }

    /// What a server of the user's own really answers. Uses the saved key and
    /// never prints it: `OWN=my-server cargo test --release live_own -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "asks a real server"]
    async fn live_own() {
        let id = std::env::var("OWN").expect("OWN is the provider's id");
        let home = PathBuf::from(std::env::var("USERPROFILE").unwrap());
        let providers = Providers::new(home.join("none"), &home.join(".ultron"));
        let models = std::env::var("MODELS").unwrap_or_else(|_| providers.stored(&id).unwrap()["extra_models"][0]["id"].as_str().unwrap().into());
        let http = reqwest::Client::new();
        let tools = json!([{"type": "function", "function": {"name": "open_app", "description": "Opens an app on this PC.",
            "parameters": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}}}]);
        for model in models.split(',') {
            let plain = json!({"model": model, "messages": [{"role": "user", "content": "Open the app Notepad. Use the open_app tool."}]});
            let with = |more: Value| overlay(plain.clone(), &more);
            let kinds = [("stream", with(json!({"stream": true}))), ("tools", with(json!({"tools": tools}))),
                ("stream+tools", with(json!({"stream": true, "tools": tools}))),
                ("stream+tools+no thinking", with(json!({"stream": true, "tools": tools, "reasoning_effort": "none"})))];
            let endpoint = providers.endpoint(&id).unwrap();
            let asked = kinds.into_iter().map(|(kind, body)| {
                let request = endpoint.chat(&http, body).timeout(std::time::Duration::from_secs(60));
                async move {
                    let began = std::time::Instant::now();
                    let said = match request.send().await {
                        Ok(r) => format!("{} {:?}\n{}", r.status(), r.headers().get("content-type").cloned(), r.text().await.unwrap_or_else(|e| e.to_string())),
                        Err(e) => e.without_url().to_string(),
                    };
                    println!("== {model} {kind} {:.1}s: {}\n", began.elapsed().as_secs_f32(), said.chars().take(1200).collect::<String>());
                }
            });
            futures_util::future::join_all(asked).await;
        }
    }

    #[test]
    fn rereads_a_provider_file_after_it_changes() {
        let dir = std::env::temp_dir().join(format!("ultron-cache-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(dir.join("providers/custom")).unwrap();
        let file = dir.join("providers/custom/x.json");
        let providers = Providers::new(dir.clone(), &dir.join("data"));
        fs::write(&file, r#"{"id":"x","extra_models":[{"id":"one"}]}"#).unwrap();
        assert!(providers.model_info("x", "one").is_some());
        fs::write(&file, r#"{"id":"x","extra_models":[{"id":"second"}]}"#).unwrap();
        assert!(providers.model_info("x", "one").is_none());
        assert!(providers.model_info("x", "second").is_some());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saves_changes_without_touching_qwenpaws_files() {
        let dir = std::env::temp_dir().join(format!("ultron-write-{}", uuid::Uuid::new_v4()));
        let theirs = dir.join("secret/providers/custom/x.json");
        fs::create_dir_all(theirs.parent().unwrap()).unwrap();
        let original = r#"{"id":"x","name":"X","base_url":"http://127.0.0.1:1/v1","is_custom":true}"#;
        fs::write(&theirs, original).unwrap();
        let providers = Providers::new(dir.join("secret"), &dir.join("data"));

        let key = providers.encrypt("test-key").unwrap();
        providers.update("x", |p| { p["api_key"] = json!(key); Ok(()) }).unwrap();
        assert_eq!(providers.endpoint("x").unwrap().api_key.as_deref(), Some("test-key"));
        let ours = fs::read_to_string(dir.join("data/providers/x.json")).unwrap();
        assert!(!ours.contains("test-key") && !ours.contains("base_url"), "{ours}");

        assert_eq!(providers.create(json!({"id": "x", "name": "Other", "is_custom": true})).unwrap(), "x-new");
        assert!(providers.create(json!({"id": "../escape"})).is_err());
        providers.update("x", |p| { p["enabled"] = json!(false); Ok(()) }).unwrap();
        assert!(providers.endpoint("x").is_err(), "a turned-off provider is not used");
        providers.delete("x").unwrap();
        assert!(providers.view("x").is_err());
        assert!(providers.delete("openai").is_err(), "built-ins cannot be deleted");
        assert_eq!(fs::read_to_string(&theirs).unwrap(), original);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn read_only_changes_no_file() {
        let dir = std::env::temp_dir().join(format!("ultron-{}", uuid::Uuid::new_v4().simple()));
        let folder = dir.join("data").join("providers");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("x.json"), r#"{"id":"x","is_custom":true}"#).unwrap();
        let providers = Providers::new(dir.join("secret"), &dir.join("data")).read_only();
        providers.update("x", |p| { p["tried_out"] = json!({"a": 1}); Ok(()) }).unwrap();
        let _ = providers.create(json!({"id": "y"}));
        let _ = providers.delete("x");
        assert!(providers.set_key("x", "abc", None).is_err());
        assert_eq!(fs::read_to_string(folder.join("x.json")).unwrap(), r#"{"id":"x","is_custom":true}"#);
        assert_eq!((fs::read_dir(&folder).unwrap().count(), fs::read_dir(dir.join("data")).unwrap().count()), (1, 1));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn never_exposes_stored_keys() {
        let dir = std::env::temp_dir().join(format!("ultron-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(dir.join("providers/custom")).unwrap();
        fs::write(
            dir.join("providers/custom/x.json"),
            r#"{"id":"x","api_key":"ENC:secretvalue","extra_models":[{"id":"m","name":"M"}]}"#,
        )
        .unwrap();
        let listed = serde_json::to_string(&Providers::new(dir.clone(), &dir.join("data")).list()).unwrap();
        assert!(!listed.contains("secretvalue"));
        assert!(listed.contains("******"));
        fs::remove_dir_all(dir).unwrap();
    }
}

//! Thinking before an answer. It is slow and counts against a provider's
//! limit, so models answer directly. Someone who wants it can switch the
//! feature on in the settings, which puts an on/off button in the message box.
//!
//! While it is off nothing thinks: a model that cannot stop, or is caught at
//! it, is passed over (see lineup.rs).

use std::{collections::BTreeSet, fs, path::PathBuf, sync::Mutex, time::Duration};

use reqwest::{Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{App, lineup::{self, Failure}, providers::ModelSlot, wire::Protocol};

/// Models known to be unable to stop thinking.
const ALWAYS: [&str; 8] = ["flint-v1.1", "flint-latest", "muse-ember-1.1", "lfm-3-1.7b", "glm-5.3", "glm-latest", "gpt-oss-120b", "gpt-oss-20b"];

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// The feature is there at all.
    feature: bool,
    /// The button in the message box.
    on: bool,
    /// Found out by being refused.
    always: BTreeSet<String>,
}

pub struct Thinking {
    path: PathBuf,
    saved: Mutex<Saved>,
}

/// The same model has the same name at every provider, apart from the maker in
/// front and the mark for a free version behind.
fn plain(model: &str) -> String {
    let name = model.rsplit('/').next().unwrap_or(model).to_lowercase();
    name.trim_end_matches(":free").trim_end_matches("-free").to_string()
}

impl Thinking {
    pub fn open(path: PathBuf) -> Self {
        let saved = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path, saved: Mutex::new(saved) }
    }

    fn change(&self, edit: impl FnOnce(&mut Saved)) -> std::io::Result<()> {
        let mut saved = self.saved.lock().unwrap();
        let mut next = saved.clone();
        edit(&mut next);
        fs::write(&self.path, serde_json::to_vec_pretty(&next)?)?;
        *saved = next;
        Ok(())
    }

    /// Without the feature there is no button, so thinking goes off with it.
    pub fn set(&self, feature: Option<bool>, on: Option<bool>) -> std::io::Result<()> {
        self.change(|s| {
            s.feature = feature.unwrap_or(s.feature);
            s.on = s.feature && on.unwrap_or(s.on);
        })
    }

    pub fn view(&self) -> Value {
        let saved = self.saved.lock().unwrap();
        let always: BTreeSet<&str> = ALWAYS.into_iter().chain(saved.always.iter().map(String::as_str)).collect();
        json!({"feature": saved.feature, "on": saved.on, "always": always})
    }

    /// Whether a model thinks no matter what it is told.
    pub fn always(&self, model: &str) -> bool {
        let name = plain(model);
        name.contains("reasoning") || ALWAYS.contains(&name.as_str()) || self.saved.lock().unwrap().always.contains(&name)
    }

    pub fn on(&self) -> bool {
        let saved = self.saved.lock().unwrap();
        saved.feature && saved.on
    }

}

/// How to tell a provider to think or not to.
pub(crate) fn wish(base: &str, think: bool) -> Value {
    let host = reqwest::Url::parse(base).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
    let at = |site: &str| host == site || host.ends_with(&format!(".{site}"));
    if at("openrouter.ai") || at("kilo.ai") {
        if think { json!({"reasoning": {"effort": "medium"}}) } else { json!({"reasoning": {"enabled": false}}) }
    } else if at("z.ai") || at("bigmodel.cn") {
        json!({"thinking": {"type": if think { "enabled" } else { "disabled" }}})
    } else if at("nvidia.com") {
        json!({"chat_template_kwargs": {"enable_thinking": think}})
    } else {
        json!({"reasoning_effort": if think { "medium" } else { "none" }})
    }
}

/// Whether a refusal is about the thinking setting and not about the model.
fn about_thinking(status: StatusCode, body: &str) -> bool {
    let body = body.to_lowercase();
    matches!(status, StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY)
        && ["reason", "think", "effort"].iter().any(|word| body.contains(word))
}

/// How long the provider asks to wait: in seconds, or until a moment given in
/// seconds or milliseconds since 1970.
fn waiting(headers: &reqwest::header::HeaderMap) -> Option<Duration> {
    let number = |name: &str| headers.get(name)?.to_str().ok()?.trim().parse::<f64>().ok().filter(|n| n.is_finite() && *n > 0.0);
    if let Some(seconds) = number("retry-after") {
        return Some(Duration::from_secs(seconds.min(1e7) as u64));
    }
    let reset = number("x-ratelimit-reset")?;
    let now = chrono::Utc::now().timestamp() as f64;
    let left = match reset {
        r if r > 1e12 => r / 1000.0 - now,
        r if r > 1e9 => r - now,
        r => r,
    };
    (left > 0.0).then(|| Duration::from_secs(left as u64))
}

/// Send a chat request. The model thinks first only if the user switched that
/// on. One that insists on thinking fails with `lineup::THINKS`.
pub async fn send(app: &App, slot: &ModelSlot, body: Value) -> Result<Response, Failure> {
    let endpoint = app.providers.endpoint_for(slot).map_err(|e| Failure::new(e.to_string()))?;
    let think = app.thinking.on();
    // Some models do not know the setting; those are asked without it.
    let mut tries = vec![json!({})];
    if endpoint.protocol == Protocol::OpenAi {
        tries.insert(0, wish(&endpoint.base, think));
    }
    let last = tries.len() - 1;
    for (at, wish) in tries.into_iter().enumerate() {
        let mut body = body.clone();
        for (key, value) in wish.as_object().into_iter().flatten() {
            body[key] = value.clone();
        }
        let response = endpoint.chat(&app.http, body).send().await?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let wait = waiting(response.headers());
        let said = response.text().await.unwrap_or_default();
        if at == last || !about_thinking(status, &said) {
            return Err(Failure { status: Some(status), said: said.chars().take(800).collect(), wait });
        }
        if !think && ["mandatory", "cannot be disabled", "can't be disabled"].iter().any(|w| said.to_lowercase().contains(w)) {
            let _ = app.thinking.change(|s| _ = s.always.insert(plain(&slot.model)));
            return Err(Failure::new(lineup::THINKS));
        }
    }
    unreachable!("the last try returns")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_off_until_asked_for() {
        let path = std::env::temp_dir().join(format!("ultron-thinking-{}.json", uuid::Uuid::new_v4()));
        let thinking = Thinking::open(path.clone());
        assert!(!thinking.on());
        thinking.set(None, Some(true)).unwrap();
        assert!(!thinking.on(), "the button does not exist without the feature");
        thinking.set(Some(true), None).unwrap();
        assert!(!thinking.on(), "the feature alone only shows the button");
        thinking.set(None, Some(true)).unwrap();
        assert!(thinking.on() && Thinking::open(path.clone()).on());
        thinking.set(Some(false), None).unwrap();
        thinking.set(Some(true), None).unwrap();
        assert!(!thinking.on(), "it comes back switched off");

        thinking.change(|s| _ = s.always.insert(plain("maker/Stubborn-free"))).unwrap();
        let again = Thinking::open(path.clone());
        assert!(again.always("other/stubborn:free") && again.always("recursive/flint-v1.1:free") && again.always("x/omni-reasoning:free"));
        assert!(!again.always("nvidia/nemotron-3.5-lightning:free") && !again.always("z-ai/glm-5.3-flash"));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn tells_each_provider_in_its_own_way() {
        assert_eq!(wish("https://api.kilo.ai/api/gateway", false)["reasoning"]["enabled"], false);
        assert_eq!(wish("https://openrouter.ai/api/v1", true)["reasoning"]["effort"], "medium");
        assert_eq!(wish("https://api.z.ai/api/paas/v4", false)["thinking"]["type"], "disabled");
        assert_eq!(wish("https://integrate.api.nvidia.com/v1", false)["chat_template_kwargs"]["enable_thinking"], false);
        assert_eq!(wish("https://notkilo.ai/v1", false), json!({"reasoning_effort": "none"}));
    }

    #[test]
    fn tries_again_only_when_thinking_was_refused() {
        assert!(about_thinking(StatusCode::BAD_REQUEST, "Reasoning is mandatory for this endpoint"));
        assert!(!about_thinking(StatusCode::BAD_REQUEST, "Model is unavailable"));
        assert!(!about_thinking(StatusCode::TOO_MANY_REQUESTS, "reasoning limit"));
    }
}

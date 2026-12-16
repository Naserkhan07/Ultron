//! Thinking before an answer. It is slow and counts against a provider's
//! limit, so models answer directly. Someone who wants it can switch the
//! feature on in the settings, which puts an on/off button in the message box.
//!
//! Models that cannot stop thinking are told to keep it short.

use std::{collections::BTreeSet, fs, path::PathBuf, sync::Mutex};

use reqwest::{Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{App, providers::ModelSlot, wire::Protocol};

/// Added to the instructions of models that always think.
const LITTLE: &str = "Think only a little before you answer: at most two short sentences, and only about \
    what decides the answer or the next step. Do not restate the request, list your rules, draft the \
    answer or check it again. Then answer.";

/// Models that OpenRouter lists as unable to stop thinking.
const ALWAYS: [&str; 6] = ["flint-v1.1", "flint-latest", "muse-ember-1.1", "lfm-3-1.7b", "glm-5.3", "glm-latest"];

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

    fn always(&self, model: &str) -> bool {
        let name = plain(model);
        ALWAYS.contains(&name.as_str()) || self.saved.lock().unwrap().always.contains(&name)
    }

    fn on(&self) -> bool {
        let saved = self.saved.lock().unwrap();
        saved.feature && saved.on
    }

    /// What to add to a request, in the order to try. Nothing for providers
    /// whose way of saying it is not known.
    fn wishes(&self, base: &str, model: &str, think: bool) -> Vec<Value> {
        let host = reqwest::Url::parse(base).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
        let at = |site: &str| host == site || host.ends_with(&format!(".{site}"));
        let (off, low, normal) = if at("openrouter.ai") || at("kilo.ai") {
            (json!({"reasoning": {"enabled": false}}), json!({"reasoning": {"effort": "low"}}), json!({"reasoning": {"effort": "medium"}}))
        } else if at("opencode.ai") || base.contains(":11434") {
            (json!({"reasoning_effort": "none"}), json!({"reasoning_effort": "low"}), json!({"reasoning_effort": "medium"}))
        } else {
            return Vec::new();
        };
        match (think, self.always(model)) {
            (true, _) => vec![normal],
            (false, true) => vec![low],
            (false, false) => vec![off, low],
        }
    }
}

/// Whether a refusal is about the thinking setting and not about the model.
fn about_thinking(status: StatusCode, body: &str) -> bool {
    let body = body.to_lowercase();
    matches!(status, StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY)
        && ["reason", "think", "effort"].iter().any(|word| body.contains(word))
}

fn keep_short(body: &mut Value) {
    if let Some(Value::String(system)) = body["messages"].get_mut(0).filter(|m| m["role"] == "system").map(|m| &mut m["content"]) {
        system.push_str("\n\n");
        system.push_str(LITTLE);
    }
}

/// Send a chat request. The model thinks first only if the user switched that
/// on, or it cannot help it. The error is the provider's own words.
pub async fn send(app: &App, slot: &ModelSlot, mut body: Value) -> Result<Response, String> {
    let endpoint = app.providers.endpoint_for(slot).map_err(|e| e.to_string())?;
    let think = app.thinking.on();
    let mut tries = if endpoint.protocol == Protocol::OpenAi { app.thinking.wishes(&endpoint.base, &slot.model, think) } else { Vec::new() };
    tries.push(json!({}));
    if !think && app.thinking.always(&slot.model) {
        keep_short(&mut body);
    }
    let last = tries.len() - 1;
    for (at, wish) in tries.into_iter().enumerate() {
        let mut body = body.clone();
        for (key, value) in wish.as_object().into_iter().flatten() {
            body[key] = value.clone();
        }
        let response = endpoint.chat(&app.http, body).send().await.map_err(|e| format!("{:#}", anyhow::Error::from(e)))?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let said = response.text().await.unwrap_or_default();
        if at == last || !about_thinking(status, &said) {
            let said: String = said.chars().take(500).collect();
            return Err(format!("the model provider returned {status}: {said}"));
        }
        if wish["reasoning"]["enabled"] == false || wish["reasoning_effort"] == "none" {
            let _ = app.thinking.change(|s| _ = s.always.insert(plain(&slot.model)));
        }
    }
    unreachable!("the last try returns")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_for_as_little_thinking_as_the_model_allows() {
        let path = std::env::temp_dir().join(format!("ultron-thinking-{}.json", uuid::Uuid::new_v4()));
        let thinking = Thinking::open(path.clone());
        let kilo = "https://api.kilo.ai/api/gateway";
        assert_eq!(thinking.wishes(kilo, "nvidia/nemotron:free", true), [json!({"reasoning": {"effort": "medium"}})]);
        assert_eq!(thinking.wishes(kilo, "nvidia/nemotron:free", false)[0]["reasoning"]["enabled"], false);
        assert!(!thinking.on(), "off until asked for");
        thinking.set(None, Some(true)).unwrap();
        assert!(!thinking.on(), "the button does not exist without the feature");
        thinking.set(Some(true), None).unwrap();
        assert!(!thinking.on(), "the feature alone only shows the button");
        thinking.set(None, Some(true)).unwrap();
        assert!(thinking.on() && Thinking::open(path.clone()).on());
        thinking.set(Some(false), None).unwrap();
        thinking.set(Some(true), None).unwrap();
        assert!(!thinking.on(), "it comes back switched off");
        assert_eq!(thinking.wishes(kilo, "recursive/flint-v1.1:free", false), [json!({"reasoning": {"effort": "low"}})]);
        assert_eq!(thinking.wishes("https://opencode.ai/zen/v1", "big-pickle", false)[0]["reasoning_effort"], "none");
        assert!(thinking.wishes("https://example.com/v1", "m", false).is_empty());
        assert!(thinking.wishes("https://notkilo.ai/v1", "m", false).is_empty());

        thinking.change(|s| _ = s.always.insert(plain("maker/Stubborn-free"))).unwrap();
        let again = Thinking::open(path.clone());
        assert!(!again.always("nvidia/nemotron:free") && again.always("other/stubborn:free"));

        let mut body = json!({"messages": [{"role": "system", "content": "rules"}, {"role": "user", "content": "hi"}]});
        keep_short(&mut body);
        assert!(body["messages"][0]["content"].as_str().unwrap().contains("only a little"));
        assert_eq!(body["messages"][1]["content"], "hi");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn tries_again_only_when_thinking_was_refused() {
        assert!(about_thinking(StatusCode::BAD_REQUEST, "Reasoning is mandatory for this endpoint"));
        assert!(!about_thinking(StatusCode::BAD_REQUEST, "Model is unavailable"));
        assert!(!about_thinking(StatusCode::TOO_MANY_REQUESTS, "reasoning limit"));
    }
}

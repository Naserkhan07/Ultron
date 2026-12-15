//! When models think before they answer. Thinking is slow and counts against a
//! provider's limit, often many times the length of the answer, so a model
//! thinks only about what needs it: sums, code, plans, comparisons. A greeting
//! or a small errand is answered directly. Thinking can also be switched off
//! for everything.
//!
//! Models that cannot stop thinking are told to keep it short. The others are
//! not: in tests that made them skip the working and get sums wrong.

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
    off: bool,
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

    pub fn set(&self, off: bool) -> std::io::Result<()> {
        self.change(|s| s.off = off)
    }

    pub fn view(&self) -> Value {
        let saved = self.saved.lock().unwrap();
        let always: BTreeSet<&str> = ALWAYS.into_iter().chain(saved.always.iter().map(String::as_str)).collect();
        json!({"off": saved.off, "always": always})
    }

    fn always(&self, model: &str) -> bool {
        let name = plain(model);
        ALWAYS.contains(&name.as_str()) || self.saved.lock().unwrap().always.contains(&name)
    }

    /// Whether the model should think about this.
    fn thinks(&self, model: &str, hard: bool) -> bool {
        self.always(model) || (hard && !self.saved.lock().unwrap().off)
    }

    /// What to add to a request, in the order to try. Nothing for providers
    /// whose way of saying it is not known.
    fn wishes(&self, base: &str, model: &str, hard: bool) -> Vec<Value> {
        let host = reqwest::Url::parse(base).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
        let at = |site: &str| host == site || host.ends_with(&format!(".{site}"));
        let (off, low) = if at("openrouter.ai") || at("kilo.ai") {
            (json!({"reasoning": {"enabled": false}}), json!({"reasoning": {"effort": "low"}}))
        } else if at("opencode.ai") || base.contains(":11434") {
            (json!({"reasoning_effort": "none"}), json!({"reasoning_effort": "low"}))
        } else {
            return Vec::new();
        };
        if self.thinks(model, hard) { vec![low] } else { vec![off, low] }
    }
}

/// Whether a request needs working out. Judged here, by its words, because
/// asking a model would cost a request of its own.
pub fn needs_thought(text: &str) -> bool {
    const WORDS: [&str; 62] = [
        "calculate", "compute", "solve", "prove", "equation", "probability", "percent", "percentage", "average", "profit",
        "interest", "plan", "objective", "strategy", "design", "architecture", "debug", "bug", "fix", "refactor", "code",
        "function", "script", "program", "algorithm", "regex", "sql", "compare", "comparison", "versus", "vs", "difference",
        "analyse", "analyze", "analysis", "evaluate", "optimise", "optimize", "optimal", "decide", "recommend", "better",
        "best", "cheapest", "tradeoff", "pros", "cons", "logic", "puzzle", "riddle", "estimate", "diagnose", "think",
        "carefully", "why", "reason", "socho", "soch", "sochkar", "hisaab", "hisab", "kyun",
    ];
    let text = text.to_lowercase();
    if text.len() > 800 || text.contains("```") || text.contains("step by step") {
        return true;
    }
    if text.split(|c: char| !c.is_alphanumeric()).any(|word| WORDS.contains(&word)) {
        return true;
    }
    // Two numbers and a question about an amount, or a sum written out.
    let numbers = text.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).count();
    let amount = ["how many", "how much", "how long", "how far", "total", "kitna", "kitne", "kitni", "%"];
    let tight: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let sum = tight.as_bytes().windows(3).any(|w| w[0].is_ascii_digit() && b"+*/^x=".contains(&w[1]) && w[2].is_ascii_digit());
    (numbers >= 2 && amount.iter().any(|a| text.contains(a))) || sum
}

/// The newest message from the user in a request.
pub fn question(messages: &[Value]) -> &str {
    let content = messages.iter().rfind(|m| m["role"] == "user").map(|m| &m["content"]);
    content.and_then(|c| c.as_str().or_else(|| c.as_array()?.iter().find_map(|p| p["text"].as_str()))).unwrap_or_default()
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

/// Send a chat request. The model thinks first only if it is `hard`, the user
/// lets it, or it cannot help it. The error is the provider's own words.
pub async fn send(app: &App, slot: &ModelSlot, mut body: Value, hard: bool) -> Result<Response, String> {
    let endpoint = app.providers.endpoint_for(slot).map_err(|e| e.to_string())?;
    let mut tries = if endpoint.protocol == Protocol::OpenAi { app.thinking.wishes(&endpoint.base, &slot.model, hard) } else { Vec::new() };
    tries.push(json!({}));
    if app.thinking.always(&slot.model) {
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
        assert_eq!(thinking.wishes(kilo, "nvidia/nemotron:free", true), [json!({"reasoning": {"effort": "low"}})]);
        assert_eq!(thinking.wishes(kilo, "nvidia/nemotron:free", false)[0]["reasoning"]["enabled"], false);
        thinking.set(true).unwrap();
        assert_eq!(thinking.wishes(kilo, "nvidia/nemotron:free", true)[0]["reasoning"]["enabled"], false);
        assert_eq!(thinking.wishes(kilo, "recursive/flint-v1.1:free", false), [json!({"reasoning": {"effort": "low"}})]);
        assert_eq!(thinking.wishes("https://opencode.ai/zen/v1", "big-pickle", false)[0]["reasoning_effort"], "none");
        assert!(thinking.wishes("https://example.com/v1", "m", false).is_empty());
        assert!(thinking.wishes("https://notkilo.ai/v1", "m", false).is_empty());

        thinking.change(|s| _ = s.always.insert(plain("maker/Stubborn-free"))).unwrap();
        let again = Thinking::open(path.clone());
        assert!(!again.thinks("nvidia/nemotron:free", true) && again.thinks("other/stubborn:free", false));

        let mut body = json!({"messages": [{"role": "system", "content": "rules"}, {"role": "user", "content": "hi"}]});
        keep_short(&mut body);
        assert!(body["messages"][0]["content"].as_str().unwrap().contains("only a little"));
        assert_eq!(body["messages"][1]["content"], "hi");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn thinks_only_about_what_needs_it() {
        for easy in ["hi", "Hello, how are you?", "What's the weather in Tokyo today?", "Open Notepad", "Remember that I like green tea",
            "What is the capital of France?", "List the files in my workspace", "Play the planet video on 2 screens"] {
            assert!(!needs_thought(easy), "{easy}");
        }
        for hard in ["How many pens must it sell at 3 for 10 rupees to make 280?", "what is 48*17", "Fix this bug in my script",
            "Plan a trip to Goa", "Which is better, Rust or Go?", "Why does my PC restart?", "100 ka 15% kitna hota hai 3 saal me"] {
            assert!(needs_thought(hard), "{hard}");
        }
        let messages = [json!({"role": "user", "content": "old"}), json!({"role": "user", "content": [{"type": "text", "text": "new"}]}), json!({"role": "tool", "content": "x"})];
        assert_eq!(question(&messages), "new");
    }

    #[test]
    fn tries_again_only_when_thinking_was_refused() {
        assert!(about_thinking(StatusCode::BAD_REQUEST, "Reasoning is mandatory for this endpoint"));
        assert!(!about_thinking(StatusCode::BAD_REQUEST, "Model is unavailable"));
        assert!(!about_thinking(StatusCode::TOO_MANY_REQUESTS, "reasoning limit"));
    }
}

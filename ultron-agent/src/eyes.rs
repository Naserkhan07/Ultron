//! Ultron's own vision model: names the icons in a screenshot, on this PC,
//! through Ollama. Where things are is found by `finder`, which is exact and
//! takes a third of a second; a model that fits a laptop takes half a minute
//! for a whole screen and points beside things. For one small icon it takes
//! two seconds and is mostly right, so that is its work. It is done after a
//! look, never while the user waits, and each icon only once.

use std::{sync::OnceLock, time::Duration};

use base64::Engine;
use serde_json::{Value, json};

const OLLAMA: &str = "http://127.0.0.1:11434/api";
const QUESTION: &str = "What does this toolbar icon mean? Answer in one to three words.";

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| reqwest::Client::builder().no_proxy().connect_timeout(Duration::from_secs(1)).timeout(Duration::from_secs(60)).build().unwrap_or_default())
}

async fn ask(path: &str, body: &Value) -> Option<Value> {
    client().post(format!("{OLLAMA}/{path}")).json(body).send().await.ok()?.error_for_status().ok()?.json().await.ok()
}

/// The smallest installed model that can see. None without Ollama or one.
pub async fn model() -> Option<String> {
    static FOUND: OnceLock<String> = OnceLock::new();
    if let Some(name) = FOUND.get() {
        return Some(name.clone());
    }
    let list: Value = client().get(format!("{OLLAMA}/tags")).send().await.ok()?.json().await.ok()?;
    let mut all: Vec<(u64, String)> = list["models"].as_array()?.iter()
        // One that runs elsewhere would send the picture away.
        .filter(|m| m["remote_host"].is_null() && m["remote_model"].is_null())
        .filter_map(|m| Some((m["size"].as_u64()?, m["name"].as_str()?.to_string()))).collect();
    all.sort();
    for (_, name) in all {
        let about = ask("show", &json!({"model": name})).await.unwrap_or_default();
        if about["capabilities"].as_array().is_some_and(|c| c.iter().any(|c| c == "vision")) {
            return Some(FOUND.get_or_init(|| name).clone());
        }
    }
    None
}

/// What the icon in this small JPEG picture is for. A guess.
pub async fn name(model: &str, picture: &[u8]) -> Option<String> {
    let picture = base64::engine::general_purpose::STANDARD.encode(picture);
    let reply = ask("chat", &json!({"model": model, "stream": false, "think": false, "keep_alive": "2m",
        "options": {"temperature": 0, "num_predict": 12, "num_ctx": 1024},
        "messages": [{"role": "user", "content": QUESTION, "images": [picture]}]})).await?;
    tidy(reply["message"]["content"].as_str()?)
}

/// Its answer as a name, if it is one.
fn tidy(answer: &str) -> Option<String> {
    let name = answer.lines().map(str::trim).find(|l| !l.is_empty())?.trim_matches(|c: char| !c.is_alphanumeric());
    let lower = name.to_lowercase();
    let lower = lower.strip_suffix(" icon").or(lower.strip_suffix(" button")).unwrap_or(&lower).to_string();
    let nothing = ["icon", "button", "unknown", "none", "image", "logo", "a", "the", "toolbar"].contains(&lower.as_str());
    (!nothing && (2..=30).contains(&lower.chars().count()) && lower.split_whitespace().count() <= 3).then_some(lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_a_short_name() {
        assert_eq!(tidy(" Settings").as_deref(), Some("settings"));
        assert_eq!(tidy("**Search icon.**\nIt is").as_deref(), Some("search"));
        for none in ["", "Icon", "This icon shows a person who is", "?"] {
            assert_eq!(tidy(none), None, "{none}");
        }
    }
}

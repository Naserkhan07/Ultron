//! Which free models there are in the world today: Free LLM API Hub
//! (github.com/pacocartones/free-llm-api-hub, MIT) checks about a hundred
//! providers against their own pages. Read once a day, it tells what is new
//! and what has ended, and adds new models at providers the user has a key for.
//!
//! Only names are taken from it. An address never is: keys go only to the
//! addresses Ultron ships with.

use std::{collections::BTreeMap, fs, path::PathBuf, sync::{Arc, LazyLock, Mutex}, time::Duration};

use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{App, lineup};

const LIST: &str = "https://raw.githubusercontent.com/pacocartones/free-llm-api-hub/main/data/providers.json";
const EVERY: Duration = Duration::from_secs(24 * 3600);
const LARGEST: usize = 8 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
struct Offer {
    name: String,
    models: Vec<String>,
    /// Where it is served; only to know it as one of Ultron's own.
    host: String,
    /// Renews by itself, unlike a credit that is used up.
    lasting: bool,
    /// Known to need no bank card, so it can never cost anything.
    no_card: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Saved {
    read: Option<DateTime<Utc>>,
    offers: BTreeMap<String, Offer>,
    /// The last changes and when they were seen.
    news: Vec<(DateTime<Utc>, String)>,
}

pub struct Offers {
    path: PathBuf,
    saved: Mutex<Saved>,
}

fn host(address: &str) -> String {
    address.split("://").nth(1).unwrap_or_default().split('/').next().unwrap_or_default().to_lowercase()
}

fn short(text: &str, most: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(most).collect::<String>().trim().to_string()
}

fn read(list: &Value) -> BTreeMap<String, Offer> {
    let is_name = |m: &str| !m.is_empty() && m.len() < 120 && m.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:@".contains(c));
    list["providers"].as_array().into_iter().flatten()
        .filter(|p| p["is_text_llm"] == true)
        .filter_map(|p| Some((short(p["slug"].as_str()?, 60), Offer {
            name: short(p["name"].as_str()?, 60),
            models: p["models_free"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|m| is_name(m)).map(String::from).collect(),
            host: host(p["openai_base_url"].as_str().unwrap_or_default()),
            lasting: p["category"] == "ongoing",
            no_card: p["card_required"] == false,
        })))
        .collect()
}

fn names(list: Vec<&str>) -> String {
    let more = list.len().saturating_sub(5);
    let first = list.into_iter().take(5).collect::<Vec<_>>().join(", ");
    if more > 0 { format!("{first} and {more} more") } else { first }
}

/// What changed, in words.
fn changes(before: &BTreeMap<String, Offer>, now: &BTreeMap<String, Offer>) -> Vec<String> {
    let mut news = Vec::new();
    let fresh: Vec<&str> = now.iter().filter(|(slug, o)| o.lasting && !before.get(*slug).is_some_and(|b| b.lasting)).map(|(_, o)| o.name.as_str()).collect();
    if !fresh.is_empty() {
        news.push(format!("New free providers: {}.", names(fresh)));
    }
    let gone: Vec<&str> = before.iter().filter(|(slug, o)| o.lasting && !now.get(*slug).is_some_and(|n| n.lasting)).map(|(_, o)| o.name.as_str()).collect();
    if !gone.is_empty() {
        news.push(format!("No longer free: {}.", names(gone)));
    }
    for (slug, offer) in now.iter().filter(|(_, o)| o.lasting) {
        let Some(old) = before.get(slug) else { continue };
        let models: Vec<&str> = offer.models.iter().filter(|m| !old.models.contains(m)).map(String::as_str).collect();
        if !models.is_empty() {
            news.push(format!("New at {}: {}.", offer.name, names(models)));
        }
    }
    news
}

impl Offers {
    pub fn open(path: PathBuf) -> Self {
        let saved = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path, saved: Mutex::new(saved) }
    }

    /// The free models at an address of ours. Only where no card can be
    /// charged, as a name on a list is no promise.
    pub fn models_at(&self, address: &str) -> Vec<String> {
        let wanted = host(address);
        self.saved.lock().unwrap().offers.values()
            .filter(|o| !wanted.is_empty() && o.host == wanted && o.lasting && o.no_card)
            .flat_map(|o| o.models.clone())
            .collect()
    }

    fn take(&self, offers: BTreeMap<String, Offer>, now: DateTime<Utc>) -> Vec<String> {
        let mut saved = self.saved.lock().unwrap();
        // The first time everything would be new.
        let news = if saved.offers.is_empty() { Vec::new() } else { changes(&saved.offers, &offers) };
        saved.news.extend(news.iter().map(|n| (now, n.clone())));
        saved.news.retain(|(at, _)| now - *at < chrono::Duration::days(14));
        saved.offers = offers;
        saved.read = Some(now);
        if let Ok(bytes) = serde_json::to_vec_pretty(&*saved) {
            let _ = fs::write(&self.path, bytes);
        }
        news
    }

    /// What changed in the last day, for the briefing.
    pub fn today(&self) -> Option<String> {
        let saved = self.saved.lock().unwrap();
        let fresh: Vec<&str> = saved.news.iter().filter(|(at, n)| Utc::now() - *at < chrono::Duration::hours(24) && !n.starts_with("New at")).map(|(_, n)| n.as_str()).collect();
        (!fresh.is_empty()).then(|| fresh.join(" "))
    }
}

pub fn asks(said: &str) -> bool {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:(?:any|what|which|show|list|tell|check|are\s+there|is\s+there|koi|naye|kaun)\b.{0,30}\bfree\s+(?:ai\s+|llm\s+)?(?:models?|providers?|apis?|offers?)\b.{0,25})$").unwrap()
    });
    ASKED.is_match(said.trim().trim_end_matches(['.', '?', '!', ' ']))
}

/// What there is and what changed, to say or show.
pub fn news(app: &App) -> String {
    let own: Vec<String> = lineup::WITH_KEY.iter().map(|p| host(p["base_url"].as_str().unwrap_or_default())).chain(["openrouter.ai".into()]).collect();
    let saved = app.offers.saved.lock().unwrap();
    if saved.offers.is_empty() {
        return "I have not read the list of free models yet. I will as soon as there is a connection.".into();
    }
    let lasting = saved.offers.values().filter(|o| o.lasting).count();
    let mut parts = vec![format!("{lasting} providers have models that stay free.")];
    match saved.news.is_empty() {
        true => parts.push("Nothing has changed lately.".into()),
        false => parts.extend(saved.news.iter().rev().take(4).map(|(_, n)| n.clone())),
    }
    let others: Vec<&str> = saved.offers.values().filter(|o| o.lasting && o.no_card && !o.host.is_empty() && !own.contains(&o.host)).map(|o| o.name.as_str()).collect();
    if !others.is_empty() {
        parts.push(format!("Free without a bank card and not in Ultron yet: {}.", names(others)));
    }
    parts.join(" ")
}

async fn fetch(app: &App) -> Result<BTreeMap<String, Offer>, String> {
    let reply = app.http.get(LIST).timeout(Duration::from_secs(40)).send().await.and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?;
    if reply.content_length().is_some_and(|n| n as usize > LARGEST) {
        return Err("the list is too large".into());
    }
    let offers = read(&reply.json().await.map_err(|e| e.to_string())?);
    // Half a list would look as if everything had ended.
    if offers.len() < 20 { Err("the list is not complete".into()) } else { Ok(offers) }
}

/// Reads the list once a day.
pub async fn keep_fresh(app: Arc<App>) {
    loop {
        let read = app.offers.saved.lock().unwrap().read;
        let age = read.and_then(|at| (Utc::now() - at).to_std().ok()).unwrap_or(EVERY);
        if age < EVERY {
            tokio::time::sleep((EVERY - age).min(Duration::from_secs(3600))).await;
            continue;
        }
        match fetch(&app).await {
            Ok(offers) => {
                let news = app.offers.take(offers, Utc::now());
                println!("free offers read; {} changes", news.len());
                lineup::use_keys(&app);
            }
            Err(why) => {
                eprintln!("the list of free models: {why}");
                tokio::time::sleep(Duration::from_secs(1800)).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn list(models: &[&str], also: bool) -> Value {
        let provider = |slug: &str, card: Value, category: &str, models: &[&str]| json!({"slug": slug, "name": slug.to_uppercase(), "is_text_llm": true, "category": category,
            "card_required": card, "openai_base_url": format!("https://api.{slug}.com/v1"), "models_free": models});
        let mut all = vec![provider("one", json!(false), "ongoing", models), provider("card", json!(null), "ongoing", &["x"]), provider("credit", json!(false), "trial", &["y"])];
        if also {
            all.push(provider("two", json!(false), "ongoing", &["z"]));
        }
        json!({"providers": all})
    }

    #[test]
    fn tells_what_is_new_and_what_has_ended() {
        let path = std::env::temp_dir().join(format!("ultron-offers-{}.json", uuid::Uuid::new_v4()));
        let offers = Offers::open(path.clone());
        assert!(offers.take(read(&list(&["a"], true)), Utc::now()).is_empty(), "the first list is no news");
        assert_eq!(offers.take(read(&list(&["a", "b", "bad name; rm"], false)), Utc::now()), ["No longer free: TWO.", "New at ONE: b."]);
        assert_eq!(offers.models_at("https://api.one.com/other"), ["a", "b"]);
        assert!(offers.models_at("https://api.card.com/v1").is_empty(), "a card might be charged");
        assert!(offers.models_at("https://api.credit.com/v1").is_empty() && offers.models_at("").is_empty());
        assert_eq!(Offers::open(path.clone()).today().unwrap(), "No longer free: TWO.");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn knows_when_it_is_asked() {
        assert!(["any new free models?", "what free AI models are there", "show me the free providers"].iter().all(|s| asks(s)));
        assert!(!["open the free models page and click the first", "is this parking free", "write free models"].iter().any(|s| asks(s)));
    }
}

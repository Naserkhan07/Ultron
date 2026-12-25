//! The line of free models. Nobody chooses a model: the first one that works
//! answers, and one that fails, is used up or is slow steps aside at once for
//! the next, which goes on from the same point. Which models are free changes
//! from week to week, so the line is read from the providers' own lists. A
//! model that costs anything never gets in.

use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{App, providers::ModelSlot, thinking::{self, Thinking}};

/// Providers whose own lists say what is free, in the order to try the same
/// model at each. Those in free_providers.json, which need a free key of the
/// user's, come before them.
const PROVIDERS: [&str; 3] = ["openrouter", "kilo", "opencode"];

/// From https://github.com/mnfst/awesome-free-llm-apis (CC0). Their models are
/// named one by one, because the same key can also reach paid ones.
pub static WITH_KEY: LazyLock<Vec<Value>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/free_providers.json")).expect("valid list of free providers")
});

/// Part of a model's name, best first. New models come after these.
const FIRST: [&str; 17] = [
    "nemotron-3.5-lightning", "gemini-3.5-flash", "qwen3.8", "deepseek-v4", "glm-5", "gemini", "command-a", "glm-4.7", "nemotron-3.5-super", "mimo-v2", "hy4", "kilo-auto/free", "glyph", "gemma-4-31b",
    "nemotron-3-ultra", "gemma-4-26b", "openrouter/free",
];
/// Very small models, and ones that always think for long.
const LAST: [&str; 6] = ["flint", "muse-ember", "nano-omni", "toolcall", "lfm", "solar-mini"];
/// Models that see, best first at pointing to an exact place in a picture. Tried
/// with a screenshot whose true places are known (`brain::tests::live_points`):
/// the first two hit 6 of 6 things, also boxes without any text; those named
/// last are often hundreds of pixels off.
const POINTS: [&str; 8] = [
    "gemini-3.5-flash-lite", "gemini-3.1-flash-lite", "gemini-3.8-flash", "gemini-3.6-flash", "gemini", "gemma-4", "super-vl", "mimo-v2",
];
const POINTS_BADLY: [&str; 3] = ["qwen3.8", "glm-4.6v", "nano-omni"];
/// Models that tell well what a sentence is about, the quickest first: the first
/// was right every time, after 0.2 seconds (`brain::tests::live_about`). The
/// usual quick model was wrong in 5 of 14.
const SORTS: [&str; 3] = ["qwen3.8", "gemini-3.5-flash-lite", "gemini-3.1-flash-lite"];
/// Not for chatting.
const NEVER: [&str; 9] = ["lyria", "embed", "image", "tts", "whisper", "audio", "safety", "moderation", "rerank"];

/// Every model in the line can hold a conversation this long.
pub const WINDOW: usize = 100_000;
const REFRESH: Duration = Duration::from_secs(6 * 3600);
const ANSWER: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub slot: ModelSlot,
    /// Takes pictures.
    pub sees: bool,
    /// On a server of the user's own; those are asked first.
    #[serde(default)]
    pub own: bool,
}

/// Why a model gave no answer.
#[derive(Debug)]
pub struct Failure {
    pub status: Option<StatusCode>,
    pub said: String,
    /// How long the provider asks to wait.
    pub wait: Option<Duration>,
}

impl Failure {
    pub fn new(said: impl Into<String>) -> Self {
        Self { status: None, said: said.into(), wait: None }
    }
}

impl From<reqwest::Error> for Failure {
    fn from(error: reqwest::Error) -> Self {
        Self::new(if error.is_connect() { OFFLINE.to_string() } else { format!("{:#}", anyhow::Error::from(error)) })
    }
}

pub const OFFLINE: &str = "no connection";
pub const SLOW: &str = "too slow";
pub const THINKS: &str = "thinks although thinking is off";

pub struct Lineup {
    path: PathBuf,
    line: Mutex<Vec<Entry>>,
    /// Until when to leave out a model, or with `*` a whole provider.
    resting: Mutex<HashMap<String, Instant>>,
    /// How often in a row a model was too slow.
    slow: Mutex<HashMap<String, u32>>,
    /// How soon a model usually begins, in seconds.
    pace: Mutex<HashMap<String, f32>>,
    /// Requests of so many bytes were too large for it.
    too_large: Mutex<HashMap<String, usize>>,
    /// Caught thinking while thinking is off, and passed over until then.
    thinkers: Mutex<HashMap<String, Instant>>,
}

fn key(provider: &str, model: &str) -> String {
    format!("{provider} {model}")
}

fn is_zero(price: &Value) -> bool {
    price.as_f64().or_else(|| price.as_str()?.parse().ok()) == Some(0.0)
}

/// Whether every price in there, however deep, is zero.
fn costs_nothing(cost: &Value) -> bool {
    match cost {
        Value::Object(parts) => parts.values().all(costs_nothing),
        Value::Array(parts) => parts.iter().all(costs_nothing),
        Value::Number(n) => n.as_f64() == Some(0.0),
        _ => true,
    }
}

/// The free chat models in a provider's own list.
fn free(provider: &str, list: &[Value]) -> Vec<Entry> {
    let usable = |m: &&Value| {
        let id = m["id"].as_str().unwrap_or_default().to_lowercase();
        let named = m["isFree"] == true || id.ends_with(":free") || id.ends_with("-free") || id.ends_with("/free");
        // The name alone is not enough: some are called free and have a price.
        let price = m["pricing"].is_null() || ["prompt", "completion"].iter().all(|n| is_zero(&m["pricing"][*n]));
        let tools = m["supported_parameters"].as_array().is_none_or(|p| p.iter().any(|p| p == "tools"));
        let long = m["context_length"].as_u64().or_else(|| m["limit"]["context"].as_u64()).is_none_or(|n| n as usize >= WINDOW);
        named && m["isFree"] != false && price && costs_nothing(&m["cost"])
            && tools && long && !NEVER.iter().any(|n| id.contains(n))
    };
    let sees = |m: &Value| {
        [&m["architecture"]["input_modalities"], &m["modalities"]["input"]].into_iter()
            .any(|kinds| kinds.as_array().is_some_and(|k| k.iter().any(|k| k.as_str().is_some_and(|k| k.starts_with("image")))))
    };
    list.iter().filter(usable)
        .map(|m| Entry { slot: ModelSlot { provider_id: provider.into(), model: m["id"].as_str().unwrap_or_default().into() }, sees: sees(m), own: false })
        .collect()
}

fn rank(entry: &Entry) -> (usize, usize) {
    if entry.own {
        return (0, 0);
    }
    let id = entry.slot.model.to_lowercase();
    let place = match LAST.iter().position(|n| id.contains(n)) {
        Some(at) => FIRST.len() + 1 + at,
        None => FIRST.iter().position(|n| id.contains(n)).unwrap_or(FIRST.len()),
    } + 1;
    let provider = &entry.slot.provider_id;
    let own = WITH_KEY.iter().position(|p| p["id"] == provider.as_str());
    (place, own.unwrap_or_else(|| WITH_KEY.len() + PROVIDERS.iter().position(|p| p == provider).unwrap_or(PROVIDERS.len())))
}

/// Whether the whole provider should rest, and for how long.
fn rest(failure: &Failure) -> (bool, Duration) {
    let minutes = |n: u64| Duration::from_secs(n * 60);
    let said = failure.said.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| said.contains(w));
    match failure.status.map(|s| s.as_u16()) {
        Some(429) if has(&["per-day", "per day", "daily", "promotion_model_limit", "freeusagelimit", "free usage limit"]) =>
            (true, failure.wait.unwrap_or(minutes(60)).clamp(minutes(1), minutes(24 * 60))),
        Some(429) if has(&["per-min", "per minute"]) => (true, minutes(1)),
        Some(429) => (false, failure.wait.unwrap_or(minutes(2)).clamp(Duration::from_secs(20), minutes(60))),
        Some(401 | 402) => (true, minutes(60)),
        // What Ultron sends is too much or not right for it, and stays so.
        Some(400 | 413 | 422) => (false, minutes(60)),
        Some(404 | 410) => (false, minutes(6 * 60)),
        Some(403) => (false, minutes(30)),
        _ if said == SLOW => (false, minutes(15)),
        // The connection is at fault, not the model.
        _ if said == OFFLINE => (false, Duration::from_secs(5)),
        _ => (false, minutes(2)),
    }
}

impl Lineup {
    pub fn open(path: PathBuf) -> Self {
        let saved: Option<Vec<Entry>> = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok());
        // Works without an account, until the lists have been read.
        let line = saved.filter(|l| !l.is_empty()).unwrap_or_else(|| {
            let seed = |p: &str, m: &str| Entry { slot: ModelSlot { provider_id: p.into(), model: m.into() }, sees: false, own: false };
            vec![seed("kilo", "kilo-auto/free"), seed("openrouter", "openrouter/free")]
        });
        Self { path, line: Mutex::new(line), resting: Default::default(), slow: Default::default(), pace: Default::default(), too_large: Default::default(), thinkers: Default::default() }
    }

    /// The next model for something spoken, where every second counts: the one
    /// that usually begins soonest. `size` is that of the request in bytes.
    pub fn next_for(&self, tried: &[ModelSlot], pictures: bool, thinking: &Thinking, quick: bool, size: usize) -> Option<Entry> {
        let mut passed = tried.to_vec();
        {
            let too_large = self.too_large.lock().unwrap();
            let line = self.line.lock().unwrap();
            passed.extend(line.iter().filter(|e| too_large.get(&key(&e.slot.provider_id, &e.slot.model)).is_some_and(|most| size >= *most)).map(|e| e.slot.clone()));
        }
        let first = self.next(&passed, pictures, thinking).or_else(|| self.next(tried, pictures, thinking))?;
        if !quick || pictures {
            return Some(first);
        }
        let now = Instant::now();
        // In the same order as `next`, or the two could wait for each other.
        let caught = self.thinkers.lock().unwrap();
        let resting = self.resting.lock().unwrap();
        let line = self.line.lock().unwrap();
        let left = |name: &str| resting.get(name).is_some_and(|t| *t > now);
        line.iter()
            .filter(|e| {
                let name = key(&e.slot.provider_id, &e.slot.model);
                !passed.contains(&e.slot) && !left(&name) && !left(&key(&e.slot.provider_id, "*"))
                    && (thinking.on() || !thinking.always(&e.slot.model) && !caught.get(&name).is_some_and(|t| *t > now))
            })
            .min_by(|a, b| self.pace(&a.slot).total_cmp(&self.pace(&b.slot)))
            .cloned()
            .or(Some(first))
    }

    fn pace(&self, slot: &ModelSlot) -> f32 {
        let measured = self.pace.lock().unwrap().get(&key(&slot.provider_id, &slot.model)).copied();
        // Known to be quick, until it is measured.
        measured.unwrap_or(match slot.provider_id.as_str() {
            "groq" | "cerebras" => 0.5,
            "google-free" if slot.model.contains("lite") => 1.0,
            _ => 2.5,
        })
    }

    fn measured(&self, slot: &ModelSlot, seconds: f32) {
        let before = self.pace(slot);
        self.pace.lock().unwrap().insert(key(&slot.provider_id, &slot.model), before * 0.6 + seconds * 0.4);
    }

    /// The next model to ask: the first that is not resting. If all are, the
    /// ones that rest the shortest get a few chances. Without thinking, the
    /// models that think anyway are never asked.
    pub fn next(&self, tried: &[ModelSlot], pictures: bool, thinking: &Thinking) -> Option<Entry> {
        let now = Instant::now();
        let caught = self.thinkers.lock().unwrap();
        let direct = !thinking.on();
        let thinks = |s: &ModelSlot| thinking.always(&s.model) || caught.get(&key(&s.provider_id, &s.model)).is_some_and(|t| *t > now);
        let resting = self.resting.lock().unwrap();
        let until = |e: &Entry| {
            [resting.get(&key(&e.slot.provider_id, &e.slot.model)), resting.get(&key(&e.slot.provider_id, "*"))]
                .into_iter().flatten().max().copied().filter(|t| *t > now)
        };
        let line = self.line.lock().unwrap();
        let left: Vec<&Entry> = line.iter().filter(|e| !tried.contains(&e.slot) && !(direct && thinks(&e.slot))).collect();
        let ready = || left.iter().filter(|e| until(e).is_none());
        let found = ready().find(|e| e.sees || !pictures).or_else(|| ready().next());
        match found {
            Some(entry) => Some((*entry).clone()),
            None if tried.len() < 3 => left.into_iter().min_by_key(|e| until(e)).cloned(),
            None => None,
        }
    }

    /// The next model for a question about a picture, by how exactly it can
    /// point at things. One that rests is only asked if none is ready.
    pub fn next_to_see(&self, tried: &[ModelSlot]) -> Option<ModelSlot> {
        let pace = self.pace.lock().unwrap().clone();
        let now = Instant::now();
        let resting = self.resting.lock().unwrap();
        let pace = |s: &ModelSlot| pace.get(&key(&s.provider_id, &s.model)).map_or(0, |p| (p * 10.0) as u32);
        // How long it still rests.
        let rests = |s: &ModelSlot| [key(&s.provider_id, &s.model), key(&s.provider_id, "*")].iter().filter_map(|k| resting.get(k)).map(|t| t.saturating_duration_since(now)).max().unwrap_or_default();
        let skill = |s: &ModelSlot| match POINTS_BADLY.iter().any(|n| s.model.contains(n)) {
            true => POINTS.len() + 1,
            // The first two are equally good; the quicker one is asked.
            false => POINTS.iter().position(|n| s.model.contains(n)).unwrap_or(POINTS.len()).max(1),
        };
        self.line.lock().unwrap().iter().filter(|e| e.sees && !tried.contains(&e.slot)).map(|e| &e.slot).min_by_key(|s| (rests(s), skill(s), pace(s))).cloned()
    }

    /// Whether a model is one of the most exact and can be asked now.
    fn is_exact(&self, slot: &ModelSlot) -> bool {
        let resting = self.resting.lock().unwrap();
        let ready = [key(&slot.provider_id, &slot.model), key(&slot.provider_id, "*")].iter().filter_map(|k| resting.get(k)).all(|until| *until <= Instant::now());
        ready && POINTS[..2].iter().any(|n| slot.model.contains(n))
    }

    /// Different models for a question to several.
    pub fn several(&self, count: usize, thinking: &Thinking) -> Vec<ModelSlot> {
        let family = |s: &ModelSlot| s.model.rsplit('/').next().unwrap_or_default().split('-').next().unwrap_or_default().to_lowercase();
        let (mut tried, mut seats): (Vec<ModelSlot>, Vec<ModelSlot>) = Default::default();
        let size = self.line.lock().unwrap().len();
        while seats.len() < count && tried.len() < size {
            let Some(entry) = self.next(&tried, false, thinking) else { break };
            if !seats.iter().any(|s| family(s) == family(&entry.slot)) {
                seats.push(entry.slot.clone());
            }
            tried.push(entry.slot);
        }
        seats
    }

    /// `size` is that of the request in bytes.
    pub fn refused_size(&self, slot: &ModelSlot, size: usize) {
        self.too_large.lock().unwrap().entry(key(&slot.provider_id, &slot.model)).and_modify(|s| *s = size.min(*s)).or_insert(size);
    }

    /// It began to answer after so long.
    pub fn answered(&self, slot: &ModelSlot, after: Duration) {
        self.measured(slot, after.as_secs_f32());
        self.slow.lock().unwrap().remove(&key(&slot.provider_id, &slot.model));
    }

    pub fn failed(&self, slot: &ModelSlot, failure: &Failure) {
        if failure.said == THINKS {
            println!("{} {} thinks; next model", slot.provider_id, slot.model);
            let day = Duration::from_secs(24 * 3600);
            self.thinkers.lock().unwrap().insert(key(&slot.provider_id, &slot.model), Instant::now() + day);
            return;
        }
        if failure.said == SLOW {
            self.measured(slot, 9.0);
        }
        // Only that request was too large; `refused_size` remembers it.
        if failure.status == Some(StatusCode::PAYLOAD_TOO_LARGE) {
            println!("{} {} takes only smaller requests; next model", slot.provider_id, slot.model);
            return;
        }
        let (mut all, mut time) = rest(failure);
        // Google counts for each model alone: one that is used up for today says
        // nothing about the others.
        if failure.status == Some(StatusCode::TOO_MANY_REQUESTS) && slot.provider_id.starts_with("google") {
            all = false;
        }
        // A small server falls asleep when nobody asks. The question wakes it,
        // so it is soon worth asking again.
        if failure.said == SLOW && self.line.lock().unwrap().iter().any(|e| e.own && e.slot == *slot) {
            time = Duration::from_secs(60);
        }
        // Slow time after time: asked less and less often.
        if failure.said == SLOW {
            let mut slow = self.slow.lock().unwrap();
            let times = slow.entry(key(&slot.provider_id, &slot.model)).or_insert(0);
            time = (time * (1 << (*times).min(4))).min(Duration::from_secs(4 * 3600));
            *times += 1;
        }
        // Never the provider's words: they can hold account details.
        eprintln!("{} {} did not answer ({}); next model", slot.provider_id, slot.model,
            failure.status.map_or_else(|| if [OFFLINE, SLOW].contains(&failure.said.as_str()) { failure.said.clone() } else { "error".into() }, |s| s.to_string()));
        self.resting.lock().unwrap().insert(key(&slot.provider_id, if all { "*" } else { &slot.model }), Instant::now() + time);
    }

    /// What to tell the user once no model is left.
    pub fn excuse(&self, last: Option<&Failure>) -> String {
        if last.is_some_and(|f| f.said == OFFLINE) {
            return "I can't reach the internet. Check the connection and ask again.".into();
        }
        let soonest = self.resting.lock().unwrap().values().filter_map(|t| t.checked_duration_since(Instant::now())).min();
        let minutes = soonest.map_or(1, |t| t.as_secs() / 60 + 1);
        let when = if minutes == 1 { "a minute".to_string() } else { format!("{minutes} minutes") };
        format!("All free models are busy or used up right now. Ask again in about {when}.")
    }

    fn set(&self, provider: &str, found: Vec<Entry>) {
        let mut line = self.line.lock().unwrap();
        line.retain(|e| e.slot.provider_id != provider);
        line.extend(found);
        line.sort_by_key(rank);
    }
}

/// Puts the models of every provider in line that the user has a key for.
pub fn use_keys(app: &App) {
    for provider in WITH_KEY.iter() {
        let id = provider["id"].as_str().unwrap_or_default();
        let ready = app.providers.endpoint(id).is_ok_and(|e| e.api_key.is_some());
        let models = provider["free_models"].as_array().into_iter().flatten().filter(|_| ready);
        let entry = |model: &str, sees| Entry { slot: ModelSlot { provider_id: id.into(), model: model.into() }, sees, own: false };
        let mut models: Vec<Entry> = models.map(|m| entry(m["id"].as_str().unwrap_or_default(), m["sees"] == true)).collect();
        // What has become free there since.
        for model in app.offers.models_at(provider["base_url"].as_str().filter(|_| ready).unwrap_or_default()) {
            let lower = model.to_lowercase();
            if !NEVER.iter().chain(&LAST).any(|n| lower.contains(n)) && !models.iter().any(|m| m.slot.model == model) {
                models.push(entry(&model, false));
            }
        }
        app.lineup.set(id, models);
    }
    app.lineup.line.lock().unwrap().retain(|e| !e.own);
    for server in own_servers(app) {
        let id = server["id"].as_str().unwrap_or_default();
        app.lineup.set(id, own_entries(&server));
    }
}

/// Servers of the user's own: files in `<data-dir>/providers` marked `own_server`.
fn own_servers(app: &App) -> Vec<Value> {
    app.providers.list().into_iter().filter(|p| p["own_server"] == true && p["enabled"] != false).collect()
}

/// Its models that were found to work. One that cannot use tools would only
/// talk about doing things, so it stays out.
fn own_entries(server: &Value) -> Vec<Entry> {
    let id = server["id"].as_str().unwrap_or_default();
    server["extra_models"].as_array().into_iter().flatten()
        .filter_map(|m| m["id"].as_str())
        .filter(|m| server["tried_out"][*m]["tools"] == true && server["api_key"] != "")
        .map(|m| Entry {
            slot: ModelSlot { provider_id: id.into(), model: m.into() },
            sees: server["tried_out"][m]["sees"] == true,
            own: true,
        })
        .collect()
}

/// What a trial says about a model, or nothing if it was only a bad moment.
fn verdict(outcome: &Result<(bool, bool), Failure>) -> Option<Value> {
    match outcome {
        Ok((tools, sees)) => Some(json!({"tools": tools, "sees": sees,
            "said": match (tools, sees) {
                (true, true) => "ready, and it can see the screen",
                (true, false) => "ready, but it cannot see pictures",
                (false, _) => "can only chat, so it is left out",
            }})),
        Err(f) if f.said == THINKS => Some(json!({"tools": false, "said": "always thinks first, so it is left out"})),
        Err(f) => match f.status.map(|s| s.as_u16()) {
            Some(401 | 403) => Some(json!({"tools": false, "refused": true, "said": "the key was refused"})),
            Some(400 | 404 | 422) => Some(json!({"tools": false, "said": "the server does not accept it"})),
            _ => None,
        },
    }
}

/// Tries every model of the user's own server. Fails if the key is refused.
pub async fn try_own(app: &App, id: &str) -> Result<(), String> {
    let server = app.providers.view(id).map_err(|(_, why)| why)?;
    let models: Vec<String> = server["extra_models"].as_array().into_iter().flatten()
        .filter_map(|m| m["id"].as_str().map(String::from)).collect();
    let mut tried = server["tried_out"].as_object().cloned().unwrap_or_default();
    let mut refused = !models.is_empty();
    // One after the other: a small server may not manage several at once.
    for model in models {
        let slot = ModelSlot { provider_id: id.into(), model: model.clone() };
        let outcome = crate::chat::try_out(app, &slot).await;
        let found = verdict(&outcome);
        println!("{id} {model}: {}", found.as_ref().map_or("no answer", |v| v["said"].as_str().unwrap_or_default()));
        refused &= found.as_ref().is_some_and(|v| v["refused"] == true);
        match found {
            Some(found) => _ = tried.insert(model, found),
            None => _ = tried.entry(model).or_insert_with(|| json!({"tools": false, "said": "did not answer; tried again at the next start"})),
        }
        if refused {
            break;
        }
    }
    if refused {
        return Err("The server refused this key.".into());
    }
    app.providers.update(id, |p| { p["tried_out"] = Value::Object(tried); Ok(()) }).map_err(|(_, why)| why)?;
    use_keys(app);
    Ok(())
}

/// The user changed a key: what it was refused for no longer counts.
pub fn key_changed(app: &App, provider: &str) {
    let of = format!("{provider} ");
    app.lineup.resting.lock().unwrap().retain(|k, _| !k.starts_with(&of));
    use_keys(app);
}

static OPENROUTER: LazyLock<Value> = LazyLock::new(|| {
    json!({"id": "openrouter", "name": "OpenRouter", "key_page": "https://openrouter.ai/settings/keys", "note": "No card. 50 requests a day."})
});

fn own_note(server: &Value) -> String {
    let said: Vec<String> = server["extra_models"].as_array().into_iter().flatten()
        .filter_map(|m| m["id"].as_str())
        .filter_map(|m| Some(format!("{m}: {}.", server["tried_out"][m]["said"].as_str()?)))
        .collect();
    if said.is_empty() { "Your own server. Its models are tried when you add the key.".into() } else { said.join(" ") }
}

/// The user's own servers, and the providers they can add with a free key.
pub fn accounts(app: &App) -> Value {
    let own = own_servers(app).into_iter().map(|p| json!({"id": p["id"], "name": p["name"], "note": own_note(&p),
        "key_page": "", "needs_account": false, "added": p["api_key"] != ""}));
    own.chain(std::iter::once(&*OPENROUTER).chain(WITH_KEY.iter()).map(|p| {
        let id = p["id"].as_str().unwrap_or_default();
        json!({"id": id, "name": p["name"], "note": p["note"], "key_page": p["key_page"],
               "needs_account": p["needs_account"] == true,
               "added": app.providers.endpoint(id).is_ok_and(|e| e.api_key.is_some())})
    })).collect()
}

/// The address for an account of the user's, where it is part of one.
pub fn address(provider: &str, account: &str) -> Result<Option<String>, &'static str> {
    let Some(url) = WITH_KEY.iter().find(|p| p["id"] == provider).and_then(|p| p["base_url"].as_str()).filter(|u| u.contains("{account_id}")) else {
        return Ok(None);
    };
    if account.len() != 32 || !account.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("The account ID has 32 letters and digits. It is on the overview page of your Cloudflare account.");
    }
    Ok(Some(url.replace("{account_id}", account)))
}

pub fn is_own(app: &App, id: &str) -> bool {
    own_servers(app).iter().any(|p| p["id"] == id)
}

pub fn is_account(id: &str) -> bool {
    id == "openrouter" || WITH_KEY.iter().any(|p| p["id"] == id)
}

/// Reads the providers' lists now and every few hours.
pub async fn keep_fresh(app: std::sync::Arc<App>) {
    use_keys(&app);
    // Wakes the user's own servers, and sees what they can do today.
    let own = app.clone();
    tokio::spawn(async move {
        for server in own_servers(&own).iter().filter(|p| p["api_key"] != "") {
            let id = server["id"].as_str().unwrap_or_default();
            if let Err(why) = try_own(&own, id).await {
                eprintln!("{id}: {why}");
            }
        }
    });
    loop {
        let mut read = 0;
        for provider in PROVIDERS {
            let Ok(endpoint) = app.providers.endpoint(provider) else {
                app.lineup.set(provider, Vec::new());
                continue;
            };
            let Ok(response) = endpoint.models(&app.http).timeout(Duration::from_secs(30)).send().await else { continue };
            let Ok(body) = response.json::<Value>().await else { continue };
            let found = body["data"].as_array().or_else(|| body.as_array()).map(|list| free(provider, list)).unwrap_or_default();
            if !found.is_empty() {
                read += 1;
                app.lineup.set(provider, found);
            }
        }
        let line = app.lineup.line.lock().unwrap().clone();
        println!("{} free models in line", line.len());
        if let Ok(bytes) = serde_json::to_vec_pretty(&line) {
            let _ = fs::write(&app.lineup.path, bytes);
        }
        // Without a connection, look again soon.
        tokio::time::sleep(if read == 0 { Duration::from_secs(60) } else { REFRESH }).await;
    }
}

/// One answer without tools, from `first` or whichever model works.
pub async fn ask(app: &App, first: Option<ModelSlot>, messages: Value) -> Result<(ModelSlot, String), String> {
    let mut tried: Vec<ModelSlot> = Vec::new();
    let mut last = None;
    let mut first = first;
    while let Some(slot) = first.take().or_else(|| app.lineup.next(&tried, false, &app.thinking).map(|e| e.slot)) {
        match tokio::time::timeout(ANSWER, answer(app, &slot, &messages)).await.unwrap_or_else(|_| Err(Failure::new(SLOW))) {
            Ok(text) => return Ok((slot, text)),
            Err(failure) => {
                app.lineup.failed(&slot, &failure);
                last = Some(failure);
            }
        }
        tried.push(slot);
    }
    Err(app.lineup.excuse(last.as_ref()))
}

/// A quick judgement on a sentence. None if no model good at that answers soon.
pub async fn sort(app: &App, messages: &Value) -> Option<String> {
    for name in SORTS {
        let ready = |s: &ModelSlot| {
            let resting = app.lineup.resting.lock().unwrap();
            [key(&s.provider_id, &s.model), key(&s.provider_id, "*")].iter().filter_map(|k| resting.get(k)).all(|until| *until <= Instant::now())
        };
        let slot = app.lineup.line.lock().unwrap().iter().map(|e| e.slot.clone()).find(|s| s.model.contains(name) && ready(s));
        let Some(slot) = slot else { continue };
        match tokio::time::timeout(Duration::from_millis(2_500), answer(app, &slot, messages)).await {
            Ok(Ok(text)) => return Some(text),
            Ok(Err(failure)) => app.lineup.failed(&slot, &failure),
            Err(_) => {}
        }
    }
    None
}

/// An answer about a picture. The most exact two models are equally good, and
/// either can take ten times as long as usual: the second is asked soon after the
/// first, and the quicker answer counts. If both are slow, the next is asked
/// too. `tried` gets all that were asked. None if no model that sees is left.
pub async fn look(app: &App, messages: &Value, tried: &mut Vec<ModelSlot>) -> Option<(ModelSlot, String)> {
    use futures_util::StreamExt as _;
    const SEES: Duration = Duration::from_secs(25);
    // Most answers come after one to two seconds; one that does not is often slow
    // by many, while the next model answers at once.
    const PATIENCE: Duration = Duration::from_millis(2_800);
    const SOON: Duration = Duration::from_millis(1_200);
    let mut asked = futures_util::stream::FuturesUnordered::new();
    let mut waiting: Vec<(ModelSlot, Instant)> = Vec::new();
    loop {
        let next = if asked.len() < 3 { app.lineup.next_to_see(tried) } else { None };
        let more = next.is_some();
        if let Some(slot) = next {
            tried.push(slot.clone());
            waiting.push((slot.clone(), Instant::now()));
            asked.push(async move {
                let since = Instant::now();
                let said = tokio::time::timeout(SEES, answer(app, &slot, messages)).await.unwrap_or_else(|_| Err(Failure::new(SLOW)));
                (slot, said, since.elapsed())
            });
        } else if asked.is_empty() {
            return None;
        }
        let both = waiting.len() == 1 && app.lineup.next_to_see(tried).is_some_and(|n| app.lineup.is_exact(&n));
        let patience = if both { SOON } else { PATIENCE };
        tokio::select! {
            Some((slot, said, took)) = asked.next() => match said {
                Ok(text) => {
                    app.lineup.measured(&slot, took.as_secs_f32());
                    // One that was overtaken is asked later the next time.
                    for (other, since) in waiting.iter().filter(|(w, _)| *w != slot) {
                        app.lineup.measured(other, since.elapsed().as_secs_f32());
                    }
                    return Some((slot, text));
                }
                Err(failure) => {
                    waiting.retain(|(w, _)| *w != slot);
                    app.lineup.failed(&slot, &failure);
                }
            },
            () = tokio::time::sleep(patience), if more => {}
        }
    }
}

async fn answer(app: &App, slot: &ModelSlot, messages: &Value) -> Result<String, Failure> {
    let endpoint = app.providers.endpoint_for(slot).map_err(|e| Failure::new(e.to_string()))?;
    let response = thinking::send(app, slot, json!({"model": slot.model, "messages": messages})).await?;
    let reply: Value = response.json().await?;
    let said = &reply["choices"][0]["message"];
    if !app.thinking.on() && ["reasoning", "reasoning_content"].iter().any(|k| said[*k].as_str().is_some_and(|t| !t.trim().is_empty())) {
        return Err(Failure::new(THINKS));
    }
    let text = endpoint.protocol.reply_text(&reply);
    if text.trim().is_empty() { Err(Failure::new("an empty answer")) } else { Ok(text.trim().to_string()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(provider: &str, model: &str, sees: bool) -> Entry {
        Entry { slot: ModelSlot { provider_id: provider.into(), model: model.into() }, sees, own: false }
    }

    fn lineup(entries: Vec<Entry>) -> Lineup {
        Lineup { path: PathBuf::new(), line: Mutex::new(entries), resting: Default::default(), slow: Default::default(), pace: Default::default(), too_large: Default::default(), thinkers: Default::default() }
    }

    fn refused(status: u16, said: &str) -> Failure {
        Failure { status: StatusCode::from_u16(status).ok(), said: said.into(), wait: None }
    }

    #[test]
    fn a_used_up_google_model_does_not_stop_the_others() {
        let line = lineup(vec![entry("google-free", "gemini-3.8-flash", true), entry("google-free", "gemini-3.5-flash-lite", true), entry("openrouter", "a/x:free", true), entry("openrouter", "a/y:free", true)]);
        let slot = |p: &str, m: &str| ModelSlot { provider_id: p.into(), model: m.into() };
        let day = refused(429, "Quota exceeded: requests per day, limit: 20, model: gemini-3.8-flash");
        line.failed(&slot("google-free", "gemini-3.8-flash"), &day);
        assert!(line.is_exact(&slot("google-free", "gemini-3.5-flash-lite")));
        assert_eq!(line.next_to_see(&[]).unwrap().model, "gemini-3.5-flash-lite");
        // Where the account is counted, all of it rests.
        line.failed(&slot("openrouter", "a/x:free"), &day);
        assert!(line.resting.lock().unwrap().contains_key(&key("openrouter", "*")));
    }

    #[test]
    fn lets_only_free_chat_models_in() {
        let price = |p: &str| json!({"prompt": p, "completion": p});
        let tools = json!(["tools"]);
        let list = json!([
            {"id": "a/good:free", "pricing": price("0"), "supported_parameters": tools, "context_length": 200000, "architecture": {"input_modalities": ["text", "image"]}},
            {"id": "a/paid", "pricing": price("0.1"), "supported_parameters": tools},
            {"id": "a/sneaky:free", "pricing": price("0.0000014"), "supported_parameters": tools},
            {"id": "a/per-request", "pricing": price("0"), "isFree": false, "supported_parameters": tools},
            {"id": "a/not-for-all:free", "pricing": price("0"), "isFree": false, "supported_parameters": tools},
            {"id": "a/no-tools:free", "pricing": price("0"), "supported_parameters": []},
            {"id": "a/short:free", "pricing": price("0"), "supported_parameters": tools, "context_length": 8000},
            {"id": "google/lyria-4:free", "pricing": price("0"), "supported_parameters": tools},
            {"id": "open-free", "cost": {"input": 0, "output": 0}},
            {"id": "costly-free", "cost": {"text": {"input": {"price": 0}, "output": {"price": 1.5}}}}]);
        let found = free("p", list.as_array().unwrap());
        assert_eq!(found, [entry("p", "a/good:free", true), entry("p", "open-free", false)]);
    }

    fn quiet() -> Thinking {
        Thinking::open(PathBuf::from("no such file"))
    }

    #[test]
    fn asks_nobody_who_thinks_while_thinking_is_off() {
        let line = lineup(vec![entry("a", "flint-v1.1:free", false), entry("a", "sly", false), entry("a", "plain", false)]);
        let next = |tried: &[ModelSlot]| line.next(tried, false, &quiet()).map(|e| e.slot.model);
        assert_eq!(next(&[]).as_deref(), Some("sly"));
        line.failed(&entry("a", "sly", false).slot, &Failure::new(THINKS));
        assert_eq!(next(&[]).as_deref(), Some("plain"));
        assert_eq!(next(&[entry("a", "plain", false).slot]), None, "not even when nothing else is left");
    }

    #[test]
    fn puts_only_a_real_account_id_into_the_address() {
        assert_eq!(address("groq", ""), Ok(None));
        assert!(address("cloudflare", "../../evil").is_err() && address("cloudflare", "").is_err());
        let url = address("cloudflare", &"0a".repeat(16)).unwrap().unwrap();
        assert_eq!(url, format!("https://api.cloudflare.com/client/v4/accounts/{}/ai/v1", "0a".repeat(16)));
    }

    #[test]
    fn every_added_provider_is_safe_and_complete() {
        for p in WITH_KEY.iter() {
            assert!(["base_url", "key_page"].iter().all(|k| p[*k].as_str().is_some_and(|u| u.starts_with("https://"))), "{p}");
            assert!(p["free_models"].as_array().is_some_and(|m| !m.is_empty()) && !PROVIDERS.iter().any(|id| p["id"] == *id));
        }
    }

    #[test]
    fn moves_on_and_comes_back_in_order() {
        let line = lineup(vec![entry("a", "one", false), entry("a", "two", true), entry("b", "one", false)]);
        let next = |tried: &[ModelSlot], pictures| line.next(tried, pictures, &quiet()).map(|e| format!("{}/{}", e.slot.provider_id, e.slot.model)).unwrap_or_default();
        assert_eq!(next(&[], false), "a/one");
        assert_eq!(next(&[], true), "a/two", "pictures go to a model that sees");
        line.failed(&entry("a", "one", false).slot, &refused(404, "This model is unavailable for free"));
        assert_eq!(next(&[], false), "a/two", "one model is left out");
        line.failed(&entry("a", "two", false).slot, &refused(429, "Rate limit exceeded: free-models-per-day"));
        assert_eq!(next(&[], false), "b/one", "a day's limit counts for the provider");
        line.failed(&entry("b", "one", false).slot, &Failure::new(SLOW));
        assert_eq!(next(&[], false), "b/one", "if all rest, the first one back is asked");
        let all = [entry("a", "one", false).slot, entry("a", "two", false).slot, entry("b", "one", false).slot];
        assert_eq!(next(&all, false), "");
        assert!(line.excuse(None).contains("15 minutes") && !line.excuse(None).contains("429"));
        assert!(line.excuse(Some(&Failure::new(OFFLINE))).contains("internet"));
    }

    #[test]
    fn asks_the_quickest_first_when_something_was_spoken() {
        let entry = |p: &str, m: &str| Entry { slot: ModelSlot { provider_id: p.into(), model: m.into() }, sees: false, own: false };
        let line = lineup(vec![entry("kilo", "a"), entry("google-free", "b-lite"), entry("groq", "c")]);
        let next = |tried: &[ModelSlot], quick, size| line.next_for(tried, false, &quiet(), quick, size).unwrap().slot;
        assert_eq!((next(&[], false, 9).model.as_str(), next(&[], true, 9).model.as_str()), ("a", "c"));
        let groq = next(&[], true, 9);
        line.refused_size(&groq, 20_000);
        assert_eq!((next(&[], true, 30_000).model.as_str(), next(&[], true, 9_000).model.as_str()), ("b-lite", "c"));
        for _ in 0..4 {
            line.answered(&groq, Duration::from_secs(5));
        }
        assert_eq!(next(&[], true, 9).model, "b-lite", "it became slow");
        line.failed(&next(&[], true, 9), &Failure::new(SLOW));
        assert_eq!(next(&[], true, 9).model, "a");
    }

    #[test]
    fn asks_the_users_own_server_first_with_what_works_there() {
        let mut server = json!({"id": "mine", "api_key": "******", "extra_models": [{"id": "talker"}, {"id": "doer"}, {"id": "new"}],
            "tried_out": {"talker": verdict(&Ok((false, true))), "doer": verdict(&Ok((true, true)))}});
        let line = lineup(Vec::new());
        line.set("kilo", vec![entry("kilo", "nvidia/nemotron-3.5-lightning:free", false)]);
        line.set("mine", own_entries(&server));
        let first = line.next(&[], true, &quiet()).unwrap();
        assert_eq!((first.slot.model.as_str(), first.sees, line.line.lock().unwrap().len()), ("doer", true, 2));
        line.failed(&first.slot, &Failure::new(SLOW));
        let until = line.resting.lock().unwrap()["mine doer"];
        assert!(until <= Instant::now() + Duration::from_secs(60), "it was only asleep");
        server["api_key"] = json!("");
        assert!(own_entries(&server).is_empty());
        assert!(verdict(&Err(Failure::new(SLOW))).is_none(), "a bad moment changes nothing");
        assert_eq!(verdict(&Err(refused(401, ""))).unwrap()["refused"], true);
    }

    #[test]
    fn rests_as_long_as_the_reason_asks() {
        assert_eq!(rest(&refused(429, "PROMOTION_MODEL_LIMIT_REACHED")), (true, Duration::from_secs(3600)));
        assert!(!rest(&refused(429, "temporarily rate-limited upstream")).0);
        assert!(!rest(&refused(404, "No endpoints")).0 && rest(&refused(402, "credits")).0);
        let asked = Failure { wait: Some(Duration::from_secs(10 * 86400)), ..refused(429, "free-models-per-day") };
        assert_eq!(rest(&asked).1, Duration::from_secs(86400));
    }

    #[test]
    fn asks_the_one_that_points_best() {
        let line = Lineup::open(std::env::temp_dir().join("ultron-no-such-lineup.json"));
        line.set("groq", vec![entry("groq", "qwen/qwen3.8-27b", true)]);
        line.set("google-free", vec![entry("google-free", "gemini-3.1-flash-lite", true), entry("google-free", "gemini-3.5-flash-lite", true)]);
        line.set("x", vec![entry("x", "blind", false), entry("x", "new-one", true)]);
        let mut tried = Vec::new();
        while let Some(slot) = line.next_to_see(&tried) {
            tried.push(slot);
        }
        assert_eq!(tried.iter().map(|s| s.model.as_str()).collect::<Vec<_>>(), ["gemini-3.5-flash-lite", "gemini-3.1-flash-lite", "new-one", "qwen/qwen3.8-27b"]);
        line.failed(&tried[0], &Failure { status: Some(StatusCode::TOO_MANY_REQUESTS), said: String::new(), wait: None });
        assert_eq!(line.next_to_see(&[]).unwrap().model, "gemini-3.1-flash-lite");
        // All rest: better one of them than one that sees nothing.
        for slot in &tried[1..] {
            line.failed(slot, &Failure { status: Some(StatusCode::TOO_MANY_REQUESTS), said: String::new(), wait: None });
        }
        assert!(line.next_to_see(&[]).is_some() && line.next_to_see(&tried).is_none());
    }

    #[test]
    fn puts_good_models_first_and_asks_different_ones() {
        let line = lineup(Vec::new());
        line.set("kilo", vec![entry("kilo", "liquid/lfm-3-1.7b:free", false), entry("kilo", "x/brand-new:free", false), entry("kilo", "nvidia/nemotron-3.5-lightning:free", false)]);
        line.set("openrouter", vec![entry("openrouter", "z-ai/glm-5.2:free", false), entry("openrouter", "nvidia/nemotron-3.5-lightning:free", false)]);
        let order: Vec<String> = line.line.lock().unwrap().iter().map(|e| key(&e.slot.provider_id, &e.slot.model)).collect();
        assert_eq!(order, ["openrouter nvidia/nemotron-3.5-lightning:free", "kilo nvidia/nemotron-3.5-lightning:free",
            "openrouter z-ai/glm-5.2:free", "kilo x/brand-new:free", "kilo liquid/lfm-3-1.7b:free"]);
        let seats: Vec<String> = line.several(3, &quiet()).into_iter().map(|s| s.model).collect();
        assert_eq!(seats, ["nvidia/nemotron-3.5-lightning:free", "z-ai/glm-5.2:free", "x/brand-new:free"]);
    }
}

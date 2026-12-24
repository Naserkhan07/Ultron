//! Ultron on the user's phone, through a Telegram bot of their own. It is off
//! until the user pastes the bot's token, and it listens to one person only:
//! whoever sent the code shown on this PC. Everybody else is ignored.

use std::{fs, path::PathBuf, sync::{Arc, Mutex}, time::{Duration, Instant}};

use axum::{Json, Router, http::StatusCode, response::{IntoResponse, Response}, routing::get};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{App, api::{AppState, fail}, chat, context};

const SESSION: &str = "phone";
/// A code is good for this long and this many tries.
const CODE_FOR: Duration = Duration::from_secs(10 * 60);
const TRIES: u32 = 5;
/// Telegram's limit is 4096 characters.
const LONGEST: usize = 3_800;

#[derive(Serialize, Deserialize, Default, Clone)]
struct Saved {
    /// Encrypted like the keys of the models.
    #[serde(default)]
    token: String,
    #[serde(default)]
    bot: String,
    #[serde(default)]
    on: bool,
    /// The one who may give orders.
    #[serde(default)]
    owner: Option<i64>,
    #[serde(default)]
    owner_name: String,
}

struct Code {
    text: String,
    made: Instant,
    tries: u32,
}

pub struct Phone {
    path: PathBuf,
    saved: Mutex<Saved>,
    code: Mutex<Option<Code>>,
    /// Goes up when anything changes, so that the old listener ends.
    version: tokio::sync::watch::Sender<u64>,
    problem: Mutex<Option<String>>,
}

#[derive(Debug, PartialEq)]
enum Knock {
    Welcome,
    /// Wrong or nobody was expected: no answer, so nobody learns what this is.
    Ignore,
}

impl Phone {
    pub fn open(path: PathBuf) -> Self {
        let saved = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path, saved: Mutex::new(saved), code: Mutex::default(), version: tokio::sync::watch::Sender::new(0), problem: Mutex::default() }
    }

    fn change(&self, with: impl FnOnce(&mut Saved)) -> Result<(), String> {
        let mut saved = self.saved.lock().unwrap();
        let mut next = saved.clone();
        with(&mut next);
        let temp = self.path.with_extension("tmp");
        serde_json::to_vec(&next).map_err(std::io::Error::from).and_then(|b| fs::write(&temp, b)).and_then(|()| fs::rename(&temp, &self.path)).map_err(|e| format!("could not save: {e}"))?;
        *saved = next;
        Ok(())
    }

    fn new_code(&self) {
        let text = uuid::Uuid::new_v4().simple().to_string()[..8].to_uppercase();
        *self.code.lock().unwrap() = Some(Code { text, made: Instant::now(), tries: 0 });
    }

    fn code(&self) -> Option<String> {
        self.code.lock().unwrap().as_ref().filter(|c| c.made.elapsed() < CODE_FOR && c.tries < TRIES).map(|c| c.text.clone())
    }

    /// Someone unknown wrote: is it the code?
    fn knock(&self, said: &str) -> Knock {
        let mut held = self.code.lock().unwrap();
        let Some(code) = held.as_mut().filter(|c| c.made.elapsed() < CODE_FOR && c.tries < TRIES) else { return Knock::Ignore };
        let said: String = said.trim_start_matches("/start").chars().filter(char::is_ascii_alphanumeric).collect();
        if said.eq_ignore_ascii_case(&code.text) {
            *held = None;
            return Knock::Welcome;
        }
        // "/start" alone is how every Telegram chat begins.
        if !said.is_empty() {
            code.tries += 1;
        }
        Knock::Ignore
    }

    fn view(&self) -> Value {
        let saved = self.saved.lock().unwrap().clone();
        json!({"ready": !saved.token.is_empty(), "on": saved.on, "bot": saved.bot, "paired": saved.owner.is_some(), "name": saved.owner_name,
               "code": if saved.on && saved.owner.is_none() { self.code() } else { None }, "problem": *self.problem.lock().unwrap()})
    }
}

/// One call to Telegram. Its address holds the token, so errors never show it.
async fn call(app: &App, token: &str, method: &str, body: Value) -> Result<Value, String> {
    let reply = app.http.post(format!("https://api.telegram.org/bot{token}/{method}")).json(&body).send().await.map_err(|e| format!("Telegram cannot be reached: {}", e.without_url()))?;
    let answer: Value = reply.json().await.map_err(|e| format!("Telegram gave no answer: {}", e.without_url()))?;
    if answer["ok"] == true { Ok(answer["result"].clone()) } else { Err(answer["description"].as_str().unwrap_or("Telegram refused").to_string()) }
}

fn pieces(text: &str) -> Vec<String> {
    let mut rest = text.trim();
    let mut all = Vec::new();
    while !rest.is_empty() {
        let part = context::clip(rest, LONGEST);
        let end = if part.len() < rest.len() { part.rfind('\n').filter(|at| *at > LONGEST / 2).unwrap_or(part.len()) } else { part.len() };
        all.push(rest[..end].to_string());
        rest = rest[end..].trim_start();
    }
    all
}

async fn write(app: &App, token: &str, to: i64, text: &str) {
    for part in pieces(text) {
        if let Err(why) = call(app, token, "sendMessage", json!({"chat_id": to, "text": part})).await {
            eprintln!("phone: {why}");
        }
    }
}

/// Tells the paired phone something, if there is one.
pub fn send(app: &Arc<App>, text: String) {
    let saved = app.phone.saved.lock().unwrap().clone();
    let (true, Some(owner)) = (saved.on, saved.owner) else { return };
    let Some(token) = app.providers.reveal(&saved.token) else { return };
    let app = app.clone();
    tokio::spawn(async move { write(&app, &token, owner, &text).await });
}

/// Does what the phone asks and sends the answer.
async fn serve(app: Arc<App>, token: String, owner: i64, said: String) {
    let waiting = app.approvals.list(Some(SESSION));
    if let Some(first) = waiting.first() {
        let yes = ["yes", "y", "ok", "haan", "ha"].contains(&said.trim().to_lowercase().as_str());
        let no = ["no", "n", "nahi", "stop"].contains(&said.trim().to_lowercase().as_str());
        if yes || no {
            app.approvals.answer(first["request_id"].as_str().unwrap_or_default(), SESSION, yes);
        } else {
            write(&app, &token, owner, "Please answer yes or no first.").await;
        }
        return;
    }
    let chat_id = {
        let mut store = app.store.lock().unwrap();
        let id = store.find_or_create(SESSION, "default", "console", "From my phone");
        store.save();
        id
    };
    if ["stop", "/stop"].contains(&said.trim().to_lowercase().as_str()) {
        let run = app.runs.lock().unwrap().get(&chat_id).cloned();
        if let Some(run) = &run {
            run.stop();
        }
        write(&app, &token, owner, if run.is_some() { "Stopped." } else { "Nothing is running." }).await;
        return;
    }
    let turn = chat::Turn { chat_id: chat_id.clone(), session_id: SESSION.into(), text: said, attachments: Vec::new(), client_metadata: json!({"phone": true}), isolated: false, unattended: false };
    let Some(run) = chat::start(app.clone(), turn) else {
        write(&app, &token, owner, "I am still busy with your last message. Write stop to end it.").await;
        return;
    };
    let _ = call(&app, &token, "sendChatAction", json!({"chat_id": owner, "action": "typing"})).await;
    let end = run.wait();
    tokio::pin!(end);
    let mut asked = String::new();
    let failure = loop {
        tokio::select! {
            failure = &mut end => break failure,
            () = tokio::time::sleep(Duration::from_millis(700)) => {
                if let Some(question) = app.approvals.list(Some(SESSION)).first() {
                    let id = question["request_id"].as_str().unwrap_or_default();
                    if id != asked {
                        asked = id.to_string();
                        let what = format!("May I do this?\n{}\n{}\n\nAnswer yes or no.", question["findings_summary"].as_str().unwrap_or_default(), context::clip(question["exact_target"].as_str().unwrap_or_default(), 1_500));
                        write(&app, &token, owner, &what).await;
                    }
                }
            }
        }
    };
    let answer = {
        let mut store = app.store.lock().unwrap();
        store.get_mut(&chat_id).and_then(|chat| {
            let from = chat.messages.iter().rposition(|m| m["role"] == "user").map_or(0, |at| at + 1);
            chat.messages[from..].iter().rev().filter(|m| m["role"] == "assistant" && m["type"] == "message").map(context::message_text).find(|t| !t.trim().is_empty())
        })
    };
    let text = match (answer, failure) {
        (Some(answer), None) => answer,
        (Some(answer), Some(why)) => format!("{answer}\n\n{why}"),
        (None, Some(why)) => why,
        (None, None) => "Done.".into(),
    };
    write(&app, &token, owner, &text).await;
}

/// Asks Telegram for new messages, for as long as nothing changes.
async fn listen(app: Arc<App>, token: String) {
    // Orders sent while Ultron was away are old by now; they are not carried out.
    let mut next = match call(&app, &token, "getUpdates", json!({"offset": -1, "timeout": 0})).await {
        Ok(last) => last.as_array().and_then(|l| l.last()).and_then(|u| u["update_id"].as_i64()).map_or(0, |id| id + 1),
        Err(_) => 0,
    };
    loop {
        let news = match call(&app, &token, "getUpdates", json!({"offset": next, "timeout": 50, "allowed_updates": ["message"]})).await {
            Ok(news) => {
                *app.phone.problem.lock().unwrap() = None;
                news
            }
            Err(why) => {
                *app.phone.problem.lock().unwrap() = Some(why);
                tokio::time::sleep(Duration::from_secs(10)).await;
                continue;
            }
        };
        for update in news.as_array().into_iter().flatten() {
            next = next.max(update["update_id"].as_i64().unwrap_or(0) + 1);
            let message = &update["message"];
            // Only one person alone with the bot, never a group.
            let (Some(from), "private") = (message["from"]["id"].as_i64(), message["chat"]["type"].as_str().unwrap_or_default()) else { continue };
            let said = message["text"].as_str().unwrap_or_default().to_string();
            let owner = app.phone.saved.lock().unwrap().owner;
            if owner == Some(from) {
                if said.trim().is_empty() {
                    write(&app, &token, from, "I can only read text. Your phone's keyboard can write down what you say.").await;
                } else if said.trim() != "/start" {
                    tokio::spawn(serve(app.clone(), token.clone(), from, said));
                }
            } else if owner.is_none() && app.phone.knock(&said) == Knock::Welcome {
                let name = message["from"]["first_name"].as_str().unwrap_or("your phone").to_string();
                if app.phone.change(|s| { s.owner = Some(from); s.owner_name = name; }).is_ok() {
                    write(&app, &token, from, "Connected. Write what I should do on your PC, such as \"open Teams\" or \"battery\". Write stop to end what I am doing.").await;
                }
            }
        }
    }
}

/// Keeps the listener going, and starts it anew after a change.
pub fn start(app: Arc<App>) {
    tokio::spawn(async move {
        let mut changed = app.phone.version.subscribe();
        loop {
            let saved = app.phone.saved.lock().unwrap().clone();
            let token = saved.on.then(|| app.providers.reveal(&saved.token)).flatten().filter(|t| !t.is_empty());
            let listening = async {
                match token {
                    Some(token) => listen(app.clone(), token).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = listening => {}
                gone = changed.changed() => if gone.is_err() { return },
            }
        }
    });
}

async fn status(state: AppState) -> Json<Value> {
    Json(state.0.phone.view())
}

/// A new token, on or off, or a new pairing.
async fn change(state: AppState, Json(body): Json<Value>) -> Response {
    let app = &state.0;
    let result = async {
        if let Some(token) = body["token"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
            // It becomes part of an address.
            if !token.chars().all(|c| c.is_ascii_alphanumeric() || ":_-".contains(c)) {
                return Err("That is not a bot token. BotFather gives you one like 123456:ABC…".to_string());
            }
            let me = call(app, token, "getMe", json!({})).await.map_err(|e| format!("Telegram did not accept the token: {e}"))?;
            let hidden = app.providers.encrypt(token).map_err(|_| "the token could not be stored safely".to_string())?;
            let bot = me["username"].as_str().unwrap_or_default().to_string();
            app.phone.change(|s| *s = Saved { token: hidden, bot, on: true, ..Saved::default() })?;
            app.phone.new_code();
        }
        if let Some(on) = body["on"].as_bool() {
            app.phone.change(|s| s.on = on && !s.token.is_empty())?;
        }
        if body["pair"] == true {
            app.phone.change(|s| s.owner = None)?;
            app.phone.new_code();
        }
        app.phone.version.send_modify(|v| *v += 1);
        Ok(())
    };
    match result.await {
        Ok(()) => Json(app.phone.view()).into_response(),
        Err(why) => fail(StatusCode::UNPROCESSABLE_ENTITY, &why),
    }
}

async fn forget(state: AppState) -> Response {
    let app = &state.0;
    match app.phone.change(|s| *s = Saved::default()) {
        Ok(()) => {
            *app.phone.code.lock().unwrap() = None;
            app.phone.version.send_modify(|v| *v += 1);
            Json(app.phone.view()).into_response()
        }
        Err(why) => fail(StatusCode::INTERNAL_SERVER_ERROR, &why),
    }
}

pub fn routes() -> Router<Arc<App>> {
    Router::new().route("/phone", get(status).put(change).delete(forget))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_code_opens_the_door() {
        let phone = Phone::open(std::env::temp_dir().join(format!("ultron-phone-{}.json", uuid::Uuid::new_v4())));
        assert_eq!(phone.knock("anything"), Knock::Ignore);
        phone.new_code();
        let code = phone.code().unwrap();
        assert_eq!(phone.knock("/start"), Knock::Ignore);
        assert_eq!(phone.knock(&format!("/start {}", code.to_lowercase())), Knock::Welcome);
        // It works once.
        assert_eq!(phone.knock(&code), Knock::Ignore);
        phone.new_code();
        let code = phone.code().unwrap();
        for _ in 0..TRIES {
            assert_eq!(phone.knock("WRONG123"), Knock::Ignore);
        }
        assert_eq!(phone.knock(&code), Knock::Ignore);
        assert!(phone.code().is_none());
    }

    #[test]
    fn never_shows_the_token() {
        let path = std::env::temp_dir().join(format!("ultron-phone-{}.json", uuid::Uuid::new_v4()));
        let phone = Phone::open(path.clone());
        phone.change(|s| { s.token = "ENC:abc".into(); s.on = true; }).unwrap();
        assert!(!phone.view().to_string().contains("ENC:abc"));
        assert!(Phone::open(path.clone()).saved.lock().unwrap().on);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn long_answers_go_in_pieces() {
        let text = "line of text\n".repeat(700);
        let all = pieces(&text);
        assert!(all.len() > 1 && all.iter().all(|p| p.len() <= LONGEST));
        assert_eq!(all.iter().map(|p| p.matches("line").count()).sum::<usize>(), 700);
    }
}

//! What Ultron does itself, without a model: reminders, routines, learning by
//! watching, PC care, weather and the briefing. The same things are offered to
//! the model as tools, for when they are said in words not foreseen here.

use std::sync::{Arc, LazyLock};

use axum::{Json, Router, extract::Path, http::StatusCode, response::{IntoResponse, Response}, routing::{get, post, put}};
use chrono::Local;
use regex::Regex;
use serde_json::{Value, json};

use crate::{App, api::{AppState, fail}, briefing, care, hinglish, memory, offers, planner::{self, Kind, When}, routines::{self, Routine, Step}};

pub const REMINDER: &str = "reminder";
pub const ROUTINE: &str = "routine";
pub const CARE: &str = "pc_care";
pub const BRIEFING: &str = "briefing";
pub const WATCHING: &str = "learn_by_watching";

fn re(text: &str) -> Regex {
    Regex::new(&format!("(?i){text}")).unwrap()
}

pub enum Own {
    /// It is done: the tool to show, what for, and the answer.
    Done(&'static str, Value, Result<String, String>),
    Run(Routine),
}

#[derive(Debug, PartialEq, Clone)]
enum Ask {
    Slow,
    Battery,
    Space,
    Wifi,
    Health,
    /// The value, and whether it is added to what it is now.
    Brightness(i32, bool),
    Weather,
    News,
    Briefing,
    /// When, in the user's words.
    EveryBriefing(String),
    City(String),
    Watch,
    /// The name, if one was given.
    Learned(Option<String>),
    StopWatching,
}

static HEAD: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:ok(?:ay)?|hey|hi|hello|please|now|so|and|ultron|can you|could you|will you|would you|tell me)[\s,.!]+)+"));

/// `learning`: something was watched that is not saved yet.
fn read(text: &str, learning: bool) -> Option<Ask> {
    static ASKS: LazyLock<Vec<(Regex, Ask)>> = LazyLock::new(|| {
        const PC: &str = r"(?:(?:my|the|this|mera)\s+)?(?:pc|computer|laptop|system|machine)";
        vec![
            (re(&format!(r"^(?:why\s+is\s+{PC}\s+(?:so\s+|this\s+|very\s+)?(?:slow|hanging|lagging|stuck)\b.*|what(?:'s|\s+is)\s+(?:slowing\s+(?:down\s+)?{PC}(?:\s+down)?|making\s+{PC}\s+slow|using\s+(?:all\s+)?(?:my\s+|the\s+)?(?:memory|ram|cpu|processor))|{PC}\s+(?:itna\s+|bahut\s+)?(?:slow|hang)\s+(?:kyon?|kyun?|kyu|kyoon)\s*(?:hai|ho\s+raha\s+hai|chal\s+raha\s+hai)?|{PC}\s+is\s+(?:so\s+|very\s+)?slow)$")), Ask::Slow),
            (re(r"^(?:(?:how\s+much|what(?:'s|\s+is)?)\s+(?:the\s+|my\s+)?battery\b.{0,25}|(?:check\s+(?:the\s+|my\s+)?)?battery(?:\s+(?:level|percentage|status|left|kitni\s+(?:hai|bachi\s+hai|baaki\s+hai)))?)$"), Ask::Battery),
            (re(r"^(?:(?:how\s+much|what(?:'s|\s+is)?|check)\s+(?:the\s+|my\s+)?(?:free\s+|disk\s+|storage\s+)*(?:space|storage)\b.{0,40}|(?:disk|storage|free)\s+space|(?:kitni|kitna)\s+(?:space|jagah|storage)\s+(?:hai|bachi\s+hai|khali\s+hai|baaki\s+hai))$"), Ask::Space),
            (re(r"^(?:(?:how(?:'s|\s+is)|is|check)\s+(?:the\s+|my\s+)?(?:wi-?\s?fi|internet|network|connection)\b.{0,25}|(?:wi-?\s?fi|internet)\s+(?:status|speed|signal|kaisa\s+hai|chal\s+raha\s+hai(?:\s+kya)?))$"), Ask::Wifi),
            (re(&format!(r"^(?:how(?:'s|\s+is)\s+{PC}(?:\s+(?:doing|today))?|check\s+{PC}|{PC}\s+(?:health|status|check(?:up)?))$")), Ask::Health),
            (re(r"^(?:(?:turn|make)\s+(?:the\s+|it\s+)?(?:brightness\s+up|up\s+(?:the\s+)?brightness|(?:screen\s+)?brighter)|(?:increase|raise)\s+(?:the\s+|screen\s+)*brightness|brightness\s+(?:up|badhao|badha\s*do|zyada\s+karo)|(?:screen\s+)?brighter)$"), Ask::Brightness(20, true)),
            (re(r"^(?:(?:turn|make)\s+(?:the\s+|it\s+)?(?:brightness\s+down|down\s+(?:the\s+)?brightness|(?:screen\s+)?(?:dimmer|darker))|(?:decrease|lower|reduce|dim)\s+(?:the\s+|my\s+)?(?:screen(?:\s+brightness)?|brightness)|brightness\s+(?:down|kam\s+(?:karo|kar\s*do)|ghatao)|(?:screen\s+)?dimmer)$"), Ask::Brightness(-20, true)),
            (re(r"^(?:(?:full|max(?:imum)?)\s+brightness|brightness\s+(?:to\s+)?(?:full|max(?:imum)?|poori\s+karo))$"), Ask::Brightness(100, false)),
            (re(r"^(?:what(?:'s|\s+is)\s+the\s+(?:weather|temperature)(?:\s+(?:like|today|now|like\s+today|outside))?|how(?:'s|\s+is)\s+the\s+weather(?:\s+today)?|weather(?:\s+today)?|(?:aaj\s+(?:ka\s+)?)?(?:mausam|weather)\s+kaisa\s+hai|aaj\s+ka\s+mausam)$"), Ask::Weather),
            (re(r"^(?:what(?:'s|\s+is)\s+(?:in\s+)?the\s+(?:latest\s+)?news(?:\s+today)?|(?:read|give\s+me|show\s+me)\s+(?:the\s+)?(?:latest\s+|today's\s+)?(?:news|headlines)|(?:latest\s+|today's\s+)?(?:news|headlines)|aaj\s+ki\s+(?:news|khabar(?:en|ein)?)(?:\s+(?:batao|sunao))?)$"), Ask::News),
            (re(r"^(?:watch\s+(?:me|what\s+i(?:'m|\s+am)?\s+do(?:ing)?)(?:\s+(?:do\s+(?:this|it)|and\s+learn|now|carefully|once))*|watch\s+and\s+learn|learn\s+(?:this|from\s+me|by\s+watching(?:\s+me)?)(?:\s+task)?|(?:mujhe\s+)?dekh(?:o|\s+kar)?\s+(?:aur\s+)?(?:seekh|sikh)o?)$"), Ask::Watch),
        ]
    });
    static BRIGHT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:set|change|turn|put|make)\s+)?(?:the\s+|my\s+)?(?:screen\s+)?brightness\s+(?:(?:to|at)\s+)?(\d{1,3})\s*(?:%|percent)?(?:\s+(?:karo|kar\s*do|par\s+karo))?$"));
    static CITY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:my\s+city\s+is|i\s+live\s+in|i(?:'m|\s+am)\s+(?:living\s+)?in\s+the\s+city\s+of|set\s+my\s+city\s+to|main\s+(\S+)\s+mein\s+re?hta\s+(?:hu|hoon|hun))\s*(.*)$"));
    static BRIEF: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:good\s+morning|subah\s+ki\s+briefing|(?:give\s+me\s+|read\s+|start\s+|do\s+|schedule\s+|set\s+up\s+)?(?:my\s+|the\s+|a\s+)?(?:(?:daily|morning|today's)\s+)?brief(?:ing)?(?:\s+me)?|what(?:'s|\s+is)\s+my\s+day(?:\s+(?:like|look\s+like))?|how\s+does\s+my\s+day\s+look)(?P<when>\s+.*)?$")
    });
    static DONE: LazyLock<Regex> = LazyLock::new(|| {
        re(r#"^(?:(?:ok(?:ay)?\s+)?(?:i(?:'m|\s+am)\s+)?(?:done|finished)|that(?:'s|\s+is)\s+(?:it|all)|stop\s+watching|ho\s+gaya|bas)(?:[\s,.]+(?:and\s+)?(?:(?:call|name)\s+(?:it|this)|save\s+(?:it|this)(?:\s+as)?|it(?:'s|\s+is)\s+called|iska\s+naam)\s+["“']?(?P<n>.+?)["”']?)?(?:\s+(?:rakho|hai))?$|^(?:call|name)\s+(?:it|this)\s+["“']?(?P<n2>.+?)["”']?$|^save\s+(?:it|this)\s+as\s+["“']?(?P<n3>.+?)["”']?$"#)
    });
    if text.len() > 200 || text.contains('\n') {
        return None;
    }
    let text = text.trim().replace('\u{2019}', "'");
    let text = HEAD.replace(&text, "");
    let text = text.trim().trim_end_matches(['.', '!', '?', ' ']);
    if learning {
        if re(r"^(?:forget\s+(?:it|this|that)|cancel(?:\s+(?:it|this|that|learning|watching))?|never\s*mind)$").is_match(text) {
            return Some(Ask::StopWatching);
        }
        if let Some(m) = DONE.captures(text) {
            return Some(Ask::Learned(m.name("n").or(m.name("n2")).or(m.name("n3")).map(|n| n.as_str().trim().to_string())));
        }
    }
    if let Some((_, ask)) = ASKS.iter().find(|(phrase, _)| phrase.is_match(text)) {
        return Some(ask.clone());
    }
    if let Some(m) = BRIGHT.captures(text) {
        return Some(Ask::Brightness(m[1].parse().ok()?, false));
    }
    if let Some(m) = CITY.captures(text) {
        let name = m.get(1).or(m.get(2))?.as_str().trim().to_string();
        return (!name.is_empty() && name.split_whitespace().count() <= 4).then_some(Ask::City(name));
    }
    let m = BRIEF.captures(text)?;
    match m.name("when").map(|w| w.as_str().trim()).filter(|w| !w.is_empty()) {
        None => Some(Ask::Briefing),
        Some("now" | "today" | "please") => Some(Ask::Briefing),
        Some(when) => planner::read_time(when, Local::now()).map(|_| Ask::EveryBriefing(when.to_string())),
    }
}

fn set_briefing(app: &App, when: &When) -> Result<String, String> {
    // One briefing, not two.
    for (_, job) in planner::waiting(app).iter().filter(|(_, job)| job["meta"]["kind"] == Kind::Briefing.id()) {
        app.cron.forget(job["id"].as_str().unwrap_or_default())?;
    }
    planner::set(app, Kind::Briefing, when, "")?;
    let city = if app.home.city().is_none() { " Tell me your city too, such as \"my city is Hyderabad\", for the weather." } else { "" };
    Ok(format!("I will brief you {}. Ultron has to be running then.{city}", when.words(Local::now())))
}

/// Saves what was watched, or asks for its name.
fn learned(app: &App, name: Option<&str>) -> Result<String, String> {
    let (steps, remark) = app.watcher.stop();
    if steps.is_empty() {
        app.watcher.forget();
        return Err(format!("I saw nothing that I could learn.{remark}"));
    }
    let count: usize = steps.iter().map(|s| match s { Step::Say(_) | Step::Open { .. } => 0, Step::Act { commands, .. } => commands.len() }).sum();
    let Some(name) = name else {
        return Ok(format!("I learned {count} steps.{remark} What should I call it? Say \"call it\" and a name."));
    };
    app.routines.save(name, steps)?;
    app.watcher.forget();
    Ok(format!("Learned \"{name}\" with {count} steps.{remark} Say \"{name}\" and I will do it."))
}

fn remember(app: &App, name: &str, steps: Vec<Step>) -> Result<String, String> {
    let words = steps.iter().map(Step::words).collect::<Vec<_>>().join(", ");
    app.routines.save(name, steps)?;
    Ok(format!("Saved. When you say \"{name}\", I will {words}."))
}

/// Does what was said, if it is one of these things.
pub async fn answer(app: &App, said: &str) -> Option<Own> {
    let done = |tool: &'static str, args: Value, result: Result<String, String>| Some(Own::Done(tool, args, result));
    if let Some(routine) = app.routines.asked(said) {
        return Some(Own::Run(routine));
    }
    if let Some(answer) = memory::reply(&app.tools.workspace, said) {
        return done("remember", json!({"said": said}), Ok(answer));
    }
    if let Some(told) = memory::told(said).filter(|t| *t != memory::Told::Before) {
        return done("remember", json!({"note": said}), memory::keep(&app.tools.workspace, &told));
    }
    if let Some(result) = app.learned.answer(said) {
        return done(ROUTINE, json!({"said": said}), result);
    }
    if offers::asks(said) {
        return done("free_models", json!({"said": said}), Ok(offers::news(app)));
    }
    if let Some(wish) = routines::read(said) {
        let result = match wish {
            routines::Wish::Save { name, steps } => remember(app, &name, steps),
            routines::Wish::List => Ok(app.routines.list()),
            routines::Wish::Delete(name) => match app.routines.delete(&name) {
                Ok(true) => Ok(format!("The routine \"{name}\" is gone.")),
                Ok(false) => Err(format!("There is no routine called {name}. {}", app.routines.list())),
                Err(why) => Err(why),
            },
        };
        return done(ROUTINE, json!({"said": said}), result);
    }
    let now = Local::now();
    if let Some(wish) = planner::read(said, now) {
        let result = match wish {
            planner::Wish::Set { kind, when, what } => planner::set(app, kind, &when, &what).map(|()| {
                let when = when.words(now);
                match kind {
                    Kind::Alarm => format!("Alarm set {when}."),
                    Kind::Timer => format!("Timer set, it ends {when}."),
                    _ if hinglish::is_hindi(said) => format!("ठीक है, याद दिला दूँगा: {what}. ({when})"),
                    _ if what.is_empty() => format!("I will remind you {when}."),
                    _ => format!("I will remind you {when}: {what}."),
                }
            }),
            planner::Wish::NoTime(kind) => Err(format!("When? Say it with the time, such as \"{}\".", if kind == Kind::Timer { "set a timer for 10 minutes" } else if kind == Kind::Alarm { "wake me up at 6" } else { "remind me at 5 to call Rahul" })),
            planner::Wish::List => Ok(planner::list(app)),
            planner::Wish::Cancel(which) => planner::cancel(app, which.as_deref()),
            planner::Wish::Quiet => {
                app.notices.hush();
                Ok("Okay.".into())
            }
        };
        return done(REMINDER, json!({"said": said}), result);
    }
    match read(said, app.watcher.has_something())? {
        Ask::Slow => done(CARE, json!({"what": "slow"}), care::slow().await),
        Ask::Battery => done(CARE, json!({"what": "battery"}), Ok(care::battery())),
        Ask::Space => done(CARE, json!({"what": "space"}), care::space().await),
        Ask::Wifi => done(CARE, json!({"what": "wifi"}), Ok(care::wifi().await)),
        Ask::Health => done(CARE, json!({"what": "all"}), Ok(care::all().await)),
        Ask::Brightness(value, change) => done(CARE, json!({"what": "brightness", "value": value}), care::brightness(value, change).await),
        // Without a city a model can still search for it.
        Ask::Weather => match app.home.city() {
            Some(_) => done(BRIEFING, json!({"part": "weather"}), briefing::weather(app).await),
            None => None,
        },
        Ask::News => done(BRIEFING, json!({"part": "news"}), briefing::news().await),
        Ask::Briefing => done(BRIEFING, json!({}), Ok(briefing::compose(app).await)),
        Ask::EveryBriefing(when) => {
            let result = match planner::read_time(&when, now) {
                Some(time) => set_briefing(app, &time),
                None => return None,
            };
            done(BRIEFING, json!({"when": when}), result)
        }
        Ask::City(name) => done(BRIEFING, json!({"city": name}), app.home.set(&name).await.map(|c| format!("Your city is {}.", c.name))),
        Ask::Watch => done(WATCHING, json!({"action": "start"}), app.watcher.start()),
        Ask::Learned(name) => done(WATCHING, json!({"action": "save", "name": name}), learned(app, name.as_deref())),
        Ask::StopWatching => {
            app.watcher.forget();
            done(WATCHING, json!({"action": "forget"}), Ok("Forgotten.".into()))
        }
    }
}

pub fn is_own(tool: &str) -> bool {
    [REMINDER, ROUTINE, CARE, BRIEFING].contains(&tool)
}

pub fn definitions() -> Vec<Value> {
    let tool = |name: &str, about: &str, properties: Value, required: &[&str]| {
        json!({"type": "function", "function": {"name": name, "description": about, "parameters": {"type": "object", "properties": properties, "required": required}}})
    };
    vec![
        tool(REMINDER, "Reminders, alarms and timers that Ultron speaks aloud when they are due. set needs when, in plain English with day and time (\"tomorrow at 5 pm\", \"in 20 minutes\", \"every monday at 9 am\"), and text.",
            json!({"action": {"type": "string", "enum": ["set", "list", "cancel"]}, "kind": {"type": "string", "enum": ["reminder", "alarm", "timer"]},
                   "when": {"type": "string"}, "text": {"type": "string", "description": "What to remind of; for cancel, words of the reminder"}}), &["action"]),
        tool(ROUTINE, "The user's routines: a phrase that stands for several steps. save needs name and steps, each a plain request such as \"open Teams\". get returns the steps, for you to do.",
            json!({"action": {"type": "string", "enum": ["save", "get", "list", "delete"]}, "name": {"type": "string"}, "steps": {"type": "array", "items": {"type": "string"}}}), &["action"]),
        tool(CARE, "How this PC is doing, without a shell: slow (what uses processor and memory), space (free disk), battery, wifi, all, or brightness with value 5 to 100.",
            json!({"what": {"type": "string", "enum": ["slow", "space", "battery", "wifi", "all", "brightness"]}, "value": {"type": "integer"}}), &["what"]),
        tool(BRIEFING, "The user's briefing: weather, meetings, unread mail, reminders and news. With when (\"every day at 8 am\") it is spoken then.",
            json!({"part": {"type": "string", "enum": ["all", "weather", "news", "meetings"]}, "when": {"type": "string"}}), &[]),
    ]
}

/// The same for a model.
pub async fn run(app: &App, tool: &str, args: &Value) -> Result<String, String> {
    let text = |key: &str| args[key].as_str().unwrap_or_default().trim().to_string();
    match (tool, text(if tool == CARE { "what" } else { "action" }).as_str()) {
        (REMINDER, "set") => {
            let kind = match text("kind").as_str() { "alarm" => Kind::Alarm, "timer" => Kind::Timer, _ => Kind::Reminder };
            let now = Local::now();
            let when = planner::read_time(&text("when"), now).or_else(|| planner::read_time(&format!("at {}", text("when")), now)).or_else(|| planner::read_time(&format!("in {}", text("when")), now))
                .ok_or("the time was not understood; write it like \"tomorrow at 5 pm\" or \"in 20 minutes\"")?;
            planner::set(app, kind, &when, &text("text"))?;
            Ok(format!("Set {}.", when.words(now)))
        }
        (REMINDER, "cancel") => planner::cancel(app, Some(&text("text"))),
        (REMINDER, _) => Ok(planner::list(app)),
        (ROUTINE, "save") => remember(app, &text("name"), args["steps"].as_array().into_iter().flatten().filter_map(|s| s.as_str()).map(|s| Step::Say(s.into())).collect()),
        (ROUTINE, "get") => app.routines.asked(&text("name")).map(|r| format!("Do these steps now, in order:\n{}", r.steps.iter().map(Step::words).collect::<Vec<_>>().join("\n"))).ok_or_else(|| app.routines.list()),
        (ROUTINE, "delete") => app.routines.delete(&text("name")).map(|gone| if gone { "Deleted.".into() } else { "There is no such routine.".into() }),
        (ROUTINE, _) => Ok(app.routines.list()),
        (CARE, "slow") => care::slow().await,
        (CARE, "space") => care::space().await,
        (CARE, "battery") => Ok(care::battery()),
        (CARE, "wifi") => Ok(care::wifi().await),
        (CARE, "brightness") => care::brightness(args["value"].as_i64().ok_or("give a value from 5 to 100")? as i32, false).await,
        (CARE, _) => Ok(care::all().await),
        (BRIEFING, _) if !text("when").is_empty() => set_briefing(app, &planner::read_time(&text("when"), Local::now()).ok_or("the time was not understood")?),
        (BRIEFING, _) => match text("part").as_str() {
            "weather" => briefing::weather(app).await,
            "news" => briefing::news().await,
            "meetings" => Ok(briefing::meetings().await),
            _ => Ok(briefing::compose(app).await),
        },
        _ => Err(format!("unknown tool '{tool}'")),
    }
}

// The page with reminders and routines.

fn view(app: &App) -> Value {
    let reminders: Vec<Value> = planner::waiting(app).into_iter().map(|(at, job)| json!({
        "id": job["id"], "kind": job["meta"]["kind"], "text": job["text"], "when": When::Once(at).words(Local::now()), "repeats": job["schedule"]["type"] != "once",
    })).collect();
    let routines: Vec<Value> = app.routines.all().into_iter().map(|r| json!({"name": r.name, "steps": r.steps.iter().map(Step::words).collect::<Vec<_>>(), "learned": r.steps.iter().any(|s| matches!(s, Step::Act { .. }))})).collect();
    let tasks: Vec<Value> = app.learned.all().into_iter().rev().map(|w| json!({"name": w.asked, "steps": w.steps.iter().map(Step::words).collect::<Vec<_>>()})).collect();
    json!({"reminders": reminders, "routines": routines, "tasks": tasks, "watching": app.watcher.is_on(), "learned": app.watcher.has_something(), "city": app.home.city().map(|c| c.name)})
}

async fn day(state: AppState) -> Json<Value> {
    Json(view(&state.0))
}

/// A line from the page, in the same words one would say.
async fn say(state: AppState, Json(body): Json<Value>) -> Response {
    let said = body["text"].as_str().unwrap_or_default();
    match answer(&state.0, said).await {
        Some(Own::Done(_, _, Ok(answer))) => Json(json!({"said": answer, "day": view(&state.0)})).into_response(),
        Some(Own::Done(_, _, Err(why))) => fail(StatusCode::UNPROCESSABLE_ENTITY, &why),
        _ => fail(StatusCode::UNPROCESSABLE_ENTITY, "That was not understood. Write it like \"remind me at 5 to call Rahul\"."),
    }
}

async fn drop_reminder(state: AppState, Path(id): Path<String>) -> Response {
    // Only Ultron's own; other tasks have their own page.
    if !planner::waiting(&state.0).iter().any(|(_, job)| job["id"] == id.as_str()) {
        return fail(StatusCode::NOT_FOUND, "It is gone already");
    }
    match state.0.cron.forget(&id) {
        Ok(()) => Json(view(&state.0)).into_response(),
        Err(why) => fail(StatusCode::INTERNAL_SERVER_ERROR, &why),
    }
}

async fn save_routine(state: AppState, Json(body): Json<Value>) -> Response {
    let steps: Vec<Step> = body["steps"].as_str().unwrap_or_default().lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| Step::Say(l.into())).collect();
    match state.0.routines.save(body["name"].as_str().unwrap_or_default(), steps) {
        Ok(()) => Json(view(&state.0)).into_response(),
        Err(why) => fail(StatusCode::UNPROCESSABLE_ENTITY, &why),
    }
}

async fn drop_routine(state: AppState, Path(name): Path<String>) -> Response {
    match state.0.routines.delete(&name) {
        Ok(_) => Json(view(&state.0)).into_response(),
        Err(why) => fail(StatusCode::INTERNAL_SERVER_ERROR, &why),
    }
}

async fn drop_task(state: AppState, Json(body): Json<Value>) -> Response {
    if let Some(way) = state.0.learned.all().into_iter().find(|w| body["name"] == w.asked.as_str()) {
        state.0.learned.forget(&way);
    }
    Json(view(&state.0)).into_response()
}

async fn free_offers(state: AppState) -> Json<Value> {
    Json(json!({"said": offers::news(&state.0)}))
}

async fn hush(state: AppState) -> Json<Value> {
    Json(json!({"stopped": state.0.notices.hush()}))
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/day", get(day))
        .route("/day/say", post(say))
        .route("/day/reminders/{id}", axum::routing::delete(drop_reminder))
        .route("/day/routines", put(save_routine))
        .route("/day/routines/{name}", axum::routing::delete(drop_routine))
        .route("/day/tasks/forget", post(drop_task))
        .route("/free-offers", get(free_offers))
        .route("/day/hush", post(hush))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_everyday_words() {
        for (said, ask) in [
            ("Why is my laptop so slow?", Ask::Slow), ("mera laptop slow kyun hai", Ask::Slow), ("what's slowing down my PC?", Ask::Slow),
            ("How much battery is left?", Ask::Battery), ("battery kitni hai", Ask::Battery),
            ("how much free space do I have?", Ask::Space), ("check my wifi", Ask::Wifi), ("is the internet working?", Ask::Wifi), ("how is my PC doing", Ask::Health),
            ("set brightness to 50", Ask::Brightness(50, false)), ("brightness 70 percent", Ask::Brightness(70, false)), ("increase the brightness", Ask::Brightness(20, true)),
            ("brightness kam karo", Ask::Brightness(-20, true)), ("What's the weather today?", Ask::Weather), ("aaj ka mausam kaisa hai", Ask::Weather),
            ("read the news", Ask::News), ("Good morning, Ultron", Ask::Briefing), ("brief me", Ask::Briefing), ("give me my morning briefing", Ask::Briefing),
            ("brief me every morning at 8", Ask::EveryBriefing("every morning at 8".into())), ("my city is Hyderabad", Ask::City("Hyderabad".into())),
            ("watch me", Ask::Watch), ("watch me do this", Ask::Watch), ("learn this task", Ask::Watch),
        ] {
            let said = said.trim_end_matches(", Ultron");
            assert_eq!(read(said, false), Some(ask), "{said}");
        }
        for other in ["what's the weather in Paris tomorrow", "write a story about a battery", "is the internet good for children and society?", "good morning in French", "done", "open the weather app"] {
            assert_eq!(read(other, false), None, "{other}");
        }
    }

    #[test]
    fn ends_learning_only_while_it_learns() {
        assert_eq!(read("Done, call it monthly report.", true), Some(Ask::Learned(Some("monthly report".into()))));
        assert_eq!(read("I'm done", true), Some(Ask::Learned(None)));
        assert_eq!(read("call it invoice", true), Some(Ask::Learned(Some("invoice".into()))));
        assert_eq!(read("never mind", true), Some(Ask::StopWatching));
    }
}

//! Scheduled tasks: send a fixed text, or ask the agent, at set times.
//! QwenPaw's `jobs.json` is only read; changes and run history are saved in
//! `<data-dir>/cron.json`.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use chrono::{DateTime, Datelike, NaiveDateTime, TimeDelta, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{App, chat, context, store::now};

/// Runs remembered for each job.
const HISTORY: usize = 30;
const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    /// Whole job specs; `{"deleted": true}` hides one of QwenPaw's.
    #[serde(default)]
    jobs: Map<String, Value>,
    #[serde(default)]
    history: HashMap<String, Vec<Value>>,
}

/// When a job runs.
#[derive(Debug)]
enum Schedule {
    /// Minute, hour, day, month and weekday (Monday is bit 0) as bit sets.
    Cron([u64; 5], Tz),
    Once { at: DateTime<Utc>, every: Option<TimeDelta>, until: Option<DateTime<Utc>> },
}

/// A number or name in a cron field. Weekdays follow crontab: 0 and 7 are Sunday.
fn value(text: &str, field: usize) -> Result<u32, String> {
    let text = text.to_ascii_lowercase();
    let named = match field {
        3 => MONTHS.iter().position(|m| *m == text).map(|i| i as u32 + 1),
        4 => DAYS.iter().position(|d| *d == text).map(|i| i as u32),
        _ => None,
    };
    named.or_else(|| text.parse().ok()).ok_or_else(|| format!("'{text}' is not understood in a cron expression"))
}

fn field(text: &str, index: usize) -> Result<u64, String> {
    let (low, high) = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 6)][index];
    // Weekdays are stored counting from Monday, as QwenPaw's scheduler does.
    let weekday = |n: u32| (n + 6) % 7;
    let mut set = 0u64;
    for part in text.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => (range, step.parse::<u32>().ok().filter(|s| *s > 0).ok_or("a step must be a number")?),
            None => (part, 1),
        };
        let (from, to) = if range == "*" {
            (low, high)
        } else {
            let (from, to) = match range.split_once('-') {
                Some((a, b)) => (value(a, index)?, Some(value(b, index)?)),
                None => (value(range, index)?, None),
            };
            let valid = |n: u32| (low..=if index == 4 { 7 } else { high }).contains(&n);
            if !valid(from) || to.is_some_and(|t| !valid(t)) {
                return Err(format!("'{part}' is out of range"));
            }
            // "5/10" means from 5 to the end.
            let to = to.unwrap_or(if step > 1 { high } else { from });
            if index == 4 { (weekday(from), weekday(to)) } else { (from, to) }
        };
        if index != 4 && from > to {
            return Err(format!("'{part}' counts backwards"));
        }
        // A weekday range such as sat-mon wraps around the week.
        let length = if from <= to { to - from } else { to + 7 - from };
        for offset in (0..=length).step_by(step as usize) {
            set |= 1 << if index == 4 { (from + offset) % 7 } else { from + offset };
        }
    }
    Ok(set)
}

/// Five fields; shorter forms leave out the minute, then the hour. Weekday
/// numbers become names so they mean the same everywhere.
pub fn normalize(cron: &str) -> Result<String, String> {
    let mut parts: Vec<String> = cron.split_whitespace().map(String::from).collect();
    match parts.len() {
        5 => {}
        4 => parts.insert(0, "0".into()),
        3 => parts.splice(0..0, ["0".into(), "0".into()]).for_each(drop),
        _ => return Err("a cron expression needs 5 fields; seconds are not supported".into()),
    }
    let name = |n: &str| n.parse::<usize>().ok().filter(|n| *n <= 7).map_or(n.to_string(), |n| DAYS[n % 7].into());
    parts[4] = parts[4]
        .split(',')
        .map(|part| {
            let (range, step) = part.split_once('/').map_or((part, None), |(r, s)| (r, Some(s)));
            let range = range.split('-').map(name).collect::<Vec<_>>().join("-");
            step.map_or(range.clone(), |s| format!("{range}/{s}"))
        })
        .collect::<Vec<_>>()
        .join(",");
    for (index, part) in parts.iter().enumerate() {
        field(part, index)?;
    }
    Ok(parts.join(" "))
}

/// A time with an offset, or a local time in the job's timezone.
fn moment(text: &str, zone: Tz) -> Option<DateTime<Utc>> {
    if let Ok(time) = DateTime::parse_from_rfc3339(text) {
        return Some(time.with_timezone(&Utc));
    }
    let local = ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M"]
        .iter()
        .find_map(|format| NaiveDateTime::parse_from_str(text, format).ok())?;
    zone.from_local_datetime(&local).earliest().map(|t| t.with_timezone(&Utc))
}

impl Schedule {
    fn parse(spec: &Value) -> Result<Self, String> {
        let name = spec["timezone"].as_str().filter(|z| !z.is_empty()).unwrap_or("UTC");
        let zone: Tz = name.parse().map_err(|_| format!("unknown timezone '{name}'"))?;
        if spec["type"].as_str().unwrap_or("cron") == "cron" {
            let text = normalize(spec["cron"].as_str().unwrap_or_default())?;
            let mut sets = [0; 5];
            for (index, part) in text.split(' ').enumerate() {
                sets[index] = field(part, index)?;
            }
            return Ok(Self::Cron(sets, zone));
        }
        let at = spec["run_at"].as_str().and_then(|t| moment(t, zone)).ok_or("run_at is missing or not a time")?;
        let every = spec["repeat_every_days"].as_i64().filter(|d| (1..=36_500).contains(d)).map(TimeDelta::days);
        let until = match (every, spec["repeat_end_type"].as_str()) {
            (Some(_), Some("until")) => {
                let end = spec["repeat_until"].as_str().and_then(|t| moment(t, zone)).ok_or("repeat_until is missing")?;
                if end <= at {
                    return Err("repeat_until must be later than run_at".into());
                }
                Some(end)
            }
            (Some(every), Some("count")) => {
                let count = spec["repeat_count"].as_i64().filter(|c| (1..=100_000).contains(c));
                let count = count.ok_or("repeat_count is missing")?;
                Some(at + every * (count - 1) as i32)
            }
            _ => None,
        };
        Ok(Self::Once { at, every, until })
    }

    /// The first run strictly after `after`.
    fn next(&self, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self {
            Self::Once { at, every, until } => {
                if *at > after {
                    return Some(*at);
                }
                let every = (*every)?;
                let passed = (after - *at).num_seconds() / every.num_seconds() + 1;
                let next = *at + every * i32::try_from(passed).ok()?;
                until.is_none_or(|end| next <= end).then_some(next)
            }
            Self::Cron([minutes, hours, days, months, weekdays], zone) => {
                let has = |set: &u64, n: u32| set & (1 << n) != 0;
                let mut date = after.with_timezone(zone).date_naive();
                // Far enough to reach the next 29 February.
                for _ in 0..366 * 8 {
                    // Day and weekday must both match, as in QwenPaw.
                    if has(months, date.month()) && has(days, date.day()) && has(weekdays, date.weekday().num_days_from_monday()) {
                        for hour in (0..24).filter(|h| has(hours, *h)) {
                            for minute in (0..60).filter(|m| has(minutes, *m)) {
                                // Times skipped by a clock change do not exist.
                                let time = zone.from_local_datetime(&date.and_hms_opt(hour, minute, 0)?).earliest();
                                if let Some(time) = time.map(|t| t.with_timezone(&Utc)).filter(|t| *t > after) {
                                    return Some(time);
                                }
                            }
                        }
                    }
                    date = date.succ_opt()?;
                }
                None
            }
        }
    }
}

/// Check a job sent by the page and fill in what it left out.
pub fn prepare(mut job: Value) -> Result<Value, String> {
    if job["name"].as_str().is_none_or(|n| n.trim().is_empty()) {
        return Err("the task needs a name".into());
    }
    let schedule = &mut job["schedule"];
    if schedule["type"].as_str().unwrap_or("cron") == "cron" {
        schedule["cron"] = json!(normalize(schedule["cron"].as_str().unwrap_or_default())?);
    }
    Schedule::parse(&job["schedule"])?;

    let task = job["task_type"].as_str().unwrap_or("agent").to_string();
    match task.as_str() {
        "text" if job["text"].as_str().is_none_or(|t| t.trim().is_empty()) => return Err("the text is empty".into()),
        "text" => {}
        "agent" if prompt(&job).trim().is_empty() => return Err("the request has no text".into()),
        "agent" => {}
        _ => return Err("task_type must be text or agent".into()),
    }
    job["task_type"] = json!(task);
    if job["dispatch"]["channel"].as_str().is_some_and(|c| c != "console") {
        return Err("only the console channel works so far".into());
    }
    let target = &job["dispatch"]["target"];
    if !target["user_id"].is_string() || !target["session_id"].is_string() {
        return Err("the task needs a target user and session".into());
    }
    job["dispatch"]["channel"] = json!("console");
    if !job["enabled"].is_boolean() {
        job["enabled"] = json!(true);
    }
    let defaults = json!({"max_concurrency": 1, "timeout_seconds": 120, "misfire_grace_seconds": 600,
                          "share_session": false, "tool_safety": false});
    for (key, fallback) in defaults.as_object().into_iter().flatten() {
        if job["runtime"][key].is_null() {
            job["runtime"][key] = fallback.clone();
        }
    }
    if !job["save_result_to_inbox"].is_boolean() {
        job["save_result_to_inbox"] = json!(!(task == "text" && job["schedule"]["type"] != "once"));
    }
    if !job["meta"].is_object() {
        job["meta"] = json!({});
    }
    Ok(job)
}

/// The message an agent task sends: a string, or the last user message's text.
fn prompt(job: &Value) -> String {
    let input = &job["request"]["input"];
    match input {
        Value::String(text) => text.clone(),
        _ => input.as_array().and_then(|list| list.last()).map(context::message_text).unwrap_or_default(),
    }
}

/// A short, plain piece of a session id.
fn part(text: &str) -> String {
    let clean: String = text.chars()
        .map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '-' })
        .take(40)
        .collect();
    if clean.is_empty() { "session".into() } else { clean }
}

struct Due {
    /// The schedule this time was worked out from.
    schedule: String,
    at: Option<DateTime<Utc>>,
}

pub struct Cron {
    theirs: PathBuf,
    path: PathBuf,
    saved: Mutex<Saved>,
    due: Mutex<HashMap<String, Due>>,
    running: Mutex<HashSet<String>>,
}

impl Cron {
    pub fn open(agent_dir: &Path, data_dir: &Path) -> anyhow::Result<Self> {
        let path = data_dir.join("cron.json");
        let saved = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Saved::default(),
            Err(e) => return Err(e.into()),
        };
        Ok(Self { theirs: agent_dir.join("jobs.json"), path, saved: Mutex::new(saved), due: Mutex::default(), running: Mutex::default() })
    }

    fn save(&self, saved: &Saved) -> Result<(), String> {
        let temp = self.path.with_extension("tmp");
        serde_json::to_vec(saved)
            .map_err(std::io::Error::from)
            .and_then(|bytes| fs::write(&temp, bytes))
            .and_then(|()| fs::rename(&temp, &self.path))
            .map_err(|e| format!("could not save: {e}"))
    }

    /// QwenPaw's jobs start switched off here, so they never run twice.
    pub fn jobs(&self) -> Vec<Value> {
        let saved = self.saved.lock().unwrap();
        let theirs: Value = fs::read(&self.theirs).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut jobs: Vec<Value> = theirs["jobs"].as_array().into_iter().flatten()
            .filter(|job| job["id"].as_str().is_some_and(|id| !saved.jobs.contains_key(id)))
            .map(|job| {
                let mut job = job.clone();
                job["enabled"] = json!(false);
                job
            })
            .collect();
        jobs.extend(saved.jobs.values().filter(|job| job["deleted"] != true).cloned());
        jobs
    }

    pub fn job(&self, id: &str) -> Option<Value> {
        self.jobs().into_iter().find(|j| j["id"] == id)
    }

    pub fn put(&self, id: &str, job: Value) -> Result<(), String> {
        let mut saved = self.saved.lock().unwrap();
        saved.jobs.insert(id.into(), job);
        self.save(&saved)?;
        self.due.lock().unwrap().remove(id);
        Ok(())
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        let mut saved = self.saved.lock().unwrap();
        saved.jobs.insert(id.into(), json!({"deleted": true}));
        saved.history.remove(id);
        self.save(&saved)?;
        self.due.lock().unwrap().remove(id);
        Ok(())
    }

    /// Takes away one of Ultron's own for good, with its history.
    pub fn forget(&self, id: &str) -> Result<(), String> {
        let mut saved = self.saved.lock().unwrap();
        saved.jobs.shift_remove(id);
        saved.history.remove(id);
        self.save(&saved)?;
        self.due.lock().unwrap().remove(id);
        Ok(())
    }

    pub fn history(&self, id: &str) -> Vec<Value> {
        self.saved.lock().unwrap().history.get(id).cloned().unwrap_or_default()
    }

    fn record(&self, id: &str, trigger: &str, status: &str, error: Option<&str>) {
        let mut saved = self.saved.lock().unwrap();
        let history = saved.history.entry(id.into()).or_default();
        history.push(json!({"run_at": now(), "status": status, "error": error, "trigger": trigger}));
        let extra = history.len().saturating_sub(HISTORY);
        history.drain(..extra);
        if let Err(e) = self.save(&saved) {
            eprintln!("{e}");
        }
    }

    pub fn state(&self, job: &Value) -> Value {
        let id = job["id"].as_str().unwrap_or_default();
        let last = self.history(id).pop().unwrap_or_default();
        let next = (job["enabled"] != false)
            .then(|| self.due.lock().unwrap().get(id).and_then(|d| d.at))
            .flatten();
        let running = self.running.lock().unwrap().contains(id);
        json!({"next_run_at": next.map(|t| t.to_rfc3339()), "last_run_at": last["run_at"],
               "last_status": if running { json!("running") } else { last["status"].clone() },
               "last_error": last["error"]})
    }

    /// Jobs whose time has come, and whether each is still within its grace
    /// period. Also works out the run after that.
    fn take_due(&self, time: DateTime<Utc>) -> Vec<(Value, bool)> {
        let jobs = self.jobs();
        let history = self.saved.lock().unwrap().history.clone();
        let mut due = self.due.lock().unwrap();
        let mut found = Vec::new();
        for job in jobs.into_iter().filter(|j| j["enabled"] != false) {
            let Some(id) = job["id"].as_str() else { continue };
            let Ok(schedule) = Schedule::parse(&job["schedule"]) else { continue };
            let text = job["schedule"].to_string();
            let grace = TimeDelta::seconds(job["runtime"]["misfire_grace_seconds"].as_i64().unwrap_or(600).clamp(0, 86_400 * 365));
            if due.get(id).is_none_or(|d| d.schedule != text) {
                // A one-off that came due while the app was closed still runs
                // if it is recent and has not run since.
                let at = match &schedule {
                    Schedule::Once { .. } => {
                        let last = history.get(id).and_then(|h| h.last())
                            .and_then(|r| r["run_at"].as_str())
                            .and_then(|t| moment(t, Tz::UTC));
                        let from = (time - grace).max(last.unwrap_or(DateTime::<Utc>::MIN_UTC));
                        schedule.next(from)
                    }
                    Schedule::Cron(..) => schedule.next(time),
                };
                due.insert(id.into(), Due { schedule: text.clone(), at });
            }
            let entry = due.get_mut(id).expect("just inserted");
            let Some(at) = entry.at.filter(|at| *at <= time) else { continue };
            entry.at = schedule.next(time);
            // One second of slack for the clock tick.
            found.push((job, time - at <= grace + TimeDelta::seconds(1)));
        }
        found
    }
}

/// When a job runs next.
pub fn next_run(job: &Value) -> Option<DateTime<Utc>> {
    Schedule::parse(&job["schedule"]).ok()?.next(Utc::now())
}

/// Watch the clock for as long as the app runs.
pub fn start(app: Arc<App>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            for (job, in_time) in app.cron.take_due(Utc::now()) {
                if in_time {
                    run(app.clone(), job, "scheduled");
                } else {
                    let id = job["id"].as_str().unwrap_or_default();
                    app.cron.record(id, "scheduled", "skipped", Some("Its time passed while the computer was asleep or busy"));
                }
            }
        }
    });
}

/// Run a job now, in the background.
pub fn run(app: Arc<App>, job: Value, trigger: &'static str) {
    let id = job["id"].as_str().unwrap_or_default().to_string();
    if !app.cron.running.lock().unwrap().insert(id.clone()) {
        app.cron.record(&id, trigger, "skipped", Some("The previous run is still going"));
        return;
    }
    let once = job["meta"]["kind"].is_string() && job["schedule"]["type"] == "once" && trigger == "scheduled";
    tokio::spawn(async move {
        // A task of its own, so that a crash is recorded like any failure.
        let worker = app.clone();
        let outcome = tokio::spawn(async move { execute(&worker, &job).await })
            .await
            .unwrap_or_else(|_| Err("the app hit an internal error".into()));
        app.cron.running.lock().unwrap().remove(&id);
        let status = if outcome.is_ok() { "success" } else { "error" };
        app.cron.record(&id, trigger, status, outcome.err().as_deref());
        // A reminder that was told is over.
        if once {
            let _ = app.cron.forget(&id);
        }
    });
}

async fn execute(app: &Arc<App>, job: &Value) -> Result<(), String> {
    let id = job["id"].as_str().unwrap_or_default();
    let name = job["name"].as_str().unwrap_or("Scheduled task");
    let target = &job["dispatch"]["target"];
    let shared = job["runtime"]["share_session"] == true;
    let given = target["session_id"].as_str().unwrap_or_default();
    let session_id = match (shared, given.is_empty()) {
        (true, false) => given.to_string(),
        (true, true) => format!("cron:{id}"),
        (false, _) => format!("cron:{}:job:{}", part(given), part(id)),
    };
    let user_id = target["user_id"].as_str().filter(|u| !u.is_empty()).unwrap_or("default");

    let chat_id = {
        let mut store = app.store.lock().unwrap();
        let chat_id = store.find_or_create(&session_id, user_id, "console", name);
        let chat = store.get_mut(&chat_id).expect("chat was just found");
        if !shared {
            chat.source = "cron".into();
        }
        store.save();
        chat_id
    };

    if job["task_type"] == "text" {
        let kind = job["meta"]["kind"].as_str().and_then(crate::planner::Kind::of);
        let mut text = job["text"].as_str().unwrap_or_default().trim().to_string();
        if kind == Some(crate::planner::Kind::Briefing) {
            text = crate::briefing::compose(app).await;
        }
        let late = job["schedule"]["run_at"].as_str().and_then(|t| moment(t, Tz::UTC)).is_some_and(|at| Utc::now() - at > TimeDelta::minutes(5));
        if kind == Some(crate::planner::Kind::Reminder) && late && job["schedule"]["type"] == "once" {
            text = format!("You missed this while the PC was off: {text}");
        }
        if let Some(kind) = kind {
            crate::notices::tell(app, kind, &text);
        }
        let mut store = app.store.lock().unwrap();
        let chat = store.get_mut(&chat_id).ok_or("the chat was deleted")?;
        chat.messages.push(json!({
            "id": format!("msg_{}", uuid::Uuid::new_v4().simple()), "type": "message", "role": "assistant",
            "content": [{"type": "text", "text": text, "delta": false, "index": null, "status": null,
                         "object": "content", "msg_id": null}],
            "status": "completed", "metadata": {"cron_job_id": id, "timestamp": now()},
            "name": "assistant", "object": "message",
        }));
        chat.updated_at = now();
        store.save();
        return Ok(());
    }

    let turn = chat::Turn {
        chat_id,
        session_id,
        text: prompt(job),
        attachments: Vec::new(),
        client_metadata: json!({"cron_job_id": id}),
        // Each run starts fresh unless it shares the target chat.
        isolated: !shared,
        unattended: job["runtime"]["tool_safety"] != true,
    };
    let running = chat::start(app.clone(), turn).ok_or("that chat is already answering")?;
    let limit = job["runtime"]["timeout_seconds"].as_u64().unwrap_or(120).max(1);
    match tokio::time::timeout(Duration::from_secs(limit), running.wait()).await {
        Ok(error) => error.map_or(Ok(()), Err),
        Err(_) => {
            running.stop();
            running.wait().await;
            Err(format!("timed out after {limit}s"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        moment(text, Tz::UTC).unwrap()
    }

    fn cron(expression: &str, zone: &str, after: &str) -> DateTime<Utc> {
        Schedule::parse(&json!({"cron": expression, "timezone": zone})).unwrap().next(at(after)).unwrap()
    }

    #[test]
    fn finds_the_next_cron_time() {
        // 2026-12-12 is a Saturday.
        assert_eq!(cron("0 9 * * *", "UTC", "2026-12-12T09:00:00"), at("2026-12-13T09:00:00"));
        assert_eq!(cron("*/15 * * * *", "UTC", "2026-12-12T10:14:59"), at("2026-12-12T10:15:00"));
        assert_eq!(cron("30 8 * * 1-5", "UTC", "2026-12-12T00:00:00"), at("2026-12-14T08:30:00"));
        assert_eq!(cron("0 0 * * 0", "UTC", "2026-12-12T00:00:00"), at("2026-12-13T00:00:00"));
        assert_eq!(cron("0 0 29 feb *", "UTC", "2026-12-12T00:00:00"), at("2028-02-29T00:00:00"));
        assert_eq!(cron("0 9 * * *", "Asia/Kolkata", "2026-12-12T00:00:00"), at("2026-12-12T03:30:00"));
        // 02:30 does not exist when New York's clocks jump forward.
        assert_eq!(cron("30 2 * * *", "America/New_York", "2027-03-13T12:00:00"), at("2027-03-15T06:30:00"));
        assert_eq!(normalize("9 * * 1,3").unwrap(), "0 9 * * mon,wed");
        for bad in ["* * * *x", "61 * * * *", "0 9 * * * *", "0 9 last * *", "5-1 * * * *"] {
            assert!(normalize(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn repeats_a_one_off_only_as_often_as_asked() {
        let schedule = Schedule::parse(&json!({"type": "once", "run_at": "2026-12-12T10:00:00Z",
            "repeat_every_days": 2, "repeat_end_type": "count", "repeat_count": 2})).unwrap();
        let first = schedule.next(at("2026-12-01T00:00:00")).unwrap();
        let second = schedule.next(first).unwrap();
        assert_eq!((first, second), (at("2026-12-12T10:00:00"), at("2026-12-14T10:00:00")));
        assert_eq!(schedule.next(second), None);
    }

    #[test]
    fn runs_due_jobs_once_and_keeps_qwenpaws_switched_off() {
        let dir = std::env::temp_dir().join(format!("ultron-cron-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("jobs.json"), r#"{"version":2,"jobs":[{"id":"theirs","enabled":true,"name":"T"}]}"#).unwrap();
        let cron = Cron::open(&dir, &dir).unwrap();
        assert_eq!(cron.jobs()[0]["enabled"], false);

        let job = prepare(json!({"id": "a", "name": "A", "task_type": "text", "text": "hi",
            "schedule": {"type": "once", "run_at": "2026-12-12T10:00:00Z"},
            "dispatch": {"target": {"user_id": "u", "session_id": "s"}}})).unwrap();
        cron.put("a", job).unwrap();
        assert!(cron.take_due(at("2026-12-12T09:59:59")).is_empty());
        let due = cron.take_due(at("2026-12-12T10:00:00"));
        assert!(due.len() == 1 && due[0].1);
        assert!(cron.take_due(at("2026-12-12T10:00:01")).is_empty());

        // After a restart it does not run again, having run already.
        cron.record("a", "scheduled", "success", None);
        let again = Cron::open(&dir, &dir).unwrap();
        assert!(again.take_due(Utc::now()).is_empty());
        cron.delete("theirs").unwrap();
        assert!(cron.job("theirs").is_none());
        fs::remove_dir_all(dir).unwrap();
    }
}

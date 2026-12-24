//! Reminders, alarms and timers, understood without a model: "remind me at 5
//! to call Rahul", "5 baje yaad dilana Rahul ko call karna hai". They are kept
//! with the scheduled tasks (`cron`), which also wakes them.

use std::sync::LazyLock;

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveTime, TimeDelta, Timelike, Weekday};
use regex::{Captures, Regex};
use serde_json::{Value, json};

use crate::{App, cron};

fn re(text: &str) -> Regex {
    Regex::new(&format!("(?i){text}")).unwrap()
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Kind {
    Reminder,
    Alarm,
    Timer,
    Briefing,
}

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Self::Reminder => "reminder",
            Self::Alarm => "alarm",
            Self::Timer => "timer",
            Self::Briefing => "briefing",
        }
    }

    pub fn of(id: &str) -> Option<Self> {
        [Self::Reminder, Self::Alarm, Self::Timer, Self::Briefing].into_iter().find(|k| k.id() == id)
    }
}

#[derive(Debug, PartialEq, Clone)]
pub enum When {
    Once(DateTime<Local>),
    /// At this time on these days; empty means every day.
    Every(NaiveTime, Vec<Weekday>),
}

#[derive(Debug, PartialEq, Clone)]
pub enum Wish {
    Set { kind: Kind, when: When, what: String },
    /// It is a reminder, but without a time.
    NoTime(Kind),
    List,
    /// Which one, in the user's words; empty for "it"; None for all.
    Cancel(Option<String>),
    /// Stop an alarm that is ringing.
    Quiet,
}

const UNITS: [(&str, u32); 40] = [
    ("one", 1), ("two", 2), ("three", 3), ("four", 4), ("five", 5), ("six", 6), ("seven", 7), ("eight", 8), ("nine", 9), ("ten", 10), ("eleven", 11),
    ("twelve", 12), ("fifteen", 15), ("twenty", 20), ("thirty", 30), ("forty", 40), ("forty-five", 45), ("fifty", 50), ("ek", 1), ("teen", 3),
    ("char", 4), ("chaar", 4), ("paanch", 5), ("panch", 5), ("chhe", 6), ("che", 6), ("saat", 7), ("aath", 8), ("nau", 9), ("das", 10), ("dus", 10),
    ("gyarah", 11), ("barah", 12), ("pandrah", 15), ("bees", 20), ("tees", 30), ("an", 1), ("a", 1), ("half", 0), ("do", 2),
];

fn count(word: &str) -> Option<u32> {
    let word = word.trim().to_lowercase();
    word.parse().ok().or_else(|| UNITS.iter().find(|(name, _)| *name == word).map(|(_, n)| *n))
}

const NUMBER: &str = r"\d{1,4}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|thirty|forty-five|forty|fifty|ek|do|teen|chaar|char|paanch|panch|chhe|che|saat|aath|nau|das|dus|gyarah|barah|pandrah|bees|tees|an?";

static LEAD: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?P<timer>(?:(?:set|start|put|create)\s+(?:an?\s+|the\s+|me\s+)*(?P<named>[\w\s]{0,30}?)?\s*timer|timer)\b)|",
        r"^(?P<alarm>(?:set|put|create|add|make)\s+(?:an?\s+|the\s+|me\s+|my\s+)*alarm\b|alarm\b|wake\s+me(?:\s+up)?\b)|",
        r"^(?P<remind>(?:please\s+)?remind\s+me\b|(?:set|put|create|add|make)\s+(?:an?\s+|the\s+|me\s+)*reminder\b|reminder\b|do(?:n't|\s+not)\s+let\s+me\s+forget\b)"
    ))
});
static LEAD_HINDI: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"\b(?P<alarm>alarm\s+(?:laga\s*do|lagao|lagana|laga|set\s+(?:karo|kar\s*do))|(?:utha|jaga)\s*(?:do|dena))\b|",
        r"\b(?P<timer>timer\s+(?:laga\s*do|lagao|laga|set\s+(?:karo|kar\s*do)))\b|",
        r"\b(?:ki\s+|ka\s+|ke\s+liye\s+|karne\s+(?:ki|ka)\s+)?(?:yaad|yad)\s+(?:dilaa?na|dilaa?o|dila\s*do|dilaa?\s*dena|dila|karaa?na|kara\s*do|karao)\b|\breminder\s+(?:laga\s*do|lagao|laga|set\s+(?:karo|kar\s*do))\b"
    ))
});
/// "Remind me what we said" is a question, not a reminder.
static QUESTION: LazyLock<Regex> = LazyLock::new(|| re(r"^remind\s+me\s+(?:what|who|how|why|where|which|when\s+(?:is|was|did|does)|of\s+(?:what|how))\b"));

static AFTER: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"\b(?:in|after)\s+(?:about\s+)?(?:(?P<half>half\s+an\s+hour)|(?P<n>{NUMBER})\s*(?P<and>\s+and\s+a\s+half)?\s*(?P<u>seconds?|secs?|minutes?|mins?|hours?|hrs?|days?|weeks?)(?:\s+(?:and\s+)?(?P<n2>\d{{1,2}}|five|ten|fifteen|twenty|thirty)\s*(?:minutes?|mins?))?)(?:\s+from\s+now)?\b"
    ))
});
static AFTER_HINDI: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"\b(?:(?P<half>aadhe\s+ghante|adhe\s+ghante)|(?P<n>{NUMBER})\s*(?P<u>seconds?|minutes?|mins?|minat|ghante|ghanta|din|hours?))\s+(?:mein|me|baad|ke\s+baad)\b"))
});
/// How long a timer runs: "for 10 minutes", "10 minute".
static LASTING: LazyLock<Regex> =
    LazyLock::new(|| re(&format!(r"\b(?:for\s+|of\s+)?(?:(?P<half>half\s+an\s+hour)|(?P<n>{NUMBER})\s*-?\s*(?P<u>seconds?|secs?|minutes?|mins?|hours?|ghante|ghanta)(?:\s+(?:and\s+)?(?P<n2>\d{{1,2}}|thirty|fifteen)\s*(?:minutes?|mins?|seconds?))?)(?:\s+(?:ka|ke|ki))?\b")));

static CLOCK: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        concat!(
            r"\b(?:(?:at|by|for|around)\s+)?(?:(?P<noon>noon|midday)|(?P<midnight>midnight)|(?P<past>half|quarter)\s+(?P<way>past|to)\s+(?P<ph>{n})|",
            r"(?P<h>\d{{1,2}})\s*[:.]\s*(?P<m>\d{{2}})(?:\s*(?P<ap>a\.?\s?m\b\.?|p\.?\s?m\b\.?))?|",
            r"(?P<h2>{n})(?:\s+(?P<m2>\d{{2}}|fifteen|thirty|forty-five|twenty|ten|forty|fifty))?\s*(?P<ap2>a\.?\s?m\b\.?|p\.?\s?m\b\.?|o'?\s?clock\b))(?:\s+(?P<ap3>a\.?\s?m\b\.?|p\.?\s?m\b\.?))?",
        ),
        n = r"\d{1,2}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve"
    ))
});
/// Only with "at" may a bare number be a time.
static BARE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\b(?:at|for|by|around)\s+(?P<h>\d{1,2}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)(?:\s+(?P<m>\d{2}|fifteen|thirty|forty-five))?\b")
});
static BAJE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"\b(?:(?P<q>saadhe|sadhe|sava|paune)\s+)?(?P<h>{NUMBER})(?:\s*[:.]\s*(?P<m>\d{{2}}))?\s*baj(?:e|kar)(?:\s+(?P<m2>\d{{1,2}})(?:\s+minute)?(?:\s+par)?)?(?:\s+ka|\s+ke\s+liye)?\b"))
});
static REPEAT: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"\b(?:(?P<day>every\s*day|daily|each\s+day|everyday|roz(?:ana)?|har\s+(?:din|roz))|(?P<part>every|each|har)\s+(?P<p>morning|evening|night|afternoon|subah|shaam|raat|dopahar)|",
        r"(?P<week>every\s+week\s*day|on\s+week\s*days|week\s*days)|(?P<end>every\s+weekend|on\s+weekends)|",
        r"(?:every|each|har)\s+(?P<d>(?:(?:mon|tues|wednes|thurs|fri|satur|sun)day(?:s)?(?:\s*,\s*|\s+and\s+)?)+))\b"
    ))
});
static DAY: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"\b(?:(?P<after>day\s+after\s+tomorrow|parson|parso)|(?P<tomorrow>tomorrow|kal)|(?P<tonight>tonight|aaj\s+raat(?:\s+ko)?)|(?P<today>today|aaj)|",
        r"(?:on\s+|this\s+|(?P<next>next)\s+)?(?P<d>(?:mon|tues|wednes|thurs|fri|satur|sun)day)|",
        r"(?:on\s+)?(?:the\s+)?(?P<n>\d{1,2})(?:st|nd|rd|th)?\s+(?:of\s+)?(?P<mo>jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*|",
        r"(?:on\s+)?(?P<mo2>jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\s+(?P<n2>\d{1,2})(?:st|nd|rd|th)?)\b"
    ))
});
static PART: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\b(?:(?:in\s+the|this)\s+)?(?P<p>morning|afternoon|evening|night|subah|dopahar|shaam|raat)(?:\s+(?:ko|mein|me))?\b")
});

/// Cuts what `find` matches out of the text.
fn take<'t>(rest: &'t str, find: &Regex) -> Option<(Captures<'t>, String)> {
    let found = find.captures(rest)?;
    let whole = found.get(0)?;
    Some((found, format!("{} {}", &rest[..whole.start()], &rest[whole.end()..])))
}

fn length(m: &Captures<'_>) -> Option<TimeDelta> {
    if m.name("half").is_some() {
        return Some(TimeDelta::minutes(30));
    }
    let n = i64::from(count(&m["n"])?);
    let unit = m["u"].to_lowercase();
    let more = m.name("n2").and_then(|n| count(n.as_str())).map_or(0, i64::from);
    let (each, extra) = match unit.as_str() {
        u if u.starts_with("sec") => (TimeDelta::seconds(1), TimeDelta::zero()),
        u if u.starts_with("min") => (TimeDelta::minutes(1), TimeDelta::seconds(more)),
        u if u.starts_with('h') || u.starts_with("ghant") => (TimeDelta::hours(1), TimeDelta::minutes(more)),
        u if u.starts_with("week") => (TimeDelta::weeks(1), TimeDelta::zero()),
        _ => (TimeDelta::days(1), TimeDelta::zero()),
    };
    let half = if m.get(0).is_some_and(|w| w.as_str().to_lowercase().contains("and a half")) { each / 2 } else { TimeDelta::zero() };
    let all = each * i32::try_from(n).ok()? + extra + half;
    (all > TimeDelta::zero() && all <= TimeDelta::days(366 * 5)).then_some(all)
}

/// A time of day, and whether it was said which half of the day is meant.
fn clock(rest: &str) -> Option<(u32, u32, Option<bool>, String)> {
    if let Some((m, left)) = take(rest, &CLOCK) {
        if m.name("noon").is_some() {
            return Some((12, 0, Some(true), left));
        }
        if m.name("midnight").is_some() {
            return Some((0, 0, Some(false), left));
        }
        let half = |name: &str| m.name(name).map(|a| a.as_str().to_lowercase()).and_then(|a| match a.as_bytes().first() {
            Some(b'a') => Some(false),
            Some(b'p') => Some(true),
            _ => None,
        });
        let half = half("ap").or(half("ap2")).or(half("ap3"));
        if let Some(h) = m.name("ph") {
            let h = count(h.as_str())?;
            let minutes = if m["past"].eq_ignore_ascii_case("half") { 30 } else { 15 };
            return if m["way"].eq_ignore_ascii_case("to") { Some(((h + 11) % 12, 60 - minutes, half, left)) } else { Some((h, minutes, half, left)) };
        }
        let h = count(m.name("h").or(m.name("h2"))?.as_str())?;
        let minutes = m.name("m").or(m.name("m2")).map_or(Some(0), |m| count(m.as_str()))?;
        return Some((h, minutes, half, left));
    }
    if let Some((m, left)) = take(rest, &BAJE) {
        let h = count(&m["h"])?;
        let minutes = m.name("m").or(m.name("m2")).map_or(Some(0), |m| count(m.as_str()))?;
        return Some(match m.name("q").map(|q| q.as_str().to_lowercase()).as_deref() {
            Some("saadhe" | "sadhe") => (h, 30, None, left),
            Some("sava") => (h, 15, None, left),
            Some(_) => ((h + 11) % 12, 45, None, left),
            None => (h, minutes, None, left),
        });
    }
    let (m, left) = take(rest, &BARE)?;
    Some((count(&m["h"])?, m.name("m").map_or(Some(0), |m| count(m.as_str()))?, None, left))
}

fn weekday(name: &str) -> Option<Weekday> {
    let name = name.trim().to_lowercase();
    [("mon", Weekday::Mon), ("tue", Weekday::Tue), ("wed", Weekday::Wed), ("thu", Weekday::Thu), ("fri", Weekday::Fri), ("sat", Weekday::Sat), ("sun", Weekday::Sun)]
        .into_iter()
        .find(|(start, _)| name.starts_with(start))
        .map(|(_, day)| day)
}

fn month(name: &str) -> u32 {
    ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].iter().position(|m| name.to_lowercase().starts_with(m)).map_or(1, |i| i as u32 + 1)
}

/// When something is to happen, and the text without that.
fn when(text: &str, kind: Kind, now: DateTime<Local>) -> Option<(When, String)> {
    for find in [&*AFTER, &*AFTER_HINDI] {
        if let Some((m, left)) = take(text, find) {
            return Some((When::Once(now + length(&m)?), left));
        }
    }
    if kind == Kind::Timer {
        let (m, left) = take(text, &LASTING)?;
        return Some((When::Once(now + length(&m)?), left));
    }
    let mut rest = text.to_string();
    let mut part = None;
    let mut days = None;
    if let Some((m, left)) = take(&rest, &REPEAT) {
        use Weekday::*;
        days = Some(if m.name("week").is_some() {
            vec![Mon, Tue, Wed, Thu, Fri]
        } else if m.name("end").is_some() {
            vec![Sat, Sun]
        } else if let Some(names) = m.name("d") {
            static NAME: LazyLock<Regex> = LazyLock::new(|| re(r"[a-z]+day"));
            NAME.find_iter(names.as_str()).filter_map(|d| weekday(d.as_str())).collect()
        } else {
            Vec::new()
        });
        part = m.name("p").map(|p| p.as_str().to_lowercase());
        rest = left;
    }
    let mut date: Option<NaiveDate> = None;
    let mut next_week = None;
    if days.is_none() && let Some((m, left)) = take(&rest, &DAY) {
        let today = now.date_naive();
        date = Some(if m.name("after").is_some() {
            today + Days::new(2)
        } else if m.name("tomorrow").is_some() {
            today + Days::new(1)
        } else if let Some(d) = m.name("d") {
            let ahead = (weekday(d.as_str())?.num_days_from_monday() + 7 - today.weekday().num_days_from_monday()) % 7;
            // On a Monday "Monday" may still be today.
            next_week = (ahead == 0).then_some(m.name("next").is_some());
            today + Days::new(u64::from(ahead))
        } else if let Some(n) = m.name("n").or(m.name("n2")) {
            let day = n.as_str().parse().ok()?;
            let month = month(m.name("mo").or(m.name("mo2"))?.as_str());
            let this_year = NaiveDate::from_ymd_opt(today.year(), month, day)?;
            if this_year < today { NaiveDate::from_ymd_opt(today.year() + 1, month, day)? } else { this_year }
        } else {
            if m.name("tonight").is_some() {
                part = Some("night".into());
            }
            today
        });
        rest = left;
    }
    let time = clock(&rest);
    if let Some((.., left)) = &time {
        rest.clone_from(left);
    }
    if part.is_none() && let Some((m, left)) = take(&rest, &PART) {
        part = Some(m["p"].to_lowercase());
        rest = left;
    }
    let part = part.as_deref();
    let (hour, minute, half) = match (time, part) {
        (Some((h, m, half, _)), _) => (h, m, half),
        // "Tomorrow morning" is time enough.
        (None, Some("morning" | "subah")) => (9, 0, Some(false)),
        (None, Some("afternoon" | "dopahar")) => (2, 0, Some(true)),
        (None, Some("evening" | "shaam")) => (6, 0, Some(true)),
        (None, Some(_)) => (9, 0, Some(true)),
        // A day alone means in the morning.
        (None, None) if date.is_some_and(|d| d > now.date_naive()) => (9, 0, Some(false)),
        _ => return None,
    };
    if hour > 23 || minute > 59 {
        return None;
    }
    let half = half.or(match part {
        Some("morning" | "subah") => Some(false),
        Some("afternoon" | "dopahar" | "evening" | "shaam") => Some(true),
        // 11 at night, but 2 at night.
        Some(_) => Some(hour >= 6 && hour != 12),
        None => None,
    });
    let of_day = |hour: u32| NaiveTime::from_hms_opt(hour, minute, 0);
    let hours: Vec<u32> = match half {
        _ if hour > 12 || hour == 0 => vec![hour],
        Some(true) => vec![hour % 12 + 12],
        Some(false) => vec![hour % 12],
        // Nobody wants to be reminded at 5 in the morning without saying so;
        // to be woken, they do.
        None if kind == Kind::Alarm && (4..12).contains(&hour) => vec![hour],
        None if hour < 7 || hour == 12 => vec![hour % 12 + 12],
        None => vec![hour, hour + 12],
    };
    if let Some(days) = days {
        return Some((When::Every(of_day(hours[0])?, days), rest));
    }
    let day = date.unwrap_or_else(|| now.date_naive());
    let on = |day: NaiveDate, hour: u32| day.and_time(of_day(hour)?).and_local_timezone(Local).earliest();
    let mut found = hours.iter().filter_map(|&h| on(day, h)).find(|t| *t > now);
    if next_week == Some(true) || (next_week.is_some() && found.is_none()) {
        found = on(day + Days::new(7), hours[0]);
    }
    if found.is_none() && date.is_none() {
        found = hours.iter().filter_map(|&h| on(day + Days::new(1), h)).next();
    }
    Some((When::Once(found?), rest))
}

/// What is left of the words once the time is out of them.
fn subject(rest: &str) -> String {
    static JOIN: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:[\s,.:;-]|(?:to|that|about|for|of|and|ki|ke|ko|mujhe|mujhko|me|please|called|named|saying|i\s+(?:have|need)\s+to|par|at|on)\b)+|(?:[\s,.!?;:-]|\b(?:at|on|by|please|ko|mujhe|ki|ke|for|mein)\b)+$")
    });
    let mut text = rest.split_whitespace().collect::<Vec<_>>().join(" ");
    for _ in 0..3 {
        text = JOIN.replace_all(&text, "").trim().to_string();
    }
    text
}

/// What the user wants of reminders, or None if it is about something else.
pub fn read(text: &str, now: DateTime<Local>) -> Option<Wish> {
    static HEAD: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:ok(?:ay)?|hey|hi|please|now|so|and|ultron|can you|could you|will you|would you)[\s,.!]+)+"));
    static QUIET: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:stop|turn\s+off|silence|switch\s+off|dismiss)\s+(?:the\s+|that\s+|this\s+)?(?:alarm|ringing|timer\s+sound)$|^(?:alarm|ghanti)\s+(?:band|bandh)\s+(?:karo|kar\s*do)$|^i(?:'m|\s+am)\s+(?:up|awake)$")
    });
    static LIST: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:what|which)(?:'s|\s+are|\s+is)?|show|list|tell|read|check|do\s+i\s+have|are\s+there)\b.{0,25}\b(?:reminders?|alarms?|timers?)\b.{0,20}$|",
            r"^(?:my|meri|mere|all|sab(?:hi)?)\s+(?:reminders?|alarms?)(?:\s+(?:dikhao|batao|kya\s+hai|kaun\s+se\s+hai))?$|^(?:reminders?|alarms?)\s+(?:dikhao|batao)$"
        ))
    });
    static CANCEL: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:cancel|delete|remove|clear|forget)\s+(?P<w>.*?)\b(?:reminders?|alarms?|timers?)\b(?P<w2>.*)$|",
            r"^(?P<w3>.*?)\b(?:reminders?|alarms?|timers?)\s+(?:cancel|hata|hatao|delete)\s*(?:karo|kar\s*do|do|dena)?$"
        ))
    });
    if text.len() > 400 || text.contains('\n') {
        return None;
    }
    let tidy = text.trim().replace('\u{2019}', "'");
    let tidy = HEAD.replace(&tidy, "").trim().trim_end_matches(['.', '!', '?', ' ']).to_string();
    if QUIET.is_match(&tidy) {
        return Some(Wish::Quiet);
    }
    if let Some(m) = CANCEL.captures(&tidy) {
        let said = ["w", "w2", "w3"].iter().filter_map(|n| m.name(n)).map(|w| w.as_str()).collect::<Vec<_>>().join(" ");
        static ALL: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:all|every|sab|saare?)\b"));
        static SMALL: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:the|my|this|that|it|last|to|about|for|at|of|wala|wali|meri|mera|ko|ki)\b"));
        if ALL.is_match(&said) {
            return Some(Wish::Cancel(None));
        }
        return Some(Wish::Cancel(Some(SMALL.replace_all(&said, " ").split_whitespace().collect::<Vec<_>>().join(" "))));
    }
    if LIST.is_match(&tidy) {
        return Some(Wish::List);
    }
    if QUESTION.is_match(&tidy) {
        return None;
    }
    let (kind, rest, named) = if let Some(m) = LEAD.captures(&tidy) {
        let kind = if m.name("timer").is_some() { Kind::Timer } else if m.name("alarm").is_some() { Kind::Alarm } else { Kind::Reminder };
        let named = m.name("named").map(|n| n.as_str().trim().to_string()).unwrap_or_default();
        (kind, tidy[m.get(0)?.end()..].to_string(), named)
    } else {
        let (m, rest) = take(&tidy, &LEAD_HINDI)?;
        let kind = if m.name("alarm").is_some() { Kind::Alarm } else if m.name("timer").is_some() { Kind::Timer } else { Kind::Reminder };
        (kind, rest, String::new())
    };
    // "Set a 10 minute timer" has the time in the middle.
    let rest = if kind == Kind::Timer { format!("{named} {rest}") } else { rest };
    let Some((when, left)) = when(&rest, kind, now) else {
        // Only said to be one; what is meant instead a model may find out.
        return LEAD.is_match(&tidy).then_some(Wish::NoTime(kind));
    };
    Some(Wish::Set { kind, when, what: subject(&left) })
}

/// "every morning at 8" for the briefing.
pub fn read_time(text: &str, now: DateTime<Local>) -> Option<When> {
    when(text, Kind::Alarm, now).map(|(when, _)| when)
}

pub fn clock_time(time: NaiveTime) -> String {
    if time.minute() == 0 { time.format("%-I %p").to_string() } else { time.format("%-I:%M %p").to_string() }
}

impl When {
    pub fn words(&self, now: DateTime<Local>) -> String {
        match self {
            Self::Once(at) => {
                let days = (at.date_naive() - now.date_naive()).num_days();
                let left = *at - now;
                if left < TimeDelta::minutes(59) {
                    let minutes = (left.num_seconds() + 30) / 60;
                    return match minutes {
                        0 => format!("in {} seconds", left.num_seconds().max(1)),
                        1 => "in 1 minute".into(),
                        n => format!("in {n} minutes"),
                    };
                }
                let day = match days {
                    0 => "today".into(),
                    1 => "tomorrow".into(),
                    2..=6 => format!("on {}", at.format("%A")),
                    _ => format!("on {}", at.format("%-d %B")),
                };
                format!("{day} at {}", clock_time(at.time()))
            }
            Self::Every(time, days) => {
                let day = match days.len() {
                    0 => "every day".to_string(),
                    5 if !days.contains(&Weekday::Sat) && !days.contains(&Weekday::Sun) => "every weekday".into(),
                    _ => format!("every {}", days.iter().map(|d| NaiveDate::from_isoywd_opt(2024, 1, *d).map_or(String::new(), |d| d.format("%A").to_string())).collect::<Vec<_>>().join(" and ")),
                };
                format!("{day} at {}", clock_time(*time))
            }
        }
    }

    fn schedule(&self) -> Value {
        let zone = iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into());
        match self {
            Self::Once(at) => json!({"type": "once", "run_at": at.to_rfc3339(), "timezone": zone}),
            Self::Every(time, days) => {
                let days = if days.is_empty() { "*".into() } else { days.iter().map(|d| d.to_string().to_lowercase()).collect::<Vec<_>>().join(",") };
                json!({"type": "cron", "cron": format!("{} {} * * {days}", time.minute(), time.hour()), "timezone": zone})
            }
        }
    }
}

/// Keeps a reminder.
pub fn set(app: &App, kind: Kind, when: &When, what: &str) -> Result<(), String> {
    let text = if !what.is_empty() { what.to_string() } else {
        match kind {
            Kind::Reminder => "This is your reminder",
            Kind::Alarm => "Time to get up",
            Kind::Timer => "Your timer is done",
            Kind::Briefing => "Morning briefing",
        }.into()
    };
    let job = json!({
        "name": text.chars().take(80).collect::<String>(), "task_type": "text", "text": text, "schedule": when.schedule(),
        "dispatch": {"channel": "console", "target": {"user_id": "default", "session_id": "reminders"}},
        // A reminder that came due while the PC was off is still told.
        "runtime": {"share_session": true, "misfire_grace_seconds": if kind == Kind::Reminder { 86_400 * 3 } else { 600 }},
        "meta": {"kind": kind.id()},
    });
    let mut job = cron::prepare(job)?;
    let id = uuid::Uuid::new_v4().to_string();
    job["id"] = json!(id);
    app.cron.put(&id, job)
}

fn kind_of(job: &Value) -> Option<Kind> {
    job["meta"]["kind"].as_str().and_then(Kind::of)
}

/// Those still to come, the next one first.
pub fn waiting(app: &App) -> Vec<(DateTime<Local>, Value)> {
    let mut all: Vec<_> = app.cron.jobs().into_iter()
        .filter(|job| kind_of(job).is_some() && job["enabled"] != false)
        .filter_map(|job| Some((cron::next_run(&job)?.with_timezone(&Local), job)))
        .collect();
    all.sort_by_key(|(at, _)| *at);
    all
}

fn line(at: DateTime<Local>, job: &Value) -> String {
    let when = When::Once(at).words(Local::now());
    let again = if job["schedule"]["type"] == "once" { "" } else { ", repeating" };
    let what = match kind_of(job) {
        Some(Kind::Alarm) => "alarm".to_string(),
        Some(Kind::Timer) => "timer".to_string(),
        Some(Kind::Briefing) => "morning briefing".to_string(),
        _ => job["text"].as_str().unwrap_or_default().to_string(),
    };
    format!("{what} {when}{again}")
}

pub fn list(app: &App) -> String {
    let all = waiting(app);
    match all.len() {
        0 => "You have no reminders or alarms.".into(),
        1 => format!("One: {}.", line(all[0].0, &all[0].1)),
        n => format!("You have {n}. {}.", all.iter().take(8).map(|(at, job)| line(*at, job)).collect::<Vec<_>>().join("; ")),
    }
}

pub fn cancel(app: &App, which: Option<&str>) -> Result<String, String> {
    let all: Vec<_> = waiting(app).into_iter().filter(|(_, job)| kind_of(job) != Some(Kind::Briefing) || which.is_some_and(|w| w.contains("briefing"))).collect();
    if all.is_empty() {
        return Err("There are no reminders or alarms to cancel.".into());
    }
    let words: Vec<String> = which.unwrap_or_default().to_lowercase().split_whitespace().map(str::to_string).collect();
    let fits = |(at, job): &&(DateTime<Local>, Value)| {
        let known = format!("{} {} {} {}", job["text"].as_str().unwrap_or_default(), job["meta"]["kind"].as_str().unwrap_or_default(), clock_time(at.time()), at.format("%-I%P %-I:%M %A")).to_lowercase();
        words.iter().all(|w| known.split_whitespace().any(|k| k == w || (w.len() > 3 && k.starts_with(w.as_str()))))
    };
    let chosen: Vec<_> = all.iter().filter(fits).collect();
    match (which, chosen.len()) {
        (Some(_), 0) => Err(format!("I found no such reminder. {}", list(app))),
        (Some(_), n) if n > 1 => Err(format!("Which one? {}.", chosen.iter().map(|(at, job)| line(*at, job)).collect::<Vec<_>>().join("; "))),
        _ => {
            for (_, job) in &chosen {
                app.cron.forget(job["id"].as_str().unwrap_or_default())?;
            }
            Ok(if chosen.len() == 1 { format!("Cancelled: {}.", line(chosen[0].0, &chosen[0].1)) } else { format!("Cancelled all {}.", chosen.len()) })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    /// A Thursday.
    fn now() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 24, 10, 50, 0).unwrap()
    }

    fn at(day: u32, hour: u32, minute: u32) -> When {
        When::Once(Local.with_ymd_and_hms(2026, 12, day, hour, minute, 0).unwrap())
    }

    #[test]
    fn reads_reminders() {
        use Kind::*;
        for (said, kind, when, what) in [
            ("Remind me at 5 to call Rahul.", Reminder, at(24, 17, 0), "call Rahul"),
            ("remind me to call Rahul at 5", Reminder, at(24, 17, 0), "call Rahul"),
            ("Hey Ultron, remind me tomorrow at 9:30 am about the budget", Reminder, at(25, 9, 30), "the budget"),
            ("remind me to drink water in 20 minutes", Reminder, at(24, 11, 10), "drink water"),
            ("remind me in half an hour to check the oven", Reminder, at(24, 11, 20), "check the oven"),
            ("remind me in an hour and 15 minutes to leave", Reminder, at(24, 12, 5), "leave"),
            ("remind me to pay the rent on Monday", Reminder, at(28, 9, 0), "pay the rent"),
            ("remind me on 31 December at 11 pm to call mom", Reminder, at(31, 23, 0), "call mom"),
            ("remind me at half past 5 to leave", Reminder, at(24, 17, 30), "leave"),
            ("remind me at quarter to 6 to leave", Reminder, at(24, 17, 45), "leave"),
            ("remind me tonight to lock the door", Reminder, at(24, 21, 0), "lock the door"),
            ("remind me at 11 to join the call", Reminder, at(24, 11, 0), "join the call"),
            ("remind me at 9 to join the call", Reminder, at(24, 21, 0), "join the call"),
            ("remind me at five o'clock to email Priya", Reminder, at(24, 17, 0), "email Priya"),
            ("remind me tomorrow morning to send the 2 files to Sam", Reminder, at(25, 9, 0), "send the 2 files to Sam"),
            ("kal subah nau baje mujhe meeting ke baare mein yaad dilaana", Reminder, at(25, 9, 0), "meeting ke baare"),
            ("5 baje yaad dilana Rahul ko call karna hai", Reminder, at(24, 17, 0), "Rahul ko call karna hai"),
            ("10 minute baad yaad dila dena paani peena hai", Reminder, at(24, 11, 0), "paani peena hai"),
            ("Set an alarm for 6:30 am", Alarm, at(25, 6, 30), ""),
            ("wake me up at 6", Alarm, at(25, 6, 0), ""),
            ("wake me up at 6 tomorrow", Alarm, at(25, 6, 0), ""),
            ("subah 7 baje ka alarm laga do", Alarm, at(25, 7, 0), ""),
            ("set a timer for 10 minutes", Timer, at(24, 11, 0), ""),
            ("set a 5 minute timer", Timer, at(24, 10, 55), ""),
        ] {
            assert_eq!(read(said, now()), Some(Wish::Set { kind, when, what: what.into() }), "{said}");
        }
    }

    #[test]
    fn reads_repeating_ones() {
        let time = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        for (said, when, what) in [
            ("remind me every day at 8 pm to take my medicine", When::Every(time(20, 0), vec![]), "take my medicine"),
            ("remind me every weekday at 10 to fill the timesheet", When::Every(time(10, 0), vec![Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri]), "fill the timesheet"),
            ("remind me every monday and friday at 9 am to water the plants", When::Every(time(9, 0), vec![Weekday::Mon, Weekday::Fri]), "water the plants"),
            ("remind me every morning to stretch", When::Every(time(9, 0), vec![]), "stretch"),
        ] {
            assert_eq!(read(said, now()), Some(Wish::Set { kind: Kind::Reminder, when, what: what.into() }), "{said}");
        }
    }

    #[test]
    fn leaves_other_things_alone() {
        assert_eq!(read("remind me to call Rahul", now()), Some(Wish::NoTime(Kind::Reminder)));
        assert_eq!(read("what are my reminders?", now()), Some(Wish::List));
        assert_eq!(read("cancel all reminders", now()), Some(Wish::Cancel(None)));
        assert_eq!(read("cancel the 5 pm reminder", now()), Some(Wish::Cancel(Some("5 pm".into()))));
        assert_eq!(read("cancel my reminder about Rahul", now()), Some(Wish::Cancel(Some("Rahul".into()))));
        assert_eq!(read("stop the alarm", now()), Some(Wish::Quiet));
        for other in ["remind me what we talked about", "open the clock app", "write a story about an alarm at 5", "who invented the alarm clock?", "open Chrome and remind me at 5"] {
            assert_eq!(read(other, now()), None, "{other}");
        }
    }

    #[test]
    fn says_when() {
        assert_eq!(at(24, 17, 0).words(now()), "today at 5 PM");
        assert_eq!(at(25, 6, 30).words(now()), "tomorrow at 6:30 AM");
        assert_eq!(at(24, 11, 10).words(now()), "in 20 minutes");
        assert_eq!(When::Every(NaiveTime::from_hms_opt(8, 0, 0).unwrap(), vec![]).words(now()), "every day at 8 AM");
    }
}

//! What Ultron learns from its own work, the way of GenericAgent and Hermes
//! Agent: when a task of several steps has worked, the steps are kept. Asked
//! the same again, it repeats them without a model. What was typed out of the
//! user's own words stays open: after "make a note named milk", "make a note
//! named bread" is known too. A way that fails once is forgotten and a model
//! does the task anew.

use std::{fs, path::PathBuf, sync::{LazyLock, Mutex}};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{pilot::{self, Notes}, routines::{Step, plain}};

const MOST: usize = 200;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Way {
    /// As the user said it.
    pub asked: String,
    /// The words of it; the n-th part they may change is `⟦n⟧`.
    words: Vec<String>,
    pub steps: Vec<Step>,
    /// The screen showed that all was done. Ways kept before this was looked
    /// at may be wrong and are not used.
    #[serde(default)]
    checked: bool,
}

pub struct Learned {
    path: PathBuf,
    all: Mutex<Vec<Way>>,
    /// The one used last, for "that was wrong".
    last: Mutex<Option<Way>>,
}

fn gap(n: usize) -> String {
    format!("\u{27e6}{n}\u{27e7}")
}

/// Its words and where they are, without polite beginnings.
fn words(text: &str) -> Vec<(String, usize, usize)> {
    let mut all = Vec::new();
    let mut from = 0;
    for part in text.split_inclusive(char::is_whitespace) {
        let word = plain(part);
        let inner = part.trim().trim_matches(|c: char| !c.is_alphanumeric());
        if !word.is_empty() {
            let at = from + part.find(inner).unwrap_or(0);
            all.push((word, at, at + inner.len()));
        }
        from += part.len();
    }
    let polite = all.iter().take_while(|(w, ..)| ["ok", "okay", "hey", "hi", "please", "now", "ultron", "can", "could", "you", "so"].contains(&w.as_str())).count();
    all.split_off(polite.min(all.len()))
}

/// What fills the open parts, if the words are the same otherwise.
fn fits(pattern: &[String], said: &[(String, usize, usize)], text: &str) -> Option<Vec<String>> {
    let Some((first, rest)) = pattern.split_first() else { return said.is_empty().then(Vec::new) };
    if !first.starts_with('\u{27e6}') {
        return said.first().filter(|(w, ..)| w == first).and_then(|_| fits(rest, &said[1..], text));
    }
    (1..=said.len().min(12)).find_map(|n| {
        let mut others = fits(rest, &said[n..], text)?;
        others.insert(0, text[said[0].1..said[n - 1].2].to_string());
        Some(others)
    })
}

/// Requests that need a fresh look each time, or an answer.
static EACH_TIME_NEW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\b(?:latest|newest|recent|last|first|next|previous|unread|today|tomorrow|yesterday|tonight|now|current|this|that|these|those|it|them|here|there|same|again|",
        r"other|another|any|some|random|what|which|who|how|why|when|where|tell|read|check|find|count|summari[sz]e|explain|compare|translate|reply|answer|",
        r"delete|remove|pay|buy|order|yeh|ye|wo|woh|isko|usko|kya|kaise|kitn\w+)\b"
    )).unwrap()
});
static NOT_DONE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:could\s*n[o']t|couldn.t|cannot|can.t|unable|failed|not\s+(?:able|possible|found|sure|done)|did\s*n[o']t|didn.t|sorry|please\s+(?:let|tell|log|sign))\b|नहीं|\?").unwrap()
});

/// What a finished task teaches. None if it should not be repeated blindly.
fn lesson(asked: &str, notes: &Notes, answer: &str) -> Option<Way> {
    let count: usize = notes.steps.iter().map(|s| if let Step::Act { commands, .. } = s { commands.len() } else { 1 }).sum();
    if notes.unnamed || notes.failed > 1 || !(2..=30).contains(&count) || EACH_TIME_NEW.is_match(asked) || NOT_DONE.is_match(answer) {
        return None;
    }
    let spoken = words(asked);
    if !(3..=40).contains(&spoken.len()) {
        return None;
    }
    let mut pattern: Vec<String> = spoken.into_iter().map(|(w, ..)| w).collect();
    let mut steps: Vec<Step> = notes.steps.iter().filter(|s| !matches!(s, Step::Act { commands, .. } if commands.is_empty())).cloned().collect();
    let mut typed: Vec<String> = Vec::new();
    for step in &steps {
        let Step::Act { commands, .. } = step else { continue };
        for text in commands.iter().filter_map(|c| pilot::typed(c)) {
            if !typed.contains(&text) {
                typed.push(text);
            }
        }
    }
    for text in &typed {
        let wanted: Vec<String> = words(text).into_iter().map(|(w, ..)| w).collect();
        // Made up by the model: it would not be the same another time.
        let at = (!wanted.is_empty()).then(|| pattern.windows(wanted.len()).position(|w| w == wanted.as_slice())).flatten()?;
        let gap = gap(at);
        pattern.splice(at..at + wanted.len(), [gap.clone()]);
        for step in &mut steps {
            let Step::Act { commands, .. } = step else { continue };
            for command in commands.iter_mut() {
                *command = command.replace(&pilot::quoted(text), &pilot::quoted(&gap));
            }
        }
    }
    // Numbered in the order they are said.
    let gaps: Vec<String> = pattern.iter().filter(|w| w.starts_with('\u{27e6}')).cloned().collect();
    let rename = |text: &str| gaps.iter().enumerate().fold(text.to_string(), |t, (n, old)| t.replace(old, &format!("\u{27e6}g{n}\u{27e7}"))).replace("\u{27e6}g", "\u{27e6}");
    let pattern: Vec<String> = pattern.iter().map(|w| rename(w)).collect();
    for step in &mut steps {
        if let Step::Act { commands, .. } = step {
            commands.iter_mut().for_each(|c| *c = rename(c));
        }
    }
    // Something has to be left that tells this request from others.
    (pattern.iter().filter(|w| !w.starts_with('\u{27e6}')).count() >= 2).then(|| Way { asked: asked.trim().to_string(), words: pattern, steps, checked: true })
}

impl Learned {
    pub fn open(path: PathBuf) -> Self {
        let all = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path, all: Mutex::new(all), last: Mutex::default() }
    }

    fn change(&self, with: impl FnOnce(&mut Vec<Way>)) -> Result<(), String> {
        let mut all = self.all.lock().unwrap();
        with(&mut all);
        let temp = self.path.with_extension("tmp");
        serde_json::to_vec_pretty(&*all).map_err(std::io::Error::from)
            .and_then(|bytes| fs::write(&temp, bytes))
            .and_then(|()| fs::rename(&temp, &self.path))
            .map_err(|e| format!("What was learned could not be saved: {e}"))
    }

    pub fn all(&self) -> Vec<Way> {
        self.all.lock().unwrap().iter().filter(|w| w.checked).cloned().collect()
    }

    /// Keeps how a task was done, if it can be done the same way again.
    pub fn from(&self, asked: &str, notes: &Notes, answer: &str) -> bool {
        let Some(way) = lesson(asked, notes, answer) else { return false };
        *self.last.lock().unwrap() = Some(way.clone());
        self.change(|all| {
            all.retain(|w| w.words != way.words);
            all.push(way);
            let extra = all.len().saturating_sub(MOST);
            all.drain(..extra);
        })
        .is_ok()
    }

    /// The steps for a request that was done before, with its own words in them.
    pub fn asked(&self, said: &str) -> Option<(Way, Vec<Step>)> {
        let spoken = words(said);
        let all = self.all.lock().unwrap();
        // The one that leaves least open knows best.
        let mut ways: Vec<&Way> = all.iter().filter(|w| w.checked).collect();
        ways.sort_by_key(|w| w.words.iter().filter(|w| w.starts_with('\u{27e6}')).count());
        let (way, values) = ways.into_iter().find_map(|w| Some((w, fits(&w.words, &spoken, said)?)))?;
        let fill = |command: &String| values.iter().enumerate().fold(command.clone(), |c, (n, value)| c.replace(&pilot::quoted(&gap(n)), &pilot::quoted(value)));
        let steps = way.steps.iter().map(|step| match step {
            Step::Act { app, commands } => Step::Act { app: app.clone(), commands: commands.iter().map(fill).collect() },
            other => other.clone(),
        }).collect();
        *self.last.lock().unwrap() = Some(way.clone());
        Some((way.clone(), steps))
    }

    pub fn forget(&self, way: &Way) {
        let _ = self.change(|all| all.retain(|w| w.words != way.words));
    }

    /// What the user asks about it.
    pub fn answer(&self, said: &str) -> Option<Result<String, String>> {
        static LIST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:what\s+(?:have|did)\s+you\s+learn(?:ed|t)?|(?:show|list)\s+(?:me\s+)?(?:what\s+you(?:\s+have)?\s+learn(?:ed|t)|learned\s+tasks)|(?:tumne|aapne)\s+kya\s+(?:seekha|sikha))\b.{0,20}$").unwrap());
        static ALL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^forget\s+(?:everything|all)\s+(?:that\s+)?you(?:\s+have)?\s+learn(?:ed|t)$").unwrap());
        static LAST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:(?:that|it)\s+(?:was|is)\s+(?:the\s+)?wrong(?:\s+way)?|(?:you\s+)?(?:did|do)\s+(?:it|that)\s+wrong|forget\s+(?:how\s+you\s+did\s+(?:it|that)|what\s+you(?:\s+just)?\s+learn(?:ed|t)|that\s+way))$").unwrap());
        let said = said.trim().trim_end_matches(['.', '!', '?', ' ']);
        if LIST.is_match(said) {
            let all = self.all();
            return Some(Ok(match all.len() {
                0 => "Nothing yet. When I finish a task with several steps, I remember how, and do it faster next time.".into(),
                n => format!("I know {n} task{}: {}.", if n == 1 { "" } else { "s" }, all.iter().rev().take(8).map(|w| w.asked.trim_end_matches('.').to_string()).collect::<Vec<_>>().join("; ")),
            }));
        }
        if ALL.is_match(said) {
            return Some(self.change(Vec::clear).map(|()| "All forgotten. I will work every task out anew.".into()));
        }
        if LAST.is_match(said) {
            let way = self.last.lock().unwrap().take()?;
            self.forget(&way);
            return Some(Ok(format!("Sorry. I have forgotten that way of doing \"{}\" and will work it out anew next time.", way.asked.trim_end_matches('.'))));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(steps: Vec<Step>) -> Notes {
        Notes { steps, ..Notes::default() }
    }

    fn act(commands: &[&str]) -> Step {
        Step::Act { app: "brave.exe".into(), commands: commands.iter().map(|c| c.to_string()).collect() }
    }

    #[test]
    fn learns_a_task_and_does_it_with_other_words() {
        let path = std::env::temp_dir().join(format!("ultron-learned-{}.json", uuid::Uuid::new_v4()));
        let learned = Learned::open(path.clone());
        let done = notes(vec![act(&["press \"Work Items\"", "press \"CREATE...\"", "press \"System Requirement\"", "fill \"Title\" \"falcon testing\"", "press \"Save\""])]);
        assert!(learned.from("Click on work items and make a system requirement named falcon testing.", &done, "Created it."));
        let learned = Learned::open(path.clone());
        let steps = |said: &str| learned.asked(said).map(|(_, s)| s);
        assert_eq!(steps("click on work items and make a system requirement named falcon testing").unwrap(), done.steps);
        let other = steps("Hey Ultron, click on work items, and make a system requirement named Door \"X\" sensor!").unwrap();
        assert!(other[0].words().contains(r#"fill "Title" "Door \"X\" sensor""#), "{other:?}");
        for not in ["click on work items", "make a system requirement named x", "click on work items and make a task named x"] {
            assert!(steps(not).is_none(), "{not}");
        }
        assert!(learned.answer("what have you learned?").unwrap().unwrap().contains("I know 1 task"));
        assert!(learned.answer("that was wrong").unwrap().is_ok() && learned.all().is_empty());
        assert!(learned.answer("that was wrong").is_none() && learned.answer("click save").is_none());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn leaves_alone_what_is_new_each_time() {
        let steps = || vec![Step::Open { open: "Notepad".into() }, act(&["type \"milk\"", "press ctrl+s"])];
        let ok = |asked: &str, notes: &Notes, answer: &str| lesson(asked, notes, answer).is_some();
        assert!(ok("open notepad and write milk", &notes(steps()), "Done."));
        assert!(!ok("open the latest mail and write milk", &notes(steps()), "Done."));
        assert!(!ok("open notepad and write a poem", &notes(steps()), "Done."), "the model made that up");
        assert!(!ok("open notepad and write milk", &notes(steps()), "I could not save it."));
        assert!(!ok("open notepad and write milk", &Notes { unnamed: true, ..notes(steps()) }, "Done."));
        assert!(!ok("open notepad and write milk", &Notes { failed: 2, ..notes(steps()) }, "Done."));
        assert!(!ok("write milk please", &notes(vec![act(&["type \"milk\""])]), "Done."), "one step is quick anyway");
    }

    #[test]
    fn keeps_several_open_parts_in_order() {
        let way = lesson("write to rahul smith saying see you soon", &notes(vec![act(&["type \"see you soon\"", "fill \"To\" \"rahul smith\""])]), "Sent.").unwrap();
        assert_eq!(way.steps, [act(&["type \"\u{27e6}1\u{27e7}\"", "fill \"To\" \"\u{27e6}0\u{27e7}\""])]);
        assert_eq!(way.words, ["write", "to", "\u{27e6}0\u{27e7}", "saying", "\u{27e6}1\u{27e7}"]);
    }
}

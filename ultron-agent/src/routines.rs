//! The user's own routines: one phrase that stands for several steps. "When I
//! say start work, open Teams, Polarion and Eclipse." Steps are plain requests,
//! or what was learned by watching (`watcher`).

use std::{fs, path::PathBuf, sync::{LazyLock, Mutex}};

use regex::Regex;
use serde::{Deserialize, Serialize};

fn re(text: &str) -> Regex {
    Regex::new(&format!("(?i){text}")).unwrap()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(untagged)]
pub enum Step {
    Say(String),
    /// Commands for the `act` tool in one app.
    Act { app: String, commands: Vec<String> },
    /// Anything the `open` tool opens.
    Open { open: String },
}

impl Step {
    pub fn words(&self) -> String {
        match self {
            Self::Say(text) => text.clone(),
            Self::Act { app, commands } => format!("in {app}: {}", commands.join(", ")),
            Self::Open { open } => format!("open {open}"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Routine {
    pub name: String,
    pub steps: Vec<Step>,
}

pub struct Routines {
    path: PathBuf,
    all: Mutex<Vec<Routine>>,
}

/// Letters and digits only, so that a comma heard or not makes no difference.
pub fn plain(text: &str) -> String {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect::<Vec<_>>().join(" ")
}

impl Routines {
    pub fn open(path: PathBuf) -> Self {
        let all = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path, all: Mutex::new(all) }
    }

    fn change(&self, with: impl FnOnce(&mut Vec<Routine>)) -> Result<(), String> {
        let mut all = self.all.lock().unwrap();
        let mut next = all.clone();
        with(&mut next);
        let temp = self.path.with_extension("tmp");
        serde_json::to_vec_pretty(&next).map_err(std::io::Error::from)
            .and_then(|bytes| fs::write(&temp, bytes))
            .and_then(|()| fs::rename(&temp, &self.path))
            .map_err(|e| format!("The routine could not be saved: {e}"))?;
        *all = next;
        Ok(())
    }

    pub fn all(&self) -> Vec<Routine> {
        self.all.lock().unwrap().clone()
    }

    pub fn save(&self, name: &str, steps: Vec<Step>) -> Result<(), String> {
        let name = name.trim().trim_matches(['"', '\'', '.', ',', '!', '?']).trim().to_string();
        let steps: Vec<Step> = steps.into_iter().filter(|s| !s.words().trim().is_empty()).take(60).collect();
        if plain(&name).is_empty() || name.chars().count() > 60 {
            return Err("A routine needs a short name.".into());
        }
        if steps.is_empty() {
            return Err("A routine needs at least one step.".into());
        }
        if ["stop", "wait", "yes", "no", "cancel", "ultron", "hello"].contains(&plain(&name).as_str()) {
            return Err(format!("\"{name}\" already means something else. Choose another name."));
        }
        self.change(|all| {
            all.retain(|r| plain(&r.name) != plain(&name));
            all.push(Routine { name, steps });
        })
    }

    pub fn delete(&self, name: &str) -> Result<bool, String> {
        if self.named(name).is_none() {
            return Ok(false);
        }
        self.change(|all| all.retain(|r| plain(&r.name) != plain(name))).map(|()| true)
    }

    fn named(&self, name: &str) -> Option<Routine> {
        let name = plain(name);
        self.all.lock().unwrap().iter().find(|r| plain(&r.name) == name).cloned()
    }

    /// The routine a message asks for: its name, alone or with "run".
    pub fn asked(&self, said: &str) -> Option<Routine> {
        static RUN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:run|start|do|begin|play|repeat)\s+(?:the\s+|my\s+)?(.+?)(?:\s+(?:routine|task|again))?$"));
        static HEAD: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:ok(?:ay)?|hey|hi|please|now|so|and|ultron|can you|could you)[\s,.!]+)+"));
        if said.len() > 120 {
            return None;
        }
        let said = HEAD.replace(said.trim(), "").trim().trim_end_matches(['.', '!', '?', ' ']).to_string();
        self.named(&said).or_else(|| RUN.captures(&said).and_then(|m| self.named(&m[1])))
    }

    pub fn list(&self) -> String {
        let all = self.all();
        match all.len() {
            0 => "You have no routines yet. Say, for example: when I say start work, open Teams and Outlook.".into(),
            _ => format!("Your routines: {}.", all.iter().map(|r| format!("{} ({} step{})", r.name, r.steps.len(), if r.steps.len() == 1 { "" } else { "s" })).collect::<Vec<_>>().join(", ")),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Wish {
    Save { name: String, steps: Vec<Step> },
    Delete(String),
    List,
}

/// "open Teams, Polarion and Eclipse together" as one step each.
pub fn split(text: &str) -> Vec<Step> {
    static BETWEEN: LazyLock<Regex> = LazyLock::new(|| re(r"\s*(?:,\s*(?:and\s+then|and|then|aur)\s+|\band\s+then\s+|\bthen\s+|\bafter\s+that\s+|\baur\s+phir\s+|\baur\s+|\band\s+|[,;\n]|\.\s)\s*"));
    static VERB: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:open|close|launch|start|switch|play|search|google|go|set|turn|mute|unmute|minimi[sz]e|maximi[sz]e|type|press|click|scroll|show|tell|read|send|create|make|write|run|brief|remind|take|check|give|increase|decrease|lower|raise|pause|say|log|join|call|download|copy|paste|save|print|put|move|snap|wait)\b")
    });
    static TOGETHER: LazyLock<Regex> = LazyLock::new(|| re(r"\s+(?:together|all\s+at\s+once|at\s+once|at\s+the\s+same\s+time|for\s+me|ek\s+saath)[.!\s]*$"));
    let text = TOGETHER.replace(text.trim(), "").trim().trim_end_matches(['.', '!']).to_string();
    let mut steps: Vec<String> = Vec::new();
    for part in BETWEEN.split(&text).map(str::trim).filter(|p| !p.is_empty()) {
        let opening = steps.last().and_then(|s| s.split_once(' ')).map(|(verb, _)| verb.to_lowercase()).filter(|v| ["open", "close", "launch", "start"].contains(&v.as_str()));
        match (VERB.is_match(part), opening) {
            // "open Teams, Eclipse": the verb counts for both.
            (false, Some(verb)) if part.split_whitespace().count() <= 4 => steps.push(format!("{verb} {part}")),
            // "write bread and milk" is one step.
            (false, _) if !steps.is_empty() => {
                let last = steps.last_mut().expect("just checked");
                *last = format!("{last} and {part}");
            }
            _ => steps.push(part.to_string()),
        }
    }
    steps.into_iter().map(Step::Say).collect()
}

pub fn read(text: &str) -> Option<Wish> {
    static SAVE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r#"^(?:(?:ok(?:ay)?|hey|please|ultron|now)[\s,.!]+)*(?:"#,
            r#"(?:when(?:ever)?|if|every\s+time)\s+i\s+say\s+(?:["“'](?P<q>[^"”']{2,60})["”']\s*,?\s*(?:then\s+|you\s+(?:should\s+|must\s+)?)?|(?P<n>[^,]{2,60}?)\s*(?:,\s*(?:then\s+|you\s+(?:should\s+|must\s+)?)?|\s+(?:then|you\s+should)\s+|\s+(?P<v>(?:open|close|play|launch|minimi[sz]e|mute|set|turn)\s)))(?P<do>.+)"#,
            r#"|(?:create|make|add|save|set\s+up)\s+(?:a\s+|my\s+)?(?:new\s+)?routine\s+(?:called\s+|named\s+)?["“']?(?P<n2>[^,:"”']{2,60}?)["”']?\s*(?:[:,]\s*|\s+(?:that|which|to)\s+(?:does\s+|will\s+)?)(?P<do2>.+)"#,
            r#"|jab\s+(?:bhi\s+)?(?:main|mai|mein)\s+["“']?(?P<n3>.{2,60}?)["”']?\s+(?:boloon|bolun|bolu|kahun|kahu|bolta\s+hu|bolti\s+hu)\b\s*,?\s*(?:to|tab|toh)?\s*,?\s*(?P<do3>.+))$"#
        ))
    });
    static DELETE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:delete|remove|forget|cancel)\s+(?:the\s+|my\s+)?(?:routine\s+(?:called\s+)?(.+)|(.+?)\s+routine)$"));
    static LIST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:show|list|tell|what|which)\b.{0,20}\broutines?\b.{0,15}|(?:my|meri|mere)\s+routines?(?:\s+(?:dikhao|batao))?)$"));
    if text.len() > 1_500 {
        return None;
    }
    let text = text.trim();
    let short = text.trim_end_matches(['.', '!', '?', ' ']);
    if LIST.is_match(short) {
        return Some(Wish::List);
    }
    if let Some(m) = DELETE.captures(short) {
        return Some(Wish::Delete(m.get(1).or(m.get(2))?.as_str().trim_matches(['"', '\'']).to_string()));
    }
    let m = SAVE.captures(text)?;
    let name = m.name("q").or(m.name("n")).or(m.name("n2")).or(m.name("n3"))?.as_str().trim();
    let what = m.name("do").or(m.name("do2")).or(m.name("do3"))?.as_str();
    let steps = split(&format!("{}{what}", m.name("v").map_or("", |v| v.as_str())));
    (!steps.is_empty()).then(|| Wish::Save { name: name.to_string(), steps })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(steps: &[&str]) -> Vec<Step> {
        steps.iter().map(|s| Step::Say(s.to_string())).collect()
    }

    #[test]
    fn reads_what_a_phrase_stands_for() {
        for (said, name, steps) in [
            ("When I say start work, open Teams, Polarion and Eclipse together.", "start work", vec!["open Teams", "open Polarion", "open Eclipse"]),
            ("when I say \"movie time\" open YouTube and set volume to 80", "movie time", vec!["open YouTube", "set volume to 80"]),
            ("whenever I say good night close Chrome and then mute the sound", "good night", vec!["close Chrome", "mute the sound"]),
            ("Create a routine called lunch: minimize everything, play some music", "lunch", vec!["minimize everything", "play some music"]),
            ("jab main kaam shuru bolun to open Teams aur Outlook", "kaam shuru", vec!["open Teams", "open Outlook"]),
        ] {
            assert_eq!(read(said), Some(Wish::Save { name: name.into(), steps: say(&steps) }), "{said}");
        }
        assert_eq!(read("delete the start work routine"), Some(Wish::Delete("start work".into())));
        assert_eq!(read("show my routines"), Some(Wish::List));
        for other in ["start work", "when I say it hurts, I mean it", "what routine do doctors advise for sleep and food every day?"] {
            assert!(!matches!(read(other), Some(Wish::Save { ref steps, .. }) if steps.len() > 1), "{other}");
        }
    }

    #[test]
    fn keeps_and_finds_them() {
        let path = std::env::temp_dir().join(format!("ultron-routines-{}.json", uuid::Uuid::new_v4()));
        let routines = Routines::open(path.clone());
        routines.save("Start work", say(&["open Teams"])).unwrap();
        routines.save("start work", vec![Step::Say("open Teams".into()), Step::Act { app: "Notepad".into(), commands: vec!["press \"File\"".into()] }]).unwrap();
        assert!(routines.save("stop", say(&["open Teams"])).is_err());
        let again = Routines::open(path.clone());
        assert_eq!(again.all().len(), 1);
        for said in ["Start work.", "hey ultron, start work", "run the start work routine", "Start, work!"] {
            assert_eq!(again.asked(said).unwrap().steps.len(), 2, "{said}");
        }
        assert!(again.asked("start working on the report").is_none());
        assert!(again.delete("start work").unwrap() && again.all().is_empty());
        fs::remove_file(path).unwrap();
    }
}

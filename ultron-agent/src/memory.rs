//! Long-term memory: Markdown notes, as QwenPaw keeps them. New notes go in
//! the app's working folder; QwenPaw's own notes are only read.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use regex::Regex;

const MAX_HITS: usize = 8;

/// `MEMORY.md` and `memory/**.md` under one folder.
fn notes(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: u8, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            // Links are skipped: they could point anywhere.
            if kind.is_dir() && depth > 0 {
                walk(&entry.path(), depth - 1, found);
            } else if kind.is_file() && entry.path().extension().is_some_and(|e| e == "md") {
                found.push(entry.path());
            }
        }
    }
    let mut found = Vec::new();
    let main = root.join("MEMORY.md");
    if fs::symlink_metadata(&main).is_ok_and(|m| m.is_file()) {
        found.push(main);
    }
    walk(&root.join("memory"), 2, &mut found);
    found
}

/// Lines that contain the most words of the query, best first.
pub fn search(roots: &[&Path], query: &str) -> String {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut hits = Vec::new();
    for path in roots.iter().flat_map(|root| notes(root)) {
        let Ok(text) = fs::read_to_string(&path) else { continue };
        for (number, line) in text.lines().enumerate() {
            let lower = line.to_lowercase();
            let score = words.iter().filter(|w| lower.contains(w.as_str())).count();
            if score > 0 {
                let place = format!("{}:{}", path.display(), number + 1);
                hits.push((score, place, crate::context::clip(line.trim(), 400).to_string()));
            }
        }
    }
    if hits.is_empty() {
        return "Nothing in memory matches.".into();
    }
    hits.sort_by_key(|hit| std::cmp::Reverse(hit.0));
    hits.iter()
        .take(MAX_HITS)
        .map(|(_, place, line)| format!("{place}: {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Notes that match a message, recalled before each turn so the model sees
/// them with where they came from. Short and common words are left out.
pub fn recall(roots: &[&Path], message: &str) -> Option<String> {
    let mut words: Vec<String> = message
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 4)
        .map(str::to_lowercase)
        .collect();
    words.sort();
    words.dedup();
    if words.is_empty() {
        return None;
    }
    let found = search(roots, &words.join(" "));
    (found != "Nothing in memory matches.").then(|| crate::context::clip(&found, 3_000).to_string())
}

/// Append one dated note to `MEMORY.md`.
pub fn remember(root: &Path, note: &str) -> std::io::Result<PathBuf> {
    let path = root.join("MEMORY.md");
    if fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
        return Err(std::io::Error::other("MEMORY.md is not a regular file"));
    }
    let mut file = fs::OpenOptions::new().create(true).append(true).open(&path)?;
    let line = note.split_whitespace().collect::<Vec<_>>().join(" ");
    writeln!(file, "- {}: {line}", chrono::Local::now().format("%Y-%m-%d"))?;
    Ok(path)
}

/// Something the user wants kept, not done on the screen.
#[derive(Debug, PartialEq)]
pub enum Told {
    Note(String),
    /// What to answer whenever they say something.
    Reply { to: String, with: String },
    /// What they said just before.
    Before,
}

fn re(text: &str) -> Regex {
    Regex::new(&format!("(?i){text}")).unwrap()
}

fn bare(text: &str) -> String {
    text.trim().trim_matches(|c: char| "\"'\u{201c}\u{201d}\u{2018}\u{2019}.,!? ".contains(c)).to_string()
}

/// Reads a wish to keep something. Such a wish begins with words that also
/// press buttons ("save ..."), so it has to be known before anything is clicked.
pub fn told(said: &str) -> Option<Told> {
    const KEEP: &str = r"(?:save|store|remember|keep|note(?:\s+down)?|memori[sz]e|yaad\s+(?:rakh\w*|kar\w*))";
    static HEAD: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:ok(?:ay)?|hey|hi|please|now|just|so|and|also|ultron|can you|could you|will you)[\s,.!]+)+"));
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^{KEEP}\s+(?:(?:this|that|it|tht|dat|these|isko|ise|yeh?)(?:\s+(?:in|to|into)\s+(?:your\s+|my\s+|the\s+)?memory)?|(?:in|to|into)\s+(?:your\s+|my\s+|the\s+)?memory)$")));
    static REPLY: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:{KEEP}|set|use)\s+(?P<y>.+?)\s+as\s+(?:a\s+|an\s+|the\s+|your\s+|my\s+)?(?:reply|answer|response)\s+(?:to|for|of|when\s+i\s+say)\s+(?:my\s+|the\s+)?(?P<x>.+)$")));
    static WHEN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:if|when|whenever|every\s*time)\s+i\s+(?:say|tell\s+you|greet\s+you\s+with)\s+(?P<x>.+?)[\s,]+(?:then\s+)?(?:in\s+(?:reply|return)\s+)?(?:(?:u|you)\s+(?:(?:should|must|have\s+to|will|need\s+to)\s+)?)?(?:say|reply|answer|respond)(?:\s+with)?\s+(?P<y>.+)$"));
    static CALLED: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:{KEEP}|set|use)\s+(?P<y>.+?)\s+as\s+(?:a\s+|the\s+|your\s+|my\s+)?(?P<k>(?:daily\s+|default\s+|usual\s+)?(?:greeting|salutation|nickname))$")));
    static KEPT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^{KEEP}\s+(?P<n>.+?)\s+(?:in|to|into)\s+(?:your\s+|my\s+|the\s+)?memory$")));
    static THAT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:remember|memori[sz]e|yaad\s+rakh\w*)\s+(?:that\s+|ki\s+|ke\s+)?(?P<n>.+)$"));
    static NEVER: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:do\s*n[o']?t|never)\s+(?:ever\s+)?(?:say|call\s+me)\s+(?P<w>.+)$"));
    static NOT_A_NOTE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:to|me|the\s+time|when|what|how|where|who|if)\b"));
    static VAGUE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:that|it|this|so|anything|nothing|a\s+word|again|more)\b"));
    if said.len() > 400 || said.contains('\n') || said.trim_end().ends_with('?') {
        return None;
    }
    let text = said.trim().replace('\u{2019}', "'");
    let text = HEAD.replace(&text, "");
    let text = text.trim().trim_end_matches(['.', '!', ' ']);
    if BEFORE.is_match(text) {
        // "Save it" alone is the button; with "memory" or "remember" it is not.
        return (!text.to_lowercase().starts_with("save") || text.to_lowercase().contains("memory")).then_some(Told::Before);
    }
    if let Some(m) = REPLY.captures(text).or_else(|| WHEN.captures(text)) {
        let (to, with) = (bare(&m["x"]), bare(&m["y"]));
        return (!to.is_empty() && !with.is_empty()).then_some(Told::Reply { to, with });
    }
    if let Some(m) = CALLED.captures(text) {
        return Some(Told::Note(format!("{}: {}", m["k"].to_lowercase(), bare(&m["y"]))));
    }
    if let Some(m) = KEPT.captures(text).or_else(|| THAT.captures(text)) {
        let note = m["n"].trim();
        return (!NOT_A_NOTE.is_match(note)).then(|| Told::Note(note.to_string()));
    }
    let word = NEVER.captures(text)?;
    (text.split_whitespace().count() <= 12 && !VAGUE.is_match(&word["w"])).then(|| Told::Note(text.to_string()))
}

/// Letters only, as speech is written in many ways.
fn sound(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase) {
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

/// What the user wants to hear when they say just this, if they once said so.
/// The last word on it counts.
pub fn reply(root: &Path, said: &str) -> Option<String> {
    static RULE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:if|when)\s+(?:(?:the\s+)?user|i)\s+says?\s+(?P<x>.+?),?\s+(?:then\s+)?(?:reply|say|answer|respond)(?:\s+with)?:?\s+(?P<y>.+)$"));
    let said = sound(said);
    if said.len() < 4 {
        return None;
    }
    let text = fs::read_to_string(root.join("MEMORY.md")).ok()?;
    text.lines().rev().filter_map(|line| RULE.captures(line)).find_map(|m| {
        let to = sound(&m["x"]);
        (crate::opener::distance(&said, &to) * 5 <= to.len()).then(|| bare(&m["y"]))
    })
}

/// Keeps what was told and says so.
pub fn keep(root: &Path, told: &Told) -> Result<String, String> {
    let (note, answer) = match told {
        Told::Note(note) => (note.clone(), format!("Okay, I will remember: {note}.")),
        Told::Reply { to, with } => (format!("When I say \"{to}\", reply \"{with}\""), format!("Okay. When you say \"{to}\", I will answer \"{with}\".")),
        Told::Before => return Err("There is nothing before this that I could remember.".into()),
    };
    remember(root, &note).map_err(|e| format!("I could not save it: {e}"))?;
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_it_is_told_instead_of_clicking() {
        let note = |n: &str| Some(Told::Note(n.into()));
        let reply = |to: &str, with: &str| Some(Told::Reply { to: to.into(), with: with.into() });
        // As they were said; the first opened Teams and typed to a person.
        assert_eq!(told("save wa alaikum assalam as reply  to my assalamualaikum"), reply("assalamualaikum", "wa alaikum assalam"));
        assert_eq!(told("just save tht in memory"), Some(Told::Before));
        assert_eq!(told("if i say assalamualaikum in reply u should say walaikumassalam"), reply("assalamualaikum", "walaikumassalam"));
        assert_eq!(told("save assalamualaikum as daily greeting"), note("daily greeting: assalamualaikum"));
        assert_eq!(told("iam muslim dont say namaste"), note("iam muslim dont say namaste"));
        assert_eq!(told("Remember that my server is called Delta."), note("my server is called Delta"));
        assert_eq!(told("when i say good night, reply with \"sleep well\""), reply("good night", "sleep well"));
        assert_eq!(told("remember this"), Some(Told::Before));
        for screen in ["save it", "save this", "save the file as report", "save this document as notes", "save the image to downloads", "remember to call Rahul at 5", "remember me", "don't say that",
            "create a work item named memory", "click save", "do you remember my name?", "keep going", "reply to Asha saying hello", "send hello as reply to Asha"] {
            assert_eq!(told(screen), None, "{screen}");
        }
    }

    #[test]
    fn answers_as_it_was_told() {
        let root = std::env::temp_dir().join(format!("ultron-reply-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        // A model wrote this one.
        remember(&root, "Greeting protocol: If user says assalamualaikum, reply with walaikumassalam").unwrap();
        assert_eq!(reply(&root, "Assalam-u-alaikum!").as_deref(), Some("walaikumassalam"));
        let said = keep(&root, &told("save wa alaikum assalam as reply to my assalamualaikum").unwrap()).unwrap();
        assert!(said.contains("wa alaikum assalam"), "{said}");
        assert_eq!(reply(&root, "asalamualaikum").as_deref(), Some("wa alaikum assalam"));
        assert_eq!(reply(&root, "open notepad"), None);
        assert!(keep(&root, &Told::Before).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn finds_what_was_remembered() {
        let root = std::env::temp_dir().join(format!("ultron-memory-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("memory")).unwrap();
        fs::write(root.join("memory/old.md"), "The server is in the basement\n").unwrap();
        remember(&root, "The user prefers\nshort answers").unwrap();
        let found = search(&[&root], "SHORT answers");
        assert!(found.contains("MEMORY.md:1") && found.contains("prefers short answers"), "{found}");
        assert!(search(&[&root], "basement").contains("old.md:1"));
        assert_eq!(search(&[&root], "zebra"), "Nothing in memory matches.");
        fs::remove_dir_all(root).unwrap();
    }
}

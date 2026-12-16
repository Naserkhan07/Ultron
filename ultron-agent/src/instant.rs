//! Requests that need no model: they run at once, use none of the provider's
//! limit and work when no model answers. The idea and many phrases are
//! Freefall's (github.com/walidboulanouar/freefall, MIT). Anything that is
//! more than one plain request goes to the model as before.

use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, PartialEq, Clone)]
pub enum Intent {
    Open(String),
    Search { youtube: bool, query: String },
    /// A line for the pilot, and what to say when it is done.
    Act { line: String, said: String },
    /// minimize, maximize, restore or close, and which window.
    Window { what: &'static str, app: String },
}

fn re(text: &str) -> Regex {
    Regex::new(&format!("(?i){text}")).unwrap()
}

static POLITE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:ok(?:ay)?|hey|hi|hello|please|now|just|so|ultron|can you|could you|will you|would you|i want you to|i want to)[\s,.!]+)+")
});
static AFTER: LazyLock<Regex> = LazyLock::new(|| re(r"(?:[\s,]+(?:please|for me|right now|now|quickly|ultron))+$"));
static TASK: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\b(and|then|in|into|on|onto|to|with|for|from|at|about|after|before|until|so|that|which|if|aur|phir|mein)\b|[,;:!?]")
});
static OPEN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:open|launch|start|run|show me|go to)\s+(?:up\s+)?(.+)$"));
static OPEN_HINDI: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(.+?)\s+(?:kholo|khol\s*do|kholna|open\s+karo|open\s+kar\s*do|chalu\s+karo|chala\s*do)$"));
static CLOSE_HINDI: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(.+?)\s+(?:band\s+(?:karo|kar\s*do|kardo)|close\s+(?:karo|kar\s*do|kardo))$"));
static EXTRA: LazyLock<Regex> =
    LazyLock::new(|| re(r"\s+(?:app|application|website|site|account|inbox|program|homepage)$"));
static ARTICLE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:the|my|a|an)\s+"));
static SEARCH: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:google\s+(?P<g>.+)",
        r"|search\s+(?P<e1>google|youtube|the web|the internet|online)\s+for\s+(?P<q1>.+)",
        r"|search\s+(?:for\s+)?(?P<q2>.+?)\s+(?:on|in)\s+(?P<e2>google|youtube|chrome|the web|the internet|(?:the |my )?browser)",
        r"|open\s+(?P<e3>google|youtube|(?:google\s+)?chrome|(?:the |my |a )?browser|brave|edge)\s+and\s+(?:search|look)\s+(?:(?:for|of|up|about)\s+)?(?P<q3>.+)",
        r"|play\s+(?P<y1>.+?)\s+(?:on|in)\s+youtube",
        r"|play\s+(?P<y2>.+?\s+(?:songs?|music|video|trailer)))$"
    ))
});
static MORE: LazyLock<Regex> = LazyLock::new(|| re(r"\bthen\b|[;:]"));
static SCROLL: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:scroll|page)\s+(up|down)(?:\s+(?:by\s+)?(\d{1,2})(?:\s+(?:times|lines|notches))?|\s+(a\s+(?:little\s+)?bit|a\s+little|a\s+lot|more))?$")
});
static PRESS: LazyLock<Regex> = LazyLock::new(|| re(r"^press\s+(?:the\s+)?([\w+ ]{1,30}?)(?:\s+keys?)?$"));
static TYPE: LazyLock<Regex> = LazyLock::new(|| re("^type\\s+[\"\u{201c}'](.+)[\"\u{201d}']$"));
static WINDOW: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(minimi[sz]e|maximi[sz]e|restore|close|quit|exit)\s+(?:the\s+|my\s+)?(.+?)(?:\s+(?:app|window|application))?$")
});

/// Exact phrases for one shortcut each.
static SHORTCUTS: LazyLock<Vec<(Regex, &str, &str)>> = LazyLock::new(|| {
    [
        (r"^(?:(?:go|switch)\s+to\s+)?(?:the\s+)?next\s+tab$", "ctrl+tab", "Next tab."),
        (r"^(?:(?:go|switch)\s+to\s+)?(?:the\s+)?prev(?:ious)?\s+tab$", "ctrl+shift+tab", "Previous tab."),
        (r"^(?:open\s+)?(?:a\s+)?new\s+tab$", "ctrl+t", "New tab."),
        (r"^zoom\s+in$", "ctrl+plus", "Zoomed in."),
        (r"^zoom\s+out$", "ctrl+minus", "Zoomed out."),
        (r"^(?:reload|refresh)(?:\s+(?:the|this)\s+page)?$", "f5", "Reloaded."),
        (r"^go\s+back(?:\s+a\s+page)?$", "alt+left", "Went back."),
        (r"^go\s+forward$", "alt+right", "Went forward."),
        (r"^undo(?:\s+(?:that|it|this))?$", "ctrl+z", "Undone."),
        (r"^(?:(?:turn\s+(?:the\s+)?)?volume\s+up|turn\s+up\s+(?:the\s+)?volume|(?:increase|raise)\s+(?:the\s+)?volume|louder)$", "volumeup", "Volume up."),
        (r"^(?:(?:turn\s+(?:the\s+)?)?volume\s+down|turn\s+down\s+(?:the\s+)?volume|(?:decrease|lower|reduce)\s+(?:the\s+)?volume|quieter)$", "volumedown", "Volume down."),
        (r"^(?:un)?mute(?:\s+(?:the\s+)?(?:sound|volume|pc))?$", "mute", "Done."),
        (r"^(?:pause|(?:pause|resume|play|stop)\s+(?:the\s+)?(?:music|song|video))$", "playpause", "Done."),
        (r"^(?:(?:next|skip)\s+(?:the\s+)?(?:song|track)|skip\s+this(?:\s+song)?)$", "nexttrack", "Next track."),
        (r"^previous\s+(?:song|track)$", "prevtrack", "Previous track."),
        (r"^show\s+(?:me\s+)?(?:the\s+)?desktop$", "win+d", "Here is the desktop."),
    ]
    .into_iter()
    .map(|(phrase, keys, said)| (re(phrase), keys, said))
    .collect()
});

const VAGUE: [&str; 15] =
    ["it", "this", "that", "window", "tab", "app", "something", "file", "link", "all", "everything", "up", "over", "again", "them"];
const GOOGLE_OWN: [&str; 8] = ["chrome", "maps", "drive", "docs", "sheets", "photos", "meet", "calendar"];

pub fn read(text: &str) -> Option<Intent> {
    if text.len() > 200 || text.contains('\n') {
        return None;
    }
    let text = text.trim().replace('\u{2019}', "'");
    let text = POLITE.replace(&text, "");
    let text = text.trim().trim_end_matches(['.', '!', '?', ' ']);
    let text = AFTER.replace(text, "");
    let text = text.trim();
    let act = |line: String, said: String| Some(Intent::Act { line, said });

    if let Some((_, keys, said)) = SHORTCUTS.iter().find(|(phrase, ..)| phrase.is_match(text)) {
        return act(format!("press {keys}"), said.to_string());
    }
    if let Some(m) = SCROLL.captures(text) {
        let much = match (m.get(2), m.get(3)) {
            (Some(n), _) => n.as_str().parse::<u32>().ok()?.clamp(1, 30),
            (_, Some(w)) if w.as_str().contains("lot") => 12,
            (_, Some(w)) if !w.as_str().contains("more") => 2,
            _ => 5,
        };
        let way = m[1].to_lowercase();
        return act(format!("scroll {way} {much}"), format!("Scrolled {way}."));
    }
    if let Some(m) = SEARCH.captures(text) {
        let get = |names: &[&str]| names.iter().find_map(|n| m.name(n)).map(|v| v.as_str().trim().to_string());
        let query = get(&["g", "q1", "q2", "q3", "y1", "y2"])?;
        let youtube = get(&["y1", "y2"]).is_some() || get(&["e1", "e2", "e3"]).is_some_and(|e| e.eq_ignore_ascii_case("youtube"));
        if m.name("g").is_none() || !GOOGLE_OWN.contains(&query.to_lowercase().as_str()) {
            return (!query.is_empty() && !MORE.is_match(&query)).then_some(Intent::Search { youtube, query });
        }
    }
    if let Some(m) = TYPE.captures(text) {
        return act(format!("type \"{}\"", m[1].replace('\\', "\\\\").replace('"', "\\\"")), "Typed it.".into());
    }
    if let Some(m) = PRESS.captures(text) {
        let keys = m[1].replace(" plus ", "+").replace(' ', "+");
        crate::winctl::parse_keys(&keys).ok()?;
        return act(format!("press {keys}"), format!("Pressed {keys}."));
    }
    let plain = |name: &str| {
        let name = ARTICLE.replace(name, "");
        let name = EXTRA.replace(&name, "").trim().to_string();
        let fits = !name.is_empty() && name.split(' ').count() <= 4 && !TASK.is_match(&name);
        (fits && !VAGUE.contains(&name.to_lowercase().as_str())).then_some(name)
    };
    if let Some(m) = WINDOW.captures(text) {
        let what = match &m[1].to_lowercase()[..3] {
            "min" => "minimize",
            "max" => "maximize",
            "res" => "restore",
            _ => "close",
        };
        return Some(Intent::Window { what, app: plain(&m[2])? });
    }
    if let Some(m) = CLOSE_HINDI.captures(text) {
        return Some(Intent::Window { what: "close", app: plain(&m[1])? });
    }
    let m = OPEN.captures(text).or_else(|| OPEN_HINDI.captures(text))?;
    plain(&m[1]).map(Intent::Open)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plain_requests() {
        for (said, name) in [
            ("Open Chrome.", "Chrome"), ("open my gmail account", "gmail"), ("Can you open YouTube?", "YouTube"),
            ("Hey Ultron, please open Microsoft Teams for me", "Microsoft Teams"), ("launch the calculator app", "calculator"),
            ("open example.com", "example.com"), ("chrome kholo", "chrome"), ("open the downloads folder", "downloads folder"),
            ("start notepad", "notepad"),
        ] {
            assert_eq!(read(said), Some(Intent::Open(name.into())), "{said}");
        }
        for (said, youtube, query) in [
            ("Open chrome and search for semantic analysis", false, "semantic analysis"),
            ("search YouTube for lo-fi music", true, "lo-fi music"),
            ("play Believer on YouTube", true, "Believer"),
            ("search for rust books on google", false, "rust books"),
            ("google train timings to Chennai", false, "train timings to Chennai"),
        ] {
            assert_eq!(read(said), Some(Intent::Search { youtube, query: query.into() }), "{said}");
        }
        assert_eq!(read("scroll down a little"), Some(Intent::Act { line: "scroll down 2".into(), said: "Scrolled down.".into() }));
        assert!(matches!(read("pause the music"), Some(Intent::Act { line, .. }) if line == "press playpause"));
        assert!(matches!(read("press ctrl s"), Some(Intent::Act { line, .. }) if line == "press ctrl+s"));
        assert_eq!(read("calculator band karo"), Some(Intent::Window { what: "close", app: "calculator".into() }));
        assert_eq!(read("close notepad"), Some(Intent::Window { what: "close", app: "notepad".into() }));
    }

    #[test]
    fn leaves_everything_else_to_the_model() {
        for said in [
            "open notepad and write a poem", "open the file I saved yesterday in documents", "what is the capital of France?", "hi",
            "search my notes", "type a reply to Anna", "open it", "start a new project with Rust", "close the deal with them", "play",
            "show me how to cook rice", "run the tests and tell me what fails", "go to sleep at ten", "play a game with me",
        ] {
            assert_eq!(read(said), None, "{said}");
        }
    }
}

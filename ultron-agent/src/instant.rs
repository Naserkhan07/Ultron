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
    /// minimize, maximize, restore or close, and which window. Without a name
    /// it is the one in front.
    Window { what: &'static str, app: String },
    /// Click something by what it is called, or without a name where the mouse is.
    Click { how: Click, what: String },
    /// Only the name of something. It is clicked if just that is on the screen.
    Named(String),
    /// Rest the mouse on something.
    Hover(String),
    /// Move the mouse by so many pixels.
    Nudge(i32, i32),
    /// Move the mouse to a part of the screen, in thirds: 0, 1 or 2.
    Spot(i32, i32),
    /// What to type into the calculator, such as "+79=".
    Sum(String),
    /// Tell the time, or the date.
    Clock { date: bool },
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Click {
    Left,
    Right,
    Double,
}

impl Click {
    fn of(word: &str) -> Self {
        match word.to_lowercase() {
            w if w.starts_with("right") => Self::Right,
            w if w.starts_with("double") => Self::Double,
            _ => Self::Left,
        }
    }
}

fn re(text: &str) -> Regex {
    Regex::new(&format!("(?i){text}")).unwrap()
}

static POLITE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:ok(?:ay)?|hey|hi|hello|please|now|just|so|and also|also|and|ultron|can you|could you|will you|would you|i want you to|i want to)[\s,.!]+)+")
});
static AFTER: LazyLock<Regex> = LazyLock::new(|| re(r"(?:[\s,]+(?:please|for me|right now|now|quickly|ultron))+$"));
static TASK: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\b(and|then|in|into|on|onto|to|with|for|from|at|about|after|before|until|so|that|which|if|aur|phir|mein)\b|[,;:!?]")
});
static OPEN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:open|launch|start|run|show me|go to|switch to|bring up|take me to)\s+(?:up\s+)?(.+)$"));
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
/// Said without quotes: everything after it is the text. What sounds like a
/// wish for something to be written is left to a model.
static DICTATE: LazyLock<Regex> = LazyLock::new(|| re(r"^type(?:\s+(?:out|in|down))?[\s:,]+(.+)$|^(.+?)\s+(?:type|likh)\s*(?:karo|kar\s*do|do|o)$"));
static NOT_DICTATED: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:an?|some|me|my|the|something|it|this|that|in|into|on|here|about)\b)|\b(?:in|into|on)\s+(?:the|my)\s+\S+(?:\s+\S+)?$|",
        r"\b(?:and|then|aur|phir)\s+(?:then\s+)?(?:press|hit|click|tap|send|save|submit|enter|close|open|minimi[sz]e|maximi[sz]e|copy|select|search|go|type|scroll)\b"
    ))
});
/// "Open Brave minimize", said in one breath.
static ONE_BREATH: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?P<a>.*?\b(?:open|launch|start|switch\s+to|go\s+to)\s+\S+?(?:\s+\S+?){0,2}?)\s+",
        r"(?P<b>(?:minimi[sz]e|maximi[sz]e|scroll\s+(?:up|down)|full\s*screen|close\s+(?:it|this|the\s+tab)|new\s+tab|type\s+\S|refresh|reload|zoom\s+(?:in|out)).*)$"
    ))
});
/// "In Notepad, type hello": the app first.
static IN_APP: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:in|on)\s+(?:the\s+|my\s+)?(?P<app>[\w.+-]+(?:\s+[\w.+-]+)?)\s*,?\s+",
        r"(?P<b>(?:type|press|click|double|right|tap|scroll|minimi[sz]e|maximi[sz]e|close|open\s+(?:a\s+)?new|new|next|copy|paste|cut|undo|redo|save|select|zoom|refresh|reload|go\s+(?:back|to))\b.*)$"
    ))
});
/// Every window of an app, not only the one in front.
static CLOSE_ALL: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:completely|fully|totally|entirely)\s+(?:close|quit|exit)\s+(?P<a>.+)",
        r"|(?:close|quit|exit)\s+(?P<b>.+?)\s+(?:completely|fully|totally|entirely)",
        r"|(?:close|quit|exit)\s+all\s+(?:the\s+|my\s+)?(?P<c>.+?)(?:\s+windows)?)$"
    ))
});
static WINDOW: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(minimi[sz]e|maximi[sz]e|restore|close|quit|exit)\s+(?:the\s+|my\s+)?(.+?)(?:\s+(?:app|window|application))?$")
});

const CLICKS: &str = r"double[\s-]*click|right[\s-]*click|left[\s-]*click|click|tap";
static CLICK: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?P<how>{CLICKS}|press|push|hit|select|choose)(?:\s+(?:on|at))?(?:\s+(?:the|my|this|that))?\s+(?P<what>.+)$"))
});
static CLICK_HINDI: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?P<what>.+?)(?:\s+(?:pe|par|per|ko))?\s+(?:(?P<how>{CLICKS}|press)\s+(?:karo|karna|kar\s*do|kar\s*de|kijiye)|daba\s*o|daba\s*do)$"))
});
static CLICK_HERE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?:(?:yahan|yaha|idhar)(?:\s+(?:pe|par))?\s+)?(?P<how>{CLICKS})(?:\s+(?:here|now|karo|kar\s*do))*$"))
});
const MOUSE: &str = r"(?:the\s+|my\s+)?(?:mouse|cursor|pointer)";
static HOVER: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?:(?:move|take|bring|put)\s+{MOUSE}\s+(?:to|on|over|onto|at)|hover\s+(?:over|on)|{MOUSE}\s+ko\s+(?P<h>.+?)\s+(?:pe|par|per)\s+(?:le\s*jao|le\s*ja|rakho|lao))(?:\s+(?:the|my))?(?:\s+(?P<e>.+))?$"))
});
static NUDGE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^move\s+(?:{MOUSE}\s+)?(?:a\s+(?P<bit>(?:little\s+)?bit|little)\s+)?(?:to\s+the\s+)?(?P<way>up|down|left|right)(?:\s+(?:by\s+)?(?:(?P<n>\d{{1,4}})(?:\s*(?:pixels?|px))?|a\s+(?P<bit2>(?:little\s+)?bit|little|lot)))?$"))
});
static SPOT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?P<down>top|upper|middle|bottom|lower)?[\s-]*(?P<across>left|right|cent(?:er|re)|middle)?)(?:\s+(?:corner|side|edge))?(?:\s+of\s+(?:the\s+|my\s+)?screen)?$")
});
/// More than one thing to do, or something that has to be worked out.
static SEVERAL: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:and|then|after|before|until|which|if|aur|phir)\b|[,;:]|[.!?]\s"));

/// "Clikc on Edit": click, typed in a hurry. What is to be written stays.
fn typed_well(text: &str) -> std::borrow::Cow<'_, str> {
    static CLICK_MISTYPED: LazyLock<Regex> =
        LazyLock::new(|| re(r"\b(?:clikc|clcik|cilck|lcick|ckick|clikck|clikk|clik|clic|klick|clck|cick|cllick|cliick|clickk|clicck|clicl)\b"));
    static WRITES: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:type|write|search|google|send|likh\w*)\b"));
    if WRITES.is_match(text) { text.into() } else { CLICK_MISTYPED.replace_all(text, "click") }
}

/// A name and nothing else, such as "edit" or "work items please". None for
/// small talk, a question, or anything with a verb that is no name.
pub fn bare(text: &str) -> Option<Intent> {
    static TALK: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:yes|yeah|yep|yup|no|nope|nah|ok|okay|sure|fine|good|great|nice|cool|wow|thanks?|thank\s+you|hello|hi|hey|bye|stop|wait|continue|go\s+on|again|help|",
            r"haan?|nahi|theek|accha|shukriya|sorry|please|really|right|correct|wrong|done|test|testing|ultron|both|all|none|first|second|third|last|one|two|three)\b|",
            r"^(?:what|who|why|how|when|where|which|is|are|do|does|did|can|could|would|should|will|tell|say|explain|give|find|check|look|see|let|i|you|we|it|this|that|my|me)\b|\?"
        ))
    });
    let text = POLITE.replace(text.trim(), "").into_owned();
    let text = AFTER.replace(text.trim_end_matches(['.', '!', ' ']), "").trim().to_string();
    let fits = (2..=40).contains(&text.chars().count()) && text.split_whitespace().count() <= 4 && !SEVERAL.is_match(&text);
    (fits && !TALK.is_match(&text) && !is_command(&text)).then_some(Intent::Named(text))
}

/// Whether something is to be done, not only answered.
pub fn is_command(text: &str) -> bool {
    static DO: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:completely|then|go\s+and)\s+)?(?:open|close|quit|exit|launch|start|stop|switch|change|set|turn|fill|tick|untick|uncheck|submit|click|tap|press|push|hit|type|write|enter|paste|copy|cut|",
            r"select|choose|scroll|minimi[sz]e|maximi[sz]e|restore|move|drag|resize|play|pause|skip|mute|unmute|increase|decrease|lower|raise|search|",
            r"go|clear|delete|remove|save|send|reply|rename|create|make|draw|download|install|uninstall|refresh|reload|zoom|log|sign|join|call|put|add|undo|redo|show|bring)\b",
            r"|\b(?:karo|kar\s*do|kardo|kholo|khol\s*do|band|chalao|chala\s*do|likho|bhejo|dabao|hatao|dikhao)\b"
        ))
    });
    DO.is_match(POLITE.replace(typed_well(text).trim(), "").trim())
}

/// Whether a command begins with opening something.
pub fn is_opening(text: &str) -> bool {
    static OPENS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:open|launch|start|go\s+to|bring|show|play|search)\b|\b(?:kholo|khol\s*do|chalao|chala\s*do)\b"));
    OPENS.is_match(POLITE.replace(typed_well(text).trim(), "").trim())
}

/// Whether a command wants something done inside an app, so that opening the
/// app alone does not fulfil it.
pub fn is_inside_an_app(text: &str) -> bool {
    static INSIDE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:completely|then|now|go\s+and)\s+)?(?:close|quit|exit|stop|switch|change|set|turn|fill|tick|untick|uncheck|submit|click|tap|press|push|hit|type|write|enter|paste|copy|cut|select|choose|scroll|",
            r"minimi[sz]e|maximi[sz]e|restore|move|drag|resize|pause|skip|mute|unmute|increase|decrease|lower|raise|go\s+back|clear|delete|remove|save|send|reply|rename|",
            r"refresh|reload|zoom|add|undo|redo)\b"
        ))
    });
    INSIDE.is_match(POLITE.replace(text.trim(), "").trim())
}

/// The part of the screen meant, in thirds.
fn spot(text: &str) -> Option<(i32, i32)> {
    let m = SPOT.captures(text).filter(|m| m.name("down").or(m.name("across")).is_some())?;
    let part = |name: &str| m.name(name).map(|p| p.as_str().to_lowercase());
    let down = match part("down").as_deref() {
        Some("top" | "upper") => 0,
        Some("bottom" | "lower") => 2,
        _ => 1,
    };
    let across = match part("across").as_deref() {
        Some("left") => 0,
        Some("right") => 2,
        _ => 1,
    };
    Some((across, down))
}

/// Requests for the mouse itself.
fn mouse(text: &str) -> Option<Intent> {
    let named = |what: &str| {
        let what = what.trim().trim_matches(['"', '\'']).trim();
        let fits = !what.is_empty() && what.split_whitespace().count() <= 8 && !SEVERAL.is_match(what);
        (fits && !["it", "this", "that", "them", "something", "here", "there", "again"].contains(&what.to_lowercase().as_str())).then(|| what.to_string())
    };
    if let Some(m) = CLICK_HERE.captures(text) {
        return Some(Intent::Click { how: Click::of(&m["how"]), what: String::new() });
    }
    if let Some(m) = NUDGE.captures(text) {
        let far = match (m.name("n"), m.name("bit").or(m.name("bit2"))) {
            (Some(n), _) => n.as_str().parse().ok()?,
            (_, Some(much)) if much.as_str().eq_ignore_ascii_case("lot") => 400,
            (_, Some(_)) => 40,
            _ => 120,
        };
        return Some(match m["way"].to_lowercase().as_str() {
            "up" => Intent::Nudge(0, -far),
            "down" => Intent::Nudge(0, far),
            "left" => Intent::Nudge(-far, 0),
            _ => Intent::Nudge(far, 0),
        });
    }
    if let Some(m) = HOVER.captures(text) {
        let what = m.name("e").or(m.name("h"))?.as_str();
        return spot(what).map(|(x, y)| Intent::Spot(x, y)).or_else(|| named(what).map(Intent::Hover));
    }
    if let Some(m) = CLICK.captures(text).or_else(|| CLICK_HINDI.captures(text)) {
        return Some(Intent::Click { how: Click::of(m.name("how").map_or("", |h| h.as_str())), what: named(&m["what"])? });
    }
    None
}

/// The window in front, whatever it is called.
static THIS_WINDOW: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?P<a>minimi[sz]e|maximi[sz]e)|(?P<b>minimi[sz]e|maximi[sz]e|restore|close|quit|exit)\s+(?:it|this|that|(?:the|this|that)\s+(?:window|app|application|one)|window)",
        r"|(?P<full>(?:make\s+(?:it|this)\s+)?(?:full[\s-]*screen|bigger|big|large))",
        r"|(?:isko|ise|isse|usko|ye|yeh|window|window\s+ko)\s+(?P<c>bada|maximi[sz]e|minimi[sz]e|chhota|chota|band|close)\s*(?:karo|kar\s*do|kardo))$"
    ))
});
static CLOCK: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:what(?:'s|\s+is)?|tell\s+me)\s+)?(?:the\s+)?(?:current\s+)?time(?:\s+is\s+it)?(?:\s+(?:now|kya\s+(?:hua|ho\s+raha)(?:\s+hai)?))?$",
        r"|^(?:abhi\s+)?kitne\s+baje(?:\s+(?:hai|hain))?$",
        r"|^(?P<date>(?:what(?:'s|\s+is)?\s+)?(?:the\s+|today's\s+)?date(?:\s+(?:is\s+it\s+)?today)?|what\s+day\s+is\s+(?:it|today)(?:\s+today)?|aaj\s+(?:kya\s+)?(?:date|tareekh|din)(?:\s+kya)?(?:\s+hai)?)$"
    ))
});
static TASKBAR: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:click|tap)\s+(?:on\s+)?(?:the\s+)?(.+?)(?:\s+icon)?\s+(?:on|in|from)\s+(?:the\s+)?task\s*bar$"));
/// The end of a sentence with more after it.
static NEXT_SENTENCE: LazyLock<Regex> = LazyLock::new(|| re(r"[.!?]+\s+\S"));
static BETWEEN: LazyLock<Regex> = LazyLock::new(|| {
    re(r"[.!?]+\s+|\s*,?\s+(?:and\s+then|after\s+that|aur\s+phir|then|phir|and|aur)\s+|\s*,\s*")
});

/// A request of one or more plain steps, or None if any of it needs a model.
pub fn read_all(text: &str) -> Option<Vec<Intent>> {
    let text = &*typed_well(text);
    let tidy = POLITE.replace(text.trim(), "").into_owned();
    if let Some(m) = IN_APP.captures(&tidy) {
        return read_all(&format!("open {} and {}", &m["app"], &m["b"]));
    }
    if let Some(m) = ONE_BREATH.captures(&tidy)
        && !BETWEEN.is_match(m["a"].trim())
        && !["and", "then", "aur", "phir"].iter().any(|w| m["a"].to_lowercase().ends_with(&format!(" {w}")))
    {
        return read_all(&format!("{} and {}", m["a"].trim_end_matches(','), &m["b"]));
    }
    if let Some(one) = read(text) {
        return Some(vec![one]);
    }
    if text.len() > 300 || text.contains('\n') {
        return None;
    }
    // Where each part begins and the one before it ends.
    let mut cuts = vec![(0, 0)];
    cuts.extend(BETWEEN.find_iter(text).map(|m| (m.start(), m.end())));
    cuts.push((text.len(), text.len()));
    let parts = cuts.len() - 1;
    let (mut steps, mut at) = (Vec::new(), 0);
    while at < parts {
        // The longest that makes sense: "add 20 and 30" is one step.
        let whole = text[cuts[at].1..cuts[parts].0].trim();
        if whole.is_empty() {
            break;
        }
        if text[cuts[at].1..cuts[at + 1].0.max(cuts[at].1)].trim().is_empty() {
            at += 1;
            continue;
        }
        // "Click A, B and then C": the names after the first are clicked too.
        let one_more = || match (steps.last(), bare(&text[cuts[at].1..cuts[at + 1].0])) {
            (Some(Intent::Click { how, what }), Some(Intent::Named(name))) if !what.is_empty() => Some((at + 1, Intent::Click { how: *how, what: name })),
            _ => None,
        };
        let (to, step) = (at + 1..=parts).rev().find_map(|to| read(&text[cuts[at].1..cuts[to].0]).map(|step| (to, step))).or_else(one_more)?;
        // "Minimize Brave, minimize it" is one wish, said twice.
        let again = matches!((steps.last(), &step), (Some(Intent::Window { what: before, .. }), Intent::Window { what, app }) if before == what && app.is_empty());
        if !again {
            steps.push(step);
        }
        at = to;
    }
    (!steps.is_empty() && steps.len() <= 10).then_some(steps)
}

/// A calculation said aloud, as the keys of a calculator: "no, plus seventy
/// nine" is "+79=". None if there is any other word in it.
fn sum(text: &str) -> Option<String> {
    static LEAD: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:no|now|and|then|do|please|calculate|compute|solve|type|enter|write|put|what\s+is|what's|how\s+much\s+is|some|the|an?|additions?|calculations?|of|like|number)\s+|(?P<add>add|sum)\s+)+")
    });
    let lower = text.to_lowercase().replace(['"', '\u{201c}', '\u{201d}', '?', '!'], " ").replace("no,", "no ");
    let lower = lower.trim().trim_end_matches('.').to_string();
    let adds = LEAD.captures(&lower).is_some_and(|m| m.name("add").is_some()) || lower.contains("addition");
    // The dash in "twenty-one" is no minus.
    static DASH: LazyLock<Regex> = LazyLock::new(|| re(r"([a-z])-([a-z])"));
    let rest = DASH.replace_all(&LEAD.replace(&lower, ""), "$1 $2").into_owned();
    let mut spaced = String::new();
    for c in rest.chars() {
        match c {
            '+' | '*' | '/' | '=' | '%' | '\u{d7}' | '\u{f7}' | '-' | '\u{2212}' => spaced.push_str(&format!(" {c} ")),
            _ => spaced.push(c),
        }
    }
    let spaced = spaced.replace("multiplied by", "times").replace("divided by", "/").replace("divide by", "/").replace("equal to", "equals").replace("is equals", "equals");
    // "1,000" is one number, "20, 30" are two.
    let words: Vec<String> = spaced
        .split_whitespace()
        .flat_map(|w| {
            let listed = w.ends_with(',');
            let bare = w.trim_end_matches(',').replace(',', "");
            if listed { vec![bare, ",".into()] } else { vec![bare] }
        })
        .collect();
    let small = |w: &str| {
        const UNITS: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
            "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
        UNITS.iter().position(|u| *u == w).map(|n| n as u64)
    };
    let tens = |w: &str| ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"].iter().position(|t| *t == w).map(|n| (n as u64 + 2) * 10);
    let big = |w: &str| Some(match w { "thousand" => 1_000, "lakh" | "lac" => 100_000, "million" => 1_000_000, "crore" => 10_000_000, _ => return None });

    let mut keys = String::new();
    // The number being said: what is finished, the part being added to, and
    // the size of its last word, as "twenty one" is a number and "one twenty" two.
    let mut number: Option<(u64, u64, u64)> = None;
    let (mut digits, mut operators) = (false, 0);
    let mut all = words.iter().peekable();
    while let Some(word) = all.next() {
        let word = word.as_str();
        if let Some(n) = small(word) {
            if digits { return None }
            number = Some(match number {
                None => (0, n, if n < 10 { 1 } else { 10 }),
                Some((done, part, last)) if last > 10 || (last == 10 && n < 10 && part % 10 == 0 && part % 100 >= 20) => (done, part + n, 1),
                _ => return None,
            });
            continue;
        }
        if let Some(n) = tens(word) {
            if digits { return None }
            number = Some(match number {
                None => (0, n, 10),
                Some((done, part, last)) if last > 10 => (done, part + n, 10),
                _ => return None,
            });
            continue;
        }
        if word == "hundred" {
            let (done, part, _) = number.unwrap_or((0, 1, 1));
            number = Some((done, part.max(1) * 100, 100));
            continue;
        }
        if let Some(size) = big(word) {
            let (done, part, _) = number.unwrap_or((0, 1, 1));
            number = Some((done + part.max(1) * size, 0, size));
            continue;
        }
        if word == "and" && number.is_some_and(|(_, _, last)| last >= 100) && all.peek().is_some_and(|w| small(w.as_str()).is_some() || tens(w.as_str()).is_some()) {
            continue;
        }
        if let Some((done, part, _)) = number.take() {
            keys += &(done + part).to_string();
            digits = true;
        }
        let operator = match word {
            "plus" | "+" | "jama" => "+",
            "and" | "," if adds => "+",
            "minus" | "-" | "\u{2212}" | "ghata" => "-",
            "times" | "into" | "x" | "*" | "\u{d7}" | "guna" => "*",
            "/" | "\u{f7}" | "over" => "/",
            "%" | "percent" => "%",
            "equals" | "equal" | "=" => "=",
            "point" => ".",
            _ if !digits && word.starts_with(|c: char| c.is_ascii_digit()) && word.chars().all(|c| c.is_ascii_digit() || c == '.') => {
                keys += word;
                digits = true;
                continue;
            }
            _ => return None,
        };
        if !matches!(operator, "." | "=") {
            // "plus and" is one plus.
            if keys.ends_with(['+', '-', '*', '/']) { return None }
            operators += 1;
        }
        keys += operator;
        digits = false;
    }
    if let Some((done, part, _)) = number {
        keys += &(done + part).to_string();
    }
    if operators > 0 && keys.ends_with(|c: char| c.is_ascii_digit() || c == '%') {
        keys.push('=');
    }
    (!keys.is_empty() && keys.len() <= 60).then_some(keys)
}

/// What is said of an app: "open", its name, and what is around them.
static OF_AN_APP: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?P<before>.*?\b(?:open|launch|start|close|maximi[sz]e|minimi[sz]e|switch\s+to)\s+(?:up\s+)?(?:the\s+|my\s+)?)(?P<name>[^.,!?]+?)(?P<after>[.!?\s]*)$")
});

#[derive(Debug, PartialEq)]
pub enum Heard {
    /// Nothing about an app, or one that is known.
    Fine,
    /// An app's name was misheard; this is the text as it was meant.
    Mended(String),
    /// Something to open that nobody knows.
    Unsure,
}

/// Puts right the names of apps in what was heard. `known` tells whether there
/// is something of a name, `alike` gives the one that sounds like it.
pub fn mend(text: &str, known: &dyn Fn(&str) -> bool, alike: &dyn Fn(&str) -> Option<String>) -> Heard {
    let (mut out, mut mended, mut unsure, mut from) = (String::new(), false, false, 0);
    let ends: Vec<(usize, usize)> = BETWEEN.find_iter(text).map(|m| (m.start(), m.end())).chain([(text.len(), text.len())]).collect();
    for (to, next) in ends {
        let part = &text[from..to];
        let name = OF_AN_APP.captures(part).filter(|m| {
            let name = m["name"].to_lowercase();
            name.split_whitespace().count() <= 4 && !TASK.is_match(&name) && !VAGUE.contains(&name.as_str()) && !known(&EXTRA.replace(&name, ""))
        });
        match name {
            Some(m) => match alike(&m["name"]) {
                Some(meant) => {
                    out += &format!("{}{meant}{}", &m["before"], &m["after"]);
                    mended = true;
                }
                None => {
                    out += part;
                    unsure = true;
                }
            },
            None => out += part,
        }
        out += &text[to..next];
        from = next;
    }
    match (mended, unsure) {
        (true, _) => Heard::Mended(out),
        (_, true) => Heard::Unsure,
        _ => Heard::Fine,
    }
}

/// Exact phrases for one shortcut each.
static SHORTCUTS: LazyLock<Vec<(Regex, &str, &str)>> = LazyLock::new(|| {
    [
        (r"^(?:(?:go|switch)\s+to\s+)?(?:the\s+)?next\s+tab$", "ctrl+tab", "Next tab."),
        (r"^(?:(?:go|switch)\s+to\s+)?(?:the\s+)?prev(?:ious)?\s+tab$", "ctrl+shift+tab", "Previous tab."),
        (r"^(?:open\s+)?(?:a\s+)?(?:new|another)\s+tab(?:\s+(?:kholo|open\s+karo))?$", "ctrl+t", "New tab."),
        (r"^close\s+(?:the\s+|this\s+|current\s+)*tab$|^(?:ye\s+|yeh\s+|is\s+)?tab\s+(?:ko\s+)?(?:band|close)\s+(?:karo|kar\s*do)$", "ctrl+w", "Closed the tab."),
        (r"^(?:reopen|open)\s+(?:the\s+)?(?:last\s+|closed\s+)+tab(?:\s+again)?$", "ctrl+shift+t", "Opened it again."),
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
        (r"^(?:(?:click|press|tap|hit)\s+(?:on\s+)?(?:the\s+)?(?:windows?|start|win)(?:\s+(?:button|key|icon|menu))?|open\s+(?:the\s+)?start(?:\s+menu)?)$", "win", "Pressed the Windows button."),
        (r"^show\s+(?:me\s+)?(?:the\s+)?desktop$", "win+d", "Here is the desktop."),
        (r"^copy(?:\s+(?:it|this|that|the\s+(?:text|selection|file|page|document)|this\s+(?:text|file|page|document)))?(?:\s+(?:karo|kar\s*do))?$", "ctrl+c", "Copied."),
        (r"^cut(?:\s+(?:it|this|that|the\s+(?:text|selection|file|page|document)|this\s+(?:text|file|page|document)))?$", "ctrl+x", "Cut."),
        (r"^paste(?:\s+(?:it|this|that|the\s+(?:text|selection|file|page|document)|this\s+(?:text|file|page|document)))?(?:\s+(?:here|karo|kar\s*do))?$", "ctrl+v", "Pasted."),
        (r"^select\s+(?:all|everything)(?:\s+(?:text|of\s+it))?$", "ctrl+a", "Selected everything."),
        (r"^redo(?:\s+(?:it|this|that|the\s+(?:text|selection|file|page|document)|this\s+(?:text|file|page|document)))?$", "ctrl+y", "Done again."),
        (r"^save(?:\s+(?:it|this|that|the\s+(?:text|selection|file|page|document)|this\s+(?:text|file|page|document)))?(?:\s+(?:karo|kar\s*do))?$", "ctrl+s", "Pressed save."),
        (r"^print(?:\s+(?:it|this|that|the\s+(?:text|selection|file|page|document)|this\s+(?:text|file|page|document)))?$", "ctrl+p", "Opened printing."),
        (r"^(?:open\s+)?(?:a\s+)?new\s+window$", "ctrl+n", "New window."),
        (r"^(?:first)\s+tab$|^(?:go|switch)\s+to\s+(?:the\s+)?first\s+tab$", "ctrl+1", "First tab."),
        (r"^last\s+tab$|^(?:go|switch)\s+to\s+(?:the\s+)?last\s+tab$", "ctrl+9", "Last tab."),
        (r"^(?:go|scroll)\s+(?:back\s+)?to\s+(?:the\s+)?(?:top|start|beginning)(?:\s+of\s+(?:the\s+|this\s+)?(?:page|document|file))?$", "ctrl+home", "At the top."),
        (r"^(?:go|scroll)\s+to\s+(?:the\s+)?(?:bottom|end)(?:\s+of\s+(?:the\s+|this\s+)?(?:page|document|file))?$", "ctrl+end", "At the end."),
        (r"^(?:next\s+line|new\s+line|enter|press\s+(?:the\s+)?enter(?:\s+(?:key|button))?)$", "enter", "Pressed enter."),
        (r"^(?:escape|cancel(?:\s+(?:it|this|that))?)$", "esc", "Pressed escape."),
        (r"^(?:delete|remove)(?:\s+(?:it|this|that|the\s+selection|(?:this|the|the\s+selected)\s+(?:file|text|folder)))?$", "delete", "Pressed delete."),
        (r"^(?:backspace|delete\s+(?:the\s+)?last\s+(?:letter|character))$", "backspace", "Deleted a letter."),
        (r"^delete\s+(?:the\s+)?last\s+word$", "ctrl+backspace", "Deleted the last word."),
        (r"^rename(?:\s+(?:it|this|(?:the|this)\s+(?:file|folder)))?$", "f2", "Type the new name."),
        (r"^(?:make\s+(?:it|this|the\s+text)\s+)?bold$", "ctrl+b", "Bold."),
        (r"^(?:make\s+(?:it|this|the\s+text)\s+)?italics?$", "ctrl+i", "Italic."),
        (r"^underline(?:\s+(?:it|this|the\s+text))?$|^make\s+(?:it|this)\s+underlined?$", "ctrl+u", "Underlined."),
        (r"^(?:reset\s+(?:the\s+)?zoom|(?:zoom\s+)?(?:normal|100\s*%?)\s+(?:zoom|size))$", "ctrl+0", "Normal size."),
        (r"^(?:switch|change)\s+(?:the\s+)?(?:windows?|apps?)$|^(?:go\s+to\s+)?(?:the\s+)?(?:previous|last)\s+(?:window|app)$", "alt+tab", "Switched."),
        (r"^show\s+(?:me\s+)?(?:all\s+)?(?:the\s+|my\s+)?(?:open\s+)?windows$|^task\s+view$", "win+tab", "Here are all windows."),
        (r"^minimi[sz]e\s+(?:all|everything)(?:\s+(?:the\s+)?(?:windows|apps))?$|^(?:sab|saare?\s+windows?)\s+(?:band|minimi[sz]e)\s+(?:karo|kar\s*do)$", "win+d", "Here is the desktop."),
        (r"^(?:snap|move|put)\s+(?:it|this|(?:the|this)\s+window)\s+(?:to\s+|on\s+)?(?:the\s+)?left(?:\s+(?:side|half))?$", "win+left", "On the left."),
        (r"^(?:snap|move|put)\s+(?:it|this|(?:the|this)\s+window)\s+(?:to\s+|on\s+)?(?:the\s+)?right(?:\s+(?:side|half))?$", "win+right", "On the right."),
        (r"^(?:take|capture)\s+(?:a\s+)?(?:screen\s*shot|screen)(?:\s+of\s+(?:the|my)\s+screen)?$|^screen\s*shot(?:\s+(?:lo|le\s*lo))?$", "win+printscreen", "Saved a screenshot in Pictures, Screenshots."),
        (r"^(?:open|show)\s+(?:me\s+)?(?:the\s+|my\s+)?notifications?(?:\s+(?:center|centre|panel))?$", "win+n", "Here are your notifications."),
        (r"^(?:open|show)\s+(?:me\s+)?(?:the\s+)?(?:quick\s+settings|action\s+cent(?:er|re))$", "win+a", "Quick settings."),
        (r"^(?:open|show)\s+(?:me\s+)?(?:the\s+|my\s+)?clipboard(?:\s+history)?$", "win+v", "Your clipboard."),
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
    let spoken = text;
    let text = AFTER.replace(text, "");
    let text = text.trim();
    let act = |line: String, said: String| Some(Intent::Act { line, said });

    if let Some(m) = CLOCK.captures(text) {
        return Some(Intent::Clock { date: m.name("date").is_some() });
    }
    if let Some(m) = THIS_WINDOW.captures(text) {
        let word = m.name("a").or(m.name("b")).or(m.name("c")).map_or("max".into(), |w| w.as_str().to_lowercase());
        let what = match &word[..3] {
            "min" | "chh" | "cho" => "minimize",
            "max" | "bad" => "maximize",
            "res" => "restore",
            _ => "close",
        };
        return Some(Intent::Window { what, app: String::new() });
    }
    if NEXT_SENTENCE.is_match(text) && !TYPE.is_match(text) {
        return None;
    }
    if let Some(m) = TASKBAR.captures(text) {
        return Some(Intent::Open(m[1].to_string()));
    }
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
    static SEND: LazyLock<Regex> = LazyLock::new(|| re(r"^send(?:\s+(?:it|this|(?:the|this)\s+message))?$|^bhej\s*(?:do|o)$"));
    if SEND.is_match(text) {
        return act("press enter".into(), "Sent it with enter.".into());
    }
    static TAB: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:go|switch)\s+to\s+)?tab\s+(?:number\s+)?([1-8])$"));
    if let Some(m) = TAB.captures(text) {
        return act(format!("press ctrl+{}", &m[1]), format!("Tab {}.", &m[1]));
    }
    if let Some(m) = PRESS.captures(text) {
        let keys = m[1].replace(" plus ", "+").replace(' ', "+");
        // The plus key types "=" without shift; on a calculator it is a button.
        if crate::winctl::parse_keys(&keys).is_ok() && !["plus", "minus"].contains(&keys.to_lowercase().as_str()) {
            return act(format!("press {keys}"), format!("Pressed {keys}."));
        }
    }
    if let Some(intent) = mouse(text) {
        return Some(intent);
    }
    if let Some(keys) = sum(text) {
        return Some(Intent::Sum(keys));
    }
    if let Some(m) = DICTATE.captures(spoken) {
        let words = m.get(1).or(m.get(2)).map_or("", |w| w.as_str().trim());
        if words.is_empty() || NOT_DICTATED.is_match(words) {
            return None;
        }
        return act(format!("type \"{}\"", words.replace('\\', "\\\\").replace('"', "\\\"")), "Typed it.".into());
    }
    let plain = |name: &str| {
        let name = crate::opener::without_local(name);
        let name = ARTICLE.replace(&name, "");
        let name = EXTRA.replace(&name, "").trim().to_string();
        let fits = !name.is_empty() && name.split(' ').count() <= 4 && !TASK.is_match(&name);
        (fits && !VAGUE.contains(&name.to_lowercase().as_str())).then_some(name)
    };
    if let Some(m) = CLOSE_ALL.captures(text) {
        return Some(Intent::Window { what: "close all", app: plain(m.name("a").or(m.name("b")).or(m.name("c"))?.as_str())? });
    }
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
    fn clicks_said_in_everyday_words() {
        let click = |what: &str| Intent::Click { how: Click::Left, what: what.into() };
        for (said, wanted) in [
            ("clikc on requirement", vec![click("requirement")]),
            ("select test run", vec![click("test run")]),
            ("click on report and then edit", vec![click("report"), click("edit")]),
            ("click requirement, work items and edit", vec![click("requirement"), click("work items"), click("edit")]),
        ] {
            assert_eq!(read_all(said), Some(wanted), "{said}");
        }
        assert_eq!(read_all("click on login and tell me what it says"), None);
        assert_eq!(read_all("select all"), read_all("select everything"));
        assert_eq!(bare("edit"), Some(Intent::Named("edit".into())));
        assert_eq!(bare("Work items please"), Some(Intent::Named("Work items".into())));
        for talk in ["yes", "ok", "thanks", "hello ultron", "what is this", "send", "delete it", "how are you?", "explain work items"] {
            assert_eq!(bare(talk), None, "{talk}");
        }
    }

    #[test]
    fn tells_a_command_from_a_question() {
        for command in ["Now switch the calculator to scientific mode.", "Ok, close it", "isko band karo", "Please write hello there"] {
            assert!(is_command(command), "{command}");
        }
        assert!(is_inside_an_app("Go back to standard mode.") && is_inside_an_app("Now switch the calculator to scientific mode."));
        assert!(!is_inside_an_app("Open Chrome.") && !is_inside_an_app("Play some music") && !is_inside_an_app("Go to YouTube"));
        for other in ["What is the capital of France?", "He is an open-drift gardener.", "Tell me a joke", "How do I open a jar?"] {
            assert!(!is_command(other), "{other}");
        }
    }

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
    fn does_all_kinds_of_things_in_any_app() {
        let line = |said: &str| match read(said) {
            Some(Intent::Act { line, .. }) => line,
            other => format!("{other:?}"),
        };
        for (said, wanted) in [
            ("Copy this", "press ctrl+c"), ("paste it here", "press ctrl+v"), ("Select all.", "press ctrl+a"), ("save it", "press ctrl+s"),
            ("save the file", "press ctrl+s"), ("go to the top", "press ctrl+home"), ("scroll to the bottom", "press ctrl+end"),
            ("Take a screenshot.", "press win+printscreen"), ("minimize everything", "press win+d"), ("move this window to the left", "press win+left"),
            ("switch window", "press alt+tab"), ("delete this file", "press delete"), ("make it bold", "press ctrl+b"), ("send it", "press enter"),
            ("go to tab 3", "press ctrl+3"), ("cancel", "press esc"), ("redo that", "press ctrl+y"), ("rename this file", "press f2"),
            ("Type hello, how are you?", "type \"hello, how are you\""), ("type call me now", "type \"call me now\""), ("namaste likho", "type \"namaste\""),
        ] {
            assert_eq!(line(said), wanted, "{said}");
            assert!(crate::winctl::parse_keys(wanted.trim_start_matches("press ")).is_ok() || wanted.starts_with("type"), "{wanted}");
        }
        let window = |what| Intent::Window { what, app: String::new() };
        let brave = || Intent::Open("Brave".into());
        for said in ["Open Brave minimize.", "Open Brave and minimize it", "Ok, open Brave, minimize"] {
            assert_eq!(read_all(said), Some(vec![brave(), window("minimize")]), "{said}");
        }
        assert_eq!(read("Switch to Brave"), Some(brave()));
        for said in ["In Notepad, type good morning", "open Notepad and type good morning", "open Notepad type good morning"] {
            let steps = read_all(said).unwrap_or_default();
            assert!(matches!(&steps[..], [Intent::Open(app), Intent::Act { line, .. }] if app == "Notepad" && line == "type \"good morning\""), "{said}: {steps:?}");
        }
        let steps = read_all("type hello and press enter").unwrap();
        assert!(matches!(&steps[..], [Intent::Act { line: a, .. }, Intent::Act { line: b, .. }] if a == "type \"hello\"" && b == "press enter"), "{steps:?}");
        for said in ["type a poem about rain", "type something nice in the chat", "delete all my old mails", "save the world from boredom", "send a message to Rahul",
            "open the letter I wrote about closing the shop", "how do I copy a file"] {
            assert_eq!(read_all(said), None, "{said}");
        }
    }

    #[test]
    fn reads_what_the_mouse_should_do() {
        let click = |how, what: &str| Some(Intent::Click { how, what: what.into() });
        for (said, how, what) in [
            ("click on Save", Click::Left, "Save"), ("Click the Save as button.", Click::Left, "Save as button"),
            ("okay, click on the settings icon please", Click::Left, "settings icon"), ("press the plus button", Click::Left, "plus button"),
            ("double click on Recycle Bin", Click::Double, "Recycle Bin"), ("right-click the desktop icon", Click::Right, "desktop icon"),
            ("Save pe click karo", Click::Left, "Save"), ("settings par click kar do", Click::Left, "settings"),
            ("play button dabao", Click::Left, "play button"), ("File pe right click karo", Click::Right, "File"),
            ("click", Click::Left, ""), ("right click here", Click::Right, ""), ("click karo", Click::Left, ""), ("tap Sign in", Click::Left, "Sign in"),
        ] {
            assert_eq!(read(said), click(how, what), "{said}");
        }
        assert_eq!(read("move the mouse to the Save button"), Some(Intent::Hover("Save button".into())));
        assert_eq!(read("mouse ko settings pe le jao"), Some(Intent::Hover("settings".into())));
        assert_eq!(read("move the mouse to the top right corner"), Some(Intent::Spot(2, 0)));
        assert_eq!(read("move the cursor to the center of the screen"), Some(Intent::Spot(1, 1)));
        assert_eq!(read("move the mouse left"), Some(Intent::Nudge(-120, 0)));
        assert_eq!(read("move the mouse down by 50 pixels"), Some(Intent::Nudge(0, 50)));
        assert_eq!(read("close this window"), Some(Intent::Window { what: "close", app: String::new() }));
        assert!(matches!(read("Close the tab"), Some(Intent::Act { line, .. }) if line == "press ctrl+w"));
        assert!(matches!(read("Ok, open another tab."), Some(Intent::Act { line, .. }) if line == "press ctrl+t"));
        assert!(matches!(read("press enter"), Some(Intent::Act { .. })));
        for said in ["click on Save and then close it", "click it", "click on that", "move the file to downloads", "press release for our launch and a summary",
            "move the meeting to the top of my list", "Open Notepad. Write a poem about rain."] {
            assert_eq!(read(said), None, "{said}");
        }
    }

    #[test]
    fn reads_what_people_really_said() {
        let window = |what, app: &str| Intent::Window { what, app: app.into() };
        for said in ["Maximize it.", "maximize", "Maximize this window", "make it full screen", "isko bada karo"] {
            assert_eq!(read(said), Some(window("maximize", "")), "{said}");
        }
        assert_eq!(read("Completely close Notepad."), Some(window("close all", "Notepad")));
        assert_eq!(read("close all chrome windows"), Some(window("close all", "chrome")));
        assert_eq!(read("And also minimize my teams."), Some(window("minimize", "teams")));
        assert_eq!(read_all("Ok, minimize my notepad, minimize it."), Some(vec![window("minimize", "notepad")]));
        assert_eq!(read("close it"), Some(window("close", "")));
        assert_eq!(read("minimize that"), Some(window("minimize", "")));
        assert!(matches!(read("Ok, click Windows button."), Some(Intent::Act { line, .. }) if line == "press win"));
        assert_eq!(read("Okay, what's the time?"), Some(Intent::Clock { date: false }));
        assert_eq!(read("kitne baje hain"), Some(Intent::Clock { date: false }));
        assert_eq!(read("what is the date today"), Some(Intent::Clock { date: true }));
        assert_eq!(read("click on Teams in the taskbar"), Some(Intent::Open("Teams".into())));

        let open = |app: &str| Intent::Open(app.into());
        assert_eq!(read("Start my Polarian from local."), Some(open("Polarian")));
        assert_eq!(read("Okay, start a pollven from local."), Some(open("pollven")));
        let nine = || Intent::Click { how: Click::Left, what: "9".into() };
        assert_eq!(read_all("Open carefully then open Gallegulator."), Some(vec![open("carefully"), open("Gallegulator")]));
        assert_eq!(read_all("Now close get greater. Close calculator"), Some(vec![window("close", "get greater"), window("close", "calculator")]));
        assert_eq!(read_all("Click \"9\". Click 9."), Some(vec![nine(), nine()]));
        assert_eq!(read_all("open calculator, maximize it and add 20 and 30"),
            Some(vec![open("calculator"), window("maximize", ""), Intent::Sum("20+30=".into())]));
        assert_eq!(read_all("open notepad and write a poem"), None);
        assert_eq!(read_all("Open chrome and search for cats and dogs"), Some(vec![Intent::Search { youtube: false, query: "cats and dogs".into() }]));
    }

    #[test]
    fn reads_calculations() {
        for (said, keys) in [
            ("Now twenty one.", "21"), ("No plus seventy nine.", "+79="), ("55 plus 23 plus 99", "55+23+99="), ("20+ 40+ 9999", "20+40+9999="),
            ("one hundred and five times two", "105*2="), ("two thousand twenty six minus 26", "2026-26="), ("add 20 and 30", "20+30="),
            ("1,000 divided by eight", "1000/8="), ("do additions like 20, 40 plus 7", "20+40+7="), ("three point five into 2", "3.5*2="), ("equals", "="),
            ("five lakh plus one", "500000+1="), ("what is 9 plus 99?", "9+99="), ("twenty-one plus one", "21+1="),
        ] {
            assert_eq!(sum(said), Some(keys.to_string()), "{said}");
        }
        for said in ["twenty people", "one twenty", "plus plus", "what is love", "now", "5 6"] {
            assert_eq!(sum(said), None, "{said}");
        }
    }

    #[test]
    fn puts_misheard_apps_right() {
        let known = |name: &str| ["notepad", "calculator"].contains(&name.to_lowercase().as_str());
        let alike = |name: &str| name.to_lowercase().starts_with('g').then(|| "Calculator".to_string());
        assert_eq!(mend("Open gel glitter.", &known, &alike), Heard::Mended("Open Calculator.".into()));
        assert_eq!(mend("Okay, open Notepad then open Gallegulator.", &known, &alike), Heard::Mended("Okay, open Notepad then open Calculator.".into()));
        assert_eq!(mend("Open Notepad.", &known, &alike), Heard::Fine);
        assert_eq!(mend("Open carefully.", &known, &alike), Heard::Unsure);
        assert_eq!(mend("What is the weather?", &known, &alike), Heard::Fine);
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

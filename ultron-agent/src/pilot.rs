//! Operating the PC: open, look, act. The way of working is Freefall's
//! (github.com/walidboulanouar/freefall, MIT): short command lines, controls
//! by number, a fresh look after every act, and a question only before what
//! cannot be undone (`gate`). Where Freefall reads screenshots this reads the
//! app's own controls, so any text model can use it.

use std::{path::PathBuf, sync::{LazyLock, Mutex}, time::Duration};

use serde_json::{Value, json};

use crate::{
    App, context,
    desktop::{Desktop, Window},
    finder::{self, Area, Kind, Thing},
    gate::{self, Place, Verdict},
    instant::{Click, Intent},
    opener::{self, Opener, Target},
    winctl,
};

pub const OPEN: &str = "open";
pub const LOOK: &str = "look";
pub const ACT: &str = "act";

const MAX_LINES: usize = 10;
const MAX_ELEMENTS: usize = 150;
const MAX_LOOK: usize = 9_000;
/// What is only seen in the picture, beside what the app tells.
const MAX_SEEN: usize = 90;
/// How long a look after an act waits for the app's own list of controls. Big
/// apps take two seconds; the picture has what is needed long before.
const PATIENCE: Duration = Duration::from_millis(650);
/// How long the next thing to press may take to come up.
const COMES_UP: Duration = Duration::from_millis(3_000);
/// Keys that mean the same whatever window is in front.
const MEDIA: [&str; 6] = ["volumeup", "volumedown", "mute", "playpause", "nexttrack", "prevtrack"];

fn is_global_key(keys: &str) -> bool {
    let lower = keys.to_lowercase();
    MEDIA.contains(&lower.as_str()) || matches!(lower.as_str(), "win+d" | "win" | "win+tab" | "win+n" | "win+a" | "win+v" | "win+printscreen" | "alt+tab")
}

#[derive(Clone, Debug)]
struct Element {
    handle: String,
    role: String,
    name: String,
    secret: bool,
    middle: Option<(i32, i32)>,
    /// For what was found in the picture: the app itself does not tell of it.
    seen: Option<Thing>,
}

impl Element {
    /// Something to press, not to write in.
    fn is_button(&self) -> bool {
        matches!(self.role.as_str(), "button" | "menuitem" | "link" | "tab" | "checkbox" | "radiobutton" | "icon")
    }

    /// Models also "type" on a calculator's keys. That is a press if the text
    /// is what the key says; anything else would press the wrong key.
    fn takes(&self, text: &str) -> Result<(), String> {
        if called(&self.name, text) {
            return Ok(());
        }
        Err(format!("this is the {}, not a field, so \"{text}\" was not entered; press the right button by its name, such as press \"Name\"", self.label()))
    }

    /// An icon seen in the picture that nobody has named.
    fn is_unknown(&self) -> bool {
        self.name.is_empty() && self.seen.as_ref().is_some_and(|s| s.kind == Kind::Icon)
    }

    fn label(&self) -> String {
        if self.is_unknown() {
            let (x, y) = self.middle.unwrap_or_default();
            return format!("the icon without a name at {x},{y}");
        }
        format!("{} \"{}\"", self.role, self.name)
    }
}

/// What is on a key, and what Windows calls it.
const SIGNS: [(&str, &str); 27] = [
    ("0", "zero"), ("1", "one"), ("2", "two"), ("3", "three"), ("4", "four"), ("5", "five"), ("6", "six"), ("7", "seven"),
    ("8", "eight"), ("9", "nine"), ("+", "plus"), ("-", "minus"), ("\u{2212}", "minus"), ("*", "multiply by"), ("x", "multiply by"),
    ("\u{d7}", "multiply by"), ("/", "divide by"), ("\u{f7}", "divide by"), ("=", "equals"), ("%", "percent"), ("c", "clear"),
    // What the picture of these signs is called.
    ("ce", "clear entry"), ("x", "close"), ("\u{d7}", "close"), ("+", "add"), ("-", "minimize"),
    ("\u{2212}", "minimize"),
];

/// Whether a control with this name is the one meant by `said`. Only the
/// whole name counts: "Delete" must never press "Delete all".
fn called(name: &str, said: &str) -> bool {
    let plain = |text: &str| {
        let mut text = text.trim().trim_end_matches(['.', '\u{2026}', ':']).to_lowercase();
        // Some apps put the keys in the name: "Unmute (Ctrl+Shift+M)".
        if let Some((before, keys)) = text.strip_suffix(')').and_then(|t| t.rsplit_once('('))
            && !before.trim().is_empty()
            && winctl::parse_keys(&keys.replace(' ', "")).is_ok()
        {
            text = before.to_string();
        }
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let (name, meant) = (plain(name), plain(said));
    !meant.is_empty() && (name == meant || SIGNS.iter().any(|(sign, word)| *sign == meant && *word == name))
}

/// The number of the control meant by its name.
fn find_named(elements: &[Element], number: Option<usize>, name: &str) -> Result<usize, String> {
    let list = |found: &[usize]| found.iter().take(6).map(|n| format!("#{n} {}", elements[n - 1].label())).collect::<Vec<_>>().join(", ");
    let all = |wanted: &dyn Fn(&Element) -> bool| -> Vec<usize> {
        elements.iter().enumerate().filter(|(_, e)| wanted(e)).map(|(at, _)| at + 1).collect()
    };
    let mut found = all(&|e| called(&e.name, name));
    if let Some(n) = number.filter(|n| found.contains(n)) {
        return Ok(n);
    }
    // A label often has the same name as the button it belongs to.
    if found.iter().any(|n| elements[n - 1].is_button()) {
        found.retain(|n| elements[n - 1].is_button());
    }
    match found.as_slice() {
        [one] => Ok(*one),
        [] => {
            // Text read from a picture can be a letter off: "Hiah Scores".
            let said = letters(name);
            let off = |e: &Element| {
                let read = letters(&e.name);
                said.len() >= 5 && e.seen.is_some() && opener::distance(&read, &said) <= (said.len() / 6).max(1)
            };
            if let [one] = all(&off).as_slice() {
                return Ok(*one);
            }
            let word = name.trim().to_lowercase();
            let near = all(&|e| !word.is_empty() && e.name.to_lowercase().contains(&word));
            Err(match near.is_empty() {
                true => format!("nothing here is called \"{name}\"; use a name from the list below"),
                false => format!("nothing is called exactly \"{name}\"; did you mean {}?", list(&near)),
            })
        }
        several => Err(format!("{} controls are called \"{name}\": {}; give the number too, such as press #{} \"{name}\"", several.len(), list(several), several[0])),
    }
}

/// Takes the number off everything its name is enough for. Models mix numbers
/// up far more often than names, and take a number where they see one.
fn number_only_where_needed(line: String, elements: &[Element]) -> String {
    let start = line.len() - line.trim_start().len();
    let Some((number, rest)) = line[start..].strip_prefix('#').and_then(|l| l.split_once(' ')) else { return line };
    let Some(element) = number.parse::<usize>().ok().and_then(|n| elements.get(n - 1)) else { return line };
    let pressed = element.is_button() || element.seen.is_some();
    match pressed && find_named(elements, None, &element.name).is_ok() {
        true => format!("{}{rest}", &line[..start]),
        false => line,
    }
}

/// What was seen last: the `#numbers` of a look hold until the next one.
#[derive(Clone, Default)]
struct Screen {
    window: Option<Window>,
    elements: Vec<Element>,
    field: String,
    /// The window as it was then.
    shot: Option<finder::Shot>,
    /// The edges of the window then.
    edges: Option<[i32; 4]>,
}

pub struct Pilot {
    pub opener: Opener,
    names: finder::Names,
    screen: Mutex<Screen>,
    /// One pair of hands: two chats must not act at the same time.
    hands: tokio::sync::Mutex<()>,
}

/// Web pages are slow to read from outside the browser.
const BROWSERS: [&str; 8] =
    ["chrome.exe", "brave.exe", "msedge.exe", "firefox.exe", "opera.exe", "vivaldi.exe", "arc.exe", "zen.exe"];

pub fn is_pilot_tool(name: &str) -> bool {
    matches!(name, OPEN | LOOK | ACT)
}

pub fn definitions() -> Vec<Value> {
    let tool = |name: &str, about: &str, properties: Value, required: &[&str]| {
        json!({"type": "function", "function": {"name": name, "description": about,
            "parameters": {"type": "object", "properties": properties, "required": required}}})
    };
    vec![
        tool(
            OPEN,
            "Open anything on the user's PC and bring it to the front: an installed app by its everyday name (\"Teams\", \"Chrome\", \
             \"Calculator\"), a website in the user's own browser with their logins (\"Gmail\", \"youtube.com\", a full URL), a folder \
             (\"Downloads\"), or a document by its full path. Also switches to an app that is already open. To search the web in the \
             user's browser open \"https://www.google.com/search?q=...\". Returns what is now on screen.",
            json!({"what": {"type": "string"}}),
            &["what"],
        ),
        tool(
            LOOK,
            "See what is on screen: the open windows, and the text and controls of one of them. Press them by name; only what has no \
             name of its own, and fields to type in, have a number (#1, #2 ...). Without app it \
             reads the window in front. Works for any app: what the app does not tell by itself (games, players, drawing programs, \
             remote screens) is read from its picture on this PC, text and icons with their exact place. The numbers are for act \
             and hold until the next look.",
            json!({"app": {"type": "string", "description": "Optional: an app name or part of a window title"},
                   "find": {"type": "string", "description": "Optional: only what contains this text"}}),
            &[],
        ),
        tool(
            ACT,
            "Use the app you looked at. Give one or more command lines, run in order:\n\
             press \"Name\" (click the button, link, tab, menu item or box called exactly that, such as press \"Save\"; best, as \
             numbers are easily mixed up)\n\
             press #N \"What it is\" (for one without a name; never guess: if you are not sure, use another way)\n\
             press #N \"Name\" (when several have the same name)\n\
             type #N \"text\" (put text in field N)\n\
             type \"text\" (type where the cursor is)\n\
             press enter, press ctrl+s, press alt+left (keys)\n\
             point #N (rest the mouse on it without clicking, to learn what an icon without a name is)\n\
             scroll down 5, scroll up 5\n\
             window maximize|minimize|restore|close (never use keys such as alt+space for this)\n\
             wait 1000 (milliseconds)\n\
             Every call takes seconds, so give the whole way in one call: all steps you can foresee, in order, also those on menus and \
             windows that only come up on the way, such as [\"press \\\"File\\\"\", \"press \\\"Save as\\\"\", \"type \\\"notes\\\"\", \
             \"press enter\"]. Each name is looked for as the screen changes; numbers only hold until it does, so use names. It stops at \
             the first line that fails and returns the screen as it is then, with new numbers.",
            json!({"commands": {"type": "array", "items": {"type": "string"}},
                   "app": {"type": "string", "description": "Optional: the app to use, if it is not the one you looked at last; it is brought to the front"}}),
            &["commands"],
        ),
    ]
}

const BROWSER_NAMES: [&str; 8] = ["chrome", "google chrome", "firefox", "edge", "microsoft edge", "opera", "brave", "safari"];

#[derive(Debug, PartialEq)]
enum Line {
    Press(usize),
    Point(usize),
    /// By name, with a number if one was given. Becomes a `Press` before use.
    Named(Option<usize>, String),
    TypeIn(usize, String),
    Type(String),
    Keys(String),
    Scroll(i64),
    Window(String),
    Wait(u64),
}

/// The text of a quoted or bare argument.
fn text_of(rest: &str) -> String {
    let rest = rest.trim();
    let inner = rest.strip_prefix('"').and_then(|r| r.strip_suffix('"')).unwrap_or(rest);
    inner.replace("\\n", "\n").replace("\\\"", "\"").replace("\\\\", "\\")
}

fn keys_of(text: &str) -> Option<String> {
    let keys = text.trim_matches('"').replace(" + ", "+").replace(' ', "+");
    winctl::parse_keys(&keys).is_ok().then_some(keys)
}

fn parse(line: &str) -> Result<Line, String> {
    let line = line.trim().trim_end_matches(';');
    let (verb, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let rest = rest.trim();
    let number = |text: &str| text.trim_start_matches('#').trim_end_matches([',', ':']).parse::<usize>().ok().filter(|n| *n > 0);
    let bad = || format!("cannot read '{line}'; write lines like: press \"Save\", press #3, type #4 \"text\", press ctrl+s, scroll down 5");
    match verb.to_lowercase().as_str() {
        "press" | "click" | "focus" | "select" | "toggle" | "tap" => match number(rest) {
            Some(n) if rest.starts_with('#') || verb != "press" => Ok(Line::Press(n)),
            _ if rest.starts_with('#') => {
                // Also as a line of the list is written: #32 button "Five".
                let (first, more) = rest.split_once(char::is_whitespace).ok_or_else(bad)?;
                let n = number(first).ok_or_else(bad)?;
                let name = more.find('"').map_or(more, |at| &more[at..]);
                Ok(Line::Named(Some(n), text_of(name)))
            }
            _ => match keys_of(rest) {
                // "press delete" is the key, press "Delete" the button.
                Some(keys) if matches!(verb.to_lowercase().as_str(), "press" | "tap") && !rest.starts_with('"') => Ok(Line::Keys(keys)),
                _ if text_of(rest).trim().is_empty() => Err(bad()),
                _ => Ok(Line::Named(None, text_of(rest))),
            },
        },
        "point" | "hover" => number(rest.split_whitespace().next().unwrap_or_default()).map(Line::Point).ok_or_else(bad),
        "type" | "write" | "fill" => {
            let (first, more) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            match first.starts_with('#').then(|| number(first)).flatten() {
                Some(n) if !more.trim().is_empty() => Ok(Line::TypeIn(n, text_of(more))),
                None if !rest.is_empty() => Ok(Line::Type(text_of(rest))),
                _ => Err(bad()),
            }
        }
        "scroll" => {
            let mut words = rest.split_whitespace();
            let way = match words.next() {
                Some("up") => -1,
                Some("down") | None => 1,
                _ => return Err(bad()),
            };
            Ok(Line::Scroll(way * words.next().and_then(|n| n.parse::<i64>().ok()).unwrap_or(5).clamp(1, 30)))
        }
        "window" if ["maximize", "minimize", "restore", "close"].contains(&rest) => Ok(Line::Window(rest.to_string())),
        "wait" => Ok(Line::Wait(rest.trim_end_matches("ms").trim().parse::<u64>().map_err(|_| bad())?.min(10_000))),
        _ => Err(bad()),
    }
}

fn middle(bounds: &Value) -> Option<(i32, i32)> {
    let [x, y, width, height] = ["x", "y", "width", "height"].map(|k| bounds[k].as_f64());
    let (width, height) = (width?, height?);
    (width > 0.0 && height > 0.0).then_some(((x? + width / 2.0) as i32, (y? + height / 2.0) as i32))
}

/// The numbered controls and the readable text of a window.
fn read(node: &Value, depth: usize, find: &str, elements: &mut Vec<Element>, lines: &mut Vec<String>) {
    let text = |key: &str| node[key].as_str().unwrap_or_default().trim();
    let (role, name, value) = (text("role"), text("name"), text("value"));
    let states: Vec<&str> = node["states"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut inner = depth;
    let wanted = find.is_empty() || name.to_lowercase().contains(find) || value.to_lowercase().contains(find);
    let field = ["textfield", "textarea", "combobox", "searchfield", "edit", "document"].contains(&role);
    if wanted && (!(name.is_empty() && value.is_empty()) || field) {
        let secret = role.contains("secure") || states.iter().any(|s| s.contains("password") || s.contains("secure"));
        let mut line = "  ".repeat(depth.min(8));
        if let Some(handle) = node["ref_id"].as_str() {
            if elements.len() >= MAX_ELEMENTS {
                return;
            }
            elements.push(Element { handle: handle.into(), role: role.into(), name: name.into(), secret, middle: middle(&node["bounds"]), seen: None });
            line += &format!("#{} ", elements.len());
        }
        line += &format!("{role} \"{}\"", context::clip(name, 160));
        if !value.is_empty() && value != name && !secret {
            line += &format!(" = \"{}\"", context::clip(value, 1_500));
        }
        let shown: Vec<&str> = states.into_iter().filter(|s| !["haspopup", "collapsed"].contains(s)).collect();
        if !shown.is_empty() {
            line += &format!(" [{}]", shown.join(", "));
        }
        lines.push(line);
        inner += 1;
    }
    for child in node["children"].as_array().into_iter().flatten() {
        read(child, inner, find, elements, lines);
    }
}

/// Every named thing the app tells of, with its place and whether it is
/// something to press.
fn told(node: &Value, all: &mut Vec<(String, Option<Area>, bool)>) {
    let text = |key: &str| node[key].as_str().unwrap_or_default();
    let number = |key: &str| node["bounds"][key].as_f64().map(|n| n as i32);
    let area = (|| Some((number("x")?, number("y")?, number("width")?, number("height")?)))();
    let name = letters(&format!("{} {}", text("name"), text("value")));
    if !name.is_empty() {
        let press = ["button", "menuitem", "link", "tab", "checkbox", "radiobutton", "listitem", "treeitem", "combobox"].contains(&text("role"));
        all.push((name, area, press && node["ref_id"].is_string()));
    }
    for child in node["children"].as_array().into_iter().flatten() {
        told(child, all);
    }
}

/// Everything the app tells of that is in view, for finding one thing by name.
fn read_all(node: &Value, elements: &mut Vec<Element>) {
    let text = |key: &str| node[key].as_str().unwrap_or_default().trim();
    if let (false, Some(at)) = (text("name").is_empty(), middle(&node["bounds"])) {
        let role = if node["ref_id"].is_string() { text("role") } else { "text" };
        // The window itself has a name too, and its middle means nothing.
        if !["window", "document", "pane", "group", "menubar", "toolbar", "list", "tree", "table"].contains(&role) {
            elements.push(Element { handle: text("ref_id").into(), role: role.into(), name: text("name").into(), secret: false, middle: Some(at), seen: None });
        }
    }
    for child in node["children"].as_array().into_iter().flatten() {
        read_all(child, elements);
    }
}

/// The title given to the desktop itself, which Windows lists as no window.
const DESKTOP: &str = "Desktop icons";

/// The desktop as a window, to find the icons on it.
fn desktop_window() -> Option<Window> {
    let id = winctl::desktop()?;
    let (_, [left, top, right, bottom]) = winctl::state(&id)?;
    let bounds = [left, top, right - left, bottom - top].map(f64::from);
    Some(Window { id, app: "explorer.exe".into(), title: DESKTOP.into(), front: true, minimized: false, bounds })
}

/// Whether two names can be of the same thing: they share a word.
fn alike(a: &str, b: &str) -> bool {
    let words = |t: &str| t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
    let (a, b) = (words(a), words(b));
    a.iter().any(|w| b.contains(w))
}

#[derive(Debug, PartialEq)]
enum Meant {
    /// Which one, and whether its name is exactly what was said.
    One(usize, bool),
    Several(Vec<usize>),
}

static KIND_OF_THING: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)\s+(?:button|icon|link|tab|menu|option|box|checkbox|field|key|item|bar)$").unwrap()
});
static WHERE_AFTER: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)\s+(?:(?:at|on|in)\s+(?:the\s+)?)?(top|bottom|upper|lower)?[\s-]*(left|right)?(?:\s+(?:corner|side))?$").unwrap()
});
static WHICH: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)^(?:(first|1st|second|2nd|third|3rd|fourth|4th|fifth|5th|last)|(top|bottom|upper|lower)?[\s-]*(left|right)?)\s+(?:one\s+)?(.+)$").unwrap()
});

/// What the user means by a name said aloud. Exact names win; a longer or a
/// slightly misheard one counts only if there is just one like it.
fn meant(elements: &[Element], window: &Window, said: &str) -> Option<Meant> {
    let find = |name: &str| -> Option<(Vec<usize>, bool)> {
        let said = letters(name);
        if said.is_empty() && !SIGNS.iter().any(|(sign, _)| *sign == name.trim()) {
            return None;
        }
        let words = name.to_lowercase().split_whitespace().map(String::from).collect::<Vec<_>>();
        let all = |fits: &dyn Fn(&Element) -> bool| -> Vec<usize> {
            let mut found: Vec<usize> = (0..elements.len())
                .filter(|&at| elements[at].middle.is_some_and(|m| within(window, m) || elements[at].seen.is_some()) && fits(&elements[at]))
                .collect();
            let presses = |at: usize| elements[at].is_button() || !["text", "statictext"].contains(&elements[at].role.as_str());
            if found.iter().any(|&at| presses(at)) {
                found.retain(|&at| presses(at));
            }
            // A thing and the words on it are one.
            let mut apart: Vec<usize> = Vec::new();
            for at in found {
                let (x, y) = elements[at].middle.unwrap_or_default();
                if !apart.iter().any(|&o| elements[o].middle.is_some_and(|(a, b)| (a - x).abs() < 40 && (b - y).abs() < 22)) {
                    apart.push(at);
                }
            }
            apart
        };
        let exact = all(&|e| called(&e.name, name) || (!said.is_empty() && letters(&e.name) == said));
        if !exact.is_empty() {
            return Some((exact, true));
        }
        // "Delete" is not "Delete all".
        let whole = |e: &Element| {
            let extra: Vec<String> = e.name.to_lowercase().split_whitespace().map(String::from).collect();
            !extra.iter().any(|w| ["all", "every", "everything"].contains(&w.as_str()) && !words.contains(w))
        };
        let holds = |e: &Element| {
            let has: Vec<String> = e.name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
            has.len() <= words.len() + 5 && has.windows(words.len().max(1)).any(|part| part == words)
        };
        let longer = all(&|e| said.len() >= 3 && whole(e) && holds(e));
        if !longer.is_empty() {
            return Some((longer, false));
        }
        let close = all(&|e| said.chars().count() >= 5 && whole(e) && opener::distance(&letters(&e.name), &said) <= said.chars().count() / 5);
        if !close.is_empty() {
            return Some((close, false));
        }
        // Heard by its sound only: "sittings" for Settings.
        let key = opener::sound(name);
        let sounds = all(&|e| key.len() >= 3 && opener::sound(&e.name) == key && whole(e) && opener::distance(&letters(&e.name), &said) * 2 <= said.len().max(4));
        (!sounds.is_empty()).then_some((sounds, false))
    };
    let tries = |name: &str| -> Option<(Vec<usize>, bool)> {
        let bare = KIND_OF_THING.replace(name, "").to_string();
        match find(name) {
            Some(found) if found.1 || bare == name => Some(found),
            other => find(&bare).or(other),
        }
    };
    let one = |(found, exact): (Vec<usize>, bool)| match found.as_slice() {
        [at] => Some(Meant::One(*at, exact)),
        _ if exact => Some(Meant::Several(found)),
        // Several that only resemble it: not for sure.
        _ => None,
    };
    let whole = tries(said);
    if let Some((found, true)) = &whole
        && found.len() == 1
    {
        return Some(Meant::One(found[0], true));
    }
    // "the second Play", "the top right Close", "Close at the top right".
    let mut placed = None;
    if let Some(m) = WHICH.captures(said) {
        let word = |n: usize| m.get(n).map(|w| w.as_str().to_lowercase());
        if m.get(1).or(m.get(2)).or(m.get(3)).is_some() {
            placed = Some((word(1), word(2), word(3), m[4].to_string()));
        }
    }
    if placed.is_none()
        && let Some(m) = WHERE_AFTER.captures(said).filter(|m| m.get(1).or(m.get(2)).is_some())
    {
        let word = |n: usize| m.get(n).map(|w| w.as_str().to_lowercase());
        placed = Some((None, word(1), word(2), said[..m.get(0).map_or(0, |w| w.start())].to_string()));
    }
    let Some((which, down, across, name)) = placed else { return whole.and_then(one) };
    let Some((mut found, exact)) = tries(&name) else { return whole.and_then(one) };
    let at = |i: usize| elements[i].middle.unwrap_or_default();
    // As one reads: line by line, from the left.
    found.sort_by_key(|&i| (at(i).1 / 24, at(i).0));
    if let Some(which) = which {
        let n = match &which[..2] {
            "fi" if which == "fifth" => 4,
            "5t" => 4,
            "fi" | "1s" => 0,
            "se" | "2n" => 1,
            "th" | "3r" => 2,
            "fo" | "4t" => 3,
            _ => found.len() - 1,
        };
        return found.get(n).map(|&i| Meant::One(i, exact));
    }
    let down = down.map_or(0, |d| if ["top", "upper"].contains(&d.as_str()) { -1 } else { 1 });
    let across = across.map_or(0, |a| if a == "left" { -1 } else { 1 });
    found.into_iter().max_by_key(|&i| at(i).0 * across + at(i).1 * down).map(|i| Meant::One(i, exact))
}

fn letters(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whether the app already told of something that is seen in the picture.
fn is_told(thing: &Thing, all: &[(String, Option<Area>, bool)]) -> bool {
    let name = letters(&thing.name);
    let (_, _, w, h) = thing.area;
    all.iter().any(|(told, area, press)| match (thing.kind, area) {
        (Kind::Text, Some(area)) => told.contains(&name) && finder::inside(thing.area, *area) > 0.4,
        (Kind::Text, None) => *told == name,
        (Kind::Icon, Some(area)) => *press && finder::inside(thing.area, *area) > 0.7 && area.2 * area.3 <= (w * h * 14).max(60 * 60),
        (Kind::Icon, None) => false,
    })
}

/// Where in the window, in words.
fn part_of(window: &Window, (x, y): (i32, i32)) -> String {
    let [left, top, width, height] = window.bounds;
    let third = |at: f64, size: f64| ((at * 3.0 / size.max(1.0)) as usize).min(2);
    let across = ["left", "centre", "right"][third(f64::from(x) - left, width)];
    let down = ["top", "middle", "bottom"][third(f64::from(y) - top, height)];
    format!("{down} {across}")
}

/// The tip that came up by the mouse: text that was not there before.
fn tip(before: &[String], after: &[String]) -> Option<String> {
    let old: Vec<String> = before.iter().map(|l| letters(l)).collect();
    let new = after.iter().find(|line| {
        let now = letters(line);
        // A clock or a counter nearby changes a little; a tip is all new.
        let close = |o: &str| opener::distance(o, &now) * 3 <= now.len().max(o.len());
        now.len() > 1 && !old.iter().any(|o| o.contains(&now) || (o.len() > 3 && now.contains(o.as_str())) || close(o))
    })?;
    // Without its shortcut: "Settings (Ctrl+,)".
    let name = new.split(" (").next().unwrap_or(new).trim();
    (2..=60).contains(&name.chars().count()).then(|| name.to_string())
}

fn within(window: &Window, (x, y): (i32, i32)) -> bool {
    let [left, top, width, height] = window.bounds;
    let (x, y) = (f64::from(x), f64::from(y));
    x > left && x < left + width && y > top && y < top + height
}

/// The command lines of a call. Some models send the list as text.
fn lines_of(commands: &Value) -> Vec<String> {
    let parts: Vec<&str> = match commands {
        Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
        Value::String(text) => vec![text],
        _ => Vec::new(),
    };
    parts
        .into_iter()
        .flat_map(|part| match serde_json::from_str::<Vec<String>>(part.trim()) {
            Ok(list) => list,
            Err(_) => part.lines().map(String::from).collect(),
        })
        .filter(|line| !line.trim().is_empty())
        .collect()
}

const MOVED: &str = "the window has moved since you looked";
const GONE: &str = "is not at its place any more";
const LATE: &str = "the app is slow to answer";

/// Why there is no window to read or use, and what to do about it.
fn nothing_in_front(windows: &[Window]) -> String {
    let hidden: Vec<String> =
        windows.iter().filter(|w| !place(w).is_ultron()).map(|w| format!("\"{}\" ({})", context::clip(&w.title, 70), w.app)).collect();
    match hidden.is_empty() {
        true => "no app is open besides Ultron; start one with open".into(),
        false => format!(
            "every window is minimized, so nothing is in front to read or press. Looking again without app gives the same. Give app with a part \
             of the name of the one that is needed and it is brought up. Minimized: {}",
            hidden.join(", ")
        ),
    }
}

fn place(window: &Window) -> Place {
    Place { app: window.app.clone(), title: window.title.clone() }
}

impl Default for Pilot {
    fn default() -> Self {
        Self::new(PathBuf::new())
    }
}

impl Pilot {
    /// `names` is the file that keeps the icon names learned.
    pub fn new(names: PathBuf) -> Self {
        Self { opener: Opener::default(), names: finder::Names::new(names), screen: Mutex::default(), hands: tokio::sync::Mutex::new(()) }
    }

    /// The window to use when none is named: the one in front or, if that is
    /// Ultron itself, the one behind it.
    fn current(&self, windows: &[Window]) -> Option<Window> {
        let usable = |w: &&Window| !place(w).is_ultron() && !w.minimized;
        let last = self.screen.lock().unwrap().window.clone();
        windows
            .iter()
            .filter(usable)
            .find(|w| w.front)
            // They come from the top down. A small meeting window is always on
            // top, but the user looks at what is below it.
            .or_else(|| windows.iter().filter(usable).find(|w| !winctl::floats(&w.id)))
            .or_else(|| windows.iter().filter(usable).find(|w| last.as_ref().is_some_and(|l| l.id == w.id)))
            .or_else(|| windows.iter().find(usable))
            .cloned()
    }

    async fn named(&self, desktop: &Desktop, app: &str) -> Result<Window, String> {
        let windows = desktop.windows().await?;
        let others: Vec<Window> = windows.into_iter().filter(|w| !place(w).is_ultron()).collect();
        Window::pick(&others, app)
    }

    async fn look(&self, desktop: &Desktop, app: &str, find: &str) -> Result<String, String> {
        let target = match app.trim() {
            "" => {
                let windows = desktop.windows().await?;
                Some(self.current(&windows).ok_or_else(|| nothing_in_front(&windows))?)
            }
            app => Some(self.named(desktop, app).await?),
        };
        let seen = self.look_at(desktop, target.clone(), find).await?;
        if find.trim().is_empty() || !self.screen.lock().unwrap().elements.is_empty() {
            return Ok(seen);
        }
        // Better everything than a dead end: the name is often another one.
        let all = self.look_at(desktop, target, "").await?;
        Ok(format!("Nothing here contains \"{}\". This is everything:\n{all}", find.trim()))
    }

    async fn look_at(&self, desktop: &Desktop, target: Option<Window>, find: &str) -> Result<String, String> {
        self.see(desktop, target, find, None).await
    }

    /// `patience` is how long to wait for the app's own list of controls.
    async fn see(&self, desktop: &Desktop, mut target: Option<Window>, find: &str, patience: Option<Duration>) -> Result<String, String> {
        let windows = desktop.windows().await?;
        let mut out: Vec<String> = Vec::new();
        let list: Vec<String> = windows
            .iter()
            .filter(|w| !place(w).is_ultron())
            .map(|w| format!("{}{}", context::clip(&w.title, 80), if w.minimized { " (minimized)" } else { "" }))
            .collect();
        out.push(format!("Open windows: {}", if list.is_empty() { "none".into() } else { list.join(" | ") }));
        let Some(window) = target.as_mut() else { return Ok(out.remove(0)) };
        if window.minimized {
            // Windows hides the controls of a minimized window.
            winctl::raise(&window.id).await?;
            tokio::time::sleep(Duration::from_millis(500)).await;
            // It has a place on the screen again.
            if let Some(now) = desktop.windows().await?.into_iter().find(|w| w.id == window.id) {
                *window = now;
            }
        }
        let edges = winctl::state(&window.id).map(|(_, edges)| edges);
        // What the app tells and what its picture shows, at the same time.
        let tree = async {
            match patience {
                Some(time) => tokio::time::timeout(time, desktop.tree(&window.id)).await.unwrap_or_else(|_| Err(LATE.into())),
                None => desktop.tree(&window.id).await,
            }
        };
        let (tree, seen) = tokio::join!(tree, finder::see(&window.id));
        let late = tree.as_ref().is_err_and(|why| why == LATE);
        // Without a picture there is only the app's own list, so wait after all.
        let tree = if late && seen.is_err() { desktop.tree(&window.id).await } else { tree };
        let tree = match (tree, &seen) {
            (Ok(tree), _) => tree,
            (Err(why), Err(_)) => return Err(why),
            (Err(_), Ok(_)) => Value::Null,
        };
        let find = find.trim().to_lowercase();
        let (mut elements, mut lines) = (Vec::new(), Vec::new());
        read(&tree, 0, &find, &mut elements, &mut lines);
        let mut all = Vec::new();
        told(&tree, &mut all);
        let (mut things, shot) = seen.map_or_else(|_| Default::default(), |(things, shot)| (things, Some(shot)));
        self.names.fill(&window.app, &mut things);
        things.retain(|t| !is_told(t, &all) && (find.is_empty() || t.name.to_lowercase().contains(&find)));
        let left_out = things.len().saturating_sub(MAX_SEEN);
        things.truncate(MAX_SEEN);
        let mut pictured = Vec::new();
        for thing in things {
            let (at, kind) = (thing.middle(), if thing.kind == Kind::Text { "text" } else { "icon" });
            let name = if thing.name.is_empty() { "(no name)".into() } else { format!("\"{}\"", context::clip(&thing.name, 100)) };
            elements.push(Element { handle: String::new(), role: kind.into(), name: thing.name.clone(), secret: false, middle: Some(at), seen: Some(thing) });
            pictured.push(format!("#{} {kind} {name} {} at {},{}", elements.len(), part_of(window, at), at.0, at.1));
        }
        let mut lines: Vec<String> = lines.into_iter().map(|l| number_only_where_needed(l, &elements)).collect();
        let pictured: Vec<String> = pictured.into_iter().map(|l| number_only_where_needed(l, &elements)).collect();
        lines.retain(|l| !l.trim().is_empty());
        out.push(format!("Looking at: {} ({})", window.title, window.app));
        if BROWSERS.contains(&window.app.to_lowercase().as_str()) {
            out.push("This is the user's own browser. To work on a website (search, click, fill in, read) use the browser tool instead: it is faster and reads the whole page.".into());
        }
        let mut size = 0;
        for line in lines {
            size += line.len() + 1;
            if size > MAX_LOOK {
                out.push("... more; use look with find to see the rest".into());
                break;
            }
            out.push(line);
        }
        if !pictured.is_empty() {
            out.push("Also seen in its picture. press and type work on these too. Text is read from the picture, so a letter can be wrong (\"Hiah Scores\" is High Scores): take the one that is meant. Point at an icon without a name to learn what it is.".into());
            out.extend(pictured);
            if late {
                out.push("(A quick look, from the picture alone. If you need the fields or a value that is not here, use look.)".into());
            }
            if left_out > 0 {
                out.push(format!("... {left_out} more; use look with find to see the rest"));
            }
        }
        if !elements.is_empty() {
            out.push("(Next: one act with every step that is left, by name, such as [\"press \\\"A\\\"\", \"press \\\"B\\\"\", \"type \\\"text\\\"\"], also for what only comes up on the way.)".into());
        }
        if elements.is_empty() {
            out.push("No controls can be read here. Keys and scrolling still work.".into());
        }
        *self.screen.lock().unwrap() = Screen { window: Some(window.clone()), elements, field: String::new(), shot, edges };
        Ok(out.join("\n"))
    }

    /// Open `target` and wait until its window is there. The title of the
    /// window that came up, or None if none did.
    async fn open(&self, desktop: &Desktop, target: &Target) -> Result<Option<Window>, String> {
        let before = desktop.windows().await.unwrap_or_default();
        let front = before.iter().find(|w| w.front).map(|w| w.id.clone());
        let words: Vec<String> = target.name().to_lowercase().split_whitespace().filter(|w| w.len() > 2).map(String::from).collect();
        // Open already: only to the front, which takes no time.
        // Its title ends with its name; a web page about it has the browser's.
        let name = target.name().to_lowercase();
        if let (Target::App { .. }, false) = (target, words.is_empty())
            && let Some(there) = before.iter().find(|w| !place(w).is_ultron() && w.title.to_lowercase().ends_with(&name))
            && winctl::raise(&there.id).await.is_ok()
        {
            let there = Window { front: true, minimized: false, ..there.clone() };
            self.screen.lock().unwrap().window = Some(there.clone());
            return Ok(Some(there));
        }
        self.opener.start(target)?;
        for turn in 0..40 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let Ok(windows) = desktop.windows().await else { continue };
            let found = windows.iter().filter(|w| !place(w).is_ultron() && !w.minimized).find(|w| {
                let new = !before.iter().any(|b| b.id == w.id);
                let title = w.title.to_lowercase();
                let app = w.app.to_lowercase();
                let named = words.iter().any(|word| title.contains(word.as_str()) || app.contains(word.as_str()));
                let changed = before.iter().find(|b| b.id == w.id).is_some_and(|b| b.title != w.title);
                match target {
                    // A page opens in the browser that is there already.
                    Target::Link { .. } => w.front && (new || changed || (turn > 8 && Some(&w.id) != front.as_ref())),
                    _ => (new && (w.front || named)) || (w.front && named),
                }
            });
            if let Some(window) = found {
                let window = window.clone();
                self.screen.lock().unwrap().window = Some(window.clone());
                return Ok(Some(window));
            }
            if turn == 12 && let Target::App { .. } = target {
                // Running already, perhaps minimized or in the tray.
                if let Some(w) = windows.iter().find(|w| !place(w).is_ultron() && words.iter().all(|word| w.title.to_lowercase().contains(word.as_str()))) {
                    let _ = winctl::raise(&w.id).await;
                }
            }
        }
        Ok(None)
    }

    /// What to look at after acting: the same window, or one of its own that
    /// came up over it. Never a window the user has turned to.
    fn after(&self, acted: &Window, before: &[Window], now: &[Window]) -> Option<Window> {
        let own = |w: &&Window| !place(w).is_ultron() && !w.minimized;
        now.iter()
            .filter(own)
            .find(|w| w.front && w.id != acted.id && w.app == acted.app && !before.iter().any(|b| b.id == w.id))
            .or_else(|| now.iter().find(|w| w.id == acted.id))
            .or_else(|| now.iter().filter(own).find(|w| w.app == acted.app))
            .cloned()
    }

    /// Keys go to the window in front, so it must be ours to use. Someone who
    /// turned to another window is working there.
    async fn may_type(&self, desktop: &Desktop, window: &Window) -> Result<(), String> {
        if winctl::state(&window.id).is_some_and(|(front, _)| front) {
            return Ok(());
        }
        let windows = desktop.windows().await?;
        match windows.iter().find(|w| w.front) {
            Some(front) if front.id != window.id && !place(front).is_ultron() => Err(format!(
                "the user is now using another window (\"{}\"), so nothing was typed. Stop here and tell them what is left; go on when they ask",
                context::clip(&front.title, 60)
            )),
            _ => Ok(()),
        }
    }

    /// Shows with the pointer what is about to be used, if it is in view.
    async fn point(&self, window: &Window, element: &Element) {
        let Some((x, y)) = element.middle else { return };
        if within(window, (x, y)) && winctl::state(&window.id).is_some_and(|(front, _)| front) {
            winctl::glide(x, y).await;
        }
    }

    /// Clicks a control with the real mouse, moved there smoothly. The window
    /// is brought to the front first: while the user talks to Ultron, Ultron's
    /// own window is there. A control out of view is left to Windows.
    /// A bump of the mouse only delays the click until the mouse rests.
    async fn press(&self, desktop: &Desktop, window: &Window, element: &Element, how: Click) -> Result<(), String> {
        for _ in 0..2 {
            match self.press_once(desktop, window, element, how).await {
                Err(why) if why == winctl::HAND_ON_MOUSE && !crate::takeover::stopped() => {}
                done => return done,
            }
            winctl::mouse_rests().await;
            // Someone who went to another window is working there.
            self.may_type(desktop, window).await?;
        }
        self.press_once(desktop, window, element, how).await.map_err(|why| match why == winctl::HAND_ON_MOUSE {
            true => "the user is using the mouse. Do not try again now; tell them what is left and go on when they ask".into(),
            false => why,
        })
    }

    async fn press_once(&self, desktop: &Desktop, window: &Window, element: &Element, how: Click) -> Result<(), String> {
        const CLOSED: &str = "that window is closed now";
        if window.title == DESKTOP {
            let (x, y) = element.middle.ok_or(CLOSED)?;
            if !winctl::is_desktop(x, y) {
                return Err(format!("{} is covered by a window; say \"show the desktop\" first", element.label()));
            }
            return winctl::click(x, y, how).await;
        }
        if !winctl::state(&window.id).ok_or(CLOSED)?.0 {
            winctl::raise(&window.id).await?;
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
        let edges = winctl::state(&window.id).ok_or(CLOSED)?.1;
        let known = {
            let screen = self.screen.lock().unwrap();
            screen.edges.filter(|_| screen.window.as_ref().is_some_and(|w| w.id == window.id))
        };
        // Moved or restored since the look: the point is on something else now.
        if known.is_none_or(|known| known.iter().zip(edges).any(|(a, b)| (a - b).abs() >= 3)) {
            return Err(format!("{MOVED}; use what is below now"));
        }
        // What is seen can be in a menu that reaches past the window.
        let Some((x, y)) = element.middle.filter(|at| element.seen.is_some() || within(window, *at)) else {
            if how != Click::Left || element.handle.is_empty() {
                return Err(format!("{} is out of view; scroll to it first", element.label()));
            }
            return desktop.press(&element.handle).await.map_err(|why| {
                format!("{} is out of view or cannot be clicked now ({why}); scroll to it or look again", element.label())
            });
        };
        // The app does not tell when something seen has moved or gone.
        if let Some(seen) = &element.seen
            && !finder::still_there(&window.id, seen).await
        {
            return Err(format!("{} {GONE}", element.label()));
        }
        winctl::click(x, y, how).await
    }

    /// Rests the mouse on an icon and reads the tip that comes up. Its name is
    /// kept, so the icon is known from then on.
    async fn learn(&self, vision: &crate::vision::Vision, window: &Window, n: usize) -> Option<String> {
        let element = self.element(n).ok()?;
        let seen = element.seen.as_ref().filter(|s| s.kind == Kind::Icon)?;
        let (x, y) = element.middle.filter(|at| within(window, *at))?;
        winctl::raise(&window.id).await.ok()?;
        let around = |frame: &crate::vision::Frame| {
            let (w, h) = (440.min(frame.width), 170.min(frame.height));
            let left = (x - w as i32 / 2).clamp(0, (frame.width - w) as i32) as u32;
            let top = (y - h as i32 / 2).clamp(0, (frame.height - h) as i32) as u32;
            (x < frame.width as i32 && y < frame.height as i32 && x >= 0 && y >= 0).then_some((left, top, w, h))
        };
        let read = async || {
            let frame = vision.latest().await?;
            let area = around(&frame)?;
            tokio::task::spawn_blocking(move || crate::screencheck::read(&frame, Some(area)).ok()).await.ok()?
        };
        let before = read().await?;
        if !winctl::glide(x, y).await {
            return None;
        }
        // Tips take between half a second and a second and a half to show.
        let mut last = None;
        for _ in 0..8 {
            tokio::time::sleep(Duration::from_millis(300)).await;
            // The same twice, as it may still be fading in.
            let now = tip(&before, &read().await?);
            if let Some(name) = now.clone().filter(|_| now == last) {
                self.names.learn(&window.app, &name, &seen.look);
                if let Some(element) = self.screen.lock().unwrap().elements.get_mut(n - 1) {
                    element.name = name.clone();
                }
                return Some(name);
            }
            last = now;
        }
        None
    }

    fn element(&self, n: usize) -> Result<Element, String> {
        let screen = self.screen.lock().unwrap();
        screen.elements.get(n - 1).cloned().ok_or_else(|| format!("there is no #{n}; look again for the current numbers"))
    }

    /// Finds the control a line names. Done before the line is judged, so a
    /// button is judged by what it really says.
    fn resolve(&self, line: Line) -> Result<Line, String> {
        let Line::Named(number, name) = line else { return Ok(line) };
        let screen = self.screen.lock().unwrap();
        match find_named(&screen.elements, number, &name) {
            Ok(n) => {
                Ok(Line::Press(n))
            }
            // An icon nobody has named, and what it is taken for.
            Err(_) if number.and_then(|n| screen.elements.get(n - 1)).is_some_and(Element::is_unknown) => Ok(Line::Press(number.unwrap_or(1))),
            // press "ctrl+s": quoted, but keys after all.
            Err(why) => keys_of(&name).filter(|_| number.is_none()).map(Line::Keys).ok_or(why),
        }
    }

    fn verdict(&self, line: &Line, here: &Place) -> Result<(Verdict, String), String> {
        let field = self.screen.lock().unwrap().field.clone();
        Ok(match line {
            Line::Named(_, name) => return Err(format!("\"{name}\" has not been looked up")),
            Line::Press(n) => {
                let element = self.element(*n)?;
                (Verdict::Allow, format!("press {}", element.label()))
            }
            Line::TypeIn(n, text) => {
                let element = self.element(*n)?;
                if element.is_button() {
                    return Ok((Verdict::Allow, format!("press {}", element.label())));
                }
                let verdict = if element.secret { gate::write(here, "password") } else { gate::write(here, &element.name) };
                (verdict, format!("type into {}: {text}", element.label()))
            }
            Line::Type(text) => (gate::write(here, &field), format!("type: {text}")),
            Line::Keys(keys) => (gate::keys(here, keys), format!("press {keys}")),
            Line::Point(_) | Line::Scroll(_) | Line::Window(_) | Line::Wait(_) => (Verdict::Allow, String::new()),
        })
    }

    async fn run_line(&self, desktop: &Desktop, line: &Line, window: &Window) -> Result<(), String> {
        match line {
            Line::Named(_, name) => Err(format!("\"{name}\" has not been looked up")),
            Line::Press(n) => {
                let element = self.element(*n)?;
                self.press(desktop, window, &element, Click::Left).await
            }
            Line::Point(n) => {
                let element = self.element(*n)?;
                self.point(window, &element).await;
                Ok(())
            }
            Line::TypeIn(n, text) => {
                let element = self.element(*n)?;
                if element.is_button() {
                    element.takes(text)?;
                    return self.press(desktop, window, &element, Click::Left).await;
                }
                self.point(window, &element).await;
                self.screen.lock().unwrap().field = element.name.clone();
                let Err(why) = desktop.fill(&element.handle, text).await else { return Ok(()) };
                // Not a field Windows can fill, such as a display or a canvas:
                // click it and use the keyboard.
                self.may_type(desktop, window).await?;
                self.press(desktop, window, &element, Click::Left).await.map_err(|_| why)?;
                winctl::run(&json!({"action": "type_text", "text": text})).await.map(|_| ())
            }
            Line::Type(text) => {
                winctl::raise(&window.id).await?;
                winctl::run(&json!({"action": "type_text", "text": text})).await.map(|_| ())
            }
            Line::Keys(keys) => {
                if !is_global_key(keys) && !window.id.is_empty() {
                    winctl::raise(&window.id).await?;
                }
                winctl::run(&json!({"action": "press_keys", "keys": keys})).await.map(|_| ())
            }
            Line::Scroll(amount) => {
                winctl::raise(&window.id).await?;
                let (x, y) = window.middle();
                winctl::run(&json!({"action": "scroll", "amount": amount, "x": x, "y": y})).await.map(|_| ())
            }
            Line::Window(what) => winctl::window(&window.id, what).await,
            Line::Wait(ms) => {
                tokio::time::sleep(Duration::from_millis(*ms)).await;
                Ok(())
            }
        }
    }

    /// Whether little can be read here, so a picture of it would help a model.
    pub fn is_sparse(&self) -> bool {
        self.screen.lock().unwrap().elements.iter().filter(|e| !e.name.is_empty()).count() < 6
    }

    /// Makes sure that a line after the first means what it meant when it was
    /// written: earlier lines have changed the screen. True once there is a new
    /// list, from which on the old numbers mean nothing.
    async fn keep_up(&self, desktop: &Desktop, line: &Line, window: &mut Window, before: &[Window], renewed: &mut bool) -> Result<(), String> {
        const OLD: &str = "the screen has changed, so that number means something else now; use the name, or the new numbers below";
        let wanted = match line {
            Line::Named(_, name) => Some(name.clone()),
            Line::Press(_) | Line::Point(_) | Line::TypeIn(..) => None,
            Line::Type(_) | Line::Keys(_) => {
                // They go to a window of the app that the last line opened.
                finder::settle(&window.id, Duration::from_millis(700)).await;
                let now = desktop.windows().await?;
                if let Some(new) = self.after(window, before, &now).filter(|w| w.id != window.id) {
                    *window = new;
                    self.see(desktop, Some(window.clone()), "", Some(PATIENCE)).await?;
                    *renewed = true;
                }
                return Ok(());
            }
            _ => return Ok(()),
        };
        if wanted.is_none() && *renewed {
            return Err(OLD.into());
        }
        let started = tokio::time::Instant::now();
        loop {
            let (at, shot) = {
                let screen = self.screen.lock().unwrap();
                let n = match line {
                    Line::Named(number, name) => find_named(&screen.elements, number.filter(|_| !*renewed), name).ok(),
                    Line::Press(n) | Line::Point(n) | Line::TypeIn(n, _) => Some(*n),
                    _ => None,
                };
                let element = n.and_then(|n| screen.elements.get(n - 1));
                if element.is_some_and(|e| e.middle.is_none()) {
                    return Ok(()); // Out of view: Windows presses it itself.
                }
                (element.and_then(|e| e.middle), screen.shot.clone())
            };
            if let (Some(at), Some(shot)) = (at, shot)
                && finder::unchanged(&window.id, &shot, at).await
            {
                return Ok(());
            }
            let Some(name) = &wanted else { return Err(OLD.into()) };
            if started.elapsed() >= COMES_UP {
                // Says what is there instead.
                return find_named(&self.screen.lock().unwrap().elements, None, name).map(|_| ());
            }
            finder::settle(&window.id, Duration::from_millis(700)).await;
            let now = desktop.windows().await?;
            // A menu or dialog of the app is a window of its own.
            *window = self.after(window, before, &now).ok_or("that window is closed now")?;
            self.see(desktop, Some(window.clone()), "", Some(PATIENCE)).await?;
            *renewed = true;
            if find_named(&self.screen.lock().unwrap().elements, None, name).is_ok() {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }

    async fn act(&self, app: &App, session: &str, named: &str, commands: &[String]) -> Result<String, String> {
        if commands.is_empty() {
            return Err("give at least one command line".into());
        }
        if !named.trim().is_empty() {
            let window = self.named(&app.desktop, named).await?;
            let last = self.screen.lock().unwrap().window.as_ref().map(|w| w.id.clone());
            if window.minimized || last.as_ref() != Some(&window.id) {
                // Names and numbers must come from this window, not the last one.
                self.look_at(&app.desktop, Some(window), "").await?;
            }
        }
        let windows = app.desktop.windows().await?;
        let window = {
            let last = self.screen.lock().unwrap().window.clone();
            last.and_then(|l| windows.iter().find(|w| w.id == l.id).cloned()).or_else(|| self.current(&windows))
        };
        let mut window = window.ok_or_else(|| nothing_in_front(&windows))?;
        let mut here = place(&window);
        if here.is_ultron() {
            return Err("Ultron does not operate its own window".into());
        }
        // A browser that shows another tab now is not what was looked at.
        let seen = self.screen.lock().unwrap().window.as_ref().map(|w| w.title.clone()).unwrap_or_default();
        if BROWSERS.contains(&window.app.to_lowercase().as_str()) && seen != window.title {
            return Err(format!("the window shows something else now (\"{}\"); look again before acting", window.title));
        }
        let mut done: Vec<String> = Vec::new();
        let mut renewed = false;
        for (at, text) in commands.iter().take(MAX_LINES).enumerate() {
            let result = async {
                if crate::takeover::stopped() {
                    return Err(crate::takeover::STOPPED.to_string());
                }
                let mut line = parse(text)?;
                if at > 0 {
                    self.keep_up(&app.desktop, &line, &mut window, &windows, &mut renewed).await?;
                    here = place(&window);
                    if let (Line::Named(number, _), true) = (&mut line, renewed) {
                        *number = None;
                    }
                }
                let name = if let Line::Named(_, name) = &line { Some(name.clone()) } else { None };
                let line = self.resolve(line)?;
                let mut said = String::new();
                if let Line::Press(n) | Line::Point(n) = line
                    && self.element(n)?.is_unknown()
                {
                    self.may_type(&app.desktop, &window).await?;
                    let pressed = matches!(line, Line::Press(_));
                    said = match (self.learn(&app.vision, &window, n).await, &name) {
                        (Some(is), Some(meant)) if pressed && !alike(&is, meant) => {
                            return Err(format!("this icon is \"{is}\", not \"{meant}\", so it was not pressed"));
                        }
                        (Some(is), _) => format!(" (this icon is \"{is}\")"),
                        // A guess would press anything.
                        (None, None) if pressed => {
                            return Err(format!("no tip came up, so nobody knows what this icon does and it was not pressed. Use something with a \
                                name, or keys such as ctrl+w. If its picture leaves no doubt, say what it is: press #{n} \"Name\""));
                        }
                        (None, _) => " (no tip came up, so its name is still not known)".into(),
                    };
                }
                let (verdict, shown) = self.verdict(&line, &here)?;
                if app.approvals.refused(session) && matches!(&line, Line::Keys(keys) if gate::presses_focus(keys)) {
                    return Err("the user said no; stop and tell them what was left undone".into());
                }
                match verdict {
                    Verdict::Refuse(why) => return Err(format!("refused: {why}")),
                    Verdict::IfTold(what) if !app.approvals.told(session, what) => return Err(what.untold()),
                    Verdict::IfTold(_) => {}
                    Verdict::Ask(why) => {
                        let card = json!({"command": format!("{shown}\nin {}", window.title)});
                        if !app.approvals.ask_to_act(session, ACT, &card, why).await {
                            return Err("the user said no to this; do not try another way around it".into());
                        }
                    }
                    Verdict::Allow => {}
                }
                let media = matches!(&line, Line::Keys(keys) if is_global_key(keys));
                if matches!(line, Line::Type(_) | Line::Keys(_) | Line::Scroll(_)) && !media {
                    self.may_type(&app.desktop, &window).await?;
                }
                let done = self.run_line(&app.desktop, &line, &window).await;
                // The window or the thing in it has moved: look, and once more.
                if let (Err(why), Some(name)) = (&done, &name)
                    && (why.starts_with(MOVED) || why.ends_with(GONE))
                {
                    let now = app.desktop.windows().await?;
                    window = self.after(&window, &windows, &now).ok_or("that window is closed now")?;
                    self.see(&app.desktop, Some(window.clone()), "", Some(PATIENCE)).await?;
                    renewed = true;
                    let line = self.resolve(Line::Named(None, name.clone()))?;
                    // Judged above by this very name; what it is now must be no riskier.
                    if !matches!(self.verdict(&line, &place(&window))?.0, Verdict::Allow) {
                        return Err(why.clone());
                    }
                    return self.run_line(&app.desktop, &line, &window).await.map(|()| said);
                }
                done.map(|()| said)
            }
            .await;
            match result {
                Ok(said) => done.push(format!("done: {text}{said}")),
                Err(why) => {
                    done.push(format!("FAILED: {text}: {why}"));
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
        if commands.len() > MAX_LINES {
            done.push(format!("Only the first {MAX_LINES} lines were run."));
        }
        finder::settle(&window.id, Duration::from_millis(900)).await;
        let after = app.desktop.windows().await.ok().and_then(|now| self.after(&window, &windows, &now));
        let Some(after) = after else { return Ok(format!("{}\n\nThat window is closed now.", done.join("\n"))) };
        let now = self.see(&app.desktop, Some(after), "", Some(PATIENCE)).await.unwrap_or_else(|e| format!("The screen could not be read: {e}"));
        Ok(format!("{}\n\n{now}", done.join("\n")))
    }

    pub async fn run(&self, app: &App, session: &str, tool: &str, args: &Value) -> Result<String, String> {
        if !app.desktop.available() {
            return Err("the desktop program is missing from the tools folder".into());
        }
        let _hands = self.hands.lock().await;
        let text = |key: &str| args[key].as_str().unwrap_or_default().to_string();
        match tool {
            LOOK => self.look(&app.desktop, &text("app"), &text("find")).await,
            ACT => {
                self.act(app, session, &text("app"), &lines_of(&args["commands"])).await
            }
            _ => {
                let what = text("what");
                if what.trim().is_empty() {
                    return Err("missing argument 'what'".into());
                }
                let target = self.opener.find(&what).await?;
                if let Some(said) = self.opener.server(&target).await {
                    return said;
                }
                let Some(window) = self.open(&app.desktop, &target).await? else {
                    return Err(format!("Windows was asked to open {}, but no window came up within 10 seconds. Tell the user that; do not look for it with commands.", target.name()));
                };
                finder::settle(&window.id, Duration::from_millis(2_500)).await;
                // The title settles while the app loads.
                let now = app.desktop.windows().await.unwrap_or_default().into_iter().find(|w| w.id == window.id);
                let seen = self.look_at(&app.desktop, now.or(Some(window.clone())), "").await.unwrap_or_default();
                Ok(format!("Opened {}. In front: {}\n\n{seen}", target.name(), window.title))
            }
        }
    }

    /// Lets what the last step opened get ready for the next one.
    pub async fn ready(&self) {
        let window = self.screen.lock().unwrap().window.clone();
        if let Some(window) = window {
            finder::settle(&window.id, Duration::from_millis(1_500)).await;
        }
    }

    async fn mouse_to(&self, (x, y): (i32, i32)) -> Result<String, String> {
        let _hands = self.hands.lock().await;
        winctl::glide(x, y).await.then(|| "Moved the mouse.".to_string()).ok_or_else(|| winctl::HAND_ON_MOUSE.into())
    }

    /// Finds what the user named aloud. None if nothing fits for sure, then a
    /// model may work out what is meant; an error asks which one of several.
    async fn spoken(&self, desktop: &Desktop, window: &Window, what: &str) -> Option<Result<Element, String>> {
        // Ultron's own window may lie over it; it can be read all the same.
        let edges = winctl::state(&window.id).map(|(_, edges)| edges);
        let picture = finder::see(&window.id);
        let tree = desktop.tree(&window.id);
        tokio::pin!(picture, tree);
        let (mut told_by_app, mut seen) = (None, None);
        // The app's own list is exact and often there first. A big app takes
        // seconds for it; then what the picture shows must do.
        let late = tokio::time::sleep(PATIENCE * 2);
        tokio::pin!(late);
        let (mut elements, mut shot);
        loop {
            tokio::select! {
                list = &mut tree, if told_by_app.is_none() => told_by_app = Some(list.unwrap_or(Value::Null)),
                things = &mut picture, if seen.is_none() => seen = Some(things),
                () = &mut late, if seen.is_some() => told_by_app = Some(Value::Null),
            }
            let Some(list) = &told_by_app else { continue };
            (elements, shot) = (Vec::new(), None);
            read_all(list, &mut elements);
            if let Some(Ok((things, now))) = &seen {
                let mut all = Vec::new();
                told(list, &mut all);
                let mut things = things.clone();
                self.names.fill(&window.app, &mut things);
                shot = Some(now.clone());
                elements.extend(things.into_iter().filter(|t| !t.name.is_empty() && !is_told(t, &all)).map(|t| Element {
                    handle: String::new(),
                    role: if t.kind == Kind::Text { "text" } else { "icon" }.into(),
                    name: t.name.clone(),
                    secret: false,
                    middle: Some(t.middle()),
                    seen: Some(t),
                }));
            }
            let sure = matches!(meant(&elements, window, what), Some(Meant::One(_, true)));
            if sure || seen.is_some() {
                break;
            }
        }
        let mut found = meant(&elements, window, what);
        // Perhaps it is in small print.
        if found.is_none() && let Some(shot) = &shot {
            elements.extend(finder::see_closely(shot).await.into_iter().map(|t| Element {
                handle: String::new(),
                role: "text".into(),
                name: t.name.clone(),
                secret: false,
                middle: Some(t.middle()),
                seen: Some(t),
            }));
            found = meant(&elements, window, what);
        }
        let found = found?;
        *self.screen.lock().unwrap() = Screen { window: Some(window.clone()), elements: elements.clone(), field: String::new(), shot, edges };
        Some(match found {
            Meant::One(at, _) => Ok(elements.swap_remove(at)),
            Meant::Several(all) => {
                let places: Vec<String> = all.iter().take(5).filter_map(|&at| Some(part_of(window, elements[at].middle?))).collect();
                Err(format!("There are {} called \"{}\" here: {}. Say which one, such as \"click the first {}\".",
                    all.len(), elements[all[0]].name, places.join(", "), elements[all[0]].name))
            }
        })
    }

    /// Clicks what was found. If it moved meanwhile, it is looked for once more
    /// and clicked only if it is the same thing.
    async fn press_spoken(&self, desktop: &Desktop, window: &Window, element: Element, what: &str, how: Click) -> Result<(), String> {
        let first = self.press(desktop, window, &element, how).await;
        let Err(why) = &first else { return first };
        if !(why.starts_with(MOVED) || why.ends_with(GONE)) {
            return first;
        }
        finder::settle(&window.id, Duration::from_millis(700)).await;
        let windows = desktop.windows().await?;
        let now = windows.iter().find(|w| w.id == window.id).ok_or("that window is closed now")?;
        match self.spoken(desktop, now, what).await {
            Some(Ok(again)) if letters(&again.name) == letters(&element.name) => self.press(desktop, now, &again, how).await,
            _ => first,
        }
    }

    /// Do a plain request without a model. None means the model should have
    /// it after all; otherwise the tool call to show, and what to say.
    pub async fn instant(&self, app: &App, intent: Intent) -> Option<(&'static str, Value, Result<String, String>)> {
        if !app.desktop.available() {
            return None;
        }
        let desktop = &app.desktop;
        let opened = |target: &Target, window: Option<Window>| match window {
            Some(_) => Ok(format!("Opened {}.", target.name())),
            None => Err(format!("I asked Windows to open {}, but its window has not come up.", target.name())),
        };
        match intent {
            Intent::Open(what) => {
                let what = match self.opener.knows(&what) {
                    true => what,
                    false => self.opener.sounds_like(&what).unwrap_or(what),
                };
                let (target, other) = match self.opener.find(&what).await {
                    Ok(target) => (target, false),
                    // A browser that is not there: the user's own will do.
                    Err(_) if BROWSER_NAMES.contains(&what.to_lowercase().as_str()) => (self.opener.find("browser").await.ok()?, true),
                    Err(_) => return None,
                };
                if let Some(said) = self.opener.server(&target).await {
                    return Some((OPEN, json!({"what": target.name()}), said));
                }
                let _hands = self.hands.lock().await;
                let mut result = self.open(desktop, &target).await.and_then(|w| opened(&target, w));
                if other && result.is_ok() {
                    result = Ok(format!("{what} is not installed, so I opened your browser."));
                }
                Some((OPEN, json!({"what": target.name()}), result))
            }
            Intent::Search { youtube, query } => {
                let target = opener::search_page(youtube, &query);
                let _hands = self.hands.lock().await;
                let result = self.open(desktop, &target).await.and_then(|w| opened(&target, w));
                Some((OPEN, json!({"what": target.name()}), result))
            }
            Intent::Window { what, app: name } => {
                let _hands = self.hands.lock().await;
                let window = match name.as_str() {
                    "" => self.current(&desktop.windows().await.ok()?)?,
                    name => match self.named(desktop, name).await {
                        Ok(window) => window,
                        Err(_) => {
                            // Misheard, perhaps: what is open that sounds like it?
                            let meant = self.opener.sounds_like(name)?;
                            self.named(desktop, &meant).await.ok()?
                        }
                    },
                };
                if what == "close all" {
                    let args = json!({"commands": ["window close"], "window": window.app});
                    let mut result = Ok(());
                    // UWP apps share one program, so there the title counts.
                    let same = |w: &Window| w.app == window.app && (w.app != "ApplicationFrameHost.exe" || w.title == window.title);
                    for w in desktop.windows().await.ok()?.iter().filter(|w| same(w) && !place(w).is_ultron()) {
                        if let Err(why) = winctl::window(&w.id, "close").await {
                            result = Err(format!("{}: {why}", w.title));
                        }
                    }
                    return Some((ACT, args, result.map(|()| format!("Closed all of {}.", name))));
                }
                let result = winctl::window(&window.id, what).await.map(|()| match what {
                    "close" => format!("Closed {}.", window.title),
                    _ => format!("{} {}.", if what == "restore" { "Restored" } else if what == "minimize" { "Minimized" } else { "Maximized" }, window.title),
                });
                Some((ACT, json!({"commands": [format!("window {what}")], "window": window.title}), result))
            }
            Intent::Nudge(x, y) => {
                let ((left, top), (width, height)) = winctl::mouse()?;
                let to = ((left + x).clamp(0, width - 1), (top + y).clamp(0, height - 1));
                Some((ACT, json!({"commands": [format!("mouse to {},{}", to.0, to.1)]}), self.mouse_to(to).await))
            }
            Intent::Spot(across, down) => {
                let (_, (width, height)) = winctl::mouse()?;
                // Not into the very corner: Windows may do something there.
                let part = |third: i32, size: i32| [size / 40, size / 2, size - size / 40][third.clamp(0, 2) as usize];
                let to = (part(across, width), part(down, height));
                Some((ACT, json!({"commands": [format!("mouse to {},{}", to.0, to.1)]}), self.mouse_to(to).await))
            }
            Intent::Click { how, what } if what.is_empty() => {
                let _hands = self.hands.lock().await;
                let ((x, y), _) = winctl::mouse()?;
                Some((ACT, json!({"commands": [format!("click at {x},{y}")]}), winctl::click(x, y, how).await.map(|()| "Clicked.".into())))
            }
            Intent::Hover(what) => {
                let _hands = self.hands.lock().await;
                let window = self.current(&desktop.windows().await.ok()?)?;
                let element = match self.spoken(desktop, &window, &what).await? {
                    Ok(element) => element,
                    Err(which) => return Some((ACT, json!({"commands": [format!("point \"{what}\"")]}), Err(which))),
                };
                winctl::raise(&window.id).await.ok()?;
                let (x, y) = element.middle?;
                let result = match winctl::glide(x, y).await {
                    true => Ok(format!("The mouse is on \"{}\".", element.name)),
                    false => Err(winctl::HAND_ON_MOUSE.into()),
                };
                Some((ACT, json!({"commands": [format!("point \"{}\"", element.name)]}), result))
            }
            Intent::Clock { date } => {
                let now = chrono::Local::now();
                let said = if date { now.format("It's %A, %-d %B %Y.") } else { now.format("It's %-I:%M %p.") };
                Some(("get_current_time", json!({}), Ok(said.to_string())))
            }
            Intent::Sum(keys) => {
                let _hands = self.hands.lock().await;
                let window = self.current(&desktop.windows().await.ok()?).filter(|w| w.title.to_lowercase().contains("calculator"))?;
                winctl::raise(&window.id).await.ok()?;
                let args = json!({"commands": [format!("type \"{keys}\"")], "app": window.title});
                let result = match winctl::run(&json!({"action": "type_text", "text": keys})).await {
                    Ok(_) => {
                        tokio::time::sleep(Duration::from_millis(150)).await;
                        // What it really shows, not what it should.
                        let shown = desktop.tree(&window.id).await.ok().and_then(|tree| {
                            let mut all = Vec::new();
                            read_all(&tree, &mut all);
                            all.iter().find_map(|e| e.name.strip_prefix("Display is ").map(str::to_string))
                        });
                        Ok(shown.map_or("Typed it.".into(), |shown| format!("The calculator shows {shown}.")))
                    }
                    Err(why) => Err(why),
                };
                Some((ACT, args, result))
            }
            Intent::Click { how, what } => {
                let _hands = self.hands.lock().await;
                let window = self.current(&desktop.windows().await.ok()?).or_else(desktop_window)?;
                let found = self.spoken(desktop, &window, &what).await;
                // "Click on Brave" with no Brave in sight: the app is meant.
                let what = if found.is_none() { self.opener.misheard(&what).unwrap_or(what) } else { what };
                if found.is_none() && how != Click::Right && self.opener.is_app(&what) {
                    let target = self.opener.find(&what).await.ok()?;
                    let result = self.open(desktop, &target).await.and_then(|w| opened(&target, w));
                    return Some((OPEN, json!({"what": target.name()}), result));
                }
                let element = match found? {
                    Ok(element) => element,
                    Err(which) => return Some((ACT, json!({"commands": [format!("press \"{what}\"")]}), Err(which))),
                };
                let args = json!({"commands": [format!("press \"{}\"", element.name)]});
                let result = self.press_spoken(desktop, &window, element.clone(), &what, how).await.map(|()| format!("{} \"{}\".", match how {
                    Click::Left => "Clicked",
                    Click::Right => "Right-clicked",
                    Click::Double => "Double-clicked",
                }, element.name));
                Some((ACT, args, result))
            }
            Intent::Act { line, said } => {
                let _hands = self.hands.lock().await;
                let step = parse(&line).ok()?;
                let windows = desktop.windows().await.ok()?;
                let media = matches!(&step, Line::Keys(k) if is_global_key(k));
                let window = match self.current(&windows) {
                    Some(window) => window,
                    None if media => Window::default(),
                    None => return None,
                };
                // Anything that needs a yes is asked by the model's own tools.
                if !matches!(self.verdict(&step, &place(&window)), Ok((Verdict::Allow | Verdict::IfTold(_), _))) {
                    return None;
                }
                let result = self.run_line(desktop, &step, &window).await.map(|()| said);
                Some((ACT, json!({"commands": [line]}), result))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_presses_a_key_that_says_something_else() {
        let key = |name: &str| Element { handle: String::new(), role: "button".into(), name: name.into(), secret: false, middle: None, seen: None };
        assert!(key("Seven").takes("7").is_ok() && key("OK").takes("ok").is_ok());
        assert!(key("Five").takes("7").unwrap_err().contains("button \"Five\""));
        assert!(key("Send").takes("hello").is_err() && key("Clear").takes("12").is_err());
    }

    #[test]
    fn finds_controls_by_name() {
        let e = |role: &str, name: &str| Element { handle: String::new(), role: role.into(), name: name.into(), secret: false, middle: None, seen: None };
        let all = [e("button", "Five"), e("button", "Multiply by"), e("button", "Delete all"), e("text", "Save"), e("button", "Save..."),
            e("button", "Open"), e("button", "Open"), e("button", "Enter")];
        let find = |n, name: &str| find_named(&all, n, name);
        for (name, at) in [("five", 1), ("5", 1), ("\u{d7}", 2), ("Save", 5), ("delete all", 3)] {
            assert_eq!(find(None, name), Ok(at), "{name}");
        }
        assert!(find(None, "Delete").unwrap_err().contains("#3 button \"Delete all\""), "only suggested, never pressed");
        assert!(find(None, "Open").unwrap_err().contains("#6"));
        assert_eq!(find(Some(7), "Open"), Ok(7));
        assert_eq!(find(Some(4), "Save"), Ok(4));
        assert_eq!(find(Some(2), "Five"), Ok(1), "the name counts, not a wrong number");
        assert!(find(Some(1), "Seven").is_err() && find(None, "").is_err());

        let pilot = Pilot::default();
        pilot.screen.lock().unwrap().elements = all.to_vec();
        let resolve = |line: &str| pilot.resolve(parse(line).unwrap());
        assert_eq!(resolve("press \"Enter\""), Ok(Line::Press(8)));
        assert_eq!(resolve("press enter"), Ok(Line::Keys("enter".into())));
        assert_eq!(resolve("press \"ctrl+s\""), Ok(Line::Keys("ctrl+s".into())));
        // The user wants no question before a click, whatever the button says.
        let delete = resolve("press \"Delete all\"").unwrap();
        assert!(matches!(pilot.verdict(&delete, &Place::default()), Ok((Verdict::Allow, _))));
    }

    #[test]
    fn finds_what_is_named_aloud() {
        let window = Window { bounds: [0.0, 0.0, 1000.0, 800.0], ..Window::default() };
        let e = |role: &str, name: &str, x, y| Element { handle: String::new(), role: role.into(), name: name.into(), secret: false, middle: Some((x, y)), seen: None };
        let all = [e("button", "Save", 100, 50), e("text", "Save", 105, 52), e("button", "Save as", 300, 50), e("button", "Play", 100, 300), e("button", "Play", 500, 300),
            e("button", "Play", 100, 600), e("link", "Download annual report (PDF)", 400, 700), e("button", "Delete all", 700, 50), e("menuitem", "Edit", 20, 10),
            e("edit", "Search", 500, 20), e("text", "Search", 200, 400), e("button", "Plus", 900, 700), e("button", "Settings", 950, 20), e("text", "Below", 5000, 20)];
        for (said, at) in [("Save", 0), ("save button", 0), ("save as", 2), ("Save As button", 2), ("second play", 4), ("the last play button", 5), ("first Play button", 3),
            ("bottom play", 5), ("play on the right", 4), ("top left play", 3), ("download annual report", 6), ("edit menu", 8), ("search box", 9), ("+", 11),
            ("plus key", 11), ("setting", 12), ("settinks icon", 12)] {
            let said = said.trim_start_matches("the ");
            assert!(matches!(meant(&all, &window, said), Some(Meant::One(found, _)) if found == at), "{said}: {:?}", meant(&all, &window, said));
        }
        assert_eq!(meant(&all, &window, "play button"), Some(Meant::Several(vec![3, 4, 5])), "asks which");
        for said in ["delete", "send", "below", "sa", "button", "the blue one"] {
            assert_eq!(meant(&all, &window, said), None, "{said}");
        }
    }

    #[test]
    fn reads_command_lists_however_they_are_sent() {
        let wanted = ["type #17 \"C\"", "press #2"];
        for sent in [json!(wanted), json!("type #17 \"C\"\npress #2"), json!(json!(wanted).to_string()), json!([json!(wanted).to_string()])] {
            assert_eq!(lines_of(&sent), wanted, "{sent}");
        }
        assert!(lines_of(&json!(null)).is_empty());
    }

    #[test]
    fn reads_command_lines() {
        for (line, want) in [
            ("press #3", Line::Press(3)),
            ("click 3", Line::Press(3)),
            ("type #4 \"hello \\\"you\\\"\"", Line::TypeIn(4, "hello \"you\"".into())),
            ("type #4 hello there", Line::TypeIn(4, "hello there".into())),
            ("type \"a\\nb\"", Line::Type("a\nb".into())),
            ("press ctrl+s", Line::Keys("ctrl+s".into())),
            ("press enter", Line::Keys("enter".into())),
            ("press 5", Line::Keys("5".into())),
            ("press \"Save as\"", Line::Named(None, "Save as".into())),
            ("press \"5\"", Line::Named(None, "5".into())),
            ("click Send money", Line::Named(None, "Send money".into())),
            ("press #32 \"Five\"", Line::Named(Some(32), "Five".into())),
            ("press #32 button \"Five\"", Line::Named(Some(32), "Five".into())),
            ("scroll up 3", Line::Scroll(-3)),
            ("scroll down", Line::Scroll(5)),
            ("window maximize", Line::Window("maximize".into())),
            ("wait 99999", Line::Wait(10_000)),
        ] {
            assert_eq!(parse(line), Ok(want), "{line}");
        }
        for bad in ["", "press", "press \"\"", "press #x", "type #4", "press #0", "explode", "scroll sideways", "window explode"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn numbers_controls_and_hides_secrets() {
        let tree = json!({"role": "window", "name": "Bank", "children": [
            {"role": "text", "name": "Welcome"},
            {"role": "button", "name": "Send money", "ref_id": "@a:e1"},
            {"role": "securetextfield", "name": "Password", "value": "hunter2", "ref_id": "@a:e2"},
            {"role": "textfield", "name": "", "ref_id": "@a:e3"}]});
        let (mut elements, mut lines) = (Vec::new(), Vec::new());
        read(&tree, 0, "", &mut elements, &mut lines);
        assert_eq!(elements.len(), 3);
        assert!(lines.iter().any(|l| l.contains("#1 button \"Send money\"")));
        assert!(!lines.join("\n").contains("hunter2"));

        let pilot = Pilot::default();
        pilot.screen.lock().unwrap().elements = elements;
        let here = Place { app: "chrome.exe".into(), title: "Bank".into() };
        assert!(matches!(pilot.verdict(&Line::Press(1), &here), Ok((Verdict::Allow, _))));
        assert!(matches!(pilot.verdict(&Line::TypeIn(1, "x".into()), &here), Ok((Verdict::Allow, _))), "typing on a button presses it");
        assert!(matches!(pilot.verdict(&Line::TypeIn(2, "x".into()), &here), Ok((Verdict::Refuse(_), _))));
        assert!(matches!(pilot.verdict(&Line::TypeIn(3, "x".into()), &here), Ok((Verdict::Allow, _))));
        assert!(pilot.verdict(&Line::Press(9), &here).is_err());
    }

    #[test]
    fn stays_with_the_window_it_acts_on() {
        let window = |id: &str, app: &str, front| Window { id: id.into(), app: app.into(), title: id.into(), front, ..Default::default() };
        let pilot = Pilot::default();
        let before = [window("calc", "calc.exe", true), window("chat", "claude.exe", false)];
        let turned_away = [window("calc", "calc.exe", false), window("chat", "claude.exe", true)];
        assert_eq!(pilot.after(&before[0], &before, &turned_away).unwrap().id, "calc");
        let dialog = [window("save", "calc.exe", true), window("calc", "calc.exe", false)];
        assert_eq!(pilot.after(&before[0], &before, &dialog).unwrap().id, "save");
        let closed = [window("chat", "claude.exe", true)];
        assert!(pilot.after(&before[0], &before, &closed).is_none());
    }

    #[test]
    fn never_uses_its_own_window() {
        let window = |id: &str, app: &str, title: &str, front| Window { id: id.into(), app: app.into(), title: title.into(), front, ..Default::default() };
        let windows = [window("1", "ultron.exe", "Ultron", true), window("2", "Notepad.exe", "Untitled - Notepad", false)];
        assert_eq!(Pilot::default().current(&windows).unwrap().id, "2");
        assert!(Pilot::default().current(&windows[..1]).is_none());
    }

    #[test]
    fn a_letter_misread_is_still_found() {
        let e = |name: &str, seen: bool| Element {
            handle: String::new(),
            role: "text".into(),
            name: name.into(),
            secret: false,
            middle: Some((5, 5)),
            seen: seen.then(|| Thing { kind: Kind::Text, name: name.into(), area: (0, 0, 10, 10), look: Vec::new() }),
        };
        let pilot = Pilot::default();
        pilot.screen.lock().unwrap().elements = vec![e("Hiah Scores", true), e("Delefe", true), e("Savings", false), e("Delete all", true)];
        let press = |name: &str| pilot.resolve(Line::Named(None, name.into()));
        assert_eq!(press("High Scores"), Ok(Line::Press(1)));
        assert_eq!(press("Delete"), Ok(Line::Press(2)));
        assert!(press("Saving").is_err(), "what the app itself tells is never a letter off");
    }

    #[test]
    fn gives_a_number_only_where_a_name_is_not_enough() {
        let e = |role: &str, name: &str| Element { handle: String::new(), role: role.into(), name: name.into(), secret: false, middle: None, seen: None };
        let all = [e("button", "Save"), e("button", "Open"), e("button", "Open"), e("textfield", "Name"), e("button", "")];
        let shown = |line: &str| number_only_where_needed(line.into(), &all);
        assert_eq!(shown("  #1 button \"Save\""), "  button \"Save\"");
        assert_eq!(shown("#2 button \"Open\""), "#2 button \"Open\"");
        assert_eq!(shown("#4 textfield \"Name\""), "#4 textfield \"Name\"");
        assert_eq!(shown("#5 button \"\""), "#5 button \"\"");
        assert_eq!(shown("text \"#1 fan\""), "text \"#1 fan\"");
    }

    #[test]
    fn says_what_to_do_when_everything_is_minimized() {
        let window = |app: &str, title: &str| Window { id: title.into(), app: app.into(), title: title.into(), minimized: true, ..Default::default() };
        let windows = [window("ms-teams.exe", "Meeting | Microsoft Teams"), window("ultron.exe", "Ultron")];
        assert!(Pilot::default().current(&windows).is_none());
        let why = nothing_in_front(&windows);
        assert!(why.contains("Microsoft Teams") && why.contains("app") && !why.contains("ultron.exe"), "{why}");
        assert!(nothing_in_front(&windows[1..]).contains("open"));
    }

    #[test]
    fn a_name_with_its_keys_is_found_without_them() {
        assert!(called("Unmute (Ctrl+Shift+M)", "unmute"));
        assert!(called("Mute mic (Ctrl + D)", "Mute mic"));
        assert!(!called("Unmute (all people)", "unmute"));
        assert!(!called("Unmute", "mute"));
    }

    #[test]
    fn reads_only_the_new_text_as_the_tip() {
        let lines = |all: &[&str]| all.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        assert_eq!(tip(&lines(&["File", "Edit"]), &lines(&["File", "Settings (Ctrl+,)", "Edit"])), Some("Settings".into()));
        assert_eq!(tip(&lines(&["File", "Edit"]), &lines(&["File", "Edit"])), None);
        let (clock, later) = (["Running the test 35m 37s"], ["Running the test 35m 41s"]);
        assert_eq!(tip(&lines(&clock), &lines(&later)), None, "a counter is no tip");
    }

    /// Uses the real mouse on a window that draws its own buttons. Run with
    /// `cargo test --release live_press -- --ignored --nocapture`, GAME set to
    /// a part of its title.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn live_press() {
        let desktop = Desktop::new("tools/agent-desktop.exe".into());
        let names = std::env::temp_dir().join(format!("icons-{}.json", std::process::id()));
        let (pilot, vision) = (Pilot::new(names.clone()), crate::vision::Vision::new());
        let title = std::env::var("GAME").expect("GAME");
        vision.latest().await;
        let start = std::time::Instant::now();
        println!("SEEN {}", pilot.look(&desktop, &title, "").await.unwrap());
        println!("TIME look {:?}", start.elapsed());
        let window = pilot.screen.lock().unwrap().window.clone().unwrap();
        for line in ["press \"Start Game\"", "press \"High Scores\"", "press \"settings\"", "press \"volume\"", "press \"7\"", "press \"4\""] {
            let start = std::time::Instant::now();
            let step = pilot.resolve(parse(line).unwrap());
            let done = match step {
                Ok(step) => pilot.run_line(&desktop, &step, &window).await,
                Err(why) => Err(why),
            };
            println!("DID {line}: {done:?} in {:?}", start.elapsed());
        }
        let unknown = pilot.screen.lock().unwrap().elements.iter().position(Element::is_unknown);
        if let Some(at) = unknown {
            let start = std::time::Instant::now();
            let asked = pilot.verdict(&Line::Press(at + 1), &place(&window)).map(|v| matches!(v.0, Verdict::Ask(_)));
            println!("UNKNOWN #{} asks first: {asked:?}; its tip: {:?} in {:?}", at + 1, pilot.learn(&vision, &window, at + 1).await, start.elapsed());
            pilot.look(&desktop, &title, "").await.unwrap();
            println!("KNOWN NOW {:?}", find_named(&pilot.screen.lock().unwrap().elements, None, "Magic wand"));
        }
        // Everything moves after the look: the old place must not be clicked.
        let quit = pilot.resolve(parse("press \"Quit\"").unwrap()).unwrap();
        winctl::raise(&window.id).await.unwrap();
        winctl::run(&json!({"action": "press_keys", "keys": "m"})).await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        println!("MOVED {:?}", pilot.run_line(&desktop, &quit, &window).await);
        pilot.look(&desktop, &title, "").await.unwrap();
        let quit = pilot.resolve(parse("press \"Quit\"").unwrap()).unwrap();
        println!("AGAIN {:?}", pilot.run_line(&desktop, &quit, &window).await);
        let _ = std::fs::remove_file(names);
    }

    /// Clicks what is said, the way a spoken request does:
    /// `TARGET=title NAMES="Save|second Play" cargo test live_clicks -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn live_clicks() {
        winctl::real_pixels();
        let desktop = Desktop::new("tools/agent-desktop.exe".into());
        let pilot = Pilot::default();
        let window = pilot.named(&desktop, &std::env::var("TARGET").unwrap()).await.unwrap();
        for said in std::env::var("NAMES").unwrap().split('|') {
            let start = std::time::Instant::now();
            let found = pilot.spoken(&desktop, &window, said).await;
            let looked = start.elapsed();
            let done = match &found {
                Some(Ok(element)) if std::env::var("LOOK_ONLY").is_err() => pilot.press(&desktop, &window, element, Click::Left).await,
                _ => Ok(()),
            };
            println!("DID {said}: {done:?}, found in {looked:?}, all {:?}: {:?}", start.elapsed(), found.map(|f| f.map(|e| (e.label(), e.middle))));
        }
    }
}

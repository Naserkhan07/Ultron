//! Operating the PC: open, look, act. The way of working is Freefall's
//! (github.com/walidboulanouar/freefall, MIT): short command lines, controls
//! by number, a fresh look after every act, and a question only before what
//! cannot be undone (`gate`). Everything is seen in a screenshot, read on this PC
//! into text and icons with their places (`finder`), so any text model can use it.
//! After every step it waits for the answer and looks again before the next.

pub mod aim;

use std::{path::PathBuf, sync::{LazyLock, Mutex}, time::Duration};

use serde_json::{Value, json};

use crate::{
    App, context,
    desktop::{Desktop, Window},
    eyes, finder::{self, Answer, Kind, Thing},
    gate::{self, Place, Verdict},
    instant::{Click, Intent},
    opener::{self, Opener, Target},
    routines::Step,
    winctl,
};

pub const OPEN: &str = "open";
pub const LOOK: &str = "look";
pub const ACT: &str = "act";

const MAX_LINES: usize = 10;
const MAX_LOOK: usize = 9_000;
const MAX_SEEN: usize = 160;
/// How many new icons the vision model names after one look.
const MAX_NAMED: usize = 12;
/// How far a page is searched in each direction, in screens.
const FAR: usize = 3;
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
    /// text, icon, or a field found beside its name.
    role: String,
    /// With a question mark at the end if the vision model guessed it.
    name: String,
    middle: Option<(i32, i32)>,
    /// What it looked like.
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

    /// On the Windows taskbar, not in the app.
    fn on_taskbar(&self) -> bool {
        self.role == TASKBAR
    }

    /// An icon seen in the picture that nobody has named.
    fn is_unknown(&self) -> bool {
        self.name.is_empty() && self.seen.as_ref().is_some_and(|s| s.kind == Kind::Icon)
    }

    fn is_guess(&self) -> bool {
        (self.role == "icon" || self.on_taskbar()) && self.name.ends_with('?')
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
        let mut text = text.trim().trim_end_matches(['.', '\u{2026}', ':', '?', '*']).to_lowercase();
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

impl Screen {
    /// Adds a box to write in; its number.
    fn add_field(&mut self, name: &str, (x, y, w, h): finder::Area) -> usize {
        self.writes = Some((x, y, w, h));
        self.elements.push(Element { role: "field".into(), name: name.into(), middle: Some((x + w / 2, y + (h / 2).min(20))), seen: None });
        self.elements.len()
    }
}

/// How a window looked right before something was done in it, and where.
struct Before {
    window: String,
    shot: finder::Shot,
    clicked: Option<finder::Area>,
}

/// Whether a click that did nothing to be seen may be made once more. What
/// saves, sends or removes could then be done twice.
pub fn may_repeat(name: &str) -> bool {
    const ONCE: [&str; 38] = [
        "save", "send", "submit", "delete", "remove", "pay", "buy", "order", "checkout", "purchase", "add", "create", "new", "post", "publish", "share",
        "confirm", "ok", "yes", "apply", "approve", "accept", "reject", "sign", "transfer", "book", "upload", "download", "import", "export", "run",
        "start", "stop", "next", "previous", "undo", "redo", "call",
    ];
    let words: Vec<String> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    // A name in another writing could mean any of these.
    !words.is_empty() && name.is_ascii() && !words.iter().any(|w| ONCE.contains(&w.as_str()))
}

/// Whether this is the name, read from the picture a letter off: "Hiah Scores".
fn misread(e: &Element, name: &str) -> bool {
    let (said, read) = (letters(name), letters(&e.name));
    e.seen.is_some() && !e.is_guess() && ((said.len() >= 4 && as_read(&read) == as_read(&said))
        // A word of two or three letters cannot have a digit in it: "0K".
        || ((2..=3).contains(&said.len()) && said.chars().all(char::is_alphabetic) && read.chars().any(|c| c.is_ascii_digit()) && read.chars().any(char::is_alphabetic) && as_read(&read) == as_read(&said))
         || (said.len() >= 5 && finder::same_digits(&read, &said) && opener::distance(&read, &said) <= (said.len() / 6).max(1)))
}

/// The role of what is on the Windows taskbar, and the app its icons are kept for.
const TASKBAR: &str = "taskbar";

/// The number of the control meant by its name: one of the app or, if it has
/// none by that name, one on the taskbar.
fn find_named(elements: &[Element], number: Option<usize>, name: &str) -> Result<usize, String> {
    let Some(first) = elements.iter().position(Element::on_taskbar) else { return find_among(elements, number, name) };
    let app: Vec<Element> = elements.iter().map(|e| if e.on_taskbar() { Element { name: String::new(), seen: None, ..e.clone() } } else { e.clone() }).collect();
    if number.is_none_or(|n| n <= first) || number.is_some_and(|n| n > elements.len()) {
        let found = find_among(&app, number, name);
        // Several in the app: which one is a question about them.
        if found.is_ok() || app.iter().any(|e| called(&e.name, name)) {
            return found;
        }
        let bar: Vec<Element> = elements.iter().map(|e| if e.on_taskbar() { e.clone() } else { Element { name: String::new(), seen: None, ..e.clone() } }).collect();
        return find_among(&bar, None, name).or(found);
    }
    find_among(elements, number, name)
}

fn find_among(elements: &[Element], number: Option<usize>, name: &str) -> Result<usize, String> {
    let list = |found: &[usize]| found.iter().take(6).map(|n| format!("#{n} {}", elements[n - 1].label())).collect::<Vec<_>>().join(", ");
    let all = |wanted: &dyn Fn(&Element) -> bool| -> Vec<usize> {
        elements.iter().enumerate().filter(|(_, e)| wanted(e)).map(|(at, _)| at + 1).collect()
    };
    let mut found = all(&|e| called(&e.name, name));
    if let Some(n) = number.filter(|n| found.contains(n)) {
        return Ok(n);
    }
    if found.iter().any(|n| !elements[n - 1].is_guess()) {
        found.retain(|n| !elements[n - 1].is_guess());
    }
    // A label often has the same name as the button it belongs to.
    if found.iter().any(|n| elements[n - 1].is_button()) {
        found.retain(|n| elements[n - 1].is_button());
    }
    match found.as_slice() {
        [one] => Ok(*one),
        [] => {
            let off = |e: &Element| misread(e, name);
            if let [one] = all(&off).as_slice() {
                return Ok(*one);
            }
            let word = name.trim().to_lowercase();
            let near = all(&|e| match word.chars().count() {
                0 => false,
                1..=2 => e.name.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w == word),
                _ => e.name.to_lowercase().contains(&word),
            });
            Err(match near.is_empty() {
                true => format!("nothing here is called \"{name}\"; use a name from the list below"),
                false => format!("nothing is called exactly \"{name}\"; did you mean {}?", list(&near)),
            })
        }
        several => Err(format!("{} controls are called \"{name}\": {}; give the number too, such as press #{} \"{name}\"", several.len(), list(several), several[0])),
    }
}

/// The texts that stand under one as a list does: in its column, line by line.
fn under(elements: &[Element], at: usize) -> Vec<String> {
    let area = |e: &Element| e.seen.as_ref().filter(|s| s.kind == Kind::Text && !e.on_taskbar()).map(|s| s.area);
    let Some((x, y, _, h)) = elements.get(at).and_then(area) else { return Vec::new() };
    let mut below: Vec<(i32, &str)> = elements.iter().filter_map(|e| {
        let (a, b, ..) = area(e)?;
        (b > y + h && (x - 20..x + h.max(12) * 5).contains(&a)).then_some((b, e.name.as_str()))
    }).collect();
    below.sort();
    let mut last = y;
    // A list ends where a larger gap comes.
    let list: Vec<String> = below.into_iter().take_while(|(b, _)| b - std::mem::replace(&mut last, *b) <= h.max(12) * 8).take(14).map(|(_, n)| n.to_string()).collect();
    if list.len() >= 2 { list } else { Vec::new() }
}

/// Whether a text says that the app is still at work.
fn is_busy(text: &str) -> bool {
    let text = text.trim().trim_end_matches(['.', '\u{2026}', ' ']).to_lowercase();
    ["progress", "loading", "please wait", "saving", "working on it", "processing"].contains(&text.as_str())
}

/// Whether a box is a page or a large box that something is written in already.
/// What is there is never replaced: the page of a document looks like a box too.
fn is_written_on(elements: &[Element], (x, y, w, h): finder::Area, scale: f64) -> bool {
    f64::from(h) > 70.0 * scale && elements.iter().filter(|e| e.role == "text" && !e.on_taskbar() && !is_hint(&e.name)).filter_map(|e| e.seen.as_ref()).any(|s| {
        let (a, b, c, d) = s.area;
        (x..x + w).contains(&(a + c / 2)) && (y..y + h).contains(&(b + d / 2))
    })
}

/// Whether a text says what belongs in the box it stands in.
fn is_hint(text: &str) -> bool {
    static HINT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)^(?:(?:search|find|enter|type|write|ask|filter)\b.{0,60}(?:\.\.\.|\u{2026}|\bhere)|what (?:needs|is|do|are|would)\b.{0,60}\?|(?:enter|type|write|add) (?:a|an|the|your|here)\b.{0,60}(?:\.\.\.|\u{2026}|\bhere)|(?:search|filter))$").unwrap()
    });
    HINT.is_match(text.trim())
}

/// The text right after an icon in the same row: a box or a circle to tick
/// has no name of its own.
fn beside<'a>(elements: &'a [Element], icon: &Element) -> Option<&'a str> {
    let (x, y, w, h) = icon.seen.as_ref().filter(|s| s.kind == Kind::Icon && !icon.on_taskbar())?.area;
    elements.iter().filter(|e| !e.name.is_empty()).filter_map(|e| Some((e, e.seen.as_ref().filter(|s| s.kind == Kind::Text)?.area)))
        .filter(|(_, t)| (t.1 + t.3 / 2 - y - h / 2).abs() < h / 2 + 4 && (0..=w.max(24) * 2).contains(&(t.0 - x - w)))
        .min_by_key(|(_, t)| t.0).map(|(e, _)| e.name.as_str())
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
    /// Where the tabs and the address of a browser end and its page begins.
    page: i32,
    /// The box found last to write in.
    writes: Option<finder::Area>,
    elements: Vec<Element>,
    field: String,
    /// The window as it was then.
    shot: Option<finder::Shot>,
    /// The taskbar as it was then.
    bar: Option<finder::Shot>,
    /// The edges of the window then.
    edges: Option<[i32; 4]>,
}

/// The steps that worked, written so that they can be done again.
#[derive(Clone, Default, Debug)]
pub struct Notes {
    pub steps: Vec<Step>,
    /// How many acts had a step that failed.
    pub failed: usize,
    /// Something was done that has no name, so it cannot be done again.
    pub unnamed: bool,
}

pub struct Pilot {
    pub opener: Opener,
    names: std::sync::Arc<finder::Names>,
    screen: Mutex<Screen>,
    /// How a window looked right before the last click or key.
    before: Mutex<Option<Before>>,
    /// What was clicked on this screen and did nothing.
    dead: Mutex<Vec<String>>,
    /// The page as it was before a dialog opened over it.
    behind: Mutex<Option<(String, finder::Shot)>>,
    /// What was done in each chat since its last request, to learn from.
    notes: Mutex<std::collections::HashMap<String, Notes>>,
    /// One pair of hands: two chats must not act at the same time.
    hands: tokio::sync::Mutex<()>,
    /// A model that sees is at work. It knows icons by itself, and naming them on
    /// this PC would only slow it down.
    by_eye: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The window after the last of several steps done with one look.
    row: Mutex<Option<finder::Shot>>,
}

/// Web pages are slow to read from outside the browser.
const BROWSERS: [&str; 8] =
    ["chrome.exe", "brave.exe", "msedge.exe", "firefox.exe", "opera.exe", "vivaldi.exe", "arc.exe", "zen.exe"];

fn is_browser(window: &Window) -> bool {
    BROWSERS.contains(&window.app.to_lowercase().as_str())
}

/// What was seen, as things to use.
fn seen_as(things: impl IntoIterator<Item = Thing>) -> Vec<Element> {
    things.into_iter().map(|t| Element {
        role: if t.kind == Kind::Text { "text" } else { "icon" }.into(),
        name: t.name.clone(),
        middle: Some(t.middle()),
        seen: Some(t),
    }).collect()
}

fn on_taskbar(things: impl IntoIterator<Item = Thing>) -> Vec<Element> {
    seen_as(things).into_iter().map(|e| Element { role: TASKBAR.into(), ..e }).collect()
}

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
            "See what is on screen: the open windows, and the text and icons in a screenshot of one of them, with their exact place, read \
             on this PC. Press them by name; only what has no name of its own has a number (#1, #2 ...). Without app it reads the window \
             in front. Works for any app, website or game. Only what is in view is seen: scroll for more. The numbers are for act and hold \
             until the next look.",
            json!({"app": {"type": "string", "description": "Optional: an app name or part of a window title"},
                   "find": {"type": "string", "description": "Optional: only what contains this text"}}),
            &[],
        ),
        tool(
            ACT,
            "Use the app you looked at: do ONE step, then you get a new screenshot. The step is one of these lines:\n\
             press \"Name\" (click the button, link, tab, menu item or box called exactly that, such as press \"Save\"; best, as \
             numbers are easily mixed up)\n\
             press #N \"What it is\" (for one without a name; never guess: if you are not sure, use another way)\n\
             press #N \"Name\" (when several have the same name)\n\
             fill \"Field\" \"text\" (put text in the box beside or below that name, or the box that has it in it; best)\n\
             type #N \"text\" (put text in field N, for one without a name)\n\
             type \"text\" (type where the cursor is)\n\
             press enter, press ctrl+s, press alt+left (keys)\n\
             point #N (rest the mouse on it without clicking, to learn what an icon without a name is)\n\
             scroll down 5, scroll up 5\n\
             window maximize|minimize|restore|close (never use keys such as alt+space for this)\n\
             wait 1000 (milliseconds)\n\
             Only one step for each screenshot: a menu, a list or a new page comes up after a click, so read the new screen before you decide the \
             next step. Never guess at what is not on the screen yet. Take the names from the newest screen.",
            json!({"command": {"type": "string", "description": "One line, such as press \"Save\""},
                   "app": {"type": "string", "description": "Optional: the app to use, if it is not the one you looked at last; it is brought to the front"}}),
            &["command"],
        ),
    ]
}

const BROWSER_NAMES: [&str; 8] = ["chrome", "google chrome", "firefox", "edge", "microsoft edge", "opera", "brave", "safari"];

#[derive(Clone, Debug, PartialEq)]
enum Line {
    Press(usize),
    Point(usize),
    /// By name, with a number if one was given. Becomes a `Press` before use.
    Named(Option<usize>, String),
    TypeIn(usize, String),
    /// Into the field with this name. Becomes a `TypeIn` before use.
    FillIn(String, String),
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

/// fill "Title" "text"
static FILL: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r#"^(?:in(?:to)?\s+)?("(?:[^"\\]|\\.)+")\s*[,:=]?\s+("(?:[^"\\]|\\.)*")$"#).unwrap());

/// The text a line types, if it types any.
pub fn typed(line: &str) -> Option<String> {
    match parse(line).ok()? {
        Line::Type(text) | Line::TypeIn(_, text) | Line::FillIn(_, text) => Some(text),
        _ => None,
    }
}

pub fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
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
        "type" | "write" | "fill" if FILL.is_match(rest) => {
            let parts = FILL.captures(rest).ok_or_else(bad)?;
            // fill "#45" "text": the number, not a name.
            if let Some(n) = number(&text_of(&parts[1])).filter(|_| parts[1].starts_with("\"#")) {
                return Ok(Line::TypeIn(n, text_of(&parts[2])));
            }
            Ok(Line::FillIn(text_of(&parts[1]), text_of(&parts[2])))
        }
        "type" | "write" | "fill" => {
            let (first, more) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            match first.starts_with('#').then(|| number(first)).flatten() {
                Some(n) if !more.trim().is_empty() => Ok(Line::TypeIn(n, text_of(more))),
                // The number of a thing, not a text.
                None if number(&text_of(rest)).is_some_and(|_| text_of(rest).starts_with('#')) => Err(format!("to press {0}, write: press {0}", text_of(rest))),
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

/// The title given to the desktop itself, which Windows lists as no window.
const DESKTOP: &str = "Desktop icons";

/// The desktop as a window, to find the icons on it.
fn desktop_window() -> Option<Window> {
    if crate::desktop::only().is_some() {
        return None;
    }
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
            if found.iter().any(|&at| !elements[at].is_guess()) {
                found.retain(|&at| !elements[at].is_guess());
            }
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
        // "Documents and Pages" is written with a sign.
        let sign = letters(&name.to_lowercase().replace(" and ", " "));
        let exact = all(&|e| called(&e.name, name) || (!said.is_empty() && letters(&e.name) == said) || (e.name.contains('&') && letters(&e.name) == sign));
        if !exact.is_empty() {
            return Some((exact, true));
        }
        // "Requirement" is the menu's Requirements before it is a part of
        // "Software Requirement Specification".
        let one_of = all(&|e| said.len() >= 3 && single(&e.name) == single(name));
        if !one_of.is_empty() {
            return Some((one_of, true));
        }
        // "Delete" is not "Delete all".
        let whole = |e: &Element| {
            let extra: Vec<String> = e.name.to_lowercase().split_whitespace().map(String::from).collect();
            !extra.iter().any(|w| ["all", "every", "everything"].contains(&w.as_str()) && !words.contains(w))
        };
        let holds = |e: &Element| {
            let has: Vec<String> = e.name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
            // One word is no name for a sentence that has it somewhere.
            has.len() <= words.len() + if words.len() == 1 { 2 } else { 5 } && has.windows(words.len().max(1)).any(|part| part == words)
        };
        let longer = all(&|e| said.len() >= 3 && whole(e) && holds(e));
        if !longer.is_empty() {
            return Some((longer, false));
        }
        let close = all(&|e| said.chars().count() >= 5 && whole(e) && finder::same_digits(&letters(&e.name), &said) && opener::distance(&letters(&e.name), &said) <= said.chars().count() / 5);
        let close = if close.is_empty() { all(&|e| said.len() >= 4 && !e.is_guess() && as_read(&letters(&e.name)) == as_read(&said)) } else { close };
        if !close.is_empty() {
            return Some((close, false));
        }
        // Heard by its sound only: "sittings" for Settings.
        let key = opener::sound(name);
        let sounds = all(&|e| key.len() >= 3 && opener::sound(&e.name) == key && whole(e) && finder::same_digits(&letters(&e.name), &said) && opener::distance(&letters(&e.name), &said) * 2 <= said.len().max(4));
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

/// The same for one and several: Report and Reports.
fn single(name: &str) -> String {
    letters(name).trim_end_matches('s').to_string()
}

/// Letters that look alike are one: small print is misread as "Hame" for Home
/// and "VVork Iterns" for Work Items.
fn as_read(letters: &str) -> String {
    let one = |c: char| match c {
        'l' | '1' | 'j' => 'i',
        '0' | 'a' | 'e' | 'c' => 'o',
        '5' => 's',
        '8' => 'b',
        c => c,
    };
    letters.replace("vv", "w").replace("rn", "m").chars().map(one).collect()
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

/// Lines of a text. A line break within quotes is part of what is typed.
fn whole_lines(text: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        match all.last_mut().filter(|_| open) {
            Some(last) => *last = format!("{last}\\n{line}"),
            None => all.push(line.to_string()),
        }
        open ^= line.replace("\\\"", "").matches('"').count() % 2 == 1;
    }
    all
}

/// The command lines of a call. Some models send the list as text.
pub fn lines(args: &Value) -> Vec<String> {
    lines_of(if args["commands"].is_null() { &args["command"] } else { &args["commands"] })
}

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
            Err(_) => whole_lines(part),
        })
        .filter(|line| !line.trim().is_empty())
        .collect()
}

const NEXT: &str = "(Next: act with the ONE step that is right on this screen, by name, such as press \"A\" or fill \"B\" \"text\". A new screenshot follows.)";
const MOVED: &str = "the window has moved since you looked";
const GONE: &str = "is not at its place any more";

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

/// Whether a typed text is in its box. If the box was not active, the keys went
/// to the page, which can look like an answer: all of it is marked then.
async fn arrived(window: &Window, area: finder::Area, empty: &finder::Shot, clicked: &finder::Shot, text: &str) -> bool {
    for _ in 0..12 {
        tokio::time::sleep(Duration::from_millis(80)).await;
        let Some(now) = finder::picture(&window.id).await else { return true };
        if !now.differs_in(empty, area) {
            continue;
        }
        return now.differs_beyond(clicked, Some(area)) < 12 || is_in(&finder::read_in(&now, area).await, text);
    }
    false
}

/// Whether a text was read in a box, which shows only a part of a long one.
/// What cannot be read well counts as there.
fn is_in(read: &str, text: &str) -> bool {
    let (read, text) = (as_read(&letters(read)), as_read(&letters(text)));
    if text.is_empty() || !text.is_ascii() {
        return true;
    }
    let part = |from: usize| text.get(from..(from + 6).min(text.len())).is_some_and(|p| read.contains(p));
    part(0) || part(text.len().saturating_sub(6))
}

impl Pilot {
    /// `names` is the file that keeps the icon names learned.
    pub fn new(names: PathBuf) -> Self {
        Self { opener: Opener::default(), names: finder::Names::new(names).into(), screen: Mutex::default(), before: Mutex::default(), dead: Mutex::default(), behind: Mutex::default(), notes: Mutex::default(), hands: tokio::sync::Mutex::new(()), by_eye: Default::default(), row: Mutex::default() }
    }

    /// Names the icons that are known.
    fn name_icons(&self, window: &Window, things: &mut [Thing]) {
        self.names.fill(&window.app, things);
        if is_browser(window) {
            // The plus beside the tabs is taken for one that adds something to
            // the page, and the bookmark for one that saves it.
            let below = |rows: f64| window.bounds[1] as i32 + (rows * winctl::scale(&window.id)) as i32;
            for t in things.iter_mut().filter(|t| t.kind == Kind::Icon) {
                let (_, y) = t.middle();
                let is = |words: &[&str]| words.iter().any(|w| t.name.to_lowercase().contains(w));
                if y < below(44.0) && is(&["add", "plus", "create"]) {
                    t.name = "New tab".into();
                } else if y < below(78.0) && is(&["save"]) {
                    t.name = "Bookmark this page".into();
                }
            }
        }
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
            app => match self.named(desktop, app).await {
                Ok(window) => Some(window),
                // Models make names of apps up. What is in front is meant.
                Err(why) => {
                    let windows = desktop.windows().await?;
                    let Some(front) = self.current(&windows).filter(|_| why.starts_with("no open window")) else { return Err(why) };
                    let seen = self.look_at(desktop, Some(front), find).await?;
                    return Ok(format!("No window is called \"{app}\"; this is the one in front.\n{seen}"));
                }
            },
        };
        let seen = self.look_at(desktop, target.clone(), find).await?;
        if find.trim().is_empty() || !self.screen.lock().unwrap().elements.is_empty() {
            return Ok(seen);
        }
        // Better everything than a dead end: the name is often another one.
        let all = self.look_at(desktop, target, "").await?;
        Ok(format!("Nothing here contains \"{}\". This is everything:\n{all}", find.trim()))
    }

    /// The dialog that is open over the page of a window, if one is.
    fn dialog(&self, window: &str, now: &finder::Shot, top: i32) -> Option<finder::Area> {
        let mut behind = self.behind.lock().unwrap();
        if let Some(found) = behind.as_ref().filter(|(id, _)| id == window).and_then(|(_, page)| now.dialog_over(page, top)) {
            return Some(found);
        }
        *behind = None;
        let screen = self.screen.lock().unwrap();
        let last = screen.shot.clone().filter(|_| screen.window.as_ref().is_some_and(|w| w.id == window))?;
        let found = now.dialog_over(&last, top)?;
        *behind = Some((window.to_string(), last));
        Some(found)
    }

    /// What to click if a name does nothing: it can be the heading of a list.
    fn instead(&self, name: &str) -> String {
        let screen = self.screen.lock().unwrap();
        let below = find_named(&screen.elements, None, name).map(|n| under(&screen.elements, n - 1)).unwrap_or_default();
        match below.is_empty() {
            true => "Click something else.".into(),
            false => format!("It may be only a heading. Click one of what stands under it: {}", below.iter().map(|n| quoted(n)).collect::<Vec<_>>().join(", ")),
        }
    }

    /// The program or website of the last look, and what can be read there.
    pub fn at(&self) -> (String, String) {
        let screen = self.screen.lock().unwrap();
        let Some(window) = &screen.window else { return Default::default() };
        let bar = |e: &&Element| e.middle.is_some_and(|m| m.1 < screen.page);
        let address = screen.elements.iter().filter(bar).map(|e| e.name.as_str()).find(|n| !n.contains(' ') && n.contains(['.', '/']));
        let names: Vec<&str> = screen.elements.iter().filter(|e| !bar(e) && e.role == "text").map(|e| e.name.as_str()).collect();
        let app = if is_browser(window) { crate::research::app_name(Some(address.unwrap_or_default()), "") } else { crate::research::app_name(None, &window.app) };
        (app, names.join(" | "))
    }

    /// A new screenshot of the window that was used last, whatever is in front.
    pub async fn screen_now(&self, desktop: &Desktop) -> String {
        self.ready().await;
        let last = self.screen.lock().unwrap().window.clone();
        let windows = desktop.windows().await.unwrap_or_default();
        let same = last.and_then(|l| windows.iter().find(|w| w.id == l.id && !w.minimized).cloned());
        let Some(window) = same.or_else(|| self.current(&windows)) else { return nothing_in_front(&windows) };
        self.look_at(desktop, Some(window), "").await.unwrap_or_else(|e| format!("The screen could not be read: {e}"))
    }

    async fn look_at(&self, desktop: &Desktop, target: Option<Window>, find: &str) -> Result<String, String> {
        // While the app is busy there is nothing to decide yet.
        let since = std::time::Instant::now();
        let mut last: Option<finder::Shot> = None;
        loop {
            let seen = self.see(desktop, target.clone(), find).await?;
            let (busy, now) = {
                let screen = self.screen.lock().unwrap();
                (screen.elements.iter().any(|e| is_busy(&e.name)), screen.shot.clone())
            };
            // A heading can be called "Progress" too: then nothing moves.
            let still = matches!((&last, &now), (Some(a), Some(b)) if a.differs(b) == 0);
            if !busy || still || since.elapsed() > Duration::from_millis(3_500) || crate::takeover::stopped() {
                return Ok(seen);
            }
            last = now;
            tokio::time::sleep(Duration::from_millis(350)).await;
        }
    }

    /// Takes a screenshot of a window and reads it.
    async fn see(&self, desktop: &Desktop, mut target: Option<Window>, find: &str) -> Result<String, String> {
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
        // The whole screen: the window, and the taskbar below it.
        let (seen, bar) = tokio::join!(finder::see(&window.id), finder::see_taskbar(&window.id));
        let (mut things, shot) = seen?;
        let bar_shot = bar.as_ref().map(|(_, shot)| shot.clone());
        let mut below = self.taskbar_of(bar, things.iter().filter(|t| t.kind == Kind::Icon && t.name.is_empty()).count() == 0);
        self.name_icons(window, &mut things);
        self.name_later(&window.app, &things, &shot);
        let page = if is_browser(window) { window.bounds[1] as i32 + (78.0 * winctl::scale(&window.id)) as i32 } else { i32::MIN };
        // Behind an open dialog nothing can be clicked, so it is left out.
        let dialog = self.dialog(&window.id, &shot, page);
        if let Some((x, y, w, h)) = dialog {
            things.retain(|t| { let (a, b) = t.middle(); b < page || ((x..x + w).contains(&a) && (y..y + h).contains(&b)) });
        }
        let find = find.trim().to_lowercase();
        things.retain(|t| find.is_empty() || t.name.to_lowercase().contains(&find));
        let left_out = things.len().saturating_sub(MAX_SEEN);
        things.truncate(MAX_SEEN);
        below.retain(|e| find.is_empty() || e.name.to_lowercase().contains(&find));
        let mut elements = seen_as(things);
        let in_app = elements.len();
        elements.extend(below);
        let elements = elements;
        out.push(format!("Looking at: {} ({})", window.title, window.app));
        if is_browser(window) {
            out.push("This is the user's own browser, with their logins: work on this page with act.".into());
        }
        if in_app == 0 {
            out.push("No text or icon can be seen here. Keys and scrolling still work.".into());
        } else {
            out.push("Read from a screenshot, so a letter can be wrong (\"Hiah Scores\" is High Scores): take the one that is meant. A name with a question mark is a guess about an icon. Point at an icon without a name to learn what it is.".into());
        }
        // The browser's own buttons are no part of what a page is about, and
        // its "+" is easily taken for one of the page's.
        let bar: Vec<String> = elements.iter().filter(|e| e.role == "text" && e.middle.is_some_and(|m| m.1 < page)).map(|e| quoted(&e.name)).collect();
        if !bar.is_empty() {
            out.push(format!("The browser's own bar, not the page (new tab: press ctrl+t; other address: open): {}\nThe page:", bar.join(", ")));
        }
        if dialog.is_some() {
            out.push("A dialog is open on top of the page. Only what is in it can be used now, and only that is listed. To leave it: press esc.".into());
        }
        let hint = |e: &Element| e.role == "text" && e.seen.as_ref().is_some_and(|t| is_hint(&e.name) || shot.hint_box(t.area).is_some_and(|b| {
            // A row of a list has more in it than its one text.
            !elements.iter().any(|o| o.name != e.name && o.middle.is_some_and(|(x, y)| x > b.0 && x < b.0 + b.2 && y > b.1 && y < b.1 + b.3))
        }));
        let mut size = 0;
        for (n, element) in elements.iter().enumerate().take(in_app) {
            let at = element.middle.unwrap_or_default();
            if at.1 < page {
                continue;
            }
            let name = if element.name.is_empty() {
                beside(&elements, element).map_or("(no name)".into(), |t| format!("(or tick box) of {}", quoted(context::clip(t, 60))))
            } else { format!("\"{}\"", context::clip(&element.name, 100)) };
            let line = number_only_where_needed(format!("#{} {} {name} {} at {},{}", n + 1, if hint(element) { "box to fill in, showing" } else { &element.role }, part_of(window, at), at.0, at.1), &elements);
            size += line.len() + 1;
            if size > MAX_LOOK {
                out.push("... more; use look with find to see the rest".into());
                break;
            }
            out.push(line);
        }
        if left_out > 0 {
            out.push(format!("... {left_out} more; use look with find to see the rest"));
        }
        if elements.len() > in_app {
            out.push("The Windows taskbar at the edge of the screen, not the app (another app opens faster with open):".into());
            out.extend(elements.iter().enumerate().skip(in_app).map(|(n, e)| {
                let (x, y) = e.middle.unwrap_or_default();
                let name = if e.name.is_empty() { "(no name)".into() } else { quoted(context::clip(&e.name, 60)) };
                number_only_where_needed(format!("#{} {TASKBAR} {name} at {x},{y}", n + 1), &elements)
            }));
        }
        if !elements.is_empty() {
            out.push(NEXT.into());
        }
        let shot = Some(shot);
        *self.screen.lock().unwrap() = Screen { window: Some(window.clone()), page, writes: None, elements, field: String::new(), shot, bar: bar_shot, edges };
        Ok(out.join("\n"))
    }

    /// What is on the taskbar, with the names known. Its icons are named by the
    /// vision model once those of the app are done (`idle`).
    fn taskbar_of(&self, seen: Option<(Vec<Thing>, finder::Shot)>, idle: bool) -> Vec<Element> {
        let Some((mut things, shot)) = seen else { return Vec::new() };
        self.names.fill(TASKBAR, &mut things);
        if idle {
            self.name_later(TASKBAR, &things, &shot);
        }
        things.truncate(40);
        on_taskbar(things)
    }

    /// Lets the vision model name icons nobody knows yet, for the next look. One
    /// round at a time, and nobody waits for it.
    fn name_later(&self, app: &str, things: &[Thing], shot: &finder::Shot) {
        static AT_WORK: LazyLock<std::sync::Arc<tokio::sync::Mutex<()>>> = LazyLock::new(Default::default);
        // The desktop and photos are full of things that mean nothing.
        let new: Vec<Thing> = things.iter().filter(|t| t.kind == Kind::Icon && t.name.is_empty() && finder::like_icon(t.area)).take(MAX_NAMED).cloned().collect();
        let Ok(alone) = AT_WORK.clone().try_lock_owned() else { return };
        let by_eye = self.by_eye.clone();
        if new.is_empty() || !self.names.is_kept() || by_eye.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let (names, app, shot) = (self.names.clone(), app.to_string(), shot.clone());
        tokio::spawn(async move {
            let _alone = alone;
            let Some(model) = eyes::model().await else { return };
            for thing in new {
                if by_eye.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                let Some(picture) = shot.picture(thing.area) else { continue };
                let Some(name) = eyes::name(&model, &picture).await else { continue };
                names.learn(&app, &format!("{name}?"), &thing.look);
            }
        });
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
            match self.press_once(window, element, how).await {
                Err(why) if why == winctl::HAND_ON_MOUSE && !crate::takeover::stopped() => {}
                done => return done,
            }
            winctl::mouse_rests().await;
            // Someone who went to another window is working there.
            self.may_type(desktop, window).await?;
        }
        self.press_once(window, element, how).await.map_err(|why| match why == winctl::HAND_ON_MOUSE {
            true => "the user is using the mouse. Do not try again now; tell them what is left and go on when they ask".into(),
            false => why,
        })
    }

    async fn press_once(&self, window: &Window, element: &Element, how: Click) -> Result<(), String> {
        const CLOSED: &str = "that window is closed now";
        if window.title == DESKTOP {
            let (x, y) = element.middle.ok_or(CLOSED)?;
            if !winctl::is_desktop(x, y) {
                return Err(format!("{} is covered by a window; say \"show the desktop\" first", element.label()));
            }
            return winctl::click(x, y, how).await;
        }
        if element.on_taskbar() {
            if crate::desktop::only().is_some() {
                return Err("the taskbar is not to be used now".into());
            }
            let (x, y) = element.middle.ok_or(CLOSED)?;
            let Some(seen) = &element.seen else { return Err(format!("{} {GONE}", element.label())) };
            if !finder::still_on_taskbar(&window.id, seen).await {
                return Err(format!("{} {GONE}", element.label()));
            }
            if !winctl::glide(x, y).await {
                return Err(if crate::takeover::stopped() { crate::takeover::STOPPED } else { winctl::HAND_ON_MOUSE }.into());
            }
            if !winctl::is_taskbar(x, y) {
                return Err(format!("{} is covered by a window", element.label()));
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
            return Err(format!("{} is out of view; scroll to it first", element.label()));
        };
        // The app does not tell when something seen has moved or gone. If every
        // point there is as it was, it needs not be read again.
        let shot = self.screen.lock().unwrap().shot.clone();
        let arriving = finder::picture(&window.id).await;
        let same = match (&shot, &arriving) {
            (Some(shot), Some(now)) => now.same_in(shot, (x, y), element.seen.as_ref().map(|s| s.area)),
            _ => element.seen.is_none(),
        };
        let there = match &element.seen {
            Some(seen) => same || finder::still_there(&window.id, seen).await,
            None => same,
        };
        if !there {
            return Err(format!("{} {GONE}", element.label()));
        }
        // First only there: a button lights up when the mouse comes, and that
        // is no answer to the click.
        if !winctl::glide(x, y).await {
            return Err(if crate::takeover::stopped() { crate::takeover::STOPPED } else { winctl::HAND_ON_MOUSE }.into());
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
        let clicked = element.seen.as_ref().map_or((x - 30, y - 12, 60, 24), |s| s.area);
        self.note_before(window, Some(clicked)).await;
        // The page may have changed while the mouse was on its way.
        let now = self.before.lock().unwrap().as_ref().map(|b| b.shot.clone());
        let same = matches!((&arriving, &now), (Some(then), Some(now)) if now.same_in(then, (x, y), Some(clicked)));
        if let Some(seen) = &element.seen
            && !same
            && !finder::still_there(&window.id, seen).await
        {
            // An icon that lights up under the mouse can look like another.
            let calm = matches!((&arriving, &now), (Some(then), Some(now)) if now.differs_beyond(then, Some(clicked)) <= 1);
            if seen.kind != Kind::Icon || !calm {
                return Err(format!("{} {GONE}", element.label()));
            }
        }
        winctl::click(x, y, how).await
    }

    /// Keeps how the window looks right before something is done in it.
    async fn note_before(&self, window: &Window, clicked: Option<finder::Area>) {
        let shot = finder::picture(&window.id).await;
        *self.before.lock().unwrap() = shot.map(|shot| Before { window: window.id.clone(), shot, clicked });
    }

    /// Waits until the last click or key has been answered.
    async fn answered(&self, window: &Window, pressed: bool) -> Answer {
        self.answered_in(window, pressed, None).await
    }

    /// `soon` is how long a first sign of an answer is awaited, if known.
    async fn answered_in(&self, window: &Window, pressed: bool, soon: Option<Duration>) -> Answer {
        let before = self.before.lock().unwrap().take().filter(|b| b.window == window.id);
        let Some(Before { window: id, shot, clicked }) = before else {
            finder::settle(&window.id, Duration::from_millis(900)).await;
            return Answer::Changed;
        };
        // A page asks its server first.
        let (first, still) = match (pressed, is_browser(window)) {
            (false, _) => (150, 90),
            (true, true) => (900, 260),
            (true, false) => (650, 120),
        };
        finder::answered(&id, shot, clicked, soon.unwrap_or(Duration::from_millis(first)), Duration::from_millis(still)).await
    }

    /// Takes a new screenshot after a step, of the window that is there now.
    /// None if there is none any more.
    async fn look_again(&self, desktop: &Desktop, window: &Window, before: &[Window]) -> Result<Option<Window>, String> {
        let now = desktop.windows().await?;
        let Some(new) = self.after(window, before, &now) else { return Ok(None) };
        let field = std::mem::take(&mut self.screen.lock().unwrap().field);
        self.see(desktop, Some(new.clone()), "").await?;
        self.screen.lock().unwrap().field = field;
        Ok(Some(new))
    }

    /// Rests the mouse on an icon and reads the tip that comes up. Its name is
    /// kept, so the icon is known from then on.
    async fn learn(&self, vision: &crate::vision::Vision, window: &Window, n: usize) -> Option<String> {
        let element = self.element(n).ok()?;
        let (x, y) = element.middle.filter(|at| within(window, *at) || element.on_taskbar())?;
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
                if let Some(seen) = &element.seen {
                    self.names.learn(if element.on_taskbar() { TASKBAR } else { &window.app }, &name, &seen.look);
                }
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
        if let Line::FillIn(name, text) = line {
            return self.field(&name).map(|n| Line::TypeIn(n, text));
        }
        // "fill #12": the name beside a box, or the box with something in it.
        if let Line::TypeIn(n, text) = line {
            let mut screen = self.screen.lock().unwrap();
            let beside = screen.elements.get(n - 1).filter(|e| e.role != "field" && !e.on_taskbar()).and_then(|e| Some((e.name.clone(), e.seen.as_ref()?.area)));
            let found = beside.and_then(|(name, area)| Some((name, screen.shot.as_ref()?.field(area)?)));
            return Ok(Line::TypeIn(found.map_or(n, |(name, area)| screen.add_field(&name, area)), text));
        }
        let Line::Named(number, name) = line else { return Ok(line) };
        let screen = self.screen.lock().unwrap();
        let in_bar = |e: &Element| e.middle.is_some_and(|m| m.1 < screen.page);
        // What is on the page comes before the browser's own bar.
        if number.is_none() && screen.elements.iter().any(in_bar) {
            let page: Vec<Element> = screen.elements.iter().map(|e| if in_bar(e) { Element { name: String::new(), seen: None, ..e.clone() } } else { e.clone() }).collect();
            let found = find_named(&page, None, &name);
            if let Ok(n) = found {
                return Ok(Line::Press(n));
            }
            if let Ok(n) = find_named(&screen.elements, None, &name)
                && screen.elements[n - 1].role == "icon"
            {
                return Err(format!("\"{name}\" is not on the page, only a button of the browser itself; use a name from the page, or press #{n} if the browser's is meant"));
            }
        }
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

    /// The number of the box to write in that belongs to this name.
    fn field(&self, name: &str) -> Result<usize, String> {
        let mut screen = self.screen.lock().unwrap();
        // Of several with this name, the one with a box is the field.
        let mut named: Vec<usize> = (1..=screen.elements.len())
            .filter(|n| Some(&screen.elements[n - 1]).is_some_and(|e| !e.is_guess() && !e.on_taskbar() && e.middle.is_some_and(|m| m.1 >= screen.page) && (called(&e.name, name) || misread(e, name))))
            .collect();
        if named.is_empty() {
            named.extend(find_named(&screen.elements, None, name).ok().filter(|n| !screen.elements[n - 1].on_taskbar()));
        }
        if named.is_empty() {
            return Err(format!("nothing here is called \"{name}\"; use a name from the list below"));
        }
        let mut boxes: Vec<(usize, finder::Area)> = Vec::new();
        for n in named {
            // A hint is where one writes.
            let hint = screen.elements[n - 1].role == "text" && is_hint(&screen.elements[n - 1].name);
            let found = screen.elements[n - 1].seen.as_ref().and_then(|t| {
                let shot = screen.shot.as_ref()?;
                // Beside the text such a box can have a button of its own.
                if hint || shot.hint_box(t.area).is_some() { Some(t.area) } else { shot.field(t.area) }
            });
            // Two names can stand by one and the same box.
            if let Some(area) = found.filter(|a| !boxes.iter().any(|(_, b)| finder::inside(*a, *b) > 0.6 || finder::inside(*b, *a) > 0.6)) {
                boxes.push((n, area));
            }
        }
        // A form begins with what matters most; the same name comes again in
        // smaller parts below, such as the title of a comment.
        match boxes.iter().min_by_key(|(_, area)| area.1) {
            Some((_, area)) => Ok(screen.add_field(name.trim(), *area)),
            None => Err(format!("there is no box to write in by \"{name}\"; press where the text belongs, then use type \"text\"")),
        }
    }

    /// Whether a line may be done; asks the user where that is needed.
    async fn permit(&self, app: &App, session: &str, line: &Line, window: &Window) -> Result<(), String> {
        let (verdict, shown) = self.verdict(line, &place(window))?;
        if app.approvals.refused(session) && matches!(line, Line::Keys(keys) if gate::presses_focus(keys)) {
            return Err("the user said no; stop and tell them what was left undone".into());
        }
        match verdict {
            Verdict::Refuse(why) => Err(format!("refused: {why}")),
            Verdict::IfTold(what) if !app.approvals.told(session, what) => Err(what.untold()),
            Verdict::Ask(why) => {
                let card = json!({"command": format!("{shown}\nin {}", window.title)});
                match app.approvals.ask_to_act(session, ACT, &card, why).await {
                    true => Ok(()),
                    false => Err("the user said no to this; do not try another way around it".into()),
                }
            }
            Verdict::IfTold(_) | Verdict::Allow => Ok(()),
        }
    }

    fn verdict(&self, line: &Line, here: &Place) -> Result<(Verdict, String), String> {
        let field = self.screen.lock().unwrap().field.clone();
        Ok(match line {
            Line::Named(_, name) | Line::FillIn(name, _) => return Err(format!("\"{name}\" has not been looked up")),
            Line::Press(n) => {
                let element = self.element(*n)?;
                (Verdict::Allow, format!("press {}", element.label()))
            }
            Line::TypeIn(n, text) => {
                let element = self.element(*n)?;
                if element.is_button() {
                    return Ok((Verdict::Allow, format!("press {}", element.label())));
                }
                let verdict = gate::write(here, &element.name);
                (verdict, format!("type into {}: {text}", element.label()))
            }
            Line::Type(text) => (gate::write(here, &field), format!("type: {text}")),
            Line::Keys(keys) => {
                let mut verdict = gate::keys(here, keys);
                // Enter presses the main button of a page. A button's words are few.
                if verdict == Verdict::Allow && keys.to_lowercase().split('+').any(|k| ["enter", "return"].contains(&k.trim())) {
                    let screen = self.screen.lock().unwrap();
                    let buttons: Vec<&str> = screen.elements.iter().map(|e| e.name.as_str()).filter(|n| n.split_whitespace().count() <= 3).collect();
                    verdict = gate::enter_on_page(&field, &buttons.join(" | "));
                }
                (verdict, format!("press {keys}"))
            }
            Line::Point(_) | Line::Scroll(_) | Line::Window(_) | Line::Wait(_) => (Verdict::Allow, String::new()),
        })
    }

    async fn run_line(&self, desktop: &Desktop, line: &Line, window: &Window) -> Result<(), String> {
        match line {
            Line::Named(_, name) | Line::FillIn(name, _) => Err(format!("\"{name}\" has not been looked up")),
            Line::Press(n) => {
                let element = self.element(*n)?;
                self.press(desktop, window, &element, Click::Left).await?;
                // What is typed next goes there.
                self.screen.lock().unwrap().field = element.name.clone();
                Ok(())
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
                let area = self.screen.lock().unwrap().writes.filter(|_| element.role == "field");
                let empty = finder::picture(&window.id).await;
                for again in [false, true] {
                    let mut target = element.clone();
                    // Something small can lie over the box where it was clicked.
                    if let (true, Some((x, y, w, h))) = (again, area) {
                        target.middle = Some((x + w * 2 / 3, y + (h / 2).min(24)));
                    }
                    self.press(desktop, window, &target, Click::Left).await?;
                    self.screen.lock().unwrap().field = element.name.clone();
                    self.may_type(desktop, window).await?;
                    tokio::time::sleep(Duration::from_millis(60)).await;
                    let clicked = finder::picture(&window.id).await;
                    // What is in a box of one line already is replaced. In a
                    // large one the text comes after what is there.
                    if element.role == "field" {
                        let longer = area.is_some_and(|a| is_written_on(&self.screen.lock().unwrap().elements, a, winctl::scale(&window.id)));
                        winctl::run(&json!({"action": "press_keys", "keys": if longer { "ctrl+end" } else { "ctrl+a" }})).await?;
                    }
                    winctl::run(&json!({"action": "type_text", "text": text})).await?;
                    // A hint has the size of its text only; what is typed starts there too.
                    let (Some(area), Some(empty), Some(clicked)) = (area, &empty, &clicked) else { return Ok(()) };
                    if arrived(window, area, empty, clicked, text).await {
                        return Ok(());
                    }
                }
                Err(format!("the text did not appear in the box by \"{}\"; look where the box is, press it, then use type \"text\"", element.name))
            }
            Line::Type(text) => {
                winctl::raise(&window.id).await?;
                self.note_before(window, None).await;
                winctl::run(&json!({"action": "type_text", "text": text})).await.map(|_| ())
            }
            Line::Keys(keys) => {
                if !is_global_key(keys) && !window.id.is_empty() {
                    winctl::raise(&window.id).await?;
                }
                self.note_before(window, None).await;
                winctl::run(&json!({"action": "press_keys", "keys": keys})).await.map(|_| ())
            }
            Line::Scroll(amount) => {
                winctl::raise(&window.id).await?;
                let (x, y) = window.middle();
                self.note_before(window, None).await;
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
            Line::Named(_, name) | Line::FillIn(name, _) => Some(name.clone()),
            Line::Press(_) | Line::Point(_) | Line::TypeIn(..) => None,
            Line::Type(_) | Line::Keys(_) => {
                // They go to a window of the app that the last line opened.
                finder::settle(&window.id, Duration::from_millis(700)).await;
                let now = desktop.windows().await?;
                if let Some(new) = self.after(window, before, &now).filter(|w| w.id != window.id) {
                    *window = new;
                    self.see(desktop, Some(window.clone()), "").await?;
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
                    Line::FillIn(name, _) => screen.elements.iter().position(|e| called(&e.name, name)).map(|at| at + 1),
                    Line::Press(n) | Line::Point(n) | Line::TypeIn(n, _) => Some(*n),
                    _ => None,
                };
                (n.and_then(|n| screen.elements.get(n - 1)).and_then(|e| e.middle), screen.shot.clone())
            };
            // The taskbar stays; the click itself checks it.
            if self.screen.lock().unwrap().elements.iter().any(|e| e.on_taskbar() && at.is_some() && e.middle == at) {
                return Ok(());
            }
            if let (Some(at), Some(shot)) = (at, shot)
                && finder::unchanged(&window.id, &shot, at).await
            {
                return Ok(());
            }
            let Some(name) = &wanted else { return Err(OLD.into()) };
            if started.elapsed() >= COMES_UP {
                // Perhaps further down. If not, the line says what is there instead.
                return self.bring(desktop, window, name).await;
            }
            finder::settle(&window.id, Duration::from_millis(700)).await;
            let now = desktop.windows().await?;
            // A menu or dialog of the app is a window of its own.
            *window = self.after(window, before, &now).ok_or("that window is closed now")?;
            self.see(desktop, Some(window.clone()), "").await?;
            *renewed = true;
            if self.shows(name) {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }

    /// Whether something with this name is in view.
    fn shows(&self, name: &str) -> bool {
        let screen = self.screen.lock().unwrap();
        screen.elements.iter().any(|e| called(&e.name, name)) || find_named(&screen.elements, None, name).is_ok()
    }

    /// Looks for a name further down on a web page, then further up. If it is
    /// nowhere, the page is left as it was.
    async fn bring(&self, desktop: &Desktop, window: &Window, name: &str) -> Result<(), String> {
        // "Enter" is a key; nothing to look for.
        if !is_browser(window) || self.shows(name) || (name.trim().len() > 1 && keys_of(name).is_some()) {
            return Ok(());
        }
        let mut place = 0;
        for way in [1, -1] {
            // Back first to where the user was.
            if place != 0 {
                self.run_line(desktop, &Line::Scroll(-place), window).await?;
                place = 0;
            }
            for _ in 0..FAR {
                if crate::takeover::stopped() {
                    return Err(crate::takeover::STOPPED.into());
                }
                self.may_type(desktop, window).await?;
                let before = self.screen.lock().unwrap().shot.clone();
                self.run_line(desktop, &Line::Scroll(way * 6), window).await?;
                finder::settle(&window.id, Duration::from_millis(700)).await;
                self.see(desktop, Some(window.clone()), "").await?;
                if self.shows(name) {
                    return Ok(());
                }
                // The end of the page.
                let now = self.screen.lock().unwrap().shot.clone();
                if let (Some(a), Some(b)) = (before, now) && a.differs(&b) <= 2 {
                    break;
                }
                place += way * 6;
            }
        }
        if place != 0 {
            self.run_line(desktop, &Line::Scroll(-place), window).await?;
            finder::settle(&window.id, Duration::from_millis(700)).await;
            self.see(desktop, Some(window.clone()), "").await?;
        }
        Ok(())
    }

    /// Forgets what was seen, so that the next act looks for itself.
    pub fn fresh(&self) {
        *self.screen.lock().unwrap() = Screen::default();
    }

    pub fn begin_notes(&self, session: &str) {
        self.notes.lock().unwrap().insert(session.to_string(), Notes::default());
    }

    pub fn take_notes(&self, session: &str) -> Notes {
        self.notes.lock().unwrap().remove(session).unwrap_or_default()
    }

    fn noted(&self, session: &str, with: impl FnOnce(&mut Notes)) {
        if let Some(notes) = self.notes.lock().unwrap().get_mut(session) {
            with(notes);
        }
    }

    /// A line in words that mean the same next time, not with numbers. None if
    /// what it uses has no name.
    fn lasting(&self, line: &Line, text: &str) -> Option<String> {
        let screen = self.screen.lock().unwrap();
        let named = |n: usize| {
            let element = screen.elements.get(n - 1).filter(|e| !e.name.trim().is_empty())?;
            find_named(&screen.elements, None, &element.name).ok().map(|_| format!("press {}", quoted(&element.name)))
        };
        match line {
            Line::Press(n) => named(*n),
            Line::TypeIn(n, _) if screen.elements.get(n - 1).is_some_and(Element::is_button) => named(*n),
            Line::TypeIn(n, text) => {
                let element = screen.elements.get(n - 1).filter(|e| e.role == "field")?;
                Some(format!("fill {} {}", quoted(&element.name), quoted(text)))
            }
            _ => Some(text.trim().to_string()),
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
        // By its name a thing is found on the new page as well, if it is there.
        let by_name = matches!(parse(&commands[0]), Ok(Line::Named(None, _) | Line::FillIn(..)));
        if is_browser(&window) && seen != window.title && (seen.is_empty() || by_name) {
            self.look_at(&app.desktop, Some(window.clone()), "").await?;
        } else if is_browser(&window) && seen != window.title {
            return Err(format!("the window shows something else now (\"{}\"); look again before acting", window.title));
        }
        let mut done: Vec<String> = Vec::new();
        let mut renewed = false;
        for (at, text) in commands.iter().take(MAX_LINES).enumerate() {
            // How to do this line again, if it works.
            let mut lasting = None;
            let mut on_bar = false;
            let result = async {
                if crate::takeover::stopped() {
                    return Err(crate::takeover::STOPPED.to_string());
                }
                // What to tell the user is no step.
                if text.trim_start().starts_with("say ") {
                    return Ok(" (nothing to do)".to_string());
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
                let number = if let Line::Press(n) = &line { Some(format!("#{n}")) } else { None };
                if let Some(name) = name.as_ref().or(number.as_ref()).filter(|n| self.dead.lock().unwrap().contains(&letters(n))) {
                    return Err(format!("not clicked: \"{name}\" was clicked on this same screen before and it does nothing. {}", self.instead(name)));
                }
                let again = match &line {
                    Line::Named(_, name) => Some(Line::Named(None, name.clone())),
                    Line::FillIn(..) => Some(line.clone()),
                    _ => None,
                };
                if let (0, Line::Named(None, name) | Line::FillIn(name, _)) = (at, &line) {
                    self.bring(&app.desktop, &window, name).await?;
                }
                let line = self.resolve(line)?;
                on_bar = matches!(line, Line::Press(n) if self.element(n).is_ok_and(|e| e.on_taskbar()));
                let mut said = String::new();
                if let Line::Press(n) | Line::Point(n) = line
                    && let unknown = self.element(n)?
                    && unknown.is_unknown()
                {
                    self.may_type(&app.desktop, &window).await?;
                    let pressed = matches!(line, Line::Press(_));
                    let ticks = beside(&self.screen.lock().unwrap().elements, &unknown).is_some();
                    said = match (self.learn(&app.vision, &window, n).await, &name) {
                        (Some(is), Some(meant)) if pressed && !alike(&is, meant) => {
                            return Err(format!("this icon is \"{is}\", not \"{meant}\", so it was not pressed"));
                        }
                        (Some(is), _) => format!(" (this icon is \"{is}\")"),
                        (None, None) if pressed && ticks => String::new(),
                        // A guess would press anything.
                        (None, None) if pressed => {
                            return Err(format!("no tip came up, so nobody knows what this icon does and it was not pressed. Use something with a \
                                name, or keys such as ctrl+w. If its picture leaves no doubt, say what it is: press #{n} \"Name\""));
                        }
                        (None, _) => " (no tip came up, so its name is still not known)".into(),
                    };
                }
                self.permit(app, session, &line, &window).await?;
                let media = matches!(&line, Line::Keys(keys) if is_global_key(keys));
                if matches!(line, Line::Type(_) | Line::Keys(_) | Line::Scroll(_)) && !media {
                    self.may_type(&app.desktop, &window).await?;
                }
                if !matches!(line, Line::Point(_)) {
                    // Store apps share one program; the title has the name.
                    let exe = if window.app == "ApplicationFrameHost.exe" { &window.title } else { &window.app };
                    lasting = Some((exe.clone(), self.lasting(&line, text)));
                }
                let done = self.run_line(&app.desktop, &line, &window).await;
                // The window or the thing in it has moved: look, and once more.
                if let (Err(why), Some(again)) = (&done, &again)
                    && (why.starts_with(MOVED) || why.ends_with(GONE))
                {
                    let now = app.desktop.windows().await?;
                    window = self.after(&window, &windows, &now).ok_or("that window is closed now")?;
                    self.see(&app.desktop, Some(window.clone()), "").await?;
                    renewed = true;
                    let line = self.resolve(again.clone())?;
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
                Ok(said) => {
                    done.push(format!("done: {text}{said}"));
                    if let Some((exe, line)) = lasting {
                        self.noted(session, |notes| match (line, notes.steps.last_mut()) {
                            (None, _) => notes.unnamed = true,
                            (Some(line), Some(Step::Act { app, commands })) if *app == exe => commands.push(line),
                            (Some(line), _) => notes.steps.push(Step::Act { app: exe, commands: vec![line] }),
                        });
                    }
                }
                Err(why) => {
                    done.push(format!("FAILED: {text}: {why}"));
                    self.noted(session, |notes| notes.failed += 1);
                    break;
                }
            }
            // The next line is for what is there after this one: wait for the
            // answer and look again, however fast the lines come.
            let last = at + 1 >= commands.len().min(MAX_LINES);
            let line = parse(text).ok();
            let pressed = !matches!(line, Some(Line::Type(_) | Line::TypeIn(..) | Line::FillIn(..)));
            if matches!(line, None | Some(Line::Point(_) | Line::Wait(_))) {
                continue;
            }
            // The taskbar brings another window up, or puts this one away.
            if on_bar {
                self.dead.lock().unwrap().clear();
                tokio::time::sleep(Duration::from_millis(900)).await;
                let now = app.desktop.windows().await?;
                let Some(new) = self.current(&now) else { break };
                window = new;
                here = place(&window);
                renewed = true;
                self.see(&app.desktop, Some(window.clone()), "").await?;
                continue;
            }
            let mut answer = self.answered(&window, pressed).await;
            let next = commands.get(at + 1).filter(|_| !last).and_then(|next| parse(next).ok());
            // A click in a box to write in shows nothing but a caret.
            let writes = matches!(next, Some(Line::Type(_) | Line::Keys(_)));
            let name = match &line {
                Some(Line::Named(_, name)) if !writes => Some(name.clone()),
                Some(Line::Press(n)) if !writes => Some(format!("#{n}")),
                _ => None,
            };
            if answer != Answer::Nothing {
                self.dead.lock().unwrap().clear();
            }
            if last && (answer != Answer::Nothing || name.is_none()) {
                continue;
            }
            let Some(new) = self.look_again(&app.desktop, &window, &windows).await? else { continue };
            let mut moved_on = new.id != window.id || new.title != window.title;
            window = new;
            here = place(&window);
            renewed = true;
            let Some(name) = name.filter(|_| answer == Answer::Nothing && !moved_on) else { continue };
            // Nothing happened: the click may not have arrived. Once more, at
            // the place it has now.
            if may_repeat(&name) && !crate::takeover::stopped()
                && let Ok(line) = self.resolve(Line::Named(None, name.clone()))
                && let Line::Press(n) = line
                && !self.element(n)?.is_unknown()
                && matches!(self.verdict(&line, &here)?.0, Verdict::Allow)
                && self.run_line(&app.desktop, &line, &window).await.is_ok()
            {
                answer = self.answered(&window, true).await;
                if let Some(new) = self.look_again(&app.desktop, &window, &windows).await? {
                    moved_on = new.id != window.id || new.title != window.title;
                    window = new;
                    here = place(&window);
                }
            }
            if answer != Answer::Nothing || moved_on {
                continue;
            }
            self.dead.lock().unwrap().push(letters(&name));
            // Nothing to do again when the task is repeated.
            self.noted(session, |notes| if let Some(Step::Act { commands, .. }) = notes.steps.last_mut() {
                commands.pop();
            });
            if let Some(said) = done.last_mut() {
                said.push_str(&format!(" (nothing on the screen changed after it). {}", self.instead(&name)));
            }
            // It may have been chosen already. Then what comes next is there.
            let goes_on = match &next {
                Some(Line::Named(_, next) | Line::FillIn(next, _)) => may_repeat(&name) && self.shows(next),
                _ => last,
            };
            if !goes_on {
                done.push(format!("FAILED: stopped after \"{name}\": nothing changed on the screen, so the steps after it were not done"));
                self.noted(session, |notes| notes.failed += 1);
                break;
            }
        }
        if commands.len() > MAX_LINES {
            done.push(format!("Only the first {MAX_LINES} lines were run."));
        }
        finder::settle(&window.id, Duration::from_millis(500)).await;
        let after = app.desktop.windows().await.ok().and_then(|now| self.after(&window, &windows, &now));
        let Some(after) = after else { return Ok(format!("{}\n\nThat window is closed now.", done.join("\n"))) };
        let now = self.look_at(&app.desktop, Some(after), "").await.unwrap_or_else(|e| format!("The screen could not be read: {e}"));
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
                self.act(app, session, &text("app"), &lines(args)).await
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
                self.noted(session, |notes| notes.steps.push(Step::Open { open: what.clone() }));
                let seen = self.look_at(&app.desktop, now.or(Some(window.clone())), "").await.unwrap_or_default();
                Ok(format!("Opened {}. In front: {}\n\n{seen}", target.name(), window.title))
            }
        }
    }

    /// Lets what the last step opened get ready for the next one.
    pub async fn ready(&self) {
        let window = self.screen.lock().unwrap().window.clone();
        if let Some(window) = window {
            self.answered(&window, true).await;
        }
    }

    async fn mouse_to(&self, (x, y): (i32, i32)) -> Result<String, String> {
        let _hands = self.hands.lock().await;
        winctl::glide(x, y).await.then(|| "Moved the mouse.".to_string()).ok_or_else(|| winctl::HAND_ON_MOUSE.into())
    }

    /// Finds what the user named aloud. None if nothing fits for sure, then a
    /// model may work out what is meant; an error asks which one of several.
    async fn spoken(&self, window: &Window, what: &str) -> Option<Result<Element, String>> {
        // Ultron's own window may lie over it; it can be read all the same.
        let edges = winctl::state(&window.id).map(|(_, edges)| edges);
        let (mut things, shot) = finder::see(&window.id).await.ok()?;
        self.name_icons(window, &mut things);
        self.name_later(&window.app, &things, &shot);
        things.retain(|t| !t.name.is_empty());
        let mut elements = seen_as(things);
        let mut found = meant(&elements, window, what);
        // Perhaps it is in small print.
        if found.is_none() {
            elements.extend(seen_as(finder::see_closely(&shot).await));
            found = meant(&elements, window, what);
        }
        if found.is_none() {
            let bar = self.taskbar_of(finder::see_taskbar(&window.id).await, false).into_iter().filter(|e| !e.name.is_empty()).collect::<Vec<_>>();
            found = meant(&bar, window, what);
            elements = bar;
        }
        self.told_which(window, elements, Some(shot), edges, found?)
    }

    fn told_which(&self, window: &Window, mut elements: Vec<Element>, shot: Option<finder::Shot>, edges: Option<[i32; 4]>, found: Meant) -> Option<Result<Element, String>> {
        *self.screen.lock().unwrap() = Screen { window: Some(window.clone()), page: i32::MIN, writes: None, elements: elements.clone(), field: String::new(), shot, bar: None, edges };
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
        match self.spoken(now, what).await {
            Some(Ok(again)) if letters(&again.name) == letters(&element.name) => self.press(desktop, now, &again, how).await,
            _ => first,
        }
    }

    /// Clicks something that has just this name, one or several of it: "edit"
    /// for Edit, "report" for Reports. None if there is no such thing or more
    /// than one, or if a click on it could not be taken back.
    async fn click_if_there(&self, desktop: &Desktop, window: &Window, what: &str) -> Option<(&'static str, Value, Result<String, String>)> {
        let (mut things, shot) = finder::see(&window.id).await.ok()?;
        self.name_icons(window, &mut things);
        things.retain(|t| !t.name.is_empty() && !t.name.ends_with('?'));
        let edges = winctl::state(&window.id).map(|(_, edges)| edges);
        let elements = seen_as(things);
        let Some(Meant::One(at, exact)) = meant(&elements, window, what) else { return None };
        if !exact || !may_repeat(&elements[at].name) {
            return None;
        }
        let element = self.told_which(window, elements, Some(shot), edges, Meant::One(at, exact))?.ok()?;
        let args = json!({"commands": [format!("press \"{}\"", element.name)]});
        let result = self.press_spoken(desktop, window, element.clone(), what, Click::Left).await;
        Some((ACT, args, result.map(|()| format!("Clicked \"{}\".", element.name))))
    }

    /// Do a plain request without a model. None means the model should have
    /// it after all; otherwise the tool call to show, and what to say.
    pub async fn instant(&self, app: &App, intent: Intent) -> Option<(&'static str, Value, Result<String, String>)> {
        let elsewhere = matches!(intent, Intent::Open(_) | Intent::Search { .. });
        if !app.desktop.available() || (elsewhere && crate::desktop::only().is_some()) {
            return None;
        }
        let desktop = &app.desktop;
        let opened = |target: &Target, window: Option<Window>| match window {
            Some(_) => Ok(format!("Opened {}.", target.name())),
            None => Err(format!("I asked Windows to open {}, but its window has not come up.", target.name())),
        };
        match intent {
            Intent::Named(what) => {
                let _hands = self.hands.lock().await;
                let window = self.current(&desktop.windows().await.ok()?)?;
                self.click_if_there(desktop, &window, &what).await
            }
            Intent::Open(what) => {
                // "Open reports", "go to requirements": something on the screen,
                // unless an app goes by that name.
                if !self.opener.is_called(&what) {
                    let _hands = self.hands.lock().await;
                    if let Some(window) = self.current(&desktop.windows().await.ok()?)
                        && let Some(done) = self.click_if_there(desktop, &window, &what).await
                    {
                        return Some(done);
                    }
                }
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
                let element = match self.spoken(&window, &what).await? {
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
                        // The result is the largest print there.
                        let is_number = |t: &Thing| t.name.chars().any(|c| c.is_ascii_digit()) && t.name.chars().all(|c| c.is_ascii_digit() || " .,-".contains(c));
                        let shown = finder::see(&window.id).await.ok().and_then(|(things, _)| things.into_iter().filter(is_number).max_by_key(|t| t.area.3)).map(|t| t.name);
                        Ok(shown.map_or("Typed it.".into(), |shown| format!("The calculator shows {shown}.")))
                    }
                    Err(why) => Err(why),
                };
                Some((ACT, args, result))
            }
            Intent::Click { how, what } => {
                let _hands = self.hands.lock().await;
                let window = self.current(&desktop.windows().await.ok()?).or_else(desktop_window)?;
                let found = self.spoken(&window, &what).await;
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
        let key = |name: &str| Element { role: "button".into(), name: name.into(), middle: None, seen: None };
        assert!(key("Seven").takes("7").is_ok() && key("OK").takes("ok").is_ok());
        assert!(key("Five").takes("7").unwrap_err().contains("button \"Five\""));
        assert!(key("Send").takes("hello").is_err() && key("Clear").takes("12").is_err());
    }

    #[test]
    fn finds_controls_by_name() {
        let e = |role: &str, name: &str| Element { role: role.into(), name: name.into(), middle: None, seen: None };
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
        let e = |role: &str, name: &str, x, y| Element { role: role.into(), name: name.into(), middle: Some((x, y)), seen: None };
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

    fn text(name: &str, x: i32, y: i32) -> Element {
        seen_as([Thing { kind: Kind::Text, name: name.into(), area: (x, y, 60, 14), look: Vec::new() }]).remove(0)
    }

    #[test]
    fn a_way_is_kept_in_words() {
        let pilot = Pilot::default();
        pilot.screen.lock().unwrap().elements = vec![text("Save", 10, 10), Element { role: "field".into(), name: "Title".into(), middle: Some((5, 5)), seen: None }];
        assert_eq!(pilot.lasting(&Line::TypeIn(2, "a \"b\"".into()), "").unwrap(), r#"fill "Title" "a \"b\"""#);
        assert_eq!(pilot.lasting(&Line::Press(1), "press #1").unwrap(), "press \"Save\"");
        assert_eq!(typed(r#"fill "Title" "milk""#).as_deref(), Some("milk"));
        assert_eq!(parse("type \"hello there\"").unwrap(), Line::Type("hello there".into()));
        assert!(pilot.resolve(Line::FillIn("Owner".into(), "x".into())).unwrap_err().contains("Owner"));
    }

    #[test]
    fn one_word_is_the_menu_item_before_a_title() {
        let window = Window { bounds: [0.0, 0.0, 1900.0, 1000.0], ..Window::default() };
        let all: Vec<Element> = ["Software Requirement Specification (Design)", "Requirements", "Risk Specification (Risks)", "Risks", "Access and edit existing content:", "Documents & Pages"]
            .iter().enumerate()
            .map(|(at, name)| Element { role: "text".into(), name: name.to_string(), middle: Some((200, 60 + 50 * at as i32)), seen: None })
            .collect();
        for (said, at) in [("requirement", 1), ("risk", 3), ("documents and pages", 5)] {
            assert_eq!(meant(&all, &window, said), Some(Meant::One(at, true)), "{said}");
        }
        assert_eq!(meant(&all, &window, "edit"), None);
    }

    #[test]
    fn knows_a_hint_and_a_box_to_tick() {
        assert!(["What needs to be done?", "Search", "Search...", "Type here", "Enter your name..."].iter().all(|t| is_hint(t)));
        assert!(!["Title", "0 items left!", "Search results", "Add a comment", "What is new"].iter().any(|t| is_hint(t)));
        let thing = |kind, name: &str, area| Thing { kind, name: name.into(), area, look: Vec::new() };
        let all = seen_as([thing(Kind::Icon, "", (880, 590, 30, 30)), thing(Kind::Text, "buy milk", (940, 592, 90, 24)), thing(Kind::Icon, "", (1640, 590, 20, 20))]);
        assert_eq!(beside(&all, &all[0]), Some("buy milk"));
        assert_eq!(beside(&all, &all[2]), None);
        assert!(is_busy("Loading...") && is_busy("Progress") && !is_busy("Progress report"));
        assert!(misread(&seen_as([thing(Kind::Text, "0K", (0, 0, 9, 9))])[0], "OK") && !misread(&seen_as([thing(Kind::Text, "10", (0, 0, 9, 9))])[0], "lo"));
        assert!(parse("type \"#28\"").is_err());
        assert_eq!(parse("fill \"#45\" \"door\""), Ok(Line::TypeIn(45, "door".into())));
        assert_eq!(parse("type \"#28 is late\""), Ok(Line::Type("#28 is late".into())));
    }

    #[test]
    fn knows_what_stands_under_a_heading() {
        let text = |name: &str, x, y| Thing { kind: Kind::Text, name: name.into(), area: (x, y, 90, 15), look: Vec::new() };
        let all = seen_as([text("Work Item", 343, 320), text("Document", 610, 320), text("System Requirement", 374, 360), text("Word Import", 642, 360),
            text("Release", 374, 465), text("Test Case", 374, 500), text("Cancel", 344, 820)]);
        assert_eq!(under(&all, 0), ["System Requirement", "Release", "Test Case"]);
        assert!(under(&all, 5).is_empty());
    }

    #[test]
    fn what_saves_or_sends_is_clicked_once() {
        for name in ["Work Items", "Documents & Pages", "Home", "Dashboard"] {
            assert!(may_repeat(name), "{name}");
        }
        for name in ["Save", "Save & Close", "Send now", "Delete all", "+ New", "Create...", "OK", "", "सहेजें"] {
            assert!(!may_repeat(name), "{name}");
        }
    }

    #[test]
    fn a_number_is_never_another_number() {
        let window = Window { bounds: [0.0, 0.0, 1000.0, 800.0], ..Window::default() };
        let all = [text("NAD-500", 10, 10), text("NAD-505", 10, 60), text("Relaase 24", 10, 110)];
        assert!(find_named(&all, None, "NAD-540").is_err());
        assert_eq!(meant(&all, &window, "NAD-540"), None);
        assert_eq!(find_named(&all, None, "NAD-505"), Ok(2));
        assert_eq!(find_named(&all, None, "Release 24"), Ok(3));
        assert!(find_named(&all, None, "Release 25").is_err());
    }

    #[test]
    fn a_guess_gives_way_to_what_is_written() {
        let window = Window { bounds: [0.0, 0.0, 1000.0, 800.0], ..Window::default() };
        let icon = |name: &str, x| Element { role: "icon".into(), ..text(name, x, 10) };
        let all = [icon("search?", 10), text("Search", 400, 10), icon("settings?", 600)];
        assert_eq!(meant(&all, &window, "search"), Some(Meant::One(1, true)));
        assert_eq!(find_named(&all, None, "Search"), Ok(2));
        assert_eq!(meant(&all, &window, "settings"), Some(Meant::One(2, true)));
        assert_eq!(find_named(&all, None, "settings"), Ok(3));
    }

    #[test]
    fn enter_does_not_pay_unless_told() {
        let pilot = Pilot::default();
        let enter = |names: &[&str], field: &str| {
            let mut screen = pilot.screen.lock().unwrap();
            screen.elements = names.iter().map(|n| text(n, 10, 100)).collect();
            screen.field = field.into();
            drop(screen);
            pilot.verdict(&Line::Keys("enter".into()), &Place { app: "brave.exe".into(), title: "Shop".into() }).unwrap().0
        };
        assert!(matches!(enter(&["Back", "Pay now"], "Name"), Verdict::IfTold(_)));
        assert_eq!(enter(&["Buy now"], "Search"), Verdict::Allow);
        assert_eq!(enter(&["Save", "Cancel"], "Title"), Verdict::Allow);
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
    fn a_page_with_text_is_not_a_box_to_fill_in() {
        let text = |name: &str, area| finder::Thing { kind: Kind::Text, name: name.into(), area, look: Vec::new() };
        let page = seen_as(vec![text("falcon quick", (680, 330, 240, 36)), text("Description", (100, 600, 90, 16)), text("Enter a description here", (110, 640, 160, 16))]);
        assert!(is_written_on(&page, (635, 268, 940, 264), 1.0), "a document");
        assert!(!is_written_on(&page, (100, 625, 600, 120), 1.0), "only a hint is in it");
        assert!(!is_written_on(&page, (635, 325, 500, 44), 1.0), "one line, which is replaced");
    }

    #[test]
    fn never_writes_a_password() {
        let pilot = Pilot::default();
        pilot.screen.lock().unwrap().elements = vec![text("Send money", 0, 0), text("Password", 0, 40), text("Title", 0, 80)];
        let here = Place { app: "chrome.exe".into(), title: "Bank".into() };
        let writes = |n| pilot.verdict(&Line::TypeIn(n, "x".into()), &here).unwrap().0;
        assert!(matches!(writes(2), Verdict::Refuse(_)));
        assert_eq!(writes(3), Verdict::Allow);
        // Pressed first, then typed.
        pilot.screen.lock().unwrap().field = "Password".into();
        assert!(matches!(pilot.verdict(&Line::Type("x".into()), &here).unwrap().0, Verdict::Refuse(_)));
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
    fn knows_whether_a_text_is_in_its_box() {
        // Other than typed: the hint is still there, as on a page marked as a whole.
        assert!(!is_in("What needs to be done?", "call mom") && !is_in("", "falcon"));
        assert!(is_in("cal1 mom", "call mom") && is_in("a very long text that goes", "A very long text that goes on and on"));
        assert!(is_in("goes on and on", "A very long text that goes on and on") && is_in("", "नमस्ते") && is_in("", "5") == is_in("x", "5"));
    }

    #[test]
    fn a_letter_misread_is_still_found() {
        let e = |name: &str, seen: bool| Element {
            role: "text".into(),
            name: name.into(),
            middle: Some((5, 5)),
            seen: seen.then(|| Thing { kind: Kind::Text, name: name.into(), area: (0, 0, 10, 10), look: Vec::new() }),
        };
        let pilot = Pilot::default();
        pilot.screen.lock().unwrap().elements = vec![e("Hiah Scores", true), e("Delefe", true), e("Savings", false), e("Delete all", true), e("Hame", true), e("VVork Iterns", true)];
        let press = |name: &str| pilot.resolve(Line::Named(None, name.into()));
        assert_eq!(press("High Scores"), Ok(Line::Press(1)));
        assert_eq!(press("Delete"), Ok(Line::Press(2)));
        assert_eq!(press("Home"), Ok(Line::Press(5)));
        assert_eq!(press("Work Items"), Ok(Line::Press(6)));
        assert!(press("Saving").is_err());
    }

    #[test]
    fn gives_a_number_only_where_a_name_is_not_enough() {
        let e = |role: &str, name: &str| Element { role: role.into(), name: name.into(), middle: None, seen: None };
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

    #[test]
    fn the_app_comes_before_the_taskbar() {
        let text = |name: &str, x, y| Thing { kind: Kind::Text, name: name.into(), area: (x, y, 80, 20), look: Vec::new() };
        let mut all = seen_as([text("Search", 40, 380), text("Edit", 900, 450), text("Edit", 900, 650)]);
        all.extend(on_taskbar([text("Search", 750, 1035), text("Microsoft Teams", 1180, 1035), text("Edit", 1300, 1035)]));
        assert_eq!(find_named(&all, None, "search"), Ok(1));
        assert_eq!(find_named(&all, None, "Microsoft Teams"), Ok(5));
        assert_eq!(find_named(&all, Some(4), "Search"), Ok(4));
        // Which of the two on the page, not the one below it.
        assert!(find_named(&all, None, "Edit").unwrap_err().starts_with("2 controls"));
        assert!(find_named(&all, None, "Save").is_err());
        // What is below a list is no part of it.
        assert!(under(&all, 1).is_empty());
    }

    /// What a spoken name finds in a picture of a window, with no window at all:
    /// Reads the taskbar as it is now, and nothing is touched:
    /// `cargo test live_taskbar -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn live_taskbar() {
        winctl::real_pixels();
        let windows = Desktop::new("tools/agent-desktop.exe".into()).windows().await.unwrap();
        let window = Pilot::default().current(&windows).unwrap();
        let start = std::time::Instant::now();
        let (all, bar) = tokio::join!(finder::see(&window.id), finder::see_taskbar(&window.id));
        println!("WINDOW {:?}, {} things, taskbar {:?}, in {:?}", window.bounds, all.unwrap().0.len(), winctl::taskbar(&window.id), start.elapsed());
        for thing in bar.unwrap().0 {
            println!("SEEN {:?} {:?} at {:?}, still there {}", thing.kind, thing.name, thing.middle(), finder::still_on_taskbar(&window.id, &thing).await);
        }
    }

    /// `PICTURE=screen.jpg NAMES="Save|gear" cargo test live_picture -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn live_picture() {
        let picture = image::open(std::env::var("PICTURE").unwrap()).unwrap().to_rgba8();
        let (width, height) = picture.dimensions();
        let frame = crate::vision::Frame { width, height, bgra: picture.pixels().flat_map(|p| [p[2], p[1], p[0], 255]).collect() };
        let window = Window { bounds: [0.0, 0.0, f64::from(width), f64::from(height)], ..Window::default() };
        let start = std::time::Instant::now();
        let mut things = finder::find(&frame).unwrap();
        println!("TIME read in {:?}, {} things", start.elapsed(), things.len());
        let shot = finder::Shot::of(frame);
        let names = finder::Names::new(PathBuf::new());
        let model = eyes::model().await;
        println!("MODEL {model:?}");
        let until = start + Duration::from_secs(50);
        for thing in things.iter_mut().filter(|t| std::env::var("QUICK").is_err() && t.kind == Kind::Icon && t.name.is_empty() && finder::like_icon(t.area)) {
            let Some(model) = model.as_ref().filter(|_| std::time::Instant::now() < until) else { break };
            let start = std::time::Instant::now();
            thing.name = eyes::name(model, &shot.picture(thing.area).unwrap()).await.map(|n| format!("{n}?")).unwrap_or_default();
            println!("ICON at {:?}: {} in {:?}", thing.middle(), thing.name, start.elapsed());
        }
        names.fill("", &mut things);
        let elements = seen_as(things);
        for said in std::env::var("NAMES").unwrap().split('|') {
            println!("SAID {said}: {}", match meant(&elements, &window, said) {
                Some(Meant::One(at, sure)) => format!("{} at {:?} sure {sure}", elements[at].label(), elements[at].middle.unwrap()),
                Some(Meant::Several(all)) => format!("asks which of {}", all.len()),
                None => "not found".into(),
            });
        }
        for e in elements.iter().filter(|_| std::env::var("ALL").is_ok()) {
            println!("SEEN {} {:?}", e.label(), e.seen.as_ref().map(|s| s.area));
        }
        let pilot = Pilot::new(PathBuf::new());
        *pilot.screen.lock().unwrap() = Screen { window: Some(window), shot: Some(shot), elements, ..Screen::default() };
        for name in std::env::var("FIELDS").unwrap_or_default().split('|') {
            let found = pilot.field(name);
            println!("SAID field {name}: {:?} {:?}", found.map(|n| pilot.element(n).unwrap().middle), pilot.screen.lock().unwrap().writes);
        }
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
            tokio::time::sleep(Duration::from_millis(150)).await;
            let start = std::time::Instant::now();
            // A line for `act`: >fill "Title" "text"
            if let Some(line) = said.strip_prefix('>') {
                pilot.fresh();
                pilot.see(&desktop, Some(window.clone()), "").await.unwrap();
                let step = parse(line).unwrap();
                if let Line::Named(_, name) | Line::FillIn(name, _) = &step {
                    pilot.bring(&desktop, &window, name).await.unwrap();
                }
                let step = pilot.resolve(step);
                let lasting = step.as_ref().ok().and_then(|s| pilot.lasting(s, line));
                let done = match step {
                    Ok(step) => pilot.run_line(&desktop, &step, &window).await,
                    Err(why) => Err(why),
                };
                println!("DID {line}: {done:?} in {:?}, kept as {lasting:?}", start.elapsed());
                continue;
            }
            let found = pilot.spoken(&window, said).await;
            let looked = start.elapsed();
            let done = match &found {
                Some(Ok(element)) if std::env::var("LOOK_ONLY").is_err() => pilot.press(&desktop, &window, element, Click::Left).await,
                _ => Ok(()),
            };
            println!("DID {said}: {done:?}, found in {looked:?}, all {:?}: {:?}", start.elapsed(), found.map(|f| f.map(|e| (e.label(), e.middle))));
        }
    }
}

//! Operating the PC: open, look, act. The way of working is Freefall's
//! (github.com/walidboulanouar/freefall, MIT): short command lines, controls
//! by number, a fresh look after every act, and a question only before what
//! cannot be undone (`gate`). Where Freefall reads screenshots this reads the
//! app's own controls, so any text model can use it.

use std::{sync::Mutex, time::Duration};

use serde_json::{Value, json};

use crate::{
    App, context,
    desktop::{Desktop, Window},
    gate::{self, Place, Verdict},
    instant::Intent,
    opener::{self, Opener, Target},
    winctl,
};

pub const OPEN: &str = "open";
pub const LOOK: &str = "look";
pub const ACT: &str = "act";

const MAX_LINES: usize = 10;
const MAX_ELEMENTS: usize = 150;
const MAX_LOOK: usize = 9_000;
/// Keys that mean the same whatever window is in front.
const MEDIA: [&str; 6] = ["volumeup", "volumedown", "mute", "playpause", "nexttrack", "prevtrack"];

#[derive(Clone, Debug)]
struct Element {
    handle: String,
    role: String,
    name: String,
    secret: bool,
    middle: Option<(i32, i32)>,
}

impl Element {
    fn label(&self) -> String {
        format!("{} \"{}\"", self.role, self.name)
    }
}

/// What was seen last: the `#numbers` of a look hold until the next one.
#[derive(Clone, Default)]
struct Screen {
    window: Option<Window>,
    elements: Vec<Element>,
    field: String,
}

pub struct Pilot {
    pub opener: Opener,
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
            "See what is on screen: the open windows, and the text and numbered controls (#1, #2 ...) of one of them. Without app it \
             reads the window in front. The numbers are for act and hold until the next look.",
            json!({"app": {"type": "string", "description": "Optional: an app name or part of a window title"},
                   "find": {"type": "string", "description": "Optional: only what contains this text"}}),
            &[],
        ),
        tool(
            ACT,
            "Use the app you looked at. Give one or more command lines, run in order:\n\
             press #N (click button, link, tab, menu item or box N)\n\
             type #N \"text\" (put text in field N)\n\
             type \"text\" (type where the cursor is)\n\
             press enter, press ctrl+s, press alt+left (keys)\n\
             scroll down 5, scroll up 5\n\
             window maximize|minimize|restore|close\n\
             wait 1000 (milliseconds)\n\
             It stops at the first line that fails and returns the screen as it is then, with new numbers. Send only the lines you \
             are sure of, then check the result.",
            json!({"commands": {"type": "array", "items": {"type": "string"}}}),
            &["commands"],
        ),
    ]
}

#[derive(Debug, PartialEq)]
enum Line {
    Press(usize),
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

fn parse(line: &str) -> Result<Line, String> {
    let line = line.trim().trim_end_matches(';');
    let (verb, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let rest = rest.trim();
    let number = |text: &str| text.trim_start_matches('#').trim_end_matches([',', ':']).parse::<usize>().ok().filter(|n| *n > 0);
    let bad = || format!("cannot read '{line}'; write lines like: press #3, type #4 \"text\", press ctrl+s, scroll down 5");
    match verb.to_lowercase().as_str() {
        "press" | "click" | "focus" | "select" | "toggle" | "tap" => match number(rest) {
            Some(n) if rest.starts_with('#') || verb != "press" => Ok(Line::Press(n)),
            _ => {
                let keys = rest.trim_matches('"').replace(" + ", "+").replace(' ', "+");
                winctl::parse_keys(&keys).map(|_| Line::Keys(keys)).map_err(|_| bad())
            }
        },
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
            elements.push(Element { handle: handle.into(), role: role.into(), name: name.into(), secret, middle: middle(&node["bounds"]) });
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

fn place(window: &Window) -> Place {
    Place { app: window.app.clone(), title: window.title.clone() }
}

impl Default for Pilot {
    fn default() -> Self {
        Self { opener: Opener::default(), screen: Mutex::default(), hands: tokio::sync::Mutex::new(()) }
    }
}

impl Pilot {
    /// The window to use when none is named: the one in front or, if that is
    /// Ultron itself, the one behind it.
    fn current(&self, windows: &[Window]) -> Option<Window> {
        let usable = |w: &&Window| !place(w).is_ultron() && !w.minimized;
        let last = self.screen.lock().unwrap().window.clone();
        windows
            .iter()
            .filter(usable)
            .find(|w| w.front)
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
            "" => self.current(&desktop.windows().await?),
            app => Some(self.named(desktop, app).await?),
        };
        self.look_at(desktop, target, find).await
    }

    async fn look_at(&self, desktop: &Desktop, mut target: Option<Window>, find: &str) -> Result<String, String> {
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
        }
        let tree = desktop.tree(&window.id).await?;
        let (mut elements, mut lines) = (Vec::new(), Vec::new());
        read(&tree, 0, &find.trim().to_lowercase(), &mut elements, &mut lines);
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
        if elements.is_empty() {
            out.push("No controls can be read here. Keys and scrolling still work.".into());
        }
        *self.screen.lock().unwrap() = Screen { window: Some(window.clone()), elements, field: String::new() };
        Ok(out.join("\n"))
    }

    /// Open `target` and wait until its window is there. The title of the
    /// window that came up, or None if none did.
    async fn open(&self, desktop: &Desktop, target: &Target) -> Result<Option<Window>, String> {
        let before = desktop.windows().await.unwrap_or_default();
        let front = before.iter().find(|w| w.front).map(|w| w.id.clone());
        self.opener.start(target)?;
        let words: Vec<String> = target.name().to_lowercase().split_whitespace().filter(|w| w.len() > 2).map(String::from).collect();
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
    async fn point(&self, desktop: &Desktop, window: &Window, element: &Element) {
        let Some((x, y)) = element.middle else { return };
        let [left, top, width, height] = window.bounds;
        let inside = f64::from(x) > left && f64::from(x) < left + width && f64::from(y) > top && f64::from(y) < top + height;
        let in_front = desktop.windows().await.is_ok_and(|all| all.iter().any(|w| w.front && w.id == window.id));
        if inside && in_front {
            winctl::glide(x, y).await;
        }
    }

    fn element(&self, n: usize) -> Result<Element, String> {
        let screen = self.screen.lock().unwrap();
        screen.elements.get(n - 1).cloned().ok_or_else(|| format!("there is no #{n}; look again for the current numbers"))
    }

    fn verdict(&self, line: &Line, here: &Place) -> Result<(Verdict, String), String> {
        let field = self.screen.lock().unwrap().field.clone();
        Ok(match line {
            Line::Press(n) => {
                let element = self.element(*n)?;
                (gate::press(&element.name), format!("press {}", element.label()))
            }
            Line::TypeIn(n, text) => {
                let element = self.element(*n)?;
                let verdict = if element.secret { gate::write(here, "password", text) } else { gate::write(here, &element.name, text) };
                (verdict, format!("type into {}: {text}", element.label()))
            }
            Line::Type(text) => (gate::write(here, &field, text), format!("type: {text}")),
            Line::Keys(keys) => (gate::keys(here, keys, &field), format!("press {keys}")),
            Line::Window(what) if what == "close" => (Verdict::Ask("This closes the window"), "close the window".into()),
            Line::Scroll(_) | Line::Window(_) | Line::Wait(_) => (Verdict::Allow, String::new()),
        })
    }

    async fn run_line(&self, desktop: &Desktop, line: &Line, window: &Window) -> Result<(), String> {
        match line {
            Line::Press(n) => {
                let element = self.element(*n)?;
                self.point(desktop, window, &element).await;
                desktop.press(&element.handle).await
            }
            Line::TypeIn(n, text) => {
                let element = self.element(*n)?;
                self.point(desktop, window, &element).await;
                self.screen.lock().unwrap().field = element.name.clone();
                let Err(why) = desktop.fill(&element.handle, text).await else { return Ok(()) };
                // Not a field Windows can fill, such as a display or a canvas:
                // click it and use the keyboard.
                self.may_type(desktop, window).await?;
                desktop.press(&element.handle).await.map_err(|_| why)?;
                winctl::raise(&window.id).await?;
                winctl::run(&json!({"action": "type_text", "text": text})).await.map(|_| ())
            }
            Line::Type(text) => {
                winctl::raise(&window.id).await?;
                winctl::run(&json!({"action": "type_text", "text": text})).await.map(|_| ())
            }
            Line::Keys(keys) => {
                if !MEDIA.contains(&keys.to_lowercase().as_str()) {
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

    async fn act(&self, app: &App, session: &str, commands: &[String]) -> Result<String, String> {
        if commands.is_empty() {
            return Err("give at least one command line".into());
        }
        let windows = app.desktop.windows().await?;
        let window = {
            let last = self.screen.lock().unwrap().window.clone();
            last.and_then(|l| windows.iter().find(|w| w.id == l.id).cloned()).or_else(|| self.current(&windows))
        };
        let window = window.ok_or("no window is open to act on; use open first")?;
        let here = place(&window);
        if here.is_ultron() {
            return Err("Ultron does not operate its own window".into());
        }
        // A browser that shows another tab now is not what was looked at.
        let seen = self.screen.lock().unwrap().window.as_ref().map(|w| w.title.clone()).unwrap_or_default();
        if BROWSERS.contains(&window.app.to_lowercase().as_str()) && seen != window.title {
            return Err(format!("the window shows something else now (\"{}\"); look again before acting", window.title));
        }
        let mut done: Vec<String> = Vec::new();
        for text in commands.iter().take(MAX_LINES) {
            let result = async {
                let line = parse(text)?;
                let (verdict, shown) = self.verdict(&line, &here)?;
                if app.approvals.refused(session) && matches!(&line, Line::Keys(keys) if gate::presses_focus(keys)) {
                    return Err("the user said no; stop and tell them what was left undone".into());
                }
                match verdict {
                    Verdict::Refuse(why) => return Err(format!("refused: {why}")),
                    Verdict::Ask(why) => {
                        let card = json!({"command": format!("{shown}\nin {}", window.title)});
                        if !app.approvals.ask_to_act(session, ACT, &card, why).await {
                            return Err("the user said no to this; do not try another way around it".into());
                        }
                    }
                    Verdict::Allow => {}
                }
                let media = matches!(&line, Line::Keys(keys) if MEDIA.contains(&keys.to_lowercase().as_str()));
                if matches!(line, Line::Type(_) | Line::Keys(_) | Line::Scroll(_)) && !media {
                    self.may_type(&app.desktop, &window).await?;
                }
                self.run_line(&app.desktop, &line, &window).await
            }
            .await;
            match result {
                Ok(()) => done.push(format!("done: {text}")),
                Err(why) => {
                    done.push(format!("FAILED: {text}: {why}"));
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        if commands.len() > MAX_LINES {
            done.push(format!("Only the first {MAX_LINES} lines were run."));
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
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
                let commands: Vec<String> = match &args["commands"] {
                    Value::Array(list) => list.iter().filter_map(|c| c.as_str().map(String::from)).collect(),
                    Value::String(lines) => lines.lines().filter(|l| !l.trim().is_empty()).map(String::from).collect(),
                    _ => Vec::new(),
                };
                self.act(app, session, &commands).await
            }
            _ => {
                let what = text("what");
                if what.trim().is_empty() {
                    return Err("missing argument 'what'".into());
                }
                let target = self.opener.find(&what).await?;
                let Some(window) = self.open(&app.desktop, &target).await? else {
                    return Err(format!("Windows was asked to open {}, but no window came up within 10 seconds", target.name()));
                };
                tokio::time::sleep(Duration::from_millis(900)).await;
                // The title settles while the app loads.
                let now = app.desktop.windows().await.unwrap_or_default().into_iter().find(|w| w.id == window.id);
                let seen = self.look_at(&app.desktop, now.or(Some(window.clone())), "").await.unwrap_or_default();
                Ok(format!("Opened {}. In front: {}\n\n{seen}", target.name(), window.title))
            }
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
                let target = self.opener.find(&what).await.ok()?;
                let _hands = self.hands.lock().await;
                let result = self.open(desktop, &target).await.and_then(|w| opened(&target, w));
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
                let window = self.named(desktop, &name).await.ok()?;
                let result = winctl::window(&window.id, what).await.map(|()| match what {
                    // A polite close: the app may still ask about unsaved work.
                    "close" => format!("Asked {} to close.", window.title),
                    _ => format!("{} {}.", if what == "restore" { "Restored" } else if what == "minimize" { "Minimized" } else { "Maximized" }, window.title),
                });
                Some((ACT, json!({"commands": [format!("window {what}")], "window": window.title}), result))
            }
            Intent::Act { line, said } => {
                let _hands = self.hands.lock().await;
                let step = parse(&line).ok()?;
                let windows = desktop.windows().await.ok()?;
                let media = matches!(&step, Line::Keys(k) if MEDIA.contains(&k.as_str()) || k == "win+d");
                let window = match self.current(&windows) {
                    Some(window) => window,
                    None if media => Window::default(),
                    None => return None,
                };
                // Anything that needs a yes is asked by the model's own tools.
                if !matches!(self.verdict(&step, &place(&window)), Ok((Verdict::Allow, _))) {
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
            ("scroll up 3", Line::Scroll(-3)),
            ("scroll down", Line::Scroll(5)),
            ("window maximize", Line::Window("maximize".into())),
            ("wait 99999", Line::Wait(10_000)),
        ] {
            assert_eq!(parse(line), Ok(want), "{line}");
        }
        for bad in ["", "press the button", "type #4", "press #0", "explode", "scroll sideways", "window explode"] {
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
        assert!(matches!(pilot.verdict(&Line::Press(1), &here), Ok((Verdict::Ask(_), _))));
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
}

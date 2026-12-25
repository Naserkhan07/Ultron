//! Hands for a model that sees the screen: it gets the whole screen as a
//! picture and says what to click and where. The point it gives is brought to
//! the exact middle of what stands there, as the screenshot was read on this
//! PC, or used as it is where nothing could be read, such as an empty box.

use super::*;

/// The screen as a model gets to see it.
pub struct Sight {
    /// A JPEG of the window in front and the taskbar.
    pub picture: Vec<u8>,
    /// The place of the last click before and after it, cut out.
    pub close: Option<Vec<u8>>,
    /// What was read on it, with places in thousandths of the picture.
    pub read: String,
    pub title: String,
    /// Other windows that are open.
    pub others: String,
}

/// One thing to do. Places are in thousandths of the picture.
#[derive(Clone, Debug, PartialEq)]
pub enum Todo {
    Click { on: String, at: (f64, f64), how: Click },
    /// Into a box, and Enter after it if `enter`.
    Write { on: String, at: (f64, f64), text: String, enter: bool },
    Keys(String),
    Scroll(i64),
    Wait,
    Open(String),
}

/// What came of it.
pub struct Done {
    /// What was done, and exactly where.
    pub said: String,
    /// Whether anything on the screen changed.
    pub changed: bool,
    /// Where it was done, on the screen.
    pub at: Option<(i32, i32)>,
}

fn distance((x, y): (i32, i32), (l, t, w, h): finder::Area) -> i32 {
    let out = |v: i32, from: i32, size: i32| (from - v).max(v - from - size).max(0);
    out(x, l, w).max(out(y, t, h))
}

/// Whether a text on the screen is what a model calls so.
fn is_called(e: &Element, on: &str) -> bool {
    // "OK button" is the button that says OK.
    let on = on.trim();
    let bare = [" button", " icon", " link", " tab", " field", " entry", " option"].iter().find_map(|kind| on.strip_suffix(kind)).filter(|b| !b.trim().is_empty());
    bare.is_some_and(|b| says(e, b)) || says(e, on)
}

fn says(e: &Element, on: &str) -> bool {
    !e.name.is_empty() && !on.trim().is_empty() && (called(&e.name, on) || misread(e, on) || (letters(&e.name) == letters(on) && !letters(on).is_empty()))
}

/// Whether a text can be what a model describes: "search box" for "Search".
fn fits(e: &Element, on: &str) -> bool {
    let (is, meant) = (letters(&e.name), letters(on));
    is_called(e, on) || (is.len().min(meant.len()) >= 3 && (is.contains(&meant) || meant.contains(&is)))
}

/// Whether the empty place itself is meant, as to close a menu or to draw.
fn means_empty(on: &str) -> bool {
    on.trim().is_empty() || ["empty", "blank", "outside", "background", "canvas", "white", "free", "anywhere"].iter().any(|w| on.to_lowercase().contains(w)) || means_page(on)
}

/// Whether the page to write on is meant, whatever is written there.
fn means_page(on: &str) -> bool {
    let on = on.to_lowercase();
    on.trim().ends_with("area") || ["editor", "body", "text area", "content area"].iter().any(|w| on.contains(w))
}

#[derive(Debug, PartialEq)]
enum Aim {
    /// The thing with this index.
    At(usize),
    /// Another text stands there.
    Other(usize),
    /// Nothing was read there: the point itself.
    Point,
}

fn far(e: &Element, at: (i32, i32)) -> i32 {
    e.seen.as_ref().map_or(i32::MAX, |s| distance(at, s.area))
}

/// What is at a point. The point leads: a model that sees points well, while
/// the same words often stand in several places, also behind a dialog. The name
/// only brings the click to the middle of what is there. `near` is how far a
/// point may be off.
fn aimed(elements: &[Element], on: &str, at: (i32, i32), near: i32) -> Aim {
    let nearest = |fit: &dyn Fn(&Element) -> bool, most: i32| (0..elements.len()).filter(|n| fit(&elements[*n]) && far(&elements[*n], at) <= most).min_by_key(|n| far(&elements[*n], at));
    if let Some(n) = nearest(&|e| is_called(e, on), near) {
        return Aim::At(n);
    }
    let size = |n: &usize| elements[*n].seen.as_ref().map_or(i32::MAX, |s| s.area.2 * s.area.3);
    // The smallest thing the point is in.
    if let Some(n) = (0..elements.len()).filter(|n| far(&elements[*n], at) <= 3).min_by_key(size) {
        let icon = elements[n].seen.as_ref().is_some_and(|s| s.kind == Kind::Icon);
        return if icon || fits(&elements[n], on) { Aim::At(n) } else { Aim::Other(n) };
    }
    // An icon a little beside it. A text there is something else.
    nearest(&|e| e.seen.as_ref().is_some_and(|s| s.kind == Kind::Icon), near / 3).map_or(Aim::Point, Aim::At)
}

/// Whether this could reach another window than the one worked in.
fn leaves_window(todo: &Todo) -> bool {
    match todo {
        Todo::Open(_) => true,
        // Also media keys. Of those with ctrl, some open a window or a tab.
        Todo::Keys(keys) => {
            let keys = keys.to_lowercase().replace(' ', "+");
            let parts: Vec<&str> = keys.split('+').filter(|k| !k.is_empty()).collect();
            let plain = ["enter", "return", "esc", "escape", "tab", "space", "backspace", "delete", "home", "end", "pageup", "pagedown", "up", "down", "left", "right", "shift", "f5"];
            let edits = ["a", "c", "v", "x", "z", "y", "s", "f", "home", "end", "enter", "r"];
            !(parts.iter().all(|k| plain.contains(k)) || matches!(parts.as_slice(), ["ctrl", k] if edits.contains(k)))
        }
        _ => false,
    }
}

/// The minimized window a task is about, by a word of its title or its program:
/// "in my polarion" for "localhost/polarion/ - Brave".
fn meant(windows: &[Window], task: &str) -> Option<Window> {
    const COMMON: [&str; 24] = ["this", "that", "with", "from", "into", "work", "item", "items", "test", "case", "task", "named", "name", "create", "click", "open", "please", "make", "page", "file", "text", "write", "type", "document"];
    let task = task.to_lowercase();
    let words: Vec<&str> = task.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 4 && !COMMON.contains(w)).collect();
    let fits = |w: &Window| {
        let text = format!("{} {}", w.title, w.app).to_lowercase();
        words.iter().filter(|word| text.split(|c: char| !c.is_alphanumeric()).any(|t| t == **word)).count()
    };
    // The first of the best: they come from the top down.
    windows.iter().filter(|w| !place(w).is_ultron() && fits(w) > 0).rev().max_by_key(|w| fits(w)).cloned()
}

impl Pilot {
    /// The window to work in: the one used last or, at the start, the one in
    /// front. If all are minimized, the one the task is about.
    async fn at_work(&self, desktop: &Desktop, first: bool, task: &str) -> Result<Window, String> {
        let windows = desktop.windows().await?;
        let last = self.screen.lock().unwrap().window.clone();
        let same = last.filter(|_| !first).and_then(|l| windows.iter().find(|w| w.id == l.id && !w.minimized).cloned());
        same.or_else(|| self.current(&windows)).or_else(|| meant(&windows, task)).ok_or_else(|| nothing_in_front(&windows))
    }

    /// From now on a model that sees does the work, or no longer.
    pub fn by_eye(&self, on: bool) {
        self.by_eye.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether the window looks as before the step just done, but for the box it
    /// filled in or ticked: then the next step can follow at once. A list or a
    /// dialog that opened has to be looked at.
    pub async fn is_still(&self, done: &Todo) -> bool {
        let (window, shot) = {
            let screen = self.screen.lock().unwrap();
            (screen.window.clone(), screen.shot.clone())
        };
        let before = self.row.lock().unwrap().take().or(shot);
        let (Some(window), Some(before)) = (window, before) else { return false };
        let Some(now) = finder::picture(&window.id).await else { return false };
        // In thousandths of the window. A tick is less than one, a list 20.
        let most = if matches!(done, Todo::Write { .. }) { 30 } else { 6 };
        let still = now.area() == before.area() && now.differs(&before) <= most;
        *self.row.lock().unwrap() = Some(now);
        still
    }

    /// Takes a new screenshot for a model that sees.
    pub async fn sight(&self, desktop: &Desktop, first: bool, clicked: Option<(i32, i32)>, task: &str) -> Result<Sight, String> {
        if !desktop.available() {
            return Err("the desktop program is missing from the tools folder".into());
        }
        let _hands = self.hands.lock().await;
        let window = self.at_work(desktop, first, task).await?;
        let old = self.screen.lock().unwrap().shot.clone();
        *self.row.lock().unwrap() = None;
        self.look_at(desktop, Some(window), "").await?;
        let others: Vec<String> = desktop.windows().await?.iter().filter(|w| !place(w).is_ultron()).map(|w| context::clip(&w.title, 60).to_string()).collect();
        let screen = self.screen.lock().unwrap().clone();
        let (Some(window), Some(shot)) = (&screen.window, &screen.shot) else { return Err("there is no picture of the screen".into()) };
        let all = finder::Shot::whole(shot, screen.bar.as_ref());
        let area = all.area();
        let close = clicked.zip(old).and_then(|(at, old)| old.before_and_now(shot, at));
        let mut read = String::new();
        for (n, e) in screen.elements.iter().enumerate() {
            let Some((x, y)) = e.middle else { continue };
            let name = if e.name.is_empty() { "(icon)".into() } else { quoted(context::clip(&e.name, 70)) };
            let (x, y) = thousandths(area, (x, y));
            read.push_str(&format!("#{} {name} {x},{y}\n", n + 1));
            if read.len() > 7_000 {
                break;
            }
        }
        let picture = tokio::task::spawn_blocking(move || all.jpeg()).await.map_err(|e| e.to_string())??;
        Ok(Sight { picture, close, read, title: window.title.clone(), others: others.join(" | ") })
    }

    /// Does one thing a model has decided on, and waits for the answer to it.
    /// `on_page`: more follows on the same page, so nothing large is awaited.
    pub async fn carry_out(&self, app: &App, session: &str, todo: &Todo, on_page: bool) -> Result<Done, String> {
        let _hands = self.hands.lock().await;
        let desktop = &app.desktop;
        let before = desktop.windows().await?;
        let last = self.screen.lock().unwrap().window.clone();
        let window = last.and_then(|l| before.iter().find(|w| w.id == l.id).cloned()).or_else(|| self.current(&before)).ok_or_else(|| nothing_in_front(&before))?;
        if place(&window).is_ultron() {
            return Err("Ultron does not operate its own window".into());
        }
        if crate::takeover::stopped() {
            return Err(crate::takeover::STOPPED.into());
        }
        let area = {
            let screen = self.screen.lock().unwrap();
            let shot = screen.shot.as_ref().ok_or("the screen was not looked at yet")?;
            finder::Shot::whole_area(shot, screen.bar.as_ref())
        };
        if crate::desktop::only().is_some() && leaves_window(todo) {
            return Err("only this one window may be used now; go on in it".into());
        }
        let exe = if window.app == "ApplicationFrameHost.exe" { window.title.clone() } else { window.app.clone() };
        let mut leaves = false;
        // How to do it again without a model, if it has a name.
        let mut spot = None;
        let (mut said, again) = match todo {
            Todo::Click { on, at, how } => {
                let n = self.aim(on, pixels(area, *at), area).await?;
                let element = self.element(n)?;
                self.permit(app, session, &Line::Press(n), &window).await?;
                leaves = element.on_taskbar();
                let again = self.unique(n).filter(|_| *how == Click::Left).map(|name| vec![format!("press {}", quoted(&name))]);
                self.press(desktop, &window, &element, *how).await?;
                self.screen.lock().unwrap().field = element.name.clone();
                spot = element.middle;
                let (x, y) = element.middle.unwrap_or_default();
                let verb = match how { Click::Left => "click", Click::Right => "right click", Click::Double => "double click" };
                (format!("{verb} {} at {x},{y}", quoted(if element.name.is_empty() { on } else { &element.name })), again)
            }
            Todo::Write { on, at, text, enter } => {
                let at = pixels(area, *at);
                let (n, how) = self.box_for(on, at)?;
                let whole = how == Put::Fill;
                let line = Line::TypeIn(n, text.clone());
                self.permit(app, session, &line, &window).await?;
                let element = self.element(n)?;
                spot = element.middle;
                let (x, y) = element.middle.unwrap_or_default();
                if whole {
                    self.run_line(desktop, &line, &window).await?;
                } else {
                    // A page to write on: what is there stays.
                    self.press(desktop, &window, &element, Click::Left).await?;
                    self.answered(&window, false).await;
                    self.may_type(desktop, &window).await?;
                    if how == Put::Below {
                        // With shift a chat does not send what is written.
                        self.run_line(desktop, &Line::Keys("shift+enter".into()), &window).await?;
                        tokio::time::sleep(Duration::from_millis(80)).await;
                    }
                    let empty = finder::picture(&window.id).await;
                    self.run_line(desktop, &Line::Type(text.clone()), &window).await?;
                    if let Some(empty) = empty {
                        match came_up(&window, &empty, text, element.middle.unwrap_or(at)).await {
                            Went::There => {}
                            Went::Nowhere => return Err(format!("the text did not come up at \"{on}\", so there is nothing to save yet. If this was at the lower edge of the window, it can stand just below: scroll down and look before you type it again. If not, this place takes no text now: see whether the page is still loading, or has to be opened for editing first, or point exactly at the line where the text begins")),
                            Went::Into(line) => {
                                let back = self.take_back(desktop, &window, text).await;
                                return Err(format!("the place you pointed at takes no text: it went into the line {} instead{}. Point exactly at the line where it belongs, such as an empty line or a placeholder text in the page", quoted(context::clip(&line, 60)),
                                    if back { " and was taken back, so nothing is written" } else { "; press the keys ctrl+z until it is gone" }));
                            }
                        }
                    }
                }
                let mut again = whole.then(|| vec![format!("fill {} {}", quoted(&element.name), quoted(text))]);
                let mut said = format!("write {} into {} at {x},{y}", quoted(context::clip(text, 80)), quoted(&element.name));
                if *enter {
                    let line = Line::Keys("enter".into());
                    if let Err(why) = self.permit(app, session, &line, &window).await {
                        return Err(format!("the text is in the box, but Enter was not pressed: {why}"));
                    }
                    // Suggestions for the text come first.
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    self.may_type(desktop, &window).await?;
                    self.run_line(desktop, &line, &window).await?;
                    said.push_str(" and press enter");
                    again.iter_mut().for_each(|lines| lines.push("press enter".into()));
                }
                (said, again)
            }
            Todo::Keys(keys) => {
                let keys = keys_of(keys).ok_or_else(|| format!("there is no key called \"{keys}\""))?;
                let line = Line::Keys(keys.clone());
                self.permit(app, session, &line, &window).await?;
                self.may_type(desktop, &window).await?;
                leaves = is_global_key(&keys);
                self.run_line(desktop, &line, &window).await?;
                (format!("press the keys {keys}"), Some(vec![format!("press {keys}")]))
            }
            Todo::Scroll(amount) => {
                self.may_type(desktop, &window).await?;
                self.run_line(desktop, &Line::Scroll(*amount), &window).await?;
                (format!("scroll {} {}", if *amount < 0 { "up" } else { "down" }, amount.abs()), Some(vec![format!("scroll {} {}", if *amount < 0 { "up" } else { "down" }, amount.abs())]))
            }
            Todo::Wait => {
                tokio::time::sleep(Duration::from_millis(1_500)).await;
                return Ok(Done { said: "wait a moment".into(), changed: true, at: None });
            }
            Todo::Open(what) => {
                // Open already: only to the front.
                let there = self.named(desktop, what).await.ok();
                let window = match there {
                    Some(there) => {
                        winctl::raise(&there.id).await?;
                        there
                    }
                    None => {
                        let target = self.opener.find(what).await?;
                        self.open(desktop, &target).await?.ok_or_else(|| format!("no window came up for {}", target.name()))?
                    }
                };
                finder::settle(&window.id, Duration::from_millis(2_500)).await;
                self.screen.lock().unwrap().window = Some(Window { minimized: false, ..window });
                self.noted(session, |notes| notes.steps.push(Step::Open { open: what.clone() }));
                return Ok(Done { said: format!("open {}", quoted(what)), changed: true, at: None });
            }
        };
        let kept = again.as_ref().map_or(0, Vec::len);
        self.noted(session, |notes| match (again, notes.steps.last_mut()) {
            (None, _) => notes.unnamed = true,
            (Some(lines), Some(Step::Act { app, commands })) if *app == exe => commands.extend(lines),
            (Some(lines), _) => notes.steps.push(Step::Act { app: exe.clone(), commands: lines }),
        });
        let mut changed = true;
        if leaves {
            tokio::time::sleep(Duration::from_millis(900)).await;
        } else {
            // That a text is in its box was seen already; Enter has to do something.
            let typed = matches!(todo, Todo::Write { enter: false, .. });
            let first = if on_page && !typed { Some(Duration::from_millis(400)) } else { None };
            changed = self.answered_in(&window, !typed, first).await != Answer::Nothing || typed;
        }
        let now = desktop.windows().await?;
        // What came up goes on: a dialog of the app, or another program.
        let new = now.iter().find(|w| w.front && !place(w).is_ultron() && !w.minimized && !before.iter().any(|b| b.id == w.id)).cloned();
        let next = if leaves { self.current(&now) } else { new.or_else(|| self.after(&window, &before, &now)) };
        changed |= next.as_ref().is_some_and(|n| n.id != window.id || n.title != window.title);
        if let Some(next) = next {
            self.screen.lock().unwrap().window = Some(next);
        }
        if !changed && !matches!(todo, Todo::Scroll(_)) {
            // It is no part of the way.
            self.noted(session, |notes| if let Some(Step::Act { commands, .. }) = notes.steps.last_mut() { commands.truncate(commands.len().saturating_sub(kept)); });
        }
        // A box shows no more than a caret when it is clicked.
        if let (false, Todo::Click { .. }, Some(at)) = (changed, todo, spot) {
            let screen = self.screen.lock().unwrap();
            let n = screen.elements.iter().position(|e| e.middle == Some(at));
            let hint = n.and_then(|n| screen.elements[n].seen.as_ref()).map(|s| s.area);
            let below = n.map(|n| under(&screen.elements, n)).unwrap_or_default();
            let boxed = screen.shot.as_ref().and_then(|shot| hint.and_then(|a| shot.hint_box(a)).or_else(|| shot.box_around(at)));
            // A dialog or a page looks like a large box.
            let small = boxed.is_some_and(|b| f64::from(b.3) <= 70.0 * winctl::scale(&window.id));
            if boxed.is_some() && (small || below.is_empty()) {
                said.push_str(" (if this is a box to write in, it is ready: use type now, do not click it again)");
            } else if !below.is_empty() {
                said.push_str(&format!(" (it is only the heading of a list: click one of its entries: {})", below.iter().map(|n| quoted(n)).collect::<Vec<_>>().join(", ")));
            } else if hint.is_some() {
                // A caret is too thin to be seen.
                said.push_str(" (if you want to write here, use type now: it clicks by itself)");
            }
        }
        Ok(Done { said, changed, at: spot })
    }

    /// Takes back a text that was just typed to the wrong place.
    async fn take_back(&self, desktop: &Desktop, window: &Window, text: &str) -> bool {
        // Gone is a text only if its beginning is.
        let typed = as_read(&letters(text));
        let begin = typed.get(..typed.len().min(6)).unwrap_or(&typed).to_string();
        let count = |lines: &[(String, finder::Area)]| lines.iter().map(|(l, _)| as_read(&letters(l)).matches(begin.as_str()).count()).sum::<usize>();
        let Some(with) = finder::picture(&window.id).await else { return false };
        let there = count(&finder::lines(&with).await);
        // An editor can keep a text in several parts.
        for _ in 0..4 {
            if self.may_type(desktop, window).await.is_err() || winctl::run(&serde_json::json!({"action": "press_keys", "keys": "ctrl+z"})).await.is_err() {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
            let Some(now) = finder::picture(&window.id).await else { return false };
            if count(&finder::lines(&now).await) < there {
                return true;
            }
        }
        false
    }

    /// The name of a thing, if it is enough to find it again.
    fn unique(&self, n: usize) -> Option<String> {
        let screen = self.screen.lock().unwrap();
        let name = screen.elements.get(n - 1).map(|e| e.name.clone()).filter(|name| !name.trim().is_empty())?;
        let read: Vec<Element> = screen.elements.iter().filter(|e| e.seen.is_some()).cloned().collect();
        find_named(&read, None, &name).is_ok().then_some(name)
    }

    /// The number of what is to be clicked, added if nothing was read there.
    async fn aim(&self, on: &str, at: (i32, i32), picture: finder::Area) -> Result<usize, String> {
        let (elements, shot, scale) = {
            let screen = self.screen.lock().unwrap();
            (screen.elements.clone(), screen.shot.clone().ok_or("the screen was not looked at yet")?, screen.window.as_ref().map_or(1.0, |w| winctl::scale(&w.id)))
        };
        let large = |v: f64| (v * scale) as i32;
        let there = aimed(&elements, on, at, large(40.0));
        let add = |element: Element| {
            let mut screen = self.screen.lock().unwrap();
            screen.elements.push(element);
            screen.elements.len()
        };
        if let Aim::At(n) = there {
            // In a line of a document it matters where the cursor is set.
            let line = elements[n].seen.as_ref().filter(|s| s.kind == Kind::Text && s.area.2 > s.area.3 * 12 && distance(at, s.area) <= 3 && is_in_a_text(&elements, s.area));
            return Ok(match line {
                Some(_) => add(Element { middle: Some(at), ..elements[n].clone() }),
                None => n + 1,
            });
        }
        // Perhaps it was only read wrong: look closely at that place.
        if !on.trim().is_empty() {
            let closer = seen_as(finder::see_near(&shot, at, (large(330.0), large(170.0))).await);
            if let Some(found) = closer.into_iter().filter(|e| is_called(e, on)).min_by_key(|e| far(e, at)) {
                return Ok(add(found));
            }
        }
        let named: Vec<usize> = (0..elements.len()).filter(|n| elements[*n].seen.is_some() && !elements[*n].on_taskbar() && is_called(&elements[*n], on)).collect();
        if let Aim::Other(n) = there {
            if means_page(on) && !elements[n].on_taskbar() {
                return Ok(n + 1);
            }
            let elsewhere = match named.as_slice() {
                [one] => elements[*one].middle.map(|m| thousandths(picture, m)).map(|(x, y)| format!(" \"{on}\" was read at x {x}, y {y}.")).unwrap_or_default(),
                _ => String::new(),
            };
            return Err(format!("nothing was clicked: at that place stands \"{}\", not \"{on}\".{elsewhere} Look again where it is, or if you mean what stands there, give its exact words in \"on\"", elements[n].name));
        }
        // Nothing is there at all, but there is one thing with that name.
        if let ([one], true) = (named.as_slice(), shot.is_blank(at)) {
            return Ok(one + 1);
        }
        // A click into the empty does nothing, or something nobody meant.
        if shot.is_blank(at) && shot.box_around(at).is_none() && !means_empty(on) {
            return Err(format!("nothing was clicked: at that place is nothing at all, no \"{on}\". Perhaps its list or menu is closed; open it first, then look where \"{on}\" is"));
        }
        Ok(add(Element { role: "spot".into(), name: on.trim().to_string(), middle: Some(at), seen: None }))
    }

    /// The box to write in, and how.
    fn box_for(&self, on: &str, at: (i32, i32)) -> Result<(usize, Put), String> {
        let mut screen = self.screen.lock().unwrap();
        let shot = screen.shot.clone().ok_or("the screen was not looked at yet")?;
        let near = match aimed(&screen.elements, on, at, 110) {
            Aim::At(n) | Aim::Other(n) => Some(n),
            Aim::Point => None,
        };
        // The box the point is in or, if it is on a text, the box of that text.
        let hit = near.map(|n| &screen.elements[n]).and_then(|e| e.seen.as_ref()).map(|s| s.area);
        let found = shot.box_around(at).or_else(|| hit.and_then(|a| shot.hint_box(a).or_else(|| shot.box_around((a.0 - 4, a.1 + a.3 / 2))).or_else(|| shot.field(a))));
        // What stands by it says what it is for, whatever the model calls it.
        let label = found.and_then(|(x, y, w, h)| {
            let label = |e: &&Element| e.role == "text" && e.seen.as_ref().is_some_and(|s| {
                let (a, b, c, d) = s.area;
                let left = b + d / 2 > y && b + d / 2 < y + h && a + c <= x + 4 && x - a - c < 220;
                let above = a < x + w && a + c > x && b + d <= y + 4 && y - b - d < 40;
                left || above
            });
            screen.elements.iter().filter(label).min_by_key(|e| e.seen.as_ref().map_or(i32::MAX, |s| (s.area.0 - x).abs().max((s.area.1 - y).abs()))).map(|e| e.name.clone())
        });
        if let Some(label) = &label
            && matches!(gate::write(&Place::default(), label), Verdict::Refuse(_))
        {
            return Err(format!("refused: \"{label}\" looks like a password, code or card field; the user must fill it in"));
        }
        let name = label.unwrap_or_else(|| on.trim().to_string());
        let scale = screen.window.as_ref().map_or(1.0, |w| winctl::scale(&w.id));
        match found.filter(|b| b.3 <= 300 && !is_written_on(&screen.elements, *b, scale)) {
            Some(area) => {
                let n = screen.add_field(&name, area);
                // The place the model sees as free is better than a guess.
                let (x, y, w, h) = area;
                if at.0 > x + 8 && at.0 < x + w - 8 && at.1 > y + 5 && at.1 < y + h - 5 {
                    screen.elements[n - 1].middle = Some(at);
                }
                Ok((n, Put::Fill))
            }
            None => {
                // Never into the middle of a line: behind it or below it.
                let line = near.map(|n| &screen.elements[n]).filter(|e| e.role == "text" && !is_hint(&e.name)).and_then(|e| e.seen.as_ref()).map(|s| s.area).filter(|a| distance(at, *a) <= 3);
                let (app, title) = screen.window.as_ref().map(|w| (w.app.to_lowercase(), w.title.to_lowercase())).unwrap_or_default();
                // Beside the text of a cell is the next cell.
                let cells = app.starts_with("excel") || title.contains("google sheets") || title.contains(".xlsx");
                let editor = ["winword", "notepad", "wordpad", "soffice"].iter().any(|a| app.starts_with(a));
                let (middle, how) = match (line.filter(|_| !cells), found) {
                    (Some((x, y, w, h)), Some(page)) => ((((x + w + 3).min(page.0 + page.2 - 4)), y + h / 2), Put::Below),
                    (Some((x, y, w, h)), None) => ((x + w + 3, y + h / 2), if editor || means_page(on) || is_in_a_text(&screen.elements, (x, y, w, h)) { Put::Below } else { Put::Here }),
                    (None, _) => (at, Put::Here),
                };
                screen.elements.push(Element { role: "spot".into(), name, middle: Some(middle), seen: None });
                Ok((screen.elements.len(), how))
            }
        }
    }
}

fn thousandths((l, t, w, h): finder::Area, (x, y): (i32, i32)) -> (i32, i32) {
    ((x - l) * 1000 / w.max(1), (y - t) * 1000 / h.max(1))
}

/// Whether a line stands among others as in a document: with the same left edge
/// and size. The hint in a box to write in has no such neighbours.
fn is_in_a_text(elements: &[Element], (x, y, w, h): finder::Area) -> bool {
    let lines = elements.iter().filter(|e| e.role == "text" && !e.on_taskbar()).filter_map(|e| e.seen.as_ref()).filter(|s| {
        let (a, b, _, d) = s.area;
        b != y && (a - x).abs() <= 4 && (d - h).abs() <= 4 && (b - y).abs() <= h.max(12) * 6
    });
    w >= h && lines.count() >= 2
}

/// How a text is written.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Put {
    /// It replaces what is in the box.
    Fill,
    /// Where was pointed at.
    Here,
    /// In a new line below the one that was pointed at.
    Below,
}

/// Where a text typed onto a page went.
#[derive(Debug, PartialEq)]
enum Went {
    There,
    Nowhere,
    /// Into another line, which is given: the caret stood there still.
    Into(String),
}

/// A text belongs where was pointed at. In an empty editor it begins at the
/// top, wherever that was; but in the middle of another line it is wrong.
fn went(lines: &[(String, finder::Area)], text: &str, at: (i32, i32)) -> Went {
    let typed = as_read(&letters(text));
    let begin = typed.get(..typed.len().min(6)).unwrap_or(&typed).to_string();
    if begin.is_empty() || !typed.is_ascii() {
        return Went::There;
    }
    let with: Vec<_> = lines.iter().filter(|(line, _)| as_read(&letters(line)).contains(&begin)).collect();
    // It can have stood there before too, so the nearest counts.
    let Some((line, area)) = with.into_iter().min_by_key(|(_, a)| distance(at, *a)) else { return Went::Nowhere };
    let read = as_read(&letters(line));
    let joined = !read.starts_with(&begin) || (read.contains(&typed) && read.len() > typed.len() + 2);
    match joined && distance((area.0, at.1), *area) > area.3.max(16) {
        true => Went::Into(line.clone()),
        false => Went::There,
    }
}

/// Where a text typed onto a page, which has no box around it, came up.
async fn came_up(window: &Window, empty: &finder::Shot, text: &str, at: (i32, i32)) -> Went {
    let mut read = 0;
    for _ in 0..12 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let Some(now) = finder::picture(&window.id).await else { return Went::There };
        // More than a caret.
        if now.area() == empty.area() && !now.differs_in(empty, now.area()) {
            continue;
        }
        let went = went(&finder::lines(&now).await, text, at);
        read += 1;
        if went != Went::Nowhere || read == 3 {
            return went;
        }
    }
    Went::Nowhere
}

/// A place in the picture as a pixel of the screen.
fn pixels((l, t, w, h): finder::Area, (x, y): (f64, f64)) -> (i32, i32) {
    let on = |v: f64, from: i32, size: i32| from + ((v / 1000.0 * f64::from(size)).round() as i32).clamp(1, size - 2);
    (on(x, l, w), on(y, t, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(kind: Kind, name: &str, area: finder::Area) -> Thing {
        Thing { kind, name: name.into(), area, look: Vec::new() }
    }

    #[test]
    fn a_point_goes_to_the_middle_of_what_is_meant() {
        let (text, icon) = (Kind::Text, Kind::Icon);
        let all = seen_as([
            seen(text, "Work Items", (80, 777, 90, 18)), seen(text, "CREATE...", (625, 152, 60, 16)), seen(icon, "", (300, 500, 20, 20)), seen(text, "Buy milk", (330, 500, 80, 20)),
            seen(text, "Delete", (900, 500, 60, 20)), seen(text, "Edit", (500, 700, 40, 18)), seen(text, "Edit", (500, 760, 40, 18)), seen(text, "Search", (400, 60, 60, 18)),
        ]);
        let at = |on: &str, point| aimed(&all, on, point, 60);
        assert_eq!(at("CREATE...", (640, 175)), Aim::At(1));
        // Of two with one name the nearer.
        assert_eq!(at("Edit", (510, 750)), Aim::At(6));
        assert_eq!(at("search box", (420, 65)), Aim::At(7));
        // A box to tick: the icon beside, never the text next to it.
        assert_eq!(at("tick box of Buy milk", (290, 508)), Aim::At(2));
        assert_eq!(at("empty box", (560, 508)), Aim::Point);
        // Something else is there: nothing is clicked.
        assert_eq!(at("OK", (930, 510)), Aim::Other(4));
        assert_eq!(at("Delete button", (930, 510)), Aim::At(4));
        // Read as zero and K.
        assert!(means_page("the main content area") && means_page("document editing area") && !means_page("Document") && !means_page("Areas"));
        let ok = seen_as([seen(text, "0K", (560, 850, 26, 16)), seen(text, "Cancel", (640, 850, 50, 16))]);
        assert_eq!((aimed(&ok, "OK button", (572, 858), 60), aimed(&ok, "Cancel button", (572, 858), 20)), (Aim::At(0), Aim::Other(0)));
        assert!(means_empty("empty area beside the menu") && means_empty("") && !means_empty("Two"));
        // Rows with the same icon: the point tells the row.
        let rows = seen_as([seen(icon, "circle", (770, 532, 40, 40)), seen(text, "buy milk", (830, 535, 120, 30)), seen(icon, "circle", (770, 621, 40, 40)), seen(text, "call mom", (830, 624, 120, 30))]);
        assert_eq!(aimed(&rows, "circle", (789, 552), 60), Aim::At(0));
        assert_eq!(aimed(&rows, "checkbox for buy milk", (787, 550), 60), Aim::At(0));
        assert_eq!(aimed(&rows, "circle", (787, 640), 60), Aim::At(2));
        // The same word behind the dialog is not what is pointed at.
        let types = seen_as([seen(text, "Tas k", (412, 680, 36, 16)), seen(text, "Work Package", (594, 588, 92, 18))]);
        assert_eq!(aimed(&types, "Task", (610, 632), 60), Aim::Point);
        assert_eq!(aimed(&types, "Task", (610, 600), 60), Aim::Other(1));
    }

    #[test]
    fn brings_up_the_window_a_task_is_about() {
        let window = |id: &str, app: &str, title: &str| Window { id: id.into(), app: app.into(), title: title.into(), minimized: true, ..Default::default() };
        let all = [window("1", "ultron.exe", "Ultron polarion"), window("2", "claude.exe", "Can we do this in my"), window("3", "brave.exe", "localhost/polarion/ - Brave"), window("4", "Notepad.exe", "polarion notes - Notepad")];
        let id = |task: &str| meant(&all, task).map(|w| w.id);
        assert_eq!(id("create a test case workitem named falcon 456 in my polarion").as_deref(), Some("3"));
        assert_eq!(id("write hello in notepad").as_deref(), Some("4"));
        assert_eq!(id("can you do this work item with excel"), None);
    }

    #[test]
    fn knows_where_a_text_went() {
        let line = |text: &str, area| (text.to_string(), area);
        let page = |title: &str| vec![line(title, (680, 330, 240, 36)), line("THIS DOCUMENT HAS NO CONTENT YET.", (680, 448, 276, 14))];
        let text = "hello from ultron";
        assert_eq!(went(&page("hello from ultronfalcon quick"), text, (960, 540)), Went::Into("hello from ultronfalcon quick".into()));
        assert_eq!(went(&page("falcon quick hello from ultron"), text, (800, 348)), Went::There, "that line was meant");
        assert_eq!(went(&page("falcon quick"), text, (800, 455)), Went::Nowhere);
        // The first line of an empty editor.
        assert_eq!(went(&[line("Hello from Ultron", (20, 60, 150, 16))], text, (700, 500)), Went::There);
        assert_eq!(went(&[line("Dear Asha, hello from ultron", (20, 60, 150, 16)), line("hello from ultron", (20, 400, 150, 16))], text, (90, 408)), Went::There);
        assert_eq!(went(&[], "नमस्ते", (1, 1)), Went::There, "cannot be read well");
    }

    #[test]
    fn tells_a_line_of_a_document_from_a_hint() {
        let text = |name: &str, area| seen(Kind::Text, name, area);
        let page = seen_as([text("The first line.", (300, 200, 400, 16)), text("The second line goes on", (300, 224, 500, 16)), text("and the third.", (301, 248, 120, 15))]);
        assert!(is_in_a_text(&page, (300, 224, 500, 16)));
        let form = seen_as([text("Email", (300, 200, 50, 14)), text("name@example.com", (312, 226, 130, 16)), text("We never share it.", (300, 256, 130, 14))]);
        assert!(!is_in_a_text(&form, (312, 226, 130, 16)));
    }

    #[test]
    fn a_locked_window_is_not_left() {
        let keys = |k: &str| leaves_window(&Todo::Keys(k.into()));
        assert!(leaves_window(&Todo::Open("Notepad".into())) && !leaves_window(&Todo::Wait));
        assert!(keys("alt+tab") && keys("win+r") && keys("win") && keys("ctrl+t") && keys("ctrl+n") && keys("Alt + F4") && keys("ctrl+shift+esc") && keys("volume_up"));
        assert!(!keys("enter") && !keys("ctrl+a") && !keys("shift+tab") && !keys("Ctrl + S") && !keys("f5"));
    }

    #[test]
    fn thousandths_are_pixels_of_the_screen() {
        let screen = (0, 0, 1920, 1080);
        assert_eq!(pixels(screen, (500.0, 500.0)), (960, 540));
        assert_eq!(pixels(screen, (1000.0, 0.0)), (1918, 1));
        // A second screen to the left.
        assert_eq!(pixels((-1920, 0, 1920, 1080), (250.0, 100.0)), (-1440, 108));
        assert_eq!(thousandths(screen, (960, 540)), (500, 500));
    }
}

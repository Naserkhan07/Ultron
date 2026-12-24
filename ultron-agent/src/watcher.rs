//! Learning by watching. Between "watch me" and "done" it notes which named
//! buttons, menus and fields the user uses, as steps Ultron can repeat.
//!
//! It never records what keys are typed. When the user leaves a field, its text
//! is read from the field itself; Windows does not give that of a password
//! field, and fields that look like a secret are left out as well.

use std::{
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc},
    time::{Duration, Instant},
};

use crate::routines::Step;

/// It stops by itself after this long.
const LONGEST: Duration = Duration::from_secs(10 * 60);

#[derive(Default, Clone)]
struct Learned {
    steps: Vec<Step>,
    /// What could not be learned, for the user.
    left_out: Vec<String>,
}

#[derive(Default)]
pub struct Watcher {
    on: Arc<AtomicBool>,
    since: Mutex<Option<Instant>>,
    learned: Arc<Mutex<Learned>>,
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
}

/// What the hooks see. Of a key that writes something only that there was one.
#[derive(Debug, Clone, Copy)]
enum Seen {
    /// `window` is what was there at that moment; it may be gone soon after.
    Click { x: i32, y: i32, right: bool, window: isize },
    Wrote,
    Key { code: u16, ctrl: bool, alt: bool, shift: bool, win: bool },
}

impl Watcher {
    pub fn is_on(&self) -> bool {
        if self.since.lock().unwrap().is_some_and(|t| t.elapsed() > LONGEST) {
            self.on.store(false, Ordering::Relaxed);
        }
        self.on.load(Ordering::Relaxed)
    }

    /// Whether something was watched that has no name yet.
    pub fn has_something(&self) -> bool {
        self.is_on() || !self.learned.lock().unwrap().steps.is_empty()
    }

    pub fn start(&self) -> Result<String, String> {
        if self.is_on() {
            return Ok("I am already watching. Say \"done\" when you have finished.".into());
        }
        *self.learned.lock().unwrap() = Learned::default();
        self.on.store(true, Ordering::Relaxed);
        *self.since.lock().unwrap() = Some(Instant::now());
        let (tell, seen) = mpsc::channel();
        if let Err(why) = hooks::watch(tell, self.on.clone()) {
            self.on.store(false, Ordering::Relaxed);
            return Err(why);
        }
        let (on, learned) = (self.on.clone(), self.learned.clone());
        *self.worker.lock().unwrap() = Some(std::thread::spawn(move || eyes::learn(&seen, &on, &learned)));
        Ok("I am watching. Do the task once at your normal speed, then say \"done, call it\" and a name.".into())
    }

    /// Ends watching and gives the steps with a remark on what is missing.
    pub fn stop(&self) -> (Vec<Step>, String) {
        self.on.store(false, Ordering::Relaxed);
        if let Some(worker) = self.worker.lock().unwrap().take() {
            let _ = worker.join();
        }
        let learned = self.learned.lock().unwrap().clone();
        let mut remark = String::new();
        if !learned.left_out.is_empty() {
            let mut all = learned.left_out.clone();
            all.dedup();
            all.truncate(3);
            remark = format!(" I left out {}.", all.join(", "));
        }
        (learned.steps, remark)
    }

    pub fn forget(&self) {
        self.on.store(false, Ordering::Relaxed);
        *self.learned.lock().unwrap() = Learned::default();
    }
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
}

/// Adds a command to the steps, opening its app first where that changes.
fn add(learned: &mut Learned, app: &str, command: String) {
    if let Some(Step::Act { app: last, commands }) = learned.steps.last_mut()
        && last == app
    {
        commands.push(command);
        return;
    }
    learned.steps.push(Step::Say(format!("open {app}")));
    learned.steps.push(Step::Act { app: app.to_string(), commands: vec![command] });
}

/// What was written into a field: its text now without what was there before.
fn written<'t>(before: &str, now: &'t str) -> &'t str {
    let start = before.char_indices().zip(now.char_indices()).take_while(|((_, a), (_, b))| a == b).last().map_or(0, |(_, (at, c))| at + c.len_utf8());
    let (rest_before, rest_now) = (&before[start.min(before.len())..], &now[start..]);
    let same_end = rest_before.chars().rev().zip(rest_now.chars().rev()).take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum::<usize>();
    &rest_now[..rest_now.len() - same_end]
}

/// The app's everyday name from its program and window title.
fn app_name(exe: &str, title: &str) -> String {
    let stem = exe.trim_end_matches(".exe").trim_end_matches(".EXE");
    match stem.to_lowercase().as_str() {
        "explorer" => "File Explorer".into(),
        "ms-teams" => "Teams".into(),
        "msedge" => "Edge".into(),
        "winword" => "Word".into(),
        "powerpnt" => "PowerPoint".into(),
        // Store apps share this program; the title has the name.
        "applicationframehost" => title.rsplit(" - ").next().unwrap_or(title).trim().into(),
        lower => {
            let mut chars = lower.chars();
            chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
        }
    }
}

/// Keys worth repeating, as `act` writes them. Letters alone are writing.
fn shortcut(code: u16, ctrl: bool, alt: bool, shift: bool, win: bool) -> Option<String> {
    let key = match code {
        0x0D => "enter".to_string(),
        0x09 => "tab".into(),
        0x1B => "esc".into(),
        0x2E => "delete".into(),
        0x21 => "pageup".into(),
        0x22 => "pagedown".into(),
        0x23 => "end".into(),
        0x24 => "home".into(),
        0x25 => "left".into(),
        0x26 => "up".into(),
        0x27 => "right".into(),
        0x28 => "down".into(),
        0x70..=0x7B => format!("f{}", code - 0x6F),
        0x30..=0x39 | 0x41..=0x5A if ctrl || alt || win => char::from_u32(u32::from(code))?.to_lowercase().to_string(),
        _ => return None,
    };
    let mut keys = Vec::new();
    for (held, name) in [(ctrl, "ctrl"), (alt, "alt"), (shift, "shift"), (win, "win")] {
        if held {
            keys.push(name.to_string());
        }
    }
    keys.push(key);
    Some(keys.join("+"))
}

#[cfg(windows)]
mod hooks {
    use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc::Sender};

    use windows::Win32::{
        Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT},
            WindowsAndMessaging::{
                CallNextHookEx, DispatchMessageW, KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, PM_REMOVE, PeekMessageW,
                SetWindowsHookExW, UnhookWindowsHookEx, WindowFromPoint, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
            },
        },
    };

    use super::Seen;

    static TELL: Mutex<Option<Sender<Seen>>> = Mutex::new(None);

    fn tell(seen: Seen) {
        if let Ok(tell) = TELL.lock() && let Some(tell) = tell.as_ref() {
            let _ = tell.send(seen);
        }
    }

    unsafe extern "system" fn mouse(code: i32, word: WPARAM, long: LPARAM) -> LRESULT {
        if code >= 0 {
            let event = unsafe { &*(long.0 as *const MSLLHOOKSTRUCT) };
            let what = word.0 as u32;
            // What Ultron does itself is nothing to learn from.
            if (what == WM_LBUTTONDOWN || what == WM_RBUTTONDOWN) && (cfg!(test) || event.flags & LLMHF_INJECTED == 0) {
                tell(Seen::Click { x: event.pt.x, y: event.pt.y, right: what == WM_RBUTTONDOWN, window: unsafe { WindowFromPoint(event.pt) }.0 as isize });
            }
        }
        unsafe { CallNextHookEx(None, code, word, long) }
    }

    unsafe extern "system" fn keys(code: i32, word: WPARAM, long: LPARAM) -> LRESULT {
        if code >= 0 && (word.0 as u32 == WM_KEYDOWN || word.0 as u32 == WM_SYSKEYDOWN) {
            let event = unsafe { &*(long.0 as *const KBDLLHOOKSTRUCT) };
            if cfg!(test) || event.flags.0 & LLKHF_INJECTED.0 == 0 {
                let held = |key: u16| unsafe { GetAsyncKeyState(i32::from(key)) < 0 };
                let (ctrl, alt, shift, win) = (held(VK_CONTROL.0), held(VK_MENU.0), held(VK_SHIFT.0), held(VK_LWIN.0) || held(VK_RWIN.0));
                let code = event.vkCode as u16;
                if super::shortcut(code, ctrl, alt, shift, win).is_some() {
                    tell(Seen::Key { code, ctrl, alt, shift, win });
                } else if !matches!(code, 0x10..=0x12 | 0x14 | 0x5B | 0x5C | 0xA0..=0xA5) {
                    // Which letter it was is not passed on.
                    tell(Seen::Wrote);
                }
            }
        }
        unsafe { CallNextHookEx(None, code, word, long) }
    }

    /// Watches until `on` is off. The hooks are there only for that long.
    pub fn watch(to: Sender<Seen>, on: Arc<AtomicBool>) -> Result<(), String> {
        *TELL.lock().unwrap() = Some(to);
        let (ready, is_ready) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let module = GetModuleHandleW(None).ok().map(|m| HINSTANCE(m.0));
            let hooked = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0).and_then(|m| SetWindowsHookExW(WH_KEYBOARD_LL, Some(keys), module, 0).map(|k| (m, k)));
            let _ = ready.send(hooked.is_ok());
            if let Ok((mouse, keys)) = hooked {
                let mut message = MSG::default();
                while on.load(Ordering::Relaxed) {
                    while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&message);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                let _ = UnhookWindowsHookEx(mouse);
                let _ = UnhookWindowsHookEx(keys);
            }
            *TELL.lock().unwrap() = None;
        });
        if is_ready.recv_timeout(std::time::Duration::from_secs(3)) == Ok(true) { Ok(()) } else { Err("Windows does not let me watch right now.".into()) }
    }
}

#[cfg(windows)]
mod eyes {
    use std::{
        sync::{Mutex, atomic::{AtomicBool, Ordering}, mpsc::{Receiver, RecvTimeoutError}},
        time::{Duration, Instant},
    };

    use windows::{
        Win32::{
            Foundation::{CloseHandle, HWND, POINT},
            System::{
                Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
                Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
            },
            UI::{
                Accessibility::{
                    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationValuePattern, UIA_ComboBoxControlTypeId,
                    UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_PaneControlTypeId, UIA_TextPatternId, UIA_ValuePatternId, UIA_WindowControlTypeId,
                },
                WindowsAndMessaging::{GA_ROOT, GetAncestor, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, WindowFromPoint},
            },
        },
        core::PWSTR,
    };

    use super::{Learned, Seen, add, app_name, quoted, shortcut, written};
    use crate::gate::{self, Place, Verdict};

    fn place(window: HWND) -> Place {
        unsafe {
            let mut title = [0u16; 512];
            let length = GetWindowTextW(window, &mut title).max(0) as usize;
            let title = String::from_utf16_lossy(&title[..length]);
            let mut id = 0;
            GetWindowThreadProcessId(window, Some(&mut id));
            let mut app = String::new();
            if let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) {
                let mut path = [0u16; 1024];
                let mut length = path.len() as u32;
                if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length).is_ok() {
                    app = String::from_utf16_lossy(&path[..length as usize]).rsplit('\\').next().unwrap_or_default().to_string();
                }
                let _ = CloseHandle(process);
            }
            Place { app, title }
        }
    }

    /// A field's text; none if it is a password or looks like a secret.
    fn text_of(element: &IUIAutomationElement) -> Option<String> {
        unsafe {
            if element.CurrentIsPassword().ok()?.as_bool() {
                return None;
            }
            let label = format!("{} {}", element.CurrentName().ok()?, element.CurrentAutomationId().unwrap_or_default());
            if matches!(gate::write(&Place::default(), &label), Verdict::Refuse(_)) {
                return None;
            }
            if let Ok(value) = element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                return value.CurrentValue().ok().map(|v| v.to_string());
            }
            let text = element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?;
            text.DocumentRange().ok()?.GetText(20_000).ok().map(|t| t.to_string())
        }
    }

    /// The field being written in.
    struct Field {
        element: IUIAutomationElement,
        place: Place,
        before: String,
        now: String,
        keys: usize,
        secret: bool,
    }

    /// What was clicked.
    struct Found {
        place: Place,
        name: String,
        is_field: bool,
    }

    enum Looked {
        Click { x: i32, y: i32, right: bool, found: Option<Found> },
        Wrote,
        Key { code: u16, ctrl: bool, alt: bool, shift: bool, win: bool, place: Place },
    }

    fn eyes() -> Option<IUIAutomation> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()
        }
    }

    /// What is at a point, if it still belongs to the window that was clicked:
    /// a click may close it, and then something else is there.
    fn at_point(automation: &IUIAutomation, x: i32, y: i32, window: isize) -> Option<Found> {
        unsafe {
            let point = POINT { x, y };
            let clicked = HWND(window as *mut _);
            let place = place(GetAncestor(clicked, GA_ROOT));
            let mut name = String::new();
            let mut element = automation.ElementFromPoint(point).ok();
            let mut is_field = false;
            let walker = automation.ControlViewWalker().ok();
            for _ in 0..4 {
                let Some(one) = &element else { break };
                let kind = one.CurrentControlType().unwrap_or_default();
                is_field |= [UIA_EditControlTypeId, UIA_DocumentControlTypeId].contains(&kind);
                if [UIA_WindowControlTypeId, UIA_PaneControlTypeId].contains(&kind) {
                    break;
                }
                name = one.CurrentName().map(|n| n.to_string()).unwrap_or_default().trim().to_string();
                if !name.is_empty() {
                    break;
                }
                element = walker.as_ref().and_then(|w| w.GetParentElement(one).ok());
            }
            (WindowFromPoint(point) == clicked).then_some(Found { place, name, is_field })
        }
    }

    /// Looks at once at what is clicked, while the text of fields, which takes
    /// longer, is read by another.
    fn look(automation: &IUIAutomation, seen: Seen) -> Looked {
        match seen {
            Seen::Click { x, y, right, window } => Looked::Click { x, y, right, found: at_point(automation, x, y, window) },
            Seen::Wrote => Looked::Wrote,
            Seen::Key { code, ctrl, alt, shift, win } => Looked::Key { code, ctrl, alt, shift, win, place: place(unsafe { GetAncestor(GetForegroundWindow(), GA_ROOT) }) },
        }
    }

    struct Eyes<'a> {
        automation: IUIAutomation,
        learned: &'a Mutex<Learned>,
        field: Option<Field>,
        last_click: Option<(i32, i32, Instant)>,
    }

    impl Eyes<'_> {
        /// Looks which field has the cursor. Seen before anything is written, its
        /// old text is known.
        fn focus(&mut self) {
            unsafe {
                let Ok(element) = self.automation.GetFocusedElement() else { return };
                if self.field.as_ref().is_some_and(|f| self.automation.CompareElements(&f.element, &element).is_ok_and(|same| same.as_bool())) {
                    return;
                }
                self.finish();
                let kind = element.CurrentControlType().unwrap_or_default();
                if ![UIA_EditControlTypeId, UIA_DocumentControlTypeId, UIA_ComboBoxControlTypeId].contains(&kind) {
                    return;
                }
                let text = text_of(&element);
                let place = place(GetAncestor(GetForegroundWindow(), GA_ROOT));
                self.field = Some(Field { element, place, before: text.clone().unwrap_or_default(), now: text.clone().unwrap_or_default(), keys: 0, secret: text.is_none() });
            }
        }

        /// `still_there`: the user has not done anything else since.
        fn wrote(&mut self, still_there: bool) {
            if still_there || self.field.is_none() {
                self.focus();
            }
            let Some(field) = &mut self.field else { return };
            field.keys += 1;
            if field.secret {
                return;
            }
            match text_of(&field.element) {
                // A chat empties its box when the message is sent.
                Some(text) if !text.is_empty() || field.now.is_empty() => field.now = text,
                Some(_) => {}
                None => field.secret = true,
            }
        }

        /// The user is done with a field: what was written becomes a step.
        fn finish(&mut self) {
            let Some(mut field) = self.field.take() else { return };
            if field.keys == 0 || field.place.is_ultron() {
                return;
            }
            let mut learned = self.learned.lock().unwrap();
            if field.secret {
                learned.left_out.push("a password or code you typed".into());
                return;
            }
            if let Some(text) = text_of(&field.element).filter(|t| !t.is_empty()) {
                field.now = text;
            }
            let text = written(&field.before, &field.now).trim_end_matches(['\r', '\n']).replace('\r', "\n");
            if !text.is_empty() {
                add(&mut learned, &app_name(&field.place.app, &field.place.title), format!("type {}", quoted(&text)));
            }
        }

        fn click(&mut self, x: i32, y: i32, right: bool, found: Option<Found>) {
            self.finish();
            let Some(Found { place, name, is_field }) = found else {
                self.learned.lock().unwrap().left_out.push("a click on something that was gone too soon".into());
                return;
            };
            if place.is_ultron() {
                return;
            }
            let twice = self.last_click.is_some_and(|(a, b, at)| (a - x).abs() < 5 && (b - y).abs() < 5 && at.elapsed() < Duration::from_millis(550));
            self.last_click = (!twice).then(|| (x, y, Instant::now()));
            let mut learned = self.learned.lock().unwrap();
            let app = app_name(&place.app, &place.title);
            if right {
                learned.left_out.push("a right click".into());
            } else if twice {
                add(&mut learned, &app, "press enter".into());
            } else if !name.is_empty() && name.chars().count() <= 120 {
                add(&mut learned, &app, format!("press {}", quoted(&name)));
            } else if !is_field {
                learned.left_out.push(if app.is_empty() { "a click on something without a name".into() } else { format!("a click in {app} on something without a name") });
            }
        }

        fn key(&mut self, keys: &str, place: &Place) {
            self.finish();
            if place.is_ultron() {
                return;
            }
            add(&mut self.learned.lock().unwrap(), &app_name(&place.app, &place.title), format!("press {keys}"));
        }
    }

    pub fn learn(seen: &Receiver<Seen>, on: &AtomicBool, learned: &Mutex<Learned>) {
        let (tell, looked) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let Some(automation) = eyes() else {
                    learned.lock().unwrap().left_out.push("everything, as Windows does not tell me what is on screen".into());
                    return;
                };
                let mut eyes = Eyes { automation, learned, field: None, last_click: None };
                let mut next: Option<Looked> = None;
                loop {
                    match next.take().map_or_else(|| looked.recv_timeout(Duration::from_millis(150)), Ok) {
                        Ok(Looked::Click { x, y, right, found }) => eyes.click(x, y, right, found),
                        Ok(Looked::Wrote) => {
                            // Of many letters only the last needs a look.
                            loop {
                                match looked.try_recv() {
                                    Ok(Looked::Wrote) => {}
                                    Ok(other) => {
                                        next = Some(other);
                                        break;
                                    }
                                    Err(_) => break,
                                }
                            }
                            eyes.wrote(next.is_none());
                        }
                        Ok(Looked::Key { code, ctrl, alt, shift, win, place }) => {
                            // Moving and correcting inside a field is part of writing it.
                            let inside = !ctrl && !alt && !win && matches!(code, 0x21..=0x28 | 0x2E) && eyes.field.is_some();
                            if inside {
                                eyes.wrote(true);
                            } else if let Some(keys) = shortcut(code, ctrl, alt, shift, win) {
                                eyes.key(&keys, &place);
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => eyes.focus(),
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
                eyes.finish();
            });
            let Some(automation) = self::eyes() else { return };
            loop {
                match seen.recv_timeout(Duration::from_millis(200)) {
                    Ok(one) => {
                        let _ = tell.send(look(&automation, one));
                    }
                    Err(_) if !on.load(Ordering::Relaxed) => break,
                    Err(_) => {}
                }
            }
            drop(tell);
        });
    }
}

#[cfg(not(windows))]
mod hooks {
    pub fn watch(_: std::sync::mpsc::Sender<super::Seen>, _: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Result<(), String> {
        Err("Only on Windows.".into())
    }
}

#[cfg(not(windows))]
mod eyes {
    pub fn learn(_: &std::sync::mpsc::Receiver<super::Seen>, _: &std::sync::atomic::AtomicBool, _: &std::sync::Mutex<super::Learned>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_steps_by_app() {
        let mut learned = Learned::default();
        add(&mut learned, "Notepad", "press \"File\"".into());
        add(&mut learned, "Notepad", format!("type {}", quoted("say \"hi\"")));
        add(&mut learned, "Chrome", "press ctrl+t".into());
        assert_eq!(learned.steps, [
            Step::Say("open Notepad".into()),
            Step::Act { app: "Notepad".into(), commands: vec!["press \"File\"".into(), "type \"say \\\"hi\\\"\"".into()] },
            Step::Say("open Chrome".into()),
            Step::Act { app: "Chrome".into(), commands: vec!["press ctrl+t".into()] },
        ]);
    }

    #[test]
    fn finds_what_was_written() {
        assert_eq!(written("", "hello"), "hello");
        assert_eq!(written("Dear Sir, bye", "Dear Sir, thanks, bye"), "thanks, ");
        assert_eq!(written("नमस्ते", "नमस्ते दुनिया"), " दुनिया");
        assert_eq!(written("same", "same"), "");
    }

    #[test]
    fn a_letter_is_no_shortcut() {
        assert_eq!(shortcut(0x41, false, false, true, false), None);
        assert_eq!(shortcut(0x53, true, false, false, false).as_deref(), Some("ctrl+s"));
        assert_eq!(shortcut(0x0D, false, false, false, false).as_deref(), Some("enter"));
        assert_eq!(app_name("ApplicationFrameHost.exe", "Calculator"), "Calculator");
        assert_eq!(app_name("notepad.exe", "x - Notepad"), "Notepad");
    }

    /// Watches a window that works by itself: ULTRON_WATCH_TEST is its script.
    #[test]
    #[ignore = "uses the mouse and keyboard on a window of its own"]
    fn watches_a_window() {
        // As the program itself does when it starts.
        crate::winctl::real_pixels();
        let watcher = Watcher::default();
        watcher.start().unwrap();
        let script = std::env::var("ULTRON_WATCH_TEST").unwrap();
        let out = std::process::Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", &script]).output().unwrap();
        println!("window: {}", String::from_utf8_lossy(&out.stdout));
        let (steps, remark) = watcher.stop();
        println!("{}\nremark:{remark}", serde_json::to_string_pretty(&steps).unwrap());
        assert!(!serde_json::to_string(&steps).unwrap().contains("hush4711"));
    }
}

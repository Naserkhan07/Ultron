//! Ultron as a desktop app: its own window, with the agent running behind it.
//!
//! Closing the window stops the agent. Arguments are passed on to the agent.
//!
//! The companion is a second, small window: the face floating over other apps
//! while the user talks. The page asks for it and closes it with short
//! messages (`Ask`); Ctrl+Shift+Space does the same from anywhere.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::platform::windows::{EventLoopBuilderExtWindows, WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Window, WindowBuilder};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_LBUTTON, VK_RBUTTON, VK_SPACE,
};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CLOAKED, DWMWA_COLOR_NONE};
use windows_sys::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_OR};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetTopWindow, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, SetForegroundWindow, SetWindowLongW, SetWindowPos,
    GWL_EXSTYLE, GWL_STYLE, GW_HWNDNEXT, MSG, SM_SWAPBUTTON, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    STYLESTRUCT, WM_HOTKEY, WM_NCACTIVATE, WM_NCPAINT, WM_STYLECHANGING, WS_CAPTION, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};
use wry::{NewWindowResponse, PageLoadEvent, WebContext, WebView, WebViewBuilder};

const PORT: u16 = 8088;
/// Keeps the agent from opening a console window of its own.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data = data_dir(&args);
    let port = value(&args, "--port").and_then(|p| p.parse().ok()).unwrap_or(PORT);
    let url = format!("http://127.0.0.1:{port}/");

    // An agent that is already running is shown, and left running on close.
    let started = if listening(port) { Ok(None) } else { start(&args, &data, port).map(Some) };
    let (agent, problem) = match started {
        Ok(agent) => (agent, None),
        Err(problem) => (None, Some(problem)),
    };
    let agent: Agent = Arc::new(Mutex::new(agent));
    let (watched, folder) = (agent.clone(), data.clone());
    std::thread::spawn(move || watch(watched, args, folder, port));
    if let Err(e) = window(&url, &data, agent, problem) {
        eprintln!("cannot open the window: {e}");
    }
}

/// Size of the companion at first; it follows what it shows.
const COMPANION: (f64, f64) = (224.0, 210.0);

/// What the pages and the shortcut ask of the windows.
#[derive(Debug, PartialEq)]
enum Ask {
    /// Show the companion, going on with a chat if one is named.
    Float(String),
    /// Close the companion and show the main window with its chat.
    Restore(String),
    /// Close the companion and leave the main window where it is.
    Hide,
    Size(f64, f64),
    /// What of the companion shows something: boxes as left, top, right and bottom in its page.
    Shape(Vec<[i32; 4]>),
    /// Move the companion with the mouse, held at this point of its page.
    Drag(f64, f64),
    /// The user types to the companion, or has finished.
    Keys(bool),
    Toggle,
}

impl Ask {
    fn read(message: &str) -> Option<Ask> {
        let (what, rest) = message.split_once(':').unwrap_or((message, ""));
        // A chat id ends up in an address and a script.
        let chat: String = rest.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(64).collect();
        match what {
            "float" => Some(Ask::Float(chat)),
            "restore" => Some(Ask::Restore(chat)),
            "hide" => Some(Ask::Hide),
            "keys" => Some(Ask::Keys(rest == "on")),
            "size" | "drag" => {
                let (x, y) = rest.split_once(',')?;
                let number = |n: &str| n.parse().ok().filter(|n: &f64| n.is_finite());
                let (x, y) = (number(x)?, number(y)?);
                Some(if what == "drag" { Ask::Drag(x, y) } else { Ask::Size(x.clamp(180.0, 420.0), y.clamp(120.0, 640.0)) })
            }
            "shape" => {
                let side = |n: &str| n.parse().ok().filter(|n: &i32| n.abs() < 4000);
                let boxes: Option<Vec<[i32; 4]>> = rest
                    .split(';')
                    .take(400)
                    .map(|b| b.split(',').map(side).collect::<Option<Vec<i32>>>()?.try_into().ok())
                    .collect();
                boxes.map(Ask::Shape)
            }
            _ => None,
        }
    }
}

/// A page of Ultron's own in `window`. Other links go to the browser.
fn page<'a>(context: &'a mut WebContext, own: &str, asks: EventLoopProxy<Ask>) -> WebViewBuilder<'a> {
    let own = own.to_string();
    WebViewBuilder::new_with_web_context(context)
        .with_clipboard(true)
        .with_on_page_load_handler(|event, page| {
            if matches!(event, PageLoadEvent::Finished) {
                println!("page loaded: {page}");
            }
        })
        .with_navigation_handler(move |to| {
            if to.starts_with(&own) || to.starts_with("data:") || to.starts_with("about:") {
                return true;
            }
            open_outside(&to);
            false
        })
        .with_new_window_req_handler(|to, _| {
            open_outside(&to);
            NewWindowResponse::Deny
        })
        .with_ipc_handler(move |message| {
            if let Some(ask) = Ask::read(message.body()) {
                let _ = asks.send_event(ask);
            }
        })
}

fn is_ours(window: HWND) -> bool {
    let mut owner = 0;
    unsafe { GetWindowThreadProcessId(window, &mut owner) };
    owner == std::process::id()
}

/// A new web view takes the keyboard. Give it back to the app the user was
/// in: the topmost window that is not ours.
fn give_back_keyboard() {
    unsafe {
        if !is_ours(GetForegroundWindow()) {
            return;
        }
        let mut window = GetTopWindow(std::ptr::null_mut());
        while !window.is_null() {
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
            // Nor one that is always on top, like the small window of a meeting.
            let tool = GetWindowLongW(window, GWL_EXSTYLE) as u32 & (WS_EX_TOOLWINDOW | WS_EX_TOPMOST) != 0;
            if IsWindowVisible(window) != 0 && IsIconic(window) == 0 && cloaked == 0 && !tool && GetWindowTextLengthW(window) > 0 && !is_ours(window) {
                SetForegroundWindow(window);
                return;
            }
            window = GetWindow(window, GW_HWNDNEXT);
        }
    }
}

/// The companion never takes the keyboard, except while the user types to it.
/// `before` is the window they came from, which gets the keyboard back.
fn keyboard(page: &WebView, window: &Window, on: bool, before: &mut isize) {
    let front = unsafe { GetForegroundWindow() };
    if on {
        if !is_ours(front) {
            *before = front as isize;
        }
        window.set_focusable(true);
        window.set_focus();
        let _ = page.focus();
        return;
    }
    let back = std::mem::take(before) as HWND;
    // Unless the user has gone to another window by themselves.
    if is_ours(front) {
        unsafe {
            if !back.is_null() && IsWindow(back) != 0 && IsIconic(back) == 0 {
                SetForegroundWindow(back);
            } else {
                give_back_keyboard();
            }
        }
    }
    window.set_focusable(false);
}

/// Makes the companion as large as it needs, with its middle where it was.
fn resize(window: &Window, width: f64, height: f64) {
    let scale = window.scale_factor();
    let (width, height) = ((width * scale).round() as i32, (height * scale).round() as i32);
    let mut now = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        GetWindowRect(window.hwnd() as _, &mut now);
        if (now.right - now.left, now.bottom - now.top) != (width, height) {
            let left = now.left + (now.right - now.left - width) / 2;
            SetWindowPos(window.hwnd() as _, std::ptr::null_mut(), left, now.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

/// Moves the companion with the mouse until the button is let go. Windows' own
/// way draws an empty box in its place when "Show window contents while
/// dragging" is off.
fn drag(window: &Window, x: f64, y: f64) {
    let scale = window.scale_factor();
    let (x, y) = ((x * scale).round() as i32, (y * scale).round() as i32);
    let window = window.hwnd();
    std::thread::spawn(move || unsafe {
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        let mut last = None;
        while GetAsyncKeyState(i32::from(button)) < 0 {
            let mut to = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut to) != 0 && last != Some((to.x, to.y)) {
                last = Some((to.x, to.y));
                // Fails once the window is closed, and then there is nothing to move.
                if SetWindowPos(window as _, std::ptr::null_mut(), to.x - x, to.y - y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) == 0 {
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    });
}

/// Cuts a window to these boxes of its page. What is outside them is not there:
/// nothing is drawn, and clicks go to the app underneath.
fn cut(window: &Window, boxes: &[[i32; 4]]) {
    let (Ok(page), Ok(corner)) = (window.inner_position(), window.outer_position()) else { return };
    let (dx, dy) = (page.x - corner.x, page.y - corner.y);
    let scale = window.scale_factor();
    let down = |n: i32| (f64::from(n) * scale).floor() as i32;
    let up = |n: i32| (f64::from(n) * scale).ceil() as i32;
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for &[left, top, right, bottom] in boxes {
            let one = CreateRectRgn(down(left) + dx, down(top) + dy, up(right) + dx, up(bottom) + dy);
            CombineRgn(all, all, one, RGN_OR);
            DeleteObject(one);
        }
        // The window owns it from here on, unless it was not taken.
        if SetWindowRgn(window.hwnd() as _, all, 1) == 0 {
            DeleteObject(all);
        }
    }
}

/// A window cut to a shape gets an old title bar painted into it if it has one,
/// even a hidden one, and tao gives its windows a hidden one. This takes the
/// title bar out of every style the window is given, and paints no frame.
unsafe extern "system" fn without_title_bar(window: HWND, message: u32, w: usize, l: isize, _id: usize, _data: usize) -> isize {
    /// Two messages of Windows' themes that paint a title bar; they have no public name.
    const DRAW_CAPTION: u32 = 0xAE;
    const DRAW_FRAME: u32 = 0xAF;
    match message {
        WM_NCPAINT | DRAW_CAPTION | DRAW_FRAME => return 0,
        // Told not to paint, it still has to learn whether it is active.
        WM_NCACTIVATE => return DefSubclassProc(window, message, w, -1),
        WM_STYLECHANGING if w as i32 == GWL_STYLE => {
            let style = &mut *(l as *mut STYLESTRUCT);
            style.styleNew = style.styleNew & !(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX) | WS_POPUP;
            return 0;
        }
        _ => {}
    }
    DefSubclassProc(window, message, w, l)
}

/// The face over other apps: no frame, always on top, and it never takes the
/// keyboard from the app the user is in.
fn companion(
    target: &EventLoopWindowTarget<Ask>,
    context: &mut WebContext,
    url: &str,
    chat: &str,
    asks: EventLoopProxy<Ask>,
) -> Result<(WebView, Window), String> {
    let (width, height) = COMPANION;
    let left = target.primary_monitor().map_or(400.0, |m| {
        let scale = m.scale_factor();
        f64::from(m.position().x) / scale + (f64::from(m.size().width) / scale - width) / 2.0
    });
    let window = WindowBuilder::new()
        .with_title("Ultron companion")
        .with_inner_size(LogicalSize::new(width, height))
        .with_position(LogicalPosition::new(left, 6.0))
        .with_decorations(false)
        .with_undecorated_shadow(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_always_on_top(true)
        .with_skip_taskbar(true)
        .with_focusable(false)
        .with_focused(false)
        .build(target)
        .map_err(|e| e.to_string())?;
    // The face is not in the pictures Ultron takes of the screen (an idea of
    // DeskDive's): it would otherwise show up in every one.
    // A debug build leaves it in, to check how it looks.
    unsafe {
        if !cfg!(debug_assertions) {
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowDisplayAffinity(
                window.hwnd() as _,
                windows_sys::Win32::UI::WindowsAndMessaging::WDA_EXCLUDEFROMCAPTURE,
            );
        }
        SetWindowSubclass(window.hwnd() as _, Some(without_title_bar), 1, 0);
        let style = GetWindowLongW(window.hwnd() as _, GWL_STYLE);
        SetWindowLongW(window.hwnd() as _, GWL_STYLE, style);
        let same = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(window.hwnd() as _, std::ptr::null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | same);
        // Windows 11 draws a thin line around every window, this one too.
        let none = DWMWA_COLOR_NONE;
        DwmSetWindowAttribute(window.hwnd() as _, DWMWA_BORDER_COLOR as u32, (&raw const none).cast(), 4);
    }
    let webview = page(context, url, asks)
        .with_transparent(true)
        .with_focused(false)
        .with_url(format!("{url}?companion=1&chat={chat}"))
        .build(&window)
        .map_err(|e| e.to_string())?;
    Ok((webview, window))
}

/// The agent started here. Empty once the window is closed, or if it was
/// running before.
type Agent = Arc<Mutex<Option<Child>>>;

/// Starts the agent again if it ever stops by itself, but gives up when it
/// keeps stopping.
fn watch(agent: Agent, args: Vec<String>, data: PathBuf, port: u16) {
    const TRIES: usize = 5;
    let mut tries = 0;
    while tries < TRIES {
        std::thread::sleep(Duration::from_millis(500));
        let running = match agent.lock().unwrap().as_mut() {
            None => return,
            Some(child) => matches!(child.try_wait(), Ok(None)),
        };
        if running {
            continue;
        }
        tries += 1;
        // Not while holding the lock: closing the window must not wait for it.
        let Ok(mut next) = start(&args, &data, port) else { continue };
        let mut held = agent.lock().unwrap();
        if held.is_none() {
            let _ = next.kill();
            return;
        }
        *held = Some(next);
    }
}

fn window(url: &str, data: &Path, agent: Agent, problem: Option<String>) -> Result<(), String> {
    let mut builder = EventLoopBuilder::<Ask>::with_user_event();
    let hotkey: std::sync::Arc<std::sync::OnceLock<EventLoopProxy<Ask>>> = Default::default();
    let pressed = hotkey.clone();
    builder.with_msg_hook(move |message| {
        let message = unsafe { &*(message as *const MSG) };
        if message.message == WM_HOTKEY {
            if let Some(asks) = pressed.get() {
                let _ = asks.send_event(Ask::Toggle);
            }
            return true;
        }
        false
    });
    let event_loop = builder.build();
    let asks = event_loop.create_proxy();
    let _ = hotkey.set(asks.clone());
    // If another program has this shortcut, the button still works.
    unsafe { RegisterHotKey(std::ptr::null_mut(), 1, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(VK_SPACE)) };

    let main = WindowBuilder::new()
        .with_title("Ultron")
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(720.0, 500.0))
        .build(&event_loop)
        .map_err(|e| e.to_string())?;

    // Both windows share it, and with it the microphone permission.
    let mut context = WebContext::new(Some(data.join("window")));
    let ready = problem.is_none();
    let builder = page(&mut context, url, asks.clone());
    let builder = match &problem {
        Some(problem) => builder.with_html(format!(
            "<body style='font:16px Segoe UI;padding:40px'><h2>Ultron could not start</h2><p>{}</p><p>Details: {}</p>",
            escape(problem),
            escape(&data.join("ultron.log").display().to_string()),
        )),
        None => builder.with_url(url),
    };
    let webview = builder
        .build(&main)
        .map_err(|e| format!("Microsoft Edge WebView2 is needed: {e}"))?;

    let url = url.to_string();
    let mut floating: Option<(WebView, Window)> = None;
    let mut just_opened = false;
    let mut typed_from = 0isize;
    event_loop.run(move |event, target, control| {
        *control = ControlFlow::Wait;
        match event {
            Event::UserEvent(ask) => {
                let ask = match ask {
                    // The page knows which chat is open, so it does the rest.
                    Ask::Toggle if !ready => return,
                    Ask::Toggle => {
                        let page = floating.as_ref().map_or(&webview, |(page, _)| page);
                        let _ = page.evaluate_script("window.dispatchEvent(new Event('ultron:toggle'))");
                        return;
                    }
                    ask => ask,
                };
                match ask {
                    Ask::Float(chat) if floating.is_none() && ready => match companion(target, &mut context, &url, &chat, asks.clone()) {
                        Ok(made) => {
                            floating = Some(made);
                            just_opened = true;
                            main.set_minimized(true);
                        }
                        Err(e) => eprintln!("cannot open the companion: {e}"),
                    },
                    Ask::Restore(chat) => {
                        // Closing it also lets go of the microphone.
                        floating = None;
                        main.set_minimized(false);
                        main.set_focus();
                        let _ = webview.evaluate_script(&format!(
                            "window.dispatchEvent(new CustomEvent('ultron:chat', {{ detail: '{chat}' }}))"
                        ));
                    }
                    Ask::Hide => {
                        floating = None;
                        let _ = webview.evaluate_script("window.dispatchEvent(new Event('ultron:quiet'))");
                    }
                    Ask::Size(width, height) => {
                        if let Some((_, window)) = &floating {
                            resize(window, width, height);
                        }
                        // Its first size means that the page is up.
                        if std::mem::take(&mut just_opened) {
                            give_back_keyboard();
                        }
                    }
                    Ask::Shape(boxes) => {
                        if let Some((_, window)) = &floating {
                            cut(window, &boxes);
                        }
                    }
                    Ask::Drag(x, y) => {
                        if let Some((_, window)) = &floating {
                            drag(window, x, y);
                        }
                    }
                    Ask::Keys(on) => {
                        if let Some((page, window)) = &floating {
                            keyboard(page, window, on, &mut typed_from);
                        }
                    }
                    _ => {}
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. } => {
                if window_id != main.id() {
                    floating = None;
                    main.set_minimized(false);
                    return;
                }
                floating = None;
                let stopped = agent.lock().unwrap().take();
                if let Some(mut child) = stopped {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                *control = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}

/// Runs the agent without a window and waits until it answers.
fn start(args: &[String], data: &Path, port: u16) -> Result<Child, String> {
    // The agent's folder is the one around this program, so the whole project
    // can be moved; the folder it was built in is the fallback.
    let here = std::env::current_exe().unwrap_or_default();
    let home = here.ancestors().find(|dir| dir.join("target").join("release").join("ultron-agent.exe").is_file())
        .or(Path::new(env!("CARGO_MANIFEST_DIR")).parent())
        .ok_or("cannot find the agent's folder")?;
    let agent = home.join("target").join("release").join("ultron-agent.exe");
    std::fs::create_dir_all(data).map_err(|e| format!("cannot make {}: {e}", data.display()))?;
    // Kept once, to see why the last run ended.
    let _ = std::fs::rename(data.join("ultron.log"), data.join("ultron.previous.log"));
    let log = std::fs::File::create(data.join("ultron.log")).map_err(|e| e.to_string())?;
    let errors = log.try_clone().map_err(|e| e.to_string())?;
    let mut child = Command::new(&agent)
        .args(args)
        // The web page, speech models and tools are found from here.
        .current_dir(home)
        .stdout(log)
        .stderr(errors)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", agent.display()))?;

    for _ in 0..300 {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Err(format!("The agent stopped while starting ({status})"));
        }
        if listening(port) {
            return Ok(child);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    Err("The agent did not start within 30 seconds".into())
}

/// The value given as `--name value` or `--name=value`.
fn value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().enumerate().find_map(|(i, a)| match a.strip_prefix(name) {
        Some("") => args.get(i + 1).map(String::as_str),
        Some(rest) => rest.strip_prefix('='),
        None => None,
    })
}

fn data_dir(args: &[String]) -> PathBuf {
    value(args, "--data-dir")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("ULTRON_AGENT_DATA_DIR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".ultron"))
}

fn listening(port: u16) -> bool {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&address, Duration::from_millis(500)).is_ok()
}

/// Web links open in the default browser. Nothing else is opened.
fn open_outside(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://") {
        // Not through cmd, which would read `&` in a link as a second command.
        let _ = Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_page_asks() {
        assert_eq!(Ask::read("float:ab-12"), Some(Ask::Float("ab-12".into())));
        assert_eq!(Ask::read("restore:x');alert(1)//"), Some(Ask::Restore("xalert1".into())));
        assert_eq!(Ask::read("hide:"), Some(Ask::Hide));
        assert_eq!((Ask::read("keys:on"), Ask::read("keys:off")), (Some(Ask::Keys(true)), Some(Ask::Keys(false))));
        assert_eq!(Ask::read("size:300,9000"), Some(Ask::Size(300.0, 640.0)));
        assert_eq!(Ask::read("drag:88,-4"), Some(Ask::Drag(88.0, -4.0)));
        assert_eq!(Ask::read("shape:0,-4,20,30;5,6,7,8"), Some(Ask::Shape(vec![[0, -4, 20, 30], [5, 6, 7, 8]])));
        for nothing in ["", "toggle", "drag", "shape:", "shape:1,2,3", "shape:1,2,3,x", "shape:1,2,3,99999", "size:300,NaN", "size:300", "run:cmd"] {
            assert_eq!(Ask::read(nothing), None, "{nothing}");
        }
    }
}

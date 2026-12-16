//! Ultron as a desktop app: its own window, with the agent running behind it.
//!
//! Closing the window stops the agent. Arguments are passed on to the agent.
//!
//! The companion is a second, small window: the orb floating over other apps
//! while the user talks. The page asks for it and closes it with short
//! messages (`Ask`); Ctrl+Shift+Space does the same from anywhere.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Duration;

use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::platform::windows::{EventLoopBuilderExtWindows, WindowBuilderExtWindows};
use tao::window::{Window, WindowBuilder};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_SPACE};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetTopWindow, GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, SetForegroundWindow, GWL_EXSTYLE, GW_HWNDNEXT, MSG, WM_HOTKEY, WS_EX_TOOLWINDOW,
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
    if let Err(e) = window(&url, &data, agent, problem) {
        eprintln!("cannot open the window: {e}");
    }
}

/// Width of the companion; its height follows what it shows.
const COMPANION: (f64, f64) = (420.0, 210.0);

/// What the pages and the shortcut ask of the windows.
#[derive(Debug, PartialEq)]
enum Ask {
    /// Show the companion, going on with a chat if one is named.
    Float(String),
    /// Close the companion and show the main window with its chat.
    Restore(String),
    Height(f64),
    Drag,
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
            "height" => rest.parse().ok().filter(|h: &f64| h.is_finite()).map(|h| Ask::Height(h.clamp(120.0, 640.0))),
            "drag" => Some(Ask::Drag),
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
            let tool = GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
            if IsWindowVisible(window) != 0 && IsIconic(window) == 0 && cloaked == 0 && !tool && GetWindowTextLengthW(window) > 0 && !is_ours(window) {
                SetForegroundWindow(window);
                return;
            }
            window = GetWindow(window, GW_HWNDNEXT);
        }
    }
}

/// The orb over other apps: no frame, always on top, and it never takes the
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
    let webview = page(context, url, asks)
        .with_transparent(true)
        .with_focused(false)
        .with_url(format!("{url}?companion=1&chat={chat}"))
        .build(&window)
        .map_err(|e| e.to_string())?;
    Ok((webview, window))
}

fn window(url: &str, data: &Path, mut agent: Option<Child>, problem: Option<String>) -> Result<(), String> {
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
                    Ask::Height(height) => {
                        if let Some((_, window)) = &floating {
                            window.set_inner_size(LogicalSize::new(COMPANION.0, height));
                        }
                        // Its first size means that the page is up.
                        if std::mem::take(&mut just_opened) {
                            give_back_keyboard();
                        }
                    }
                    Ask::Drag => {
                        if let Some((_, window)) = &floating {
                            let _ = window.drag_window();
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
                if let Some(mut child) = agent.take() {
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
        assert_eq!(Ask::read("height:9000"), Some(Ask::Height(640.0)));
        assert_eq!(Ask::read("drag"), Some(Ask::Drag));
        for nothing in ["", "toggle", "height:NaN", "height:", "run:cmd"] {
            assert_eq!(Ask::read(nothing), None, "{nothing}");
        }
    }
}

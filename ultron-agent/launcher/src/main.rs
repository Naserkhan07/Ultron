//! Ultron as a desktop app: its own window, with the agent running behind it.
//!
//! Closing the window stops the agent. Arguments are passed on to the agent.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Duration;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::{NewWindowResponse, PageLoadEvent, WebContext, WebViewBuilder};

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

fn window(url: &str, data: &Path, mut agent: Option<Child>, problem: Option<String>) -> Result<(), String> {
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Ultron")
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(720.0, 500.0))
        .build(&event_loop)
        .map_err(|e| e.to_string())?;

    let mut context = WebContext::new(Some(data.join("window")));
    let own = url.to_string();
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_clipboard(true)
        .with_on_page_load_handler(|event, page| {
            if matches!(event, PageLoadEvent::Finished) {
                println!("page loaded: {page}");
            }
        })
        // The window only ever shows the app; other links go to the browser.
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
        });
    let builder = match &problem {
        Some(problem) => builder.with_html(format!(
            "<body style='font:16px Segoe UI;padding:40px'><h2>Ultron could not start</h2><p>{}</p><p>Details: {}</p>",
            escape(problem),
            escape(&data.join("ultron.log").display().to_string()),
        )),
        None => builder.with_url(url),
    };
    let webview = builder
        .build(&window)
        .map_err(|e| format!("Microsoft Edge WebView2 is needed: {e}"))?;

    event_loop.run(move |event, _, control| {
        *control = ControlFlow::Wait;
        let _ = &webview;
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            if let Some(mut child) = agent.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            *control = ControlFlow::Exit;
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

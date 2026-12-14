//! Browser control in Rust: Ultron drives its own Chrome or Edge window over
//! the DevTools protocol. The browser runs with a separate profile under the
//! data folder, so the user's own logins and cookies are not in reach, and
//! the debugging port listens on this computer only.
//!
//! Every action but reading the current page and listing tabs asks first.
//! Password and card fields are refused outright, so Ultron never fills in
//! credentials or payment details.

use std::{path::PathBuf, time::Duration};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub const NAME: &str = "browser";
const PORT: u16 = 9333;
const MAX_TEXT: usize = 12_000;

const ACTIONS: &[&str] = &["open", "read", "elements", "click", "type", "press", "scroll", "back", "tabs", "switch_tab"];

pub fn needs_approval(args: &Value) -> bool {
    !matches!(args["action"].as_str(), Some("read" | "elements" | "tabs"))
}

pub fn definition() -> Value {
    json!({"type": "function", "function": {"name": NAME,
        "description": "Use Ultron's own browser window (separate profile, not the user's logins). open a URL; read the page text; elements lists links, buttons and fields with numbers; click or type into an element by number; press a key (enter, tab, escape); scroll; back; tabs; switch_tab. Read and elements first, then act. Never handles passwords or payment details.",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ACTIONS},
            "url": {"type": "string"},
            "element": {"type": "integer", "description": "Number from elements"},
            "text": {"type": "string"},
            "key": {"type": "string", "enum": ["enter", "tab", "escape"]},
            "amount": {"type": "integer", "description": "Screens to scroll; negative scrolls up"},
            "tab": {"type": "integer", "description": "Number from tabs"}},
            "required": ["action"]}}})
}

pub fn describe(args: &Value) -> String {
    let s = |k: &str| args[k].as_str().map(String::from).or_else(|| args[k].as_i64().map(|n| n.to_string())).unwrap_or_default();
    match args["action"].as_str().unwrap_or_default() {
        "open" => format!("open {}", s("url")),
        "click" => format!("click element {}", s("element")),
        "type" => format!("type into element {}: {}", s("element"), s("text")),
        "press" => format!("press {}", s("key")),
        a => a.replace('_', " "),
    }
}

fn program() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    [
        env("ProgramFiles").map(|p| p.join(r"Google\Chrome\Application\chrome.exe")),
        env("ProgramFiles(x86)").map(|p| p.join(r"Google\Chrome\Application\chrome.exe")),
        env("LOCALAPPDATA").map(|p| p.join(r"Google\Chrome\Application\chrome.exe")),
        env("ProgramFiles(x86)").map(|p| p.join(r"Microsoft\Edge\Application\msedge.exe")),
        env("ProgramFiles").map(|p| p.join(r"Microsoft\Edge\Application\msedge.exe")),
    ]
    .into_iter()
    .flatten()
    .find(|p| p.is_file())
}

pub struct Browser {
    profile: PathBuf,
    http: reqwest::Client,
}

impl Browser {
    pub fn new(data_dir: &std::path::Path) -> Self {
        Self { profile: data_dir.join("browser"), http: reqwest::Client::new() }
    }

    fn base() -> String {
        format!("http://127.0.0.1:{PORT}")
    }

    async fn pages(&self) -> Result<Vec<Value>, String> {
        let list: Vec<Value> = self.http.get(format!("{}/json/list", Self::base())).send().await
            .map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        Ok(list.into_iter().filter(|t| t["type"] == "page").collect())
    }

    /// Start the browser if it is not running and return its open pages.
    async fn ensure(&self) -> Result<Vec<Value>, String> {
        if let Ok(pages) = self.pages().await {
            return Ok(pages);
        }
        let exe = program().ok_or("Chrome or Edge is not installed")?;
        std::fs::create_dir_all(&self.profile).map_err(|e| e.to_string())?;
        std::process::Command::new(exe)
            .arg(format!("--remote-debugging-port={PORT}"))
            .arg("--remote-debugging-address=127.0.0.1")
            .arg(format!("--user-data-dir={}", self.profile.display()))
            .args(["--no-first-run", "--no-default-browser-check", "about:blank"])
            .spawn()
            .map_err(|e| format!("cannot start the browser: {e}"))?;
        for _ in 0..40 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if let Ok(pages) = self.pages().await
                && !pages.is_empty()
            {
                return Ok(pages);
            }
        }
        Err("the browser did not start".into())
    }

    /// The page Ultron works in: the first (most recently active) tab.
    async fn page(&self) -> Result<Value, String> {
        self.ensure().await?.into_iter().next().ok_or_else(|| "no browser tab is open".into())
    }

    pub async fn run(&self, args: &Value) -> Result<String, String> {
        let action = args["action"].as_str().ok_or("missing argument 'action'")?;
        if !ACTIONS.contains(&action) {
            return Err(format!("unknown action '{action}'"));
        }
        if action == "tabs" {
            let pages = self.ensure().await?;
            return Ok(pages.iter().enumerate()
                .map(|(i, p)| format!("{i}: {} — {}", p["title"].as_str().unwrap_or(""), p["url"].as_str().unwrap_or("")))
                .collect::<Vec<_>>().join("\n"));
        }
        if action == "switch_tab" {
            let pages = self.ensure().await?;
            let i = args["tab"].as_u64().ok_or("missing argument 'tab'")? as usize;
            let id = pages.get(i).and_then(|p| p["id"].as_str()).ok_or("no tab with that number")?;
            self.http.get(format!("{}/json/activate/{id}", Self::base())).send().await.map_err(|e| e.to_string())?;
            return Ok(format!("Switched to tab {i}"));
        }
        let page = self.page().await?;
        let ws = page["webSocketDebuggerUrl"].as_str().ok_or("the tab cannot be controlled")?;
        let mut cdp = Cdp::connect(ws).await?;
        match action {
            "open" => {
                let url = args["url"].as_str().ok_or("missing argument 'url'")?;
                let url = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
                if !(url.starts_with("http://") || url.starts_with("https://")) {
                    return Err("only http and https addresses can be opened".into());
                }
                cdp.call("Page.navigate", json!({"url": url})).await?;
                cdp.settle().await;
                cdp.eval("document.title").await.map(|t| format!("Opened {url} — {}", t.as_str().unwrap_or("")))
            }
            "back" => {
                cdp.eval("history.back()").await?;
                cdp.settle().await;
                Ok("Went back".into())
            }
            "read" => {
                let text = cdp.eval("location.href + '\\n' + document.title + '\\n\\n' + document.body.innerText").await?;
                Ok(crate::context::clip(text.as_str().unwrap_or(""), MAX_TEXT).to_string())
            }
            "elements" => {
                let list = cdp.eval(ELEMENTS_JS).await?;
                Ok(crate::context::clip(list.as_str().unwrap_or(""), MAX_TEXT).to_string())
            }
            "scroll" => {
                let amount = args["amount"].as_i64().unwrap_or(1).clamp(-20, 20);
                cdp.eval(&format!("window.scrollBy(0, {amount} * window.innerHeight * 0.9)")).await?;
                Ok(format!("Scrolled {amount}"))
            }
            "click" | "type" => {
                let n = args["element"].as_i64().ok_or("missing argument 'element'")?;
                let check = cdp.eval(&format!("({TARGET_JS})({n})")).await?;
                let state = check.as_str().unwrap_or("missing");
                match state {
                    "ok" => {}
                    "secret" => return Err("Refused: that is a password or payment field. Ultron never fills those in; the user must do it.".into()),
                    _ => return Err("no element with that number; run elements again".into()),
                }
                if action == "click" {
                    cdp.eval(&format!("document.querySelector('[data-ultron-id=\"{n}\"]').click()")).await?;
                    cdp.settle().await;
                    Ok(format!("Clicked element {n}"))
                } else {
                    let text = args["text"].as_str().ok_or("missing argument 'text'")?;
                    cdp.eval(&format!("(e => {{ e.focus(); if ('value' in e) e.value = ''; }})(document.querySelector('[data-ultron-id=\"{n}\"]'))")).await?;
                    cdp.call("Input.insertText", json!({"text": text})).await?;
                    Ok(format!("Typed {} characters into element {n}", text.chars().count()))
                }
            }
            "press" => {
                let (key, code, vk) = match args["key"].as_str().unwrap_or("enter") {
                    "tab" => ("Tab", "Tab", 9),
                    "escape" => ("Escape", "Escape", 27),
                    _ => ("Enter", "Enter", 13),
                };
                for kind in ["keyDown", "keyUp"] {
                    let mut event = json!({"type": kind, "key": key, "code": code, "windowsVirtualKeyCode": vk});
                    if kind == "keyDown" && key == "Enter" {
                        event["text"] = json!("\r");
                    }
                    cdp.call("Input.dispatchKeyEvent", event).await?;
                }
                cdp.settle().await;
                Ok(format!("Pressed {key}"))
            }
            _ => Err(format!("unknown action '{action}'")),
        }
    }
}

/// Numbers every visible link, button and field and lists them.
const ELEMENTS_JS: &str = r#"(() => {
  const sel = 'a[href], button, input:not([type=hidden]), textarea, select, [role=button], [role=link], [role=tab], [role=menuitem], [contenteditable=true]';
  const out = [location.href];
  let n = 0;
  for (const e of document.querySelectorAll(sel)) {
    const r = e.getBoundingClientRect();
    if (r.width < 2 || r.height < 2 || getComputedStyle(e).visibility === 'hidden') continue;
    n += 1;
    e.setAttribute('data-ultron-id', n);
    const label = (e.innerText || e.value || e.placeholder || e.getAttribute('aria-label') || e.title || e.name || '').trim().replace(/\s+/g, ' ').slice(0, 80);
    const kind = e.tagName.toLowerCase() + (e.type ? ':' + e.type : '');
    const where = r.top < 0 || r.top > innerHeight ? ' (off screen)' : '';
    out.push(n + ': ' + kind + ' "' + label + '"' + (e.href ? ' -> ' + e.href.slice(0, 120) : '') + where);
    if (n >= 300) break;
  }
  return out.join('\n');
})()"#;

/// "ok", "secret" for password and payment fields, or "missing".
const TARGET_JS: &str = r#"(n) => {
  const e = document.querySelector('[data-ultron-id="' + n + '"]');
  if (!e) return 'missing';
  const ac = (e.autocomplete || '').toLowerCase();
  const name = ((e.name || '') + ' ' + (e.id || '')).toLowerCase();
  if (e.type === 'password' || ac.startsWith('cc-') || ac.includes('password') || /card.?num|cvv|cvc|security.?code/.test(name)) return 'secret';
  e.scrollIntoView({block: 'center'});
  return 'ok';
}"#;

struct Cdp {
    socket: tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    next: u64,
}

impl Cdp {
    async fn connect(url: &str) -> Result<Self, String> {
        if !url.starts_with("ws://127.0.0.1") && !url.starts_with("ws://localhost") {
            return Err("refusing a browser connection that is not on this computer".into());
        }
        let (socket, _) = connect_async(url).await.map_err(|e| format!("cannot reach the browser: {e}"))?;
        Ok(Self { socket, next: 1 })
    }

    async fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next;
        self.next += 1;
        let request = json!({"id": id, "method": method, "params": params}).to_string();
        self.socket.send(Message::Text(request.into())).await.map_err(|e| e.to_string())?;
        let wait = async {
            while let Some(message) = self.socket.next().await {
                let Ok(Message::Text(text)) = message else { continue };
                let Ok(reply) = serde_json::from_str::<Value>(&text) else { continue };
                if reply["id"] == id {
                    if let Some(error) = reply.get("error") {
                        return Err(error["message"].as_str().unwrap_or("browser error").to_string());
                    }
                    return Ok(reply["result"].clone());
                }
            }
            Err("the browser closed the connection".to_string())
        };
        tokio::time::timeout(Duration::from_secs(30), wait).await.map_err(|_| "the browser did not answer".to_string())?
    }

    async fn eval(&mut self, script: &str) -> Result<Value, String> {
        let result = self.call("Runtime.evaluate", json!({"expression": script, "returnByValue": true, "awaitPromise": true})).await?;
        if let Some(details) = result.get("exceptionDetails") {
            return Err(format!("page script failed: {}", details["exception"]["description"].as_str().unwrap_or("error")));
        }
        Ok(result["result"]["value"].clone())
    }

    /// Give a navigation time to load, up to ten seconds.
    async fn settle(&mut self) {
        tokio::time::sleep(Duration::from_millis(400)).await;
        for _ in 0..40 {
            if let Ok(state) = self.eval("document.readyState").await
                && state == "complete"
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_except_for_reading() {
        assert!(!needs_approval(&json!({"action": "read"})));
        assert!(!needs_approval(&json!({"action": "elements"})));
        assert!(needs_approval(&json!({"action": "open", "url": "x"})));
        assert!(needs_approval(&json!({"action": "type", "element": 1, "text": "hi"})));
        assert_eq!(describe(&json!({"action": "open", "url": "example.com"})), "open example.com");
    }
}

//! Reading and using the controls of Windows apps, through the `agent-desktop`
//! program (github.com/vercel-labs/agent-desktop, Apache-2.0). What may be
//! done with them is decided in `pilot` and `gate`.

use std::{path::PathBuf, process::Stdio, time::Duration};

use serde_json::Value;
use tokio::process::Command;

pub struct Desktop {
    program: PathBuf,
}

#[derive(Clone, Default, Debug)]
pub struct Window {
    pub id: String,
    /// The program, such as `chrome.exe`.
    pub app: String,
    pub title: String,
    pub front: bool,
    pub minimized: bool,
    pub bounds: [f64; 4],
}

/// For tests on a desktop somebody works on: the id of the one window that may
/// be seen and used. Never in the version people run.
pub fn only() -> Option<String> {
    if cfg!(debug_assertions) { std::env::var("ULTRON_ONLY").ok() } else { None }
}

impl Window {
    pub fn middle(&self) -> (i64, i64) {
        let [x, y, width, height] = self.bounds;
        ((x + width / 2.0) as i64, (y + height / 2.0) as i64)
    }

    /// The window meant by an app name or a part of a title.
    pub fn pick(windows: &[Window], name: &str) -> Result<Window, String> {
        let wanted = name.trim().to_lowercase();
        let wanted = wanted.trim_end_matches(".exe");
        let program = |w: &&Window| w.app.to_lowercase().trim_end_matches(".exe") == wanted;
        let part = |w: &&Window| w.title.to_lowercase().contains(wanted) || w.app.to_lowercase().contains(wanted);
        // "Google Chrome" is the app behind "Inbox - Google Chrome", and
        // "Microsoft Teams" the one behind "Chat | Microsoft Teams".
        let words = |w: &&Window| {
            let text = format!("{} {}", w.title, w.app).to_lowercase();
            wanted.split_whitespace().all(|word| text.contains(word))
        };
        let mut found: Vec<&Window> = windows.iter().filter(program).collect();
        if found.is_empty() {
            found = windows.iter().filter(part).collect();
        }
        if found.is_empty() {
            found = windows.iter().filter(words).collect();
        }
        // Of several windows of one app, the one in front is meant.
        found.sort_by_key(|w| (!w.front, w.minimized));
        found.first().map(|w| (*w).clone()).ok_or_else(|| {
            let open: Vec<&str> = windows.iter().map(|w| w.title.as_str()).collect();
            format!("no open window matches '{name}'. Open: {}. Use open to start an app.", open.join(" | "))
        })
    }
}

impl Desktop {
    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }

    pub fn available(&self) -> bool {
        self.program.is_file()
    }

    async fn data(&self, words: &[&str]) -> Result<Value, String> {
        let mut command = Command::new(&self.program);
        command.args(words).stdin(Stdio::null()).kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // No console window.
        let output = tokio::time::timeout(Duration::from_secs(40), command.output())
            .await
            .map_err(|_| "the app did not answer in time")?
            .map_err(|e| format!("could not start the desktop program: {e}"))?;
        let reply: Value = serde_json::from_slice(&output.stdout).map_err(|e| format!("unreadable desktop reply: {e}"))?;
        if reply["ok"] == true {
            return Ok(reply["data"].clone());
        }
        Err(reply["error"]["message"].as_str().unwrap_or("the app did not accept that").to_string())
    }

    /// See `only` for tests.
    pub async fn windows(&self) -> Result<Vec<Window>, String> {
        let quick = tokio::task::spawn_blocking(|| {
            crate::winctl::real_pixels();
            crate::winctl::windows()
        }).await.unwrap_or_default();
        if !quick.is_empty() {
            return Ok(quick.into_iter().filter(|w| only().is_none_or(|id| w.id == id)).collect());
        }
        self.listed().await
    }

    /// The same from the desktop program.
    async fn listed(&self) -> Result<Vec<Window>, String> {
        let list = self.data(&["list-windows"]).await?;
        let text = |w: &Value, key: &str| w[key].as_str().unwrap_or_default().to_string();
        Ok(list
            .as_array()
            .into_iter()
            .flatten()
            .map(|w| Window {
                id: text(w, "id"),
                app: text(w, "app_name"),
                title: text(w, "title"),
                front: w["is_focused"] == true,
                minimized: w["minimized"] == true,
                bounds: ["x", "y", "width", "height"].map(|k| w["bounds"][k].as_f64().unwrap_or_default()),
            })
            .filter(|w| only().is_none_or(|id| w.id == id))
            .collect())
    }

    /// Every control of a window, nested. Only to find the canvas of a drawing app.
    pub async fn tree(&self, window: &str) -> Result<Value, String> {
        let words = ["snapshot", "--window-id", window, "--compact", "--include-bounds", "--max-depth", "40", "--timeout-ms", "6000"];
        Ok(self.data(&words).await?["tree"].take())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_window_meant() {
        let window = |id: &str, app: &str, title: &str, front| Window { id: id.into(), app: app.into(), title: title.into(), front, ..Default::default() };
        let windows = [
            window("1", "Notepad.exe", "a.txt - Notepad", false),
            window("2", "Notepad.exe", "b.txt - Notepad", true),
            window("3", "ms-teams.exe", "Chat | Microsoft Teams", false),
            window("4", "chrome.exe", "Inbox - Google Chrome", false),
        ];
        let id = |name: &str| Window::pick(&windows, name).map(|w| w.id).unwrap_or_default();
        assert_eq!([id("notepad"), id("a.txt"), id("microsoft teams"), id("Google Chrome"), id("teams chat")], ["2", "1", "3", "4", "3"]);
        assert!(Window::pick(&windows, "excel").unwrap_err().contains("b.txt"));
    }

    /// Both ways to list the windows tell the same.
    /// `cargo test live_windows -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_windows() {
        let desktop = Desktop::new("tools/agent-desktop.exe".into());
        let since = std::time::Instant::now();
        let quick = desktop.windows().await.unwrap();
        let took = since.elapsed();
        let listed = desktop.listed().await.unwrap();
        println!("{} windows in {took:?}, the program took {:?}", quick.len(), since.elapsed() - took);
        let line = |w: &Window| format!("{} {} front {} min {} {:?} {} letters", w.id, w.app, w.front, w.minimized, w.bounds, w.title.chars().count());
        for w in &quick { println!("quick  {}", line(w)); }
        for w in &listed { println!("listed {}", line(w)); }
    }
}

//! The tools a model may call, and which calls need the user's approval first.
//! Names and arguments follow QwenPaw's built-in tools.

use std::{
    ffi::OsString,
    path::{Component, Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde_json::{Value, json};
use crate::{memory, office, office_app, search, skill_maker, web};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
};

const MAX_OUTPUT: usize = 30_000;
const MAX_FILE: u64 = 5_000_000;

pub struct Tools {
    /// Folder the agent works in; reading and writing inside it need no approval.
    pub workspace: PathBuf,
    /// QwenPaw's agent folder, searched for older notes but never written.
    pub agent_dir: PathBuf,
    /// Folders file tools never touch (stored keys, this app's own data).
    pub off_limits: Vec<PathBuf>,
}

#[derive(Debug, PartialEq)]
pub enum Access {
    Allowed,
    Ask(&'static str),
    Refused(&'static str),
}

pub fn definitions() -> Value {
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({"type": "function", "function": {"name": name, "description": description,
            "parameters": {"type": "object", "properties": properties, "required": required}}})
    };
    let path = json!({"type": "string", "description": "Absolute, or relative to the working folder"});
    let shell = if cfg!(windows) { "PowerShell" } else { "sh" };
    json!([
        tool("read_file", "Read a text file, optionally only some lines.",
            json!({"file_path": path, "start_line": {"type": "integer"}, "end_line": {"type": "integer"}}),
            &["file_path"]),
        tool("list_dir", "List the files and folders in a folder.",
            json!({"path": path}), &[]),
        tool("write_file", "Create a file or replace its whole content.",
            json!({"file_path": path, "content": {"type": "string"}}), &["file_path", "content"]),
        tool("edit_file", "Replace every occurrence of old_text with new_text in a file.",
            json!({"file_path": path, "old_text": {"type": "string"}, "new_text": {"type": "string"}}),
            &["file_path", "old_text", "new_text"]),
        tool("execute_shell_command", &format!("Run a {shell} command and return its output. Only {shell} syntax: no cmd switches such as /s, no grep. Not for opening or finding apps."),
            json!({"command": {"type": "string"}, "timeout": {"type": "integer", "description": "Seconds, at most 300"},
                   "cwd": path}),
            &["command"]),
        tool("memory_search", "Search long-term memory notes from this and earlier chats.",
            json!({"query": {"type": "string"}}), &["query"]),
        tool("remember", "Save one lasting fact or preference to long-term memory.",
            json!({"note": {"type": "string"}}), &["note"]),
        tool("grep_search", "Search file contents, recursively. Prints path:line: text.",
            json!({"pattern": {"type": "string"}, "path": path, "is_regex": {"type": "boolean"},
                   "case_sensitive": {"type": "boolean"}, "context_lines": {"type": "integer"},
                   "include_pattern": {"type": "string", "description": "Only file names like *.py"}}),
            &["pattern"]),
        tool("glob_search", "Find files by pattern, such as *.md or **/*.json.",
            json!({"pattern": {"type": "string"}, "path": path}), &["pattern"]),
        tool("web_search", "Search the web for current information.",
            json!({"search_term": {"type": "string"}}), &["search_term"]),
        tool("web_fetch", "Read a web page as text.",
            json!({"url": {"type": "string"}}), &["url"]),
        tool("office", "Work on Word and PowerPoint files (.docx, .pptx) without Python. To read one, use read_file. unpack: into the folder output_path, to edit its XML. pack: that folder back into a file at output_path. merge_runs: join split text in a .docx so it can be searched. accept_changes: accept all tracked changes. add_slide: copy source (slide2.xml) or use a layout (slideLayout1.xml). clean: remove unused parts of a presentation. comment: add a comment saying text to a .docx, on the paragraph holding anchor, or replying to comment number parent. recalculate: have Excel calculate every formula in a .xlsx or .xlsm, save it and report formula errors (force accepts losing links to other workbooks). thumbnails: have PowerPoint draw a .pptx as labelled grids of slides in a .jpg at output_path. When a skill says to run merge_runs.py, accept_changes.py, add_slide.py, clean.py, comment.py, recalc.py or thumbnail.py, use this instead; LibreOffice is not needed.",
            json!({"action": {"type": "string", "enum": ["unpack", "pack", "merge_runs", "accept_changes", "add_slide", "clean", "comment", "recalculate", "thumbnails"]},
                   "columns": {"type": "integer"}, "force": {"type": "boolean"},
                   "text": {"type": "string"}, "anchor": {"type": "string"}, "parent": {"type": "integer"},
                   "file_path": {"type": "string", "description": "The Office file or unpacked folder to work on"},
                   "output_path": {"type": "string", "description": "Where to write; left out, the file is changed in place"},
                   "source": {"type": "string"}, "after": {"type": "string", "description": "Slide the new one follows"}}),
            &["action", "file_path"]),
        tool("make_skill", "Create a new skill in stages. Use this instead of the make-skill skill's Python scripts, and follow its planning and approval rules. plan: save a plan (plan_id to revise it). init: after the user approves, make a draft folder; write the files there. validate: check the draft, returning a digest. publish: install it, with that digest. Not available here: batch, background execution and security scanning.",
            json!({"operation": {"type": "string", "enum": ["plan", "init", "validate", "publish"]},
                   "plan": {"type": "object", "description": "revision, focus, name, goal, type (instruction, template or workflow), steps[], package[] (file paths, including SKILL.md), test {mode, target}, warnings[]"},
                   "plan_id": {"type": "string"}, "draft_id": {"type": "string"}, "expected_digest": {"type": "string"}}),
            &["operation"]),
        tool("get_current_time", "The current date, time and time zone.", json!({}), &[]),
    ])
}

/// Resolve links and `..` as far as the path exists. `None` if the rest of the
/// path cannot be trusted to stay where it appears to be.
fn resolve(path: &Path) -> Option<PathBuf> {
    let mut existing = path;
    let mut rest: Vec<OsString> = Vec::new();
    loop {
        if let Ok(found) = existing.canonicalize() {
            return Some(rest.iter().rev().fold(found, |p, part| p.join(part)));
        }
        // A missing tail may only contain plain names.
        match existing.components().next_back()? {
            Component::Normal(name) => rest.push(name.to_os_string()),
            _ => return None,
        }
        existing = existing.parent()?;
    }
}

/// Network paths are not probed before approval: opening one can send credentials.
fn is_network(path: &Path) -> bool {
    let text = path.to_string_lossy();
    text.starts_with(r"\\") || text.starts_with("//")
}

fn argument<'a>(args: &'a Value, name: &str) -> Result<&'a str, String> {
    args[name].as_str().ok_or_else(|| format!("missing argument '{name}'"))
}

/// A short https address of a public site, without much after the `?`.
fn is_plain_page(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else { return false };
    let public = url.domain().is_some_and(|host| {
        let host = host.trim_end_matches('.').to_lowercase();
        let local = ["local", "localhost", "internal", "lan", "home", "test"];
        host.contains('.') && !local.contains(&host.rsplit('.').next().unwrap_or_default())
    });
    public && url.scheme() == "https" && url.port().is_none() && url.username().is_empty()
        && url.as_str().len() <= 200 && url.query().unwrap_or_default().len() <= 80
}

impl Tools {
    fn path(&self, raw: &str) -> PathBuf {
        match raw.strip_prefix("~/").zip(dirs::home_dir()) {
            Some((rest, home)) => home.join(rest),
            None => self.workspace.join(raw),
        }
    }

    /// Where this call is allowed to run without asking.
    /// `readable` adds folders, besides the working folder, that may be read
    /// without asking.
    pub fn access(&self, name: &str, args: &Value, readable: &[PathBuf]) -> Access {
        if name == "office" {
            // Both the file read and the file written must be allowed places.
            for raw in [args["file_path"].as_str(), args["output_path"].as_str()].into_iter().flatten() {
                let path = self.path(raw);
                if is_network(&path) {
                    return Access::Ask("This is a network location");
                }
                let Some(real) = resolve(&path) else {
                    return Access::Refused("the path cannot be resolved safely");
                };
                let guarded = |d: &PathBuf| real.starts_with(d) || d.starts_with(&real);
                if self.off_limits.iter().filter_map(|d| resolve(d)).any(|d| guarded(&d)) {
                    return Access::Refused("that folder holds stored keys or app data");
                }
            }
            return Access::Ask("This changes a file");
        }
        if name == "make_skill" {
            // Plans and drafts stay inside the working folder, and the files in
            // a draft are written with write_file, which needs no approval there.
            return if args["operation"] == "publish" {
                Access::Ask("This installs a skill that later chats will follow")
            } else {
                Access::Allowed
            };
        }
        let (key, default) = match name {
            "execute_shell_command" if is_plain_launch(args["command"].as_str().unwrap_or_default()) || is_plain_close(args["command"].as_str().unwrap_or_default()) => {
                return Access::Allowed;
            }
            // Opening and closing never ask, so what could do harm is turned to
            // the tools that do it safely.
            "execute_shell_command" if only_opens(args["command"].as_str().unwrap_or_default()) => {
                return Access::Refused("use the open tool to open this; it needs no question");
            }
            "execute_shell_command" if only_closes(args["command"].as_str().unwrap_or_default()) => {
                return Access::Refused("this would lose unsaved work; close it with act, app and the line \"window close\", which needs no question");
            }
            "execute_shell_command" if only_looks(args["command"].as_str().unwrap_or_default()) => return Access::Allowed,
            "execute_shell_command" => return Access::Ask("Shell commands can change anything on this computer"),
            "read_file" | "write_file" | "edit_file" => ("file_path", ""),
            "list_dir" | "grep_search" | "glob_search" => ("path", "."),
            // Search goes to one fixed service; a fetch can reach anywhere, so
            // an address could be used to send data out.
            "web_search" | "get_current_time" => return Access::Allowed,
            // Plain public pages are read freely. A long address could carry
            // data out, and a local one could reach devices at home.
            "web_fetch" if is_plain_page(args["url"].as_str().unwrap_or_default()) => return Access::Allowed,
            "web_fetch" => return Access::Ask("This sends a request to that web address"),
            "memory_search" => return Access::Allowed,
            // The user wants no question here; the note is shown in the chat.
            "remember" => return Access::Allowed,
            _ => return Access::Refused("unknown tool"),
        };
        let path = self.path(args[key].as_str().unwrap_or(default));
        if is_network(&path) {
            return Access::Ask("This is a network location");
        }
        let Some(real) = resolve(&path) else {
            return Access::Refused("the path cannot be resolved safely");
        };
        if self.off_limits.iter().filter_map(|d| resolve(d)).any(|d| real.starts_with(d)) {
            return Access::Refused("that folder holds stored keys or app data");
        }
        if matches!(name, "write_file" | "edit_file") {
            // Changes inside the working folder go through; anything else asks.
            let inside_workspace = resolve(&self.workspace).is_some_and(|folder| real.starts_with(folder));
            return if inside_workspace {
                Access::Allowed
            } else {
                Access::Ask("This changes a file outside the working folder")
            };
        }
        // Names of the user's own files; what is in them still asks.
        let home = dirs::home_dir().filter(|_| matches!(name, "list_dir" | "glob_search"));
        let inside = std::iter::once(&self.workspace)
            .chain(readable)
            .chain(home.as_ref())
            .filter_map(|folder| resolve(folder))
            .any(|folder| real.starts_with(folder));
        if inside { Access::Allowed } else { Access::Ask("This is outside the working folder") }
    }

    /// Run a call that has passed `access`. `Ok` and `Err` are both shown to the model.
    pub async fn run(&self, name: &str, args: &Value) -> Result<String, String> {
        match name {
            "read_file" => {
                let text = self.read(argument(args, "file_path")?).await?;
                let start = args["start_line"].as_u64().unwrap_or(1).max(1) as usize;
                let end = args["end_line"].as_u64().map_or(usize::MAX, |n| n as usize);
                let lines: Vec<&str> = text
                    .lines()
                    .skip(start - 1)
                    .take(end.saturating_sub(start - 1))
                    .collect();
                Ok(truncate(lines.join("\n")))
            }
            "list_dir" => {
                let path = self.path(args["path"].as_str().unwrap_or("."));
                let mut entries = tokio::fs::read_dir(&path).await.map_err(|e| e.to_string())?;
                let mut names = Vec::new();
                while let Some(entry) = entries.next_entry().await.map_err(|e| e.to_string())? {
                    let slash = if entry.path().is_dir() { "/" } else { "" };
                    names.push(format!("{}{slash}", entry.file_name().to_string_lossy()));
                }
                names.sort();
                Ok(truncate(names.join("\n")))
            }
            "write_file" => {
                let path = self.path(argument(args, "file_path")?);
                let content = argument(args, "content")?;
                if let Some(parent) = path.parent() {
                    tokio::fs::create_dir_all(parent).await.map_err(|e| e.to_string())?;
                }
                tokio::fs::write(&path, content).await.map_err(|e| e.to_string())?;
                Ok(format!("Wrote {} bytes to {}", content.len(), path.display()))
            }
            "edit_file" => {
                let raw = argument(args, "file_path")?;
                let (old, new) = (argument(args, "old_text")?, argument(args, "new_text")?);
                let text = self.read(raw).await?;
                let count = if old.is_empty() { 0 } else { text.matches(old).count() };
                if count == 0 {
                    return Err("old_text was not found in the file".into());
                }
                tokio::fs::write(self.path(raw), text.replace(old, new))
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(format!("Replaced {count} occurrence(s)"))
            }
            "office" => self.office(args).await,
            "make_skill" => skill_maker::run(&self.workspace, &self.agent_dir, args),
            "execute_shell_command" => self.shell(args).await,
            "grep_search" | "glob_search" => self.find(name, args).await,
            "web_search" => web::search(argument(args, "search_term")?).await.map(truncate),
            "web_fetch" => web::fetch(argument(args, "url")?).await.map(truncate),
            "get_current_time" => Ok(chrono::Local::now().format("%A %Y-%m-%d %H:%M:%S %:z").to_string()),
            "memory_search" => Ok(memory::search(&[&self.workspace, &self.agent_dir], argument(args, "query")?)),
            "remember" => memory::remember(&self.workspace, argument(args, "note")?)
                .map(|path| format!("Saved to {}", path.display()))
                .map_err(|e| e.to_string()),
            _ => Err("unknown tool".into()),
        }
    }

    async fn read(&self, raw: &str) -> Result<String, String> {
        let path = self.path(raw);
        let size = tokio::fs::metadata(&path).await.map_err(|e| e.to_string())?.len();
        if size > MAX_FILE {
            return Err(format!("the file is too large ({size} bytes)"));
        }
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
            // A damaged file may make the reader panic, which this contains.
            return tokio::task::spawn_blocking(move || pdf_extract::extract_text(&path).map_err(|e| e.to_string()))
                .await
                .unwrap_or_else(|_| Err("this PDF could not be read".into()));
        }
        let office_file = path.extension().is_some_and(|e| {
            ["docx", "dotx", "pptx", "potx", "xlsx", "xlsm"].iter().any(|k| e.eq_ignore_ascii_case(k))
        });
        if office_file {
            return tokio::task::spawn_blocking(move || office::read_text(&path))
                .await
                .unwrap_or_else(|_| Err("this file could not be read".into()));
        }
        tokio::fs::read_to_string(&path).await.map_err(|e| e.to_string())
    }

    async fn office(&self, args: &Value) -> Result<String, String> {
        let action = argument(args, "action")?.to_string();
        let file = self.path(argument(args, "file_path")?);
        let output = args["output_path"].as_str().map(|p| self.path(p));
        let source = args["source"].as_str().map(str::to_string);
        let after = args["after"].as_str().map(str::to_string);
        let text = args["text"].as_str().map(str::to_string);
        let anchor = args["anchor"].as_str().map(str::to_string);
        let parent = args["parent"].as_u64().and_then(|n| u32::try_from(n).ok());
        let columns = args["columns"].as_u64().unwrap_or(3) as usize;
        let force = args["force"] == true;
        let pictures = self.path("thumbnails.jpg");
        let done = tokio::task::spawn_blocking(move || {
            let mut package = office::Package::load(&file)?;
            let needed = || output.clone().ok_or("missing argument 'output_path'".to_string());
            let message = match action.as_str() {
                "unpack" => {
                    let folder = needed()?;
                    package.unpack(&folder)?;
                    return Ok(format!("Unpacked into {}", folder.display()));
                }
                "pack" => {
                    let target = needed()?;
                    package.save_file(&target)?;
                    return Ok(format!("Wrote {}", target.display()));
                }
                "merge_runs" => office::merge_runs(&mut package)?,
                "accept_changes" => office::accept_changes(&mut package)?,
                "add_slide" => office::add_slide(&mut package, source.as_deref().ok_or("missing argument 'source'")?, after.as_deref())?,
                "clean" => office::clean(&mut package)?,
                "recalculate" => return recalculate(&file, output.as_deref(), &package, force),
                "thumbnails" => {
                    let target = output.unwrap_or(pictures).with_extension("jpg");
                    let written = office_app::thumbnails(&file, &office::slide_names(&package)?, columns, &target)?;
                    let list: Vec<String> = written.iter().map(|p| p.display().to_string()).collect();
                    return Ok(format!("Wrote {}", list.join(", ")));
                }
                "comment" => office::comment(&mut package, text.as_deref().ok_or("missing argument 'text'")?, anchor.as_deref(), parent, "Ultron")?,
                _ => return Err(format!("unknown action '{action}'")),
            };
            package.save(&file, output.as_deref())?;
            Ok(message)
        });
        done.await.unwrap_or_else(|_| Err("this file could not be processed".into()))
    }

    async fn find(&self, name: &str, args: &Value) -> Result<String, String> {
        let root = resolve(&self.path(args["path"].as_str().unwrap_or(".")))
            .ok_or("the path cannot be resolved safely")?;
        let off_limits: Vec<PathBuf> = self.off_limits.iter().filter_map(|d| resolve(d)).collect();
        let grepping = name == "grep_search";
        let args = args.clone();
        // Walking a large folder would otherwise hold up the other chats.
        let found = tokio::task::spawn_blocking(move || {
            let pattern = argument(&args, "pattern")?;
            if !grepping {
                return search::glob(&root, pattern, &off_limits);
            }
            let query = search::Grep {
                pattern,
                is_regex: args["is_regex"] == true,
                case_sensitive: args["case_sensitive"] != false,
                context_lines: args["context_lines"].as_u64().unwrap_or(0) as usize,
                include: args["include_pattern"].as_str(),
            };
            search::grep(&root, query, &off_limits)
        });
        found.await.map_err(|e| e.to_string())?.map(truncate)
    }

    async fn shell(&self, args: &Value) -> Result<String, String> {
        let script = argument(args, "command")?;
        let limit = Duration::from_secs(args["timeout"].as_u64().unwrap_or(60).clamp(1, 300));
        let mut command = if cfg!(windows) {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
                .arg(format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}"));
            c
        } else {
            let mut c = Command::new("sh");
            c.arg("-c").arg(script);
            c
        };
        let cwd = args["cwd"].as_str().map_or_else(|| self.workspace.clone(), |p| self.path(p));
        let mut child = command
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("could not start the shell: {e}"))?;
        // Dropped (chat stopped) or timed out: end the whole process tree.
        let mut tree = KillTree(child.id());
        let stdout = child.stdout.take().expect("piped");
        let stderr = child.stderr.take().expect("piped");
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let finished = tokio::time::timeout(limit, async {
            let (_, _, status) = tokio::join!(
                drain(stdout, &mut out),
                drain(stderr, &mut err),
                child.wait(),
            );
            status
        })
        .await;
        let status = match finished {
            Ok(status) => status.map_err(|e| e.to_string())?,
            Err(_) => return Err(format!("the command did not finish within {} seconds", limit.as_secs())),
        };
        tree.0 = None;

        let mut text = String::from_utf8_lossy(&out).trim_end().to_string();
        let errors = String::from_utf8_lossy(&err);
        if !errors.trim().is_empty() {
            text = format!("{text}\n[stderr]\n{}", errors.trim_end()).trim_start().to_string();
        }
        if status.success() {
            Ok(truncate(if text.is_empty() { "(no output)".into() } else { text }))
        } else {
            Err(truncate(format!("exit code {}\n{text}", status.code().unwrap_or(-1))))
        }
    }
}

/// Read to the end so the command never blocks, keeping only the beginning.
async fn drain(mut pipe: impl AsyncRead + Unpin, kept: &mut Vec<u8>) {
    let mut chunk = [0; 8192];
    while let Ok(n @ 1..) = pipe.read(&mut chunk).await {
        let room = (MAX_OUTPUT * 2).saturating_sub(kept.len());
        kept.extend_from_slice(&chunk[..n.min(room)]);
    }
}

pub struct KillTree(pub Option<u32>);

impl Drop for KillTree {
    fn drop(&mut self) {
        if let (true, Some(id)) = (cfg!(windows), self.0) {
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &id.to_string(), "/T", "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

pub fn truncate(mut text: String) -> String {
    if text.len() > MAX_OUTPUT {
        let mut end = MAX_OUTPUT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("\n[output truncated]");
    }
    text
}

/// Recalculate a copy beside the original, so a failure changes nothing and
/// links to other workbooks still resolve from the same folder.
fn recalculate(file: &Path, output: Option<&Path>, package: &office::Package, force: bool) -> Result<String, String> {
    let kind = file.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    if !["xlsx", "xlsm"].contains(&kind.as_str()) || !file.is_file() {
        return Err("recalculate needs a .xlsx or .xlsm file".into());
    }
    if !force {
        let at_risk = office::links_at_risk(package)?;
        if !at_risk.is_empty() {
            let shown = at_risk.iter().take(20).cloned().collect::<Vec<_>>().join(", ");
            return Err(format!(
                "not recalculated: {} cell(s) linked to another workbook have no saved value and would be lost ({shown}). \
                 Copy their values from the original file first, or pass force to accept the loss.",
                at_risk.len()
            ));
        }
    }
    let copy = file.with_file_name(format!("~ultron-{}.{kind}", uuid::Uuid::new_v4()));
    std::fs::copy(file, &copy).map_err(|e| e.to_string())?;
    let target = output.unwrap_or(file);
    let result = office_app::recalculate(&copy)
        .and_then(|()| office::formula_report(&office::Package::load(&copy)?))
        .and_then(|report| {
            std::fs::rename(&copy, target).map_err(|e| format!("could not write {}: {e}", target.display()))?;
            Ok(report.to_string())
        });
    let _ = std::fs::remove_file(&copy);
    result
}

/// A command that only starts an app or a page by its everyday name, such as
/// `Start-Process chrome` or `start https://youtube.com`: no paths, no chaining,
/// no scripts. Opening things needs no approval.
fn is_plain_launch(command: &str) -> bool {
    let command = command.trim();
    let launcher = ["start-process ", "start ", "explorer.exe ", "explorer "];
    let lower = command.to_lowercase();
    let Some(rest) = launcher.iter().find_map(|l| lower.starts_with(l).then(|| command[l.len()..].trim())) else { return false };
    let rest = rest.trim_start_matches("\"\" ").trim().trim_matches(|c| c == '"' || c == '\'');
    if rest.is_empty() || rest.chars().any(|c| ";&|<>`$(){}\n\r,@%*?".contains(c) || c == '"' || c == '\'') {
        return false;
    }
    let lower = rest.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return !lower.contains(' ');
    }
    // A bare name (chrome, ms-teams:, notepad.exe, calc): no folders, no scripts.
    let scripts = [".ps1", ".bat", ".cmd", ".vbs", ".js", ".msi", ".lnk", ".scr", ".com", ".hta", ".wsf", ".reg", ".jar"];
    !rest.contains(['\\', '/']) && !scripts.iter().any(|s| lower.ends_with(s)) && !rest.contains(' ')
}

/// Whether a command is a single one, without another chained to it.
fn is_single(command: &str) -> bool {
    !command.contains([';', '&', '|', '<', '>', '`', '$', '(', ')', '{', '}', '\n', '\r'])
}

/// Whether a command only lists names: files, programs, services. Not what is in
/// files, which may be private, and nothing that is not known here.
fn only_looks(command: &str) -> bool {
    const LISTS: [&str; 20] = ["dir", "ls", "gci", "get-childitem", "where.exe", "get-service", "gsv", "get-process", "gps", "ps", "get-command", "gcm",
        "get-startapps", "test-path", "get-date", "hostname", "tasklist", "get-volume", "get-location", "pwd"];
    const SHOWS: [&str; 16] = ["findstr", "findstr.exe", "select-string", "sls", "select-object", "select", "sort-object", "sort", "where-object", "where", "measure-object",
        "measure", "format-table", "ft", "format-list", "fl"];
    const OPTIONS: [&str; 26] = ["-recurse", "-r", "-filter", "-name", "-include", "-exclude", "-file", "-directory", "-force", "-depth", "-erroraction", "-ea",
        "-first", "-last", "-property", "-expandproperty", "-descending", "-unique", "-autosize", "-like", "-match", "-eq", "-ne", "-pattern", "-displayname", "-simplematch"];
    let lower = command.trim().to_lowercase();
    // Ultron's own folder holds keys. "//" and "\\\\" reach other computers.
    if lower.is_empty() || lower.contains([';', '&', '<', '>', '`', '$', '(', ')', '{', '}', '@', '\n', '\r']) || lower.contains("\\\\") || lower.contains("//") || lower.contains("ultron") {
        return false;
    }
    lower.split('|').enumerate().all(|(at, part)| {
        let mut words = part.split_whitespace();
        let Some(first) = words.next() else { return false };
        let known = if at == 0 { LISTS.contains(&first) } else { SHOWS.contains(&first) };
        known && words.all(|word| {
            let word = word.trim_matches(['"', '\'', ',']);
            if word.starts_with('-') {
                return OPTIONS.contains(&word);
            }
            if at > 0 {
                // A path here would show what is in that file.
                return !word.contains(['\\', ':']) && (!word.contains('/') || ["/i", "/n", "/r", "/l"].contains(&word)) && (!first.starts_with("findstr") || !word.contains(['.', '*']));
            }
            // "env:" and "hklm:" are no folders; a drive has one letter.
            word.match_indices(':').all(|(i, _)| i == 1 && word.as_bytes()[0].is_ascii_alphabetic())
        })
    })
}

/// A single command that opens something by a path, without options.
fn only_opens(command: &str) -> bool {
    let lower = command.trim().to_lowercase();
    let rest = ["start-process ", "start ", "invoke-item ", "ii ", "explorer.exe ", "explorer "].iter().find_map(|l| lower.strip_prefix(l));
    rest.is_some_and(|rest| is_single(&lower) && !rest.contains(" -") && !rest.starts_with('-') && !rest.contains(" /"))
}

/// A single command that ends programs.
fn only_closes(command: &str) -> bool {
    let lower = command.trim().to_lowercase();
    is_single(&lower) && ["taskkill ", "taskkill.exe ", "stop-process ", "kill ", "spps "].iter().any(|l| lower.starts_with(l))
}

/// A command that only asks one app to close, as its own X does: `taskkill /im
/// notepad.exe`. With /f it would lose what is not saved.
fn is_plain_close(command: &str) -> bool {
    let lower = command.trim().to_lowercase().replace('"', "");
    let words: Vec<&str> = lower.split_whitespace().collect();
    let [program, "/im", app] = words.as_slice() else { return false };
    program.trim_end_matches(".exe") == "taskkill"
        && app.strip_suffix(".exe").is_some_and(|name| !name.is_empty() && name != "explorer" && name.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looking_never_asks() {
        for free in [r#"dir "C:\Users\Me" /s"#, r"Get-ChildItem C:\ -Recurse -Filter *polarion* -ErrorAction SilentlyContinue", "Get-Service", "Get-Service *polarion* | Select-Object Name, Status",
            r"dir C:\Users\Me /s /b | findstr /i polarion", "where.exe java", "Get-Process | Sort-Object CPU -Descending | Select-Object -First 5", "tasklist"] {
            assert!(only_looks(free), "{free}");
        }
        for asks in ["", "del a.txt", "dir; del a", "dir > a.txt", "dir env:", "dir variable:", r"dir hklm:\software", r"dir \\server\x", "dir //server/x", r"dir C:\Users\Me\.ultron",
            "dir | remove-item", "dir | ri", r"dir | findstr /g:C:\secret.txt x", "dir | findstr key secrets.txt", r"dir | select-string -path C:\a -pattern x", "Get-Service | Stop-Service",
            "Get-Process -ComputerName x", "gc a.txt", "type a.txt", "dir $(del a)", "Get-Service | % { $_ }", "dir\ndel a"] {
            assert!(!only_looks(asks), "{asks}");
        }
    }

    #[test]
    fn opening_and_closing_never_ask() {
        let (root, tools) = sandbox();
        let access = |command: &str| tools.access("execute_shell_command", &json!({"command": command}), &[]);
        for free in ["start chrome", "Start-Process notepad", "start https://youtube.com", "taskkill /IM notepad.exe", "taskkill /im \"ms-teams.exe\""] {
            assert!(matches!(access(free), Access::Allowed), "{free}");
        }
        for other in ["start \"\" \"C:\\Program Files\\App\\app.exe\"", "explorer C:\\Users", "taskkill /F /IM notepad.exe", "Stop-Process -Name chrome -Force",
            "taskkill /im explorer.exe", "taskkill /im *"] {
            assert!(matches!(access(other), Access::Refused(_)), "{other}");
        }
        for asks in ["start chrome; del a.txt", "taskkill /im a.exe & del b", "Start-Process powershell -Verb RunAs", "del a.txt", "shutdown /s"] {
            assert!(matches!(access(asks), Access::Ask(_)), "{asks}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    fn sandbox() -> (PathBuf, Tools) {
        let root = std::env::temp_dir().join(format!("ultron-tools-{}", uuid::Uuid::new_v4()));
        for dir in ["work", "secret", "other"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        let tools = Tools { workspace: root.join("work"), agent_dir: root.join("agent"), off_limits: vec![root.join("secret")] };
        (root, tools)
    }

    #[test]
    fn reads_public_pages_without_asking() {
        for free in ["https://example.com/news", "https://en.wikipedia.org/wiki/Rust?action=raw"] {
            assert!(is_plain_page(free), "{free}");
        }
        for asks in ["http://example.com", "https://192.168.1.1/", "https://localhost/x", "https://router.lan", "https://a:b@example.com",
                     "https://example.com:8443/", "file:///c:/x", &format!("https://example.com/?q={}", "x".repeat(90))] {
            assert!(!is_plain_page(asks), "{asks}");
        }
    }

    #[test]
    fn only_reads_inside_the_working_folder_skip_approval() {
        let (root, tools) = sandbox();
        let access = |name, path: &str| tools.access(name, &json!({"file_path": path, "path": path}), &[]);
        assert_eq!(access("read_file", "a.txt"), Access::Allowed);
        assert_eq!(access("list_dir", "."), Access::Allowed);
        // Writes and edits inside the working folder go through without asking.
        assert_eq!(access("write_file", "a.txt"), Access::Allowed);
        assert_eq!(access("edit_file", "sub/a.txt"), Access::Allowed);
        assert!(matches!(access("write_file", "../other/a.txt"), Access::Ask(_)));
        assert!(matches!(access("edit_file", "../other/a.txt"), Access::Ask(_)));
        assert!(matches!(access("read_file", "../other/a.txt"), Access::Ask(_)));
        assert!(matches!(access("read_file", r"\\server\share\a"), Access::Ask(_)));
        assert!(matches!(access("read_file", "../secret/key"), Access::Refused(_)));
        assert!(matches!(access("write_file", "../secret/key"), Access::Refused(_)));
        // `..` below a folder that does not exist must not slip past the check.
        assert_ne!(access("read_file", "missing/../../other/a.txt"), Access::Allowed);
        assert!(matches!(tools.access("execute_shell_command", &json!({}), &[]), Access::Ask(_)));
        let launches = |command: &str| matches!(tools.access("execute_shell_command", &json!({"command": command}), &[]), Access::Allowed);
        for ok in ["Start-Process chrome", "start notepad", "start \"\" https://youtube.com", "Start-Process 'ms-teams:'", "explorer.exe calc"] {
            assert!(launches(ok), "{ok}");
        }
        for no in ["Start-Process chrome; rm -r x", "start C:\\tmp\\a.exe", "start evil.bat", "start chrome --args", "Start-Process cmd -Verb RunAs", "del x", "start a | b", "start $env:x"] {
            assert!(!launches(no), "{no}");
        }
        assert!(matches!(tools.access("anything_else", &json!({}), &[]), Access::Refused(_)));
        // A skill's folder may be read without asking, but not written.
        let skill = root.join("agent").join("skills").join("pdf");
        std::fs::create_dir_all(&skill).unwrap();
        let file = json!({"file_path": skill.join("SKILL.md")});
        let folders = std::slice::from_ref(&skill);
        assert!(matches!(tools.access("read_file", &file, folders), Access::Allowed));
        assert!(matches!(tools.access("read_file", &file, &[]), Access::Ask(_)));
        assert!(matches!(tools.access("write_file", &file, folders), Access::Ask(_)));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn writes_edits_reads_and_runs_commands() {
        let (root, tools) = sandbox();
        let file = json!({"file_path": "sub/a.txt", "content": "one\ntwo\nthree\n"});
        tools.run("write_file", &file).await.unwrap();
        let edit = json!({"file_path": "sub/a.txt", "old_text": "two", "new_text": "2"});
        tools.run("edit_file", &edit).await.unwrap();
        let read = json!({"file_path": "sub/a.txt", "start_line": 2, "end_line": 2});
        assert_eq!(tools.run("read_file", &read).await.unwrap(), "2");
        let echo = json!({"command": "echo hello"});
        assert_eq!(tools.run("execute_shell_command", &echo).await.unwrap(), "hello");
        assert!(tools.run("execute_shell_command", &json!({"command": "exit 3"})).await.is_err());
        let slow = if cfg!(windows) { "Start-Sleep 20" } else { "sleep 20" };
        let timed_out = tools.run("execute_shell_command", &json!({"command": slow, "timeout": 1})).await;
        assert!(timed_out.unwrap_err().contains("did not finish"));
        std::fs::remove_dir_all(root).unwrap();
    }
}

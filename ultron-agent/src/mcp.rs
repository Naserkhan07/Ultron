//! MCP: tools provided by outside servers, over stdio or streamable HTTP.
//! QwenPaw's configured servers are read; changes are saved in `mcp.json`.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use futures_util::StreamExt;
use serde_json::{Map, Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
};

use crate::{providers::Providers, tools::KillTree};

const PROTOCOL: &str = "2025-06-18";
const CONNECT_LIMIT: Duration = Duration::from_secs(30);
const CALL_LIMIT: Duration = Duration::from_secs(300);
const RETRY_AFTER: Duration = Duration::from_secs(60);
const MAX_REPLY: usize = 5_000_000;

struct LocalProcess {
    // Order matters: the tree is ended while the parent process still exists.
    _tree: KillTree,
    _child: Child,
    input: ChildStdin,
    output: Lines<BufReader<ChildStdout>>,
}

struct Remote {
    url: String,
    headers: Vec<(String, String)>,
    session: Option<String>,
}

enum Transport {
    Local(Box<LocalProcess>),
    Remote(Remote),
}

struct Connection {
    transport: Transport,
    next_id: u64,
}

impl Connection {
    /// Send one message. A request (`expects_reply`) returns its result.
    async fn send(&mut self, http: &reqwest::Client, method: &str, params: Value, expects_reply: bool) -> Result<Value, String> {
        let mut message = json!({"jsonrpc": "2.0", "method": method, "params": params});
        self.next_id += 1;
        let id = self.next_id;
        if expects_reply {
            message["id"] = json!(id);
        }
        let reply = match &mut self.transport {
            Transport::Local(process) => {
                let line = format!("{message}\n");
                process.input.write_all(line.as_bytes()).await.map_err(|e| e.to_string())?;
                process.input.flush().await.map_err(|e| e.to_string())?;
                if !expects_reply {
                    return Ok(Value::Null);
                }
                loop {
                    let line = process.output.next_line().await.map_err(|e| e.to_string())?
                        .ok_or("the server stopped")?;
                    // Notifications and log noise are skipped.
                    let Ok(found) = serde_json::from_str::<Value>(&line) else { continue };
                    if found["id"] == id && found.get("method").is_none() {
                        break found;
                    }
                }
            }
            Transport::Remote(remote) => {
                let mut request = http.post(&remote.url)
                    .header("accept", "application/json, text/event-stream")
                    .header("mcp-protocol-version", PROTOCOL);
                for (name, value) in &remote.headers {
                    request = request.header(name, value);
                }
                if let Some(session) = &remote.session {
                    request = request.header("mcp-session-id", session);
                }
                let response = request.json(&message).send().await.map_err(|e| e.without_url().to_string())?;
                if !response.status().is_success() {
                    return Err(format!("the server returned {}", response.status()));
                }
                if let Some(session) = response.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) {
                    remote.session = Some(session.to_string());
                }
                if !expects_reply {
                    return Ok(Value::Null);
                }
                read_reply(response, id).await?
            }
        };
        if let Some(error) = reply.get("error") {
            return Err(error["message"].as_str().unwrap_or("the server reported an error").to_string());
        }
        Ok(reply["result"].clone())
    }
}

/// The answer to request `id`, sent as JSON or as an event stream.
async fn read_reply(response: reqwest::Response, id: u64) -> Result<Value, String> {
    let streamed = response.headers().get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/event-stream"));
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    let mut read = 0;
    while let Some(chunk) = stream.next().await {
        body.extend_from_slice(&chunk.map_err(|e| e.to_string())?);
        if body.len() > MAX_REPLY {
            return Err("the server's reply is too large".into());
        }
        while streamed && let Some(end) = body[read..].iter().position(|b| *b == b'\n') {
            let line = String::from_utf8_lossy(&body[read..read + end]);
            if let Some(data) = line.trim_end().strip_prefix("data:")
                && let Ok(found) = serde_json::from_str::<Value>(data.trim_start())
                && found["id"] == id
            {
                return Ok(found);
            }
            read += end + 1;
        }
    }
    serde_json::from_slice(&body).map_err(|_| "the server did not answer the request".into())
}

/// The full path of a command, so that `npx` finds `npx.cmd` on Windows.
fn find_program(name: &str) -> PathBuf {
    let direct = PathBuf::from(name);
    if !cfg!(windows) || direct.components().count() > 1 || direct.extension().is_some() {
        return direct;
    }
    std::env::var_os("PATH")
        .iter()
        .flat_map(std::env::split_paths)
        .flat_map(|folder| ["exe", "cmd", "bat"].map(|x| folder.join(format!("{name}.{x}"))))
        .find(|path| path.is_file())
        .unwrap_or(direct)
}

fn string_map(value: &Value) -> Vec<(String, String)> {
    value.as_object().into_iter().flatten()
        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
        .collect()
}

#[derive(Default)]
struct Slot {
    /// The configuration the connection and tool list belong to.
    config: Value,
    connection: Option<Connection>,
    tools: Option<Vec<Value>>,
    failed: Option<(Instant, String)>,
}

pub struct Mcp {
    /// QwenPaw's agent settings (read only).
    theirs: PathBuf,
    ours: PathBuf,
    http: reqwest::Client,
    writing: Mutex<()>,
    slots: Mutex<HashMap<String, Arc<tokio::sync::Mutex<Slot>>>>,
}

/// A tool offered to the model, and where to send its calls.
pub struct Offered {
    pub name: String,
    pub server: String,
    pub tool: String,
    pub definition: Value,
}

fn read_json(path: &Path) -> Value {
    fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Model APIs accept only these characters, and 64 of them.
fn offered_name(server: &str, tool: &str) -> String {
    format!("mcp__{server}__{tool}")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
        .take(64)
        .collect()
}

impl Mcp {
    pub fn new(agent_dir: &Path, data_dir: &Path) -> Self {
        Self {
            theirs: agent_dir.join("agent.json"),
            ours: data_dir.join("mcp.json"),
            http: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(CONNECT_LIMIT)
                .build()
                .expect("MCP client"),
            writing: Mutex::default(),
            slots: Mutex::default(),
        }
    }

    /// Every configured server by key. Ours replace QwenPaw's whole entry.
    pub fn servers(&self) -> BTreeMap<String, Value> {
        let mut all: BTreeMap<String, Value> = read_json(&self.theirs)["mcp"]["clients"]
            .as_object().cloned().unwrap_or_default().into_iter().collect();
        for (key, value) in read_json(&self.ours).as_object().cloned().unwrap_or_default() {
            all.insert(key, value);
        }
        all.retain(|_, server| server.is_object() && server["deleted"] != true);
        all
    }

    /// Save one server, or remove it with `None`.
    pub fn save(&self, key: &str, server: Option<Value>) -> std::io::Result<()> {
        let _lock = self.writing.lock().unwrap();
        let mut ours: Map<String, Value> = read_json(&self.ours).as_object().cloned().unwrap_or_default();
        let inherited = read_json(&self.theirs)["mcp"]["clients"].get(key).is_some();
        match server {
            Some(server) => ours.insert(key.into(), server),
            None if inherited => ours.insert(key.into(), json!({"deleted": true})),
            None => ours.remove(key),
        };
        let temporary = self.ours.with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(&ours)?)?;
        fs::rename(temporary, &self.ours)?;
        // Close the old connection, if it is not in use.
        self.slots.lock().unwrap().remove(key);
        Ok(())
    }

    async fn connect(&self, config: &Value, keys: &Providers) -> Result<Connection, String> {
        let reveal = |value: &Value| -> Vec<(String, String)> {
            string_map(value).into_iter()
                .filter_map(|(name, value)| Some((name, keys.reveal(&value)?)))
                .collect()
        };
        let transport = match config["transport"].as_str().unwrap_or("stdio") {
            "stdio" => {
                let command = config["command"].as_str().filter(|c| !c.is_empty()).ok_or("no command is set")?;
                let args = config["args"].as_array().into_iter().flatten().filter_map(Value::as_str);
                let mut process = Command::new(find_program(command));
                process.args(args).envs(reveal(&config["env"]))
                    .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
                if let Some(folder) = config["cwd"].as_str().filter(|c| !c.is_empty()) {
                    process.current_dir(folder);
                }
                let mut child = process.spawn().map_err(|e| format!("could not start {command}: {e}"))?;
                Transport::Local(Box::new(LocalProcess {
                    _tree: KillTree(child.id()),
                    input: child.stdin.take().expect("piped"),
                    output: BufReader::new(child.stdout.take().expect("piped")).lines(),
                    _child: child,
                }))
            }
            "streamable_http" => Transport::Remote(Remote {
                url: config["url"].as_str().filter(|u| !u.is_empty()).ok_or("no URL is set")?.into(),
                headers: reveal(&config["headers"]),
                session: None,
            }),
            other => return Err(format!("the {other} transport is not ported yet")),
        };
        let mut connection = Connection { transport, next_id: 0 };
        let hello = json!({"protocolVersion": PROTOCOL, "capabilities": {},
            "clientInfo": {"name": "ultron", "version": env!("CARGO_PKG_VERSION")}});
        connection.send(&self.http, "initialize", hello, true).await?;
        connection.send(&self.http, "notifications/initialized", json!({}), false).await?;
        Ok(connection)
    }

    async fn list(&self, connection: &mut Connection) -> Result<Vec<Value>, String> {
        let mut tools = Vec::new();
        let mut params = json!({});
        for _ in 0..20 {
            let page = connection.send(&self.http, "tools/list", params, true).await?;
            tools.extend(page["tools"].as_array().cloned().unwrap_or_default());
            let Some(cursor) = page["nextCursor"].as_str() else { break };
            params = json!({"cursor": cursor});
        }
        Ok(tools)
    }

    fn slot(&self, key: &str) -> Arc<tokio::sync::Mutex<Slot>> {
        self.slots.lock().unwrap().entry(key.into()).or_default().clone()
    }

    /// All tools of one server, connecting if needed.
    pub async fn tools(&self, key: &str, config: &Value, keys: &Providers) -> Result<Vec<Value>, String> {
        let slot = self.slot(key);
        let mut slot = slot.lock().await;
        if &slot.config != config {
            *slot = Slot { config: config.clone(), ..Slot::default() };
        }
        if let Some(tools) = &slot.tools {
            return Ok(tools.clone());
        }
        if let Some((at, why)) = &slot.failed
            && at.elapsed() < RETRY_AFTER
        {
            return Err(why.clone());
        }
        let attempt = tokio::time::timeout(CONNECT_LIMIT, async {
            let mut connection = self.connect(config, keys).await?;
            let tools = self.list(&mut connection).await?;
            Ok::<_, String>((connection, tools))
        })
        .await
        .unwrap_or_else(|_| Err("the server did not answer in time".into()));
        match attempt {
            Ok((connection, tools)) => {
                slot.connection = Some(connection);
                slot.tools = Some(tools.clone());
                slot.failed = None;
                Ok(tools)
            }
            Err(why) => {
                slot.failed = Some((Instant::now(), why.clone()));
                Err(why)
            }
        }
    }

    /// The tools of every enabled server, for the model. Servers that cannot be
    /// reached are left out.
    pub async fn offered(&self, keys: &Providers) -> Vec<Offered> {
        let enabled: Vec<(String, Value)> = self.servers().into_iter().filter(|(_, s)| s["enabled"] != false).collect();
        let listed = futures_util::future::join_all(
            enabled.iter().map(|(key, config)| self.tools(key, config, keys)),
        )
        .await;
        let mut offered: Vec<Offered> = Vec::new();
        for ((key, config), tools) in enabled.iter().zip(listed) {
            let tools = match tools {
                Ok(tools) => tools,
                Err(why) => {
                    eprintln!("MCP server '{key}': {why}");
                    continue;
                }
            };
            for tool in tools {
                let Some(tool_name) = tool["name"].as_str() else { continue };
                let allowed = config["tools"].as_array().is_none_or(|list| list.iter().any(|t| t == tool_name));
                let name = offered_name(key, tool_name);
                if !allowed || offered.iter().any(|o| o.name == name) {
                    continue;
                }
                let schema = if tool["inputSchema"].is_object() {
                    tool["inputSchema"].clone()
                } else {
                    json!({"type": "object", "properties": {}})
                };
                let about = crate::context::clip(tool["description"].as_str().unwrap_or_default(), 2_000);
                let definition = json!({"type": "function", "function":
                    {"name": name, "description": about, "parameters": schema}});
                offered.push(Offered { name, server: key.clone(), tool: tool_name.into(), definition });
            }
        }
        offered
    }

    /// Run a tool. A call that fails or is cut off closes the connection, so the
    /// next one starts clean.
    pub async fn call(&self, key: &str, tool: &str, arguments: &Value, keys: &Providers) -> Result<String, String> {
        let config = self.servers().remove(key).filter(|s| s["enabled"] != false)
            .ok_or("this MCP server is no longer enabled")?;
        self.tools(key, &config, keys).await?;
        let slot = self.slot(key);
        let mut slot = slot.lock().await;
        let mut connection = match slot.connection.take() {
            Some(connection) => connection,
            None => tokio::time::timeout(CONNECT_LIMIT, self.connect(&config, keys))
                .await
                .map_err(|_| "the server did not answer in time".to_string())??,
        };
        let params = json!({"name": tool, "arguments": arguments});
        let result = tokio::time::timeout(CALL_LIMIT, connection.send(&self.http, "tools/call", params, true))
            .await
            .map_err(|_| "the tool did not finish in time".to_string())??;
        slot.connection = Some(connection);

        let text = result["content"].as_array().into_iter().flatten()
            .map(|part| match part["text"].as_str() {
                Some(text) => text.to_string(),
                None => format!("[{} content not shown]", part["type"].as_str().unwrap_or("other")),
            })
            .collect::<Vec<_>>()
            .join("\n");
        let text = if text.is_empty() && !result["structuredContent"].is_null() {
            result["structuredContent"].to_string()
        } else {
            text
        };
        if result["isError"] == true { Err(text) } else { Ok(text) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_settings_and_makes_safe_tool_names() {
        let root = std::env::temp_dir().join(format!("ultron-mcp-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("agent.json"), r#"{"mcp":{"clients":{"a":{"name":"A","enabled":false}}}}"#).unwrap();
        let mcp = Mcp::new(&root, &root.join("data"));
        assert_eq!(mcp.servers().len(), 1);
        mcp.save("b", Some(json!({"name": "B"}))).unwrap();
        mcp.save("a", None).unwrap();
        assert_eq!(mcp.servers().keys().collect::<Vec<_>>(), ["b"]);
        assert!(fs::read_to_string(root.join("agent.json")).unwrap().contains("\"A\""));
        assert_eq!(offered_name("my server", "get.data"), "mcp__my_server__get_data");
        assert_eq!(offered_name("s", &"x".repeat(100)).len(), 64);
        fs::remove_dir_all(root).unwrap();
    }
}

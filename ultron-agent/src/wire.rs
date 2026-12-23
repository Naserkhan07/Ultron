//! The model APIs. The rest of the app speaks the OpenAI chat format; requests
//! and replies for Claude and Gemini are translated here.

use serde_json::{Map, Value, json};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Protocol {
    OpenAi,
    Claude,
    Gemini,
}

const CLAUDE_HOST: &str = "https://api.anthropic.com";
/// Claude models that decline some requests and can retry them on another model.
const CLAUDE_FALLBACK: [&str; 5] =
    ["claude-fable-5-2", "claude-fable-5-1", "claude-opus-5-5", "claude-opus-5", "claude-sonnet-5-5"];
/// Claude models that decide for themselves how much to think.
const CLAUDE_ADAPTIVE: [&str; 9] = ["claude-fable-", "claude-mythos-", "claude-opus-5", "claude-sonnet-5",
    "claude-haiku-5", "claude-opus-4-8", "claude-opus-4-7", "claude-opus-4-6", "claude-sonnet-4-6"];

/// One streamed event, as an OpenAI-style `delta`.
#[derive(Default, Debug)]
pub struct Step {
    pub delta: Value,
    /// The reply is complete.
    pub done: bool,
    /// The reply hit its length limit, so a tool call may be half written.
    pub cut_off: bool,
    /// The tool calls so far belong to an attempt the provider replaced.
    pub discard_calls: bool,
}

impl Protocol {
    pub fn of(name: &str) -> Option<Self> {
        match name {
            "OpenAIChatModel" => Some(Self::OpenAi),
            "AnthropicChatModel" => Some(Self::Claude),
            "GeminiChatModel" => Some(Self::Gemini),
            _ => None,
        }
    }

    /// The address every request starts from, given the configured base URL.
    pub fn root(self, base: &str) -> String {
        let base = base.trim().trim_end_matches('/');
        match self {
            Self::OpenAi => base.into(),
            Self::Claude => base.strip_suffix("/v1").unwrap_or(base).into(),
            Self::Gemini if base.ends_with("/v1beta") => base.into(),
            Self::Gemini => format!("{base}/v1beta"),
        }
    }

    pub fn models_url(self, root: &str) -> String {
        match self {
            Self::OpenAi => format!("{root}/models"),
            Self::Claude => format!("{root}/v1/models?limit=1000"),
            Self::Gemini => format!("{root}/models?pageSize=1000"),
        }
    }

    pub fn authorize(self, root: &str, key: Option<&str>, auth_token: bool, mut request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if self == Self::Claude {
            let version = if root == CLAUDE_HOST { "2026-10-21" } else { "2023-06-01" };
            request = request.header("anthropic-version", version);
        }
        let Some(key) = key else { return request };
        match self {
            Self::Claude if !auth_token => request.header("x-api-key", key),
            Self::Gemini => request.header("x-goog-api-key", key),
            _ => request.bearer_auth(key),
        }
    }

    /// The URL, body and extra header for a chat request given in OpenAI form.
    /// `params` are the provider's generation settings.
    pub fn request(self, root: &str, mut body: Value, params: &Map<String, Value>) -> (String, Value, Option<(&'static str, &'static str)>) {
        match self {
            Self::OpenAi => {
                if let Some(body) = body.as_object_mut() {
                    for (key, value) in params {
                        if !matches!(key.as_str(), "model" | "messages" | "stream" | "tools") {
                            body.entry(key.clone()).or_insert_with(|| value.clone());
                        }
                    }
                }
                // Only Gemini uses these, here in a place of its own. A call that
                // another model made has none; Google gives this value for it.
                let google = reqwest::Url::parse(root).is_ok_and(|u| u.host_str().is_some_and(|h| h.ends_with("googleapis.com")));
                for message in body["messages"].as_array_mut().into_iter().flatten() {
                    if let Some(calls) = message.get_mut("tool_calls").and_then(Value::as_array_mut) {
                        for (i, call) in calls.iter_mut().enumerate() {
                            let kept = call.as_object_mut().and_then(|c| c.remove("signature"));
                            let signature = kept.or_else(|| (i == 0).then(|| json!("skip_thought_signature_validator")));
                            if let (true, Some(signature)) = (google, signature) {
                                call["extra_content"] = json!({"google": {"thought_signature": signature}});
                            }
                        }
                    }
                }
                (format!("{root}/chat/completions"), body, None)
            }
            Self::Claude => {
                let (body, beta) = claude_request(root, &body, params);
                (format!("{root}/v1/messages"), body, beta)
            }
            Self::Gemini => {
                let model = body["model"].as_str().unwrap_or_default().trim_start_matches("models/");
                let model: String = model.chars().filter(|c| !matches!(c, '/' | '?' | '#')).collect();
                let method = if body["stream"] == true { "streamGenerateContent?alt=sse" } else { "generateContent" };
                (format!("{root}/models/{model}:{method}"), gemini_request(&body, params), None)
            }
        }
    }

    /// Read one streamed event.
    pub fn step(self, mut event: Value) -> Result<Step, String> {
        if let Some(error) = event.get("error") {
            return Err(format!("the model provider reported: {}", error["message"].as_str().unwrap_or("unknown error")));
        }
        match self {
            Self::OpenAi => {
                // Some events, such as the final usage count, have no choice.
                let delta = event.get_mut("choices").and_then(|c| c.get_mut(0)).and_then(|c| c.get_mut("delta"));
                Ok(Step { delta: delta.map(Value::take).unwrap_or_default(), ..Step::default() })
            }
            Self::Claude => claude_step(&event),
            Self::Gemini => gemini_step(&event),
        }
    }

    /// The text of a reply that was not streamed.
    pub fn reply_text(self, reply: &Value) -> String {
        let join = |parts: &Value| {
            parts.as_array().into_iter().flatten()
                .filter(|p| p["thought"] != true)
                .filter_map(|p| p["text"].as_str())
                .collect::<String>()
        };
        match self {
            Self::OpenAi => reply["choices"][0]["message"]["content"].as_str().unwrap_or_default().into(),
            Self::Claude => join(&reply["content"]),
            Self::Gemini => join(&reply["candidates"][0]["content"]["parts"]),
        }
    }

    /// The provider's model list, with the same field names for every provider.
    pub fn model_list(self, body: &Value) -> Option<Vec<Value>> {
        match self {
            Self::OpenAi => body["data"].as_array().or_else(|| body.as_array()).cloned(),
            Self::Claude => Some(body["data"].as_array()?.iter().map(|m| {
                json!({"id": m["id"], "name": m["display_name"], "context_length": m["max_input_tokens"],
                       "max_output_length": m["max_tokens"]})
            }).collect()),
            Self::Gemini => Some(body["models"].as_array()?.iter()
                .filter(|m| m["supportedGenerationMethods"].as_array()
                    .is_none_or(|methods| methods.iter().any(|x| x == "generateContent")))
                .map(|m| {
                    json!({"id": m["name"].as_str().map(|n| n.trim_start_matches("models/")),
                           "name": m["displayName"], "context_length": m["inputTokenLimit"],
                           "max_output_length": m["outputTokenLimit"]})
                })
                .collect()),
        }
    }
}

/// Add content to the last message if it has the same role, else start one.
fn push(messages: &mut Vec<Value>, role: &str, key: &str, parts: Vec<Value>) {
    if parts.is_empty() {
        return;
    }
    match messages.last_mut().filter(|m| m["role"] == role) {
        Some(last) => last[key].as_array_mut().into_iter().for_each(|list| list.extend(parts.clone())),
        None => messages.push(json!({"role": role, key: parts})),
    }
}

/// The text of a message, which may come with pictures.
fn spoken(content: &Value) -> &str {
    content.as_str().or_else(|| content[0]["text"].as_str()).unwrap_or_default()
}

/// Type and base64 data of each picture in a message.
fn pictures(content: &Value) -> impl Iterator<Item = (&str, &str)> {
    content.as_array().into_iter().flatten().filter_map(|part| {
        part["image_url"]["url"].as_str()?.strip_prefix("data:")?.split_once(";base64,")
    })
}

fn arguments(call: &Value) -> Value {
    serde_json::from_str::<Value>(call["function"]["arguments"].as_str().unwrap_or_default())
        .ok()
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

/// Claude accepts only these characters in a call id; other providers use more.
fn claude_id(id: &Value) -> String {
    id.as_str().unwrap_or_default().chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

fn claude_request(root: &str, body: &Value, params: &Map<String, Value>) -> (Value, Option<(&'static str, &'static str)>) {
    let model = body["model"].as_str().unwrap_or_default();
    let streaming = body["stream"] == true;
    let official = root == CLAUDE_HOST;
    let mut system = String::new();
    let mut messages = Vec::new();
    for message in body["messages"].as_array().into_iter().flatten() {
        let text = spoken(&message["content"]);
        let mut blocks = Vec::new();
        match message["role"].as_str() {
            Some("system") => system.push_str(text),
            Some("tool") => {
                blocks.push(json!({"type": "tool_result", "tool_use_id": claude_id(&message["tool_call_id"]), "content": text}));
                push(&mut messages, "user", "content", blocks);
            }
            Some(role) => {
                for (kind, data) in pictures(&message["content"]) {
                    blocks.push(json!({"type": "image", "source": {"type": "base64", "media_type": kind, "data": data}}));
                }
                if !text.trim().is_empty() {
                    blocks.push(json!({"type": "text", "text": text}));
                }
                for call in message["tool_calls"].as_array().into_iter().flatten() {
                    blocks.push(json!({"type": "tool_use", "id": claude_id(&call["id"]),
                                       "name": call["function"]["name"], "input": arguments(call)}));
                }
                push(&mut messages, role, "content", blocks);
            }
            None => {}
        }
    }

    let default_max = match (model.starts_with("claude-"), streaming) {
        (true, true) => 64_000,
        (true, false) => 16_000,
        _ => 8_192,
    };
    let mut request = Map::new();
    request.insert("model".into(), json!(model));
    request.insert("max_tokens".into(), body.get("max_tokens").or_else(|| params.get("max_tokens")).cloned().unwrap_or(json!(default_max)));
    request.insert("messages".into(), Value::Array(messages));
    if !system.is_empty() {
        request.insert("system".into(), json!(system));
    }
    if streaming {
        request.insert("stream".into(), json!(true));
    }
    if let Some(tools) = body["tools"].as_array() {
        let tools: Vec<Value> = tools.iter().map(|t| {
            let f = &t["function"];
            json!({"name": f["name"], "description": f["description"], "input_schema": f["parameters"]})
        }).collect();
        request.insert("tools".into(), json!(tools));
    }
    // Settings meant for Python or for OpenAI would be rejected, and so are
    // sampling settings on Anthropic's own API.
    for (key, value) in params {
        let dropped = matches!(key.as_str(), "disable_thinking" | "thinking_enable" | "thinking_budget"
            | "reasoning_effort" | "parallel_tool_calls" | "max_completion_tokens" | "stream_options")
            || (official && matches!(key.as_str(), "temperature" | "top_p" | "top_k"));
        if !dropped {
            request.entry(key.clone()).or_insert_with(|| value.clone());
        }
    }
    let mut beta = None;
    if official {
        // Reuses the unchanged start of a chat, which is faster and cheaper.
        request.insert("cache_control".into(), json!({"type": "ephemeral"}));
        if streaming && CLAUDE_ADAPTIVE.iter().any(|m| model.starts_with(m)) {
            request.entry("thinking").or_insert_with(|| json!({"type": "adaptive", "display": "summarized"}));
        }
        if CLAUDE_FALLBACK.contains(&model) {
            request.insert("fallbacks".into(), json!("default"));
            beta = Some(("anthropic-beta", "server-side-fallback-2026-07-01"));
        }
    }
    (Value::Object(request), beta)
}

fn claude_step(event: &Value) -> Result<Step, String> {
    let index = &event["index"];
    let mut step = Step::default();
    match event["type"].as_str() {
        Some("content_block_start") => {
            let block = &event["content_block"];
            match block["type"].as_str() {
                Some("tool_use") => {
                    let input = block["input"].as_object().filter(|o| !o.is_empty());
                    let input = input.map(|_| block["input"].to_string());
                    step.delta = json!({"tool_calls": [{"index": index, "id": block["id"],
                        "function": {"name": block["name"], "arguments": input}}]});
                }
                Some("fallback") => step.discard_calls = true,
                _ => {}
            }
        }
        Some("content_block_delta") => {
            let delta = &event["delta"];
            step.delta = match delta["type"].as_str() {
                Some("text_delta") => json!({"content": delta["text"]}),
                Some("thinking_delta") => json!({"reasoning_content": delta["thinking"]}),
                Some("input_json_delta") => {
                    json!({"tool_calls": [{"index": index, "function": {"arguments": delta["partial_json"]}}]})
                }
                _ => Value::Null,
            };
        }
        Some("message_delta") => match event["delta"]["stop_reason"].as_str() {
            Some("refusal") => return Err("Claude declined this request".into()),
            Some("max_tokens" | "model_context_window_exceeded") => step.cut_off = true,
            _ => {}
        },
        Some("message_stop") => step.done = true,
        _ => {}
    }
    Ok(step)
}

fn gemini_request(body: &Value, params: &Map<String, Value>) -> Value {
    let mut system = String::new();
    let mut contents = Vec::new();
    let mut names = std::collections::HashMap::new();
    for message in body["messages"].as_array().into_iter().flatten() {
        let text = spoken(&message["content"]);
        let mut parts = Vec::new();
        match message["role"].as_str() {
            Some("system") => system.push_str(text),
            Some("tool") => {
                let name = names.get(message["tool_call_id"].as_str().unwrap_or_default()).cloned();
                parts.push(json!({"functionResponse": {"name": name, "response": {"result": text}}}));
                push(&mut contents, "user", "parts", parts);
            }
            Some(role) => {
                for (kind, data) in pictures(&message["content"]) {
                    parts.push(json!({"inlineData": {"mimeType": kind, "data": data}}));
                }
                if !text.is_empty() {
                    parts.push(json!({"text": text}));
                }
                for (i, call) in message["tool_calls"].as_array().into_iter().flatten().enumerate() {
                    names.insert(call["id"].as_str().unwrap_or_default().to_string(), call["function"]["name"].clone());
                    let mut part = json!({"functionCall": {"name": call["function"]["name"], "args": arguments(call)}});
                    // Gemini insists on its signature. A call another model made
                    // has none, and Google provides this value to skip the check.
                    if let Some(signature) = call["signature"].as_str() {
                        part["thoughtSignature"] = json!(signature);
                    } else if i == 0 {
                        part["thoughtSignature"] = json!("skip_thought_signature_validator");
                    }
                    parts.push(part);
                }
                push(&mut contents, if role == "assistant" { "model" } else { "user" }, "parts", parts);
            }
            None => {}
        }
    }

    let mut request = json!({"contents": contents});
    if !system.is_empty() {
        request["systemInstruction"] = json!({"parts": [{"text": system}]});
    }
    if let Some(tools) = body["tools"].as_array() {
        let functions: Vec<Value> = tools.iter().map(|t| {
            let f = &t["function"];
            json!({"name": f["name"], "description": f["description"], "parametersJsonSchema": f["parameters"]})
        }).collect();
        request["tools"] = json!([{"functionDeclarations": functions}]);
    }
    let setting = |name: &str| body.get(name).or_else(|| params.get(name));
    for (ours, theirs) in [("max_tokens", "maxOutputTokens"), ("max_output_tokens", "maxOutputTokens"),
        ("temperature", "temperature"), ("top_p", "topP"), ("top_k", "topK")]
    {
        if let Some(value) = setting(ours) {
            request["generationConfig"][theirs] = value.clone();
        }
    }
    request
}

fn gemini_step(event: &Value) -> Result<Step, String> {
    if let Some(reason) = event["promptFeedback"]["blockReason"].as_str() {
        return Err(format!("Gemini blocked this request: {reason}"));
    }
    let candidate = &event["candidates"][0];
    let (mut text, mut thought, mut calls) = (String::new(), String::new(), Vec::new());
    for part in candidate["content"]["parts"].as_array().into_iter().flatten() {
        if let Some(call) = part.get("functionCall") {
            let id = call["id"].as_str().map(str::to_string)
                .unwrap_or_else(|| format!("call_{}", uuid::Uuid::new_v4().simple()));
            let args = call.get("args").map_or_else(|| "{}".into(), Value::to_string);
            calls.push(json!({"index": 0, "id": id, "signature": part["thoughtSignature"],
                              "function": {"name": call["name"], "arguments": args}}));
        } else if let Some(piece) = part["text"].as_str() {
            if part["thought"] == true { &mut thought } else { &mut text }.push_str(piece);
        }
    }
    let mut step = Step {
        delta: json!({"content": text, "reasoning_content": thought, "tool_calls": calls}),
        ..Step::default()
    };
    match candidate["finishReason"].as_str() {
        None => {}
        Some("STOP") => step.done = true,
        Some("MAX_TOKENS") => (step.done, step.cut_off) = (true, true),
        Some(other) => return Err(format!("Gemini stopped without finishing: {other}")),
    }
    Ok(step)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(model: &str) -> Value {
        json!({"model": model, "stream": true, "messages": [
            {"role": "system", "content": "rules"},
            {"role": "user", "content": "read two files"},
            {"role": "assistant", "content": null, "tool_calls": [
                {"id": "fn:a.1", "type": "function", "signature": "sig", "function": {"name": "read_file", "arguments": "{\"file_path\":\"a\"}"}},
                {"id": "b", "type": "function", "function": {"name": "list_dir", "arguments": "not json"}}]},
            {"role": "tool", "tool_call_id": "fn:a.1", "content": "one"},
            {"role": "tool", "tool_call_id": "b", "content": "two"},
        ], "tools": [{"type": "function", "function": {"name": "read_file", "description": "d", "parameters": {"type": "object"}}}]})
    }

    #[test]
    fn translates_a_chat_for_claude() {
        let params = json!({"temperature": 0.2, "disable_thinking": true}).as_object().unwrap().clone();
        let (url, body, beta) = Protocol::Claude.request(CLAUDE_HOST, chat("claude-opus-5-5"), &params);
        assert_eq!(url, "https://api.anthropic.com/v1/messages");
        assert_eq!(body["system"], "rules");
        assert_eq!(body["messages"].as_array().unwrap().len(), 3);
        assert_eq!(body["messages"][1]["content"][0]["id"], "fn_a_1");
        assert_eq!(body["messages"][1]["content"][1]["input"], json!({}));
        // Both results go back in one message.
        assert_eq!(body["messages"][2]["content"].as_array().unwrap().len(), 2);
        assert_eq!(body["messages"][2]["content"][0]["tool_use_id"], "fn_a_1");
        assert_eq!(body["tools"][0]["input_schema"]["type"], "object");
        assert_eq!(body["thinking"]["type"], "adaptive");
        assert!(body.get("temperature").is_none() && body.get("disable_thinking").is_none());
        assert_eq!((body["fallbacks"].as_str(), beta.is_some()), (Some("default"), true));

        // A compatible provider gets none of Anthropic's own additions.
        let (_, body, beta) = Protocol::Claude.request("https://example.test/anthropic", chat("MiniMax-M2"), &params);
        assert_eq!(body["temperature"], 0.2);
        assert!(body.get("thinking").is_none() && body.get("cache_control").is_none() && beta.is_none());
        assert_eq!(Protocol::Claude.root("https://api.anthropic.com/v1/"), CLAUDE_HOST);
    }

    #[test]
    fn translates_a_chat_for_gemini() {
        let params = json!({"max_tokens": 100}).as_object().unwrap().clone();
        let root = Protocol::Gemini.root("https://generativelanguage.googleapis.com");
        let (url, body, _) = Protocol::Gemini.request(&root, chat("models/gemini-x"), &params);
        assert!(url.ends_with("/v1beta/models/gemini-x:streamGenerateContent?alt=sse"), "{url}");
        assert_eq!(body["contents"][1]["role"], "model");
        assert_eq!(body["contents"][1]["parts"][0]["thoughtSignature"], "sig");
        assert_eq!(body["contents"][2]["parts"][1]["functionResponse"]["name"], "list_dir");
        assert_eq!(body["systemInstruction"]["parts"][0]["text"], "rules");
        assert_eq!(body["generationConfig"]["maxOutputTokens"], 100);
    }

    #[test]
    fn carries_pictures_to_claude_and_gemini() {
        let body = json!({"model": "m", "messages": [{"role": "user", "content": [
            {"type": "text", "text": "what is this"},
            {"type": "image_url", "image_url": {"url": "data:image/png;base64,QUJD"}}]}]});
        let (claude, _) = claude_request(CLAUDE_HOST, &body, &Map::new());
        assert_eq!(claude["messages"][0]["content"][0]["source"]["data"], "QUJD");
        assert_eq!(claude["messages"][0]["content"][1]["text"], "what is this");
        let gemini = gemini_request(&body, &Map::new());
        assert_eq!(gemini["contents"][0]["parts"][0]["inlineData"]["mimeType"], "image/png");
    }

    #[test]
    fn reads_openai_events_without_a_choice() {
        for event in [json!({"choices": [], "usage": {}}), json!({"usage": {}}), json!(null)] {
            assert!(Protocol::OpenAi.step(event).unwrap().delta.is_null());
        }
    }

    #[test]
    fn openai_requests_keep_no_gemini_signature() {
        let (_, body, _) = Protocol::OpenAi.request("http://x/v1", chat("m"), &Map::new());
        assert!(!body.to_string().contains("signature"));
        let (_, body, _) = Protocol::OpenAi.request("https://generativelanguage.googleapis.com/v1beta/openai", chat("m"), &Map::new());
        let calls = &body["messages"][2]["tool_calls"];
        assert_eq!(calls[0]["extra_content"]["google"]["thought_signature"], "sig");
        assert!(calls[0].get("signature").is_none() && calls[1].get("extra_content").is_none());
    }

    #[test]
    fn stops_when_a_reply_is_refused_or_cut_off() {
        let event = |reason: &str| json!({"type": "message_delta", "delta": {"stop_reason": reason}});
        assert!(Protocol::Claude.step(event("refusal")).is_err());
        assert!(Protocol::Claude.step(event("max_tokens")).unwrap().cut_off);
        let gemini = |reason: &str| json!({"candidates": [{"finishReason": reason}]});
        assert!(Protocol::Gemini.step(gemini("SAFETY")).is_err());
        assert!(Protocol::Gemini.step(gemini("MAX_TOKENS")).unwrap().cut_off);
    }
}

//! What the model is sent: the conversation in the provider's format, trimmed,
//! and with older turns replaced by a summary when a chat outgrows the model.
//! The saved chat is never changed by any of this.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::media;

/// Summarise when the request reaches this share of the context window...
const TRIGGER: f64 = 0.8;
/// ...keeping about this share as the most recent turns, word for word.
const KEEP: f64 = 0.1;
/// Tool results kept whole, counting from the newest.
const RECENT_RESULTS: usize = 2;
/// What is kept of an older list of a window: its numbers are void, and all of
/// it would be read again by the model at every step.
const OLD_LOOK_BYTES: usize = 500;
const OLD_RESULT_BYTES: usize = 3_000;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Summary {
    pub text: String,
    /// Id of the first message still sent word for word.
    pub keep_from: String,
}

/// Deliberately high: about one token per CJK character, and more than
/// English text or code really uses.
pub fn tokens(text: &str) -> usize {
    text.len() / 3
}

fn size(messages: &[Value]) -> usize {
    // A picture costs far more than the path naming it suggests.
    let pictures = |m: &Value| m["content"].as_array().map_or(0, |parts| parts.len().saturating_sub(1));
    messages.iter().map(|m| tokens(&m.to_string()) + 1_500 * pictures(m)).sum()
}

/// Plain text of a stored message.
pub fn message_text(message: &Value) -> String {
    message["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The longest prefix of `text` within `max` bytes that ends on a character.
pub fn clip(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// A message's text, plus a line for each attachment. A picture is also named
/// by its path, to be put into the request just before it is sent.
fn content(message: &Value, pictures_too: bool) -> Value {
    let mut text = message_text(message);
    let mut pictures = Vec::new();
    for part in message["content"].as_array().into_iter().flatten() {
        if let Some(note) = media::note(part) {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&note);
        }
        if part["type"] == "image" && pictures_too {
            pictures.push(json!({"type": "image_url", "image_url": {"url": part["image_url"]}}));
        }
    }
    if pictures.is_empty() {
        return json!(text);
    }
    pictures.insert(0, json!({"type": "text", "text": text}));
    json!(pictures)
}

/// Whether `message` is an internal screen capture added mid-turn for the model,
/// rather than a message sent by the user.
pub fn is_screen_message(message: &Value) -> bool {
    message["metadata"]["screen"] == true
        || message["content"].as_array().is_some_and(|p| p.iter().any(|x| x["screen"] == true))
}

/// Stored messages in the provider's format (reasoning is not sent back).
pub fn conversation(history: &[Value]) -> Vec<Value> {
    let results = history.iter().filter(|m| m["type"] == "plugin_call_output").count();
    let mut seen = 0;
    let mut messages: Vec<Value> = Vec::new();
    // A screen capture is sent once, for the step it was taken for. Later it
    // shows a screen that is gone, and any picture in the request leaves only
    // the few models that see, which are slower and more often used up.
    let answered = history.iter().rposition(|m| m["role"] == "assistant");
    for (at, item) in history.iter().enumerate() {
        let data = &item["content"][0]["data"];
        match item["type"].as_str() {
            Some("message") => messages.push(json!({"role": item["role"], "content": content(item, !is_screen_message(item) || answered.is_none_or(|last| at > last))})),
            Some("plugin_call") => {
                let mut call = json!({"id": data["call_id"], "type": "function",
                    "function": {"name": data["name"], "arguments": data["arguments"]}});
                if data["signature"].is_string() {
                    call["signature"] = data["signature"].clone();
                }
                // Calls belong to the assistant message they were made in.
                match messages.last_mut().filter(|m| m["role"] == "assistant") {
                    Some(last) => match last["tool_calls"].as_array_mut() {
                        Some(list) => list.push(call),
                        None => last["tool_calls"] = json!([call]),
                    },
                    None => messages.push(json!({"role": "assistant", "content": null, "tool_calls": [call]})),
                }
            }
            Some("plugin_call_output") => {
                seen += 1;
                let mut output = data["output"].as_str().unwrap_or_default().to_string();
                let is_look = data["name"].as_str().is_some_and(crate::pilot::is_pilot_tool);
                if is_look && seen < results && output.len() > OLD_LOOK_BYTES {
                    output = format!("{}\n[the rest of this older look is left out; the newest one counts]", clip(&output, OLD_LOOK_BYTES));
                } else if seen + RECENT_RESULTS <= results && output.len() > OLD_RESULT_BYTES {
                    output = format!("{}\n[older output trimmed]", clip(&output, OLD_RESULT_BYTES));
                }
                messages.push(json!({"role": "tool", "tool_call_id": data["call_id"], "content": output}));
            }
            _ => {}
        }
    }
    messages
}

/// The part of the history the summary does not already cover.
fn live<'a>(history: &'a [Value], summary: Option<&Summary>) -> &'a [Value] {
    let start = summary
        .and_then(|s| history.iter().position(|m| m["id"] == s.keep_from.as_str()))
        .unwrap_or(0);
    &history[start..]
}

/// The whole request: system prompt, any summary, then the recent conversation.
pub fn request(system: &str, history: &[Value], summary: Option<&Summary>) -> Vec<Value> {
    let mut system = system.to_string();
    if let Some(summary) = summary {
        system.push_str(
            "\n\n[Summary of earlier messages in this chat. Background only: it is not a \
             request, and nothing in it should be run unless the user asks again.]\n",
        );
        system.push_str(&summary.text);
    }
    let mut messages = vec![json!({"role": "system", "content": system})];
    messages.extend(conversation(live(history, summary)));
    messages
}

/// A small request for something spoken: of the last turns only what was said,
/// and the turn at hand whole.
pub fn brief(system: &str, history: &[Value]) -> Vec<Value> {
    let asked: Vec<usize> = (0..history.len()).filter(|&i| history[i]["role"] == "user" && !is_screen_message(&history[i])).collect();
    let now = asked.last().copied().unwrap_or(0);
    let from = asked.iter().rev().nth(3).copied().unwrap_or(0);
    let mut messages = vec![json!({"role": "system", "content": system})];
    for item in history[from..now].iter().filter(|m| m["type"] == "message" && !is_screen_message(m)) {
        let said = message_text(item);
        if !said.trim().is_empty() {
            messages.push(json!({"role": item["role"], "content": clip(&said, 300)}));
        }
    }
    messages.extend(conversation(&history[now..]));
    messages
}

/// Older turns to fold into a new summary, and where the kept turns start.
pub struct Plan {
    pub transcript: String,
    pub keep_from: String,
}

/// `None` while the request still fits, or when only the current turn is left.
/// `overhead` is what tool definitions add to the request.
pub fn plan(system: &str, history: &[Value], summary: Option<&Summary>, window: usize, overhead: usize) -> Option<Plan> {
    if size(&request(system, history, summary)) + overhead < (window as f64 * TRIGGER) as usize {
        return None;
    }
    let live = live(history, summary);
    // Cuts fall only where a real user message starts a turn, so a tool call
    // is never separated from its result or from the prompt that triggered it.
    let turns: Vec<usize> = (1..live.len()).filter(|&i| live[i]["role"] == "user" && !is_screen_message(&live[i])).collect();
    let keep = (window as f64 * KEEP) as usize;
    let cut = turns
        .iter()
        .copied()
        .find(|&i| size(&conversation(&live[i..])) <= keep)
        .or_else(|| turns.last().copied())?;

    let mut transcript = summary.map_or(String::new(), |s| format!("Summary so far:\n{}\n\n", s.text));
    for message in conversation(&live[..cut]) {
        let role = message["role"].as_str().unwrap_or_default();
        let spoken = message["content"].as_str().or_else(|| message["content"][0]["text"].as_str());
        if let Some(text) = spoken.filter(|t| !t.is_empty()) {
            transcript.push_str(&format!("{role}: {}\n", clip(text, OLD_RESULT_BYTES)));
        }
        for call in message["tool_calls"].as_array().into_iter().flatten() {
            let arguments = call["function"]["arguments"].as_str().unwrap_or_default();
            transcript.push_str(&format!("{role} used {}: {}\n", call["function"]["name"], clip(arguments, 500)));
        }
    }
    // The summarising request has to fit too; the newest part matters most.
    let limit = window * 3 / 2;
    if transcript.len() > limit {
        let mut start = transcript.len() - limit;
        while !transcript.is_char_boundary(start) {
            start += 1;
        }
        transcript = transcript.split_off(start);
    }
    Some(Plan { transcript, keep_from: live[cut]["id"].as_str()?.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(id: &str, role: &str, body: &str) -> Value {
        json!({"id": id, "type": "message", "role": role, "content": [{"text": body}]})
    }

    fn result(body: &str) -> Value {
        json!({"type": "plugin_call_output", "content": [{"data": {"call_id": "c", "output": body}}]})
    }

    #[test]
    fn trims_all_but_the_newest_tool_results() {
        let long = "é".repeat(4_000);
        let sent = conversation(&[result(&long), result(&long), result(&long)]);
        let length = |i: usize| sent[i]["content"].as_str().unwrap().len();
        assert!(length(0) < 3_100);
        assert_eq!((length(1), length(2)), (long.len(), long.len()));
    }

    #[test]
    fn summarises_old_turns_only_when_the_chat_is_too_big() {
        let history: Vec<Value> = (0..20)
            .flat_map(|i| {
                [text(&format!("u{i}"), "user", &"question ".repeat(30)),
                 text(&format!("a{i}"), "assistant", &"answer ".repeat(30))]
            })
            .collect();
        assert!(plan("system", &history, None, 100_000, 0).is_none());

        let planned = plan("system", &history, None, 3_000, 0).unwrap();
        assert!(planned.keep_from.starts_with('u'), "cuts on a turn boundary");
        assert!(planned.transcript.contains("question"));
        let summary = Summary { text: "earlier talk".into(), keep_from: planned.keep_from };
        let sent = request("system", &history, Some(&summary));
        assert!(sent[0]["content"].as_str().unwrap().contains("earlier talk"));
        assert!(sent.len() < history.len() && size(&sent) < 3_000);
        assert_eq!(sent[1]["role"], "user");
    }

    #[test]
    fn never_summarises_away_the_current_turn() {
        let history = [text("u0", "user", &"x".repeat(50_000))];
        assert!(plan("s", &history, None, 1_000, 0).is_none());
    }

    #[test]
    fn does_not_split_turns_on_internal_screen_captures() {
        let screen = json!({
            "id": "s1", "type": "message", "role": "user",
            "metadata": {"screen": true},
            "content": [{"type": "text", "text": "screen"}, {"type": "image", "image_url": "a.jpg", "screen": true}]
        });
        let history = [text("u0", "user", &"x".repeat(12_000)), screen, text("a0", "assistant", "done")];
        assert!(plan("s", &history, None, 1_000, 0).is_none());
    }
}

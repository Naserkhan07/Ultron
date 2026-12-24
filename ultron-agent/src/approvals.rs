//! Tool calls waiting for the user's yes or no.

use std::{collections::{HashMap, HashSet}, sync::Mutex, time::Duration};

use serde_json::{Value, json};
use tokio::sync::oneshot;

const TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Default)]
pub struct Approvals(
    Mutex<HashMap<String, (Value, oneshot::Sender<bool>)>>,
    /// Chats where the user said no to something in the request at hand.
    Mutex<HashSet<String>>,
    /// The last two things the user said in a chat.
    Mutex<HashMap<String, Vec<String>>>,
);

/// Removes the request however the wait ends (answered, timed out, chat stopped).
struct Pending<'a>(&'a Approvals, String);

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        self.0.0.lock().unwrap().remove(&self.1);
    }
}

impl Approvals {
    /// A new request from the user: an earlier no was about the one before.
    pub fn begin(&self, session_id: &str, said: &str) {
        let mut all = self.2.lock().unwrap();
        let told = all.entry(session_id.to_string()).or_default();
        told.push(said.to_string());
        // "Delete it", "which one?", "the first": the one before counts too.
        if told.len() > 2 {
            told.remove(0);
        }
        drop(all);
        self.1.lock().unwrap().remove(session_id);
    }

    /// Whether the user asked for this in their own words.
    pub fn told(&self, session_id: &str, what: crate::gate::What) -> bool {
        self.2.lock().unwrap().get(session_id).is_some_and(|told| told.iter().any(|said| what.is_in(said)))
    }

    /// Whether the user said no since `begin`.
    pub fn refused(&self, session_id: &str) -> bool {
        self.1.lock().unwrap().contains(session_id)
    }

    /// The user took the mouse or went elsewhere, which is a no as well.
    pub fn took_over(&self, session_id: &str) {
        self.1.lock().unwrap().insert(session_id.to_string());
    }

    /// Like `ask`, for acting on the screen or a page. After one no the rest
    /// of the request is refused too: models tend to try another way round.
    pub async fn ask_to_act(&self, session_id: &str, tool: &str, args: &Value, why: &str) -> bool {
        let yes = !self.refused(session_id) && self.ask(session_id, tool, args, why).await;
        if !yes {
            self.1.lock().unwrap().insert(session_id.to_string());
        }
        yes
    }

    /// Show the call to the user and wait. Anything but an explicit yes is a no.
    pub async fn ask(&self, session_id: &str, tool: &str, args: &Value, why: &str) -> bool {
        let id = uuid::Uuid::new_v4().to_string();
        let target = args["command"]
            .as_str()
            .or_else(|| args["file_path"].as_str())
            .or_else(|| args["path"].as_str())
            .or_else(|| args["note"].as_str())
            .or_else(|| args["url"].as_str())
            .unwrap_or_default();
        let info = json!({
            "request_id": id, "session_id": session_id, "root_session_id": session_id,
            "owner_agent_id": "default", "agent_id": "default",
            "tool_name": tool, "tool_display_name": tool, "tool_source": "approval required",
            "exact_target": target, "similar_target": target, "is_generalized": false,
            "approval_behavior": "strict", "severity": "MEDIUM", "findings_count": 1,
            "findings_summary": why, "tool_params": args, "source_type": "tool_guard",
            "driver": null, "reasoning": "", "created_at": chrono::Utc::now().timestamp_millis() as f64 / 1000.0,
            "timeout_seconds": TIMEOUT.as_secs(),
        });
        let (sender, receiver) = oneshot::channel();
        self.0.lock().unwrap().insert(id.clone(), (info, sender));
        let _pending = Pending(self, id);
        matches!(tokio::time::timeout(TIMEOUT, receiver).await, Ok(Ok(true)))
    }

    /// Answer a request. False if it is gone or belongs to another session.
    pub fn answer(&self, request_id: &str, session_id: &str, approved: bool) -> Option<String> {
        let mut pending = self.0.lock().unwrap();
        if pending.get(request_id)?.0["session_id"] != session_id {
            return None;
        }
        let (info, sender) = pending.remove(request_id)?;
        sender.send(approved).ok()?;
        info["tool_name"].as_str().map(String::from)
    }

    pub fn list(&self, session_id: Option<&str>) -> Vec<Value> {
        let pending = self.0.lock().unwrap();
        pending
            .values()
            .map(|(info, _)| info.clone())
            .filter(|info| session_id.is_none_or(|s| info["session_id"] == s))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[tokio::test]
    async fn only_the_matching_session_can_answer() {
        let approvals = Arc::new(Approvals::default());
        let waiter = approvals.clone();
        let asked = tokio::spawn(async move {
            waiter.ask("s1", "write_file", &json!({"file_path": "a"}), "why").await
        });
        while approvals.list(None).is_empty() {
            tokio::task::yield_now().await;
        }
        let id = approvals.list(Some("s1"))[0]["request_id"].as_str().unwrap().to_string();
        assert!(approvals.answer(&id, "other", true).is_none());
        assert!(approvals.answer(&id, "s1", true).is_some());
        assert!(asked.await.unwrap());
        assert!(approvals.list(None).is_empty());
    }

    #[tokio::test]
    async fn one_no_covers_the_rest_of_the_request() {
        let approvals = Arc::new(Approvals::default());
        let waiter = approvals.clone();
        let asked = tokio::spawn(async move { waiter.ask_to_act("s1", "act", &json!({}), "why").await });
        while approvals.list(None).is_empty() {
            tokio::task::yield_now().await;
        }
        let id = approvals.list(None)[0]["request_id"].as_str().unwrap().to_string();
        approvals.answer(&id, "s1", false);
        assert!(!asked.await.unwrap() && approvals.refused("s1") && !approvals.refused("s2"));
        // Answered at once, without another question.
        assert!(!approvals.ask_to_act("s1", "browser", &json!({}), "why").await);
        approvals.begin("s1", "");
        assert!(!approvals.refused("s1"));
    }
}

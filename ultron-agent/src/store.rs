//! Chats and their messages, one JSON file in the app's data folder.

use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{context::Summary, providers::ModelSlot};

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true)
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Chat {
    pub id: String,
    pub name: String,
    pub session_id: String,
    pub user_id: String,
    pub channel: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub model: Option<ModelSlot>,
    #[serde(default)]
    pub messages: Vec<Value>,
    /// Stands in for older messages when the chat outgrows the model.
    #[serde(default)]
    pub summary: Option<Summary>,
    /// "chat", or "cron" for a scheduled task's own chat.
    #[serde(default = "chat_source")]
    pub source: String,
}

fn chat_source() -> String {
    "chat".into()
}

impl Chat {
    /// Forget a message and everything after it, to ask again from there.
    /// False if the chat has no such message.
    pub fn rewind(&mut self, message_id: &str) -> bool {
        let Some(at) = self.messages.iter().position(|m| m["id"] == message_id) else { return false };
        self.messages.truncate(at);
        // A summary that covers forgotten messages would bring them back.
        let kept = |s: &Summary| self.messages.iter().any(|m| m["id"] == s.keep_from.as_str());
        if !self.summary.as_ref().is_some_and(kept) {
            self.summary = None;
        }
        self.updated_at = now();
        true
    }

    /// The chat summary the console lists (no messages).
    pub fn spec(&self, running: bool) -> Value {
        json!({
            "id": self.id, "storage_id": self.id, "name": self.name,
            "session_id": self.session_id, "user_id": self.user_id, "channel": self.channel,
            "created_at": self.created_at, "updated_at": self.updated_at,
            "last_finished_at": if running { Value::Null } else { json!(self.updated_at) },
            "meta": {}, "status": if running { "running" } else { "idle" },
            "pinned": self.pinned, "archived_at": null, "archived": self.archived, "model": self.model,
            "source": self.source, "group_id": "default",
            "parent_session_id": null, "root_session_id": null, "parent_chat_id": null,
            "fork_name_root_id": self.id, "fork_turn_id": null, "fork_turn_seq": null,
        })
    }
}

pub struct Store {
    path: PathBuf,
    pub chats: Vec<Chat>,
}

impl Store {
    pub fn open(path: PathBuf) -> anyhow::Result<Self> {
        let chats = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e.into()),
        };
        Ok(Self { path, chats })
    }

    /// Write to a temporary file first so a crash cannot truncate history.
    pub fn save(&self) {
        let temp = self.path.with_extension("tmp");
        let result = serde_json::to_vec(&self.chats)
            .map_err(std::io::Error::from)
            .and_then(|bytes| fs::write(&temp, bytes))
            .and_then(|()| fs::rename(&temp, &self.path));
        if let Err(e) = result {
            eprintln!("could not save chats to {}: {e}", self.path.display());
        }
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Chat> {
        self.chats.iter_mut().find(|c| c.id == id)
    }

    pub fn find_or_create(&mut self, session_id: &str, user_id: &str, channel: &str, title: &str) -> String {
        if let Some(chat) = self.chats.iter().find(|c| {
            (c.id == session_id || c.session_id == session_id) && c.user_id == user_id && c.channel == channel
        }) {
            return chat.id.clone();
        }
        let id = uuid::Uuid::new_v4().to_string();
        let mut name: String = title.chars().take(40).collect();
        if name.trim().is_empty() {
            name = "New Chat".into();
        }
        self.chats.insert(
            0,
            Chat {
                id: id.clone(),
                name,
                session_id: session_id.into(),
                user_id: user_id.into(),
                channel: channel.into(),
                created_at: now(),
                updated_at: now(),
                pinned: false,
                archived: false,
                model: None,
                messages: Vec::new(),
                summary: None,
                source: chat_source(),
            },
        );
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewinds_and_drops_a_summary_of_forgotten_messages() {
        let mut store = Store { path: std::env::temp_dir().join(format!("ultron-store-{}.json", uuid::Uuid::new_v4())), chats: vec![] };
        let id = store.find_or_create("s", "u", "c", "t");
        let chat = store.get_mut(&id).unwrap();
        chat.messages = ["a", "b", "c"].map(|id| json!({"id": id})).to_vec();
        chat.summary = Some(Summary { text: "x".into(), keep_from: "a".into() });
        assert!(!chat.rewind("zzz"));
        assert!(chat.rewind("c") && chat.messages.len() == 2 && chat.summary.is_some());
        assert!(chat.rewind("a") && chat.messages.is_empty() && chat.summary.is_none());
    }
}

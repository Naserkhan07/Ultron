//! Skills: folders holding a `SKILL.md` of instructions. The model is told
//! which are on and reads the file when a task calls for it. QwenPaw's skills
//! are only read; which ones are on can be changed here without touching them.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde_json::{Value, json};

/// QwenPaw skills that need tools this app does not have yet. Off unless the
/// user turns them on, so the model is not told it can do what it cannot.
const NEEDS_MISSING_TOOLS: [&str; 7] = [
    "browser", "channel_message", "chat_with_agent", "cron", "dingtalk_channel", "mailbox",
    "multi_agent_collaboration",
];

pub struct Skill {
    pub name: String,
    pub description: String,
    pub folder: PathBuf,
    pub enabled: bool,
    pub mine: bool,
}

pub struct Skills {
    /// QwenPaw's agent folder (read only).
    agent_dir: PathBuf,
    /// This app's working folder; its `skills` win over QwenPaw's by name.
    workspace: PathBuf,
    /// The user's on/off choices made here.
    choices: PathBuf,
    writing: Mutex<()>,
}

/// The `description` from the front matter, on one line.
pub fn description(text: &str) -> String {
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return String::new();
    }
    let mut found: Option<String> = None;
    for line in lines.take_while(|line| line.trim_end() != "---") {
        if let Some(value) = line.strip_prefix("description:") {
            found = Some(value.trim().trim_start_matches(['|', '>', '-']).to_string());
        } else if let Some(value) = &mut found {
            // Indented lines continue the value.
            if !line.starts_with([' ', '\t']) {
                break;
            }
            value.push(' ');
            value.push_str(line.trim());
        }
    }
    let value = found.unwrap_or_default();
    value.trim().trim_matches(['"', '\'']).to_string()
}

fn read_json(path: &Path) -> Value {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

impl Skills {
    pub fn new(agent_dir: PathBuf, workspace: PathBuf, data_dir: &Path) -> Self {
        Self { agent_dir, workspace, choices: data_dir.join("skills.json"), writing: Mutex::default() }
    }

    pub fn list(&self) -> Vec<Skill> {
        let manifest = read_json(&self.agent_dir.join("skill.json"));
        let choices = read_json(&self.choices);
        let mut found = BTreeMap::new();
        for (root, mine) in [(&self.agent_dir, false), (&self.workspace, true)] {
            for entry in fs::read_dir(root.join("skills")).into_iter().flatten().flatten() {
                let folder = entry.path();
                let Ok(text) = fs::read_to_string(folder.join("SKILL.md")) else { continue };
                let name = entry.file_name().to_string_lossy().into_owned();
                let default = mine
                    || (manifest["skills"][&name]["enabled"] == true
                        && !NEEDS_MISSING_TOOLS.contains(&name.as_str()));
                let enabled = choices[&name].as_bool().unwrap_or(default);
                let description = description(&text);
                found.insert(name.clone(), Skill { name, description, folder, enabled, mine });
            }
        }
        found.into_values().collect()
    }

    pub fn set(&self, names: &[String], enabled: bool) -> std::io::Result<()> {
        let _lock = self.writing.lock().unwrap();
        let known = self.list();
        let mut choices = read_json(&self.choices).as_object().cloned().unwrap_or_default();
        for name in names {
            if !known.iter().any(|skill| &skill.name == name) {
                return Err(std::io::Error::new(std::io::ErrorKind::NotFound, format!("no skill named {name}")));
            }
            choices.insert(name.clone(), json!(enabled));
        }
        fs::write(&self.choices, serde_json::to_vec_pretty(&choices)?)
    }

    /// Folders the model may read without asking.
    pub fn readable(&self) -> Vec<PathBuf> {
        self.list().into_iter().filter(|s| s.enabled).map(|s| s.folder).collect()
    }

    /// What the system prompt says about skills.
    pub fn prompt(&self) -> Option<String> {
        let lines: Vec<String> = self
            .list()
            .into_iter()
            .filter(|skill| skill.enabled)
            .map(|skill| {
                let about = crate::context::clip(&skill.description, 600);
                format!("- {}: {about}\n  File: {}", skill.name, skill.folder.join("SKILL.md").display())
            })
            .collect();
        (!lines.is_empty()).then(|| {
            format!(
                "Skills are written instructions for particular kinds of task. When a task matches \
                 one, read its file with read_file before starting. `{{this_skill_dir}}` in a skill \
                 means the folder that file is in.\n{}",
                lines.join("\n")
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_enabled_skills_and_remembers_choices() {
        let root = std::env::temp_dir().join(format!("ultron-skills-{}", uuid::Uuid::new_v4()));
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write("agent/skills/pdf/SKILL.md", "---\nname: pdf\ndescription: \"Work with PDF files\"\n---\nbody");
        write("agent/skills/cron/SKILL.md", "---\nname: cron\ndescription: >\n  Schedule\n  jobs\n---\n");
        write("agent/skill.json", r#"{"skills":{"pdf":{"enabled":true},"cron":{"enabled":true}}}"#);
        fs::create_dir_all(root.join("data")).unwrap();
        let skills = Skills::new(root.join("agent"), root.join("work"), &root.join("data"));

        let prompt = skills.prompt().unwrap();
        assert!(prompt.contains("- pdf: Work with PDF files") && !prompt.contains("- cron"), "{prompt}");
        assert_eq!(skills.list()[0].description, "Schedule jobs");
        skills.set(&["pdf".into()], false).unwrap();
        assert!(skills.prompt().is_none() && skills.readable().is_empty());
        assert!(skills.set(&["missing".into()], true).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}

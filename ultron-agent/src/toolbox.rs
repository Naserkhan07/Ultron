//! Which of Ultron's own tools are switched on. The user chooses in the
//! interface; a tool that is off is neither offered to the model nor run.

use std::{collections::BTreeSet, fs, path::PathBuf, sync::Mutex};

use serde_json::{Value, json};

use crate::{App, agents, browser, draw, own, pilot, team, tools, vision, screencheck};

pub struct Toolbox {
    path: PathBuf,
    off: Mutex<BTreeSet<String>>,
}

impl Toolbox {
    pub fn open(path: PathBuf) -> Self {
        let off = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path, off: Mutex::new(off) }
    }

    pub fn is_on(&self, name: &str) -> bool {
        !self.off.lock().unwrap().contains(name)
    }

    pub fn set(&self, name: &str, on: bool) -> std::io::Result<()> {
        let mut off = self.off.lock().unwrap();
        let mut next = off.clone();
        if on {
            next.remove(name);
        } else {
            next.insert(name.to_string());
        }
        fs::write(&self.path, serde_json::to_vec_pretty(&next)?)?;
        *off = next;
        Ok(())
    }
}

/// Every tool Ultron brings itself, whether on or off.
pub fn all(app: &App) -> Vec<Value> {
    let mut list = tools::definitions().as_array().cloned().unwrap_or_default();
    list.extend(agents::definitions());
    list.push(team::definition());
    list.extend(own::definitions());
    list.extend(browser::definitions());
    list.push(draw::definition());
    list.push(vision::definition());
    list.push(vision::live_definition());
    list.push(screencheck::definition());
    if app.desktop.available() {
        // First in the list: small models favour what they see first.
        list.splice(0..0, pilot::definitions());
    }
    list
}

pub const MORE: &str = "more_tools";

/// The few tools for something spoken. `say` saves asking the model once more
/// only to hear that it is done.
pub fn brief(app: &App) -> Value {
    // Saving a note waits for a yes, and what was misheard is easily taken for one.
    const FEW: [&str; 6] = [pilot::OPEN, pilot::ACT, pilot::LOOK, "web_search", own::REMINDER, own::CARE];
    let mut list: Vec<Value> = all(app).into_iter().filter(|d| FEW.contains(&name(d)) && app.toolbox.is_on(name(d))).collect();
    for tool in &mut list {
        if [pilot::OPEN, pilot::ACT].contains(&name(tool)) {
            tool["function"]["parameters"]["properties"]["say"] = json!({"type": "string",
                "description": "Only if this call completes all that was asked: the short sentence to say to the user then. Leave it out if you must see the result first."});
        }
    }
    list.push(json!({"type": "function", "function": {"name": MORE,
        "description": "Get all other tools: work inside websites, files and folders, shell commands, drawing, taking and watching screenshots, \
            saving and finding notes, routines, the briefing, the agent team for large work. Call it at once if the task needs any of these.",
        "parameters": {"type": "object", "properties": {}}}}));
    json!(list)
}

pub fn name(definition: &Value) -> &str {
    definition["function"]["name"].as_str().unwrap_or_default()
}

fn group(name: &str) -> &'static str {
    match name {
        _ if browser::is_browser_tool(name) => "Browser",
        "web_search" | "web_fetch" => "Web",
        _ if pilot::is_pilot_tool(name) || name == draw::NAME || vision::is_vision_tool(name) || name == vision::LIVE || name == screencheck::WATCH => "This PC",
        _ if own::is_own(name) => "Everyday",
        _ if agents::is_agent_tool(name) || name == team::NAME => "Agent team",
        "remember" | "memory_search" | "make_skill" => "Memory and skills",
        "execute_shell_command" | "get_current_time" => "System",
        _ => "Files",
    }
}

/// The list the interface shows.
pub fn view(app: &App) -> Value {
    all(app)
        .iter()
        .map(|d| {
            let name = name(d);
            json!({"name": name, "description": d["function"]["description"], "group": group(name),
                   "enabled": app.toolbox.is_on(name)})
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_what_is_off() {
        let path = std::env::temp_dir().join(format!("ultron-toolbox-{}.json", uuid::Uuid::new_v4()));
        let toolbox = Toolbox::open(path.clone());
        assert!(toolbox.is_on("browser"));
        toolbox.set("browser", false).unwrap();
        assert!(!Toolbox::open(path.clone()).is_on("browser"));
        toolbox.set("browser", true).unwrap();
        assert!(Toolbox::open(path.clone()).is_on("browser"));
        fs::remove_file(path).unwrap();
    }
}

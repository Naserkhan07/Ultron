//! One step, one look. In an app a model does a single thing at a time: it
//! sees the screen, decides, clicks, and gets a new screenshot before it
//! decides again. The whole task and what was done for it stand under every
//! screenshot. Before it may say that it is done, it looks once more and goes
//! through the task part by part, so that it does not stop halfway.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use crate::{chat::ToolCall, context::clip, pilot};

/// How often an early end is questioned.
const CHECKS: usize = 5;
/// Of what was done, the last so many are shown.
const SHOWN: usize = 14;

#[derive(Default)]
pub struct Steps {
    task: String,
    /// How it is usually done, from a quick look on the web.
    how: String,
    done: Vec<String>,
    /// Since the last check.
    new: usize,
    checks: usize,
    /// Texts of the task that were written.
    typed: Vec<String>,
    /// What was saved under its name, as the screen shows.
    saved: Option<String>,
}

/// Leaves of an answer with many calls what can be decided on one screen: the
/// first thing to do in an app. The rest was guessed at screens not yet seen.
pub fn one_at_a_time(calls: &mut Vec<ToolCall>) {
    let mut hands = false;
    calls.retain_mut(|call| {
        if ![pilot::OPEN, pilot::ACT].contains(&call.name.as_str()) {
            return true;
        }
        if std::mem::replace(&mut hands, true) {
            return false;
        }
        if call.name == pilot::ACT
            && let Ok(mut args) = serde_json::from_str::<Value>(&call.arguments)
            && args.is_object()
        {
            let lines = pilot::lines(&args);
            let idle = |line: &&String| ["say ", "wait "].iter().any(|v| line.trim_start().starts_with(v));
            if let Some(first) = lines.iter().find(|l| !idle(l)).or(lines.first()) {
                args["command"] = json!(first.trim());
                args.as_object_mut().map(|a| a.remove("commands"));
                call.arguments = args.to_string();
            }
        }
        true
    });
}

/// Whether a screen shows a text that was typed, as well as it can be read.
fn shows(result: &str, typed: &str) -> bool {
    let plain = |t: &str| t.to_lowercase().chars().filter(|c| c.is_alphanumeric()).map(|c| match c { '0' => 'o', '1' | 'i' => 'l', c => c }).collect::<String>();
    let screen = plain(result.split_once('\n').map_or("", |(_, rest)| rest));
    let words: Vec<String> = typed.split_whitespace().take(6).map(plain).filter(|w| w.len() > 1).collect();
    words.is_empty() || words.iter().filter(|w| screen.contains(w.as_str())).count() * 2 >= words.len()
}

/// Whether a line presses what ends the making of something.
fn finishes(line: &str) -> bool {
    static END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)^(?:press|click|tap|select)\s+(?:#\d+\s+)?"?(?:save|create|ok|0k|submit|add|done|finish|publish|send|ctrl\+s|enter)\b[^"]{0,12}"?$"#).unwrap());
    END.is_match(line.trim())
}

/// Whether a screen shows a name as part of the page, no longer in a box
/// that is still being filled in.
fn stands(result: &str, name: &str) -> bool {
    let plain = |t: &str| t.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    let name = plain(name);
    result.lines().skip(1).any(|l| (l.starts_with("Looking at: ") || l.trim_start_matches(|c: char| c == '#' || c.is_ascii_digit() || c == ' ').starts_with("text \"")) && plain(l).contains(&name))
}

impl Steps {
    pub fn new(task: &str) -> Self {
        Self { task: task.trim().to_string(), ..Self::default() }
    }

    pub fn learn_how(&mut self, how: String) {
        self.how = how;
    }

    pub fn begun(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn done(&self) -> &[String] {
        &self.done
    }

    /// Something of the task was done without a model.
    pub fn did(&mut self, what: &str) {
        self.done.push(clip(what.lines().next().unwrap_or_default(), 180).to_string());
        self.new += 1;
    }

    /// Keeps what a call did and puts the task under the screen it returned.
    pub fn note(&mut self, tool: &str, args: &Value, result: &mut Result<String, String>) {
        if !pilot::is_pilot_tool(tool) || crate::takeover::stopped() {
            return;
        }
        let said = match &*result {
            Ok(text) => text.lines().next().unwrap_or_default().to_string(),
            Err(why) => format!("FAILED: {}", why.lines().next().unwrap_or_default()),
        };
        match tool {
            pilot::ACT => self.did(said.trim_start_matches("done: ")),
            pilot::OPEN if result.is_ok() => self.did(&format!("open \"{}\"", args["what"].as_str().unwrap_or_default())),
            pilot::OPEN => self.did(&said),
            _ => {}
        }
        let (Ok(text) | Err(text)) = result;
        if let Some(unseen) = pilot::lines(args).iter().find_map(|l| pilot::typed(l)).filter(|t| tool == pilot::ACT && said.starts_with("done: ") && !shows(text, t)) {
            text.push_str(&format!("\n\nCAREFUL: \"{}\" was typed but cannot be read on the screen. It may have gone nowhere: press the right box first, then type it.", clip(&unseen, 60)));
        }
        if tool == pilot::ACT && said.starts_with("done: ") {
            for line in pilot::lines(args) {
                match pilot::typed(&line) {
                    Some(new) if new.len() > 2 && self.task.to_lowercase().contains(&new.to_lowercase()) => {
                        self.typed.push(new);
                        self.saved = None;
                    }
                    Some(_) => {}
                    None if finishes(&line) && !said.contains("nothing on the screen changed") => {
                        self.saved = self.typed.last().filter(|name| stands(text, name)).cloned();
                    }
                    None => {}
                }
            }
        }
        text.push_str(&format!("\n\n{}", self.reminder()));
    }

    fn so_far(&self) -> String {
        if self.how.is_empty() {
            return self.was_done();
        }
        format!("HOW IT IS USUALLY DONE (from a quick look on the web; what the screen really shows comes first):\n{}\n{}", self.how, self.was_done())
    }

    fn was_done(&self) -> String {
        if self.done.is_empty() {
            return "Nothing is done yet.".into();
        }
        let from = self.done.len().saturating_sub(SHOWN);
        let list: Vec<String> = self.done[from..].iter().enumerate().map(|(n, d)| format!("{}. {d}", from + n + 1)).collect();
        let mut text = format!("Done so far:\n{}", list.join("\n"));
        let last = &self.done[self.done.len() - 1];
        let times = self.done.iter().filter(|d| *d == last).count();
        if let Some(name) = last.strip_prefix("press \"").and_then(|l| l.split('"').next()) {
            if !pilot::may_repeat(name) && !last.contains("nothing on the screen changed") {
                text.push_str(&format!("\n\"{name}\" has been pressed. Do not press it again for the same thing, or it is made or sent twice."));
            } else if times >= 3 {
                text.push_str(&format!("\nThat is {times} times the same. It does not help: do something else."));
            }
        }
        text
    }

    /// What to tell the user if the whole task was to make one thing, and it
    /// is made.
    pub fn is_made(&self) -> Option<String> {
        static MORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:and|then|also|after|aur|phir)\b|,|;").unwrap());
        let name = self.saved.as_ref()?;
        let rest = self.task.to_lowercase().replace(&name.to_lowercase(), "");
        (!MORE.is_match(&rest)).then(|| format!("Done. \"{name}\" is saved."))
    }

    fn reminder(&self) -> String {
        if let Some(name) = &self.saved {
            return format!(
                "THE TASK: \"{}\"\n{}\n\"{name}\" is saved now and stands on the screen above: that part is DONE, do not write or save it again. \
                 Is there another part of the task that is not done? Then do its next step with act. If not, do nothing more and answer in one short sentence.",
                self.task, self.so_far()
            );
        }
        format!(
            "THE TASK: \"{}\"\n{}\nNow look at the screen above: what does it show, and what is the ONE next step towards the task? \
             Do only that with act; a new screenshot follows. Go on until every part of the task is done.",
            self.task, self.so_far()
        )
    }

    /// What to say when no way was found and no model says it.
    pub fn gave_up(&self) -> String {
        let done: Vec<&str> = self.done.iter().filter(|d| !d.contains("FAILED") && !d.contains("nothing on the screen")).map(String::as_str).collect();
        let last = done.last().map(|d| format!(" The last thing that worked: {d}.")).unwrap_or_default();
        format!("I could not finish this.{last} Tell me what to click next, or ask me again.")
    }

    /// Whether an answer in words is to be checked against the screen first.
    pub fn is_early(&self) -> bool {
        self.new > 0 && self.checks < CHECKS && self.task.split_whitespace().count() > 3
    }

    /// Whether the end was checked and nothing had to be done after it.
    pub fn is_checked(&self) -> bool {
        self.checks > 0 && self.new == 0
    }

    /// What a model is asked before it may stop. `said` is what it wanted to
    /// tell the user, `screen` a new screenshot.
    pub fn check(&mut self, said: &str, screen: &str) -> String {
        self.checks += 1;
        self.new = 0;
        let said = if said.trim().is_empty() { String::new() } else { format!("\nYou wanted to say: \"{}\"", clip(said.trim(), 300)) };
        format!(
            "(A check before you finish; the user does not see it.)\n{screen}\n\nTHE TASK: \"{}\"\n{}{said}\n\
             Go through the task part by part: every thing to click, choose, name, write and save. Is there a part that is not done yet, \
             or that the screen above does not show as done? Then do its next step now with act; where the task leaves a choice open, choose yourself. \
             Something new with a name is only done once the name is written and it is saved or created. \
             Only if every part is done, or only the user can go on (a password, a payment), answer in one short sentence what is done, and what is not.",
            self.task, self.so_far()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, args: Value) -> ToolCall {
        ToolCall { id: "c".into(), name: name.into(), arguments: args.to_string(), signature: String::new() }
    }

    #[test]
    fn only_the_first_step_is_kept() {
        let mut calls = vec![
            call(pilot::ACT, json!({"commands": ["wait 500", "press \"Work Items\"", "press \"CREATE...\""], "app": "brave.exe"})),
            call(pilot::ACT, json!({"commands": ["press \"Save\""]})),
            call("web_search", json!({"q": "x"})),
        ];
        one_at_a_time(&mut calls);
        assert_eq!(calls.len(), 2);
        let args: Value = serde_json::from_str(&calls[0].arguments).unwrap();
        assert_eq!(args, json!({"command": "press \"Work Items\"", "app": "brave.exe"}));
    }

    #[test]
    fn sees_whether_the_text_arrived() {
        assert!(shows("done: fill\nbox \"door sens0r\"", "Door sensor"));
        assert!(!shows("done: fill \"door sensor\"\nTitle", "Door sensor"));
    }

    #[test]
    fn knows_when_a_thing_is_made() {
        let act = |steps: &mut Steps, line: &str, screen: &str| {
            let mut result = Ok(format!("done: {line}\n\n{screen}"));
            steps.note(pilot::ACT, &json!({"command": line}), &mut result);
            result.unwrap()
        };
        let mut one = Steps::new("create a work item named falcon two");
        act(&mut one, "fill \"Title\" \"falcon two\"", "box to fill in, showing \"falcon two\" top left at 1,2");
        // Still in the form: something may be missing in it.
        act(&mut one, "press \"Save\"", "box to fill in, showing \"falcon two\" top left at 1,2\ntext \"Severity is required\" at 1,2");
        assert_eq!(one.is_made(), None);
        act(&mut one, "press \"Save\"", "Looking at: DELTA-520 - falcon two < Delta - Brave (brave.exe)");
        assert_eq!(one.is_made().unwrap(), "Done. \"falcon two\" is saved.");
        let mut two = Steps::new("create a document named door and write hello in it");
        act(&mut two, "fill \"Name\" \"door\"", "");
        let text = act(&mut two, "press \"0K\"", "text \"door\" top left at 1,2");
        assert!(two.is_made().is_none() && text.contains("that part is DONE"), "{text}");
        assert!(!finishes("press \"Save as template...\"") && finishes("press \"CREATE...\"") && !finishes("press \"Create New Work Item\""));
    }

    #[test]
    fn an_early_end_is_checked() {
        let mut steps = Steps::new("create work item name falcon");
        assert!(!steps.is_early());
        let mut result = Ok("done: press \"Work Items\"\n\nOpen windows: x".to_string());
        steps.note(pilot::ACT, &json!({}), &mut result);
        let text = result.unwrap();
        assert!(text.contains("THE TASK: \"create work item name falcon\"") && text.contains("1. press \"Work Items\""), "{text}");
        assert!(steps.is_early() && !steps.is_checked());
        assert!(steps.check("Clicked on Work Items.", "SCREEN").contains("You wanted to say"));
        assert!(!steps.is_early() && steps.is_checked());
        steps.did("press \"Save\"");
        assert!(steps.is_early() && steps.reminder().contains("Do not press it again"));
        // One plain click needs no second look.
        let mut small = Steps::new("click on edit");
        small.did("press \"Edit\"");
        assert!(!small.is_early());
    }
}

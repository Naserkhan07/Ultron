//! The whole team on one goal: plan, do, review, improve. Started by the user
//! with /team. The order is kept here, not left to a model, and each step is
//! an ordinary call to one specialist, so it shows in the chat as it happens.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use crate::{App, agents, chat::{Desk, NOT_APPROVED}, context};

/// What the message box writes for /team.
const COMMAND: &str = ":command[/team]{name=team}";
/// Steps in a plan, and repairs after one review.
const MOST_STEPS: usize = 6;
const MOST_FIXES: usize = 3;
/// How often the work is reviewed; repairs come between two reviews.
const REVIEWS: usize = 2;
/// Of each earlier result, what the next specialist is given.
const SHARED: usize = 5_000;

#[derive(Debug, PartialEq)]
struct Step {
    role: String,
    task: String,
}

/// The goal, if the message asks for the team.
pub fn goal(text: &str) -> Option<String> {
    let text = text.trim();
    let goal = if text.contains(COMMAND) { text.replacen(COMMAND, "", 1) } else { text.strip_prefix("/team ")?.to_string() };
    Some(goal.trim().to_string()).filter(|g| !g.is_empty())
}

pub const NAME: &str = "team";

pub fn definition() -> Value {
    json!({"type": "function", "function": {"name": NAME,
        "description": "Put the whole specialist team (architect, builder, researcher, creator, marketer, sales and others) on one large goal: they plan it, do it, review it and repair it. \
            Call it by yourself, without asking, when the user wants something big made or worked out in several parts, such as a website, a report with research or a business plan. Not for questions, small tasks or using apps: it takes minutes.",
        "parameters": {"type": "object", "properties": {"goal": {"type": "string", "description": "All the user wants, in full"}}, "required": ["goal"]}}})
}

/// Whether a message is a goal for the whole team, without /team: something
/// is to be made, and it is large or has several different parts.
pub fn is_big(text: &str) -> bool {
    static MAKE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:(?:ok(?:ay)?|hey|hi|please|now|so|ultron|can you|could you|will you|would you|help me(?: to)?|i want(?: you)?(?: to)?|i need(?: you)?(?: to)?|let's)[\s,.!]+)*(?:build|create|make|develop|design|write|plan|research|prepare|launch|produce|analy[sz]e|set up|come up with|start|compare|find)\b").unwrap()
    });
    static THINGS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(web\s?sites?|web\s?pages?|landing page|apps?|applications?|games?|dashboards?|tools?|scripts?|programs?|reports?|presentations?|slides|pitch(?: deck)?|documents?|business plan|marketing plan|plans?|strateg(?:y|ies)|campaigns?|courses?|proposals?|calendars?|spreadsheets?|budgets?|case stud(?:y|ies)|e-?books?|portfolio|blogs?|articles?|newsletters?|databases?|back\s?end|front\s?end|tests?|documentation|logo|brand)\b").unwrap()
    });
    static WORK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(research|competitors?|design|write|build|code|test|compare|market(?:ing)?|analy[sz]e|review|launch|plan|publish)\w*\b").unwrap()
    });
    static WHOLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(complete|full|fully|entire|end[- ]to[- ]end|from scratch|whole|in detail|detailed|professional|step by step|everything)\b").unwrap());
    // Work inside an open app is for the mouse, not the team.
    static HERE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(in|on|into) (notepad|word|excel|outlook|teams|chrome|brave|this (?:window|page|tab|file|document|field)|the (?:open|current)\b)|\b(?:new|this|the) (?:tab|folder|file|window)\b|\bopen\b|\bclick\b|\bpolarion\b|\bwork\s?items?\b").unwrap()
    });
    let words = text.split_whitespace().count();
    if words < 7 || words > 400 || !MAKE.is_match(text.trim()) || HERE.is_match(text) {
        return false;
    }
    let different = |find: &Regex| {
        let mut all: Vec<String> = find.captures_iter(text).map(|m| m[1].to_lowercase().trim_end_matches('s').to_string()).collect();
        all.sort();
        all.dedup();
        all.len()
    };
    let (things, work) = (different(&THINGS), different(&WORK));
    things >= 1 && (things >= 3 || work >= 3 || (things >= 2 && work >= 2) || (WHOLE.is_match(text) && words >= 8))
}

/// The first JSON object with `key` in it; models like to write around it.
fn object_with(text: &str, key: &str) -> Option<Value> {
    text.match_indices('{').find_map(|(at, _)| {
        let value = serde_json::Deserializer::from_str(&text[at..]).into_iter::<Value>().next()?.ok()?;
        value.get(key).is_some().then_some(value)
    })
}

/// Every object with a task in it, in order. Small models close a list too
/// early, and then the rest of the plan stands outside of it.
fn tasks_in(text: &str) -> Value {
    let (mut found, mut from) = (Vec::new(), 0);
    while let Some(at) = text[from..].find('{').map(|i| from + i) {
        let mut objects = serde_json::Deserializer::from_str(&text[at..]).into_iter::<Value>();
        from = at + 1;
        if let Some(Ok(object)) = objects.next().filter(|o| o.as_ref().is_ok_and(|o| o["task"].is_string())) {
            from = at + objects.byte_offset();
            found.push(object);
        }
    }
    Value::Array(found)
}

fn steps(list: &Value, most: usize) -> Vec<Step> {
    let list = list.as_array().into_iter().flatten();
    list.filter_map(|s| {
        let task = s["task"].as_str().map(str::trim).filter(|t| !t.is_empty())?;
        // The operator has every tool, so it can take what nobody else is named for.
        let role = s["role"].as_str().and_then(agents::role).map_or("operator", |r| r.id);
        Some(Step { role: role.into(), task: task.into() })
    })
    .take(most)
    .collect()
}

fn so_far(done: &[(String, String)]) -> String {
    if done.is_empty() {
        return "Nothing has been done yet.".into();
    }
    done.iter().map(|(who, what)| format!("### {who}\n{}", context::clip(what, SHARED))).collect::<Vec<_>>().join("\n\n")
}

/// Whether to end early: the user said no, took over, or pressed Escape twice.
fn halted(app: &App, desk: &Desk) -> bool {
    crate::takeover::stopped() || app.approvals.refused(desk.session())
}

/// Works on `goal` and returns what Ultron needs to know for its answer.
pub async fn run(app: &App, desk: &mut Desk<'_>, goal: &str) -> String {
    let team: Vec<String> = agents::ROLES.iter().filter(|r| r.works()).map(|r| format!("{}: {}", r.id, r.can())).collect();
    let ask = |role: &str, task: String| json!({"role": role, "task": task});
    let plan = desk.call(app, agents::CONSULT, ask("architect", format!(
        "Goal from the user:\n{goal}\n\nPlan it as the fewest steps that reach it, at most {MOST_STEPS}, in order. One specialist does \
         each step and sees the results of the steps before it. Each task must say exactly what to make or find out and, for files, \
         the file name. Add a research step only if something has to be looked up. Do not add steps for reviewing or reporting; that happens anyway. The specialists:\n{}\n\n\
         Answer with this JSON only: {{\"steps\": [{{\"role\": \"researcher\", \"task\": \"...\"}}]}}", team.join("\n")))).await;
    if let Err(why) = &plan {
        return cut_short(why, &[]);
    }
    let mut todo = plan.map(|p| steps(&tasks_in(&p), MOST_STEPS)).unwrap_or_default();
    if todo.is_empty() {
        todo.push(Step { role: "operator".into(), task: goal.into() });
    }

    let mut done: Vec<(String, String)> = Vec::new();
    let mut verdict = "The work was not reviewed.".to_string();
    for round in 0..REVIEWS {
        for step in todo.drain(..) {
            if halted(app, desk) {
                return stopped(&done);
            }
            let task = format!("The user's goal, for background only:\n{goal}\n\nResults so far:\n{}\n\nYour task, and nothing beyond it; others do the rest:\n{}", so_far(&done), step.task);
            let result = desk.call(app, agents::CONSULT, ask(&step.role, task)).await;
            // Only a specialist that got no model fails as a whole; the next would too.
            let why = result.as_ref().err().cloned();
            done.push((format!("{}: {}", step.role, step.task), result.unwrap_or_else(|e| format!("FAILED: {e}"))));
            if let Some(why) = why {
                return cut_short(&why, &done);
            }
        }
        if halted(app, desk) {
            return stopped(&done);
        }
        let review = desk.call(app, agents::CONSULT, ask("critic", format!(
            "Goal from the user:\n{goal}\n\nWhat the team did:\n{}\n\nCheck it. Open the files that were made and compare them with the \
             goal; trust the list of actions, not claims. Files must have exactly the names the user gave. Ask only for repairs that matter, at most {MOST_FIXES}. Say what you \
             checked in a few sentences and end with JSON. If the goal is reached: {{\"done\": true, \"fixes\": []}}. If not: \
             {{\"done\": false, \"fixes\": [{{\"role\": \"builder or another specialist\", \"task\": \"what is wrong and how to repair it\"}}]}}. \
             done is true only if every part of the goal is reached and the actions show that it worked; something that was to be \
             run or tested but was not is not done.", so_far(&done)))).await;
        let Ok(review) = review else { break };
        let found = object_with(&review, "done");
        let refused = said_no(&done);
        let passed = !refused && found.as_ref().is_some_and(passes);
        verdict = format!("Review {}: {}\n{}", round + 1, if passed { "goal reached" } else if refused { "NOT finished, because the user said no to an action (marked FAILED above); say which part is missing" } else { "NOT confirmed as finished" }, context::clip(&review, SHARED));
        todo = found.map(|v| steps(&v["fixes"], MOST_FIXES)).unwrap_or_default();
        // Repairs would only ask for the same again.
        if passed || refused || todo.is_empty() || round + 1 == REVIEWS {
            break;
        }
    }

    // What was learned is kept only with the user's yes: later chats follow it.
    // So a scheduled run, where nobody is asked, keeps nothing.
    if !desk.unattended() && !halted(app, desk) && !said_no(&done) {
        let lesson = desk.call(app, agents::CONSULT, ask("evolver", format!(
            "Goal:\n{goal}\n\nWhat was done:\n{}\n\n{verdict}\n\nIs there one lesson that would make the next job of this kind go better? \
             Base it on something that went wrong or slowly here, not on general advice. Answer with one sentence, or with NONE.", so_far(&done)))).await;
        if let Some(lesson) = lesson.ok().and_then(|l| worth_keeping(&l)) {
            let _ = desk.call(app, "remember", json!({"note": format!("Team lesson: {lesson}")})).await;
        }
    }
    format!("Results:\n{}\n\n{verdict}", so_far(&done))
}

/// A review that asks for repairs has not passed, whatever it says.
fn passes(review: &Value) -> bool {
    review["done"] == true && review["fixes"].as_array().is_none_or(|f| f.is_empty())
}

fn said_no(done: &[(String, String)]) -> bool {
    done.iter().any(|(_, what)| what.contains(&format!("FAILED: {NOT_APPROVED}")))
}

fn stopped(done: &[(String, String)]) -> String {
    format!("The user stopped the work before it was finished. Do not go on with it. Done until then:\n{}", so_far(done))
}

fn cut_short(why: &str, done: &[(String, String)]) -> String {
    format!("The work stopped before it was finished: {why}\nDone until then:\n{}", so_far(done))
}

/// The evolver's sentence, without its heading; nothing if it found none.
fn worth_keeping(said: &str) -> Option<String> {
    let line = said.lines().skip(1).map(str::trim).find(|l| !l.is_empty())?;
    let none = line.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    (!none.starts_with("none") && line.len() > 15).then(|| context::clip(line, 400).to_string())
}

/// Ultron's instructions for the answer after a team run. They replace the
/// usual ones, which are about using tools: there are none left to use here.
pub fn closing(report: &str) -> String {
    format!(
        "You are Ultron, the user's assistant on this Windows PC. Your team has just worked on the user's message and is \
         finished; you cannot call anyone or do anything more now. In plain words, without JSON, tell the user the result: what was made or found, the \
         full path of each file, what the review found, and what is unfinished or needs the user. Say plainly if \
         something failed. Keep it short, in the language of the user. Claim nothing that is not in this report:\n{report}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_command_calls_the_team() {
        assert_eq!(goal(":command[/team]{name=team} make a site").as_deref(), Some("make a site"));
        assert_eq!(goal("/team make a site").as_deref(), Some("make a site"));
        assert_eq!(goal("ask the team to make a site"), None);
        assert_eq!(goal(":command[/team]{name=team} "), None);
    }

    #[test]
    fn knows_a_big_goal_without_the_command() {
        for big in [
            "Build a complete website for my bakery with a menu and a contact page",
            "Research my competitors, write a marketing plan and design a landing page",
            "Hey Ultron, I want you to create a full business plan for a coffee shop in Hyderabad",
            "make a to-do app, test it and write its documentation",
        ] {
            assert!(is_big(big), "{big}");
        }
        for small in ["write an email to my manager that I am late", "make a new folder called reports", "create a file called budget", "what is a business plan and how do I write one?",
            "open Excel and make a budget report", "write a complete sentence", "plan my day", "find a good website for recipes", "make the text in this document bold and big please"] {
            assert!(!is_big(small), "{small}");
        }
    }

    #[test]
    fn reads_plans_that_models_wrap_in_words() {
        let said = "Architect agent:\nHere {is} it:\n```json\n{\"steps\": [{\"role\": \"Builder\", \"task\": \"write a.py\"}, \
                    {\"role\": \"wizard\", \"task\": \"cast\"}, {\"role\": \"critic\"}]}\n```";
        let plan = steps(&tasks_in(said), 6);
        assert_eq!(plan, [Step { role: "builder".into(), task: "write a.py".into() }, Step { role: "operator".into(), task: "cast".into() }]);
        assert!(object_with("no json here {", "steps").is_none());
        // As a real one was: the list closed after its first step.
        let broken = r#"{"steps": [{"role": "researcher", "task": "a {b}"}]}, {"role": "builder", "task": "c"}]}"#;
        assert_eq!(steps(&tasks_in(broken), 6).iter().map(|s| s.task.as_str()).collect::<Vec<_>>(), ["a {b}", "c"]);
        assert_eq!(steps(&json!([{"task": "a"}, {"task": "b"}]), 1).len(), 1);
    }

    #[test]
    fn a_no_or_a_repair_means_it_is_not_done() {
        assert!(passes(&json!({"done": true, "fixes": []})) && passes(&json!({"done": true})));
        assert!(!passes(&json!({"done": true, "fixes": [{"task": "run it"}]})) && !passes(&json!({"done": "yes"})));
        let of = |what: &str| vec![("builder: x".to_string(), what.to_string())];
        assert!(said_no(&of("- execute_shell_command {} -> FAILED: The user did not approve this action")));
        assert!(!said_no(&of("- read_file {} -> FAILED: not found")));
    }

    #[test]
    fn keeps_only_a_real_lesson() {
        assert_eq!(worth_keeping("Evolver agent:\nNONE"), None);
        assert_eq!(worth_keeping("Evolver agent:\n**None.**"), None);
        assert_eq!(worth_keeping("Evolver agent:\n\nCheck that Python is installed first.").as_deref(), Some("Check that Python is installed first."));
    }
}

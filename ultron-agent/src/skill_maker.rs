//! Making a new skill: plan, draft, validate, publish. Follows the scripts of
//! QwenPaw's make-skill skill (Apache-2.0), without Python or the `qwenpaw`
//! program they called.

use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use regex::Regex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const TYPES: [&str; 3] = ["instruction", "template", "workflow"];
const FOLDERS: [&str; 5] = ["scripts", "references", "templates", "assets", "evals"];

pub fn run(workspace: &Path, agent_dir: &Path, args: &Value) -> Result<String, String> {
    let text = |name: &str| args[name].as_str().ok_or_else(|| format!("missing argument '{name}'"));
    let result = match args["operation"].as_str() {
        Some("plan") => save_plan(workspace, &args["plan"], args["plan_id"].as_str())?,
        Some("init") => start_draft(workspace, text("plan_id")?)?,
        Some("validate") => validate(workspace, text("draft_id")?)?,
        Some("publish") => publish(workspace, agent_dir, text("draft_id")?, text("expected_digest")?)?,
        _ => return Err("operation must be plan, init, validate or publish".into()),
    };
    Ok(result.to_string())
}

/// `.qwenpaw/make-skill/<kind>` in the working folder, refusing links, which
/// could point anywhere.
fn private(workspace: &Path, kind: &str) -> Result<PathBuf, String> {
    let mut folder = workspace.to_path_buf();
    for part in [".qwenpaw", "make-skill", kind] {
        folder.push(part);
        match fs::symlink_metadata(&folder) {
            Ok(found) if !found.is_dir() => return Err(format!("{} is not a plain folder", folder.display())),
            Ok(_) => {}
            Err(_) => fs::create_dir_all(&folder).map_err(|e| e.to_string())?,
        }
    }
    Ok(folder)
}

fn is_name(name: &str) -> bool {
    name.len() <= 64
        && name.split('-').all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
}

/// The folder for an id this module handed out. An id is a name, never a path.
fn existing(workspace: &Path, kind: &str, id: &str) -> Result<PathBuf, String> {
    let plain = id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if id.is_empty() || id.len() > 90 || !plain {
        return Err("that is not an id this tool returned".into());
    }
    let folder = private(workspace, kind)?.join(id);
    if !fs::symlink_metadata(&folder).is_ok_and(|m| m.is_dir()) {
        return Err(format!("there is no {} '{id}'", kind.trim_end_matches('s')));
    }
    Ok(folder)
}

fn new_folder(workspace: &Path, kind: &str, name: &str) -> Result<PathBuf, String> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let folder = private(workspace, kind)?.join(format!("{name}-{stamp}"));
    fs::create_dir(&folder).map_err(|e| e.to_string())?;
    Ok(folder)
}

fn id_of(folder: &Path) -> String {
    folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// A plan in one fixed shape, or everything that is wrong with it.
fn normalize(plan: &Value) -> Result<Value, String> {
    if !plan.is_object() {
        return Err("plan must be an object".into());
    }
    let mut errors = Vec::new();
    let mut text = |field: &str| match plan[field].as_str().map(str::trim) {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => {
            errors.push(format!("{field}: must not be empty"));
            String::new()
        }
    };
    let (focus, goal, kind) = (text("focus"), text("goal"), text("type"));
    let name = text("name")
        .to_lowercase()
        .split(|c: char| c.is_whitespace() || c == '_' || c == '-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");

    let mut list = |field: &str, required: bool| {
        let mut items: Vec<String> = Vec::new();
        for item in plan[field].as_array().into_iter().flatten() {
            match item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                Some(s) if !items.iter().any(|i| i == s) => items.push(s.into()),
                Some(_) => {}
                None => errors.push(format!("{field}: every entry must be text")),
            }
        }
        if required && items.is_empty() {
            errors.push(format!("{field}: must be a list with at least one entry"));
        }
        items
    };
    let (steps, package, warnings) = (list("steps", true), list("package", true), list("warnings", false));

    if !name.is_empty() && !is_name(&name) {
        errors.push("name: use lowercase letters, digits and hyphens, 64 at most".into());
    }
    if !kind.is_empty() && !TYPES.contains(&kind.as_str()) {
        errors.push(format!("type: choose from {}", TYPES.join(", ")));
    }
    let revision = plan["revision"].as_u64().filter(|r| *r > 0);
    if revision.is_none() {
        errors.push("revision: must be a positive whole number".into());
    }
    if !plan["batch"].is_null() && plan["batch"] != false {
        errors.push("batch: this app cannot run batches; set it to false".into());
    }
    if !plan["execution"].is_null() && plan["execution"] != "foreground" {
        errors.push("execution: only foreground is available here".into());
    }
    for path in &package {
        let parts: Vec<&str> = path.split('/').collect();
        if path.contains(['\\', ':']) || parts.iter().any(|p| matches!(*p, "" | "." | "..")) || path.chars().any(char::is_control) {
            errors.push(format!("package: '{path}' is not a simple relative path"));
        } else if path != "SKILL.md" && path != "agents/openai.yaml" && !(parts.len() > 1 && FOLDERS.contains(&parts[0])) {
            errors.push(format!("package: '{path}' must be in {}", FOLDERS.join(", ")));
        }
    }
    if !package.iter().any(|p| p == "SKILL.md") {
        errors.push("package: must include SKILL.md".into());
    }
    if kind == "template" && !package.iter().any(|p| p.starts_with("templates/") || p.starts_with("assets/")) {
        errors.push("package: a template skill needs a template or asset file".into());
    }
    let mode = plan["test"]["mode"].as_str().unwrap_or("off").to_string();
    let target = plan["test"]["target"].as_str().unwrap_or("").trim().to_string();
    if !["off", "smoke", "eval"].contains(&mode.as_str()) {
        errors.push("test.mode: choose from off, smoke, eval".into());
    } else if mode != "off" && target.is_empty() {
        errors.push("test.target: say what to test".into());
    }

    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    Ok(json!({"revision": revision, "focus": focus, "name": name, "goal": goal, "type": kind,
        "batch": false, "steps": steps, "package": package, "execution": "foreground",
        "test": {"mode": mode, "target": target}, "warnings": warnings}))
}

fn read_plan(folder: &Path) -> Result<Value, String> {
    let bytes = fs::read(folder.join("plan.json")).map_err(|_| "the plan is missing".to_string())?;
    let stored: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    normalize(&stored)
}

fn write_plan(folder: &Path, plan: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(plan).map_err(|e| e.to_string())?;
    fs::write(folder.join("plan.json"), bytes).map_err(|e| e.to_string())
}

fn save_plan(workspace: &Path, candidate: &Value, id: Option<&str>) -> Result<Value, String> {
    let folder = id.map(|id| existing(workspace, "plans", id)).transpose()?;
    let plan = normalize(candidate)?;
    let folder = match folder {
        Some(folder) => folder,
        None => new_folder(workspace, "plans", plan["name"].as_str().unwrap_or_default())?,
    };
    write_plan(&folder, &plan)?;
    Ok(json!({"plan_id": id_of(&folder), "plan": plan}))
}

fn start_draft(workspace: &Path, plan_id: &str) -> Result<Value, String> {
    let plan = read_plan(&existing(workspace, "plans", plan_id)?)?;
    let name = plan["name"].as_str().unwrap_or_default();
    let draft = new_folder(workspace, "drafts", name)?;
    fs::create_dir(draft.join(name)).map_err(|e| e.to_string())?;
    write_plan(&draft, &plan)?;
    Ok(json!({"draft_id": id_of(&draft), "skill_dir": draft.join(name), "planned_files": plan["package"]}))
}

struct Draft {
    skill: PathBuf,
    plan: Value,
}

fn draft(workspace: &Path, id: &str) -> Result<Draft, String> {
    let folder = existing(workspace, "drafts", id)?;
    let plan = read_plan(&folder)?;
    let skill = folder.join(plan["name"].as_str().unwrap_or_default());
    if !fs::symlink_metadata(&skill).is_ok_and(|m| m.is_dir()) {
        return Err("the draft's skill folder is missing".into());
    }
    Ok(Draft { skill, plan })
}

/// The `name:` line of the front matter.
fn front_name(text: &str) -> Option<String> {
    let mut lines = text.lines();
    (lines.next()?.trim_end() == "---").then_some(())?;
    lines
        .take_while(|line| line.trim_end() != "---")
        .find_map(|line| line.strip_prefix("name:"))
        .map(|value| value.trim().trim_matches(['"', '\'']).to_string())
}

/// Files in the draft, what is wrong with it, and a digest of the plan and every
/// file, so publishing can tell that nothing changed since.
fn check(draft: &Draft) -> Result<(Vec<String>, Vec<String>, String), String> {
    let mut errors = Vec::new();
    let mut files = Vec::new();
    for entry in walkdir::WalkDir::new(&draft.skill).min_depth(1) {
        let entry = entry.map_err(|e| e.to_string())?;
        let relative = entry.path().strip_prefix(&draft.skill).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
        if entry.file_type().is_symlink() {
            errors.push(format!("{relative}: links are not allowed"));
        } else if entry.file_type().is_file() {
            files.push(relative);
        }
    }
    files.sort();
    let planned: Vec<&str> = draft.plan["package"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    errors.extend(planned.iter().filter(|p| !files.iter().any(|f| f == *p)).map(|p| format!("{p}: planned but not written")));
    errors.extend(files.iter().filter(|f| !planned.contains(&f.as_str())).map(|f| format!("{f}: not in the approved plan")));

    if let Ok(text) = fs::read_to_string(draft.skill.join("SKILL.md")) {
        if front_name(&text).as_deref() != draft.plan["name"].as_str() {
            errors.push("SKILL.md: the front matter needs `name:` matching the plan".into());
        }
        let about = crate::skills::description(&text);
        if about.is_empty() || about.len() > 1024 {
            errors.push("SKILL.md: needs a `description:` of 1024 characters at most".into());
        }
        let links = Regex::new(r"\[[^\]]*\]\(([^)\s]+)").map_err(|e| e.to_string())?;
        for found in links.captures_iter(&text) {
            let target = found[1].trim_matches(['<', '>']);
            // Page anchors and web addresses are not files of the skill.
            if target.starts_with(['#', '/']) || target.split('/').next().is_some_and(|first| first.contains(':')) {
                continue;
            }
            let file = target.split(['#', '?']).next().unwrap_or_default().replace("%20", " ");
            if Path::new(&file).components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
                errors.push(format!("SKILL.md: '{target}' leaves the skill folder"));
            } else if !draft.skill.join(&file).exists() {
                errors.push(format!("SKILL.md: '{target}' does not exist"));
            }
        }
    }
    let mut digest = Sha256::new();
    digest.update(draft.plan.to_string());
    for relative in &files {
        let data = fs::read(draft.skill.join(relative)).map_err(|e| e.to_string())?;
        if (relative.starts_with("scripts/") || relative.starts_with("evals/"))
            && relative.ends_with(".json")
            && serde_json::from_slice::<Value>(&data).is_err()
        {
            errors.push(format!("{relative}: not valid JSON"));
        }
        for bytes in [relative.as_bytes(), &data] {
            digest.update((bytes.len() as u64).to_be_bytes());
            digest.update(bytes);
        }
    }
    Ok((files, errors, hex::encode(digest.finalize())))
}

fn validate(workspace: &Path, id: &str) -> Result<Value, String> {
    let (files, errors, digest) = check(&draft(workspace, id)?)?;
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let warnings: &[&str] = if files.iter().any(|f| f.ends_with(".py")) {
        &["Python scripts were not checked, and need Python installed to run."]
    } else {
        &[]
    };
    Ok(json!({"digest": digest, "files": files, "warnings": warnings, "security_scan": "not run"}))
}

fn publish(workspace: &Path, agent_dir: &Path, id: &str, expected: &str) -> Result<Value, String> {
    let draft = draft(workspace, id)?;
    let (files, errors, digest) = check(&draft)?;
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    if digest != expected {
        return Err("the draft changed after it was validated; validate it again".into());
    }
    let name = draft.plan["name"].as_str().unwrap_or_default();
    let target = workspace.join("skills").join(name);
    // A skill of the same name in QwenPaw's folder would be hidden by this one.
    if target.exists() || agent_dir.join("skills").join(name).exists() {
        return Err(format!("a skill named '{name}' already exists; choose another name"));
    }
    for relative in &files {
        let to = target.join(relative);
        let copied = to
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::copy(draft.skill.join(relative), &to).map(|_| ()));
        if let Err(e) = copied {
            // Half a skill must not be left switched on.
            let _ = fs::remove_dir_all(&target);
            return Err(format!("could not publish: {e}"));
        }
    }
    if let Some(folder) = draft.skill.parent() {
        let _ = fs::remove_dir_all(folder);
    }
    Ok(json!({"name": name, "path": target, "files": files, "invocation": format!("/{name}")}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_drafts_checks_and_publishes() {
        let root = std::env::temp_dir().join(format!("ultron-maker-{}", uuid::Uuid::new_v4()));
        let (work, agent) = (root.join("work"), root.join("agent"));
        fs::create_dir_all(agent.join("skills/taken")).unwrap();
        fs::create_dir_all(&work).unwrap();
        let call = |args: Value| run(&work, &agent, &args).map(|s| serde_json::from_str::<Value>(&s).unwrap());
        let plan = json!({"revision": 1, "focus": "f", "name": "Weekly Report", "goal": "g", "type": "workflow",
            "batch": false, "steps": ["write it"], "package": ["SKILL.md", "references/a.md"]});

        let mut bad = plan.clone();
        bad["package"] = json!(["SKILL.md", "../x"]);
        bad["batch"] = json!(true);
        let why = call(json!({"operation": "plan", "plan": bad})).unwrap_err();
        assert!(why.contains("../x") && why.contains("batch"), "{why}");
        assert!(call(json!({"operation": "init", "plan_id": "../../etc"})).is_err());

        let saved = call(json!({"operation": "plan", "plan": plan})).unwrap();
        assert_eq!(saved["plan"]["name"], "weekly-report");
        let started = call(json!({"operation": "init", "plan_id": saved["plan_id"]})).unwrap();
        let skill = PathBuf::from(started["skill_dir"].as_str().unwrap());
        let id = started["draft_id"].clone();
        let validate = json!({"operation": "validate", "draft_id": id});
        assert!(call(validate.clone()).unwrap_err().contains("planned but not written"));

        fs::create_dir_all(skill.join("references")).unwrap();
        fs::write(skill.join("references/a.md"), "a").unwrap();
        let front = "---\nname: weekly-report\ndescription: Write it\n---\n[a](references/a.md)";
        fs::write(skill.join("SKILL.md"), format!("{front} [b](../b)")).unwrap();
        assert!(call(validate.clone()).unwrap_err().contains("leaves the skill folder"));
        fs::write(skill.join("SKILL.md"), front).unwrap();
        let digest = call(validate.clone()).unwrap()["digest"].clone();

        fs::write(skill.join("references/a.md"), "changed").unwrap();
        let publish = |digest: &Value| call(json!({"operation": "publish", "draft_id": id, "expected_digest": digest}));
        assert!(publish(&digest).unwrap_err().contains("changed"));
        let digest = call(validate).unwrap()["digest"].clone();
        assert_eq!(publish(&digest).unwrap()["invocation"], "/weekly-report");
        assert!(work.join("skills/weekly-report/references/a.md").is_file());
        fs::remove_dir_all(root).unwrap();
    }
}

//! `grep_search` and `glob_search`.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use globset::{Glob, GlobBuilder, GlobMatcher};
use regex::RegexBuilder;
use walkdir::WalkDir;

const MAX_HITS: usize = 200;
const MAX_FILE: u64 = 2_000_000;
const TIME_LIMIT: Duration = Duration::from_secs(30);
const SKIPPED: [&str; 6] = [".git", "node_modules", "target", "__pycache__", ".venv", "venv"];

/// Regular files under `root`. Links are not followed, and `off_limits` folders
/// are never entered. Both must already be resolved paths.
fn files<'a>(root: &'a Path, off_limits: &'a [PathBuf]) -> impl Iterator<Item = PathBuf> + 'a {
    let start = Instant::now();
    WalkDir::new(root)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(move |entry| {
            let skipped = entry.depth() > 0
                && entry.file_type().is_dir()
                && entry.file_name().to_str().is_some_and(|name| SKIPPED.contains(&name));
            !skipped && !off_limits.iter().any(|folder| entry.path().starts_with(folder))
        })
        .take_while(move |_| start.elapsed() < TIME_LIMIT)
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| entry.into_path())
}

fn shown(path: &Path, root: &Path) -> String {
    let relative = path.strip_prefix(root).ok().filter(|p| !p.as_os_str().is_empty());
    relative.unwrap_or(path).display().to_string().replace('\\', "/")
}

fn matcher(pattern: &str) -> Result<GlobMatcher, String> {
    Ok(GlobBuilder::new(pattern).literal_separator(true).build().map_err(|e| e.to_string())?.compile_matcher())
}

pub fn glob(root: &Path, pattern: &str, off_limits: &[PathBuf]) -> Result<String, String> {
    let wanted = matcher(pattern)?;
    let found: Vec<String> = files(root, off_limits)
        .filter(|path| path.strip_prefix(root).is_ok_and(|p| wanted.is_match(p)))
        .take(MAX_HITS)
        .map(|path| shown(&path, root))
        .collect();
    Ok(if found.is_empty() { "No files match.".into() } else { found.join("\n") })
}

pub struct Grep<'a> {
    pub pattern: &'a str,
    pub is_regex: bool,
    pub case_sensitive: bool,
    pub context_lines: usize,
    pub include: Option<&'a str>,
}

pub fn grep(root: &Path, query: Grep, off_limits: &[PathBuf]) -> Result<String, String> {
    if query.pattern.is_empty() {
        return Err("pattern is empty".into());
    }
    let pattern = if query.is_regex { query.pattern.to_string() } else { regex::escape(query.pattern) };
    let pattern = RegexBuilder::new(&pattern).case_insensitive(!query.case_sensitive).build()
        .map_err(|e| e.to_string())?;
    let include = query.include
        .map(|p| Glob::new(p).map(|g| g.compile_matcher()).map_err(|e| e.to_string()))
        .transpose()?;
    let around = query.context_lines.min(5);

    let mut out = Vec::new();
    let mut hits = 0;
    for path in files(root, off_limits) {
        if include.as_ref().is_some_and(|i| !path.file_name().is_some_and(|name| i.is_match(name))) {
            continue;
        }
        if fs::metadata(&path).map_or(true, |m| m.len() > MAX_FILE) {
            continue;
        }
        // Files that are not UTF-8 text are skipped.
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let lines: Vec<&str> = text.lines().collect();
        let name = shown(&path, root);
        for (i, line) in lines.iter().enumerate() {
            if !pattern.is_match(line) {
                continue;
            }
            let last = (i + around).min(lines.len() - 1);
            for (n, near) in lines.iter().enumerate().take(last + 1).skip(i.saturating_sub(around)) {
                let mark = if n == i { ":" } else { "-" };
                out.push(format!("{name}{mark}{}{mark} {}", n + 1, crate::context::clip(near, 300)));
            }
            hits += 1;
            if hits == MAX_HITS {
                out.push("[more matches not shown]".into());
                return Ok(out.join("\n"));
            }
        }
    }
    Ok(if out.is_empty() { "No matches.".into() } else { out.join("\n") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_without_entering_protected_folders() {
        let root = std::env::temp_dir().join(format!("ultron-search-{}", uuid::Uuid::new_v4()));
        for (path, text) in [("a.txt", "one\nNeedle here\nthree"), ("sub/b.rs", "needle"), ("secret/c.txt", "needle")] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let root = root.canonicalize().unwrap();
        let off = [root.join("secret")];
        let query = |case_sensitive, include| Grep { pattern: "needle", is_regex: false, case_sensitive, context_lines: 0, include };

        assert_eq!(grep(&root, query(true, None), &off).unwrap(), "sub/b.rs:1: needle");
        assert_eq!(grep(&root, query(false, Some("*.txt")), &off).unwrap(), "a.txt:2: Needle here");
        assert_eq!(glob(&root, "*.txt", &off).unwrap(), "a.txt");
        assert_eq!(glob(&root, "**/*.rs", &off).unwrap(), "sub/b.rs");
        assert_eq!(glob(&root, "**/c.txt", &off).unwrap(), "No files match.");
        fs::remove_dir_all(root).unwrap();
    }
}

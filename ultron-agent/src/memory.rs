//! Long-term memory: Markdown notes, as QwenPaw keeps them. New notes go in
//! the app's working folder; QwenPaw's own notes are only read.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const MAX_HITS: usize = 8;

/// `MEMORY.md` and `memory/**.md` under one folder.
fn notes(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: u8, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            // Links are skipped: they could point anywhere.
            if kind.is_dir() && depth > 0 {
                walk(&entry.path(), depth - 1, found);
            } else if kind.is_file() && entry.path().extension().is_some_and(|e| e == "md") {
                found.push(entry.path());
            }
        }
    }
    let mut found = Vec::new();
    let main = root.join("MEMORY.md");
    if fs::symlink_metadata(&main).is_ok_and(|m| m.is_file()) {
        found.push(main);
    }
    walk(&root.join("memory"), 2, &mut found);
    found
}

/// Lines that contain the most words of the query, best first.
pub fn search(roots: &[&Path], query: &str) -> String {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut hits = Vec::new();
    for path in roots.iter().flat_map(|root| notes(root)) {
        let Ok(text) = fs::read_to_string(&path) else { continue };
        for (number, line) in text.lines().enumerate() {
            let lower = line.to_lowercase();
            let score = words.iter().filter(|w| lower.contains(w.as_str())).count();
            if score > 0 {
                let place = format!("{}:{}", path.display(), number + 1);
                hits.push((score, place, crate::context::clip(line.trim(), 400).to_string()));
            }
        }
    }
    if hits.is_empty() {
        return "Nothing in memory matches.".into();
    }
    hits.sort_by_key(|hit| std::cmp::Reverse(hit.0));
    hits.iter()
        .take(MAX_HITS)
        .map(|(_, place, line)| format!("{place}: {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Notes that match a message, recalled before each turn so the model sees
/// them with where they came from. Short and common words are left out.
pub fn recall(roots: &[&Path], message: &str) -> Option<String> {
    let mut words: Vec<String> = message
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 4)
        .map(str::to_lowercase)
        .collect();
    words.sort();
    words.dedup();
    if words.is_empty() {
        return None;
    }
    let found = search(roots, &words.join(" "));
    (found != "Nothing in memory matches.").then(|| crate::context::clip(&found, 3_000).to_string())
}

/// Append one dated note to `MEMORY.md`.
pub fn remember(root: &Path, note: &str) -> std::io::Result<PathBuf> {
    let path = root.join("MEMORY.md");
    if fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
        return Err(std::io::Error::other("MEMORY.md is not a regular file"));
    }
    let mut file = fs::OpenOptions::new().create(true).append(true).open(&path)?;
    let line = note.split_whitespace().collect::<Vec<_>>().join(" ");
    writeln!(file, "- {}: {line}", chrono::Local::now().format("%Y-%m-%d"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_was_remembered() {
        let root = std::env::temp_dir().join(format!("ultron-memory-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("memory")).unwrap();
        fs::write(root.join("memory/old.md"), "The server is in the basement\n").unwrap();
        remember(&root, "The user prefers\nshort answers").unwrap();
        let found = search(&[&root], "SHORT answers");
        assert!(found.contains("MEMORY.md:1") && found.contains("prefers short answers"), "{found}");
        assert!(search(&[&root], "basement").contains("old.md:1"));
        assert_eq!(search(&[&root], "zebra"), "Nothing in memory matches.");
        fs::remove_dir_all(root).unwrap();
    }
}

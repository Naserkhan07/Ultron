//! Word, Excel and PowerPoint files, without Python or LibreOffice.
//!
//! `merge_runs`, `add_slide` and `clean` follow the scripts of the same names
//! in QwenPaw's docx and pptx skills (Apache-2.0). `accept_changes` replaces a
//! script that needed LibreOffice.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::{Read, Write},
    path::Path,
};

use regex::Regex;
use serde_json::{Map, Value, json};

/// Unpacked size beyond which a file is refused, so a small zip cannot fill memory.
const MAX_UNPACKED: u64 = 200_000_000;

// ---------------------------------------------------------------- package

/// The parts of an Office file, read from the file itself or an unpacked folder.
pub struct Package {
    parts: Vec<(String, Vec<u8>)>,
    removed: Vec<String>,
    changed: HashSet<String>,
}

impl Package {
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut parts = Vec::new();
        let mut total = 0;
        let mut room = |size: u64| {
            total += size;
            if total > MAX_UNPACKED { Err("the file is too large when unpacked".to_string()) } else { Ok(()) }
        };
        if path.is_dir() {
            for entry in walkdir::WalkDir::new(path).sort_by_file_name() {
                let entry = entry.map_err(|e| e.to_string())?;
                if !entry.file_type().is_file() {
                    continue;
                }
                room(entry.metadata().map_err(|e| e.to_string())?.len())?;
                let name = entry.path().strip_prefix(path).map_err(|e| e.to_string())?;
                let data = std::fs::read(entry.path()).map_err(|e| e.to_string())?;
                parts.push((name.to_string_lossy().replace('\\', "/"), data));
            }
        } else {
            let file = std::fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
            let mut zip = zip::ZipArchive::new(file).map_err(|_| "this is not an Office file".to_string())?;
            for i in 0..zip.len() {
                let entry = zip.by_index(i).map_err(|e| e.to_string())?;
                if entry.is_dir() {
                    continue;
                }
                let name = entry.name().map_err(|e| e.to_string())?.replace('\\', "/");
                // A name such as `../x` would be written outside the folder.
                if entry.enclosed_name().is_none() {
                    return Err(format!("unsafe name in the file: {name}"));
                }
                // The size in the header cannot be trusted, so the read is capped.
                let mut data = Vec::new();
                entry.take(MAX_UNPACKED + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
                room(data.len() as u64)?;
                parts.push((name, data));
            }
        }
        Ok(Self { parts, removed: Vec::new(), changed: HashSet::new() })
    }

    /// Write as an Office file.
    pub fn save_file(&self, path: &Path) -> Result<(), String> {
        let temporary = path.with_extension("ultron-tmp");
        let written = (|| {
            let file = std::fs::File::create(&temporary).map_err(|e| e.to_string())?;
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            // Office expects the list of content types first.
            let first = self.parts.iter().filter(|p| p.0 == "[Content_Types].xml");
            let rest = self.parts.iter().filter(|p| p.0 != "[Content_Types].xml");
            for (name, data) in first.chain(rest) {
                zip.start_file(name.as_str(), options).map_err(|e| e.to_string())?;
                zip.write_all(data).map_err(|e| e.to_string())?;
            }
            zip.finish().map_err(|e| e.to_string())?;
            std::fs::rename(&temporary, path).map_err(|e| e.to_string())
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        written
    }

    /// Write every part into a folder.
    pub fn unpack(&self, folder: &Path) -> Result<(), String> {
        for (name, data) in &self.parts {
            write_part(folder, name, data)?;
        }
        Ok(())
    }

    /// Put the changes back where the package came from, or into `output`.
    pub fn save(&self, source: &Path, output: Option<&Path>) -> Result<(), String> {
        if !source.is_dir() {
            return self.save_file(output.unwrap_or(source));
        }
        if output.is_some() {
            return Err("an unpacked folder is changed in place; leave output_path out".into());
        }
        for (name, data) in self.parts.iter().filter(|p| self.changed.contains(&p.0)) {
            write_part(source, name, data)?;
        }
        for name in &self.removed {
            std::fs::remove_file(source.join(name)).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn get(&self, name: &str) -> Option<&[u8]> {
        self.parts.iter().find(|p| p.0 == name).map(|p| p.1.as_slice())
    }

    fn text(&self, name: &str) -> Result<String, String> {
        let data = self.get(name).ok_or_else(|| format!("{name} is missing"))?;
        String::from_utf8(data.to_vec()).map_err(|_| format!("{name} is not UTF-8"))
    }

    fn xml(&self, name: &str) -> Result<Node, String> {
        parse(&self.text(name)?).map_err(|e| format!("{name}: {e}"))
    }

    fn set(&mut self, name: &str, data: impl Into<Vec<u8>>) {
        let data = data.into();
        match self.parts.iter_mut().find(|p| p.0 == name) {
            Some(part) => part.1 = data,
            None => self.parts.push((name.to_string(), data)),
        }
        self.changed.insert(name.to_string());
    }

    fn remove(&mut self, name: &str) {
        let before = self.parts.len();
        self.parts.retain(|p| p.0 != name);
        if self.parts.len() < before {
            self.removed.push(name.to_string());
        }
    }

    fn names(&self) -> Vec<String> {
        self.parts.iter().map(|p| p.0.clone()).collect()
    }
}

fn write_part(folder: &Path, name: &str, data: &[u8]) -> Result<(), String> {
    let path = folder.join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, data).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- XML

/// A tree that writes back exactly what it read, apart from what is changed.
#[derive(Clone)]
enum Node {
    Element(Element),
    /// Text, comments, declarations: kept as written.
    Raw(String),
}

#[derive(Clone, Default)]
struct Element {
    name: String,
    /// Everything between the name and `>`, as written.
    attributes: String,
    children: Vec<Node>,
}

impl Element {
    /// The name without its namespace prefix.
    fn local(&self) -> &str {
        self.name.rsplit(':').next().unwrap_or("")
    }

    fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|c| match c {
            Node::Element(e) => Some(e),
            Node::Raw(_) => None,
        })
    }

    fn child(&self, local: &str) -> Option<&Element> {
        self.elements().find(|e| e.local() == local)
    }

    fn attribute(&self, name: &str) -> Option<String> {
        attributes(&self.attributes).into_iter().find(|a| a.0 == name).map(|a| unescape(a.1))
    }

    fn walk<'a>(&'a self, visit: &mut impl FnMut(&'a Element)) {
        visit(self);
        for child in self.elements() {
            child.walk(visit);
        }
    }

    fn walk_mut(&mut self, visit: &mut impl FnMut(&mut Element)) {
        visit(self);
        for child in &mut self.children {
            if let Node::Element(e) = child {
                e.walk_mut(visit);
            }
        }
    }
}

/// `name="value"` pairs, values still escaped.
fn attributes(text: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(equals) = rest.find('=') {
        let name = rest[..equals].trim();
        let after = rest[equals + 1..].trim_start();
        let Some(quote) = after.chars().next().filter(|q| *q == '"' || *q == '\'') else { break };
        let Some(end) = after[1..].find(quote) else { break };
        found.push((name, &after[1..1 + end]));
        rest = &after[end + 2..];
    }
    found
}

fn unescape(text: &str) -> String {
    text.split('&')
        .enumerate()
        .map(|(i, piece)| {
            if i == 0 {
                return piece.to_string();
            }
            let Some((entity, after)) = piece.split_once(';') else { return format!("&{piece}") };
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => entity
                    .strip_prefix("#x")
                    .and_then(|n| u32::from_str_radix(n, 16).ok())
                    .or_else(|| entity.strip_prefix('#').and_then(|n| n.parse().ok()))
                    .and_then(char::from_u32),
            };
            match decoded {
                Some(c) => format!("{c}{after}"),
                None => format!("&{entity};{after}"),
            }
        })
        .collect()
}

/// The end of the tag that starts `text`, allowing `>` inside quotes.
fn tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in text.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => return Some(i),
            None => {}
        }
    }
    None
}

/// The whole document, as the children of a nameless element.
fn parse(text: &str) -> Result<Node, String> {
    let bad = || "the XML is damaged".to_string();
    let mut stack = vec![Element::default()];
    let mut rest = text;
    while !rest.is_empty() {
        let start = rest.find('<').unwrap_or(rest.len());
        if start > 0 {
            stack.last_mut().ok_or_else(bad)?.children.push(Node::Raw(rest[..start].into()));
            rest = &rest[start..];
            continue;
        }
        // Comments, CDATA and declarations are copied whole.
        let special = [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>"), ("<!", ">")]
            .into_iter()
            .find(|(open, _)| rest.starts_with(open));
        if let Some((_, close)) = special {
            let end = rest.find(close).ok_or_else(bad)? + close.len();
            stack.last_mut().ok_or_else(bad)?.children.push(Node::Raw(rest[..end].into()));
            rest = &rest[end..];
            continue;
        }
        let end = tag_end(rest).ok_or_else(bad)?;
        let inside = &rest[1..end];
        rest = &rest[end + 1..];
        if let Some(name) = inside.strip_prefix('/') {
            let done = stack.pop().ok_or_else(bad)?;
            if done.name != name.trim() {
                return Err(bad());
            }
            stack.last_mut().ok_or_else(bad)?.children.push(Node::Element(done));
            continue;
        }
        let (inside, closed) = match inside.strip_suffix('/') {
            Some(inside) => (inside, true),
            None => (inside, false),
        };
        let split = inside.find(char::is_whitespace).unwrap_or(inside.len());
        let element = Element {
            name: inside[..split].into(),
            attributes: inside[split..].into(),
            children: Vec::new(),
        };
        if closed {
            stack.last_mut().ok_or_else(bad)?.children.push(Node::Element(element));
        } else {
            if stack.len() > 200 {
                return Err("the XML is nested too deeply".into());
            }
            stack.push(element);
        }
    }
    match (stack.pop(), stack.is_empty()) {
        (Some(document), true) => Ok(Node::Element(document)),
        _ => Err(bad()),
    }
}

fn write(node: &Node, out: &mut String) {
    match node {
        Node::Raw(text) => out.push_str(text),
        Node::Element(e) => {
            if e.name.is_empty() {
                e.children.iter().for_each(|c| write(c, out));
                return;
            }
            out.push('<');
            out.push_str(&e.name);
            out.push_str(&e.attributes);
            if e.children.is_empty() {
                out.push_str("/>");
                return;
            }
            out.push('>');
            e.children.iter().for_each(|c| write(c, out));
            out.push_str("</");
            out.push_str(&e.name);
            out.push('>');
        }
    }
}

fn to_text(node: &Node) -> String {
    let mut out = String::new();
    write(node, &mut out);
    out
}

fn root(node: &mut Node) -> &mut Element {
    match node {
        Node::Element(e) => e,
        Node::Raw(_) => unreachable!("parse returns an element"),
    }
}

// ---------------------------------------------------------------- reading

/// The words in a .docx, .pptx or .xlsx file.
pub fn read_text(path: &Path) -> Result<String, String> {
    let package = Package::load(path)?;
    if package.get("word/document.xml").is_some() {
        let mut out = String::new();
        let mut document = package.xml("word/document.xml")?;
        lines(root(&mut document), &mut out);
        Ok(out)
    } else if package.get("ppt/presentation.xml").is_some() {
        let mut out = String::new();
        for (i, slide) in slide_order(&package)?.iter().enumerate() {
            out.push_str(&format!("--- slide {} ({}) ---\n", i + 1, slide.rsplit('/').next().unwrap_or(slide)));
            let mut xml = package.xml(slide)?;
            lines(root(&mut xml), &mut out);
        }
        Ok(out)
    } else if package.get("xl/workbook.xml").is_some() {
        sheets(&package)
    } else {
        Err("this is not a Word, Excel or PowerPoint file".into())
    }
}

/// One line for each paragraph; table cells are separated by tabs.
fn lines(element: &Element, out: &mut String) {
    match element.local() {
        "t" => element.children.iter().for_each(|c| {
            if let Node::Raw(text) = c {
                out.push_str(&unescape(text));
            }
        }),
        "tab" if element.children.is_empty() && element.attributes.trim().is_empty() => out.push('\t'),
        "br" => out.push('\n'),
        "tr" => {
            let cells: Vec<String> = element
                .elements()
                .filter(|e| e.local() == "tc")
                .map(|cell| {
                    let mut text = String::new();
                    cell.elements().for_each(|e| lines(e, &mut text));
                    text.trim_end().replace('\n', " ")
                })
                .collect();
            out.push_str(&cells.join("\t"));
            out.push('\n');
        }
        local => {
            element.elements().for_each(|e| lines(e, out));
            if local == "p" {
                out.push('\n');
            }
        }
    }
}

fn sheets(package: &Package) -> Result<String, String> {
    let text_of = |element: &Element| {
        let mut text = String::new();
        element.walk(&mut |e| {
            if e.local() == "t" {
                for child in &e.children {
                    if let Node::Raw(raw) = child {
                        text.push_str(&unescape(raw));
                    }
                }
            }
        });
        text
    };
    let mut shared = Vec::new();
    if package.get("xl/sharedStrings.xml").is_some() {
        let mut xml = package.xml("xl/sharedStrings.xml")?;
        root(&mut xml).walk(&mut |e| {
            if e.local() == "si" {
                shared.push(text_of(e));
            }
        });
    }
    let targets: HashMap<String, String> = relationships(package, "xl/_rels/workbook.xml.rels")?
        .into_iter()
        .filter_map(|r| Some((r.id, r.target?)))
        .collect();
    let mut listed = Vec::new();
    let mut workbook = package.xml("xl/workbook.xml")?;
    root(&mut workbook).walk(&mut |e| {
        if e.local() == "sheet" {
            listed.push((e.attribute("name").unwrap_or_default(), e.attribute("r:id").unwrap_or_default()));
        }
    });

    let mut out = String::new();
    for (name, id) in listed {
        let Some(part) = targets.get(&id) else { continue };
        out.push_str(&format!("--- sheet {name} ---\n"));
        let mut xml = package.xml(part)?;
        let mut rows = Vec::new();
        root(&mut xml).walk(&mut |e| {
            if e.local() == "row" {
                rows.push(e);
            }
        });
        for row in rows {
            let cells: Vec<String> = row
                .elements()
                .filter(|c| c.local() == "c")
                .filter_map(|cell| {
                    let value = cell.child("v").map(|v| {
                        v.children.iter().map(|c| if let Node::Raw(t) = c { unescape(t) } else { String::new() }).collect::<String>()
                    });
                    let value = match cell.attribute("t").as_deref() {
                        Some("s") => value.and_then(|v| v.parse::<usize>().ok()).and_then(|i| shared.get(i).cloned()),
                        Some("inlineStr") => Some(text_of(cell)),
                        _ => value,
                    };
                    let formula = cell.child("f").map(|f| {
                        f.children.iter().map(|c| if let Node::Raw(t) = c { unescape(t) } else { String::new() }).collect::<String>()
                    });
                    let shown = match (formula.filter(|f| !f.is_empty()), value) {
                        (Some(f), Some(v)) => format!("{v} (={f})"),
                        (Some(f), None) => format!("={f}"),
                        (None, v) => v?,
                    };
                    Some(format!("{}: {shown}", cell.attribute("r").unwrap_or_default()))
                })
                .collect();
            if !cells.is_empty() {
                out.push_str(&cells.join("\t"));
                out.push('\n');
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- relationships

struct Relationship {
    id: String,
    kind: String,
    /// The part it names; `None` for links outside the file.
    target: Option<String>,
}

/// The part a `.rels` file belongs to: `ppt/slides/_rels/a.xml.rels` -> `ppt/slides/a.xml`.
fn rels_source(rels: &str) -> String {
    let (folder, file) = rels.rsplit_once("_rels/").unwrap_or(("", rels));
    format!("{folder}{}", file.strip_suffix(".rels").unwrap_or(file))
}

/// The part named by `target`, seen from `source`.
fn resolve_target(target: &str, source: &str) -> Option<String> {
    let base = if target.starts_with('/') { "" } else { source.rsplit_once('/').map_or("", |s| s.0) };
    let mut parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    for piece in target.split('/') {
        match piece {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            piece => parts.push(piece),
        }
    }
    Some(parts.join("/"))
}

fn relationships(package: &Package, rels: &str) -> Result<Vec<Relationship>, String> {
    let source = rels_source(rels);
    let mut xml = package.xml(rels)?;
    let mut found = Vec::new();
    root(&mut xml).walk(&mut |e| {
        if e.local() == "Relationship" {
            let external = e.attribute("TargetMode").as_deref() == Some("External");
            found.push(Relationship {
                id: e.attribute("Id").unwrap_or_default(),
                kind: e.attribute("Type").unwrap_or_default(),
                target: e.attribute("Target").filter(|_| !external).and_then(|t| resolve_target(&t, &source)),
            });
        }
    });
    Ok(found)
}

const PRESENTATION: &str = "ppt/presentation.xml";
const PRESENTATION_RELS: &str = "ppt/_rels/presentation.xml.rels";

/// The slide parts in the order they are shown.
fn slide_order(package: &Package) -> Result<Vec<String>, String> {
    let targets: HashMap<String, String> = relationships(package, PRESENTATION_RELS)?
        .into_iter()
        .filter(|r| r.kind.ends_with("/slide"))
        .filter_map(|r| Some((r.id, r.target?)))
        .collect();
    let mut order = Vec::new();
    let mut xml = package.xml(PRESENTATION)?;
    root(&mut xml).walk(&mut |e| {
        if e.local() == "sldId"
            && let Some(part) = e.attribute("r:id").and_then(|id| targets.get(&id))
        {
            order.push(part.clone());
        }
    });
    Ok(order)
}

// ---------------------------------------------------------------- merge_runs

const XML_SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

/// Join neighbouring runs of identically formatted text, which Word splits up
/// and which otherwise cannot be searched.
pub fn merge_runs(package: &mut Package) -> Result<String, String> {
    let mut document = package.xml("word/document.xml")?;
    let mut merged = 0;
    root(&mut document).walk_mut(&mut |element| merged += merge_in(element));
    package.set("word/document.xml", to_text(&document));
    Ok(format!("Merged {merged} runs"))
}

fn is_run(element: &Element) -> bool {
    element.name == "w:r" || element.name == "r"
}

fn formatting(run: &Element) -> Option<String> {
    run.child("rPr").map(|r| to_text(&Node::Element(r.clone())))
}

fn blank(node: &Node) -> bool {
    matches!(node, Node::Raw(text) if text.trim_matches(XML_SPACE).is_empty())
}

fn merge_in(container: &mut Element) -> usize {
    container.children.retain(|c| !matches!(c, Node::Element(e) if e.local() == "proofErr"));
    let mut merged = 0;
    let mut kept: Vec<Node> = Vec::with_capacity(container.children.len());
    for child in std::mem::take(&mut container.children) {
        let Node::Element(mut run) = child else {
            kept.push(child);
            continue;
        };
        if !is_run(&run) {
            kept.push(Node::Element(run));
            continue;
        }
        run.attributes = attributes(&run.attributes)
            .into_iter()
            .filter(|(name, _)| !name.to_lowercase().contains("rsid"))
            .map(|(name, value)| format!(" {name}=\"{}\"", value.replace('"', "&quot;")))
            .collect();
        let previous = kept.iter().rposition(|n| !blank(n));
        if let Some(i) = previous
            && let Node::Element(before) = &mut kept[i]
            && is_run(before)
            && formatting(before) == formatting(&run)
        {
            before.children.extend(
                run.children.into_iter().filter(|c| !matches!(c, Node::Element(e) if e.local() == "rPr")),
            );
            merged += 1;
        } else {
            kept.push(Node::Element(run));
        }
    }
    for node in &mut kept {
        if let Node::Element(run) = node
            && is_run(run)
        {
            join_text(run);
        }
    }
    container.children = kept;
    merged
}

/// What Word shows for a text element: the edges are trimmed unless preserved.
fn shown(element: &Element) -> (String, bool) {
    let text: String = element.children.iter().filter_map(|c| if let Node::Raw(t) = c { Some(t.as_str()) } else { None }).collect();
    let preserve = element.attribute("xml:space").as_deref() == Some("preserve");
    let text = if preserve { text } else { text.trim_matches(XML_SPACE).to_string() };
    (text, preserve)
}

fn join_text(run: &mut Element) {
    let mut kept: Vec<Node> = Vec::with_capacity(run.children.len());
    for child in std::mem::take(&mut run.children) {
        if let Node::Element(next) = &child
            && matches!(next.local(), "t" | "delText")
            && let Some(i) = kept.iter().rposition(|n| !blank(n))
            && let Node::Element(before) = &mut kept[i]
            && before.name == next.name
        {
            let (first, kept_first) = shown(before);
            let (second, kept_second) = shown(next);
            let text = first + &second;
            let preserve = kept_first || kept_second || text != text.trim_matches(XML_SPACE);
            before.attributes = if preserve { " xml:space=\"preserve\"".into() } else { String::new() };
            before.children = vec![Node::Raw(text)];
            continue;
        }
        kept.push(child);
    }
    run.children = kept;
}

// ---------------------------------------------------------------- accept_changes

/// Accept every tracked change, as Word's "Accept all" does.
pub fn accept_changes(package: &mut Package) -> Result<String, String> {
    let mut changes = 0;
    for name in package.names() {
        let story = name.strip_prefix("word/").is_some_and(|n| {
            n == "document.xml" || n == "footnotes.xml" || n == "endnotes.xml" || n.starts_with("header") || n.starts_with("footer")
        });
        if !story || !name.ends_with(".xml") {
            continue;
        }
        let mut xml = package.xml(&name)?;
        let before = changes;
        accept_in(root(&mut xml), &mut changes);
        if changes > before {
            package.set(&name, to_text(&xml));
        }
    }
    Ok(format!("Accepted {changes} tracked changes"))
}

/// Whether `element` is marked, in the properties named by `path`, as `marks`.
fn marked(element: &Element, path: &[&str], marks: &[&str]) -> bool {
    path.iter()
        .try_fold(element, |e, part| e.child(part))
        .is_some_and(|properties| properties.elements().any(|e| marks.contains(&e.local())))
}

fn accept_in(element: &mut Element, changes: &mut usize) {
    let mut kept: Vec<Node> = Vec::with_capacity(element.children.len());
    // Content of a paragraph whose end was deleted, which joins the next one.
    let mut carried: Vec<Node> = Vec::new();
    for child in std::mem::take(&mut element.children) {
        let Node::Element(mut e) = child else {
            kept.push(child);
            continue;
        };
        let local = e.local().to_string();
        let deleted = matches!(local.as_str(), "del" | "moveFrom")
            || (local == "tr" && marked(&e, &["trPr"], &["del"]))
            || (local == "tc" && marked(&e, &["tcPr"], &["cellDel"]));
        let marker = local.ends_with("PrChange")
            || local.ends_with("RangeStart") && (local.starts_with("move") || local.starts_with("customXml"))
            || local.ends_with("RangeEnd") && (local.starts_with("move") || local.starts_with("customXml"))
            || matches!(local.as_str(), "tblGridChange" | "numberingChange" | "cellIns" | "cellMerge");
        if deleted || marker {
            *changes += 1;
            continue;
        }
        let joins_next = local == "p" && marked(&e, &["pPr", "rPr"], &["del", "moveFrom"]);
        accept_in(&mut e, changes);
        if matches!(local.as_str(), "ins" | "moveTo") {
            *changes += 1;
            kept.append(&mut e.children);
            continue;
        }
        if local == "p" {
            let at = usize::from(e.elements().next().is_some_and(|f| f.local() == "pPr"));
            if joins_next {
                carried.extend(e.children.drain(..).filter(|c| !matches!(c, Node::Element(p) if p.local() == "pPr")));
                continue;
            }
            let at = at.min(e.children.len());
            e.children.splice(at..at, carried.drain(..));
        }
        if local == "tbl" && e.child("tr").is_none() {
            continue;
        }
        kept.push(Node::Element(e));
    }
    // Nothing followed to join: keep the text in a paragraph of its own.
    if !carried.is_empty() {
        kept.push(Node::Element(Element { name: "w:p".into(), attributes: String::new(), children: carried }));
    }
    element.children = kept;
}

// ------------------------------------------------------------ spreadsheets

const MAX_LOCATIONS: usize = 100;

/// The text directly inside an element, with the XML escapes undone.
fn inner(element: &Element) -> String {
    let raw: String = element
        .children
        .iter()
        .filter_map(|c| match c {
            Node::Raw(text) => Some(text.as_str()),
            Node::Element(_) => None,
        })
        .collect();
    raw.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// Every cell that has a formula or an error: its name, formula and value.
struct Cell {
    place: String,
    formula: Option<String>,
    error: Option<String>,
    cached: bool,
}

fn cells(package: &Package) -> Result<Vec<Cell>, String> {
    let targets: HashMap<String, String> = relationships(package, "xl/_rels/workbook.xml.rels")?
        .into_iter()
        .filter_map(|r| r.target.map(|t| (r.id, t)))
        .collect();
    let mut workbook = package.xml("xl/workbook.xml")?;
    let mut sheets = Vec::new();
    root(&mut workbook).walk(&mut |e| {
        if e.local() == "sheet"
            && let (Some(name), Some(id)) = (e.attribute("name"), e.attribute("r:id"))
        {
            sheets.push((name, id));
        }
    });
    let mut found = Vec::new();
    for (name, id) in sheets {
        let Some(part) = targets.get(&id).filter(|part| package.get(part).is_some()) else { continue };
        let mut sheet = package.xml(part)?;
        // Cells sharing a formula keep it only in the first of them.
        let mut shared = HashMap::new();
        root(&mut sheet).walk(&mut |c| {
            if c.local() != "c" {
                return;
            }
            let child = |name: &str| c.elements().find(|e| e.local() == name);
            let formula = child("f").map(|f| {
                let own = inner(f);
                match f.attribute("si") {
                    Some(group) if own.is_empty() => shared.get(&group).cloned().unwrap_or_default(),
                    Some(group) => {
                        shared.insert(group, own.clone());
                        own
                    }
                    None => own,
                }
            });
            let value = child("v").map(inner);
            let error = value.clone().filter(|_| c.attribute("t").as_deref() == Some("e"));
            if formula.is_some() || error.is_some() {
                let place = format!("{name}!{}", c.attribute("r").unwrap_or_default());
                found.push(Cell { place, formula, error, cached: value.is_some() });
            }
        });
    }
    Ok(found)
}

/// Cells that read another workbook and have no saved value. Recalculating
/// them without that file would lose what they held.
pub fn links_at_risk(package: &Package) -> Result<Vec<String>, String> {
    if !package.names().iter().any(|n| n.starts_with("xl/externalLinks/")) {
        return Ok(Vec::new());
    }
    let outside = Regex::new(r#"(^|[^\w"\[])'?\[\d+\][^!"\[\]]*'?!"#).map_err(|e| e.to_string())?;
    let mut workbook = package.xml("xl/workbook.xml")?;
    let mut names = Vec::new();
    root(&mut workbook).walk(&mut |e| {
        if e.local() == "definedName"
            && outside.is_match(&inner(e))
            && let Some(name) = e.attribute("name")
        {
            names.push(regex::escape(&name));
        }
    });
    let named = (!names.is_empty())
        .then(|| Regex::new(&format!(r"\b({})\b", names.join("|"))))
        .transpose()
        .map_err(|e| e.to_string())?;
    Ok(cells(package)?
        .into_iter()
        .filter(|cell| {
            !cell.cached
                && cell.formula.as_ref().is_some_and(|f| outside.is_match(f) || named.as_ref().is_some_and(|n| n.is_match(f)))
        })
        .map(|cell| cell.place)
        .collect())
}

/// What a recalculated workbook holds: how many formulas, and where errors are.
pub fn formula_report(package: &Package) -> Result<Value, String> {
    let found = cells(package)?;
    let mut errors: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for cell in &found {
        if let Some(error) = &cell.error {
            errors.entry(error.clone()).or_default().push(cell.place.clone());
        }
    }
    let total: usize = errors.values().map(Vec::len).sum();
    let summary: Map<String, Value> = errors
        .into_iter()
        .map(|(error, places)| {
            let count = places.len();
            (error, json!({"count": count, "locations": places.into_iter().take(MAX_LOCATIONS).collect::<Vec<_>>()}))
        })
        .collect();
    Ok(json!({
        "status": if total == 0 { "success" } else { "errors_found" },
        "total_formulas": found.iter().filter(|c| c.formula.is_some()).count(),
        "total_errors": total,
        "error_summary": summary,
    }))
}

/// Slide file names in the order they are shown.
pub fn slide_names(package: &Package) -> Result<Vec<String>, String> {
    Ok(slide_order(package)?.iter().map(|p| p.rsplit('/').next().unwrap_or(p).to_string()).collect())
}

// ---------------------------------------------------------------- comments

const WORD_TYPE: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";

/// The part, its root element and namespaces, its relationship and content type.
const COMMENT_PARTS: [(&str, &str, &str, &str); 4] = [
    ("comments", r#"w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="w14""#,
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments", "comments+xml"),
    ("commentsExtended", r#"w15:commentsEx xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="w15""#,
        "http://schemas.microsoft.com/office/2011/relationships/commentsExtended", "commentsExtended+xml"),
    ("commentsIds", r#"w16cid:commentsIds xmlns:w16cid="http://schemas.microsoft.com/office/word/2016/wordml/cid" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="w16cid""#,
        "http://schemas.microsoft.com/office/2016/09/relationships/commentsIds", "commentsIds+xml"),
    ("commentsExtensible", r#"w16cex:commentsExtensible xmlns:w16cex="http://schemas.microsoft.com/office/word/2018/wordml/cex" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="w16cex""#,
        "http://schemas.microsoft.com/office/2018/08/relationships/commentsExtensible", "commentsExtensible+xml"),
];

fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// An eight-digit id below the limit Word sets.
fn hex_id() -> String {
    let [a, b, c, d, ..] = *uuid::Uuid::new_v4().as_bytes();
    format!("{:08X}", u32::from_be_bytes([a, b, c, d]) % 0x7FFF_FFFF)
}

fn marker(name: &str, id: u32) -> Node {
    Node::Element(Element { name: format!("w:{name}"), attributes: format!(r#" w:id="{id}""#), children: Vec::new() })
}

fn reference(id: u32) -> Node {
    let element = |name: &str, attributes: String, children: Vec<Node>| Node::Element(Element { name: name.into(), attributes, children });
    element("w:r", String::new(), vec![
        element("w:rPr", String::new(), vec![element("w:rStyle", r#" w:val="CommentReference""#.into(), Vec::new())]),
        element("w:commentReference", format!(r#" w:id="{id}""#), Vec::new()),
    ])
}

fn is_marker(node: &Node, local: &str, id: u32) -> bool {
    matches!(node, Node::Element(e) if e.local() == local && e.attribute("w:id") == Some(id.to_string()))
}

fn is_reference(node: &Node, id: u32) -> bool {
    matches!(node, Node::Element(e) if e.local() == "r" && e.elements().any(|c|
        c.local() == "commentReference" && c.attribute("w:id") == Some(id.to_string())))
}

/// Put a reply's markers beside its parent's.
fn mark_reply(element: &mut Element, parent: u32, id: u32, placed: &mut [bool; 3]) {
    let mut i = 0;
    while i < element.children.len() {
        if !placed[0] && is_marker(&element.children[i], "commentRangeStart", parent) {
            element.children.insert(i + 1, marker("commentRangeStart", id));
            placed[0] = true;
            i += 1;
        } else if !placed[1] && is_marker(&element.children[i], "commentRangeEnd", parent) {
            element.children.insert(i, marker("commentRangeEnd", id));
            placed[1] = true;
            i += 1;
        } else if !placed[2] && is_reference(&element.children[i], parent) {
            element.children.insert(i + 1, reference(id));
            placed[2] = true;
            i += 1;
        } else if let Node::Element(child) = &mut element.children[i] {
            mark_reply(child, parent, id, placed);
        }
        i += 1;
    }
}

/// Add a comment to a Word file. With `anchor`, it is attached to the first
/// paragraph holding those words; a reply sits beside the comment it answers.
pub fn comment(package: &mut Package, text: &str, anchor: Option<&str>, parent: Option<u32>, author: &str) -> Result<String, String> {
    const RELS: &str = "word/_rels/document.xml.rels";
    let mut document = package.xml("word/document.xml")?;

    let mut used = Vec::new();
    let mut parent_paragraph = None;
    if package.get("word/comments.xml").is_some() {
        let mut existing = package.xml("word/comments.xml")?;
        root(&mut existing).walk(&mut |e| {
            if e.local() != "comment" {
                return;
            }
            let Some(id) = e.attribute("w:id").and_then(|i| i.parse::<u32>().ok()) else { return };
            used.push(id);
            if Some(id) == parent {
                e.walk(&mut |p| parent_paragraph = parent_paragraph.take().or_else(|| p.attribute("w14:paraId")));
            }
        });
    }
    if let Some(parent) = parent
        && parent_paragraph.is_none()
    {
        return Err(format!("there is no comment {parent} to reply to"));
    }
    let id = used.iter().max().map_or(0, |n| n + 1);

    // Mark the text first, so nothing changes if the words are not there.
    let mut visible = false;
    if let Some(anchor) = anchor.filter(|a| !a.is_empty()) {
        root(&mut document).walk_mut(&mut |e| {
            if visible || e.local() != "p" {
                return;
            }
            let mut words = String::new();
            lines(e, &mut words);
            if words.contains(anchor) {
                let start = usize::from(e.elements().next().is_some_and(|f| f.local() == "pPr"));
                e.children.insert(start.min(e.children.len()), marker("commentRangeStart", id));
                e.children.push(marker("commentRangeEnd", id));
                e.children.push(reference(id));
                visible = true;
            }
        });
        if !visible {
            return Err("no paragraph holds the anchor text".into());
        }
    } else if let Some(parent) = parent {
        let mut placed = [false; 3];
        mark_reply(root(&mut document), parent, id, &mut placed);
        visible = placed == [true; 3];
    }

    for (name, opening, relation, kind) in COMMENT_PARTS {
        let part = format!("word/{name}.xml");
        if package.get(&part).is_none() {
            let closing = opening.split(' ').next().unwrap_or_default();
            package.set(&part, format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<{opening}></{closing}>"));
        }
        let known = relationships(package, RELS)?;
        if !known.iter().any(|r| r.target.as_deref() == Some(part.as_str())) {
            let next = known.iter().filter_map(|r| r.id.strip_prefix("rId")?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
            let mut rels = package.xml(RELS)?;
            append(&mut rels, "Relationships", &format!(r#"<Relationship Id="rId{next}" Type="{relation}" Target="{name}.xml"/>"#))?;
            package.set(RELS, to_text(&rels));
        }
        if !package.text("[Content_Types].xml")?.contains(&format!(r#"PartName="/{part}""#)) {
            let mut types = package.xml("[Content_Types].xml")?;
            append(&mut types, "Types", &format!(r#"<Override PartName="/{part}" ContentType="{WORD_TYPE}.{kind}"/>"#))?;
            package.set("[Content_Types].xml", to_text(&types));
        }
    }

    let (paragraph, durable) = (hex_id(), hex_id());
    let date = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let initials: String = author.split_whitespace().filter_map(|w| w.chars().next()).take(3).collect();
    let (author, initials, text) = (escape(author), escape(&initials), escape(text));
    let mut comments = package.xml("word/comments.xml")?;
    // A file from another program may not declare the namespace the id needs.
    root(&mut comments).walk_mut(&mut |e| {
        if e.name == "w:comments" && !e.attributes.contains("xmlns:w14=") {
            e.attributes.push_str(r#" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml""#);
        }
    });
    append(&mut comments, "comments", &format!(
        r#"<w:comment w:id="{id}" w:author="{author}" w:date="{date}" w:initials="{initials}"><w:p w14:paraId="{paragraph}" w14:textId="77777777"><w:r><w:rPr><w:rStyle w:val="CommentReference"/></w:rPr><w:annotationRef/></w:r><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p></w:comment>"#
    ))?;
    package.set("word/comments.xml", to_text(&comments));

    let answers = parent_paragraph.map(|p| format!(r#" w15:paraIdParent="{p}""#)).unwrap_or_default();
    for (name, list, child) in [
        ("commentsExtended", "commentsEx", format!(r#"<w15:commentEx w15:paraId="{paragraph}"{answers} w15:done="0"/>"#)),
        ("commentsIds", "commentsIds", format!(r#"<w16cid:commentId w16cid:paraId="{paragraph}" w16cid:durableId="{durable}"/>"#)),
        ("commentsExtensible", "commentsExtensible", format!(r#"<w16cex:commentExtensible w16cex:durableId="{durable}" w16cex:dateUtc="{date}"/>"#)),
    ] {
        let part = format!("word/{name}.xml");
        let mut xml = package.xml(&part)?;
        append(&mut xml, list, &child)?;
        package.set(&part, to_text(&xml));
    }
    package.set("word/document.xml", to_text(&document));

    let note = if visible {
        String::new()
    } else {
        format!(". It will not show until commentRangeStart, commentRangeEnd and commentReference for id {id} are in word/document.xml; give anchor to have that done")
    };
    Ok(format!("Added comment {id}{note}"))
}

// ---------------------------------------------------------------- slides

const SLIDE_TYPE: &str = "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

const EMPTY_SLIDE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#;

/// Add `child` as the last element inside the element named `local`.
fn append(document: &mut Node, local: &str, child: &str) -> Result<(), String> {
    let mut done = false;
    let added = parse(child)?;
    let Node::Element(added) = added else { return Err("bad element".into()) };
    root(document).walk_mut(&mut |e| {
        if !done && e.local() == local {
            e.children.extend(added.children.iter().cloned());
            done = true;
        }
    });
    if done { Ok(()) } else { Err(format!("<{local}> was not found")) }
}

/// Copy a slide (`slide2.xml`) or make one from a layout (`slideLayout3.xml`).
/// It goes last, or after the slide named `after`.
pub fn add_slide(package: &mut Package, source: &str, after: Option<&str>) -> Result<String, String> {
    if source.contains('/') || !source.ends_with(".xml") {
        return Err("source is a file name such as slide2.xml or slideLayout3.xml".into());
    }
    let next = package
        .names()
        .iter()
        .filter_map(|n| n.strip_prefix("ppt/slides/slide")?.strip_suffix(".xml")?.parse::<u32>().ok())
        .max()
        .map_or(1, |n| n + 1);
    let name = format!("slide{next}.xml");
    let part = format!("ppt/slides/{name}");
    let rels_part = format!("ppt/slides/_rels/{name}.rels");

    let mut shared = Vec::new();
    if source.starts_with("slideLayout") {
        if package.get(&format!("ppt/slideLayouts/{source}")).is_none() {
            return Err(format!("there is no layout {source}"));
        }
        package.set(&part, EMPTY_SLIDE);
        package.set(&rels_part, format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{RELATIONSHIPS}/slideLayout" Target="../slideLayouts/{source}"/></Relationships>"#
        ));
    } else {
        let original = package.get(&format!("ppt/slides/{source}")).ok_or_else(|| format!("there is no {source}"))?.to_vec();
        package.set(&part, original);
        let source_rels = format!("ppt/slides/_rels/{source}.rels");
        if package.get(&source_rels).is_some() {
            let mut rels = package.xml(&source_rels)?;
            // Speaker notes belong to one slide only.
            root(&mut rels).walk_mut(&mut |e| {
                e.children.retain(|c| {
                    let Node::Element(r) = c else { return true };
                    let kind = r.attribute("Type").unwrap_or_default();
                    for part_kind in ["chart", "diagramData", "oleObject", "package"] {
                        if kind.ends_with(&format!("/{part_kind}")) && !shared.contains(&part_kind) {
                            shared.push(part_kind);
                        }
                    }
                    !kind.ends_with("/notesSlide")
                });
            });
            package.set(&rels_part, to_text(&rels));
        }
    }

    let mut types = package.xml("[Content_Types].xml")?;
    append(&mut types, "Types", &format!(r#"<Override PartName="/{part}" ContentType="{SLIDE_TYPE}"/>"#))?;
    package.set("[Content_Types].xml", to_text(&types));

    let known = relationships(package, PRESENTATION_RELS)?;
    let number = |id: &str| id.strip_prefix("rId").and_then(|n| n.parse::<u32>().ok());
    let rid = format!("rId{}", known.iter().filter_map(|r| number(&r.id)).max().unwrap_or(0) + 1);
    let after_id = match after {
        None => None,
        Some(slide) => Some(
            known
                .iter()
                .find(|r| r.target.as_deref() == Some(&format!("ppt/slides/{slide}")))
                .ok_or_else(|| format!("{slide} is not part of the presentation"))?
                .id
                .clone(),
        ),
    };
    let mut rels = package.xml(PRESENTATION_RELS)?;
    append(&mut rels, "Relationships", &format!(r#"<Relationship Id="{rid}" Type="{RELATIONSHIPS}/slide" Target="slides/{name}"/>"#))?;
    package.set(PRESENTATION_RELS, to_text(&rels));

    let mut presentation = package.xml(PRESENTATION)?;
    let mut ids = Vec::new();
    root(&mut presentation).walk(&mut |e| {
        if e.local() == "sldId" {
            ids.extend(e.attribute("id").and_then(|i| i.parse::<u32>().ok()));
        }
    });
    let id = ids.iter().copied().max().map_or(256, |n| n.max(255) + 1);
    let entry = Element { name: "p:sldId".into(), attributes: format!(r#" id="{id}" r:id="{rid}""#), children: Vec::new() };

    let mut placed = false;
    let mut has_list = false;
    root(&mut presentation).walk(&mut |e| has_list |= e.local() == "sldIdLst");
    root(&mut presentation).walk_mut(&mut |e| {
        if placed {
            return;
        }
        if e.local() == "sldIdLst" {
            let at = after_id.as_ref().and_then(|wanted| {
                e.children.iter().position(|c| matches!(c, Node::Element(s) if s.attribute("r:id").as_ref() == Some(wanted)))
            });
            e.children.insert(at.map_or(e.children.len(), |i| i + 1), Node::Element(entry.clone()));
            placed = true;
        } else if !has_list
            && let Some(i) = e.children.iter().position(|c| matches!(c, Node::Element(s) if s.local() == "sldMasterIdLst"))
        {
            let list = Element { name: "p:sldIdLst".into(), attributes: String::new(), children: vec![Node::Element(entry.clone())] };
            e.children.insert(i + 1, Node::Element(list));
            placed = true;
        }
    });
    if !placed {
        return Err("presentation.xml has no place for slides".into());
    }
    package.set(PRESENTATION, to_text(&presentation));

    let mut message = format!("Created {part} from {source}");
    if !shared.is_empty() {
        message.push_str(&format!("; it shares its {} with {source}, so editing those changes both", shared.join(", ")));
    }
    Ok(message)
}

// ---------------------------------------------------------------- clean

/// Remove the parts of a presentation that nothing refers to.
pub fn clean(package: &mut Package) -> Result<String, String> {
    let shown: HashSet<String> = slide_order(package)?.into_iter().collect();
    let slides: Vec<String> = package
        .names()
        .into_iter()
        .filter(|n| n.strip_prefix("ppt/slides/").is_some_and(|f| !f.contains('/') && f.ends_with(".xml")))
        .collect();
    if !slides.is_empty() && !slides.iter().any(|s| shown.contains(s)) {
        let mut listed = 0;
        let mut xml = package.xml(PRESENTATION)?;
        root(&mut xml).walk(&mut |e| listed += usize::from(e.local() == "sldId"));
        if listed > 0 {
            return Err("none of the slides match the slide list, so nothing was deleted".into());
        }
    }

    let before = package.removed.len();
    for slide in slides.iter().filter(|s| !shown.contains(*s)) {
        package.remove(slide);
        package.remove(&slide.replace("ppt/slides/", "ppt/slides/_rels/").replace(".xml", ".xml.rels"));
    }
    if package.removed.len() > before {
        let mut rels = package.xml(PRESENTATION_RELS)?;
        root(&mut rels).walk_mut(&mut |e| {
            e.children.retain(|c| {
                let Node::Element(r) = c else { return true };
                if !r.attribute("Type").is_some_and(|t| t.ends_with("/slide")) {
                    return true;
                }
                r.attribute("Target")
                    .and_then(|t| resolve_target(&t, PRESENTATION))
                    .is_none_or(|part| shown.contains(&part))
            });
        });
        package.set(PRESENTATION_RELS, to_text(&rels));
    }
    for name in package.names() {
        if name.starts_with("[trash]/") {
            package.remove(&name);
        }
    }

    // Removing one part can leave another unused, so repeat until nothing goes.
    loop {
        let names = package.names();
        let mut used = HashSet::new();
        for rels in names.iter().filter(|n| n.ends_with(".rels")) {
            used.extend(relationships(package, rels)?.into_iter().filter_map(|r| r.target));
        }
        if used.is_empty() && names.iter().any(|n| n.ends_with(".rels")) {
            return Err("no relationship names a part, so nothing more was deleted".into());
        }
        let exists: HashSet<&String> = names.iter().collect();
        let unused: Vec<&String> = names
            .iter()
            .filter(|name| {
                let Some(inside) = name.strip_prefix("ppt/") else { return false };
                let Some((folder, file)) = inside.split_once('/') else { return false };
                let resource = ["media", "embeddings", "charts", "diagrams", "tags", "drawings", "ink", "theme", "notesSlides"];
                if !resource.contains(&folder) {
                    return false;
                }
                if file.starts_with("_rels/") {
                    return !exists.contains(&rels_source(name));
                }
                !file.contains('/') && !used.contains(*name)
            })
            .collect();
        if unused.is_empty() {
            break;
        }
        for name in unused {
            package.remove(name);
        }
    }

    let removed: Vec<String> = package.removed[before..].to_vec();
    if !removed.is_empty() {
        let mut types = package.xml("[Content_Types].xml")?;
        root(&mut types).walk_mut(&mut |e| {
            e.children.retain(|c| {
                let Node::Element(o) = c else { return true };
                !o.attribute("PartName").is_some_and(|p| removed.iter().any(|r| *r == p.trim_start_matches('/')))
            });
        });
        package.set("[Content_Types].xml", to_text(&types));
    }
    Ok(if removed.is_empty() {
        "No unused files found".into()
    } else {
        format!("Removed {} unused files:\n{}", removed.len(), removed.join("\n"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(parts: &[(&str, &str)]) -> Package {
        Package {
            parts: parts.iter().map(|(n, d)| (n.to_string(), d.as_bytes().to_vec())).collect(),
            removed: Vec::new(),
            changed: HashSet::new(),
        }
    }

    fn deck() -> Package {
        package(&[
            ("[Content_Types].xml", r#"<Types><Override PartName="/ppt/slides/slide1.xml" ContentType="s"/><Override PartName="/ppt/slides/slide2.xml" ContentType="s"/></Types>"#),
            (PRESENTATION, r#"<p:presentation><p:sldMasterIdLst/><p:sldIdLst><p:sldId id="256" r:id="rId1"/><p:sldId id="257" r:id="rId2"/></p:sldIdLst></p:presentation>"#),
            (PRESENTATION_RELS, r#"<Relationships><Relationship Id="rId1" Type="x/slide" Target="slides/slide1.xml"/><Relationship Id="rId2" Type="x/slide" Target="slides/slide2.xml"/></Relationships>"#),
            ("ppt/slides/slide1.xml", "<p:sld><a:p><a:r><a:t>One</a:t></a:r></a:p></p:sld>"),
            ("ppt/slides/slide2.xml", "<p:sld><a:p><a:r><a:t>Two</a:t></a:r></a:p></p:sld>"),
            ("ppt/slides/_rels/slide2.xml.rels", r#"<Relationships><Relationship Id="rId1" Type="x/image" Target="../media/two.png"/><Relationship Id="rId2" Type="x/notesSlide" Target="../notesSlides/n.xml"/></Relationships>"#),
            ("ppt/media/two.png", "png"),
            ("ppt/media/nobody.png", "png"),
        ])
    }

    #[test]
    fn writes_xml_back_unchanged() {
        let text = "<?xml version=\"1.0\"?>\r\n<a x='1 > 0' y=\"&amp;\"><!-- c --><b/> t &lt; </a>";
        assert_eq!(to_text(&parse(text).unwrap()), text);
        assert!(parse("<a><b></a>").is_err());
    }

    #[test]
    fn merges_runs_that_look_the_same() {
        let mut p = package(&[("word/document.xml", r#"<w:d><w:p><w:r w:rsidR="1"><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Hel </w:t></w:r><w:proofErr/><w:r><w:rPr><w:b/></w:rPr><w:t>lo</w:t></w:r><w:r><w:t>!</w:t></w:r></w:p></w:d>"#)]);
        assert_eq!(merge_runs(&mut p).unwrap(), "Merged 1 runs");
        assert_eq!(
            p.text("word/document.xml").unwrap(),
            r#"<w:d><w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Hel lo</w:t></w:r><w:r><w:t>!</w:t></w:r></w:p></w:d>"#
        );
    }

    #[test]
    fn accepts_tracked_changes() {
        let mut p = package(&[("word/document.xml", concat!(
            "<w:d><w:p><w:pPr><w:rPr><w:del/></w:rPr></w:pPr><w:r><w:t>Joined </w:t></w:r></w:p>",
            "<w:p><w:ins><w:r><w:t>new</w:t></w:r></w:ins><w:del><w:r><w:delText>old</w:delText></w:r></w:del>",
            "<w:r><w:rPr><w:b/><w:rPrChange><w:rPr/></w:rPrChange></w:rPr><w:t>kept</w:t></w:r></w:p>",
            "<w:tbl><w:tr><w:trPr><w:del/></w:trPr><w:tc><w:p/></w:tc></w:tr></w:tbl></w:d>"))]);
        accept_changes(&mut p).unwrap();
        assert_eq!(
            p.text("word/document.xml").unwrap(),
            "<w:d><w:p><w:r><w:t>Joined </w:t></w:r><w:r><w:t>new</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>kept</w:t></w:r></w:p></w:d>"
        );
    }

    #[test]
    fn adds_a_slide_after_another() {
        let mut p = deck();
        add_slide(&mut p, "slide2.xml", Some("slide1.xml")).unwrap();
        assert_eq!(
            slide_order(&p).unwrap(),
            ["ppt/slides/slide1.xml", "ppt/slides/slide3.xml", "ppt/slides/slide2.xml"]
        );
        assert!(!p.text("ppt/slides/_rels/slide3.xml.rels").unwrap().contains("notesSlide"));
        assert!(add_slide(&mut p, "slide9.xml", None).is_err());
        assert!(add_slide(&mut p, "../x.xml", None).is_err());
    }

    #[test]
    fn cleans_only_what_nothing_uses() {
        let mut p = deck();
        let listed = p.text(PRESENTATION).unwrap().replace(r#"<p:sldId id="256" r:id="rId1"/>"#, "");
        p.set(PRESENTATION, listed);
        clean(&mut p).unwrap();
        assert!(p.get("ppt/slides/slide1.xml").is_none());
        assert!(p.get("ppt/media/nobody.png").is_none());
        assert!(p.get("ppt/media/two.png").is_some());
        assert!(!p.text("[Content_Types].xml").unwrap().contains("slide1.xml"));
        assert!(!p.text(PRESENTATION_RELS).unwrap().contains("slide1.xml"));
    }

    #[test]
    fn reads_a_saved_file_back() {
        let folder = std::env::temp_dir().join(format!("ultron-office-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a.xlsx");
        package(&[
            ("[Content_Types].xml", "<Types/>"),
            ("xl/workbook.xml", r#"<workbook><sheets><sheet name="Costs" r:id="rId1"/></sheets></workbook>"#),
            ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Type="x/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#),
            ("xl/sharedStrings.xml", "<sst><si><t>Rent &amp; tax</t></si></sst>"),
            ("xl/worksheets/sheet1.xml", r#"<worksheet><sheetData><row><c r="A1" t="s"><v>0</v></c><c r="B1"><f>2+3</f><v>5</v></c></row></sheetData></worksheet>"#),
        ])
        .save_file(&file)
        .unwrap();
        assert_eq!(read_text(&file).unwrap(), "--- sheet Costs ---\nA1: Rent & tax\tB1: 5 (=2+3)\n");
        std::fs::remove_dir_all(folder).unwrap();
    }
}

#[cfg(test)]
mod comment_tests {
    use super::*;

    #[test]
    fn comments_and_replies_are_marked_in_the_text() {
        let parts = [
            ("[Content_Types].xml", "<Types></Types>"),
            ("word/_rels/document.xml.rels", r#"<Relationships><Relationship Id="rId1" Type="x/styles" Target="styles.xml"/></Relationships>"#),
            ("word/document.xml", "<w:document><w:body><w:p><w:pPr/><w:r><w:t>The cap is low.</w:t></w:r></w:p></w:body></w:document>"),
        ];
        let mut p = Package {
            parts: parts.iter().map(|(n, d)| (n.to_string(), d.as_bytes().to_vec())).collect(),
            removed: Vec::new(),
            changed: HashSet::new(),
        };
        assert!(comment(&mut p, "x", Some("absent"), None, "A").is_err());
        assert!(p.get("word/comments.xml").is_none());
        assert_eq!(comment(&mut p, "Raise <it>", Some("cap is"), None, "Ultron").unwrap(), "Added comment 0");
        assert_eq!(comment(&mut p, "Agreed", None, Some(0), "B").unwrap(), "Added comment 1");
        assert!(comment(&mut p, "x", None, Some(7), "A").is_err());
        let body = p.text("word/document.xml").unwrap();
        let at = |s: &str| body.find(s).unwrap();
        assert!(at(r#"commentRangeStart w:id="0""#) < at(r#"commentRangeStart w:id="1""#), "{body}");
        assert!(at(r#"commentRangeEnd w:id="1""#) < at(r#"commentRangeEnd w:id="0""#), "{body}");
        assert!(at(r#"commentReference w:id="0""#) < at(r#"commentReference w:id="1""#), "{body}");
        assert!(p.text("word/comments.xml").unwrap().contains("Raise &lt;it&gt;"));
        assert!(p.text("word/commentsExtended.xml").unwrap().contains("paraIdParent"));
        assert_eq!(p.text("word/_rels/document.xml.rels").unwrap().matches("<Relationship ").count(), 5);
    }
}

#[cfg(test)]
mod sheet_tests {
    use super::*;

    #[test]
    fn reports_formula_errors_and_links_at_risk() {
        let parts = [
            ("xl/workbook.xml", r#"<workbook><sheets><sheet name="My Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#),
            ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Type="x/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#),
            ("xl/worksheets/sheet1.xml", r#"<worksheet><sheetData><row><c r="A1"><v>1</v></c><c r="B1"><f>A1*2</f><v>2</v></c><c r="C1" t="e"><f>A1/0</f><v>#DIV/0!</v></c><c r="D1"><f>'[1]Other'!A1</f></c><c r="E1"><f t="shared" si="0" ref="E1:E2">[1]S!B1</f></c><c r="E2"><f t="shared" si="0"/></c></row></sheetData></worksheet>"#),
        ];
        let mut p = Package {
            parts: parts.iter().map(|(n, d)| (n.to_string(), d.as_bytes().to_vec())).collect(),
            removed: Vec::new(),
            changed: HashSet::new(),
        };
        let report = formula_report(&p).unwrap();
        assert_eq!((report["total_formulas"].as_u64(), report["total_errors"].as_u64()), (Some(5), Some(1)), "{report}");
        assert_eq!(report["error_summary"]["#DIV/0!"]["locations"][0], "My Data!C1");
        assert!(links_at_risk(&p).unwrap().is_empty());
        p.parts.push(("xl/externalLinks/externalLink1.xml".into(), b"<x/>".to_vec()));
        assert_eq!(links_at_risk(&p).unwrap(), ["My Data!D1", "My Data!E1", "My Data!E2"]);
    }
}

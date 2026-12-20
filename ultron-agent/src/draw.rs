//! Drawing from one plan. The model names the shapes once, in a square from
//! 0 to 100; where the numbers of a clock or the points of a star go is worked
//! out here. The result is shown on Ultron's own board or drawn with the mouse
//! in a drawing app, without a look at the screen in between.

use std::{f64::consts::TAU, process::Stdio, sync::Mutex, time::Instant};

use serde::Serialize;
use serde_json::{Value, json};

use crate::{
    App,
    desktop::{Desktop, Window},
    gate::Place,
    winctl,
};

pub const NAME: &str = "draw";
/// How the reasons end for which the user interrupted a drawing.
pub const STOPPED: &str = "so the drawing was stopped";
const MAX_SHAPES: usize = 300;
const MAX_POINTS: usize = 4_000;

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    /// Joined by lines; a single word has only its middle here.
    points: Vec<(f64, f64)>,
    closed: bool,
    color: String,
    fill: Option<String>,
    width: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    size: f64,
}

#[derive(Default)]
struct Shown {
    title: String,
    marks: Vec<Mark>,
    version: u64,
    /// When the board last asked, so a second one is not opened.
    seen: Option<Instant>,
}

#[derive(Default)]
pub struct Board(Mutex<Shown>);

impl Board {
    /// What the board page shows. It asks again and again.
    pub fn view(&self, known: u64) -> Value {
        let mut shown = self.0.lock().unwrap();
        shown.seen = Some(Instant::now());
        if known == shown.version {
            return json!({"version": shown.version});
        }
        json!({"version": shown.version, "title": shown.title, "marks": shown.marks})
    }

    fn show(&self, title: &str, marks: Vec<Mark>, add: bool) -> bool {
        let mut shown = self.0.lock().unwrap();
        if add {
            shown.marks.extend(marks);
        } else {
            shown.marks = marks;
        }
        shown.title = title.to_string();
        shown.version += 1;
        shown.seen.is_some_and(|at| at.elapsed().as_secs() < 4)
    }
}

pub fn definition() -> Value {
    json!({"type": "function", "function": {"name": NAME,
        "description": "Draw a picture, diagram, logo or chart in one go. Plan the whole drawing and give every shape at once, back to \
            front, in a square where x and y run from 0 (left, top) to 100 (right, bottom). The user watches it being drawn. \
            Shapes: {\"type\":\"circle\",\"x\":50,\"y\":50,\"r\":40}, ellipse (x,y,rx,ry), rect (x,y,w,h from the top left), \
            line or arrow (x1,y1,x2,y2), polygon (x,y,r,sides), star (x,y,r,points), curve or path (points [[x,y],...], closed), \
            text (x,y,text,size; x,y is its middle, size is the letter height, usually 4 to 8), \
            around (x,y,r,items,size: texts spaced evenly on a circle, the first at the top, clockwise, as on a clock), \
            ticks (x,y,r,count,length: short marks on a circle), hand (x,y,angle,length: a line from x,y; angle in degrees clockwise from the \
            top, so 3 o'clock is 90; keep hands shorter than the circle of numbers by at least 6). Any shape may have color, fill (colour names or #hex; a filled shape has an outline only if it has a color) and width (line width, usually 0.4 to 1.5). \
            To change a drawing, send the whole list again with the change, or add true with only the new shapes. \
            Use where \"app\" only if the user names a drawing app or drawing website: if it is not open yet, open it first. \
            Then call draw at once, without look or browser: it finds the window and its canvas itself, also in the user's own browser, \
            and draws with the mouse in one colour. Never draw a signature.",
        "parameters": {"type": "object", "required": ["title", "shapes"], "properties": {
            "title": {"type": "string"},
            "shapes": {"type": "array", "items": {"type": "object"}},
            "add": {"type": "boolean", "description": "Keep what is there and add these shapes"},
            "where": {"type": "string", "enum": ["app", "board"], "description": "Default app: the real mouse draws in Paint (opened if no drawing app is open). Use board only if the user asks for Ultron's own board"},
            "app": {"type": "string", "description": "The drawing app or window name; default a drawing app that is open, else Paint"}}}}})
}

fn ring(x: f64, y: f64, rx: f64, ry: f64, steps: usize) -> Vec<(f64, f64)> {
    (0..steps)
        .map(|i| {
            let angle = TAU * i as f64 / steps as f64;
            (x + rx * angle.sin(), y - ry * angle.cos())
        })
        .collect()
}

/// A smooth line through the given points (Catmull-Rom).
fn smooth(points: &[(f64, f64)], closed: bool) -> Vec<(f64, f64)> {
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let at = |i: isize| match closed {
        true => points[i.rem_euclid(n as isize) as usize],
        false => points[i.clamp(0, n as isize - 1) as usize],
    };
    let mut out = Vec::new();
    for i in 0..if closed { n } else { n - 1 } as isize {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for step in 0..10 {
            let t = f64::from(step) / 10.0;
            let mix = |a: f64, b: f64, c: f64, d: f64| {
                0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t)
            };
            out.push((mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1)));
        }
    }
    if !closed {
        out.push(points[n - 1]);
    }
    out
}

/// Only plain colour words and #hex, since it ends up in a page.
fn colour(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    let hex = text.strip_prefix('#').is_some_and(|h| [3, 6, 8].contains(&h.len()) && h.chars().all(|c| c.is_ascii_hexdigit()));
    let word = !text.is_empty() && text.len() <= 24 && text.chars().all(|c| c.is_ascii_alphabetic());
    ((hex || word) && !text.eq_ignore_ascii_case("none") && !text.eq_ignore_ascii_case("transparent")).then(|| text.to_string())
}

fn expand(shape: &Value) -> Result<Vec<Mark>, String> {
    let kind = shape["type"].as_str().unwrap_or_default().to_lowercase();
    let number = |key: &str| {
        let value = &shape[key];
        value.as_f64().or_else(|| value.as_str()?.trim().parse().ok()).filter(|n| n.is_finite()).map(|n| n.clamp(-400.0, 400.0))
    };
    let need = |key: &str| number(key).ok_or_else(|| format!("the {kind} needs {key}"));
    let color = colour(&shape["color"]).or_else(|| colour(&shape["stroke"])).or_else(|| colour(&shape["fill"])).unwrap_or_else(|| "black".into());
    let mark = |points: Vec<(f64, f64)>, closed: bool| Mark {
        points,
        closed,
        color: color.clone(),
        fill: colour(&shape["fill"]),
        width: number("width").unwrap_or(0.6).clamp(0.1, 20.0),
        text: None,
        size: 0.0,
    };
    let word = |x: f64, y: f64, text: &str| Mark {
        text: Some(crate::context::clip(text, 200).to_string()),
        size: number("size").unwrap_or(5.0).clamp(1.0, 60.0),
        ..mark(vec![(x, y)], false)
    };
    let say = |value: &Value| value.as_str().map(String::from).unwrap_or_else(|| value.to_string());
    Ok(match kind.as_str() {
        "circle" => vec![mark(ring(need("x")?, need("y")?, need("r")?, need("r")?, 72), true)],
        "ellipse" => vec![mark(ring(need("x")?, need("y")?, need("rx")?, need("ry")?, 72), true)],
        "rect" | "rectangle" | "square" => {
            let (x, y, w) = (need("x")?, need("y")?, need("w")?);
            let h = number("h").unwrap_or(w);
            vec![mark(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)]
        }
        "line" => vec![mark(vec![(need("x1")?, need("y1")?), (need("x2")?, need("y2")?)], false)],
        "arrow" => {
            let (x1, y1, x2, y2) = (need("x1")?, need("y1")?, need("x2")?, need("y2")?);
            let angle = (y2 - y1).atan2(x2 - x1);
            let head = ((x2 - x1).hypot(y2 - y1) * 0.25).clamp(1.0, 4.0);
            let side = |turn: f64| (x2 - head * (angle + turn).cos(), y2 - head * (angle + turn).sin());
            vec![mark(vec![(x1, y1), (x2, y2)], false), mark(vec![side(0.45), (x2, y2), side(-0.45)], false)]
        }
        "hand" => {
            let (x, y, angle, length) = (need("x")?, need("y")?, need("angle")?.to_radians(), need("length")?);
            vec![mark(vec![(x, y), (x + length * angle.sin(), y - length * angle.cos())], false)]
        }
        "polygon" | "triangle" => {
            let sides = if kind == "triangle" { 3.0 } else { number("sides").unwrap_or(5.0) };
            let r = need("r")?;
            vec![mark(ring(need("x")?, need("y")?, r, r, sides.clamp(3.0, 60.0) as usize), true)]
        }
        "star" => {
            let (x, y, r) = (need("x")?, need("y")?, need("r")?);
            let tips = number("points").unwrap_or(5.0).clamp(3.0, 60.0) as usize;
            let points = ring(x, y, 1.0, 1.0, tips * 2).iter().enumerate()
                .map(|(i, p)| { let r = if i % 2 == 0 { r } else { r * 0.42 }; (x + (p.0 - x) * r, y + (p.1 - y) * r) }).collect();
            vec![mark(points, true)]
        }
        "curve" | "path" | "polyline" => {
            let points: Vec<(f64, f64)> = shape["points"].as_array().into_iter().flatten()
                .filter_map(|p| Some((p[0].as_f64().or_else(|| p["x"].as_f64())?, p[1].as_f64().or_else(|| p["y"].as_f64())?)))
                .map(|(x, y)| (x.clamp(-400.0, 400.0), y.clamp(-400.0, 400.0))).take(400).collect();
            if points.len() < 2 {
                return Err(format!("the {kind} needs at least two points"));
            }
            let closed = shape["closed"] == true;
            vec![mark(if kind == "curve" { smooth(&points, closed) } else { points }, closed)]
        }
        "text" => vec![word(need("x")?, need("y")?, &say(&shape["text"]))],
        "around" => {
            let items = shape["items"].as_array().filter(|i| !i.is_empty()).ok_or("around needs items")?;
            let r = need("r")?;
            let places = ring(need("x")?, need("y")?, r, r, items.len().min(60));
            places.iter().zip(items).map(|(p, item)| word(p.0, p.1, &say(item))).collect()
        }
        "ticks" => {
            let (x, y, r) = (need("x")?, need("y")?, need("r")?);
            let length = number("length").unwrap_or(3.0);
            let count = number("count").unwrap_or(12.0).clamp(1.0, 120.0) as usize;
            let inner = ring(x, y, r - length, r - length, count);
            ring(x, y, r, r, count).into_iter().zip(inner).map(|(a, b)| mark(vec![a, b], false)).collect()
        }
        other => return Err(format!("there is no shape called '{other}'")),
    })
}

fn plan(shapes: &Value) -> Result<(Vec<Mark>, Vec<String>), String> {
    // Some models send the list as text.
    let read: Value;
    let shapes = match shapes.as_str() {
        Some(text) => { read = serde_json::from_str(text).map_err(|e| format!("shapes is not a list: {e}"))?; &read }
        None => shapes,
    };
    let list = shapes.as_array().filter(|s| !s.is_empty()).ok_or("shapes must be a list with at least one shape")?;
    let (mut marks, mut problems) = (Vec::new(), Vec::new());
    for (i, shape) in list.iter().take(MAX_SHAPES).enumerate() {
        match expand(shape) {
            Ok(found) => marks.extend(found),
            Err(why) => problems.push(format!("shape {} was left out: {why}", i + 1)),
        }
    }
    if marks.is_empty() {
        return Err(problems.join("; "));
    }
    let mut points = 0;
    marks.retain(|m| { points += m.points.len(); points <= MAX_POINTS * 5 });
    Ok((marks, problems))
}

/// Letters as pen strokes on a grid 4 wide and 6 high, for apps where the
/// mouse is the only tool. Two digits are a point; a space lifts the pen.
fn strokes_of(letter: char) -> &'static str {
    match letter.to_ascii_uppercase() {
        '0' => "103041453616050110", '1' => "112026 1636", '2' => "011030414206 0646", '3' => "00402233441536 360605",
        '4' => "36300444", '5' => "400002324345361605", '6' => "3010010516364543321203", '7' => "004016",
        '8' => "1030413213010110 130405163645342313", '9' => "4413020110304145361605", 'A' => "0602204246 0343",
        'B' => "00063645443303 003041423313", 'C' => "4130100105163645", 'D' => "00062644422000", 'E' => "40000646 0333",
        'F' => "400006 0333", 'G' => "413010010516364543 4323", 'H' => "0006 4046 0343", 'I' => "1030 2026 1636", 'J' => "404536160504",
        'K' => "0006 4003 1246", 'L' => "000646", 'M' => "0600224046", 'N' => "06004640", 'O' => "103041453616050110",
        'P' => "06003041423303", 'Q' => "103041453616050110 2446", 'R' => "06003041423303 2346", 'S' => "413010010213334445361605",
        'T' => "0040 2026", 'U' => "000516364540", 'V' => "002640", 'W' => "0016223640", 'X' => "0046 4006", 'Y' => "002340 2326",
        'Z' => "00400646", '-' => "1333", '+' => "1333 2224", '.' => "2526", ':' => "2122 2425", '/' => "4006", '%' => "4006 0011 3546",
        '=' => "1232 1434", '!' => "2024 2526", '?' => "01103041322324 2526", '(' => "30212536", ')' => "10212516", ',' => "2516", '\'' => "2021",
        _ => "",
    }
}

fn write(text: &str, x: f64, y: f64, size: f64) -> Vec<Vec<(f64, f64)>> {
    let unit = size / 6.0;
    let advance = 5.4 * unit;
    let left = x - (advance * text.chars().count() as f64 - 1.4 * unit) / 2.0;
    let mut out = Vec::new();
    for (i, letter) in text.chars().enumerate() {
        let start = left + advance * i as f64;
        for stroke in strokes_of(letter).split(' ') {
            let digits: Vec<f64> = stroke.chars().filter_map(|c| c.to_digit(10)).map(f64::from).collect();
            let points: Vec<(f64, f64)> =
                digits.as_chunks::<2>().0.iter().map(|p| (start + p[0] * unit, y - size / 2.0 + p[1] * unit)).collect();
            if points.len() > 1 {
                out.push(points);
            }
        }
    }
    out
}

/// The marks as pen strokes in a square on the screen.
fn on_screen(marks: &[Mark], canvas: [f64; 4]) -> Vec<Vec<(i32, i32)>> {
    let [left, top, width, height] = canvas;
    let side = width.min(height) * 0.94;
    let (x0, y0) = (left + (width - side) / 2.0, top + (height - side) / 2.0);
    let to = |p: &(f64, f64)| {
        ((x0 + p.0.clamp(0.0, 100.0) / 100.0 * side) as i32, (y0 + p.1.clamp(0.0, 100.0) / 100.0 * side) as i32)
    };
    let mut out = Vec::new();
    for mark in marks {
        match &mark.text {
            Some(text) => {
                let (x, y) = mark.points[0];
                out.extend(write(text, x, y, mark.size * 0.8).iter().map(|s| s.iter().map(to).collect::<Vec<_>>()));
            }
            None => {
                let mut points: Vec<(i32, i32)> = mark.points.iter().map(to).collect();
                points.extend(mark.closed.then(|| points[0]));
                out.push(points);
            }
        }
    }
    out
}

const DRAWING_APPS: [&str; 18] = [
    "paint", "illustrator", "photoshop", "krita", "gimp", "inkscape", "figma", "canva", "excalidraw", "tldraw", "whiteboard", "draw.io",
    "sketchpad", "kleki", "photopea", "affinity", "coreldraw", "miro",
];

/// The drawing area of a window: what is called a canvas or, in an app that
/// is known to be for drawing, its largest empty part.
fn canvas(node: &Value, window: [f64; 4], known: bool) -> Option<[f64; 4]> {
    fn walk(node: &Value, out: &mut Vec<(bool, f64, [f64; 4])>) {
        let b = &node["bounds"];
        let bounds = ["x", "y", "width", "height"].map(|k| b[k].as_f64().unwrap_or_default());
        let name = format!("{} {}", node["role"].as_str().unwrap_or(""), node["name"].as_str().unwrap_or("")).to_lowercase();
        let named = ["canvas", "artboard", "drawing area", "using"].iter().any(|w| name.contains(w)) && !name.starts_with("button");
        let children = node["children"].as_array().map_or(0, Vec::len);
        if bounds[2] >= 150.0 && bounds[3] >= 150.0 && (named || children == 0) {
            out.push((named, bounds[2] * bounds[3], bounds));
        }
        for child in node["children"].as_array().into_iter().flatten() {
            walk(child, out);
        }
    }
    let mut found = Vec::new();
    walk(node, &mut found);
    let best = found.into_iter().filter(|f| f.0 || known).max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))?.2;
    // Only the part inside the window can be drawn on.
    let left = best[0].max(window[0]);
    let top = best[1].max(window[1]);
    let width = (best[0] + best[2]).min(window[0] + window[2]) - left;
    let height = (best[1] + best[3]).min(window[1] + window[3]) - top;
    (width >= 120.0 && height >= 120.0).then_some([left, top, width, height])
}

async fn in_app(desktop: &Desktop, marks: &[Mark], name: &str) -> Result<String, String> {
    let windows: Vec<Window> = desktop.windows().await?;
    let own = |w: &Window| Place { app: w.app.clone(), title: w.title.clone() }.is_ultron();
    let others: Vec<Window> = windows.into_iter().filter(|w| !own(w)).collect();
    let window = match name.trim() {
        "" => others.iter().find(|w| w.front).or_else(|| others.iter().find(|w| !w.minimized)).cloned(),
        name => Some(Window::pick(&others, name)?),
    };
    let window = window.ok_or("open a drawing app first")?;
    winctl::raise(&window.id).await?;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    let label = format!("{} {}", window.app, window.title).to_lowercase();
    let known = DRAWING_APPS.iter().any(|a| label.contains(a));
    // Dragging in something else could move files or text.
    let tree = desktop.tree(&window.id).await?;
    let area = canvas(&tree, window.bounds, known)
        .ok_or_else(|| format!("no drawing area was found in \"{}\"; open a paint app or use the board", window.title))?;
    let strokes = on_screen(marks, area);
    let count = strokes.len();
    winctl::draw(&window.id, strokes).await?;
    Ok(format!("Drew it in {} with {count} pen strokes.", window.title))
}

/// The window to draw in: the one asked for, a drawing app that is open, or
/// Paint, started now. None if Paint is not installed.
async fn ready_app(desktop: &Desktop, asked: &str) -> Result<Option<String>, String> {
    let windows = desktop.windows().await?;
    let paint = ["paint", "ms paint", "mspaint", "microsoft paint"].contains(&asked.trim().to_lowercase().as_str());
    if !asked.trim().is_empty() && (!paint || Window::pick(&windows, "paint").is_ok()) {
        return Ok(Some(if paint { "paint".into() } else { asked.to_string() }));
    }
    let drawing = |w: &Window| {
        let label = format!("{} {}", w.app, w.title).to_lowercase();
        !Place { app: w.app.clone(), title: w.title.clone() }.is_ultron() && DRAWING_APPS.iter().any(|a| label.contains(a))
    };
    if let Some(window) = windows.iter().filter(|w| !w.minimized).find(|w| drawing(w) && w.front).or_else(|| windows.iter().find(|w| drawing(w))) {
        return Ok(Some(window.title.clone()));
    }
    let mut command = tokio::process::Command::new("mspaint.exe");
    command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    match command.spawn() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        started => started.map_err(|e| format!("Paint could not be opened: {e}"))?,
    };
    for _ in 0..25 {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        if let Some(window) = desktop
            .windows()
            .await?
            .into_iter()
            .find(|w| w.app.eq_ignore_ascii_case("mspaint.exe") || w.title.to_lowercase().ends_with("- paint"))
        {
            tokio::time::sleep(std::time::Duration::from_millis(700)).await;
            return Ok(Some(window.title));
        }
    }
    Err("Paint did not open within 10 seconds".into())
}

pub async fn run(app: &App, args: &Value) -> Result<String, String> {
    let (marks, problems) = plan(&args["shapes"])?;
    let title = args["title"].as_str().unwrap_or("Drawing");
    if title.to_lowercase().contains("signature") {
        return Err("Ultron does not draw signatures".into());
    }
    let count = marks.len();
    let on_board = args["where"] == "board";
    let name = if on_board { None } else { ready_app(&app.desktop, args["app"].as_str().unwrap_or_default()).await? };
    let mut said = if let Some(name) = &name {
        in_app(&app.desktop, &marks, name).await?
    } else {
        if !app.board.show(crate::context::clip(title, 80), marks, args["add"] == true) {
            app.browser.window_for(&format!("http://127.0.0.1:{}/board.html", app.browser.own_port)).await?;
        }
        format!("Drew \"{title}\" on the board, {count} parts. The user sees it now and can save it there.")
    };
    if name.is_none() && !on_board {
        said += " Paint is not installed on this PC, so it was drawn on Ultron's board instead; tell the user.";
    }
    for problem in problems {
        said += &format!(" Note: {problem}.");
    }
    Ok(said)
}

/// Starts a program that shows one page in a window of its own.
pub fn show_page(program: &std::path::Path, url: &str) -> Result<(), String> {
    let mut command = std::process::Command::new(program);
    command.arg(format!("--app={url}")).arg("--window-size=820,900").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.spawn().map(|_| ()).map_err(|e| format!("the board could not be opened: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
    }

    #[test]
    fn works_out_a_clock() {
        let (marks, problems) = plan(&json!([
            {"type": "circle", "x": 50, "y": 50, "r": 45, "color": "#222"},
            {"type": "around", "x": 50, "y": 50, "r": 36, "items": ["12", 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]},
            {"type": "hand", "x": 50, "y": 50, "angle": 90, "length": 25, "color": "red"},
            {"type": "spiral"}])).unwrap();
        assert_eq!(marks.len(), 14);
        assert_eq!(problems.len(), 1);
        assert!(near(marks[1].points[0], (50.0, 14.0)), "12 is at the top");
        assert_eq!(marks[4].text.as_deref(), Some("3"));
        assert!(near(marks[4].points[0], (86.0, 50.0)), "3 is on the right");
        assert!(near(marks[13].points[1], (75.0, 50.0)));
        assert_eq!(marks[13].color, "red");
    }

    #[test]
    fn refuses_what_is_no_drawing() {
        assert!(plan(&json!([])).is_err() && plan(&json!([{"type": "circle"}])).is_err());
        assert!(plan(&json!("[{\"type\":\"star\",\"x\":50,\"y\":50,\"r\":20}]")).is_ok());
        assert_eq!(colour(&json!("red\" onload=\"x")), None);
        assert_eq!(colour(&json!("#12z")), None);
        assert_eq!(colour(&json!("none")), None);
    }

    #[test]
    fn writes_letters_and_stays_on_the_canvas() {
        for letter in "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-+.:/%=!?(),'".chars() {
            for part in strokes_of(letter).split(' ') {
                assert!(part.len() >= 4 && part.len() % 2 == 0, "bad stroke '{part}' in '{letter}'");
            }
            let strokes = write(&letter.to_string(), 50.0, 50.0, 6.0);
            assert!(!strokes.is_empty(), "{letter}");
            assert!(strokes.iter().flatten().all(|p| (45.0..=55.0).contains(&p.0) && (46.0..=54.0).contains(&p.1)), "{letter}");
        }
        let (marks, _) = plan(&json!([{"type": "line", "x1": -300, "y1": 0, "x2": 300, "y2": 100}, {"type": "text", "x": 50, "y": 50, "text": "Hi"}])).unwrap();
        let strokes = on_screen(&marks, [100.0, 200.0, 400.0, 300.0]);
        assert!(strokes.iter().flatten().all(|p| (100..=500).contains(&p.0) && (200..=500).contains(&p.1)));
    }

    #[test]
    fn finds_the_canvas_and_nothing_else() {
        let bounds = |x: i32, y: i32, w: i32, h: i32| json!({"x": x, "y": y, "width": w, "height": h});
        let window = [0.0, 0.0, 1000.0, 800.0];
        let paint = json!({"role": "window", "bounds": bounds(0, 0, 1000, 800), "children": [
            {"role": "pane", "name": "Canvas", "bounds": bounds(50, 150, 2000, 600)},
            {"role": "list", "name": "Colours", "bounds": bounds(0, 0, 1000, 160)}]});
        assert_eq!(canvas(&paint, window, false), Some([50.0, 150.0, 950.0, 600.0]));
        let files = json!({"role": "window", "bounds": bounds(0, 0, 1000, 800), "children": [{"role": "list", "name": "Items", "bounds": bounds(0, 100, 1000, 700)}]});
        assert_eq!(canvas(&files, window, false), None);
        assert!(canvas(&files, window, true).is_some());
    }
}

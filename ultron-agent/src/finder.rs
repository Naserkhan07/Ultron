//! Finding what is in a window and exactly where, from its picture, on this
//! PC and with no model. Windows' list of controls (`desktop`) is exact but
//! many apps leave things out of it: games, drawing programs, players, remote
//! desktops. This reads the text with its place, finds the shapes that are not
//! text, and names the common icons by comparing them with the icon font that
//! comes with Windows. An icon it does not know gets its name from the tip
//! that shows when the mouse rests on it, and is known from then on.
//!
//! Finding shapes by local contrast, with no trained model, is an idea seen in
//! cvui (github.com/XHXIAIEIN/cvui); none of its code is used.

use std::{path::PathBuf, sync::{Arc, Mutex, OnceLock}, time::{Duration, Instant}};

use serde_json::{Value, json};

use crate::vision::Frame;

/// Left, top, width and height.
pub type Area = (i32, i32, i32, i32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Text,
    Icon,
}

/// Something seen in a picture, with its place in it.
#[derive(Clone, Debug)]
pub struct Thing {
    pub kind: Kind,
    /// Empty for an icon nobody has named yet.
    pub name: String,
    pub area: Area,
    /// What an icon or a short text looks like, to know it again.
    pub look: Vec<f32>,
}

impl Thing {
    pub fn middle(&self) -> (i32, i32) {
        let (x, y, w, h) = self.area;
        (x + w / 2, y + h / 2)
    }
}

/// How much of `a` lies in `b`, 0 to 1.
pub fn inside(a: Area, b: Area) -> f32 {
    let wide = (a.0 + a.2).min(b.0 + b.2) - a.0.max(b.0);
    let high = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
    if wide <= 0 || high <= 0 { 0.0 } else { (wide * high) as f32 / (a.2 * a.3).max(1) as f32 }
}

// ---- Shapes ----

/// Sizes an icon can have on screen, in pixels.
const SMALLEST: i32 = 9;
const LARGEST: i32 = 112;
/// Parts of one icon this close belong together.
const LINK: usize = 3;
/// Contrast with what is around it, out of 255.
const CONTRAST: u8 = 30;
const MAX_ICONS: usize = 70;

fn gray(frame: &Frame) -> Vec<u8> {
    frame.bgra.as_chunks::<4>().0.iter().map(|p| ((p[0] as u32 * 29 + p[1] as u32 * 150 + p[2] as u32 * 77) >> 8) as u8).collect()
}

/// The least (or greatest) value within `reach` to either side, along rows and
/// then columns. Takes the same time whatever the reach (van Herk).
fn spread(from: &[u8], width: usize, reach: usize, pick: fn(u8, u8) -> u8) -> Vec<u8> {
    let size = 2 * reach + 1;
    let height = from.len() / width.max(1);
    let mut rows = vec![0u8; from.len()];
    // Where to look back from and ahead to. At the edges one of them alone
    // covers the stretch, and the other would reach past it.
    let ends = |at: usize, length: usize| match (at.checked_sub(reach), at + reach) {
        (None, b) => (None, Some(b.min(length - 1))),
        (Some(a), b) if b < length => (Some(a), Some(b)),
        (Some(a), _) if a / size == (length - 1) / size => (Some(a), None),
        (Some(a), _) => (Some(a), Some(length - 1)),
    };
    let (mut ahead, mut back) = (vec![0u8; width], vec![0u8; width]);
    for (line, out) in from.chunks_exact(width).zip(rows.chunks_exact_mut(width)) {
        for x in 0..width {
            ahead[x] = if x % size == 0 { line[x] } else { pick(ahead[x - 1], line[x]) };
        }
        for x in (0..width).rev() {
            back[x] = if x == width - 1 || (x + 1) % size == 0 { line[x] } else { pick(back[x + 1], line[x]) };
        }
        for (x, o) in out.iter_mut().enumerate() {
            *o = match ends(x, width) {
                (Some(a), Some(b)) => pick(back[a], ahead[b]),
                (Some(a), None) => back[a],
                (_, b) => ahead[b.unwrap_or(width - 1)],
            };
        }
    }
    // Columns the same way, whole rows at a time.
    let (mut ahead, mut back) = (rows.clone(), rows);
    for y in 1..height {
        if y % size != 0 {
            let (above, here) = ahead.split_at_mut(y * width);
            for (h, a) in here[..width].iter_mut().zip(&above[(y - 1) * width..]) {
                *h = pick(*a, *h);
            }
        }
    }
    for y in (0..height.saturating_sub(1)).rev() {
        if (y + 1) % size != 0 {
            let (here, below) = back.split_at_mut((y + 1) * width);
            for (h, b) in here[y * width..].iter_mut().zip(&below[..width]) {
                *h = pick(*b, *h);
            }
        }
    }
    let mut out = vec![0u8; from.len()];
    for y in 0..height {
        let line = &mut out[y * width..(y + 1) * width];
        match ends(y, height) {
            (Some(a), Some(b)) => {
                let (a, b) = (&back[a * width..][..width], &ahead[b * width..][..width]);
                line.iter_mut().zip(a.iter().zip(b)).for_each(|(o, (a, b))| *o = pick(*a, *b));
            }
            (Some(a), None) => line.copy_from_slice(&back[a * width..][..width]),
            (_, b) => line.copy_from_slice(&ahead[b.unwrap_or(height - 1) * width..][..width]),
        }
    }
    out
}

/// How far each pixel stands out from what is around it, for things thinner
/// than `reach` twice: brighter or darker, so any theme works.
fn contrast(gray: &[u8], width: usize, reach: usize) -> Vec<u8> {
    let (bright, dark) = std::thread::scope(|s| {
        let bright = s.spawn(|| spread(&spread(gray, width, reach, u8::min), width, reach, u8::max));
        let dark = spread(&spread(gray, width, reach, u8::max), width, reach, u8::min);
        (bright.join().expect("finding shapes"), dark)
    });
    gray.iter().zip(bright).zip(dark).map(|((g, b), d)| (g.saturating_sub(b)).max(d.saturating_sub(*g))).collect()
}

/// The boxes of connected parts of `mask`, with how many pixels each has.
fn parts(mask: &[bool], width: usize) -> Vec<(Area, usize)> {
    fn root(up: &mut [u32], mut a: u32) -> u32 {
        while up[a as usize] != a {
            up[a as usize] = up[up[a as usize] as usize];
            a = up[a as usize];
        }
        a
    }
    let mut up: Vec<u32> = Vec::new();
    // Runs of set pixels: row, start, end, label.
    let mut runs: Vec<(usize, usize, usize, u32)> = Vec::new();
    let (mut before, mut from) = (0..0, 0);
    for (y, line) in mask.chunks_exact(width).enumerate() {
        let start = runs.len();
        let mut x = 0;
        while x < width {
            if !line[x] {
                x += 1;
                continue;
            }
            let left = x;
            while x < width && line[x] {
                x += 1;
            }
            while from < before.end && runs[from].2 < left {
                from += 1;
            }
            let mut label = None;
            let mut at = from;
            while at < before.end && runs[at].1 <= x {
                let other = root(&mut up, runs[at].3);
                label = Some(match label {
                    None => other,
                    Some(mine) => {
                        let mine = root(&mut up, mine);
                        up[mine.max(other) as usize] = mine.min(other);
                        mine.min(other)
                    }
                });
                at += 1;
            }
            let label = label.unwrap_or_else(|| {
                up.push(up.len() as u32);
                up.len() as u32 - 1
            });
            runs.push((y, left, x, label));
        }
        before = start..runs.len();
        from = start;
    }
    let mut boxes: std::collections::BTreeMap<u32, (usize, usize, usize, usize, usize)> = Default::default();
    for (y, left, right, label) in runs {
        let at = root(&mut up, label);
        let b = boxes.entry(at).or_insert((left, y, right, y + 1, 0));
        *b = (b.0.min(left), b.1.min(y), b.2.max(right), y + 1, b.4 + right - left);
    }
    boxes.into_values().map(|(l, t, r, b, n)| ((l as i32, t as i32, (r - l) as i32, (b - t) as i32), n)).collect()
}

/// The box of what is set in `area`, without the empty edge the linking adds.
fn tight(stands: &[u8], width: usize, (x, y, w, h): Area) -> Option<Area> {
    let (mut l, mut t, mut r, mut b) = (i32::MAX, i32::MAX, -1, -1);
    for row in y..y + h {
        for col in x..x + w {
            if stands[row as usize * width + col as usize] >= CONTRAST {
                (l, t, r, b) = (l.min(col), t.min(row), r.max(col), b.max(row));
            }
        }
    }
    (r >= 0).then_some((l, t, r - l + 1, b - t + 1))
}

/// The colour around a box, as a gray value: the middle one of its edge.
fn ground(gray: &[u8], width: usize, (x, y, w, h): Area) -> u8 {
    let height = (gray.len() / width.max(1)) as i32;
    let (l, t, r, b) = (x - 2, y - 2, x + w + 1, y + h + 1);
    let edge = (l..=r).flat_map(|a| [(a, t), (a, b)]).chain((t..=b).flat_map(|a| [(l, a), (r, a)]));
    let mut values: Vec<u8> =
        edge.filter(|(a, c)| *a >= 0 && *c >= 0 && *a < width as i32 && *c < height).map(|(a, c)| gray[c as usize * width + a as usize]).collect();
    values.sort_unstable();
    values.get(values.len() / 2).copied().unwrap_or(0)
}

/// What is drawn in a box: how far each pixel is from the colour around it,
/// and the box without empty edges.
fn ink(gray: &[u8], width: usize, area: Area) -> Option<(Area, Vec<u8>)> {
    let around = ground(gray, width, area);
    let far = |x: i32, y: i32| gray[y as usize * width + x as usize].abs_diff(around);
    let (x, y, w, h) = area;
    let at: Vec<(i32, i32)> = (y..y + h).flat_map(|b| (x..x + w).map(move |a| (a, b))).filter(|(a, b)| far(*a, *b) >= CONTRAST).collect();
    let (l, r) = (at.iter().map(|p| p.0).min()?, at.iter().map(|p| p.0).max()?);
    let (t, b) = (at.iter().map(|p| p.1).min()?, at.iter().map(|p| p.1).max()?);
    let drawn = (t..=b).flat_map(|b| (l..=r).map(move |a| (a, b))).map(|(a, b)| far(a, b)).collect();
    Some(((l, t, r - l + 1, b - t + 1), drawn))
}

/// Everything of the size of an icon that stands out, whatever it is, and how
/// it is drawn.
/// The shapes of about an icon's size.
fn shapes(gray: &[u8], width: usize) -> Vec<(Area, Vec<u8>)> {
    // Thin lines first, then solid shapes, which need a wider look around.
    let (thin, solid) = std::thread::scope(|s| {
        let solid = s.spawn(|| contrast(gray, width, 30));
        (contrast(gray, width, 7), solid.join().expect("finding shapes"))
    });
    let height = gray.len() / width.max(1);
    let mut found: Vec<(Area, Vec<u8>)> = Vec::new();
    for stands in [&thin, &solid] {
        let set: Vec<u8> = stands.iter().map(|v| u8::from(*v >= CONTRAST)).collect();
        let linked: Vec<bool> = spread(&set, width, LINK, u8::max).into_iter().map(|v| v > 0).collect();
        for (area, _) in parts(&linked, width) {
            if area.2 > LARGEST + 8 || area.3 > LARGEST + 8 {
                continue;
            }
            let Some((area, drawn)) = tight(stands, width, area).and_then(|area| ink(gray, width, area)) else { continue };
            let (x, y, w, h) = area;
            let edge = x <= 1 || y <= 1 || x + w >= width as i32 - 1 || y + h >= height as i32 - 1;
            let full = drawn.iter().filter(|v| **v >= CONTRAST).count() as i32;
            // Three dots are long but mostly gaps; a line is not.
            let long = (w > h * 4 || h > w * 4) && (w.max(h) > 48 || full * 10 > w * h * 7);
            // But a short level line by itself is a minus, or minimize.
            let minus = (10..=40).contains(&w) && h <= 5 && w > h * 4;
            if edge || (long && !minus) || w.max(h) < SMALLEST || (w.min(h) < 3 && !minus) {
                continue;
            }
            // A frame around an icon already found is its button.
            if !found.iter().any(|(f, _)| inside(*f, area) > 0.8 || inside(area, *f) > 0.5) {
                found.push((area, drawn));
            }
        }
    }
    found
}

/// Marks as large as a short word. Looked at so closely that a word on a
/// button does not grow together with the button's frame.
fn words(gray: &[u8], width: usize) -> Vec<Area> {
    let set: Vec<u8> = contrast(gray, width, 1).iter().map(|v| u8::from(*v >= 2 * CONTRAST)).collect();
    let linked: Vec<bool> = spread(&set, width, LINK, u8::max).into_iter().map(|v| v > 0).collect();
    let grown = LINK as i32 + 1;
    parts(&linked, width)
        .into_iter()
        .map(|((x, y, w, h), _)| (x + grown, y + grown, w - 2 * grown, h - 2 * grown))
        .filter(|(_, _, w, h)| (14..=160).contains(w) && (8..=40).contains(h) && w * 10 > h * 11)
        .collect()
}

// ---- Icons ----

/// Side of the small picture icons are compared as.
const SIDE: usize = 20;
/// Least likeness to an icon of the font, and lead over the next other one.
const ALIKE: f32 = 0.86;
const LEAD: f32 = 0.025;
/// Least likeness to an icon seen before in the same app.
const SAME: f32 = 0.95;

/// Names of Windows' own icons, by their place in the font.
const ICONS: &[(u32, &str)] = &[
    (0xE700, "menu"), (0xE701, "wifi"), (0xE702, "bluetooth"), (0xE706, "brightness"), (0xE70D, "down arrow"), (0xE70E, "up arrow"),
    (0xE70F, "edit"), (0xE710, "add"), (0xE711, "close"), (0xE712, "more"), (0xE713, "settings"), (0xE714, "video"), (0xE715, "mail"),
    (0xE716, "people"), (0xE717, "phone"), (0xE718, "pin"), (0xE719, "shop"), (0xE71B, "link"), (0xE71C, "filter"),
    (0xE71D, "all apps"), (0xE71F, "zoom out"), (0xE720, "microphone"), (0xE721, "search"), (0xE722, "camera"),
    (0xE723, "attach"), (0xE724, "send"), (0xE72A, "forward"), (0xE72B, "back"), (0xE72C, "refresh"), (0xE72D, "share"),
    (0xE72E, "lock"), (0xE734, "favourite"), (0xE735, "favourite (on)"), (0xE73E, "check mark"), (0xE740, "full screen"),
    (0xE749, "print"), (0xE74A, "up"), (0xE74B, "down"), (0xE74D, "delete"), (0xE74E, "save"), (0xE74F, "mute"), (0xE756, "terminal"),
    (0xE767, "volume"), (0xE768, "play"), (0xE769, "pause"), (0xE76B, "left arrow"), (0xE76C, "right arrow"), (0xE76E, "emoji"),
    (0xE774, "globe"), (0xE77B, "account"), (0xE77F, "paste"), (0xE787, "calendar"), (0xE790, "colour"), (0xE7A6, "redo"),
    (0xE7A7, "undo"), (0xE7BA, "warning"), (0xE7BF, "shopping cart"), (0xE7C3, "page"), (0xE7E8, "power"), (0xE7F4, "screen"),
    (0xE7F6, "headphones"), (0xE80F, "home"), (0xE81C, "history"), (0xE838, "open folder"), (0xE892, "previous"), (0xE893, "next"),
    (0xE896, "download"), (0xE897, "help"), (0xE898, "upload"), (0xE8A3, "zoom in"), (0xE8A7, "open in new window"),
    (0xE8B1, "shuffle"), (0xE8B7, "folder"), (0xE8B9, "picture"), (0xE8BD, "message"), (0xE8C6, "cut"), (0xE8C8, "copy"),
    (0xE8D6, "music"), (0xE8E0, "dislike"), (0xE8E1, "like"), (0xE8EC, "tag"), (0xE8EE, "repeat"), (0xE90F, "tools"),
    (0xE921, "minimize"), (0xE922, "maximize"), (0xE923, "restore"), (0xE943, "code"), (0xE945, "lightning"), (0xE946, "info"),
    (0xE753, "cloud"), (0xE707, "location"), (0xEA8F, "bell"), (0xEB51, "heart"), (0xEB52, "heart (on)"), (0xEA18, "shield"),
];

/// A picture of one thing as a short list of numbers, the same for every size
/// and colour. `value` says how much a pixel belongs to it, 0 to 255.
fn look_of(w: i32, h: i32, value: impl Fn(i32, i32) -> u8) -> Vec<f32> {
    let side = SIDE as f32;
    let scale = side / w.max(h) as f32;
    let (left, top) = ((side - w as f32 * scale) / 2.0, (side - h as f32 * scale) / 2.0);
    let mut cells = vec![0f32; SIDE * SIDE];
    let mut most = 1f32;
    for (at, cell) in cells.iter_mut().enumerate() {
        let (cx, cy) = ((at % SIDE) as f32, (at / SIDE) as f32);
        // The mean over a square a little larger than the cell, so a line
        // drawn half a pixel aside still looks the same.
        let (mut sum, mut seen) = (0f32, 0f32);
        for dy in 0..5 {
            for dx in 0..5 {
                let x = (cx + 0.5 + (dx as f32 - 2.0) * 0.4 - left) / scale;
                let y = (cy + 0.5 + (dy as f32 - 2.0) * 0.4 - top) / scale;
                if x >= 0.0 && y >= 0.0 && x < w as f32 && y < h as f32 {
                    sum += value(x as i32, y as i32) as f32;
                }
                seen += 1.0;
            }
        }
        *cell = sum / seen;
        most = most.max(*cell);
    }
    let mean = cells.iter().sum::<f32>() / cells.len() as f32;
    cells.iter_mut().for_each(|c| *c = (*c - mean) / most);
    let length = cells.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
    cells.iter_mut().for_each(|c| *c /= length);
    cells
}

pub fn likeness(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() { 0.0 } else { a.iter().zip(b).map(|(x, y)| x * y).sum() }
}

/// Signs the text reader skips when they stand alone, as on keys. Without the
/// letters that look like a digit.
const SIGNS: &str = "0123456789%ABCDEFGHJKLMNPQRSTUVWXYZ";

/// Every icon of the table as Windows draws it, in both of its icon fonts,
/// and the lone signs in its text fonts.
fn font() -> &'static [(Vec<f32>, f32, &'static str)] {
    static FONT: OnceLock<Vec<(Vec<f32>, f32, &'static str)>> = OnceLock::new();
    FONT.get_or_init(|| {
        let mut all = Vec::new();
        for face in ["Segoe MDL2 Assets", "Segoe Fluent Icons"] {
            for (code, name) in ICONS {
                let Some((pixels, size)) = screen::glyph(face, *code) else { continue };
                let value = |x: i32, y: i32| pixels[(y * size + x) as usize];
                let Some((x, y, w, h)) = tight(&pixels, size as usize, (0, 0, size, size)) else { continue };
                all.push((look_of(w, h, |a, b| value(x + a, y + b)), w as f32 / h as f32, *name));
            }
        }
        for face in ["Segoe UI", "Segoe UI Semibold", "Arial"] {
            for (at, sign) in SIGNS.char_indices() {
                let Some((pixels, size)) = screen::glyph(face, sign as u32) else { continue };
                let Some((x, y, w, h)) = tight(&pixels, size as usize, (0, 0, size, size)) else { continue };
                let look = look_of(w, h, |a, b| pixels[((y + b) * size + x + a) as usize]);
                all.push((look, w as f32 / h as f32, &SIGNS[at..at + 1]));
            }
        }
        all
    })
}

/// What Windows' icon font calls something that looks like this.
fn known(look: &[f32], shape: f32) -> Option<&'static str> {
    let mut best = (0f32, "");
    let mut next = 0f32;
    for (other, its, name) in font() {
        if !(0.72..1.4).contains(&(shape / its)) {
            continue;
        }
        let alike = likeness(look, other);
        if alike > best.0 {
            if best.1 != *name {
                next = best.0;
            }
            best = (alike, name);
        } else if *name != best.1 && alike > next {
            next = alike;
        }
    }
    (best.0 >= ALIKE && best.0 - next >= LEAD).then_some(best.1)
}

// ---- All together ----

/// What OCR makes of an icon: a lone letter or a sign. Digits are kept, they
/// are on keys.
fn is_word(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphanumeric()).count();
    letters >= 2 || text.chars().any(|c| c.is_ascii_digit()) || text.chars().any(|c| c as u32 > 0x2E80)
}

/// Words that stand together, as one name with one place. A menu bar is one
/// line to the reader but several things to press.
fn phrases(lines: Vec<Vec<(String, Area)>>) -> Vec<(String, Area)> {
    let mut all: Vec<(String, Area)> = Vec::new();
    for line in lines {
        let mut open: Option<(String, Area)> = None;
        for (word, area) in line {
            match open.as_mut() {
                Some((text, so_far)) if area.0 - (so_far.0 + so_far.2) < (so_far.3.max(area.3) * 4 / 5).max(6) => {
                    let (right, bottom) = ((so_far.0 + so_far.2).max(area.0 + area.2), (so_far.1 + so_far.3).max(area.1 + area.3));
                    let top = so_far.1.min(area.1);
                    *so_far = (so_far.0, top, right - so_far.0, bottom - top);
                    *text += " ";
                    *text += &word;
                }
                _ => {
                    all.extend(open.take());
                    open = Some((word, area));
                }
            }
        }
        all.extend(open);
    }
    // A magnifying glass before the word is read as a letter.
    for (text, _) in &mut all {
        if let Some(rest) = ["Q ", "O ", "P ", "p ", "A "].iter().find_map(|sign| text.strip_prefix(sign)).filter(|rest| rest.to_lowercase().starts_with("search")) {
            *text = rest.to_string();
        }
    }
    // Three letters do not fit in a square: that was an icon.
    all.retain(|(text, (_, _, w, h))| is_word(text) && *w as f32 > *h as f32 * 0.4 * text.chars().count().min(6) as f32);
    all
}

/// Reads again what looks like text but was not read, larger and on its own
/// ground. All in one picture, as each reading takes a moment.
fn read_again(frame: &Frame, missed: &[Area]) -> Vec<Option<(String, Area)>> {
    const SCALE: i32 = 2;
    const ROOM: i32 = 10;
    // The reader passes over a short word by itself, but not over a line of it.
    let copies = |a: &Area| if a.2 <= 110 { 3 } else { 1 };
    let pitch = |a: &Area| a.2 * SCALE + ROOM;
    let wide = missed.iter().map(|a| pitch(a) * copies(a)).max().unwrap_or(0) + 4 * ROOM;
    let rows: Vec<i32> = missed.iter().scan(ROOM, |y, a| {
        let top = *y;
        *y += a.3 * SCALE + 3 * ROOM;
        Some(top)
    }).collect();
    let high = rows.last().map_or(0, |y| y + missed[missed.len() - 1].3 * SCALE + 3 * ROOM);
    let mut none = vec![None; missed.len()];
    if missed.is_empty() || high > 8_000 {
        return none;
    }
    let pixel = |x: i32, y: i32| {
        let (x, y) = (x.clamp(0, frame.width as i32 - 1), y.clamp(0, frame.height as i32 - 1));
        let at = ((y * frame.width as i32 + x) * 4) as usize;
        [frame.bgra[at], frame.bgra[at + 1], frame.bgra[at + 2], 255]
    };
    let mut bgra = vec![0u8; (wide * high * 4) as usize];
    for (area, top) in missed.iter().zip(&rows) {
        let ground = pixel(area.0 - 2, area.1 - 2);
        for y in top - ROOM..top + area.3 * SCALE + 2 * ROOM {
            for x in 0..wide {
                let along = x - 2 * ROOM;
                let along = if (0..pitch(area) * copies(area)).contains(&along) { along % pitch(area) } else { along };
                let (a, b) = (along.div_euclid(SCALE), (y - top).div_euclid(SCALE));
                let within = a >= -1 && b >= -1 && a <= area.2 && b <= area.3;
                let at = ((y * wide + x) * 4) as usize;
                bgra[at..at + 4].copy_from_slice(&if within { pixel(area.0 + a, area.1 + b) } else { ground });
            }
        }
    }
    let large = Frame { width: wide as u32, height: high as u32, bgra };
    let mut lines = crate::screencheck::read_places(&large).unwrap_or_default();
    for line in &mut lines {
        // Only the first copy.
        line.retain(|(_, (x, y, w, h))| {
            let row = rows.iter().zip(missed).find(|(top, a)| (**top..**top + a.3 * SCALE).contains(&(y + h / 2)));
            row.is_some_and(|(_, a)| x + w / 2 < 2 * ROOM + pitch(a))
        });
    }
    lines.retain(|line| !line.is_empty());
    for (text, (x, y, w, h)) in phrases(lines) {
        let middle = y + h / 2;
        let Some(n) = rows.iter().zip(missed).position(|(top, a)| (*top..top + a.3 * SCALE).contains(&middle)) else { continue };
        let (area, top) = (missed[n], rows[n]);
        let place = (area.0 + (x - 2 * ROOM) / SCALE, area.1 + (y - top) / SCALE, w / SCALE, h / SCALE);
        // Text fills most of the height; a letter seen in a drawing does not.
        if place.3 * 10 >= area.3 * 4 && none[n].is_none() {
            none[n] = Some((text, place));
        }
    }
    none
}

/// A part of a picture, `scale` times as large and smooth.
fn enlarged(frame: &Frame, (left, top, w, h): Area, scale: i32) -> Frame {
    let (width, height) = ((w * scale) as usize, (h * scale) as usize);
    let at = |x: i32, y: i32| ((y.clamp(0, frame.height as i32 - 1) * frame.width as i32 + x.clamp(0, frame.width as i32 - 1)) * 4) as usize;
    let mut bgra = Vec::with_capacity(width * height * 4);
    for y in 0..h * scale {
        for x in 0..w * scale {
            let (a, b, right, down) = (left + x / scale, top + y / scale, x % scale, y % scale);
            let corners = [(at(a, b), (scale - right) * (scale - down)), (at(a + 1, b), right * (scale - down)), (at(a, b + 1), (scale - right) * down), (at(a + 1, b + 1), right * down)];
            bgra.extend((0..3).map(|c| (corners.iter().map(|(at, part)| i32::from(frame.bgra[at + c]) * part).sum::<i32>() / (scale * scale)) as u8));
            bgra.push(255);
        }
    }
    Frame { width: width as u32, height: height as u32, bgra }
}

/// The text of a picture read at twice its size. This finds the small print
/// the first reading leaves out, but takes longer.
fn closely(frame: &Frame) -> Vec<Thing> {
    const SCALE: i32 = 2;
    /// So that a line on the cut is whole in one of the parts.
    const SHARED: i32 = 40;
    let (width, half) = (frame.width as i32, frame.height as i32 / 2);
    let part = |top: i32, high: i32| -> Vec<Thing> {
        let large = enlarged(frame, (0, top, width, high), SCALE);
        phrases(crate::screencheck::read_places(&large).unwrap_or_default())
            .into_iter()
            .map(|(name, (x, y, w, h))| Thing { kind: Kind::Text, name, area: (x / SCALE, y / SCALE + top, w / SCALE, h / SCALE), look: Vec::new() })
            .collect()
    };
    std::thread::scope(|s| {
        let above = s.spawn(|| part(0, (half + SHARED).min(frame.height as i32)));
        let mut all = part(half, frame.height as i32 - half);
        all.extend(above.join().unwrap_or_default());
        all
    })
}

/// The small print in a picture taken before, by its place on the screen.
pub async fn see_closely(shot: &Shot) -> Vec<Thing> {
    let shot = shot.clone();
    tokio::task::spawn_blocking(move || {
        let mut things = closely(&shot.frame);
        things.iter_mut().for_each(|t| (t.area.0, t.area.1) = (t.area.0 + shot.corner.0, t.area.1 + shot.corner.1));
        things
    })
    .await
    .unwrap_or_default()
}

/// The texts around a point, read enlarged: what the first reading misses.
pub async fn see_near(shot: &Shot, (x, y): (i32, i32), (w, h): (i32, i32)) -> Vec<Thing> {
    const SCALE: i32 = 3;
    let shot = shot.clone();
    tokio::task::spawn_blocking(move || {
        let (width, height) = (shot.frame.width as i32, shot.frame.height as i32);
        let (w, h) = (w.min(width), h.min(height));
        let left = (x - shot.corner.0 - w / 2).clamp(0, width - w);
        let top = (y - shot.corner.1 - h / 2).clamp(0, height - h);
        let large = enlarged(&shot.frame, (left, top, w, h), SCALE);
        phrases(crate::screencheck::read_places(&large).unwrap_or_default())
            .into_iter()
            .map(|(name, (a, b, c, d))| Thing { kind: Kind::Text, name, area: (a / SCALE + left + shot.corner.0, b / SCALE + top + shot.corner.1, c / SCALE, d / SCALE), look: Vec::new() })
            .collect()
    })
    .await
    .unwrap_or_default()
}

/// The lines that can be read in a picture, on the screen.
pub async fn lines(shot: &Shot) -> Vec<(String, Area)> {
    let shot = shot.clone();
    tokio::task::spawn_blocking(move || {
        let read = phrases(crate::screencheck::read_places(&shot.frame).unwrap_or_default());
        read.into_iter().map(|(text, (x, y, w, h))| (text, (x + shot.corner.0, y + shot.corner.1, w, h))).collect()
    })
    .await
    .unwrap_or_default()
}

/// What is written in a part of the screen, such as a box.
pub async fn read_in(shot: &Shot, (x, y, w, h): Area) -> String {
    let shot = shot.clone();
    tokio::task::spawn_blocking(move || {
        let area = (x - shot.corner.0, y - shot.corner.1, w, h);
        read_again(&shot.frame, &[area]).into_iter().flatten().map(|(text, _)| text).collect::<Vec<_>>().join(" ")
    })
    .await
    .unwrap_or_default()
}

/// Two texts in one row with hardly a gap that belong together or not: the
/// box around both, if it is worth reading again.
fn torn(a: Area, b: Area) -> Option<Area> {
    let gap = b.0 - (a.0 + a.2);
    let (top, bottom) = (a.1.min(b.1), (a.1 + a.3).max(b.1 + b.3));
    let level = (a.1 + a.3 / 2 - b.1 - b.3 / 2).abs() * 2 < a.3.max(b.3);
    (level && gap >= -2 && gap * 5 < a.3.max(b.3) * 8).then_some((a.0, top, b.0 + b.2 - a.0, bottom - top))
}

/// Mends words that were read in pieces ("Hi", "h Scores") by reading the
/// place of the pieces once more, larger. Two things side by side stay two.
fn whole(frame: &Frame, mut texts: Vec<(String, Area)>) -> Vec<(String, Area)> {
    texts.sort_by_key(|(_, a)| a.0);
    let mut pairs: Vec<(usize, usize, Area)> = Vec::new();
    for (n, (_, a)) in texts.iter().enumerate() {
        if let Some((m, area)) = texts.iter().enumerate().skip(n + 1).find_map(|(m, (_, b))| Some((m, torn(*a, *b)?))) {
            pairs.push((n, m, area));
        }
    }
    pairs.truncate(30);
    let again = read_again(frame, &pairs.iter().map(|p| p.2).collect::<Vec<_>>());
    let mut gone = vec![false; texts.len()];
    for ((n, m, area), read) in pairs.into_iter().zip(again) {
        let Some((text, at)) = read else { continue };
        if !gone[n] && !gone[m] && at.2 * 100 >= area.2 * 88 {
            texts[m] = (text, area);
            gone[n] = true;
        }
    }
    let mut gone = gone.into_iter();
    texts.retain(|_| !gone.next().unwrap_or(false));
    texts
}

/// Everything in a picture: the text and the icons, each with its place.
pub fn find(frame: &Frame) -> Result<Vec<Thing>, String> {
    let width = frame.width as usize;
    if width < 40 || frame.height < 40 {
        return Err("the picture is too small".into());
    }
    let gray = gray(frame);
    let (texts, mut found, words) = std::thread::scope(|s| {
        let shapes = s.spawn(|| shapes(&gray, width));
        let words = s.spawn(|| words(&gray, width));
        let texts = crate::screencheck::read_places(frame);
        (texts, shapes.join().expect("finding shapes"), words.join().expect("finding words"))
    });
    let mut texts = whole(frame, phrases(texts?));
    found.retain(|(area, _)| !texts.iter().any(|(_, t)| inside(*area, *t) > 0.3 || inside(*t, *area) > 0.6));
    let mut missed: Vec<Area> = found.iter().map(|(area, _)| *area).filter(|(_, _, w, h)| *w * 10 > *h * 13 && (12..60).contains(h)).take(40).collect();
    // The reader skips a short word by itself, and one on a button with a
    // frame ("Edit") is no shape of its own.
    let new = |word: &Area| !texts.iter().any(|(_, t)| inside(*word, *t) > 0.2 || inside(*t, *word) > 0.5) && !missed.iter().any(|m| inside(*m, *word) > 0.5 || inside(*word, *m) > 0.5);
    let within: Vec<Area> = words.into_iter().filter(new).take(40).collect();
    // The reader needs a little room around a word.
    let (right, bottom) = (frame.width as i32, frame.height as i32);
    missed.extend(within.into_iter().map(|(x, y, w, h)| {
        let (left, top) = ((x - 7).max(0), (y - 4).max(0));
        (left, top, (x + w + 7).min(right) - left, (y + h + 4).min(bottom) - top)
    }));
    texts.extend(read_again(frame, &missed).into_iter().flatten());
    let mut icons: Vec<Thing> = found
        .into_iter()
        .filter(|(area, _)| !texts.iter().any(|(_, t)| inside(*area, *t) > 0.3 || inside(*t, *area) > 0.6))
        .map(|(area, drawn)| {
            let (_, _, w, h) = area;
            let look = look_of(w, h, |a, b| drawn[(b * w + a) as usize]);
            // One line; three dots are as long but full of gaps.
            let line = w > h * 4 && drawn.iter().filter(|v| **v >= CONTRAST).count() as i32 * 10 > w * h * 7;
            let name = if line { Some("minimize") } else { known(&look, w as f32 / h as f32) };
            let name = name.unwrap_or_default().to_string();
            let kind = if name.len() == 1 { Kind::Text } else { Kind::Icon };
            Thing { kind, name, area, look }
        })
        .collect();
    // A photo is full of shapes. The named ones are sure to be something.
    icons.sort_by_key(|i| i.name.is_empty());
    icons.truncate(MAX_ICONS);
    let fits = |(x, y, w, h): Area| x >= 0 && y >= 0 && w > 0 && h > 0 && x + w <= frame.width as i32 && y + h <= frame.height as i32;
    let mut all: Vec<Thing> = texts
        .into_iter()
        .map(|(name, area)| {
            // By itself a digit or two is mostly skipped by the reader, so its
            // shape is kept to find it again before a click.
            let drawn = (name.chars().count() <= 2 && fits(area)).then(|| ink(&gray, width, area)).flatten();
            let look = drawn.map(|((_, _, w, h), drawn)| look_of(w, h, |a, b| drawn[(b * w + a) as usize])).unwrap_or_default();
            // The magnifier of a search box is read as a letter.
            let name = name.strip_prefix("Q ").filter(|rest| rest.to_lowercase().starts_with("sear")).map(String::from).unwrap_or(name);
            Thing { kind: Kind::Text, name, area, look }
        })
        .collect();
    all.extend(icons);
    // In reading order, rows of about a line's height.
    all.sort_by_key(|t| (t.middle().1 / 24, t.area.0));
    Ok(all)
}

/// A letter may be misread, but NAD-500 is never NAD-540.
pub fn same_digits(a: &str, b: &str) -> bool {
    a.chars().filter(char::is_ascii_digit).eq(b.chars().filter(char::is_ascii_digit))
}

/// Whether this has the size and shape of an icon to press.
pub fn like_icon((_, _, w, h): Area) -> bool {
    (12..=64).contains(&w) && (12..=64).contains(&h) && w * 2 >= h && h * 2 >= w
}

/// An even box with an edge on all four sides, tall enough to write in.
fn box_at(frame: &Frame, (x, y): (i32, i32)) -> Option<Area> {
    const HIGHEST: i32 = 420;
    let (width, height) = (frame.width as i32, frame.height as i32);
    let pixel = |x: i32, y: i32| {
        let at = ((y * width + x) * 4) as usize;
        [frame.bgra[at], frame.bgra[at + 1], frame.bgra[at + 2]]
    };
    if x < 1 || y < 1 || x >= width - 1 || y >= height - 1 {
        return None;
    }
    let ground = pixel(x, y);
    let even = |x: i32, y: i32| pixel(x, y).iter().zip(ground).all(|(a, b)| a.abs_diff(b) <= 7);
    // None if there is no edge before the end of the picture.
    let up = (1..=y.min(HIGHEST)).find(|n| !even(x, y - n))?;
    let down = (1..(height - y).min(HIGHEST)).find(|n| !even(x, y + n))?;
    let (top, bottom) = (y - up + 1, y + down - 1);
    if !(18..=HIGHEST).contains(&(bottom - top + 1)) {
        return None;
    }
    // Along the top, where no text is in the way. Corners may be round.
    let row = top + 2;
    let left = x - (1..=x).find(|n| !even(x - n, row))? + 1;
    let right = x + (1..width - x).find(|n| !even(x + n, row))? - 1;
    let low = bottom - 2;
    let whole = (left + 4..right - 4).step_by(3).all(|x| even(x, row) && even(x, low));
    // A real edge all along; gaps between texts have none.
    let edge = |mut spots: Vec<(i32, i32)>| {
        let all = spots.len();
        spots.retain(|&(x, y)| !even(x, y));
        all > 0 && spots.len() * 100 >= all * 92
    };
    let framed = edge((left + 8..right - 8).map(|x| (x, top - 1)).collect()) && edge((left + 8..right - 8).map(|x| (x, bottom + 1)).collect())
        && edge((top + 5..bottom - 5).map(|y| (left - 1, y)).collect()) && edge((top + 5..bottom - 5).map(|y| (right + 1, y)).collect());
    (right - left >= 70 && right - left > bottom - top && whole && framed).then_some((left, top, right - left + 1, bottom - top + 1))
}

/// The box to write in around a text that stands in it as a hint: there is
/// empty room to its right, while a button has its name in the middle, and a
/// line around it, while the band behind a heading has none.
fn hint_box(frame: &Frame, (x, y, w, h): Area) -> Option<Area> {
    let pixel = |x: i32, y: i32| {
        let at = ((y.clamp(0, frame.height as i32 - 1) * frame.width as i32 + x.clamp(0, frame.width as i32 - 1)) * 4) as usize;
        [frame.bgra[at], frame.bgra[at + 1], frame.bgra[at + 2]]
    };
    let same = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 7);
    let middle = y + h / 2;
    [x - 4, x + w + 6].into_iter().find_map(|a| {
        let found = box_at(frame, (a, middle)).filter(|b| b.0 <= x && b.0 + b.2 > x + w + 20 && b.3 <= (h * 4).max(64))?;
        let ground = pixel(a, middle);
        let empty = (x + w + 8..found.0 + found.2 - 64).all(|a| same(pixel(a, middle), ground));
        let line = !same(pixel(found.0 - 1, middle), pixel(found.0 - 5, middle)) || !same(pixel(found.0 - 2, middle), pixel(found.0 - 5, middle));
        (empty && line).then_some(found)
    })
}

fn field_by(frame: &Frame, (x, y, w, h): Area) -> Option<Area> {
    let middle = y + h / 2;
    if let Some(found) = hint_box(frame, (x, y, w, h)) {
        return Some(found);
    }
    let beside = (x + w + 6..(x + w + 420).min(frame.width as i32)).step_by(4).find_map(|a| box_at(frame, (a, middle)).filter(|b| b.0 > x + w - h / 2));
    let below = || (y + h + 4..(y + h + 110).min(frame.height as i32)).step_by(3).find_map(|b| box_at(frame, (x + 6, b)).filter(|b| b.1 > y + h));
    beside.or_else(below)
}

/// A picture of a window, and where on the screen its corner was.
#[derive(Clone)]
pub struct Shot {
    frame: Arc<Frame>,
    corner: (i32, i32),
}

impl Shot {
    #[cfg(test)]
    pub fn of(frame: Frame) -> Self {
        Self { frame: Arc::new(frame), corner: (0, 0) }
    }

    fn take(window: &str) -> Option<Self> {
        let (frame, corner) = screen::window(window).ok()?;
        Some(Self { frame: Arc::new(frame), corner })
    }

    /// Where on the screen this is.
    pub fn area(&self) -> Area {
        (self.corner.0, self.corner.1, self.frame.width as i32, self.frame.height as i32)
    }

    pub fn whole_area(window: &Shot, bar: Option<&Shot>) -> Area {
        let (x, y, w, h) = window.area();
        let Some((a, b, c, d)) = bar.map(Shot::area) else { return (x, y, w, h) };
        let (left, top) = (x.min(a), y.min(b));
        (left, top, (x + w).max(a + c) - left, (y + h).max(b + d) - top)
    }

    /// The window and the taskbar in one picture, each in its place. What else
    /// is on the screen is left grey.
    pub fn whole(window: &Shot, bar: Option<&Shot>) -> Shot {
        let (left, top, w, h) = Self::whole_area(window, bar);
        let row = w as usize * 4;
        let mut bgra = vec![128u8; row * h as usize];
        for shot in [Some(window), bar].into_iter().flatten() {
            let (x, y, wide, _) = shot.area();
            let (x, y) = ((x - left) as usize * 4, (y - top) as usize);
            for (n, line) in shot.frame.bgra.chunks_exact(wide as usize * 4).enumerate() {
                bgra[(y + n) * row + x..][..line.len()].copy_from_slice(line);
            }
        }
        Shot { frame: Arc::new(Frame { width: w as u32, height: h as u32, bgra }), corner: (left, top) }
    }

    /// Whether nothing is drawn at a point of the screen.
    pub fn is_blank(&self, (x, y): (i32, i32)) -> bool {
        let (x, y) = (x - self.corner.0, y - self.corner.1);
        let (w, h) = (self.frame.width as i32, self.frame.height as i32);
        let pixel = |x: i32, y: i32| &self.frame.bgra[((y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) * 4) as usize..][..3];
        let ground = pixel(x, y);
        (-14..=14).all(|b| (-20..=20).all(|a| pixel(x + a, y + b).iter().zip(ground).all(|(a, b)| a.abs_diff(*b) <= 12)))
    }

    /// Sharp enough to point into it exactly, and small: on a slow line sending
    /// it takes longer than the answer. With 1440 the models hit as many places
    /// as with 1920 (`brain::tests::live_points`) at half the size.
    pub fn jpeg(&self) -> Result<Vec<u8>, String> {
        crate::vision::jpeg(&self.frame, 1440, 62)
    }

    /// The place around a point before and now, side by side in full size. None
    /// if the window was moved in between.
    pub fn before_and_now(&self, now: &Shot, (x, y): (i32, i32)) -> Option<Vec<u8>> {
        const GAP: i32 = 12;
        let (_, _, wide, high) = self.area();
        if self.area() != now.area() {
            return None;
        }
        let (w, h) = (wide.min(380), high.min(170));
        let left = (x - self.corner.0 - w / 2).clamp(0, wide - w);
        let top = (y - self.corner.1 - h / 2).clamp(0, high - h);
        let all = (w * 2 + GAP) as usize * 4;
        let mut bgra = vec![255u8; all * h as usize];
        for (n, shot) in [self, now].into_iter().enumerate() {
            for row in 0..h {
                let from = ((top + row) * wide + left) as usize * 4;
                let to = row as usize * all + n * (w + GAP) as usize * 4;
                bgra[to..to + w as usize * 4].copy_from_slice(&shot.frame.bgra[from..from + w as usize * 4]);
            }
        }
        let both = Frame { width: (w * 2 + GAP) as u32, height: h as u32, bgra };
        crate::vision::jpeg(&both, 1600, 72).ok()
    }

    /// The box to write in at a point of the screen, if there is one.
    pub fn box_around(&self, (x, y): (i32, i32)) -> Option<Area> {
        let (a, b, w, h) = box_at(&self.frame, (x - self.corner.0, y - self.corner.1))?;
        Some((a + self.corner.0, b + self.corner.1, w, h))
    }

    /// An icon as a small JPEG picture, large enough for a model to see.
    pub fn picture(&self, (x, y, w, h): Area) -> Option<Vec<u8>> {
        let side = w.max(h) + 8;
        let (left, top) = (x - self.corner.0 - (side - w) / 2, y - self.corner.1 - (side - h) / 2);
        crate::vision::encode(&enlarged(&self.frame, (left, top, side, side), (112 / side).max(1)), None).ok().map(|(jpeg, _)| jpeg)
    }

    /// The box to write in that belongs to a text: around it, to the right of
    /// it or below it. On the screen.
    pub fn field(&self, (x, y, w, h): Area) -> Option<Area> {
        let (x, y) = (x - self.corner.0, y - self.corner.1);
        let (a, b, w, h) = field_by(&self.frame, (x, y, w, h))?;
        Some((a + self.corner.0, b + self.corner.1, w, h))
    }

    /// Whether something else is to be seen in an area of the screen, its edge
    /// left out: that lights up when a box is clicked.
    pub fn differs_in(&self, other: &Shot, (x, y, w, h): Area) -> bool {
        let pixel = |shot: &Shot, x: i32, y: i32| {
            let (x, y) = (x - shot.corner.0, y - shot.corner.1);
            (x >= 0 && y >= 0 && x < shot.frame.width as i32 && y < shot.frame.height as i32).then(|| {
                let at = ((y * shot.frame.width as i32 + x) * 4) as usize;
                [shot.frame.bgra[at], shot.frame.bgra[at + 1], shot.frame.bgra[at + 2]]
            })
        };
        // More than a caret, which is a line or two wide.
        let columns = (x + 4..x + w - 4).filter(|&a| (y + 4..y + h - 4).any(|b| match (pixel(self, a, b), pixel(other, a, b)) {
            (Some(a), Some(b)) => a.iter().zip(b).any(|(a, b)| a.abs_diff(b) > 40),
            _ => false,
        })).count();
        columns > 4
    }

    /// The dialog that opened on top of a page: the page is the same as in the
    /// other picture, only darker, and what does not fit that is the dialog.
    /// `top` is where the page begins. On the screen.
    pub fn dialog_over(&self, page: &Shot, top: i32) -> Option<Area> {
        const STEP: usize = 8;
        if self.corner != page.corner || (self.frame.width, self.frame.height) != (page.frame.width, page.frame.height) {
            return None;
        }
        let (width, height) = (self.frame.width as usize, self.frame.height as usize);
        let light = |shot: &Shot, x: usize, y: usize| {
            let at = (y * width + x) * 4;
            shot.frame.bgra[at..at + 3].iter().map(|c| f32::from(*c)).sum::<f32>() / 3.0
        };
        let from = (top - self.corner.1).max(0) as usize;
        // What is dark already tells nothing.
        let spots: Vec<(usize, usize, f32)> = (from..height).step_by(STEP).flat_map(|y| (0..width).step_by(STEP).map(move |x| (x, y)))
            .filter_map(|(x, y)| Some((x, y, light(page, x, y))).filter(|s| s.2 > 60.0).map(|(x, y, was)| (x, y, light(self, x, y) / was))).collect();
        let mut darker: Vec<f32> = spots.iter().map(|s| s.2).filter(|r| (0.05..0.85).contains(r)).collect();
        if spots.len() < 400 || darker.len() * 4 < spots.len() {
            return None;
        }
        darker.sort_by(f32::total_cmp);
        let veil = darker[darker.len() / 2];
        let fits = |r: f32| (r - veil).abs() <= 0.07;
        let same = spots.iter().filter(|s| fits(s.2)).count();
        // Another page would not be darker by the same everywhere.
        if same * 100 < spots.len() * 25 || same * 100 < darker.len() * 60 {
            return None;
        }
        // Lines with enough of it, so that a letter or two do not count.
        let range = |along: fn(&(usize, usize, f32)) -> usize, end: usize| {
            let mut counts = vec![0usize; end / STEP + 1];
            spots.iter().filter(|s| !fits(s.2)).for_each(|s| counts[along(s) / STEP] += 1);
            let enough = counts.iter().max()? / 3;
            let first = counts.iter().position(|c| *c > enough.max(3))?;
            let last = counts.iter().rposition(|c| *c > enough.max(3))?;
            Some(((first * STEP) as i32, (last * STEP + STEP) as i32))
        };
        let ((left, right), (up, down)) = (range(|s| s.0, width)?, range(|s| s.1, height)?);
        // Around it all is veiled, and in it nearly nothing.
        let within = |s: &&(usize, usize, f32)| (left..right).contains(&(s.0 as i32)) && (up..down).contains(&(s.1 as i32));
        let (inside, veiled) = spots.iter().filter(within).fold((0, 0), |(n, v), s| (n + 1, v + usize::from(fits(s.2))));
        let outside = spots.len() - inside;
        if veiled * 10 > inside * 4 || (same - veiled) * 100 < outside * 85 {
            return None;
        }
        let (w, h) = (right - left, down - up);
        let whole = (width * (height - from)) as i32;
        // The title of a dialog can be as dark as the page behind it.
        let up = (up - 70).max(from as i32);
        (w >= 160 && h >= 80 && w * h * 100 < whole * 85).then_some((left - 10 + self.corner.0, up + self.corner.1, w + 20, down - up + 10))
    }

    /// The box to write in that a text stands in, on the screen.
    pub fn hint_box(&self, (x, y, w, h): Area) -> Option<Area> {
        let (a, b, wide, high) = hint_box(&self.frame, (x - self.corner.0, y - self.corner.1, w, h))?;
        let a = a + self.corner.0;
        let (before, after) = (x - a, a + wide - x - w);
        (wide >= 120 && after > before * 2 + 20).then_some((a, b + self.corner.1, wide, high))
    }

    /// Whether a small box around a point on the screen looks as it does in
    /// the other picture.
    fn same_at(&self, other: &Shot, (x, y): (i32, i32)) -> bool {
        let pixel = |shot: &Shot, x: i32, y: i32| {
            let (x, y) = (x - shot.corner.0, y - shot.corner.1);
            (x >= 0 && y >= 0 && x < shot.frame.width as i32 && y < shot.frame.height as i32).then(|| {
                let at = ((y * shot.frame.width as i32 + x) * 4) as usize;
                [shot.frame.bgra[at], shot.frame.bgra[at + 1], shot.frame.bgra[at + 2]]
            })
        };
        let (mut seen, mut changed) = (0, 0);
        for (dx, dy) in (-22..=22).step_by(2).flat_map(|a| (-11..=11).step_by(2).map(move |b| (a, b))) {
            let (Some(a), Some(b)) = (pixel(self, x + dx, y + dy), pixel(other, x + dx, y + dy)) else { continue };
            seen += 1;
            changed += i32::from(a.iter().zip(b).any(|(a, b)| a.abs_diff(b) > 40));
        }
        seen > 40 && changed * 20 <= seen
    }

    /// Whether the place around a point and all of `area` look as in the other
    /// picture.
    pub fn same_in(&self, other: &Shot, at: (i32, i32), area: Option<Area>) -> bool {
        let within = |(x, y, w, h): Area, shot: &Shot| {
            let (l, t, wide, high) = shot.area();
            x >= l && y >= t && x + w <= l + wide && y + h <= t + high
        };
        self.same_at(other, at) && area.is_none_or(|a| within(a, self) && within(a, other) && !self.differs_in(other, a))
    }

    /// How many of a grid of pixels differ, in thousandths.
    pub fn differs(&self, other: &Shot) -> usize {
        self.differs_beyond(other, None)
    }

    /// Whether every pixel is as it was.
    fn same_as(&self, other: &Shot) -> bool {
        self.corner == other.corner && self.frame.width == other.frame.width && self.frame.bgra == other.frame.bgra
    }

    /// The same without what is around `area` (on the screen): the button that
    /// lights up there, its tip, and the address a browser shows in the corner.
    pub fn differs_beyond(&self, other: &Shot, area: Option<Area>) -> usize {
        if (self.frame.width, self.frame.height, self.corner) != (other.frame.width, other.frame.height, other.corner) {
            return 1000;
        }
        let width = self.frame.width as usize;
        let beyond = |at: usize| {
            let Some((x, y, w, h)) = area else { return true };
            let (across, down) = ((at % width) as i32, (at / width) as i32);
            let (left, top) = (x - self.corner.0, y - self.corner.1);
            let near = across >= left - 250 && across < left + w + 250 && down >= top - 26 && down < top + h + 52;
            !near && down < self.frame.height as i32 - 34
        };
        let grid = |f: &Frame| f.bgra.as_chunks::<4>().0.iter().enumerate().step_by(37).filter(|(at, _)| beyond(*at)).map(|(_, p)| *p).collect::<Vec<_>>();
        let (a, b) = (grid(&self.frame), grid(&other.frame));
        a.iter().zip(&b).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 24)).count() * 1000 / a.len().max(1)
    }
}

/// Waits until a window has stopped changing, but no longer than `most`: a
/// video never stops. Much shorter than a fixed wait, and longer when needed.
pub async fn settle(window: &str, most: Duration) {
    let id = window.to_string();
    let _ = tokio::task::spawn_blocking(move || {
        let start = Instant::now();
        // An app needs a moment to answer a click at all.
        std::thread::sleep(Duration::from_millis(90));
        let mut last = Shot::take(&id);
        while start.elapsed() < most {
            std::thread::sleep(Duration::from_millis(70));
            let now = Shot::take(&id);
            match (&last, &now) {
                (Some(a), Some(b)) if a.differs(b) <= 1 => return,
                // Closed or minimized: nothing more to wait for.
                (_, None) => return,
                _ => last = now,
            }
        }
    })
    .await;
}

/// A picture of a window as it is now, to compare with later.
pub async fn picture(window: &str) -> Option<Shot> {
    let id = window.to_string();
    tokio::task::spawn_blocking(move || Shot::take(&id)).await.ok()?
}

/// What came after a click or a key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    /// Nothing at all changed: it may not have arrived.
    Nothing,
    /// Only what was clicked looks different: a box ticked, a button lit up.
    Near,
    Changed,
}

/// Waits until a window has answered: first that anything changes away from
/// what was clicked, then that it has been still for `still`. A button lights
/// up at once, while the page often stays the old one for half a second more.
pub async fn answered(window: &str, before: Shot, clicked: Option<Area>, first: Duration, still: Duration) -> Answer {
    const MOST: Duration = Duration::from_millis(3_500);
    let id = window.to_string();
    tokio::task::spawn_blocking(move || {
        let start = Instant::now();
        let mut last = loop {
            let Some(now) = Shot::take(&id) else { return Answer::Changed };
            // A little of it, such as the outline that leaves another button or
            // a clock, may come long before the answer itself.
            let changed = now.differs_beyond(&before, clicked);
            if changed > 40 || (changed > 1 && start.elapsed() >= first) {
                break now;
            }
            if start.elapsed() >= first {
                return if now.same_as(&before) { Answer::Nothing } else { Answer::Near };
            }
            std::thread::sleep(Duration::from_millis(40));
        };
        let mut since = Instant::now();
        while since.elapsed() < still && start.elapsed() < MOST {
            std::thread::sleep(Duration::from_millis(60));
            let Some(now) = Shot::take(&id) else { break };
            if now.differs(&last) > 1 {
                since = Instant::now();
            }
            last = now;
        }
        Answer::Changed
    })
    .await
    .unwrap_or(Answer::Changed)
}

/// Whether nothing has changed at a point since a picture was taken.
pub async fn unchanged(window: &str, before: &Shot, at: (i32, i32)) -> bool {
    let (id, before) = (window.to_string(), before.clone());
    tokio::task::spawn_blocking(move || Shot::take(&id).is_some_and(|now| now.same_at(&before, at))).await.unwrap_or(false)
}

/// Takes a picture of a window and finds what is in it. Places are on the
/// screen. The window may be covered by others, but not minimized.
pub async fn see(window: &str) -> Result<(Vec<Thing>, Shot), String> {
    let id = window.to_string();
    tokio::task::spawn_blocking(move || {
        let (frame, (left, top)) = screen::window(&id)?;
        let mut things = find(&frame)?;
        things.iter_mut().for_each(|t| (t.area.0, t.area.1) = (t.area.0 + left, t.area.1 + top));
        Ok((things, Shot { frame: Arc::new(frame), corner: (left, top) }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The buttons of a taskbar that are not among `known`: whatever has another
/// colour than the empty strip above it. In the picture.
fn buttons(frame: &Frame, known: &[Thing]) -> Vec<Thing> {
    let (width, height) = (frame.width as i32, frame.height as i32);
    let pixel = |x: i32, y: i32| &frame.bgra[((y * width + x) * 4) as usize..][..3];
    // Below is the dash of an open app.
    let (first, last) = (height / 10, height * 4 / 5);
    let drawn = |x: i32| {
        let empty = pixel(x, height / 16);
        let rows: Vec<i32> = (first..last).filter(|y| pixel(x, *y).iter().zip(empty).any(|(a, b)| a.abs_diff(*b) > 45)).collect();
        (rows.len() >= 2).then(|| (rows[0], rows[rows.len() - 1]))
    };
    let mut found: Vec<Area> = Vec::new();
    for x in 0..width {
        let Some((top, bottom)) = drawn(x) else { continue };
        match found.last_mut().filter(|(a, _, w, _)| x - (a + w) <= height / 12) {
            Some((a, b, w, h)) => {
                let end = (*b + *h).max(bottom + 1);
                (*b, *w) = ((*b).min(top), x + 1 - *a);
                *h = end - *b;
            }
            None => found.push((x, top, 1, bottom + 1 - top)),
        }
    }
    let gray = gray(frame);
    found.into_iter().filter(|area| like_icon(*area) && !known.iter().any(|t| inside(*area, t.area) > 0.2 || inside(t.area, *area) > 0.3)).filter_map(|area| {
        let ((x, y, w, h), drawn) = ink(&gray, width as usize, area)?;
        Some(Thing { kind: Kind::Icon, name: String::new(), area: (x, y, w, h), look: look_of(w, h, |a, b| drawn[(b * w + a) as usize]) })
    }).collect()
}

/// The rest of the screen a window is on: the Windows taskbar below it, with
/// its places on the screen. None if it is hidden.
pub async fn see_taskbar(window: &str) -> Option<(Vec<Thing>, Shot)> {
    let id = window.to_string();
    tokio::task::spawn_blocking(move || {
        crate::winctl::real_pixels();
        let area = crate::winctl::taskbar(&id)?;
        let frame = screen::part(area)?;
        let mut things = find(&frame).ok()?;
        things.extend(buttons(&frame, &things));
        things.sort_by_key(|t| t.area.0);
        things.iter_mut().for_each(|t| (t.area.0, t.area.1) = (t.area.0 + area.0, t.area.1 + area.1));
        Some((things, Shot { frame: Arc::new(frame), corner: (area.0, area.1) }))
    })
    .await
    .ok()?
}

/// Whether what was seen at this place is still there. In doubt it is not:
/// looking once more costs little, a wrong click may not.
pub async fn still_there(window: &str, seen: &Thing) -> bool {
    let id = window.to_string();
    still_in(move || screen::window(&id).ok(), seen).await
}

/// The same for something on the taskbar.
pub async fn still_on_taskbar(window: &str, seen: &Thing) -> bool {
    let id = window.to_string();
    still_in(move || crate::winctl::taskbar(&id).and_then(|area| Some((screen::part(area)?, (area.0, area.1)))), seen).await
}

async fn still_in(now: impl FnOnce() -> Option<(Frame, (i32, i32))> + Send + 'static, seen: &Thing) -> bool {
    let (area, look, name) = (seen.area, seen.look.clone(), seen.name.to_lowercase());
    tokio::task::spawn_blocking(move || {
        crate::winctl::real_pixels();
        let Some((frame, (left, top))) = now() else { return false };
        let room = 12;
        let (x, y) = ((area.0 - left - room).max(0), (area.1 - top - room).max(0));
        let (w, h) = ((area.2 + 2 * room).min(frame.width as i32 - x), (area.3 + 2 * room).min(frame.height as i32 - y));
        let whole = area.0 >= left && area.1 >= top && area.0 - left + area.2 <= frame.width as i32 && area.1 - top + area.3 <= frame.height as i32;
        if w < 8 || h < 8 || !whole {
            return false;
        }
        let near = (x as u32, y as u32, w as u32, h as u32);
        // A lone digit is known by its shape too; the text reader skips it.
        match look.is_empty() {
            true => {
                let same = |now: Result<Vec<String>, String>| {
                    let now = now.unwrap_or_default().join(" ").to_lowercase();
                    // Read alone a line may come out a little different.
                    let letters = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
                    let (now, name) = (letters(&now), letters(&name));
                    now.contains(&name) || (now.len() > 3 && name.contains(&now)) || (!now.is_empty() && same_digits(&now, &name) && crate::opener::distance(&now, &name) <= name.len() / 4)
                };
                // Small print can only be read when it is larger.
                same(crate::screencheck::read(&frame, Some(near))) || same(crate::screencheck::read(&enlarged(&frame, (x, y, w, h), 3), None))
                    || same(Ok(read_again(&frame, &[(area.0 - left - 5, area.1 - top - 3, area.2 + 10, area.3 + 6)]).into_iter().flatten().map(|(text, _)| text).collect()))
            }
            false => {
                let Some(((_, _, w, h), drawn)) = ink(&gray(&frame), frame.width as usize, (area.0 - left, area.1 - top, area.2, area.3)) else { return false };
                likeness(&look, &look_of(w, h, |a, b| drawn[(b * w + a) as usize])) > 0.6
            }
        }
    })
    .await
    .unwrap_or(false)
}

/// Icons whose names were read from their tips, by app. Kept in a file.
pub struct Names {
    file: PathBuf,
    all: Mutex<Vec<(String, String, Vec<f32>)>>,
}

impl Names {
    const MOST: usize = 1_500;

    pub fn new(file: PathBuf) -> Self {
        let read = || -> Option<Vec<(String, String, Vec<f32>)>> {
            let saved: Value = serde_json::from_slice(&std::fs::read(&file).ok()?).ok()?;
            let one = |v: &Value| {
                let look: Vec<f32> = v["look"].as_array()?.iter().filter_map(|n| Some(n.as_i64()? as f32 / 1000.0)).collect();
                Some((v["app"].as_str()?.to_string(), v["name"].as_str()?.to_string(), look))
            };
            Some(saved.as_array()?.iter().filter_map(one).collect())
        };
        let all = read().unwrap_or_default();
        Self { file, all: Mutex::new(all) }
    }

    /// Whether what is learned is kept for the next time.
    pub fn is_kept(&self) -> bool {
        !self.file.as_os_str().is_empty()
    }

    /// Names the icons seen before in this app. What its tip said is surer
    /// than a likeness to the font.
    pub fn fill(&self, app: &str, things: &mut [Thing]) {
        let all = self.all.lock().unwrap();
        for thing in things.iter_mut().filter(|t| t.kind == Kind::Icon) {
            let best = all.iter().filter(|(a, ..)| a == app).map(|(_, name, look)| (likeness(look, &thing.look), name));
            if let Some((_, name)) = best.filter(|(alike, _)| *alike >= SAME).max_by(|a, b| a.0.total_cmp(&b.0)) {
                thing.name = name.clone();
            }
        }
    }

    pub fn learn(&self, app: &str, name: &str, look: &[f32]) {
        let mut all = self.all.lock().unwrap();
        all.retain(|(a, _, other)| a != app || likeness(other, look) < SAME);
        if all.len() >= Self::MOST {
            all.remove(0);
        }
        all.push((app.to_string(), name.to_string(), look.to_vec()));
        let list: Vec<Value> = all
            .iter()
            .map(|(app, name, look)| json!({"app": app, "name": name, "look": look.iter().map(|n| (n * 1000.0).round() as i64).collect::<Vec<_>>()}))
            .collect();
        if let Err(e) = std::fs::write(&self.file, Value::Array(list).to_string()) {
            eprintln!("icon names could not be saved: {e}");
        }
    }
}

#[cfg(windows)]
mod screen {
    use crate::vision::Frame;
    use windows::{
        Win32::{
            Foundation::{COLORREF, HWND, LPARAM, RECT},
            Graphics::Gdi::{
                ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET,
                DIB_RGB_COLORS, DeleteDC, DeleteObject, GetTextFaceW, HDC, HGDIOBJ, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
                BitBlt, GetDC, ReleaseDC, SRCCOPY, TextOutW,
            },
            Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
            UI::{
                HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
                WindowsAndMessaging::{
                    EnumWindows, GWL_EXSTYLE, GetSystemMetrics, GetWindowLongW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
                    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
                },
            },
        },
        core::{BOOL, HSTRING},
    };

    /// Draws into a picture in memory. The rows come from the top down.
    fn drawn(width: i32, height: i32, draw: impl FnOnce(HDC) -> bool) -> Option<Vec<u8>> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let about = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &about, DIB_RGB_COLORS, &mut bits, None, 0);
            let mut out = None;
            if let Ok(bitmap) = bitmap {
                let old = SelectObject(dc, HGDIOBJ(bitmap.0));
                if draw(dc) && !bits.is_null() {
                    out = Some(std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize).to_vec());
                }
                SelectObject(dc, old);
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
            }
            let _ = DeleteDC(dc);
            out
        }
    }

    /// Also what is drawn by the graphics card.
    const FULL_CONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

    struct Search {
        main: HWND,
        process: u32,
        /// Those of the same program.
        found: Vec<(HWND, RECT)>,
        /// Those of other programs.
        others: Vec<(HWND, RECT)>,
    }

    /// Whether Windows hides a window that calls itself visible.
    fn is_cloaked(hwnd: HWND) -> bool {
        let mut cloaked = 0u32;
        let read = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4) };
        read.is_ok() && cloaked != 0
    }

    /// What can be seen of a window: without its unseen border, and only what
    /// is on the screen. Nothing else can be clicked.
    fn seen_of(hwnd: HWND, at: RECT) -> RECT {
        let mut seen = RECT::default();
        let read = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut seen).cast(), size_of::<RECT>() as u32) };
        if read.is_err() || seen.right <= seen.left {
            seen = at;
        }
        let (x, y, w, h) = unsafe {
            (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN))
        };
        RECT { left: seen.left.max(x), top: seen.top.max(y), right: seen.right.min(x + w), bottom: seen.bottom.min(y + h) }
    }

    /// The screen itself, pixel by pixel as the user sees it.
    fn copied(at: &RECT) -> Option<Vec<u8>> {
        let (width, height) = (at.right - at.left, at.bottom - at.top);
        drawn(width, height, |dc| unsafe {
            let screen = GetDC(None);
            let done = BitBlt(dc, 0, 0, width, height, Some(screen), at.left, at.top, SRCCOPY).is_ok();
            ReleaseDC(None, screen);
            done
        })
    }

    /// What lies over a window of another program: `None` if that is so much
    /// that the screen does not show the window. Ultron's own windows are to be
    /// looked through, the others hide what is below them.
    fn covers(others: &[(HWND, RECT)], at: &RECT) -> Option<Vec<(bool, RECT)>> {
        let mut all = Vec::new();
        for (hwnd, r) in others {
            let r = RECT { left: r.left.max(at.left), top: r.top.max(at.top), right: r.right.min(at.right), bottom: r.bottom.min(at.bottom) };
            if r.right - r.left < 12 || r.bottom - r.top < 12 {
                continue;
            }
            let style = unsafe { GetWindowLongW(*hwnd, GWL_EXSTYLE) } as u32;
            // The mouse goes through it, or it is not there at all.
            if style & WS_EX_TRANSPARENT.0 != 0 || is_cloaked(*hwnd) {
                continue;
            }
            let mut title = [0u16; 64];
            let length = unsafe { GetWindowTextW(*hwnd, &mut title) }.max(0) as usize;
            let own = String::from_utf16_lossy(&title[..length]).starts_with("Ultron");
            let size = |r: &RECT| i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
            if !own && (style & WS_EX_TOPMOST.0 == 0 || size(&r) * 10 > size(at) * 4) {
                return None;
            }
            all.push((own, r));
        }
        Some(all)
    }

    /// A part of a picture.
    fn cut(bgra: &[u8], from: &RECT, part: &RECT) -> Vec<u8> {
        let (row, w) = ((from.right - from.left) as usize * 4, (part.right - part.left) as usize * 4);
        let (x, y) = ((part.left - from.left) as usize * 4, (part.top - from.top) as usize);
        (0..(part.bottom - part.top) as usize).flat_map(|n| &bgra[(y + n) * row + x..][..w]).copied().collect()
    }

    /// Puts a picture into another one.
    fn put(into: &mut [u8], all: &RECT, picture: &[u8], at: &RECT) {
        let row = (all.right - all.left) as usize * 4;
        let (w, x, y) = ((at.right - at.left) as usize * 4, (at.left - all.left) as usize * 4, (at.top - all.top) as usize);
        for (n, line) in picture.chunks_exact(w).enumerate() {
            into[(y + n) * row + x..][..w].copy_from_slice(line);
        }
    }

    fn is_empty(bgra: &[u8], width: i32, height: i32) -> bool {
        let first = &bgra[(height / 2 * width * 4 + width * 2) as usize..][..3];
        bgra.as_chunks::<4>().0.iter().step_by(97).all(|p| p[..3] == *first)
    }

    unsafe extern "system" fn each(hwnd: HWND, search: LPARAM) -> BOOL {
        unsafe {
            let search = &mut *(search.0 as *mut Search);
            if hwnd == search.main {
                return BOOL(0); // From the top down: the rest is below it.
            }
            let (mut process, mut at) = (0, RECT::default());
            GetWindowThreadProcessId(hwnd, Some(&mut process));
            if process != search.process {
                if IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() && GetWindowRect(hwnd, &mut at).is_ok() {
                    search.others.push((hwnd, at));
                }
            } else if IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd, &mut at).is_ok() {
                let (w, h) = (at.right - at.left, at.bottom - at.top);
                if (24..=1_200).contains(&w) && (16..=1_600).contains(&h) {
                    search.found.push((hwnd, at));
                }
            }
            BOOL(1)
        }
    }

    /// The menus, lists and tips an app has open over its window: small windows
    /// of the same program above it, the lowest first.
    /// Then the windows of other programs above it.
    fn over(hwnd: HWND) -> (Vec<(HWND, RECT)>, Vec<(HWND, RECT)>) {
        let mut search = Search { main: hwnd, process: 0, found: Vec::new(), others: Vec::new() };
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut search.process));
            // Stopping early counts as a failure.
            let _ = EnumWindows(Some(each), LPARAM(&raw mut search as isize));
        }
        search.found.truncate(6);
        search.found.reverse();
        (search.found, search.others)
    }

    fn print(hwnd: HWND, at: &RECT) -> Option<Vec<u8>> {
        drawn(at.right - at.left, at.bottom - at.top, |dc| unsafe { PrintWindow(hwnd, dc, FULL_CONTENT) }.as_bool())
    }

    /// A picture of a window as the screen shows it now, with its open menus,
    /// and where on the screen its corner is. A pixel of it is a pixel of the
    /// screen, so what is found in it is clicked exactly there. A window the
    /// screen does not show, as others cover it, is drawn for itself.
    pub fn window(id: &str) -> Result<(Frame, (i32, i32)), String> {
        let hwnd = crate::winctl::handle(id)?;
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            if IsIconic(hwnd).as_bool() {
                return Err("the window is minimized".into());
            }
            let mut at = RECT::default();
            GetWindowRect(hwnd, &mut at).map_err(|e| e.to_string())?;
            let (width, height) = (at.right - at.left, at.bottom - at.top);
            if !(40..=10_000).contains(&width) || !(40..=10_000).contains(&height) {
                return Err("the window has no size that can be read".into());
            }
            let seen = seen_of(hwnd, at);
            if seen.right - seen.left < 40 || seen.bottom - seen.top < 40 {
                return Err("the window is not on the screen".into());
            }
            let near = |r: &RECT| r.right > at.left - 400 && r.left < at.right + 400 && r.bottom > at.top - 400 && r.top < at.bottom + 400;
            let (menus, others) = over(hwnd);
            let menus: Vec<(HWND, RECT, RECT)> = menus.into_iter().filter(|(_, r)| near(r)).map(|(h, r)| (h, r, seen_of(h, r)))
                .filter(|(.., s)| s.right - s.left >= 12 && s.bottom - s.top >= 12).collect();
            // A menu can reach past the edge of its window.
            let all = menus.iter().fold(seen, |a, (.., s)| RECT {
                left: a.left.min(s.left),
                top: a.top.min(s.top),
                right: a.right.max(s.right),
                bottom: a.bottom.max(s.bottom),
            });
            let (width, height) = (all.right - all.left, all.bottom - all.top);
            let frame = |bgra| Ok((Frame { width: width as u32, height: height as u32, bgra }, (all.left, all.top)));
            if let Some(covers) = covers(&others, &seen)
                && let Some(mut bgra) = copied(&all)
                && !is_empty(&bgra, width, height)
            {
                let mut below = None;
                for (own, r) in covers {
                    let picture = match own {
                        true => below.get_or_insert_with(|| print(hwnd, &at)).as_ref().map(|p| cut(p, &at, &r)),
                        // What another window hides cannot be clicked.
                        false => None,
                    };
                    let flat = || vec![128; ((r.right - r.left) * (r.bottom - r.top) * 4) as usize];
                    put(&mut bgra, &all, &picture.unwrap_or_else(flat), &r);
                }
                return frame(bgra);
            }
            let main = print(hwnd, &at).ok_or("the window cannot be pictured")?;
            if is_empty(&main, at.right - at.left, at.bottom - at.top) {
                return Err("the window gives an empty picture".into());
            }
            let mut bgra = vec![0u8; (width * height * 4) as usize];
            put(&mut bgra, &all, &cut(&main, &at, &seen), &seen);
            for (hwnd, r, s) in &menus {
                // Some helper windows are empty; they would only cover things.
                if let Some(picture) = print(*hwnd, r).filter(|p| p.as_chunks::<4>().0.iter().any(|p| p[..3] != [0; 3])) {
                    put(&mut bgra, &all, &cut(&picture, r, s), s);
                }
            }
            frame(bgra)
        }
    }

    /// A part of the screen as the user sees it now.
    pub fn part((x, y, w, h): super::Area) -> Option<Frame> {
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let bgra = copied(&RECT { left: x, top: y, right: x + w, bottom: y + h })?;
        (!is_empty(&bgra, w, h)).then_some(Frame { width: w as u32, height: h as u32, bgra })
    }

    /// One icon of a font, white on black. None if this PC lacks the font.
    pub fn glyph(face: &str, code: u32) -> Option<(Vec<u8>, i32)> {
        const SIZE: i32 = 72;
        let mut there = false;
        let pixels = drawn(SIZE, SIZE, |dc| unsafe {
            let font = CreateFontW(
                56, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, Default::default(), Default::default(), ANTIALIASED_QUALITY, 0, &HSTRING::from(face),
            );
            let old = SelectObject(dc, HGDIOBJ(font.0));
            let mut got = [0u16; 64];
            let length = GetTextFaceW(dc, Some(&mut got)).max(1) as usize;
            there = String::from_utf16_lossy(&got[..length]).trim_end_matches('\0') == face;
            SetTextColor(dc, COLORREF(0x00FF_FFFF));
            SetBkMode(dc, TRANSPARENT);
            let done = TextOutW(dc, 8, 8, &[code as u16]).as_bool();
            SelectObject(dc, old);
            let _ = DeleteObject(HGDIOBJ(font.0));
            done
        })?;
        there.then(|| (pixels.as_chunks::<4>().0.iter().map(|p| p[1]).collect(), SIZE))
    }

    #[allow(unused)]
    fn is_send(_: HWND) {}
}

#[cfg(not(windows))]
mod screen {
    pub fn window(_: &str) -> Result<(crate::vision::Frame, (i32, i32)), String> {
        Err("only on Windows".into())
    }
    pub fn part(_: super::Area) -> Option<crate::vision::Frame> {
        None
    }
    pub fn glyph(_: &str, _: u32) -> Option<(Vec<u8>, i32)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat picture with the given dark or light pixels.
    fn frame(width: i32, height: i32, ground: u8, ink: u8, set: impl Fn(i32, i32) -> bool) -> Frame {
        let bgra = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| {
            let v = if set(x, y) { ink } else { ground };
            [v, v, v, 255]
        });
        Frame { width: width as u32, height: height as u32, bgra: bgra.collect() }
    }

    #[test]
    fn finds_the_colourful_buttons_of_a_taskbar() {
        let (width, height) = (600usize, 72usize);
        let inside = |x: usize, y: usize, left: usize| (left..left + 36).contains(&x) && (18..54).contains(&y);
        let bgra = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| match () {
            () if inside(x, y, 100) && (110..126).contains(&x) && (30..42).contains(&y) => [255, 255, 255, 255],
            () if inside(x, y, 100) => [80, 120, 220, 255],
            () if inside(x, y, 166) => [210, 100, 90, 255],
            // The dash below an open app, and a background that changes slowly.
            () if (178..190).contains(&x) && (60..64).contains(&y) => [200, 200, 200, 255],
            () => [(40 + x / 20) as u8, 25, (30 + x / 30) as u8, 255],
        }).collect();
        let frame = Frame { width: width as u32, height: height as u32, bgra };
        let all = buttons(&frame, &[]);
        assert_eq!(all.iter().map(|t| t.area).collect::<Vec<_>>(), [(100, 18, 36, 36), (166, 18, 36, 36)]);
        assert_eq!(buttons(&frame, &all[..1]).len(), 1);
    }

    #[test]
    fn finds_the_dialog_over_a_dark_page() {
        let (width, height) = (1200usize, 800usize);
        let page = |x: usize, y: usize| if (y / 20) % 3 == 0 && (x / 9) % 2 == 0 && x > 300 { 30u8 } else if x < 200 { 40 } else { 250 };
        let shot = |at: &dyn Fn(usize, usize) -> u8| Shot { corner: (10, 10), frame: Arc::new(Frame { width: width as u32, height: height as u32,
            bgra: (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| { let c = at(x, y); [c, c, c, 255] }).collect() }) };
        let before = shot(&page);
        let inside = |x: usize, y: usize| (400..900).contains(&x) && (200..600).contains(&y);
        let with = shot(&|x, y| if inside(x, y) { 255 } else { (f32::from(page(x, y)) * 0.4) as u8 });
        let (x, y, w, h) = with.dialog_over(&before, 10).unwrap();
        assert!((385..=415).contains(&(x)) && (490..=560).contains(&w) && y <= 210 && y + h >= 600, "{:?}", (x, y, w, h));
        assert!(before.dialog_over(&before, 10).is_none());
        // Another page, and one that is dark all over.
        assert!(shot(&|x, y| if (x / 40 + y / 30) % 2 == 0 { 240 } else { 90 }).dialog_over(&before, 10).is_none());
        assert!(shot(&|_, _| 25).dialog_over(&before, 10).is_none());
    }

    #[test]
    fn a_button_that_lights_up_is_no_new_page() {
        let shot = |lit: &[(u32, u32, u32, u32)]| {
            let (width, height) = (1000u32, 600u32);
            let mut bgra = vec![255u8; (width * height * 4) as usize];
            for &(x, y, w, h) in lit {
                for at in (y..y + h).flat_map(|b| (x..x + w).map(move |a| ((b * width + a) * 4) as usize)) {
                    bgra[at] = 0;
                }
            }
            Shot::of(Frame { width, height, bgra })
        };
        let (plain, button) = (shot(&[]), Some((400, 200, 80, 20)));
        let lit = shot(&[(300, 190, 260, 42)]);
        assert!(lit.differs(&plain) > 1);
        assert_eq!(lit.differs_beyond(&plain, button), 0);
        assert!(!lit.same_as(&plain) && plain.same_as(&shot(&[])));
        // The address in a browser's corner, and then a new page.
        assert_eq!(shot(&[(0, 575, 400, 25)]).differs_beyond(&plain, button), 0);
        assert!(shot(&[(50, 400, 500, 60)]).differs_beyond(&plain, button) > 1);
    }

    #[test]
    fn spreads_like_the_slow_way() {
        let (w, h) = (37usize, 23usize);
        let from: Vec<u8> = (0..w * h).map(|i| (i * 7919 % 251) as u8).collect();
        for reach in [1usize, 3, 7, 30] {
            let fast = spread(&from, w, reach, u8::max);
            for y in 0..h {
                for x in 0..w {
                    let rows = y.saturating_sub(reach)..=(y + reach).min(h - 1);
                    let slow = rows.flat_map(|r| from[r * w + x.saturating_sub(reach)..=r * w + (x + reach).min(w - 1)].iter()).max();
                    assert_eq!(Some(&fast[y * w + x]), slow, "{x},{y} within {reach}");
                }
            }
        }
    }

    #[test]
    fn finds_shapes_on_light_and_dark() {
        // A cross of thin lines, three dots, and a solid square.
        let set = |x: i32, y: i32| {
            let cross = (60..84).contains(&x) && (40..64).contains(&y) && ((x - 60) - (y - 40)).abs() < 2;
            let dots = (150..171).contains(&x) && (50..54).contains(&y) && (x - 150) % 8 < 4;
            let square = (220..250).contains(&x) && (90..120).contains(&y);
            cross || dots || square
        };
        for (ground, ink) in [(250, 40), (20, 220)] {
            let f = frame(320, 200, ground, ink, set);
            let found: Vec<Area> = shapes(&gray(&f), 320).into_iter().map(|(area, _)| area).collect();
            assert_eq!(found.len(), 3, "{found:?}");
            for middle in [(72, 52), (160, 52), (235, 105)] {
                assert!(found.iter().any(|(x, y, w, h)| (x + w / 2 - middle.0).abs() < 3 && (y + h / 2 - middle.1).abs() < 3), "{middle:?} in {found:?}");
            }
        }
    }

    #[test]
    fn finds_the_box_that_belongs_to_a_name() {
        // Boxes with a dark edge: beside, below, and one with its hint in it.
        let boxes = [(150, 20, 200, 30), (20, 90, 300, 40), (400, 200, 150, 30)];
        let edge = |x: i32, y: i32| boxes.iter().any(|&(a, b, w, h)| x >= a && x < a + w && y >= b && y < b + h && (x == a || y == b || x == a + w - 1 || y == b + h - 1));
        let picture = frame(600, 400, 255, 90, edge);
        assert_eq!(field_by(&picture, (40, 28, 60, 14)), Some((151, 21, 198, 28)));
        assert_eq!(field_by(&picture, (20, 70, 60, 14)), Some((21, 91, 298, 38)));
        assert_eq!(field_by(&picture, (410, 208, 50, 14)), Some((401, 201, 148, 28)));
        assert_eq!(field_by(&picture, (40, 300, 60, 14)), None, "the page itself is no box");
    }

    #[test]
    fn notices_a_change_only_where_it_is() {
        let shot = |set: fn(i32, i32) -> bool| Shot { frame: Arc::new(frame(400, 300, 20, 220, set)), corner: (100, 50) };
        let before = shot(|x, y| (90..110).contains(&x) && (90..110).contains(&y));
        let after = shot(|x, y| (90..110).contains(&x) && (90..110).contains(&y) || (280..320).contains(&x) && (180..220).contains(&y));
        assert!(after.same_at(&before, (200, 150)), "the button is as it was");
        assert!(!after.same_at(&before, (400, 250)), "something came up here");
        assert!(!after.same_at(&before, (5, 5)), "outside the window");
        assert!(before.differs(&before) == 0 && after.differs(&before) > 1);
    }

    #[test]
    fn a_menu_bar_is_several_things() {
        let word = |t: &str, x: i32, w: i32| (t.to_string(), (x, 10, w, 16));
        let line = vec![word("File", 10, 30), word("Edit", 60, 30), word("Save", 130, 34), word("as", 170, 14), word("\u{d7}", 220, 10)];
        let names: Vec<String> = phrases(vec![line]).into_iter().map(|(t, _)| t).collect();
        assert_eq!(names, ["File", "Edit", "Save as"]);
    }

    #[test]
    fn only_pieces_side_by_side_are_read_again() {
        assert_eq!(torn((10, 10, 20, 20), (42, 14, 90, 16)), Some((10, 10, 122, 20)));
        assert_eq!(torn((10, 10, 20, 20), (90, 10, 40, 20)), None, "far apart");
        assert_eq!(torn((10, 10, 20, 20), (32, 40, 40, 20)), None, "another row");
    }

    #[cfg(windows)]
    #[test]
    fn knows_windows_own_icons_at_the_size_of_a_toolbar() {
        let mut wrong = Vec::new();
        let mut asked = 0;
        for (code, name) in ICONS {
            let Some((pixels, size)) = screen::glyph("Segoe MDL2 Assets", *code) else { continue };
            asked += 1;
            // Shrunk to 24 pixels, dark on light.
            let small = 24;
            let value = |x: i32, y: i32| pixels[((y * size / small).min(size - 1) * size + (x * size / small).min(size - 1)) as usize];
            let f = frame(small, small, 0, 0, |_, _| false);
            let cells: Vec<u8> = (0..f.height as i32).flat_map(|y| (0..f.width as i32).map(move |x| (x, y))).map(|(x, y)| value(x, y)).collect();
            let Some((x, y, w, h)) = tight(&cells, small as usize, (0, 0, small, small)) else { continue };
            let look = look_of(w, h, |a, b| cells[((y + b) * small + x + a) as usize]);
            match known(&look, w as f32 / h as f32) {
                Some(said) if said != *name => wrong.push(format!("{name} as {said}")),
                _ => {}
            }
        }
        assert!(asked == 0 || wrong.len() * 20 <= asked, "{wrong:?} of {asked}");
    }

    /// Two icons that look the same would each keep the other from being named.
    #[cfg(windows)]
    #[test]
    fn no_two_names_look_alike() {
        let all = font();
        let mut same = std::collections::BTreeSet::new();
        for (n, (look, shape, name)) in all.iter().enumerate() {
            for (other, its, called) in &all[n + 1..] {
                if name != called && name.len() > 1 && (0.72..1.4).contains(&(shape / its)) && likeness(look, other) > 1.0 - LEAD {
                    same.insert(format!("{name} = {called}"));
                }
            }
        }
        assert!(same.is_empty(), "{same:?}");
    }

    /// Needs a desktop: `cargo test --release live_find -- --ignored --nocapture`
    /// with LOOK_AT set to a window id, and optionally SHOT to a file for the
    /// picture with everything found marked on it.
    /// Where the time of a look goes. Nothing leaves the PC.
    /// `cargo test live_times -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_times() {
        crate::winctl::real_pixels();
        let list = || std::process::Command::new("tools/agent-desktop.exe").arg("list-windows").output().unwrap().stdout;
        let time = |name: &str, what: &mut dyn FnMut()| {
            let mut all: Vec<f32> = (0..4).map(|_| { let t = Instant::now(); what(); t.elapsed().as_secs_f32() * 1000.0 }).collect();
            all.sort_by(f32::total_cmp);
            println!("{name:<28} {:>6.0} ms (worst {:.0})", all[1], all[3]);
        };
        time("list of windows (program)", &mut || { list(); });
        let found: serde_json::Value = serde_json::from_slice(&list()).unwrap();
        let all = found["data"].as_array().unwrap().clone();
        let id = all.iter().filter(|w| w["minimized"] != true).max_by_key(|w| (w["bounds"]["width"].as_f64().unwrap_or(0.0) * w["bounds"]["height"].as_f64().unwrap_or(0.0)) as i64).unwrap()["id"].as_str().unwrap().to_string();
        let (frame, _) = screen::window(&id).unwrap();
        println!("window of {}x{}", frame.width, frame.height);
        time("picture of the window", &mut || { screen::window(&id).unwrap(); });
        time("read it all", &mut || { find(&frame).unwrap(); });
        time("  the reader alone", &mut || { crate::screencheck::read_places(&frame).unwrap(); });
        let bar = crate::winctl::taskbar(&id).and_then(screen::part).unwrap();
        time("read the taskbar", &mut || { find(&bar).unwrap(); });
        for (most, quality) in [(1920, 82), (1600, 75), (1280, 72)] {
            let size = crate::vision::jpeg(&frame, most, quality).unwrap().len() / 1024;
            time(&format!("jpeg {most} q{quality}, {size} KB"), &mut || { crate::vision::jpeg(&frame, most, quality).unwrap(); });
        }
    }

    #[test]
    #[ignore]
    fn live_find() {
        let id = std::env::var("LOOK_AT").expect("LOOK_AT");
        font();
        let start = std::time::Instant::now();
        // A window, or a picture of one.
        let (frame, corner) = match id.ends_with(".jpg") {
            true => {
                let picture = image::open(&id).unwrap().to_rgba8();
                let (width, height) = picture.dimensions();
                (Frame { width, height, bgra: picture.pixels().flat_map(|p| [p[2], p[1], p[0], 255]).collect() }, (0, 0))
            }
            false => screen::window(&id).unwrap(),
        };
        let pictured = start.elapsed();
        let start = std::time::Instant::now();
        let found = shapes(&gray(&frame), frame.width as usize);
        let shaped = start.elapsed();
        let start = std::time::Instant::now();
        let things = find(&frame).unwrap();
        println!("SHAPES {:?}", found.iter().map(|f| f.0).collect::<Vec<_>>());
        println!("WORDS {:?}", words(&gray(&frame), frame.width as usize));
        println!("BUTTONS {:?}", buttons(&frame, &things).iter().map(|t| t.area).collect::<Vec<_>>());
        println!("TIME picture {pictured:?}, shapes {shaped:?} ({}), all {:?}", found.len(), start.elapsed());
        for t in &things {
            let (x, y) = t.middle();
            println!("THING {:?} \"{}\" at {},{} size {}x{}", t.kind, t.name, x + corner.0, y + corner.1, t.area.2, t.area.3);
        }
        let start = std::time::Instant::now();
        let small = closely(&frame);
        println!("TIME closely {:?}", start.elapsed());
        for t in &small {
            println!("SMALL \"{}\" at {:?}", t.name, t.middle());
        }
        if let Ok(file) = std::env::var("SHOT") {
            let mut picture = image::RgbImage::from_raw(frame.width, frame.height, frame.bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect()).unwrap();
            for t in &things {
                let (x, y, w, h) = t.area;
                let ink = match (t.kind, t.name.is_empty()) {
                    (Kind::Text, _) => [60, 160, 255],
                    (Kind::Icon, false) => [40, 220, 90],
                    _ => [255, 70, 70],
                };
                for (a, b) in (x - 2..x + w + 2).flat_map(|a| [(a, y - 2), (a, y + h + 1)]).chain((y - 2..y + h + 2).flat_map(|b| [(x - 2, b), (x + w + 1, b)])) {
                    if a >= 0 && b >= 0 && a < frame.width as i32 && b < frame.height as i32 {
                        picture.put_pixel(a as u32, b as u32, image::Rgb(ink));
                    }
                }
            }
            picture.save(file).unwrap();
        }
    }
}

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
    // Three letters do not fit in a square: that was an icon.
    all.retain(|(text, (_, _, w, h))| is_word(text) && *w as f32 > *h as f32 * 0.4 * text.chars().count().min(6) as f32);
    all
}

/// Reads again what looks like text but was not read, larger and on its own
/// ground. All in one picture, as each reading takes a moment.
fn read_again(frame: &Frame, missed: &[Area]) -> Vec<Option<(String, Area)>> {
    const SCALE: i32 = 2;
    const ROOM: i32 = 10;
    let wide = missed.iter().map(|a| a.2).max().unwrap_or(0) * SCALE + 4 * ROOM;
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
                let (a, b) = ((x - 2 * ROOM).div_euclid(SCALE), (y - top).div_euclid(SCALE));
                let within = a >= -1 && b >= -1 && a <= area.2 && b <= area.3;
                let at = ((y * wide + x) * 4) as usize;
                bgra[at..at + 4].copy_from_slice(&if within { pixel(area.0 + a, area.1 + b) } else { ground });
            }
        }
    }
    let large = Frame { width: wide as u32, height: high as u32, bgra };
    for (text, (x, y, w, h)) in phrases(crate::screencheck::read_places(&large).unwrap_or_default()) {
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
    let (texts, found) = std::thread::scope(|s| {
        let shapes = s.spawn(|| shapes(&gray(frame), width));
        let texts = crate::screencheck::read_places(frame);
        (texts, shapes.join().expect("finding shapes"))
    });
    let mut texts = whole(frame, phrases(texts?));
    let mut found = found;
    found.retain(|(area, _)| !texts.iter().any(|(_, t)| inside(*area, *t) > 0.3 || inside(*t, *area) > 0.6));
    let missed: Vec<Area> = found.iter().map(|(area, _)| *area).filter(|(_, _, w, h)| *w * 10 > *h * 13 && (12..60).contains(h)).take(40).collect();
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
    let gray = gray(frame);
    let fits = |(x, y, w, h): Area| x >= 0 && y >= 0 && w > 0 && h > 0 && x + w <= frame.width as i32 && y + h <= frame.height as i32;
    let mut all: Vec<Thing> = texts
        .into_iter()
        .map(|(name, area)| {
            // By itself a digit or two is mostly skipped by the reader, so its
            // shape is kept to find it again before a click.
            let drawn = (name.chars().count() <= 2 && fits(area)).then(|| ink(&gray, width, area)).flatten();
            let look = drawn.map(|((_, _, w, h), drawn)| look_of(w, h, |a, b| drawn[(b * w + a) as usize])).unwrap_or_default();
            Thing { kind: Kind::Text, name, area, look }
        })
        .collect();
    all.extend(icons);
    // In reading order, rows of about a line's height.
    all.sort_by_key(|t| (t.middle().1 / 24, t.area.0));
    Ok(all)
}

/// A picture of a window, and where on the screen its corner was.
#[derive(Clone)]
pub struct Shot {
    frame: Arc<Frame>,
    corner: (i32, i32),
}

impl Shot {
    fn take(window: &str) -> Option<Self> {
        let (frame, corner) = screen::window(window).ok()?;
        Some(Self { frame: Arc::new(frame), corner })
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

    /// How many of a grid of pixels differ, in thousandths.
    fn differs(&self, other: &Shot) -> usize {
        if (self.frame.width, self.frame.height, self.corner) != (other.frame.width, other.frame.height, other.corner) {
            return 1000;
        }
        let grid = |f: &Frame| f.bgra.as_chunks::<4>().0.iter().step_by(37).copied().collect::<Vec<_>>();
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

/// Whether what was seen at this place is still there. In doubt it is not:
/// looking once more costs little, a wrong click may not.
pub async fn still_there(window: &str, seen: &Thing) -> bool {
    let (id, area, look, name) = (window.to_string(), seen.area, seen.look.clone(), seen.name.to_lowercase());
    tokio::task::spawn_blocking(move || {
        let Ok((frame, (left, top))) = screen::window(&id) else { return false };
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
                    now.contains(&name) || (now.len() > 3 && name.contains(&now)) || (!now.is_empty() && crate::opener::distance(&now, &name) <= name.len() / 4)
                };
                // Small print can only be read when it is larger.
                same(crate::screencheck::read(&frame, Some(near))) || same(crate::screencheck::read(&enlarged(&frame, (x, y, w, h), 3), None))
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
                TextOutW,
            },
            Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
            UI::{
                HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
                WindowsAndMessaging::{EnumWindows, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible},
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
        found: Vec<(HWND, RECT)>,
    }

    unsafe extern "system" fn each(hwnd: HWND, search: LPARAM) -> BOOL {
        unsafe {
            let search = &mut *(search.0 as *mut Search);
            if hwnd == search.main {
                return BOOL(0); // From the top down: the rest is below it.
            }
            let (mut process, mut at) = (0, RECT::default());
            GetWindowThreadProcessId(hwnd, Some(&mut process));
            if process == search.process && IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd, &mut at).is_ok() {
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
    fn over(hwnd: HWND) -> Vec<(HWND, RECT)> {
        let mut search = Search { main: hwnd, process: 0, found: Vec::new() };
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut search.process));
            // Stopping early counts as a failure.
            let _ = EnumWindows(Some(each), LPARAM(&raw mut search as isize));
        }
        search.found.truncate(6);
        search.found.reverse();
        search.found
    }

    fn print(hwnd: HWND, at: &RECT) -> Option<Vec<u8>> {
        drawn(at.right - at.left, at.bottom - at.top, |dc| unsafe { PrintWindow(hwnd, dc, FULL_CONTENT) }.as_bool())
    }

    /// A picture of a window as it is now, with its open menus, also while
    /// others cover it, and where on the screen its corner is.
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
            let bgra = print(hwnd, &at).ok_or("the window cannot be pictured")?;
            let first = &bgra[(height / 2 * width * 4 + width * 2) as usize..][..3];
            if bgra.as_chunks::<4>().0.iter().step_by(97).all(|p| p[..3] == *first) {
                return Err("the window gives an empty picture".into());
            }
            let main = Frame { width: width as u32, height: height as u32, bgra };
            let near = |r: &RECT| r.right > at.left - 400 && r.left < at.right + 400 && r.bottom > at.top - 400 && r.top < at.bottom + 400;
            let over: Vec<(HWND, RECT)> = over(hwnd).into_iter().filter(|(_, r)| near(r)).collect();
            if over.is_empty() {
                return Ok((main, (at.left, at.top)));
            }
            // A menu can reach past the edge of its window.
            let all = over.iter().fold(at, |a, (_, r)| RECT {
                left: a.left.min(r.left),
                top: a.top.min(r.top),
                right: a.right.max(r.right),
                bottom: a.bottom.max(r.bottom),
            });
            let (width, height) = ((all.right - all.left) as usize, (all.bottom - all.top) as usize);
            let mut bgra = vec![0u8; width * height * 4];
            let mut put = |picture: &[u8], r: &RECT| {
                let (w, x, y) = ((r.right - r.left) as usize * 4, (r.left - all.left) as usize * 4, (r.top - all.top) as usize);
                for (row, line) in picture.chunks_exact(w).enumerate() {
                    let start = (y + row) * width * 4 + x;
                    bgra[start..start + w].copy_from_slice(line);
                }
            };
            put(&main.bgra, &at);
            for (hwnd, r) in &over {
                // Some helper windows are empty; they would only cover things.
                if let Some(picture) = print(*hwnd, r).filter(|p| p.as_chunks::<4>().0.iter().any(|p| p[..3] != [0; 3])) {
                    put(&picture, r);
                }
            }
            Ok((Frame { width: width as u32, height: height as u32, bgra }, (all.left, all.top)))
        }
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

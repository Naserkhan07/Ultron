//! Checking the screen on this PC, with no model: what changed between two
//! frames, and what text is on it (Windows' own offline OCR). It costs none of
//! a provider's limit, so it runs after every action and, in `watch`, every
//! second or so while a task waits for something to happen.

use std::{sync::Arc, time::{Duration, Instant}};

use serde_json::{Value, json};

use crate::vision::{Frame, Vision};

pub const WATCH: &str = "watch";
/// Between two looks of `watch`.
const POLL: Duration = Duration::from_millis(1_500);
const MAX_TIMEOUT_MS: u64 = 60_000;
/// Below this share of the screen, a change is noise (a blinking cursor).
const NOISE: f32 = 0.2;
const MAX_TEXT: usize = 700;

pub fn definition() -> Value {
    json!({"type": "function", "function": {"name": WATCH,
        "description": "Wait and watch the screen on this PC without using the model: it looks about every 1.5 seconds and reads \
            the text on screen. Use it after starting something slow (a page loading, a download, an install, a video) instead \
            of guessing: give text to wait for it to appear, gone to wait for it to disappear, or neither to wait until the \
            screen stops changing. Returns what is on screen when done or after timeout_ms.",
        "parameters": {"type": "object", "properties": {
            "text": {"type": "string", "description": "Optional: wait until this text appears on screen"},
            "gone": {"type": "string", "description": "Optional: wait until this text is no longer on screen"},
            "timeout_ms": {"type": "integer", "description": "Optional: give up after this long (default 15000, max 60000)"}}}}})
}

/// How much of the screen differs between two frames, and where.
#[derive(Debug, PartialEq)]
pub struct Change {
    pub percent: f32,
    /// x, y, width, height of everything that changed.
    pub area: Option<(u32, u32, u32, u32)>,
}

pub fn compare(a: &Frame, b: &Frame) -> Change {
    if (a.width, a.height) != (b.width, b.height) {
        return Change { percent: 100.0, area: Some((0, 0, b.width, b.height)) };
    }
    const STEP: u32 = 4;
    const LIMIT: i32 = 48;
    let (mut seen, mut changed) = (0u32, 0u32);
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for y in (0..b.height).step_by(STEP as usize) {
        for x in (0..b.width).step_by(STEP as usize) {
            let at = ((y * b.width + x) * 4) as usize;
            let spread: i32 = (0..3).map(|k| (a.bgra[at + k] as i32 - b.bgra[at + k] as i32).abs()).sum();
            seen += 1;
            if spread > LIMIT {
                changed += 1;
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
    }
    let area = (changed > 0).then(|| (x0, y0, x1 - x0 + STEP, y1 - y0 + STEP));
    Change { percent: changed as f32 * 100.0 / seen.max(1) as f32, area }
}

/// Where on the screen, in words.
fn place(frame: &Frame, (x, y, w, h): (u32, u32, u32, u32)) -> String {
    let (cx, cy) = (x + w / 2, y + h / 2);
    let across = ["left", "centre", "right"][(cx * 3 / frame.width.max(1)).min(2) as usize];
    let down = ["top", "middle", "bottom"][(cy * 3 / frame.height.max(1)).min(2) as usize];
    if w * 10 > frame.width * 8 && h * 10 > frame.height * 8 { "all over the screen".into() } else { format!("{down} {across}") }
}

pub fn describe(frame: &Frame, change: &Change) -> String {
    match change.area {
        Some(area) if change.percent >= NOISE => format!("{:.1}% of the screen changed ({})", change.percent, place(frame, area)),
        Some(area) => format!("only a small part of the screen changed ({})", place(frame, area)),
        None => "nothing on the screen changed".into(),
    }
}

/// The text in a part of the frame (all of it without an area), line by line,
/// read by Windows' own OCR. Nothing leaves the PC.
pub fn read(frame: &Frame, area: Option<(u32, u32, u32, u32)>) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    for line in recognise(frame, area)?.Lines().map_err(unreadable)? {
        let text = line.Text().map_err(unreadable)?.to_string();
        if !text.trim().is_empty() {
            lines.push(text.trim().to_string());
        }
    }
    Ok(lines)
}

/// Every word of every line, with its left, top, width and height.
pub fn read_places(frame: &Frame) -> Result<Vec<Vec<(String, (i32, i32, i32, i32))>>, String> {
    let mut lines = Vec::new();
    for line in recognise(frame, None)?.Lines().map_err(unreadable)? {
        let mut words = Vec::new();
        for word in line.Words().map_err(unreadable)? {
            let at = word.BoundingRect().map_err(unreadable)?;
            let text = word.Text().map_err(unreadable)?.to_string();
            words.push((text, (at.X as i32, at.Y as i32, at.Width.ceil() as i32, at.Height.ceil() as i32)));
        }
        lines.push(words);
    }
    Ok(lines)
}

fn unreadable(e: windows::core::Error) -> String {
    format!("the text on screen cannot be read: {e}")
}

fn recognise(frame: &Frame, area: Option<(u32, u32, u32, u32)>) -> Result<windows::Media::Ocr::OcrResult, String> {
    use windows::{
        Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::Streams::DataWriter,
        Win32::System::Com::CoIncrementMTAUsage,
    };
    let (x, y, w, h) = area.unwrap_or((0, 0, frame.width, frame.height));
    let (x, y) = (x.min(frame.width.saturating_sub(1)), y.min(frame.height.saturating_sub(1)));
    let (w, h) = (w.clamp(1, frame.width - x), h.clamp(1, frame.height - y));
    let mut bytes = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let start = ((row * frame.width + x) * 4) as usize;
        bytes.extend_from_slice(&frame.bgra[start..start + (w * 4) as usize]);
    }
    let failed = unreadable;
    // Windows unloads the OCR library once the last thread using COM is gone,
    // and tokio ends idle threads. The `windows` crate keeps a pointer into
    // that library, so the next reading would crash the whole agent.
    static KEEP_LOADED: std::sync::Once = std::sync::Once::new();
    KEEP_LOADED.call_once(|| {
        if let Err(e) = unsafe { CoIncrementMTAUsage() } {
            eprintln!("COM could not be kept loaded: {e}");
        }
    });
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(failed)?;
    let writer = DataWriter::new().map_err(failed)?;
    writer.WriteBytes(&bytes).map_err(failed)?;
    let buffer = writer.DetachBuffer().map_err(failed)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, w as i32, h as i32).map_err(failed)?;
    engine.RecognizeAsync(&bitmap).map_err(failed)?.join().map_err(failed)
}

fn clipped(lines: &[String]) -> String {
    crate::context::clip(&lines.join(" | "), MAX_TEXT).to_string()
}

/// The text a model would want after a change: the changed part, widened so
/// a few words around it are readable.
fn read_changed(frame: &Frame, change: &Change) -> String {
    let area = change.area.map(|(x, y, w, h)| {
        let (nw, nh) = (w.max(480), h.max(160));
        let nx = x.saturating_sub((nw - w) / 2).min(frame.width.saturating_sub(nw));
        let ny = y.saturating_sub((nh - h) / 2).min(frame.height.saturating_sub(nh));
        (nx, ny, nw, nh)
    });
    match read(frame, area) {
        Ok(lines) if lines.is_empty() => "no readable text there".into(),
        Ok(lines) => clipped(&lines),
        Err(why) => why,
    }
}

impl Vision {
    /// The newest frame, starting the capture if it is not running.
    pub async fn latest(&self) -> Option<Arc<Frame>> {
        let shared = self.shared();
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(2_500) {
            if let Some(frame) = shared.frame.lock().unwrap().clone() {
                return Some(frame);
            }
            if shared.failed() {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        None
    }

    /// After an action: did the screen react, and what does it say now?
    pub async fn check(&self, before: Option<Arc<Frame>>) -> Option<String> {
        let before = before?;
        let mut last = None;
        // The act has waited for the screen already, so mostly there is no wait.
        for wait in [0, 350, 500] {
            tokio::time::sleep(Duration::from_millis(wait)).await;
            let now = self.latest().await?;
            let change = compare(&before, &now);
            let moved = change.percent >= NOISE;
            last = Some((now, change));
            if moved {
                break;
            }
        }
        let (now, change) = last?;
        let said = describe(&now, &change);
        if change.percent < NOISE && change.area.is_some() {
            return Some(format!("Screen check: {said}."));
        }
        if change.percent < NOISE {
            return Some(format!("Screen check: {said}. The action may not have worked; look again, or use see."));
        }
        let text = tokio::task::spawn_blocking(move || read_changed(&now, &change)).await.ok()?;
        Some(format!("Screen check: {said}. Text there: {text}"))
    }

    pub async fn watch(&self, args: &Value) -> Result<String, String> {
        let wants = |key: &str| args[key].as_str().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty());
        let (appear, vanish) = (wants("text"), wants("gone"));
        let timeout = Duration::from_millis(args["timeout_ms"].as_u64().unwrap_or(15_000).clamp(1_000, MAX_TIMEOUT_MS));
        let settle = appear.is_none() && vanish.is_none();
        let started = Instant::now();
        let mut previous = self.latest().await.ok_or("the screen cannot be captured")?;
        let (mut quiet, mut lines, mut first) = (0, Vec::<String>::new(), true);
        loop {
            let now = self.latest().await.ok_or("the screen cannot be captured")?;
            let change = compare(&previous, &now);
            let moved = change.percent >= NOISE;
            quiet = if moved { 0 } else { quiet + 1 };
            // Reading takes a moment, so only when there is something new.
            if (first || moved) && (appear.is_some() || vanish.is_some() || quiet >= 2) {
                let shot = now.clone();
                lines = tokio::task::spawn_blocking(move || read(&shot, None)).await.map_err(|e| e.to_string())??;
                first = false;
            }
            let all = lines.join("\n").to_lowercase();
            let seconds = started.elapsed().as_secs_f32();
            let done = match (&appear, &vanish) {
                (Some(t), _) if all.contains(t.as_str()) => Some(format!("\"{t}\" appeared after {seconds:.1}s")),
                (_, Some(t)) if !all.contains(t.as_str()) => Some(format!("\"{t}\" is gone after {seconds:.1}s")),
                _ if settle && quiet >= 2 => Some(format!("the screen stopped changing after {seconds:.1}s")),
                _ => None,
            };
            if let Some(why) = done {
                return Ok(format!("Done: {why}. On screen: {}", clipped(&lines)));
            }
            if started.elapsed() >= timeout {
                return Ok(format!("Timed out after {seconds:.0}s; the condition was not met. On screen: {}", clipped(&lines)));
            }
            previous = now;
            tokio::time::sleep(POLL).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(value: u8) -> Frame {
        Frame { width: 400, height: 300, bgra: vec![value; 400 * 300 * 4] }
    }

    #[test]
    fn sees_what_changed_and_where() {
        let a = frame(10);
        let mut b = frame(10);
        assert_eq!(compare(&a, &b).percent, 0.0);
        // A box in the top right.
        for y in 0..60 {
            for x in 300..400 {
                let at = (y * 400 + x) * 4;
                b.bgra[at..at + 4].copy_from_slice(&[250, 250, 250, 255]);
            }
        }
        let change = compare(&a, &b);
        assert!((change.percent - 5.0).abs() < 0.5, "{}", change.percent);
        assert!(describe(&b, &change).contains("top right"));
        assert_eq!(describe(&a, &compare(&a, &a)), "nothing on the screen changed");
    }

    /// Reading on a thread that has ended since must not break the next one.
    /// Takes over a minute: Windows unloads the library only after a while.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn reads_again_after_its_thread_is_gone() {
        for idle in [0, 75] {
            std::thread::sleep(Duration::from_secs(idle));
            std::thread::spawn(|| read(&frame(255), None).map(|_| ())).join().unwrap().unwrap();
        }
    }

    /// Needs a desktop session: `cargo test --release live_ocr -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_ocr() {
        let vision = Vision::new();
        let frame = vision.latest().await.expect("no frame");
        let started = Instant::now();
        let lines = read(&frame, None);
        println!("OCR took {:?}: {} lines", started.elapsed(), lines.as_ref().map_or(0, |l| l.len()));
        println!("first words: {:?}", lines.as_ref().map(|l| clipped(&l[..l.len().min(6)])));
        let said = vision.watch(&json!({"timeout_ms": 8000})).await;
        println!("watch (settle): {}", said.map(|s| s.chars().take(160).collect::<String>()).unwrap_or_else(|e| e));
        let said = vision.watch(&json!({"text": "zzz-not-on-screen-zzz", "timeout_ms": 3000})).await;
        println!("watch (missing text): {}", said.map(|s| s.chars().take(60).collect::<String>()).unwrap_or_else(|e| e));
    }
}

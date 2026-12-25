//! Seeing the screen. A background thread keeps a live Desktop Duplication
//! session on the main monitor (github.com/NiiightmareXD/windows-capture, MIT)
//! and holds the newest frame, so `see` answers at once and can also wait for
//! the screen to change. The frame is shrunk and saved as a JPEG for a model
//! that can see. Used where the controls cannot be read: canvases, games,
//! video, apps without labels.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use image::{RgbImage, codecs::jpeg::JpegEncoder, imageops};
use serde_json::{Value, json};
use windows_capture::{
    dxgi_duplication_api::{DxgiDuplicationApi, DxgiDuplicationFormat, Error as DxgiError},
    monitor::Monitor,
};

use crate::{App, desktop::Window};

pub const SEE: &str = "see";
pub const LIVE: &str = "live";
/// A live session ends by itself after this long.
const LIVE_FOR: Duration = Duration::from_secs(10 * 60);

/// The marker that carries a picture's path from `run` to the chat loop.
const MARK: &str = "[[screen:";
/// Widest picture sent to a model.
const MAX_WIDTH: u32 = 1280;
/// The capture thread stops when nobody has looked for this long.
const IDLE: Duration = Duration::from_secs(90);
/// At most this often is a new frame copied.
const EVERY: Duration = Duration::from_millis(400);
const MAX_WAIT_MS: u64 = 8_000;

pub fn is_vision_tool(name: &str) -> bool {
    name == SEE
}

pub fn definition() -> Value {
    json!({"type": "function", "function": {"name": SEE,
        "description": "Look at the screen as a picture (live capture). Use it when look cannot read what you need: a canvas, \
            game, video, chart, image, or an app whose controls have no names, and to check how something really looks. The \
            picture arrives right after this result. Without app it is the whole main screen; with app, only that window. \
            With wait_ms it waits up to that long for the screen to change first (for example after a click, or while a page \
            loads). It says whether the screen changed since your last see.",
        "parameters": {"type": "object", "properties": {
            "app": {"type": "string", "description": "Optional: an app name or part of a window title to crop to"},
            "wait_ms": {"type": "integer", "description": "Optional: wait up to this many milliseconds (max 8000) for a change"}}}}})
}

pub fn live_definition() -> Value {
    json!({"type": "function", "function": {"name": LIVE,
        "description": "Work live on the screen. Call it with action start when the user wants a task done on the screen that you must \
            watch as it goes (\"do this on screen\", \"keep watching\", \"live\", a game, a drawing, a form, a multi-step job in \
            apps): from then on, after every step you take, you automatically get a fresh look at the screen: the numbered controls of \
            the window in front, what changed, and a picture of the screen. Use them to decide the next step instead of asking for \
            looks. Work until the goal is done, then call it with action stop and tell the user. It also ends by itself after 10 \
            minutes, and at once if the user presses Escape twice.",
        "parameters": {"type": "object", "required": ["action"], "properties": {
            "action": {"type": "string", "enum": ["start", "stop"]},
            "goal": {"type": "string", "description": "With start: what is to be done, in a few words"}}}}})
}

/// Splits a `see` result into its text and the path of its picture.
pub fn split(text: &str) -> (String, Option<String>) {
    let Some(start) = text.find(MARK) else { return (text.to_string(), None) };
    let Some(length) = text[start..].find("]]") else { return (text.to_string(), None) };
    let path = text[start + MARK.len()..start + length].to_string();
    let rest = format!("{}{}", &text[..start], &text[start + length + 2..]);
    (rest.trim().to_string(), Some(path))
}

pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Packed rows of B, G, R, A.
    pub bgra: Vec<u8>,
}

#[derive(Default)]
pub struct Shared {
    pub frame: Mutex<Option<Arc<Frame>>>,
    /// Counts frames, to tell whether the screen changed.
    seq: AtomicU64,
    stop: AtomicBool,
    touched: Mutex<Option<Instant>>,
    error: Mutex<Option<String>>,
}

impl Shared {
    pub fn failed(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.error.lock().unwrap().is_some()
    }
}

pub struct Vision {
    live: Mutex<Option<Arc<Shared>>>,
    last_seen: AtomicU64,
    /// Sessions in live mode, and since when.
    sessions: Mutex<std::collections::HashMap<String, Instant>>,
    /// The user said yes to pictures of the screen. Holds until Ultron is closed.
    allowed: AtomicBool,
}

impl Vision {
    pub fn new() -> Self {
        Self { live: Mutex::new(None), last_seen: AtomicU64::new(0), sessions: Mutex::default(), allowed: AtomicBool::new(false) }
    }

    pub fn allowed(&self) -> bool {
        self.allowed.load(Ordering::Relaxed)
    }

    /// Switches live mode on or off for a chat.
    pub fn set_live(&self, session: &str, on: bool) {
        let mut sessions = self.sessions.lock().unwrap();
        if on {
            sessions.insert(session.to_string(), Instant::now());
        } else {
            sessions.remove(session);
        }
    }

    pub fn is_live(&self, session: &str) -> bool {
        let mut sessions = self.sessions.lock().unwrap();
        match sessions.get(session) {
            Some(since) if since.elapsed() < LIVE_FOR => true,
            Some(_) => {
                sessions.remove(session);
                false
            }
            None => false,
        }
    }

    pub fn allow(&self) {
        self.allowed.store(true, Ordering::Relaxed);
    }

    /// The running capture, started if there is none.
    pub fn shared(&self) -> Arc<Shared> {
        let mut live = self.live.lock().unwrap();
        if let Some(shared) = live.as_ref().filter(|s| !s.stop.load(Ordering::Relaxed)) {
            *shared.touched.lock().unwrap() = Some(Instant::now());
            return shared.clone();
        }
        let shared = Arc::new(Shared::default());
        *shared.touched.lock().unwrap() = Some(Instant::now());
        let thread = shared.clone();
        std::thread::spawn(move || capture(&thread));
        *live = Some(shared.clone());
        shared
    }

    pub async fn run(&self, app: &App, args: &Value) -> Result<String, String> {
        let shared = self.shared();
        let wait = args["wait_ms"].as_u64().unwrap_or(0).min(MAX_WAIT_MS);
        let seen = self.last_seen.load(Ordering::Relaxed);
        let started = Instant::now();
        // The first frame takes a moment; a requested wait is for a change.
        let patience = Duration::from_millis(wait.max(3_000));
        loop {
            let now = shared.seq.load(Ordering::Relaxed);
            let ready = now > 0 && (wait == 0 || now > seen);
            if ready || started.elapsed() >= patience {
                break;
            }
            if let Some(why) = shared.error.lock().unwrap().clone() {
                return Err(format!("the screen cannot be captured: {why}"));
            }
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
        let Some(frame) = shared.frame.lock().unwrap().clone() else {
            let why = shared.error.lock().unwrap().clone().unwrap_or_else(|| "no picture came from the screen".into());
            return Err(format!("the screen cannot be captured: {why}"));
        };
        let now = shared.seq.load(Ordering::Relaxed);
        self.last_seen.store(now, Ordering::Relaxed);
        let changed = if seen == 0 { "first look" } else if now > seen { "the screen changed since the last see" } else { "no change since the last see" };

        let mut region = None;
        let mut named = "the main screen".to_string();
        let wanted = args["app"].as_str().unwrap_or_default().trim().to_string();
        if !wanted.is_empty() {
            let windows = app.desktop.windows().await?;
            let window = Window::pick(&windows, &wanted)?;
            let [x, y, w, h] = window.bounds;
            named = format!("the window \"{}\"", window.title);
            region = Some((x as i64, y as i64, w as i64, h as i64));
        }
        let (bytes, cropped) = tokio::task::spawn_blocking(move || encode(&frame, region)).await.map_err(|e| e.to_string())??;
        if !cropped {
            named = "the main screen".to_string();
        }
        tokio::fs::create_dir_all(&app.media.dir).await.map_err(|e| e.to_string())?;
        let path = app.media.dir.join(format!("{}_screen.jpg", uuid::Uuid::new_v4().simple()));
        tokio::fs::write(&path, &bytes).await.map_err(|e| e.to_string())?;
        Ok(format!(
            "Captured {named} ({changed}). The picture follows. Coordinates in it are scaled down; use look and act for \
             anything you can name.{MARK}{}]]",
            path.display()
        ))
    }
}

/// Shrinks (and crops) the frame and writes a JPEG. Also says whether a crop
/// to `region` actually happened (vs falling back to the whole screen).
pub fn encode(frame: &Frame, region: Option<(i64, i64, i64, i64)>) -> Result<(Vec<u8>, bool), String> {
    let (full_w, full_h) = (frame.width as i64, frame.height as i64);
    let ((x, y, w, h), cropped) = match region {
        Some((x, y, w, h)) => {
            let (x0, y0) = (x.clamp(0, full_w), y.clamp(0, full_h));
            let (x1, y1) = ((x + w).clamp(0, full_w), (y + h).clamp(0, full_h));
            // A window on another screen, or minimised: use the whole screen.
            if x1 - x0 < 16 || y1 - y0 < 16 { ((0, 0, full_w, full_h), false) } else { ((x0, y0, x1 - x0, y1 - y0), true) }
        }
        None => ((0, 0, full_w, full_h), false),
    };
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for row in y..y + h {
        let start = ((row * full_w + x) * 4) as usize;
        for pixel in frame.bgra[start..start + (w * 4) as usize].as_chunks::<4>().0 {
            rgb.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
        }
    }
    let mut picture = RgbImage::from_raw(w as u32, h as u32, rgb).ok_or("the picture has the wrong size")?;
    if picture.width() > MAX_WIDTH {
        let height = (picture.height() as u64 * MAX_WIDTH as u64 / picture.width() as u64).max(1) as u32;
        picture = imageops::resize(&picture, MAX_WIDTH, height, imageops::FilterType::Triangle);
    }
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 72).encode_image(&picture).map_err(|e| e.to_string())?;
    Ok((bytes, cropped))
}

/// A whole frame as a JPEG, no wider than `most`.
pub fn jpeg(frame: &Frame, most: u32, quality: u8) -> Result<Vec<u8>, String> {
    let rgb: Vec<u8> = frame.bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect();
    let mut picture = RgbImage::from_raw(frame.width, frame.height, rgb).ok_or("the picture has the wrong size")?;
    if picture.width() > most {
        let height = (u64::from(picture.height()) * u64::from(most) / u64::from(picture.width())).max(1) as u32;
        picture = imageops::resize(&picture, most, height, imageops::FilterType::Triangle);
    }
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, quality).encode_image(&picture).map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// Runs on its own thread, which owns the duplication.
fn capture(shared: &Shared) {
    let fail = |why: String| *shared.error.lock().unwrap() = Some(why);
    let open = || -> Result<DxgiDuplicationApi, String> {
        let monitor = Monitor::primary().map_err(|e| e.to_string())?;
        DxgiDuplicationApi::new_options(monitor, &[DxgiDuplicationFormat::Bgra8]).map_err(|e| e.to_string())
    };
    let mut api = match open() {
        Ok(api) => api,
        Err(why) => {
            fail(why);
            shared.stop.store(true, Ordering::Relaxed);
            return;
        }
    };
    let mut buffer = Vec::new();
    while !shared.stop.load(Ordering::Relaxed) {
        let idle = shared.touched.lock().unwrap().is_none_or(|t| t.elapsed() > IDLE);
        if idle {
            break;
        }
        let grabbed = match api.acquire_next_frame(500) {
            // A frame with no present time only moved the mouse: its picture is empty.
            Ok(frame) if frame.frame_info().LastPresentTime == 0 && shared.seq.load(Ordering::Relaxed) == 0 => continue,
            Ok(mut frame) => frame.buffer().map(|data| {
                let packed = data.as_nopadding_buffer(&mut buffer);
                Frame { width: data.width(), height: data.height(), bgra: packed.to_vec() }
            }),
            Err(DxgiError::Timeout) => continue,
            Err(other) => Err(other),
        };
        match grabbed {
            Ok(frame) => {
                *shared.frame.lock().unwrap() = Some(Arc::new(frame));
                shared.seq.fetch_add(1, Ordering::Relaxed);
                *shared.error.lock().unwrap() = None;
                std::thread::sleep(EVERY);
            }
            Err(DxgiError::AccessLost) => match api.recreate() {
                Ok(next) => api = next,
                Err(why) => {
                    fail(why.to_string());
                    break;
                }
            },
            Err(why) => {
                fail(why.to_string());
                break;
            }
        }
    }
    shared.stop.store(true, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_mode_is_per_chat() {
        let vision = Vision::new();
        assert!(!vision.is_live("a"));
        vision.set_live("a", true);
        assert!(vision.is_live("a") && !vision.is_live("b"));
        vision.set_live("a", false);
        assert!(!vision.is_live("a"));
    }

    #[test]
    fn splits_the_picture_from_the_text() {
        let (text, path) = split("Captured the main screen.[[screen:C:\\a\\b.jpg]]");
        assert_eq!(text, "Captured the main screen.");
        assert_eq!(path.as_deref(), Some("C:\\a\\b.jpg"));
        assert_eq!(split("plain"), ("plain".to_string(), None));
    }

    #[test]
    fn shrinks_and_crops() {
        let frame = Frame { width: 2000, height: 1000, bgra: vec![200; 2000 * 1000 * 4] };
        let (whole, cropped) = encode(&frame, None).unwrap();
        assert!(!cropped && whole.starts_with(&[0xff, 0xd8]));
        let (cropped_bytes, was_cropped) = encode(&frame, Some((100, 100, 400, 300))).unwrap();
        assert!(was_cropped);
        let part = image::load_from_memory(&cropped_bytes).unwrap();
        assert_eq!((part.width(), part.height()), (400, 300));
        let (_, offscreen_cropped) = encode(&frame, Some((-500, -500, 200, 200))).unwrap();
        assert!(!offscreen_cropped);
        let wide = image::load_from_memory(&whole).unwrap();
        assert_eq!((wide.width(), wide.height()), (1280, 640));
    }

    /// Needs a desktop session: `cargo test --release live_capture -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_capture() {
        let shared = Arc::new(Shared::default());
        *shared.touched.lock().unwrap() = Some(Instant::now());
        let thread = shared.clone();
        let handle = std::thread::spawn(move || capture(&thread));
        let started = Instant::now();
        while shared.seq.load(Ordering::Relaxed) == 0 && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        println!("first frame after {:?}, error: {:?}", started.elapsed(), shared.error.lock().unwrap());
        let frame = shared.frame.lock().unwrap().clone().expect("no frame");
        let (jpeg, _) = encode(&frame, None).unwrap();
        std::fs::write(std::env::temp_dir().join("ultron_live_capture.jpg"), &jpeg).unwrap();
        println!("{}x{} -> {} bytes of JPEG", frame.width, frame.height, jpeg.len());
        shared.stop.store(true, Ordering::Relaxed);
        handle.join().unwrap();
    }
}

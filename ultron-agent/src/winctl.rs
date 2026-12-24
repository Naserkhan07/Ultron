//! Native Windows control, written for Ultron in Rust: windows (list, focus,
//! minimise, maximise, move, resize, close), the mouse (click, drag, scroll at
//! screen pixels), the keyboard (type text, press shortcuts) and virtual
//! desktops. It complements the `desktop` tool, which works through the
//! accessibility tree; this one works at the level of windows and pixels.
//! The ideas follow Windows-Use (MIT); the code is Ultron's own.

use serde_json::Value;

use crate::instant::Click;

const ACTIONS: &[&str] = &["scroll", "type_text", "press_keys"];

/// Without this Windows gives and takes places as if the screen had no
/// scaling, and at 150% a click lands far from its button. It has to come
/// before anything else that has to do with windows or the mouse.
pub fn real_pixels() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Brings a window to the front. Ids are those of `desktop::Window`.
pub async fn raise(id: &str) -> Result<(), String> {
    let id = id.to_string();
    tokio::task::spawn_blocking(move || native::raise(&id)).await.map_err(|e| e.to_string())?
}

/// Moves the pointer to a control, so the user sees what is about to be used.
/// Only for show: a hand on the mouse wins at once.
/// False if the user took the mouse on the way.
pub async fn glide(x: i32, y: i32) -> bool {
    tokio::task::spawn_blocking(move || native::glide(x, y)).await.unwrap_or(false)
}

pub const HAND_ON_MOUSE: &str = "the user moved the mouse, so the click was not made";

/// Waits until nobody has moved the mouse for a moment, at most six seconds.
pub async fn mouse_rests() {
    let _ = tokio::task::spawn_blocking(native::mouse_rests).await;
}

/// Moves the real mouse there smoothly and clicks, as a hand would. A hand on
/// the mouse wins: then nothing is clicked.
pub async fn click(x: i32, y: i32, how: Click) -> Result<(), String> {
    tokio::task::spawn_blocking(move || native::click(x, y, how)).await.map_err(|e| e.to_string())?
}

/// Where the mouse is, and the size of the main screen.
pub fn mouse() -> Option<((i32, i32), (i32, i32))> {
    native::mouse_at()
}

/// Whether a window is in front, and its edges. Asking Windows itself takes no
/// time, unlike `Desktop::windows`.
pub fn state(id: &str) -> Option<(bool, [i32; 4])> {
    native::state(id)
}

/// Whether a window always stays above the others, like the small one of a
/// meeting: it is on top without being what the user works in.
pub fn floats(id: &str) -> bool {
    native::floats(id)
}

/// Whether the pen changes direction clearly at `b`.
fn turns(a: (i32, i32), b: (i32, i32), c: (i32, i32)) -> bool {
    let angle = |p: (i32, i32), q: (i32, i32)| f64::from(q.1 - p.1).atan2(f64::from(q.0 - p.0));
    let turn = (angle(b, c) - angle(a, b)).abs();
    turn.min(std::f64::consts::TAU - turn) > 0.35
}

/// Draws pen strokes with the mouse. Stops if the user takes the mouse or the
/// window is no longer in front.
pub async fn draw(id: &str, strokes: Vec<Vec<(i32, i32)>>) -> Result<(), String> {
    let id = id.to_string();
    tokio::task::spawn_blocking(move || native::draw(&id, &strokes)).await.map_err(|e| e.to_string())?
}

/// minimize, maximize, restore or close. Succeeds only once it is so.
pub async fn window(id: &str, what: &str) -> Result<(), String> {
    let (id, what) = (id.to_string(), what.to_string());
    tokio::task::spawn_blocking(move || {
        native::window(&id, &what)?;
        let wait = |tries: u32| {
            (0..tries).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(40));
                native::window_is(&id, &what)
            })
        };
        if wait(if what == "close" { 50 } else { 20 }) {
            return Ok(());
        }
        // Some apps only listen to the keys.
        if what == "maximize" && native::raise(&id).is_ok() && native::press(&[0x5B, 0x26]).is_ok() && wait(20) {
            return Ok(());
        }
        Err(match what.as_str() {
            "close" => "it is still open; it may be asking whether to save something".into(),
            what => format!("the window did not {what}; it may not allow that"),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The window that holds the icons of the desktop.
pub fn desktop() -> Option<String> {
    native::desktop()
}

/// Whether nothing covers the desktop at this place.
pub fn is_desktop(x: i32, y: i32) -> bool {
    native::is_desktop(x, y)
}

pub async fn run(args: &Value) -> Result<String, String> {
    let action = args["action"].as_str().ok_or("missing argument 'action'")?.to_string();
    if !ACTIONS.contains(&action.as_str()) {
        return Err(format!("unknown action '{action}'"));
    }
    let args = args.clone();
    tokio::task::spawn_blocking(move || native::act(&action, &args)).await.map_err(|e| e.to_string())?
}

/// Key names to virtual-key codes. Letters and digits are their ASCII codes.
pub fn key_code(name: &str) -> Option<u16> {
    let n = name.trim().to_lowercase();
    let code = match n.as_str() {
        "ctrl" | "control" => 0x11, "shift" => 0x10, "alt" => 0x12, "win" | "windows" | "cmd" | "meta" => 0x5B,
        "enter" | "return" => 0x0D, "esc" | "escape" => 0x1B, "tab" => 0x09, "space" => 0x20,
        "backspace" => 0x08, "delete" | "del" => 0x2E, "insert" | "ins" => 0x2D, "home" => 0x24, "end" => 0x23,
        "pageup" | "pgup" => 0x21, "pagedown" | "pgdn" => 0x22, "left" => 0x25, "up" => 0x26, "right" => 0x27,
        "down" => 0x28, "printscreen" | "prtsc" => 0x2C, "capslock" => 0x14, "menu" | "apps" => 0x5D,
        "volumeup" => 0xAF, "volumedown" => 0xAE, "mute" => 0xAD, "playpause" => 0xB3, "nexttrack" => 0xB0,
        "prevtrack" => 0xB1, "plus" | "=" => 0xBB, "minus" | "-" => 0xBD,
        _ => {
            let bytes = n.as_bytes();
            if bytes.len() == 1 && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit()) {
                return Some(bytes[0].to_ascii_uppercase() as u16);
            }
            let f: u16 = n.strip_prefix('f')?.parse().ok()?;
            return (1..=24).contains(&f).then(|| 0x6F + f);
        }
    };
    Some(code)
}

/// "ctrl+shift+esc" into codes, in the order they are pressed.
pub fn parse_keys(keys: &str) -> Result<Vec<u16>, String> {
    let codes: Option<Vec<u16>> = keys.split('+').filter(|k| !k.trim().is_empty()).map(key_code).collect();
    codes.filter(|c| !c.is_empty()).ok_or_else(|| format!("cannot read the keys '{keys}'"))
}

#[cfg(windows)]
pub use native::handle;

#[cfg(windows)]
mod native {
    use serde_json::Value;
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
        MOUSE_EVENT_FLAGS, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
        MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
        MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput, VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GA_ROOT, GetAncestor, GetClassNameW, GetCursorPos, GetForegroundWindow, GetShellWindow, GetSystemMetrics, GetWindowRect, IsIconic,
        IsWindow, IsWindowVisible, IsZoomed, PostMessageW, WindowFromPoint, SM_CXSCREEN, SM_CYSCREEN, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SetCursorPos,
        SetForegroundWindow, ShowWindow, WM_CLOSE,
    };
    use super::{Click, parse_keys};

    /// The window behind an id like `w-262954`.
    pub fn handle(id: &str) -> Result<HWND, String> {
        let number: isize = id.trim_start_matches("w-").parse().map_err(|_| "that window is gone")?;
        let hwnd = HWND(number as *mut _);
        if unsafe { IsWindow(Some(hwnd)) }.as_bool() { Ok(hwnd) } else { Err("that window is gone".into()) }
    }

    pub fn raise(id: &str) -> Result<(), String> {
        let hwnd = handle(id)?;
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
            if GetForegroundWindow() == hwnd {
                return Ok(());
            }
            // Windows only lets the program the user last used take the
            // foreground; a tap of Alt counts as that.
            press(&[0x12])?;
            let _ = SetForegroundWindow(hwnd);
            for _ in 0..10 {
                std::thread::sleep(std::time::Duration::from_millis(50));
                if GetForegroundWindow() == hwnd {
                    return Ok(());
                }
            }
        }
        // Keys would land in some other window, so this must stop here.
        Err("Windows did not let the window come to the front".into())
    }

    pub fn state(id: &str) -> Option<(bool, [i32; 4])> {
        let hwnd = handle(id).ok()?;
        let mut at = windows::Win32::Foundation::RECT::default();
        unsafe { GetWindowRect(hwnd, &mut at) }.ok()?;
        Some((unsafe { GetForegroundWindow() } == hwnd, [at.left, at.top, at.right, at.bottom]))
    }

    pub fn floats(id: &str) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongW, WS_EX_TOPMOST};
        handle(id).is_ok_and(|hwnd| unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0)
    }

    pub fn mouse_at() -> Option<((i32, i32), (i32, i32))> {
        let mut at = POINT::default();
        unsafe {
            GetCursorPos(&mut at).ok()?;
            Some(((at.x, at.y), (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))))
        }
    }

    pub fn glide(x: i32, y: i32) -> bool {
        unsafe {
            let mut from = POINT::default();
            if GetCursorPos(&mut from).is_err() {
                return false;
            }
            let mut last = from;
            // A long way takes more steps, so the speed looks like a hand's.
            let distance = f64::from(x - from.x).hypot(f64::from(y - from.y));
            let steps = ((distance / 70.0) as i32).clamp(4, 13);
            for step in 1..=steps {
                let mut now = POINT::default();
                if crate::takeover::stopped() || GetCursorPos(&mut now).is_err() || (now.x - last.x).abs() > 4 || (now.y - last.y).abs() > 4 {
                    return false; // The user moved it, or pressed Escape twice.
                }
                // Slow at both ends, like a hand.
                let t = f64::from(step) / f64::from(steps);
                let eased = t * t * (3.0 - 2.0 * t);
                last = POINT {
                    x: from.x + (f64::from(x - from.x) * eased) as i32,
                    y: from.y + (f64::from(y - from.y) * eased) as i32,
                };
                let _ = SetCursorPos(last.x, last.y);
                std::thread::sleep(std::time::Duration::from_millis(12));
            }
            let _ = SetCursorPos(x, y);
        }
        true
    }

    pub fn mouse_rests() {
        let (mut last, mut quiet) = ((i32::MIN, 0), 0);
        for _ in 0..60 {
            let mut now = POINT::default();
            let known = unsafe { GetCursorPos(&mut now) }.is_ok();
            quiet = if known && (now.x, now.y) == last { quiet + 1 } else { 0 };
            if quiet >= 7 || crate::takeover::stopped() {
                return;
            }
            last = (now.x, now.y);
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    pub fn click(x: i32, y: i32, how: Click) -> Result<(), String> {
        if !glide(x, y) {
            return Err(if crate::takeover::stopped() {
                crate::takeover::STOPPED.into()
            } else {
                super::HAND_ON_MOUSE.into()
            });
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
        if crate::takeover::stopped() {
            return Err(crate::takeover::STOPPED.into());
        }
        let (down, up) = match how {
            Click::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        };
        for _ in 0..if how == Click::Double { 2 } else { 1 } {
            send(&[mouse(down, 0)])?;
            std::thread::sleep(std::time::Duration::from_millis(30));
            send(&[mouse(up, 0)])?;
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Ok(())
    }

    pub fn draw(id: &str, strokes: &[Vec<(i32, i32)>]) -> Result<(), String> {
        let hwnd = handle(id)?;
        let pause = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
        // Show the pen coming to the page, then draw.
        if let Some(&(x, y)) = strokes.iter().find_map(|s| s.first())
            && !glide(x, y)
        {
            return Err("the user moved the mouse, so the drawing was not started".into());
        }
        for stroke in strokes {
            let Some(&first) = stroke.first() else { continue };
            if crate::takeover::stopped() {
                return Err("the user pressed Escape twice, so the drawing was stopped".into());
            }
            if unsafe { GetForegroundWindow() } != hwnd {
                return Err("the user turned to another window, so the drawing was stopped".into());
            }
            point(first.0, first.1)?;
            pause(20);
            send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0)])?;
            pause(20);
            let mut last = first;
            let mut stopped = false;
            'stroke: for (at, &next) in stroke.iter().enumerate().skip(1) {
                // Small steps: some apps join only points that are close.
                let steps = (next.0 - last.0).abs().max((next.1 - last.1).abs()) / 14 + 1;
                for step in 1..=steps {
                    let mut now = POINT::default();
                    let known = unsafe { GetCursorPos(&mut now) }.is_ok();
                    let from = (last.0 + (next.0 - last.0) * (step - 1) / steps, last.1 + (next.1 - last.1) * (step - 1) / steps);
                    if crate::takeover::stopped() || known && ((now.x - from.0).abs() > 30 || (now.y - from.1).abs() > 30) {
                        stopped = true;
                        break 'stroke;
                    }
                    let to = (last.0 + (next.0 - last.0) * step / steps, last.1 + (next.1 - last.1) * step / steps);
                    point(to.0, to.1)?;
                    // A moved cursor alone is not a mouse message everywhere.
                    send(&[mouse(MOUSEEVENTF_MOVE, 0)])?;
                    pause(4);
                }
                // Apps read the mouse once per picture, about every 16 ms, and
                // would cut a corner that is passed faster.
                if stroke.get(at + 1).is_none_or(|&after| super::turns(last, next, after)) {
                    pause(26);
                }
                last = next;
            }
            pause(8);
            send(&[mouse(MOUSEEVENTF_LEFTUP, 0)])?;
            if stopped {
                return Err("the user moved the mouse, so the drawing was stopped".into());
            }
            pause(12);
        }
        Ok(())
    }

    pub fn window(id: &str, what: &str) -> Result<(), String> {
        let hwnd = handle(id)?;
        unsafe {
            match what {
                // A polite close: the app may still ask to save.
                "close" => return PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).map_err(|e| e.to_string()),
                "minimize" => _ = ShowWindow(hwnd, SW_MINIMIZE),
                "maximize" => _ = ShowWindow(hwnd, SW_MAXIMIZE),
                _ => _ = ShowWindow(hwnd, SW_RESTORE),
            }
        }
        Ok(())
    }

    pub fn window_is(id: &str, what: &str) -> bool {
        let Ok(hwnd) = handle(id) else { return what == "close" };
        unsafe {
            match what {
                "close" => !IsWindowVisible(hwnd).as_bool(),
                "minimize" => IsIconic(hwnd).as_bool(),
                "maximize" => IsZoomed(hwnd).as_bool(),
                _ => !IsIconic(hwnd).as_bool(),
            }
        }
    }

    pub fn desktop() -> Option<String> {
        let hwnd = unsafe { GetShellWindow() };
        (!hwnd.is_invalid()).then(|| format!("w-{}", hwnd.0 as isize))
    }

    pub fn is_desktop(x: i32, y: i32) -> bool {
        let mut name = [0u16; 64];
        let length = unsafe { GetClassNameW(GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT), &mut name) } as usize;
        ["Progman", "WorkerW"].contains(&String::from_utf16_lossy(&name[..length]).as_str())
    }

    fn send(inputs: &[INPUT]) -> Result<(), String> {
        let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent as usize == inputs.len() { Ok(()) } else { Err("Windows blocked the input (a higher-privilege window may be in front)".into()) }
    }

    fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
        INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT {
            dx: 0, dy: 0, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
    }

    fn key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT {
            wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
    }

    pub fn press(codes: &[u16]) -> Result<(), String> {
        let mut inputs: Vec<INPUT> = codes.iter().map(|&c| key(c, 0, KEYBD_EVENT_FLAGS(0))).collect();
        inputs.extend(codes.iter().rev().map(|&c| key(c, 0, KEYEVENTF_KEYUP)));
        send(&inputs)
    }

    fn type_text(text: &str) -> Result<(), String> {
        let mut inputs = Vec::new();
        for unit in text.encode_utf16() {
            if unit == '\n' as u16 {
                inputs.push(key(0x0D, 0, KEYBD_EVENT_FLAGS(0)));
                inputs.push(key(0x0D, 0, KEYEVENTF_KEYUP));
            } else if unit != '\r' as u16 {
                inputs.push(key(0, unit, KEYEVENTF_UNICODE));
                inputs.push(key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            }
        }
        send(&inputs)
    }

    fn point(x: i32, y: i32) -> Result<(), String> {
        unsafe { SetCursorPos(x, y) }.map_err(|e| format!("cannot move the mouse: {e}"))
    }

    pub fn act(action: &str, args: &Value) -> Result<String, String> {
        match action {
            "scroll" => {
                if let (Some(x), Some(y)) = (args["x"].as_i64(), args["y"].as_i64()) {
                    point(x as i32, y as i32)?;
                }
                let amount = args["amount"].as_i64().unwrap_or(3).clamp(-50, 50) as i32;
                let (flag, delta) = if args["direction"] == "horizontal" { (MOUSEEVENTF_HWHEEL, amount * 120) } else { (MOUSEEVENTF_WHEEL, -amount * 120) };
                send(&[mouse(flag, delta)]).map(|_| format!("Scrolled {amount}"))
            }
            "type_text" => {
                let text = args["text"].as_str().ok_or("missing argument 'text'")?;
                type_text(text).map(|_| format!("Typed {} characters", text.chars().count()))
            }
            "press_keys" => {
                let keys = args["keys"].as_str().ok_or("missing argument 'keys'")?;
                press(&parse_keys(keys)?).map(|_| format!("Pressed {keys}"))
            }
            _ => Err(format!("unknown action '{action}'")),
        }
    }
}

#[cfg(not(windows))]
mod native {
    pub fn glide(_: i32, _: i32) -> bool {
        false
    }
    pub fn mouse_rests() {}
    pub fn floats(_: &str) -> bool {
        false
    }

    pub fn state(_: &str) -> Option<(bool, [i32; 4])> {
        None
    }
    pub fn mouse_at() -> Option<((i32, i32), (i32, i32))> {
        None
    }
    pub fn click(_: i32, _: i32, _: crate::instant::Click) -> Result<(), String> {
        Err("this tool works on Windows only".into())
    }
    pub fn draw(_: &str, _: &[Vec<(i32, i32)>]) -> Result<(), String> {
        Err("this tool works on Windows only".into())
    }
    pub fn raise(_: &str) -> Result<(), String> {
        Err("this tool works on Windows only".into())
    }
    pub fn window_is(_: &str, _: &str) -> bool {
        false
    }
    pub fn desktop() -> Option<String> {
        None
    }
    pub fn is_desktop(_: i32, _: i32) -> bool {
        false
    }
    pub fn press(_: &[u16]) -> Result<(), String> {
        Err("this tool works on Windows only".into())
    }
    pub fn window(_: &str, _: &str) -> Result<(), String> {
        Err("this tool works on Windows only".into())
    }
    pub fn act(_: &str, _: &serde_json::Value) -> Result<String, String> {
        Err("this tool works on Windows only".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slows_down_only_at_corners() {
        assert!(turns((0, 0), (10, 0), (10, 10)) && turns((0, 0), (10, 0), (0, 0)));
        assert!(!turns((0, 0), (10, 0), (20, 1)) && !turns((10, 1), (0, 0), (-10, 1)));
    }


    #[test]
    fn reads_shortcuts() {
        assert_eq!(parse_keys("ctrl+shift+esc").unwrap(), vec![0x11, 0x10, 0x1B]);
        assert_eq!(parse_keys("win+d").unwrap(), vec![0x5B, 0x44]);
        assert_eq!(parse_keys("F5").unwrap(), vec![0x74]);
        assert!(parse_keys("ctrl+banana").is_err());
    }

    #[tokio::test]
    async fn knows_when_a_window_is_gone() {
        assert!(raise("w-1").await.is_err() && window("nonsense", "close").await.is_err());
    }

    /// Moves the real mouse: `cargo test --release live_glide -- --ignored --nocapture`.
    #[cfg(windows)]
    #[tokio::test]
    #[ignore]
    async fn live_glide() {
        use windows::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};
        let started = std::time::Instant::now();
        assert!(glide(600, 400).await);
        let mut at = POINT::default();
        unsafe { GetCursorPos(&mut at).unwrap() };
        println!("arrived at ({}, {}) after {:?}", at.x, at.y, started.elapsed());
        assert_eq!((at.x, at.y), (600, 400));
    }
}

//! Native Windows control, written for Ultron in Rust: windows (list, focus,
//! minimise, maximise, move, resize, close), the mouse (click, drag, scroll at
//! screen pixels), the keyboard (type text, press shortcuts) and virtual
//! desktops. It complements the `desktop` tool, which works through the
//! accessibility tree; this one works at the level of windows and pixels.
//! The ideas follow Windows-Use (MIT); the code is Ultron's own.

use serde_json::{Value, json};

pub const NAME: &str = "windows";

const ACTIONS: &[&str] = &[
    "list_windows", "focus", "minimize", "maximize", "restore", "move_resize", "close_window",
    "click", "double_click", "right_click", "middle_click", "move_mouse", "drag", "scroll",
    "type_text", "press_keys", "new_desktop", "next_desktop", "previous_desktop", "close_desktop",
    "screen_size", "wait",
];

/// Actions that only read or pause; every other action asks first.
pub fn needs_approval(args: &Value) -> bool {
    !matches!(args["action"].as_str(), Some("wait" | "screen_size"))
}

pub fn definition() -> Value {
    json!({"type": "function", "function": {"name": NAME,
        "description": "Control Windows directly: list, focus, minimize, maximize, restore, move, resize or close windows; click, double-click, right-click, move, drag or scroll the mouse at screen pixels; type text; press shortcuts like ctrl+c or win+d; create, switch or close virtual desktops; wait. Never guess pixels: take positions from desktop_elements. Prefer desktop_click and desktop_type for anything with a name; use this for windows, shortcuts, scrolling and dragging.",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ACTIONS},
            "window": {"type": "string", "description": "Part of a window's title (focus, minimize, maximize, restore, move_resize, close_window)"},
            "x": {"type": "integer"}, "y": {"type": "integer"},
            "to_x": {"type": "integer"}, "to_y": {"type": "integer"},
            "width": {"type": "integer"}, "height": {"type": "integer"},
            "amount": {"type": "integer", "description": "Scroll notches; positive is down or right"},
            "direction": {"type": "string", "enum": ["vertical", "horizontal"]},
            "text": {"type": "string", "description": "Text to type"},
            "keys": {"type": "string", "description": "Shortcut such as ctrl+shift+esc, alt+tab, win+d, enter, f5"},
            "seconds": {"type": "number", "description": "For wait, at most 30"}},
            "required": ["action"]}}})
}

/// A short line for the approval card.
pub fn describe(args: &Value) -> String {
    let a = |k: &str| args[k].as_str().map(String::from).or_else(|| args[k].as_i64().map(|n| n.to_string())).unwrap_or_default();
    match args["action"].as_str().unwrap_or_default() {
        "type_text" => format!("type: {}", a("text")),
        "press_keys" => format!("press: {}", a("keys")),
        "drag" => format!("drag from {},{} to {},{}", a("x"), a("y"), a("to_x"), a("to_y")),
        action @ ("click" | "double_click" | "right_click" | "middle_click" | "move_mouse") => format!("{action} at {},{}", a("x"), a("y")),
        action @ ("focus" | "minimize" | "maximize" | "restore" | "close_window") => format!("{action} window \"{}\"", a("window")),
        "move_resize" => format!("move/resize \"{}\" to {},{} {}x{}", a("window"), a("x"), a("y"), a("width"), a("height")),
        action => action.replace('_', " "),
    }
}

pub async fn run(args: &Value) -> Result<String, String> {
    let action = args["action"].as_str().ok_or("missing argument 'action'")?.to_string();
    if !ACTIONS.contains(&action.as_str()) {
        return Err(format!("unknown action '{action}'"));
    }
    if action == "wait" {
        let seconds = args["seconds"].as_f64().unwrap_or(1.0).clamp(0.0, 30.0);
        tokio::time::sleep(std::time::Duration::from_secs_f64(seconds)).await;
        return Ok(format!("Waited {seconds} s"));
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
        "prevtrack" => 0xB1,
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
mod native {
    use serde_json::Value;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
        MOUSE_EVENT_FLAGS, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
        MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
        VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetSystemMetrics, GetWindowLongW, GetWindowRect, GetWindowTextW, IsIconic,
        IsWindowVisible, PostMessageW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
        SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOZORDER, SetCursorPos, SetForegroundWindow,
        SetWindowPos, ShowWindow, WM_CLOSE, WS_EX_TOOLWINDOW,
    };
    use windows::core::BOOL;

    use super::parse_keys;

    struct Window {
        hwnd: HWND,
        title: String,
        rect: RECT,
        minimized: bool,
    }

    unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
        unsafe {
            let list = &mut *(list.0 as *mut Vec<Window>);
            let tool = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
            if IsWindowVisible(hwnd).as_bool() && !tool {
                let mut buf = [0u16; 512];
                let n = GetWindowTextW(hwnd, &mut buf);
                if n > 0 {
                    let mut rect = RECT::default();
                    let _ = GetWindowRect(hwnd, &mut rect);
                    let title = String::from_utf16_lossy(&buf[..n as usize]);
                    list.push(Window { hwnd, title, rect, minimized: IsIconic(hwnd).as_bool() });
                }
            }
            BOOL(1)
        }
    }

    fn windows() -> Vec<Window> {
        let mut list: Vec<Window> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut list as *mut Vec<Window> as isize));
        }
        list
    }

    fn find(args: &Value) -> Result<Window, String> {
        let wanted = args["window"].as_str().filter(|w| !w.trim().is_empty()).ok_or("say which window (part of its title)")?;
        let wanted = wanted.to_lowercase();
        let mut found: Vec<Window> = windows().into_iter().filter(|w| w.title.to_lowercase().contains(&wanted)).collect();
        match found.len() {
            0 => Err(format!("no open window has '{wanted}' in its title")),
            1 => Ok(found.remove(0)),
            _ => {
                // An exact title wins; otherwise the first (topmost) match.
                let exact = found.iter().position(|w| w.title.to_lowercase() == wanted).unwrap_or(0);
                Ok(found.remove(exact))
            }
        }
    }

    fn int(args: &Value, key: &str) -> Result<i32, String> {
        args[key].as_i64().map(|n| n as i32).ok_or_else(|| format!("missing number '{key}'"))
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

    fn press(codes: &[u16]) -> Result<(), String> {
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

    fn click(x: i32, y: i32, down: MOUSE_EVENT_FLAGS, up: MOUSE_EVENT_FLAGS, times: usize) -> Result<(), String> {
        point(x, y)?;
        let mut inputs = Vec::new();
        for _ in 0..times {
            inputs.push(mouse(down, 0));
            inputs.push(mouse(up, 0));
        }
        send(&inputs)
    }

    fn bring_forward(window: &Window) -> Result<(), String> {
        unsafe {
            if window.minimized {
                let _ = ShowWindow(window.hwnd, SW_RESTORE);
                std::thread::sleep(std::time::Duration::from_millis(400));
                if IsIconic(window.hwnd).as_bool() {
                    return Err(format!("'{}' stays minimized; the user must open it", window.title));
                }
            }
            // Windows only lets the program the user last used take the
            // foreground; a tap of Alt counts as that.
            press(&[0x12])?;
            if SetForegroundWindow(window.hwnd).as_bool() { Ok(()) } else { Err("Windows did not let the window come to the front".into()) }
        }
    }

    pub fn act(action: &str, args: &Value) -> Result<String, String> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        match action {
            "screen_size" => unsafe {
                Ok(format!(
                    "Screen area: left {} top {} width {} height {} (real pixels; every monitor together)",
                    GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN),
                    GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)
                ))
            },
            "list_windows" => {
                let lines: Vec<String> = windows().iter().take(60).map(|w| {
                    let r = w.rect;
                    format!("{}{} at {},{} size {}x{}", w.title, if w.minimized { " (minimized)" } else { "" },
                        r.left, r.top, r.right - r.left, r.bottom - r.top)
                }).collect();
                Ok(if lines.is_empty() { "No windows are open.".into() } else { lines.join("\n") })
            }
            "focus" => {
                let w = find(args)?;
                bring_forward(&w)?;
                Ok(format!("Brought '{}' to the front", w.title))
            }
            "minimize" | "maximize" | "restore" => {
                let w = find(args)?;
                let how = match action { "minimize" => SW_MINIMIZE, "maximize" => SW_MAXIMIZE, _ => SW_RESTORE };
                unsafe {
                    let _ = ShowWindow(w.hwnd, how);
                }
                Ok(format!("{action}d '{}'", w.title).replace("eed", "ed"))
            }
            "move_resize" => {
                let w = find(args)?;
                let r = w.rect;
                let x = args["x"].as_i64().map_or(r.left, |v| v as i32);
                let y = args["y"].as_i64().map_or(r.top, |v| v as i32);
                let width = args["width"].as_i64().map_or(r.right - r.left, |v| v as i32).max(100);
                let height = args["height"].as_i64().map_or(r.bottom - r.top, |v| v as i32).max(60);
                unsafe {
                    if w.minimized {
                        let _ = ShowWindow(w.hwnd, SW_RESTORE);
                    }
                    SetWindowPos(w.hwnd, None, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE)
                        .map_err(|e| format!("cannot move the window: {e}"))?;
                }
                Ok(format!("Moved '{}' to {x},{y} size {width}x{height}", w.title))
            }
            "close_window" => {
                let w = find(args)?;
                // A polite close: the app may still ask to save.
                unsafe { PostMessageW(Some(w.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }.map_err(|e| e.to_string())?;
                Ok(format!("Asked '{}' to close", w.title))
            }
            "click" => click(int(args, "x")?, int(args, "y")?, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 1).map(|_| "Clicked".into()),
            "double_click" => click(int(args, "x")?, int(args, "y")?, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 2).map(|_| "Double-clicked".into()),
            "right_click" => click(int(args, "x")?, int(args, "y")?, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 1).map(|_| "Right-clicked".into()),
            "middle_click" => click(int(args, "x")?, int(args, "y")?, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 1).map(|_| "Middle-clicked".into()),
            "move_mouse" => point(int(args, "x")?, int(args, "y")?).map(|_| "Moved the mouse".into()),
            "drag" => {
                let (x, y, tx, ty) = (int(args, "x")?, int(args, "y")?, int(args, "to_x")?, int(args, "to_y")?);
                point(x, y)?;
                send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0)])?;
                for step in 1..=12 {
                    point(x + (tx - x) * step / 12, y + (ty - y) * step / 12)?;
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
                send(&[mouse(MOUSEEVENTF_LEFTUP, 0)])?;
                Ok(format!("Dragged from {x},{y} to {tx},{ty}"))
            }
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
            "new_desktop" => press(&[0x5B, 0x11, 0x44]).map(|_| "Opened a new virtual desktop".into()),
            "next_desktop" => press(&[0x5B, 0x11, 0x27]).map(|_| "Switched to the next virtual desktop".into()),
            "previous_desktop" => press(&[0x5B, 0x11, 0x25]).map(|_| "Switched to the previous virtual desktop".into()),
            "close_desktop" => press(&[0x5B, 0x11, 0x73]).map(|_| "Closed this virtual desktop (its windows move to the next one)".into()),
            _ => Err(format!("unknown action '{action}'")),
        }
    }
}

#[cfg(not(windows))]
mod native {
    pub fn act(_: &str, _: &serde_json::Value) -> Result<String, String> {
        Err("this tool works on Windows only".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_shortcuts_and_knows_what_asks() {
        assert_eq!(parse_keys("ctrl+shift+esc").unwrap(), vec![0x11, 0x10, 0x1B]);
        assert_eq!(parse_keys("win+d").unwrap(), vec![0x5B, 0x44]);
        assert_eq!(parse_keys("F5").unwrap(), vec![0x74]);
        assert!(parse_keys("ctrl+banana").is_err());
        assert!(!needs_approval(&json!({"action": "wait"})));
        assert!(needs_approval(&json!({"action": "click", "x": 1, "y": 2})));
        assert!(needs_approval(&json!({"action": "list_windows"})));
        assert_eq!(describe(&json!({"action": "press_keys", "keys": "alt+tab"})), "press: alt+tab");
    }

    #[test]
    #[cfg(windows)]
    fn lists_windows_and_screen_size() {
        let size = native::act("screen_size", &json!({})).unwrap();
        assert!(size.contains("width"));
        assert!(native::act("list_windows", &json!({})).is_ok());
        assert!(native::act("focus", &json!({"window": "no-such-window-title-xyz"})).is_err());
    }
}

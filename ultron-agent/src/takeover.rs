//! The user's emergency stop: pressing Escape twice, on the real keyboard,
//! stops everything Ultron is doing with the mouse and keyboard at once. Keys
//! that Ultron sends itself are told apart (they are marked as injected), so
//! it cannot stop itself. The idea is DeskDive's (github.com/lymvista/DeskDive,
//! MIT OR Apache-2.0): a low-level hook that tells physical from synthetic input.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static STOP: AtomicBool = AtomicBool::new(false);
/// Whether the keyboard hook is in place.
static HOOKED: AtomicBool = AtomicBool::new(false);
/// When Escape was last pressed, in milliseconds since the hook started; 0 for never.
static LAST_ESCAPE: AtomicU64 = AtomicU64::new(0);
/// Two presses within this long are a stop.
const DOUBLE: u64 = 700;

pub const STOPPED: &str = "The user pressed Escape twice to stop everything. Do nothing more with the mouse, keyboard or \
    windows; tell them in one sentence what was left undone.";

/// Whether the user asked to stop since the last `clear`.
pub fn stopped() -> bool {
    STOP.load(Ordering::Relaxed)
}

#[cfg(all(test, windows))]
pub fn active() -> bool {
    HOOKED.load(Ordering::Relaxed)
}

/// A new request from the user starts with a clean slate.
pub fn clear() {
    STOP.store(false, Ordering::Relaxed);
    LAST_ESCAPE.store(0, Ordering::Relaxed);
}

/// Counts one physical Escape press; true if it makes a double press.
fn escape_pressed(now_ms: u64) -> bool {
    let before = LAST_ESCAPE.swap(now_ms.max(1), Ordering::Relaxed);
    let double = before != 0 && now_ms.saturating_sub(before) < DOUBLE;
    if double {
        STOP.store(true, Ordering::Relaxed);
        LAST_ESCAPE.store(0, Ordering::Relaxed);
    }
    double
}

#[cfg(windows)]
pub fn start() {
    use std::{sync::OnceLock, time::Instant};

    use windows::Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CallNextHookEx, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, SetWindowsHookExW, WH_KEYBOARD_LL, WM_KEYDOWN,
            WM_SYSKEYDOWN,
        },
    };

    static BEGAN: OnceLock<Instant> = OnceLock::new();
    const VK_ESCAPE: u32 = 0x1B;

    unsafe extern "system" fn keys(code: i32, word: WPARAM, long: LPARAM) -> LRESULT {
        if code >= 0 && (word.0 as u32 == WM_KEYDOWN || word.0 as u32 == WM_SYSKEYDOWN) {
            let key = unsafe { &*(long.0 as *const KBDLLHOOKSTRUCT) };
            if key.vkCode == VK_ESCAPE && key.flags.0 & LLKHF_INJECTED.0 == 0 {
                let began = BEGAN.get_or_init(Instant::now);
                escape_pressed(began.elapsed().as_millis() as u64 + 1);
            }
        }
        unsafe { CallNextHookEx(None, code, word, long) }
    }

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        BEGAN.get_or_init(Instant::now);
        std::thread::spawn(|| unsafe {
            let module = GetModuleHandleW(None).ok().map(|m| windows::Win32::Foundation::HINSTANCE(m.0));
            let hook: Result<HHOOK, _> = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keys), module, 0);
            if let Err(e) = hook {
                eprintln!("the Escape-twice stop is not available: {e}");
                return;
            }
            HOOKED.store(true, Ordering::Relaxed);
            // A hook only works while its thread handles messages.
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {}
        });
    });
}

#[cfg(not(windows))]
pub fn start() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    #[ignore]
    fn the_hook_is_installed() {
        start();
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(active());
    }

    #[test]
    fn two_quick_presses_stop_one_does_not() {
        clear();
        assert!(!escape_pressed(1_000));
        assert!(!stopped());
        // Too slow to be a double press.
        assert!(!escape_pressed(2_000));
        assert!(!stopped());
        assert!(escape_pressed(2_300));
        assert!(stopped());
        clear();
        assert!(!stopped());
    }
}

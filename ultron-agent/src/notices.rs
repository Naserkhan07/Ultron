//! What Ultron says by itself, without being asked: reminders, alarms and the
//! briefing. It shows a Windows notification and speaks through the
//! loudspeaker, whether or not its window is open.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU64, Ordering}},
    time::{Duration, Instant},
};

use crate::{App, planner::Kind};

/// Rounds an alarm rings, about half a minute in all.
const ROUNDS: usize = 5;

#[derive(Default)]
pub struct Notices {
    /// One after the other.
    turn: Arc<Mutex<()>>,
    quiet: AtomicBool,
    /// Milliseconds since `began` until which Ultron's own voice is in the room.
    until: AtomicU64,
    began: Mutex<Option<Instant>>,
}

impl Notices {
    fn clock(&self) -> u64 {
        self.began.lock().unwrap().get_or_insert_with(Instant::now).elapsed().as_millis() as u64
    }

    /// Whether what the microphone hears now is Ultron itself.
    pub fn speaking(&self) -> bool {
        self.until.load(Ordering::Relaxed) > self.clock()
    }

    /// Stop what is being said or rung.
    pub fn hush(&self) -> bool {
        let was = self.speaking();
        if was {
            self.quiet.store(true, Ordering::Relaxed);
            sound::stop();
        }
        was
    }
}

/// Shows it and says it aloud, in the background.
pub fn tell(app: &Arc<App>, kind: Kind, text: &str) {
    let title = match kind {
        Kind::Reminder => "Reminder",
        Kind::Alarm => "Alarm",
        Kind::Timer => "Timer",
        Kind::Briefing => "Good morning",
    };
    toast::show(title, text);
    if kind != Kind::Briefing {
        // Mail and meetings stay on this PC.
        crate::phone::send(app, format!("{title}: {text}"));
    }
    let said = match kind {
        Kind::Reminder if crate::hinglish::is_hindi(text) => format!("याद दिला रहा हूँ। {text}"),
        Kind::Reminder => format!("Reminder: {text}."),
        _ => text.to_string(),
    };
    let app = app.clone();
    std::thread::spawn(move || {
        let _turn = app.notices.turn.clone();
        let _turn = _turn.lock().unwrap_or_else(|e| e.into_inner());
        app.notices.quiet.store(false, Ordering::Relaxed);
        let stopped_before = crate::takeover::stopped();
        let over = || app.notices.quiet.load(Ordering::Relaxed) || (!stopped_before && crate::takeover::stopped());
        let ring = match kind {
            Kind::Alarm | Kind::Timer => Some(PathBuf::from(r"C:\Windows\Media\Alarm01.wav")),
            Kind::Reminder => Some(PathBuf::from(r"C:\Windows\Media\Windows Notify Calendar.wav")),
            Kind::Briefing => None,
        };
        let pieces = pieces(&said);
        let rounds = if kind == Kind::Alarm { ROUNDS } else { 1 };
        for _ in 0..rounds {
            if let Some(ring) = ring.as_ref().filter(|f| f.is_file()) {
                play(&app, ring);
            }
            for piece in &pieces {
                if over() {
                    break;
                }
                let file = std::env::temp_dir().join(format!("ultron-{}.wav", uuid::Uuid::new_v4().simple()));
                if app.speech.say(piece, &file).is_ok() && !over() {
                    play(&app, &file);
                }
                let _ = std::fs::remove_file(&file);
            }
            if over() {
                break;
            }
        }
    });
}

/// Short pieces sound better, and stopping comes sooner.
fn pieces(text: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for sentence in text.split_inclusive(['.', '!', '?', '।', '\n']) {
        match all.last_mut().filter(|last| last.len() + sentence.len() < 160) {
            Some(last) => last.push_str(sentence),
            None => all.push(sentence.to_string()),
        }
    }
    all.retain(|p| p.chars().any(char::is_alphanumeric));
    all
}

fn play(app: &App, file: &std::path::Path) {
    let length = std::fs::read(file).ok().and_then(|wav| seconds(&wav)).unwrap_or(5.0);
    let now = app.notices.clock();
    app.notices.until.store(now + (length * 1000.0) as u64 + 1_200, Ordering::Relaxed);
    sound::play(file);
    // Its echo is over soon after.
    app.notices.until.store(app.notices.clock() + 600, Ordering::Relaxed);
}

/// How long a WAV file lasts.
fn seconds(wav: &[u8]) -> Option<f32> {
    let rate = u32::from_le_bytes(wav.get(28..32)?.try_into().ok()?);
    (rate > 0).then(|| Duration::from_secs_f32((wav.len() as f32 / rate as f32).min(120.0)).as_secs_f32())
}

#[cfg(windows)]
mod sound {
    use std::{os::windows::ffi::OsStrExt, path::Path};
    use windows::{Win32::Media::Audio::{PlaySoundW, SND_FILENAME, SND_NODEFAULT, SND_SYNC}, core::PCWSTR};

    /// Returns when it has been played.
    pub fn play(file: &Path) {
        let name: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
        unsafe {
            let _ = PlaySoundW(PCWSTR(name.as_ptr()), None, SND_FILENAME | SND_SYNC | SND_NODEFAULT);
        }
    }

    pub fn stop() {
        unsafe {
            let _ = PlaySoundW(PCWSTR::null(), None, SND_NODEFAULT);
        }
    }
}

#[cfg(not(windows))]
mod sound {
    pub fn play(_: &std::path::Path) {}
    pub fn stop() {}
}

#[cfg(windows)]
mod toast {
    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
        Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW},
        core::{HSTRING, w},
    };

    const NAME: &str = "Ultron.Assistant";

    /// Windows shows notifications only of apps whose name it knows.
    fn known() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let key = HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{NAME}"));
            let name: Vec<u16> = "Ultron\0".encode_utf16().collect();
            unsafe {
                let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &key, w!("DisplayName"), REG_SZ.0, Some(name.as_ptr().cast()), name.len() as u32 * 2);
            }
        });
    }

    pub fn show(title: &str, text: &str) {
        known();
        let safe = |t: &str| t.chars().take(300).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        // Ultron speaks itself, so the notification makes no sound.
        let xml = format!("<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual><audio silent=\"true\"/></toast>", safe(title), safe(text));
        let shown = (|| -> windows::core::Result<()> {
            let document = XmlDocument::new()?;
            document.LoadXml(&HSTRING::from(xml))?;
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(NAME))?.Show(&ToastNotification::CreateToastNotification(&document)?)
        })();
        if let Err(e) = shown {
            eprintln!("the notification could not be shown: {e}");
        }
    }
}

#[cfg(not(windows))]
mod toast {
    pub fn show(_: &str, _: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_what_it_says_into_pieces() {
        let all = pieces("Good morning. It is 9.\nNews: one thing happened today that is worth telling in a rather long sentence, which goes on for a while so that it stands alone. Another.");
        assert_eq!(all.concat().matches("one thing").count(), 1);
        assert!(all.len() >= 2 && all[0].starts_with("Good morning."));
        assert!(pieces(" . \n").is_empty());
    }
}

//! Opening things by the name a person uses: any app in the Start menu,
//! including Store apps, a folder, a document, a web page or a known site.

use std::{path::PathBuf, sync::Mutex, time::Duration};

use serde_json::Value;
use tokio::process::Command;

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// The name Windows shows and the id it starts the app by.
    App { name: String, id: String },
    /// A web page or mail draft, for the user's own browser or mail app.
    Link { name: String, url: String },
    Path { name: String, path: PathBuf },
}

impl Target {
    pub fn name(&self) -> &str {
        match self {
            Self::App { name, .. } | Self::Link { name, .. } | Self::Path { name, .. } => name,
        }
    }
}

const SITES: [(&str, &str, &str); 34] = [
    ("gmail", "Gmail", "https://mail.google.com"),
    ("google mail", "Gmail", "https://mail.google.com"),
    ("mail", "Gmail", "https://mail.google.com"),
    ("email", "Gmail", "https://mail.google.com"),
    ("youtube", "YouTube", "https://www.youtube.com"),
    ("youtube music", "YouTube Music", "https://music.youtube.com"),
    ("google", "Google", "https://www.google.com"),
    ("browser", "your browser", "https://www.google.com"),
    ("google maps", "Google Maps", "https://maps.google.com"),
    ("maps", "Google Maps", "https://maps.google.com"),
    ("google drive", "Google Drive", "https://drive.google.com"),
    ("google docs", "Google Docs", "https://docs.google.com"),
    ("google sheets", "Google Sheets", "https://sheets.google.com"),
    ("google calendar", "Google Calendar", "https://calendar.google.com"),
    ("google photos", "Google Photos", "https://photos.google.com"),
    ("google meet", "Google Meet", "https://meet.google.com"),
    ("whatsapp", "WhatsApp Web", "https://web.whatsapp.com"),
    ("facebook", "Facebook", "https://www.facebook.com"),
    ("instagram", "Instagram", "https://www.instagram.com"),
    ("twitter", "X", "https://x.com"),
    ("linkedin", "LinkedIn", "https://www.linkedin.com"),
    ("reddit", "Reddit", "https://www.reddit.com"),
    ("github", "GitHub", "https://github.com"),
    ("chatgpt", "ChatGPT", "https://chatgpt.com"),
    ("claude", "Claude", "https://claude.ai"),
    ("netflix", "Netflix", "https://www.netflix.com"),
    ("prime video", "Prime Video", "https://www.primevideo.com"),
    ("hotstar", "Hotstar", "https://www.hotstar.com"),
    ("amazon", "Amazon", "https://www.amazon.in"),
    ("flipkart", "Flipkart", "https://www.flipkart.com"),
    ("spotify", "Spotify", "https://open.spotify.com"),
    ("wikipedia", "Wikipedia", "https://www.wikipedia.org"),
    ("hacker news", "Hacker News", "https://news.ycombinator.com"),
    ("stack overflow", "Stack Overflow", "https://stackoverflow.com"),
];

/// What people say for what Windows calls something else.
const ALSO: [(&str, &str); 15] = [
    ("windows settings", "settings"),
    ("pc settings", "settings"),
    ("system settings", "settings"),
    ("vs code", "visual studio code"),
    ("vscode", "visual studio code"),
    ("chrome", "google chrome"),
    ("teams", "microsoft teams"),
    ("edge", "microsoft edge"),
    ("calc", "calculator"),
    ("files", "file explorer"),
    ("explorer", "file explorer"),
    ("my computer", "file explorer"),
    ("this pc", "file explorer"),
    ("cmd", "command prompt"),
    ("store", "microsoft store"),
];

/// Documents open in their app. Programs and scripts are not started by path.
const DOCUMENTS: [&str; 26] = [
    "txt", "md", "pdf", "doc", "docx", "xls", "xlsx", "csv", "ppt", "pptx", "odt", "rtf", "jpg", "jpeg", "png", "gif", "webp",
    "bmp", "mp3", "wav", "m4a", "mp4", "mkv", "mov", "avi", "zip",
];

/// What speech recognition makes of names that are said often.
const MISHEARD: [(&str, &[&str]); 3] = [
    ("polarion", &["polarian", "pollven", "polaris", "polar ian", "polarium", "pollarion", "polar in", "polar iron", "polarions"]),
    ("brave", &["brace", "braces", "braid", "braids", "braves", "bravo", "breve", "brief", "braze", "grave", "rave", "brave's", "brev", "bray"]),
    ("microsoft edge", &["itch", "age", "hedge", "edges", "ledge"]),
];
const HELPERS: [&str; 6] = ["uninstall", "readme", "documentation", "website", "release notes", "help"];

/// Entries that end or remove something. They are never meant by a name alone.
const HARMFUL: [&str; 7] = ["shutdown", "shut", "stop", "remove", "repair", "restart", "reset"];
/// Words around the name of a server in the Start menu.
const AROUND: [&str; 8] = ["open", "start", "web", "portal", "server", "service", "console", "local"];

/// "Polarion from local" is Polarion.
pub fn without_local(said: &str) -> String {
    static LOCAL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)^(?P<a>.+?)\s+(?:(?:from|on|in)\s+(?:my\s+|the\s+)?local(?:\s*host)?(?:\s+(?:pc|machine|system|computer|laptop))?|locally)$").unwrap()
    });
    LOCAL.captures(said.trim()).and_then(|m| m.name("a")).map_or(said.trim(), |m| m.as_str()).to_string()
}

/// Whether the Windows service of this name runs; None if there is none.
async fn service_runs(name: &str) -> Option<bool> {
    let mut command = Command::new("sc.exe");
    command.args(["query", name]).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let output = tokio::time::timeout(Duration::from_secs(5), command.output()).await.ok()?.ok()?;
    // 4 is running and 2 is starting, in every language of Windows.
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    let state = said.lines().filter_map(|l| l.split_once(':')?.1.split_whitespace().next()?.parse::<u32>().ok()).nth(1);
    output.status.success().then(|| matches!(state, Some(2 | 4)))
}

/// The page an internet shortcut leads to.
fn page_of(id: &str) -> Option<String> {
    if !id.to_lowercase().ends_with(".url") {
        return None;
    }
    let text = std::fs::read_to_string(id).ok()?;
    let url = text.lines().find_map(|l| l.trim().strip_prefix("URL="))?.trim().to_string();
    (url.starts_with("http://") || url.starts_with("https://")).then_some(url)
}

fn plain(text: &str) -> String {
    let kept: String =
        text.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '+' || c == '#' { c } else { ' ' }).collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn folder(said: &str) -> Option<PathBuf> {
    match said.trim_end_matches(" folder") {
        "downloads" | "download" => dirs::download_dir(),
        "documents" => dirs::document_dir(),
        "desktop" => dirs::desktop_dir(),
        "pictures" => dirs::picture_dir(),
        "music" => dirs::audio_dir(),
        "videos" => dirs::video_dir(),
        "home" => dirs::home_dir(),
        "recycle bin" => Some("shell:RecycleBinFolder".into()),
        _ => None,
    }
}

/// How a name sounds: its consonants, with those that speech recognition
/// mixes up written the same way.
pub fn sound(text: &str) -> String {
    let letters: Vec<char> = text.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
    let mut out = String::new();
    for (at, &c) in letters.iter().enumerate() {
        let next = letters.get(at + 1).copied().unwrap_or(' ');
        let as_heard = match c {
            'p' if next == 'h' => 'f',
            'c' if matches!(next, 'e' | 'i') => 's',
            'c' | 'g' | 'q' | 'k' => 'k',
            'b' | 'p' => 'p',
            'd' | 't' => 't',
            'v' | 'f' => 'f',
            'z' | 's' => 's',
            'x' => {
                out.push('k');
                's'
            }
            'a' | 'e' | 'i' | 'o' | 'u' | 'h' => continue,
            'y' | 'w' if at > 0 => continue,
            c => c,
        };
        if !out.ends_with(as_heard) {
            out.push(as_heard);
        }
    }
    out
}

/// The one of `names` (how it is said, and what it is) that sounds most like
/// `heard`. None if two different things do as well.
pub fn nearest(names: &[(String, String)], heard: &str) -> Option<String> {
    let (key, simple) = (sound(heard), plain(heard));
    if key.len() < 3 {
        return None;
    }
    let mut found: Vec<(usize, usize, &str)> = names
        .iter()
        .filter_map(|(said, name)| {
            let other = sound(said);
            let off = distance(&key, &other);
            // A long name may have one sound wrong.
            (off == 0 || (off == 1 && key.len().min(other.len()) >= 5)).then(|| (off, distance(&simple, said), name.as_str()))
        })
        .collect();
    found.sort();
    let best = found.first()?;
    // Too little in common to be the same word.
    if best.1 * 3 > simple.len().max(best.2.len()) * 2 || found.iter().any(|f| (f.0, f.1) == (best.0, best.1) && f.2 != best.2) {
        return None;
    }
    Some(best.2.to_string())
}

/// How many letters differ. Speech often gets one or two wrong.
pub fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let here = (before + usize::from(x != *y)).min(row[j] + 1).min(row[j + 1] + 1);
            before = std::mem::replace(&mut row[j + 1], here);
        }
    }
    row[b.len()]
}

/// The app meant by `wanted`: the best kind of match, then the shortest name.
fn pick<'a>(apps: &'a [(String, String)], wanted: &str) -> Option<&'a (String, String)> {
    let wanted = plain(wanted);
    let wanted = match wanted.strip_suffix(" browser") {
        Some(name) if ["brave", "chrome", "edge", "firefox", "google chrome", "microsoft edge"].contains(&name) => name.to_string(),
        _ => wanted,
    };
    let wanted = ALSO.iter().find(|(said, _)| *said == wanted).map_or(wanted.as_str(), |(_, name)| *name).to_string();
    if wanted.is_empty() {
        return None;
    }
    let words: Vec<&str> = wanted.split(' ').collect();
    // Not for short words: "paint" is one letter from "print".
    let near = wanted.len() / 6;
    apps.iter()
        .filter_map(|app| {
            let name = plain(&app.0);
            if HELPERS.iter().any(|h| name.contains(h) && !wanted.contains(h)) {
                return None;
            }
            let parts: Vec<&str> = name.split(' ').collect();
            if HARMFUL.iter().any(|h| parts.contains(h) && !words.contains(h)) {
                return None;
            }
            // Its page before what starts its server.
            let kind = if parts[0] == "open" { 0 } else if parts[0] == "start" { 2 } else { 1 };
            let grade = if name == wanted {
                0
            } else if name.starts_with(&format!("{wanted} ")) {
                1
            } else if words.iter().all(|w| parts.contains(w)) {
                2
            } else if near > 0 && distance(&name, &wanted) <= near {
                3
            } else if near > 0 && words.len() == 1 && parts.iter().any(|p| p.len() >= 5 && distance(p, &wanted) <= near) {
                4
            } else {
                return None;
            };
            Some(((grade, kind, name.len()), app))
        })
        .min_by_key(|(grade, _)| *grade)
        .map(|(_, app)| app)
}

pub fn search_page(youtube: bool, query: &str) -> Target {
    let (place, base) = match youtube {
        true => ("YouTube", "https://www.youtube.com/results?search_query="),
        false => ("Google", "https://www.google.com/search?q="),
    };
    let words: String = query
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    Target::Link { name: format!("{place} results for {query}"), url: format!("{base}{words}") }
}

fn link(text: &str) -> Option<Target> {
    let text = text.trim().trim_end_matches(['.', '!', '?']);
    if text.is_empty() || text.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"') {
        return None;
    }
    let lower = text.to_lowercase();
    let url = if ["https://", "http://", "mailto:"].iter().any(|s| lower.starts_with(s)) {
        text.to_string()
    } else {
        let host = lower.split(['/', '?', '#']).next()?;
        let ending = host.rsplit_once('.')?.1;
        let known = [
            "com", "org", "net", "in", "io", "ai", "dev", "app", "co", "edu", "gov", "me", "uk", "tv", "info", "xyz", "us", "eu",
        ];
        if !known.contains(&ending) || host.contains(['\\', ':', '@']) {
            return None;
        }
        format!("https://{text}")
    };
    Some(Target::Link { name: text.to_string(), url })
}

#[derive(Default)]
pub struct Opener {
    apps: Mutex<Vec<(String, String)>>,
}

/// The program of an installed browser, from where Windows notes it.
fn browser_program(name: &str) -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    let exe = [("Google Chrome", "chrome.exe"), ("Brave", "brave.exe"), ("Microsoft Edge", "msedge.exe"), ("Firefox", "firefox.exe")]
        .iter().find(|(app, _)| app.eq_ignore_ascii_case(name.trim()))?.1;
    ["HKCU", "HKLM"].iter().find_map(|root| {
        let key = format!(r"{root}\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
        let said = std::process::Command::new("reg.exe").args(["query", &key, "/ve"]).creation_flags(0x0800_0000).output().ok()?;
        let said = String::from_utf8_lossy(&said.stdout).into_owned();
        let path = PathBuf::from(said.split_once("REG_SZ")?.1.lines().next()?.trim().trim_matches('"'));
        (path.is_file() && path.file_name().is_some_and(|f| f.eq_ignore_ascii_case(exe))).then_some(path)
    })
}

impl Opener {
    /// Windows' own list of what the Start menu can start.
    pub async fn refresh(&self) {
        let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; \
                      ConvertTo-Json -Compress @(Get-StartApps | Select-Object Name,AppID)";
        let mut command = Command::new("powershell");
        command.args(["-NoProfile", "-NonInteractive", "-Command", script]).kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // No console window.
        let Ok(Ok(output)) = tokio::time::timeout(Duration::from_secs(20), command.output()).await else { return };
        let found: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
        let apps: Vec<(String, String)> = found
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| Some((a["Name"].as_str()?.trim().to_string(), a["AppID"].as_str()?.to_string())))
            .filter(|(name, id)| !name.is_empty() && !id.starts_with("http"))
            .collect();
        let mut apps = apps;
        // Some browsers are missing in that list.
        for name in ["Google Chrome", "Brave", "Microsoft Edge", "Firefox"] {
            if !apps.iter().any(|(app, _)| plain(app).starts_with(&plain(name)))
                && let Some(path) = browser_program(name)
            {
                apps.push((name.into(), path.to_string_lossy().into_owned()));
            }
        }
        if !apps.is_empty() {
            *self.apps.lock().unwrap() = apps;
        }
    }

    fn app(&self, name: &str) -> Option<Target> {
        pick(&self.apps.lock().unwrap(), &without_local(name)).map(|(name, id)| match page_of(id) {
            Some(url) => Target::Link { name: name.strip_prefix("Open ").unwrap_or(name).to_string(), url },
            None => Target::App { name: name.clone(), id: id.clone() },
        })
    }

    /// A server has no window, so what there is to say about it instead. None
    /// for anything else, and for the page of a server that runs.
    pub async fn server(&self, target: &Target) -> Option<Result<String, String>> {
        let name = plain(target.name());
        let base = name.split(' ').filter(|w| !AROUND.contains(w)).collect::<Vec<_>>().join(" ");
        if base.is_empty() || base == name || HARMFUL.iter().any(|h| name.split(' ').any(|w| w == *h)) {
            return None;
        }
        let runs = service_runs(&base).await?;
        let title = target.name().split(' ').find(|w| w.to_lowercase() == base).unwrap_or(&base).to_string();
        if runs {
            return name.starts_with("start ").then(|| Ok(format!("The {title} server is already running. Say \"open {title}\" for its page.")));
        }
        let starter = {
            let apps = self.apps.lock().unwrap();
            let found = apps.iter().find(|(app, _)| [format!("start {base} server"), format!("start {base} service"), format!("start {base}")].contains(&plain(app)));
            found.map(|(name, id)| Target::App { name: name.clone(), id: id.clone() })
        };
        let Some(starter) = starter else { return Some(Err(format!("The {title} server is not running, and I found nothing that starts it."))) };
        if let Err(why) = self.start(&starter) {
            return Some(Err(why));
        }
        for _ in 0..30 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if service_runs(&base).await == Some(true) {
                return Some(Ok(format!("The {title} server was off, so I started it. It needs a minute or two; then say \"open {title}\".")));
            }
        }
        Some(Err(format!("The {title} server is off. I asked Windows to start it, but it has not started; it may need your yes as administrator.")))
    }

    /// Whether there is something of this name, without asking Windows again.
    pub fn knows(&self, name: &str) -> bool {
        let said = plain(name);
        link(name).is_some() || self.app(name).is_some() || SITES.iter().any(|(site, ..)| *site == said) || folder(&said).is_some()
    }

    /// Whether an app, site or address goes by just this name, or its name
    /// begins or ends with it: "chrome" for Google Chrome. Not what only
    /// sounds or looks a little like it.
    pub fn is_called(&self, name: &str) -> bool {
        let said = plain(name);
        let whole = |app: &str| {
            let app = plain(app);
            app == said || app.starts_with(&format!("{said} ")) || app.ends_with(&format!(" {said}"))
        };
        link(name).is_some() || SITES.iter().any(|(site, ..)| *site == said) || ALSO.iter().any(|(short, _)| *short == said)
            || self.app(name).is_some_and(|app| whole(app.name()))
    }

    /// Whether an installed app is called this. A folder or a site is not one.
    pub fn is_app(&self, name: &str) -> bool {
        self.app(name).is_some()
    }

    /// An installed app that is often heard as this: "brace" is Brave.
    pub fn misheard(&self, heard: &str) -> Option<String> {
        let said = plain(heard);
        let said = said.strip_suffix(" browser").unwrap_or(&said);
        let (name, _) = MISHEARD.iter().find(|(_, as_heard)| as_heard.contains(&said))?;
        pick(&self.apps.lock().unwrap(), name).map(|(name, _)| name.clone())
    }

    /// The app or site whose name sounds like what was heard: "gel glitter" is
    /// Calculator. None if nothing or more than one thing does.
    pub fn sounds_like(&self, heard: &str) -> Option<String> {
        if let Some(meant) = self.misheard(heard) {
            return Some(meant);
        }
        let apps = self.apps.lock().unwrap();
        let mut names: Vec<(String, String)> = Vec::new();
        for (name, _) in apps.iter() {
            let simple = plain(name);
            if HELPERS.iter().any(|h| simple.contains(h)) {
                continue;
            }
            names.push((simple, name.clone()));
        }
        // Short names count only for what is installed.
        for (said, full) in ALSO {
            if let Some((name, _)) = pick(&apps, full) {
                names.push((said.into(), name.clone()));
            }
        }
        names.extend(SITES.iter().map(|(said, name, _)| (said.to_string(), name.to_string())));
        nearest(&names, heard)
    }

    pub async fn find(&self, wanted: &str) -> Result<Target, String> {
        let wanted = without_local(wanted.trim().trim_matches('"'));
        let wanted = wanted.as_str();
        if let Some(link) = link(wanted) {
            return Ok(link);
        }
        let path = PathBuf::from(wanted);
        if path.is_absolute() && !wanted.starts_with(r"\\") && !wanted.starts_with("//") {
            let ending = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if path.is_dir() || (path.is_file() && DOCUMENTS.contains(&ending.as_str())) {
                let name = path.file_name().map_or(wanted.to_string(), |n| n.to_string_lossy().into_owned());
                return Ok(Target::Path { name, path });
            }
            return Err(match path.is_file() {
                true => format!("{wanted} is a program or script; open it by its name in the Start menu instead"),
                false => format!("{wanted} does not exist"),
            });
        }
        let said = plain(wanted);
        // "Documents" is the folder, not a scanner with that word in its name.
        if let Some(app) = self.app(wanted).filter(|_| self.is_called(wanted) || folder(&said).is_none()) {
            return Ok(app);
        }
        if let Some((_, name, url)) = SITES.iter().find(|(site, ..)| *site == said) {
            return Ok(Target::Link { name: name.to_string(), url: url.to_string() });
        }
        if said == "recycle bin" {
            return Ok(Target::Path { name: "Recycle Bin".into(), path: "shell:RecycleBinFolder".into() });
        }
        if let Some(path) = folder(&said) {
            let name = format!("the {} folder", path.file_name().unwrap_or_default().to_string_lossy());
            return Ok(Target::Path { name, path });
        }
        // Something may have been installed since the list was read.
        self.refresh().await;
        self.app(wanted).ok_or_else(|| format!("nothing called '{wanted}' is installed, and it is not a known site or folder"))
    }

    pub fn start(&self, target: &Target) -> Result<(), String> {
        // Not through cmd, which would read `&` as a second command.
        let mut command = match target {
            // The app list may do nothing for a browser that updated itself.
            Target::App { name, .. } if browser_program(name).is_some() => Command::new(browser_program(name).unwrap_or_default()),
            Target::App { id, .. } => {
                let mut c = Command::new("explorer.exe");
                c.arg(format!("shell:AppsFolder\\{id}"));
                c
            }
            Target::Path { path, .. } => {
                let mut c = Command::new("explorer.exe");
                c.arg(path);
                c
            }
            Target::Link { url, .. } => {
                let mut c = Command::new("rundll32.exe");
                c.args(["url.dll,FileProtocolHandler", url]);
                c
            }
        };
        // A browser writes its own notes into the output otherwise.
        command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        command.spawn().map(|_| ()).map_err(|e| format!("Windows could not open it: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps() -> Vec<(String, String)> {
        [
            "Microsoft Teams", "Google Chrome", "Word", "WordPad", "Notepad", "Notepad++", "Uninstall Zoom", "Zoom Workplace",
            "Calculator", "Visual Studio Code", "Visual Studio Installer", "Settings", "WSL Settings", "File Explorer",
            "Outlook (classic)", "Print Management",
        ]
        .iter()
        .map(|n| (n.to_string(), format!("id-{n}")))
        .collect()
    }

    #[test]
    fn finds_apps_by_what_people_say() {
        let apps = apps();
        for (said, name) in [
            ("teams", "Microsoft Teams"), ("Chrome", "Google Chrome"), ("word", "Word"), ("notepad", "Notepad"),
            ("notepad++", "Notepad++"), ("zoom", "Zoom Workplace"), ("vs code", "Visual Studio Code"), ("settings", "Settings"), ("Windows Settings", "Settings"),
            ("outlook", "Outlook (classic)"), ("calculater", "Calculator"), ("Microsoft Team", "Microsoft Teams"),
            ("file explorer", "File Explorer"),
        ] {
            assert_eq!(pick(&apps, said).map(|a| a.0.as_str()), Some(name), "{said}");
        }
        for nothing in ["gmail", "banana", "paint", "", "the discussion"] {
            assert_eq!(pick(&apps, nothing), None, "{nothing}");
        }
    }

    #[test]
    fn opens_the_page_of_a_server_and_never_ends_it() {
        let list: Vec<(String, String)> = ["Shutdown Polarion Server", "Start Polarion Server", "Start Apache, PostgreSQL and Polarion Server", "Open Polarion Web Portal", "Eclipse IDE"]
            .iter().map(|n| (n.to_string(), format!("id-{n}"))).collect();
        for (said, name) in [("Polarion", "Open Polarion Web Portal"), ("polarian", "Open Polarion Web Portal"), ("polarion server", "Start Polarion Server"),
            ("start polarion server", "Start Polarion Server"), ("shutdown polarion server", "Shutdown Polarion Server"), ("eclipse", "Eclipse IDE")] {
            assert_eq!(pick(&list, said).map(|a| a.0.as_str()), Some(name), "{said}");
        }
        assert_eq!(pick(&[list[0].clone()], "polarion"), None);
        let opener = Opener { apps: Mutex::new(list) };
        assert!(opener.knows("Polarian from local") && opener.sounds_like("pollven").is_some());
        for said in ["Polarion from local", "polarion locally", "Polarion on my local machine"] {
            assert_eq!(without_local(said).to_lowercase(), "polarion", "{said}");
        }
        assert_eq!(without_local("Local Disk"), "Local Disk");
    }

    #[test]
    fn knows_brave_when_it_is_misheard() {
        let mut list = apps();
        let opener = Opener { apps: Mutex::new(list.clone()) };
        assert_eq!(opener.sounds_like("brace"), None, "only if it is installed");
        list.push(("Brave".into(), r"C:\brave.exe".into()));
        let opener = Opener { apps: Mutex::new(list) };
        for heard in ["brace", "Grave", "braid browser"] {
            assert_eq!(opener.sounds_like(heard).as_deref(), Some("Brave"), "{heard}");
        }
        assert!(opener.knows("brave browser") && opener.knows("Brave") && !opener.knows("brace"));
    }

    #[test]
    fn knows_apps_by_their_sound() {
        let opener = Opener { apps: Mutex::new(apps()) };
        for (heard, app) in [("gel glitter", "Calculator"), ("Gallegulator", "Calculator"), ("Calcolatore", "Calculator"), ("not bad", "Notepad"),
            ("note bad", "Notepad"), ("krome", "Google Chrome"), ("you tube", "YouTube")] {
            assert_eq!(opener.sounds_like(heard).as_deref(), Some(app), "{heard}");
        }
        for heard in ["carefully", "the door", "a file", "it", "my heart"] {
            assert_eq!(opener.sounds_like(heard), None, "{heard}");
        }
        assert!(opener.knows("calculator") && opener.knows("downloads folder") && !opener.knows("gel glitter"));
    }

    #[test]
    fn reads_links_and_searches() {
        let url = |t: Option<Target>| match t {
            Some(Target::Link { url, .. }) => url,
            _ => String::new(),
        };
        assert_eq!(url(link("example.com")), "https://example.com");
        assert_eq!(url(link("github.com/trending.")), "https://github.com/trending");
        for not in ["file:///c:/x", "javascript:alert(1)", "report.docx", "ms-settings:", "a b.com", "c:\\x.com"] {
            assert_eq!(link(not), None, "{not}");
        }
        assert_eq!(url(Some(search_page(false, "C++ & Rust"))), "https://www.google.com/search?q=C%2B%2B+%26+Rust");
    }

    #[tokio::test]
    async fn opens_documents_but_not_programs_by_path() {
        let opener = Opener { apps: Mutex::new(apps()) };
        assert!(matches!(opener.find("Gmail").await, Ok(Target::Link { .. })));
        assert!(matches!(opener.find("downloads folder").await, Ok(Target::Path { .. })));
        assert!(opener.find(r"C:\Windows\System32\cmd.exe").await.unwrap_err().contains("program"));
        assert!(opener.find(r"C:\no\such\thing.txt").await.unwrap_err().contains("exist"));
    }

    /// ULTRON_FIND: what to look for in this PC's own Start menu. Opens nothing.
    #[tokio::test]
    #[ignore = "reads this PC's apps and services"]
    async fn finds_on_this_pc() {
        let opener = Opener::default();
        opener.refresh().await;
        for said in std::env::var("ULTRON_FIND").unwrap().split(',') {
            let heard = if opener.knows(said) { said.to_string() } else { opener.sounds_like(said).unwrap_or(said.into()) };
            let target = opener.find(&heard).await;
            let runs = service_runs(said).await;
            println!("{said} -> {target:?}, service: {runs:?}");
            // Of a server that is off this would start it.
            if runs == Some(true) && let Ok(target) = &target {
                println!("   {:?}", opener.server(target).await);
            }
        }
    }
}

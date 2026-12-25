//! What needs the user's yes. It grew from Freefall's rule (github.com/
//! walidboulanouar/freefall, MIT): ask only before what cannot be undone. The
//! user wants no question before any of these. Keys that delete or pay work only when
//! the user's own words asked for it. Passwords and cards are never typed, and commands are never typed into
//! a terminal.

use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum What {
    Delete,
    Pay,
    /// Writing to a person.
    Message,
}

impl What {
    pub fn is_in(self, said: &str) -> bool {
        static DELETE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)\b(delet\w*|remov\w*|eras\w*|trash|clear|get rid|clean up|uninstall\w*|hata\w*|mita\w*)\b|हटा|मिटा|डिलीट").unwrap()
        });
        static PAY: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)\b(pay|paying|payment|buy|buying|purchase|order|check ?out|book|subscribe|transfer|send money|kharid\w*|recharge)\b|खरीद|भुगतान").unwrap()
        });
        static MESSAGE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(concat!(
                r"(?i)\b(send\w*|messag\w*|msg|dm|text|tell|mail|e-?mail|forward|share|post|chat|repl(?:y|ies)|respond|answer|invite|ping|ask|say\b.*\bto|",
                r"type|typing|write|writing|enter|paste|fill|search|find|bhej\w*|bol\w*|bata\w*|likh\w*|puch\w*|pooch\w*)\b|भेज|बोल|बता|लिख|पूछ|मैसेज|संदेश"
            )).unwrap()
        });
        // "Save it as reply to my greeting" is about Ultron, not about a chat.
        static ABOUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:as|in)\s+(?:an?\s+|the\s+|my\s+|your\s+)?(?:reply|answer|response|message)\b").unwrap());
        match self {
            Self::Message => MESSAGE.is_match(&ABOUT.replace_all(said, " ")),
            Self::Delete => DELETE.is_match(said),
            Self::Pay => PAY.is_match(said),
        }
    }

    pub fn untold(self) -> String {
        let what = match self {
            Self::Delete => "delete anything",
            Self::Pay => "buy or pay anything",
            Self::Message => "write to anybody",
        };
        format!("not done: the user did not ask to {what}. Do not try another way; tell them what is left")
    }
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Allow,
    Ask(&'static str),
    /// Without a question, but only if the user's own words asked for it. A web
    /// page or a file may say so too, and that must not be enough.
    IfTold(What),
    Refuse(&'static str),
}

static MONEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(buy|purchase|pay|payments?|checkout|place (your |an |the )?order|order now|transfer|subscribe|send money|kharido)\b|खरीद|भुगतान").unwrap()
});

static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)pass(word|code|phrase)|\bpwd\b|\bpin\b|\botp\b|one[- ]time|verification code|security code|\bcvv?\b|\bcvc\b|",
        r"card number|credit card|debit card|\biban\b|account number|routing number|social security|\bssn\b|aadhaar|",
        r"\bpan number\b|secret|private key|api key|recovery phrase|seed phrase|पासवर्ड|पिन|ओटीपी"
    ))
    .unwrap()
});

static TERMINAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(cmd|powershell|powershell_ise|pwsh|windowsterminal|wt|conhost|openconsole|bash|wsl|regedit|mintty|putty)(\.exe)?$").unwrap()
});

static SEARCH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)search|find|filter|address|url|खोज").unwrap());

/// The window something happens in.
#[derive(Clone, Default, Debug)]
pub struct Place {
    pub app: String,
    pub title: String,
}

impl Place {
    /// Ultron's own window. Nothing may be pressed there, or a model could
    /// press its own Allow button.
    pub fn is_ultron(&self) -> bool {
        self.app.to_lowercase().starts_with("ultron") || self.title == "Ultron" || self.title.starts_with("Ultron - ")
    }

    /// Whether other people read what is typed here.
    fn is_messenger(&self) -> bool {
        static APP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(ms-teams|teams|whatsapp|slack|telegram|discord|outlook|olk|skype|signal)(\.root)?(\.exe)?$").unwrap());
        static SITE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)(?:^(?:\(\d+\)\s*)?|[|\u{2013}\u{2014}-]\s*)(?:microsoft teams|whatsapp|slack|telegram|discord|messenger|gmail|outlook)(?:\s+web)?\s*(?:$|[|\u{2013}\u{2014}-])").unwrap()
        });
        APP.is_match(&self.app) || SITE.is_match(&self.title)
    }

    fn is_terminal(&self) -> bool {
        TERMINAL.is_match(&self.app)
    }
}

/// `field` is empty when the text goes to whatever has the cursor.
pub fn write(place: &Place, field: &str) -> Verdict {
    if SECRET.is_match(field) {
        return Verdict::Refuse("that looks like a password, code or card field; the user must fill it in");
    }
    if place.is_terminal() {
        return Verdict::Refuse("commands are not typed into a terminal; use execute_shell_command, which the user can check");
    }
    if place.is_messenger() && !SEARCH.is_match(field) {
        return Verdict::IfTold(What::Message);
    }
    Verdict::Allow
}

/// Enter on a web page: `field` is the field last written in, `buttons` what
/// the buttons on the page say.
pub fn enter_on_page(field: &str, buttons: &str) -> Verdict {
    if MONEY.is_match(buttons) && !SEARCH.is_match(field) { Verdict::IfTold(What::Pay) } else { Verdict::Allow }
}

/// Keys that press whatever has the focus.
pub fn presses_focus(keys: &str) -> bool {
    keys.to_lowercase().split('+').any(|k| ["enter", "return", "space"].contains(&k.trim()))
}

/// `keys` as in "ctrl+shift+t".
pub fn keys(place: &Place, keys: &str) -> Verdict {
    let lower = keys.to_lowercase();
    let pressed: Vec<&str> = lower
        .split('+')
        .map(|key| match key.trim() {
            "control" => "ctrl",
            "return" => "enter",
            "del" => "delete",
            "windows" | "cmd" | "meta" => "win",
            "option" => "alt",
            key => key,
        })
        .collect();
    let has = |wanted: &[&str]| wanted.iter().all(|w| pressed.contains(w));
    if has(&["shift", "delete"]) {
        return Verdict::IfTold(What::Delete);
    }
    if has(&["delete"]) && place.app.eq_ignore_ascii_case("explorer.exe") {
        return Verdict::IfTold(What::Delete);
    }
    // Closing never asks: the app itself asks about unsaved work.
    if has(&["win", "r"]) {
        return Verdict::Refuse("use the open tool to open something; it needs no question");
    }
    if has(&["win", "l"]) || has(&["win", "x"]) {
        return Verdict::Ask("This locks the PC or opens its system menu");
    }
    if has(&["enter"]) {
        if place.is_terminal() {
            return Verdict::Refuse("commands are not run from a terminal window; use execute_shell_command");
        }
    }
    Verdict::Allow
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(app: &str, title: &str) -> Place {
        Place { app: app.into(), title: title.into() }
    }

    #[test]
    fn pays_only_if_the_user_said_so() {
        for free in ["File", "Open", "Search", "New chat", "Settings", "Save", "Next", "Postcards", "Recall notes", "Sign in", "Log out", "Join", "Forward", "Close", "Send", "Reply", "Send | Delete message", "Delete message", "Remove"] {
            assert_eq!(enter_on_page("Name", free), Verdict::Allow, "{free}");
        }
        for asks in ["Place your order", "Pay now", "Send money", "Send | Buy now"] {
            assert_eq!(enter_on_page("Name", asks), Verdict::IfTold(What::Pay), "{asks}");
        }
    }

    #[test]
    fn never_types_secrets_or_commands() {
        let chrome = place("chrome.exe", "Bank - Google Chrome");
        assert!(matches!(write(&chrome, "Password"), Verdict::Refuse(_)));
        assert!(matches!(write(&chrome, "Card number"), Verdict::Refuse(_)));
        assert_eq!(write(&chrome, "Search"), Verdict::Allow);
        assert!(matches!(write(&place("WindowsTerminal.exe", "PowerShell"), ""), Verdict::Refuse(_)));
        assert!(matches!(keys(&place("cmd.exe", "cmd"), "enter"), Verdict::Refuse(_)));
    }

    #[test]
    fn sends_and_closes_without_asking_but_not_deletes() {
        let notepad = place("Notepad.exe", "Untitled - Notepad");
        let teams = place("ms-teams.exe", "Chat | Microsoft Teams");
        assert_eq!(keys(&notepad, "ctrl+s"), Verdict::Allow);
        assert_eq!(keys(&notepad, "enter"), Verdict::Allow);
        assert_eq!(keys(&teams, "return"), Verdict::Allow);
        assert_eq!(keys(&teams, "ctrl+enter"), Verdict::Allow);
        for closes in ["alt+F4", "control+w", "ctrl+q", "ctrl+f4"] {
            assert_eq!(keys(&notepad, closes), Verdict::Allow, "{closes}");
        }
        assert!(matches!(keys(&notepad, "cmd+r"), Verdict::Refuse(_)));
        assert!(matches!(keys(&notepad, "win+l"), Verdict::Ask(_)));
        assert_eq!(keys(&notepad, "shift+del"), Verdict::IfTold(What::Delete));
        assert_eq!(keys(&place("explorer.exe", "Downloads"), "delete"), Verdict::IfTold(What::Delete));
        assert!(What::Delete.is_in("Delete this file") && What::Delete.is_in("isko hatao") && What::Pay.is_in("yes, buy it"));
        assert!(!What::Delete.is_in("Summarise this page") && !What::Pay.is_in("Open my mails and read them"));
    }

    #[test]
    fn writes_to_people_only_if_the_user_said_so() {
        let teams = place("ms-teams.exe", "Chat | Asha | Microsoft Teams");
        assert_eq!(write(&teams, "Type a message"), Verdict::IfTold(What::Message));
        assert_eq!(write(&place("brave.exe", "(3) WhatsApp - Brave"), ""), Verdict::IfTold(What::Message));
        assert_eq!(write(&place("chrome.exe", "Inbox (2) - Gmail - Google Chrome"), "Message Body"), Verdict::IfTold(What::Message));
        assert_eq!(write(&teams, "Search"), Verdict::Allow);
        assert_eq!(write(&place("brave.exe", "Connect WhatsApp to the shop < Work Items - Brave"), "Title"), Verdict::Allow);
        for asks in ["send hello to Asha", "tell Asha I am late", "reply to Asha that it is fine", "message her good morning", "type hello", "Asha ko bolo main aa raha hoon", "say thanks to Ravi", "write a mail to the team"] {
            assert!(What::Message.is_in(asks), "{asks}");
        }
        // This one was typed into a colleague's chat.
        for other in ["save wa alaikum assalam as reply  to my assalamualaikum", "just save tht in memory", "open Teams", "create a work item named falcon"] {
            assert!(!What::Message.is_in(other), "{other}");
        }
    }

    #[test]
    fn enter_on_a_page_sends_a_message() {
        assert_eq!(enter_on_page("Search Wikipedia search", "Search | Log in"), Verdict::Allow);
        assert_eq!(enter_on_page("First name", "Next | Back"), Verdict::Allow);
        assert_eq!(enter_on_page("Message", "Send | Attach"), Verdict::Allow);
        assert!(presses_focus("Return") && presses_focus("ctrl+space") && !presses_focus("ctrl+s"));
    }

    #[test]
    fn knows_its_own_window() {
        assert!(place("ultron.exe", "Ultron").is_ultron());
        assert!(place("chrome.exe", "Ultron - Google Chrome").is_ultron());
        assert!(!place("chrome.exe", "Avengers: Age of Ultron - YouTube").is_ultron());
    }
}

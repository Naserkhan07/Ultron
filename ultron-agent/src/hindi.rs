//! How Hindi is pronounced, for the Hindi voice: words in either script become
//! the sounds it was trained on. Hindi is written almost as it is spoken; the
//! one thing to work out, the unwritten "a", `hinglish` knows already.

use std::sync::LazyLock;

use regex::Regex;

use crate::hinglish::{self, Sound};

/// Numbers up to a hundred have a word of their own each.
const NUMBERS: &str = "शून्य एक दो तीन चार पाँच छह सात आठ नौ दस ग्यारह बारह तेरह चौदह पंद्रह सोलह सत्रह अठारह उन्नीस \
    बीस इक्कीस बाईस तेईस चौबीस पच्चीस छब्बीस सत्ताईस अट्ठाईस उनतीस तीस इकतीस बत्तीस तैंतीस चौंतीस पैंतीस छत्तीस सैंतीस अड़तीस उनतालीस \
    चालीस इकतालीस बयालीस तैंतालीस चवालीस पैंतालीस छियालीस सैंतालीस अड़तालीस उनचास पचास इक्यावन बावन तिरपन चौवन पचपन छप्पन सत्तावन अट्ठावन उनसठ \
    साठ इकसठ बासठ तिरसठ चौंसठ पैंसठ छियासठ सड़सठ अड़सठ उनहत्तर सत्तर इकहत्तर बहत्तर तिहत्तर चौहत्तर पचहत्तर छिहत्तर सतहत्तर अठहत्तर उनासी \
    अस्सी इक्यासी बयासी तिरासी चौरासी पचासी छियासी सत्तासी अट्ठासी नवासी नब्बे इक्यानवे बानवे तिरानवे चौरानवे पचानवे छियानवे सत्तानवे अट्ठानवे निन्यानवे";

fn number(n: u64) -> String {
    let words: Vec<&str> = NUMBERS.split_whitespace().collect();
    if n < 100 {
        return words[n as usize].into();
    }
    let (size, name) = [(10_000_000, "करोड़"), (100_000, "लाख"), (1_000, "हज़ार"), (100, "सौ")].into_iter().find(|(size, _)| n >= *size).expect("n is at least 100");
    let rest = if n % size == 0 { String::new() } else { format!(" {}", number(n % size)) };
    format!("{} {name}{rest}", number(n / size))
}

fn consonant(letter: char) -> &'static str {
    match letter {
        'क' => "k", 'ख' => "kʰ", 'ग' => "ɡ", 'घ' => "ɡʰ", 'ङ' => "ŋ", 'च' => "c", 'छ' => "cʰ", 'ज' => "ɟ", 'झ' => "ɟʰ", 'ञ' => "ɲ",
        'ट' => "ʈ", 'ठ' => "ʈʰ", 'ड' => "ɖ", 'ढ' => "ɖʰ", 'ण' => "ɳ", 'त' => "t", 'थ' => "tʰ", 'द' => "d", 'ध' => "dʰ", 'न' => "n",
        'प' => "p", 'फ' => "pʰ", 'ब' => "b", 'भ' => "bʰ", 'म' => "m", 'य' => "j", 'र' => "ɾ", 'ल' | 'ळ' => "l", 'व' => "ʋ",
        'श' | 'ष' => "ʃ", 'स' => "s", 'ह' => "h", '\u{958}' => "q", '\u{959}' => "x", '\u{95a}' => "ɣ", '\u{95b}' => "z", '\u{95c}' => "ɽ",
        '\u{95d}' => "ɽʰ", '\u{95e}' => "f",
        _ => "",
    }
}

fn vowel(letter: Option<char>) -> &'static str {
    match letter {
        None | Some('अ') => "ə",
        Some('आ' | 'ा') => "aː",
        Some('इ' | 'ि') => "ɪ",
        Some('ई' | 'ी') => "iː",
        Some('उ' | 'ु') => "ʊ",
        Some('ऊ' | 'ू') => "uː",
        Some('ऋ' | 'ृ') => "ɾɪ",
        Some('ए' | 'े') => "eː",
        Some('ऐ' | 'ै') => "ɛː",
        Some('ओ' | 'ो') => "oː",
        Some('औ' | 'ौ') => "ɔː",
        Some('ऑ' | 'ॉ') => "ɔː",
        Some(_) => "e",
    }
}

fn hindi_word(word: &str) -> String {
    // Spoken otherwise than written.
    match word {
        "यह" => return "jˈeː".into(),
        "वह" => return "ʋˈoː".into(),
        _ => {}
    }
    let sounds: Vec<Sound> = hinglish::sounds(word);
    let long = |s: &Sound| s.spoken && vowel(s.vowel).ends_with('ː');
    let stressed = sounds.iter().position(long).or_else(|| sounds.iter().position(|s| s.spoken));
    let mut out = String::new();
    for (at, sound) in sounds.iter().enumerate() {
        out += sound.letter.map_or("", consonant);
        if sound.spoken {
            if Some(at) == stressed {
                out.push('ˈ');
            }
            out += match vowel(sound.vowel) {
                // The short "a" opens where it is stressed.
                "ə" if Some(at) == stressed => "ʌ",
                other => other,
            };
        }
        if sound.nasal {
            out += match sounds.get(at + 1).and_then(|n| n.letter) {
                None => "\u{303}",
                Some('प' | 'फ' | 'ब' | 'भ' | 'म') => "m",
                Some('क' | 'ख' | 'ग' | 'घ') => "ŋ",
                Some('ट' | 'ठ' | 'ड' | 'ढ') => "ɳ",
                Some('च' | 'छ' | 'ज' | 'झ') => "ɲ",
                Some(_) => "n",
            };
        }
    }
    out
}

/// A word in Latin letters that is no known one, by how Hinglish and names are
/// usually written.
fn latin_word(word: &str) -> String {
    const RULES: [(&str, &str); 52] = [
        ("tion", "ʃən"), ("chh", "cʰ"), ("igh", "aːɪ"), ("sh", "ʃ"), ("ch", "c"), ("kh", "kʰ"), ("gh", "ɡʰ"), ("jh", "ɟʰ"), ("th", "tʰ"), ("dh", "dʰ"),
        ("ph", "f"), ("bh", "bʰ"), ("ck", "k"), ("qu", "kʋ"), ("aa", "aː"), ("ee", "iː"), ("ea", "iː"), ("oo", "uː"), ("ai", "ɛː"), ("ay", "eː"),
        ("au", "ɔː"), ("aw", "ɔː"), ("ou", "aːʊ"), ("ow", "oː"), ("oa", "oː"), ("a", "ə"), ("b", "b"), ("c", "k"), ("d", "ɖ"), ("e", "e"), ("f", "f"),
        ("g", "ɡ"), ("h", "h"), ("i", "ɪ"), ("j", "ɟ"), ("k", "k"), ("l", "l"), ("m", "m"), ("n", "n"), ("o", "oː"), ("p", "p"), ("q", "k"), ("r", "ɾ"),
        ("s", "s"), ("t", "ʈ"), ("u", "ʊ"), ("v", "ʋ"), ("w", "ʋ"), ("x", "ks"), ("y", "iː"), ("z", "z"), ("é", "eː"),
    ];
    const LETTERS: [&str; 26] = ["eː", "biː", "siː", "ɖiː", "iː", "ef", "ɟiː", "ecʰ", "aːɪ", "ɟeː", "keː", "el", "em", "en", "oː", "piː", "kjuː", "aːɾ", "es", "ʈiː", "juː",
        "ʋiː", "ɖəbljuː", "eks", "ʋaːɪ", "zeɖ"];
    // PC, USB: letter by letter.
    if word.len() <= 4 && word.len() > 1 && word.bytes().all(|b| b.is_ascii_uppercase()) {
        return word.bytes().map(|b| LETTERS[usize::from(b - b'A')]).collect::<Vec<_>>().join(" ");
    }
    let lower = word.to_lowercase();
    let mut rest = lower.as_str();
    let mut out = String::new();
    while let Some(first) = rest.chars().next() {
        // Brave, notes: the last e is silent, a last a is long.
        if rest == "e" && lower.len() > 3 {
            break;
        }
        if rest == "a" {
            out += "aː";
            break;
        }
        match RULES.iter().find(|(spelt, _)| rest.starts_with(spelt)) {
            Some((spelt, sound)) => {
                out += sound;
                rest = &rest[spelt.len()..];
            }
            None => rest = &rest[first.len_utf8()..],
        }
    }
    match out.char_indices().find(|(_, c)| "aeiouəɪʊɔɛ".contains(*c)) {
        Some((at, _)) => format!("{}ˈ{}", &out[..at], &out[at..]),
        None => out,
    }
}

/// Hindi for a voice that reads Hindi letters: words typed in Latin letters and
/// numbers are written as they are spoken. English words stay as they are.
pub fn written(text: &str) -> String {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+(?:,\d+)*(?:\.\d+)?|[A-Za-z']+|%").unwrap());
    let text: String = text.chars().map(|c| if ('०'..='९').contains(&c) { char::from(b'0' + (c as u32 - '०' as u32) as u8) } else { c }).collect();
    let digits = |n: &str| n.chars().filter_map(|d| d.to_digit(10)).map(|d| number(d.into())).collect::<Vec<_>>().join(" ");
    let said = WORD.replace_all(&text, |m: &regex::Captures| {
        let word = &m[0];
        if word == "%" {
            return " प्रतिशत".to_string();
        }
        if !word.starts_with(|c: char| c.is_ascii_digit()) {
            return hinglish::devanagari(word).unwrap_or(word).to_string();
        }
        let (whole, part) = word.split_once('.').unwrap_or((word, ""));
        // Too long to be an amount: a telephone number.
        let whole = match whole.replace(',', "") {
            n if n.len() > 9 || (n.len() > 1 && n.starts_with('0')) => digits(&n),
            n => n.parse().map(number).unwrap_or(n),
        };
        // "5baje" are two words.
        let after = text[m.get(0).map_or(0, |m| m.end())..].starts_with(char::is_alphabetic);
        format!("{whole}{}{}", if part.is_empty() { String::new() } else { format!(" दशमलव {}", digits(part)) }, if after { " " } else { "" })
    });
    said.into_owned()
}

/// The sounds of a text, sentence by sentence.
pub fn sounds(text: &str) -> Vec<Vec<i32>> {
    let mut sentences = vec![String::new()];
    let mut word = String::new();
    let end_word = |word: &mut String, out: &mut String| {
        if word.is_empty() {
            return;
        }
        let said = if let Ok(n) = word.parse::<u64>() {
            number(n).split(' ').map(hindi_word).collect::<Vec<_>>().join(" ")
        } else if word.starts_with(|c: char| ('\u{900}'..='\u{97f}').contains(&c)) {
            hindi_word(word)
        } else if let Some(hindi) = hinglish::devanagari(word) {
            hindi_word(hindi)
        } else {
            latin_word(word)
        };
        if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
        *out += &said;
        word.clear();
    };
    let mut before = ' ';
    let text: String = text.chars().map(|c| if ('०'..='९').contains(&c) { char::from(b'0' + (c as u32 - '०' as u32) as u8) } else { c }).collect();
    let mut all = text.chars().peekable();
    while let Some(c) = all.next() {
        let out = sentences.last_mut().expect("there is always one");
        let digit = c.is_ascii_digit();
        // "5baje" are two words, "1,000" is one number.
        if !word.is_empty() && before.is_ascii_digit() != digit && c.is_alphanumeric() {
            end_word(&mut word, out);
        }
        let next = all.peek().copied().unwrap_or(' ');
        if c == ',' && before.is_ascii_digit() && next.is_ascii_digit() {
            continue;
        }
        if c.is_alphanumeric() || (('\u{900}'..='\u{963}').contains(&c)) {
            word.push(c);
        } else {
            end_word(&mut word, out);
            match c {
                '%' => *out += " prətɪʃˈʌt",
                '।' | '.' | '!' | '?' | '\n' if !next.is_ascii_digit() => {
                    if !out.is_empty() {
                        out.push(if c == '?' || c == '!' { c } else { '.' });
                        sentences.push(String::new());
                    }
                }
                ',' | ';' | ':' if !next.is_ascii_digit() && !out.is_empty() => out.push(','),
                _ => {}
            }
        }
        before = c;
    }
    end_word(&mut word, sentences.last_mut().expect("there is always one"));
    sentences.retain(|s| s.chars().any(char::is_alphabetic));
    sentences.iter().map(|s| s.chars().map(|c| c as i32).collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> String {
        sounds(text).iter().map(|s| s.iter().filter_map(|&c| char::from_u32(c as u32)).collect::<String>()).collect::<Vec<_>>().join(" | ")
    }

    #[test]
    fn writes_typed_hindi_in_hindi_letters() {
        assert_eq!(written("Aapki meeting 5baje hai, kal 1,250 ka bill."), "आपकी मीटिंग पाँच बजे है, कल एक हज़ार दो सौ पचास का bill.");
        assert_eq!(written("बैटरी 45% है, 2.5 GB"), "बैटरी पैंतालीस प्रतिशत है, दो दशमलव पाँच GB");
    }

    #[test]
    fn numbers_have_their_words() {
        assert_eq!(NUMBERS.split_whitespace().count(), 100);
        assert_eq!(number(25), "पच्चीस");
        assert_eq!(number(1_250), "एक हज़ार दो सौ पचास");
        assert_eq!(said("1,000"), said("एक हज़ार"));
    }

    #[test]
    fn both_scripts_sound_the_same() {
        assert_eq!(said("मैं आपको कल याद दिलाऊँगा।"), "mɛ\u{2d0}\u{303}".replace("ɛ", "ˈɛ") + &said("x मैं आपको कल याद दिलाऊँगा।")[said("x मैं").len()..]);
        assert_eq!(said("kal subah 5 baje"), said("कल सुबह पाँच बजे"));
        assert_eq!(sounds("एक। दो? तीन").len(), 3);
        assert!(sounds(" ... ").is_empty());
        assert!(said("USB").contains(' '));
    }
}

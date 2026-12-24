//! Hindi as people type it. The live recogniser writes everything it hears in
//! Devanagari, English too. Here is told which of the two was spoken, and
//! Hindi is put into the Latin letters that Hinglish is written in.

use std::{collections::HashMap, sync::LazyLock};

/// Small words that only Hindi has. Nearly every sentence holds one.
const HINDI: &str = "है हैं हूँ हूं हो था थी थे का के की को से में मे मैं ने पर पे ये यह वो वह इस उस इसे उसे इसको उसको इसका उसका \
    मेरा मेरी मेरे मुझे मुझको मोहे तुम तुम्हारा आप आपका अपना अपनी हम हमारा क्या क्यों कैसे कैसा कैसी कैजा कब कहाँ कहां कौन कितना कितने \
    कर करो करना करके करदो करते किया दो देना दे दिया लो ले लेना खोलो खोल खोलना कोलो कॉलो खोलकर चलाओ चलाना चला चालू बंद बन्द बताओ बता \
    दिखाओ दिखा लिखो लिख भेजो भेज हटाओ हटा बनाओ बना ढूंढो ढूँढो सुनाओ सुना रुको रुक बोलो बजाओ लगाओ जाओ जा आज कल अभी नहीं नही मत बहुत \
    थोड़ा कम ज्यादा ज़्यादा अच्छा ठीक भी तो ही रहा रही रहे गया गई गाना सुबह शाम रात बाद पहले याद बारे साथ लिए सब कुछ वाला वाली और";

/// Small English words as the recogniser spells them.
const ENGLISH: &str = "द दि ए एन एंड एण्ड इन ऑन ऑफ फॉर फोर टू ऑफ़ फ्रॉम विथ विद एट इज आर वाज विल कैन माय माइ माई आई यू योर यौर इट \
    दिस दैट व्हाट वाट वॉट हाउ व्हेयर व्हेन हू व्हाई ओपन क्लोज प्लीज नॉट डू डोंट मेक क्रिएट क्राइट सर्च सच राइट प्ले शो मी गिव टेल बी हैव";

/// Hindi words whose usual spelling no rule gives, and English ones used in Hindi.
const SPELT: &str = "है hai|हैं hain|हूँ hoon|हूं hoon|हो ho|और aur|में mein|मे mein|मैं main|क्या kya|क्यों kyon|यह yeh|ये ye|वह woh|वो wo|\
    नहीं nahi|नही nahi|बहुत bahut|सुबह subah|कैजा kaisa|मोहे mujhe|कोलो kholo|कॉलो kholo|नौ nau|छह chhe|आठ aath|सात saat|पाँच paanch|पांच paanch|\
    बजे baje|बाजे baje|मुझे mujhe|तुम्हारा tumhara|हमारा hamara|आपका aapka|अपना apna|वाला wala|वाली wali|पे pe|कहाँ kahan|कहां kahan|\
    ज्यादा zyada|ज़्यादा zyada|थोड़ा thoda|अच्छा achha|फिर phir|गाना gaana|दिलना dilana|\
    क्रोम Chrome|यूट्यूब YouTube|गूगल Google|व्हाट्सएप WhatsApp|व्हाट्सऐप WhatsApp|वॉट्सऐप WhatsApp|इंस्टाग्राम Instagram|फेसबुक Facebook|\
    जीमेल Gmail|टीम्स Teams|नोटपैड Notepad|एक्सेल Excel|वर्ड Word|स्पॉटिफाई Spotify|टेलीग्राम Telegram|विंडोज Windows|विंडो window|अल्ट्रॉन Ultron|\
    अल्ट्रोन Ultron|लैपटॉप laptop|कंप्यूटर computer|कम्प्यूटर computer|मोबाइल mobile|फोन phone|फ़ोन phone|माउस mouse|कीबोर्ड keyboard|स्क्रीन screen|\
    बटन button|क्लिक click|डबल double|राइट right|लेफ्ट left|फाइल file|फ़ाइल file|फाइल्स files|फोल्डर folder|फ़ोल्डर folder|डाउनलोड download|\
    डाउनलोड्स downloads|अपलोड upload|डिलीट delete|सेव save|कॉपी copy|पेस्ट paste|प्रिंट print|ओपन open|क्लोज close|स्टार्ट start|स्टॉप stop|\
    वॉल्यूम volume|वोल्यूम volume|म्यूट mute|म्यूजिक music|म्यूज़िक music|वीडियो video|फोटो photo|फ़ोटो photo|कैमरा camera|सॉन्ग song|प्ले play|\
    पॉज pause|नेक्स्ट next|मीटिंग meeting|कॉल call|मैसेज message|मेसेज message|ईमेल email|मेल mail|रिमाइंडर reminder|अलार्म alarm|टाइम time|\
    मिनट minute|सेकंड second|ऑफिस office|ऑफ़िस office|मैनेजर manager|वेबसाइट website|इंटरनेट internet|वाईफाई WiFi|ब्लूटूथ Bluetooth|लिंक link|\
    टैब tab|सर्च search|पासवर्ड password|सेटिंग setting|सेटिंग्स settings|अपडेट update|इंस्टॉल install|रीस्टार्ट restart|शटडाउन shutdown|\
    बैटरी battery|चार्ज charge|स्लो slow|फास्ट fast|फ़ास्ट fast|न्यू new|प्रोजेक्ट project|कोड code|ऐप app|एप app|ऐप्स apps|गेम game|मूवी movie|\
    न्यूज न्यूज़ news|वेदर weather|टीम team|प्लीज please|थैंक्यू thank you|ओके okay|हेलो hello|हैलो hello|नंबर number|लिस्ट list|टेबल table|\
    डॉक्यूमेंट document|रिपोर्ट report|पीडीएफ PDF|पीपीटी PPT|पेज page|नाम naam|कम kam|रेड red|ब्लू blue|ग्रीन green|बैंक bank|टिकट ticket|फ्लाइट flight";

static SPELLING: LazyLock<HashMap<&str, &str>> =
    LazyLock::new(|| SPELT.split('|').filter_map(|pair| pair.trim().split_once(' ')).collect());

fn is_hindi_letter(c: char) -> bool {
    ('\u{900}'..='\u{97f}').contains(&c) && c != '।'
}

/// The parts of a text: words of Hindi letters, and what is between them.
fn parts(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut from = 0;
    let mut before = None;
    for (at, c) in text.char_indices() {
        let hindi = is_hindi_letter(c);
        if before.is_some_and(|b| b != hindi) {
            found.push(&text[from..at]);
            from = at;
        }
        before = Some(hindi);
    }
    found.push(&text[from..]);
    found
}

/// How sure it is that Hindi was spoken: above 0 it was, below 0 it was
/// English, and at 0 nothing tells.
pub fn leaning(text: &str) -> i32 {
    let count = |list: &str| parts(text).iter().filter(|w| list.split_whitespace().any(|known| known == **w)).count() as i32;
    count(HINDI) - count(ENGLISH)
}

/// In Latin letters, as one would type it.
pub fn roman(text: &str) -> String {
    let words = parts(text).into_iter().map(|part| {
        if part.starts_with(is_hindi_letter) {
            SPELLING.get(part).map_or_else(|| by_sound(part), |s| s.to_string())
        } else {
            part.replace('।', ".")
        }
    });
    words.collect()
}

fn consonant(c: char) -> Option<&'static str> {
    Some(match c {
        'क' => "k", 'ख' => "kh", 'ग' => "g", 'घ' => "gh", 'ङ' | 'ञ' | 'ण' | 'न' => "n",
        'च' => "ch", 'छ' => "chh", 'ज' => "j", 'झ' => "jh", 'ट' | 'त' => "t", 'ठ' | 'थ' => "th",
        'ड' | 'द' => "d", 'ढ' | 'ध' => "dh", 'प' => "p", 'फ' => "ph", 'ब' => "b", 'भ' => "bh",
        'म' => "m", 'य' => "y", 'र' => "r", 'ल' | 'ळ' => "l", 'व' => "v", 'श' | 'ष' => "sh", 'स' => "s", 'ह' => "h",
        '\u{958}' => "k", '\u{959}' => "kh", '\u{95a}' => "g", '\u{95b}' => "z", '\u{95c}' => "d", '\u{95d}' => "dh", '\u{95e}' => "f",
        _ => return None,
    })
}

/// A vowel by its sound: in the middle of a word, and at its end.
fn vowel(c: char) -> Option<(&'static str, &'static str)> {
    Some(match c {
        'अ' => ("a", "a"), 'आ' | 'ा' => ("aa", "a"), 'इ' | 'ि' => ("i", "i"), 'ई' | 'ी' => ("ee", "i"),
        'उ' | 'ु' => ("u", "u"), 'ऊ' | 'ू' => ("oo", "u"), 'ऋ' | 'ृ' => ("ri", "ri"), 'ए' | 'े' => ("e", "e"),
        'ऐ' | 'ै' => ("ai", "ai"), 'ओ' | 'ो' | 'ऑ' | 'ॉ' => ("o", "o"), 'औ' | 'ौ' => ("au", "au"), 'ऍ' | 'ॅ' => ("e", "e"),
        _ => return None,
    })
}

/// A consonant with the vowel after it. The unwritten "a" is `None`.
pub struct Sound {
    /// The consonant itself; none if the word or syllable begins with a vowel.
    pub letter: Option<char>,
    start: &'static str,
    pub vowel: Option<char>,
    joined: bool,
    pub nasal: bool,
    /// Whether a vowel is heard here.
    pub spoken: bool,
}

/// The sounds of a word in Hindi letters.
pub fn sounds(word: &str) -> Vec<Sound> {
    let mut sounds: Vec<Sound> = Vec::new();
    for c in word.chars() {
        if let Some(start) = consonant(c) {
            sounds.push(Sound { letter: Some(c), start, vowel: None, joined: false, nasal: false, spoken: true });
        } else if vowel(c).is_some() {
            // A sign belongs to the consonant before it, a letter stands alone.
            match sounds.last_mut().filter(|s| ('\u{93e}'..='\u{94c}').contains(&c) && s.vowel.is_none()) {
                Some(last) => last.vowel = Some(c),
                None => sounds.push(Sound { letter: None, start: "", vowel: Some(c), joined: false, nasal: false, spoken: true }),
            }
        } else if let Some(last) = sounds.last_mut() {
            match c {
                '\u{94d}' => last.joined = true,
                '\u{902}' | '\u{901}' => last.nasal = true,
                '\u{93c}' => {
                    last.start = match last.start { "j" => "z", "ph" => "f", other => other };
                    last.letter = last.letter.map(|l| match l {
                        'क' => '\u{958}', 'ख' => '\u{959}', 'ग' => '\u{95a}', 'ज' => '\u{95b}', 'ड' => '\u{95c}', 'ढ' => '\u{95d}', 'फ' => '\u{95e}',
                        other => other,
                    });
                }
                _ => {}
            }
        }
    }
    // The unwritten "a" is silent at the end, and between two spoken vowels.
    for sound in &mut sounds {
        sound.spoken = !sound.joined;
    }
    let count = sounds.len();
    for at in (0..count).rev() {
        if sounds[at].vowel.is_some() || sounds[at].nasal {
            continue;
        }
        let last = at + 1 == count && count > 1;
        let between = at > 0 && at + 1 < count && sounds[at - 1].spoken && sounds[at + 1].spoken && !sounds[at + 1].start.is_empty();
        if last || between {
            sounds[at].spoken = false;
        }
    }
    sounds
}

fn by_sound(word: &str) -> String {
    let sounds = sounds(word);
    let mut out = String::new();
    for (at, sound) in sounds.iter().enumerate() {
        out.push_str(sound.start);
        if sound.spoken {
            let next = sounds.get(at + 1);
            let (middle, end) = sound.vowel.and_then(vowel).unwrap_or(("a", "a"));
            // chalao, not chalaao.
            out.push_str(if next.is_none_or(|n| n.start.is_empty()) { end } else { middle });
        }
        if sound.nasal {
            out.push(if sounds.get(at + 1).is_some_and(|n| n.start.starts_with(['p', 'b'])) { 'm' } else { 'n' });
        }
    }
    out.extend(word.chars().filter(|c| ('०'..='९').contains(c)).map(|c| char::from(b'0' + (c as u32 - '०' as u32) as u8)));
    out
}

/// Words that are typed in Latin letters, back in Hindi ones.
pub fn devanagari(word: &str) -> Option<&'static str> {
    static BACK: LazyLock<HashMap<String, &str>> = LazyLock::new(|| {
        let mut all = HashMap::new();
        for word in HINDI.split_whitespace() {
            all.entry(roman(word).to_lowercase()).or_insert(word);
        }
        for (hindi, typed) in SPELLING.iter() {
            all.entry(typed.to_lowercase()).or_insert(*hindi);
        }
        // How people type them otherwise.
        for (typed, hindi) in [("nahin", "नहीं"), ("nhi", "नहीं"), ("hu", "हूँ"), ("hun", "हूँ"), ("kyu", "क्यों"), ("kyun", "क्यों"), ("mai", "मैं"), ("mera", "मेरा"), ("aapki", "आपकी"),
            ("aapke", "आपके"), ("diya", "दिया"), ("kiya", "किया"), ("gaya", "गया"), ("gayi", "गई"), ("raha", "रहा"), ("rahi", "रही"), ("tha", "था"), ("thi", "थी"), ("yeh", "यह"),
            ("ye", "ये"), ("woh", "वह"), ("wo", "वो"), ("sakta", "सकता"), ("sakte", "सकते"), ("hoga", "होगा"), ("hogi", "होगी"), ("karna", "करना"), ("chahiye", "चाहिए"), ("aap", "आप"),
            ("ka", "का"), ("ki", "की"), ("ke", "के"), ("ko", "को"), ("se", "से"), ("bhi", "भी"), ("aur", "और"), ("ek", "एक"), ("kal", "कल"), ("aaj", "आज"), ("abhi", "अभी"),
            ("dunga", "दूँगा"), ("doonga", "दूँगा"), ("yaad", "याद"), ("baje", "बजे"), ("subah", "सुबह"), ("shaam", "शाम"), ("raat", "रात"), ("dopahar", "दोपहर"), ("samay", "समय")]
        {
            all.insert(typed.into(), hindi);
        }
        all
    });
    BACK.get(&word.to_lowercase()).copied()
}

/// Whether a text is Hindi, in either script. Words that English has too do
/// not count.
pub fn is_hindi(text: &str) -> bool {
    const BOTH: &str = "the to is us do me par in so ho hi are main ab bad sab log band de le ki he she pe se us ke it on at has had no my all";
    let words: Vec<String> = text.split(|c: char| !c.is_alphanumeric() && !is_hindi_letter(c)).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    let written = words.iter().filter(|w| w.starts_with(is_hindi_letter)).count();
    let typed = words.iter().filter(|w| !BOTH.split(' ').any(|b| b == *w) && devanagari(w).is_some_and(|h| HINDI.split_whitespace().any(|k| k == h) || !SPELLING.contains_key(h))).count();
    written * 3 >= words.len().max(1) || (typed >= 2 && typed * 4 >= words.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All as the recogniser really wrote them.
    #[test]
    fn tells_hindi_from_english_in_the_same_letters() {
        for hindi in ["कल सुबह नौ बाजे मुझे मीटिंग के बारे में याद दिलना", "मेरा लैपटॉप बहुत स्लो चल रहा है।  इसको सीख करो", "वॉल्यूम कम करो",
            "क्रोम कोलो", "आज का मौसम कैसा है", "क्रोम कोलो और यूट्यूब पीई के श्रिया गाना चलाओ"] {
            assert!(leaning(hindi) > 0, "{hindi}");
        }
        for english in ["ओपन क्रोम एंड सर्च फॉर द वेदर इन हेडराब टोमोरो", "राइट आन ई मेल टू माय मैनेजर दैट आई विल बी टेन मिनट्स लेट टुडे",
            "मूव द माउस टू द स्टॉर्ट बटन एंड क्लिक ऑन इट", "व्हाट इज द टाइम", "क्राइट ए न्यू फाइल कॉल्ड बजट एंड एट द नंबर्स फ्रॉम यस्टेड",
            "ओपन माइ डाउनलोड्स फोर", "ओपन नोटपैड"] {
            assert!(leaning(english) < 0, "{english}");
        }
        assert_eq!(leaning(""), 0);
    }

    #[test]
    fn knows_hindi_in_latin_letters() {
        for hindi in ["Chrome khol diya hai.", "Main aapko kal subah yaad dila dunga.", "आज मौसम अच्छा है", "Aapki meeting 5 baje hai"] {
            assert!(is_hindi(hindi), "{hindi}");
        }
        for english in ["Opened Chrome.", "It is 5 to 6 in the main hall.", "I do not see the file on the desktop, so what now?", "Kal-El is Superman."] {
            assert!(!is_hindi(english), "{english}");
        }
    }

    #[test]
    fn writes_hindi_the_way_it_is_typed() {
        for (heard, typed) in [
            ("कल सुबह नौ बजे मुझे मीटिंग के बारे में याद दिलाना", "kal subah nau baje mujhe meeting ke baare mein yaad dilaana"),
            ("मेरा लैपटॉप बहुत स्लो चल रहा है। इसको ठीक करो", "mera laptop bahut slow chal raha hai. isko theek karo"),
            ("क्रोम खोलो और गाना चलाओ", "Chrome kholo aur gaana chalao"),
            ("आज का मौसम कैसा है", "aaj ka mausam kaisa hai"),
            ("वॉल्यूम कम करो", "volume kam karo"),
            ("Open नोटपैड", "Open Notepad"),
        ] {
            assert_eq!(roman(heard), typed);
        }
    }
}


use crate::pyre::*;
use crate::text::{HEH, YEH_KAF};

const FATHA: char = '\u{064e}';
const KASRA: char = '\u{0650}';
const DAMMA: char = '\u{064f}';
const SUKUN: char = '\u{0652}';
const SHADDA: char = '\u{0651}';
const TANWIN_FATH: char = '\u{064b}';
const TANWIN_DAMM: char = '\u{064c}';
const TANWIN_KASR: char = '\u{064d}';
const MADDA: char = '\u{0653}';
const HAMZA_ABOVE: char = '\u{0654}';
const DAGGER_ALEF: char = '\u{0670}';

fn is_mark(c: char) -> bool {
    matches!(c, FATHA | KASRA | DAMMA | SUKUN | SHADDA | TANWIN_FATH | TANWIN_DAMM | TANWIN_KASR | MADDA | HAMZA_ABOVE | DAGGER_ALEF)
}

fn tanwin_sound(c: char) -> Option<&'static str> {
    match c {
        TANWIN_FATH => Some("an"),
        TANWIN_DAMM => Some("on"),
        TANWIN_KASR => Some("en"),
        _ => None,
    }
}

fn vowel_mark(c: char) -> Option<&'static str> {
    match c {
        FATHA => Some("a"),
        KASRA => Some("e"),
        DAMMA => Some("o"),
        _ => None,
    }
}

fn consonant(c: char) -> Option<&'static str> {
    Some(match c {
        'ب' => "b", 'پ' => "p", 'ت' => "t", 'ث' => "s", 'ج' => "j", 'چ' => "C", 'ح' => "h", 'خ' => "x",
        'د' => "d", 'ذ' => "z", 'ر' => "r", 'ز' => "z", 'ژ' => ";", 'س' => "s", 'ش' => "S", 'ص' => "s",
        'ض' => "z", 'ط' => "t", 'ظ' => "z", 'ع' => "?", 'غ' => "q", 'ف' => "f", 'ق' => "q", 'ک' => "k",
        'ك' => "k", 'گ' => "g", 'ل' => "l", 'م' => "m", 'ن' => "n", 'ء' => "?", 'أ' => "?", 'إ' => "?",
        'ؤ' => "?", 'ئ' => "?", 'ة' => "t",
        _ => return None,
    })
}

pub const PHONEME_WORD: &str = r"^[A-Za-z?;\-]+$";

pub fn pronounce(spelling: &str) -> String {
    let spelling = strip(spelling);
    if search(PHONEME_WORD, &spelling.replace(' ', "")) {
        return spelling.to_string();
    }
    split_ws(&spelling.replace('\u{200c}', "")).iter().map(|w| pronounce_word(w)).collect::<Vec<_>>().join(" ")
}

fn ends_any(s: &str, e: &[&str]) -> bool {
    e.iter().any(|x| s.ends_with(x))
}

pub fn pronounce_word(word: &str) -> String {
    let word = translate_map(&translate_map(&nfkc(word), YEH_KAF), HEH);
    let mut letters: Vec<(char, String)> = Vec::new();
    for ch in word.chars() {
        if is_mark(ch) {
            if let Some(l) = letters.last_mut() {
                l.1.push(ch);
            }
        } else if ('\u{0600}'..='\u{06ff}').contains(&ch) {
            letters.push((ch, String::new()));
        }
    }
    let mut out = String::new();
    let n = letters.len();
    for i in 0..n {
        let (ch, ref marks) = letters[i];
        let vowel = marks.chars().find_map(vowel_mark).unwrap_or("");
        let tanwin = marks.chars().find_map(tanwin_sound);
        let first = i == 0;
        let last = i == n - 1;
        let prev_marks = if i > 0 { letters[i - 1].1.as_str() } else { "" };
        let prev_has_vowel = prev_marks.chars().any(|m| vowel_mark(m).is_some()) || ends_any(&out, &["A", "i", "u"]);
        let shadda = marks.contains(SHADDA);
        let madda = marks.contains(MADDA);
        let hamza = marks.contains(HAMZA_ABOVE);
        let dagger = marks.contains(DAGGER_ALEF);
        match ch {
            'آ' => out.push_str("?A"),
            'ا' => {
                if let Some(tw) = tanwin {
                    out.push_str(tw);
                } else if last && prev_marks.chars().any(|m| tanwin_sound(m).is_some()) {
                    // Silent trailing alef after tanwin on the preceding consonant (e.g. فَورًا)
                } else if madda || dagger {
                    if first { out.push('?'); }
                    out.push('A');
                } else if first {
                    out.push('?');
                    out.push_str(if vowel.is_empty() { "a" } else { vowel });
                } else {
                    if prev_marks.contains(FATHA) && out.ends_with('a') {
                        out.pop();
                    }
                    out.push('A');
                    out.push_str(vowel);
                }
            }
            'و' if tanwin.is_some() && !first => {
                out.push_str(if shadda { "vv" } else { "v" });
                out.push_str(tanwin.unwrap_or(""));
            }
            'ی' if tanwin.is_some() && !first => {
                out.push_str(if shadda { "yy" } else { "y" });
                out.push_str(tanwin.unwrap_or(""));
            }
            'و' => {
                if hamza && !first {
                    out.push('?');
                    out.push_str(vowel);
                } else if first || !vowel.is_empty() || shadda {
                    out.push_str(if shadda { "vv" } else { "v" });
                    out.push_str(vowel);
                } else if out.ends_with('a') && (marks.contains(SUKUN) || (!last && !"اآیو".contains(letters[i + 1].0))) {
                    out.pop();
                    out.push('o');
                } else if prev_marks.contains(DAMMA) && out.ends_with('o') {
                    let silent_xv = i > 0 && letters[i - 1].0 == 'خ' && letters.get(i + 1).is_some_and(|l| matches!(l.0, 'د' | 'ر' | 'ش'));
                    if !silent_xv {
                        out.pop();
                        out.push('u');
                    }
                } else if prev_marks.contains(DAMMA) {
                } else if prev_has_vowel {
                    out.push('v');
                } else {
                    out.push('u');
                }
            }
            'ی' => {
                if dagger {
                    out.push('A');
                } else if last && prev_marks.contains(DAGGER_ALEF) {
                    // Silent trailing alif-maqsura ی after dagger alef on preceding consonant (e.g. مُوسٰی, عِیسٰی)
                } else if hamza && !first {
                    out.push('?');
                    out.push_str(vowel);
                } else if first || !vowel.is_empty() || shadda {
                    out.push_str(if shadda { "yy" } else { "y" });
                    out.push_str(vowel);
                } else if prev_marks.contains(KASRA) && out.ends_with('e') {
                    out.pop();
                    out.push('i');
                } else if out.ends_with('a') && (marks.contains(SUKUN) || !last) {
                    out.pop();
                    out.push_str("ey");
                } else if prev_has_vowel && !last {
                    out.push('y');
                } else {
                    out.push('i');
                }
            }
            'ه' => {
                if last && hamza && !ends_any(&out, &["A", "i", "u"]) && !out.ends_with('h') {
                    if !out.ends_with('e') {
                        out.push('e');
                    }
                    out.push_str("ye");
                } else if last && marks.is_empty() && !ends_any(&out, &["A", "i", "u"]) && !out.ends_with('h') {
                    // In Persian, explicit fatha/damma before final ه («دَه», «نُه», «تَه», «مَه», «گُنَه») is a pronounced h, never «ae»/«oe».
                    if ends_any(&out, &["a", "o"]) {
                        out.push('h');
                    } else if !out.ends_with('e') {
                        out.push('e');
                    }
                } else {
                    out.push_str(if shadda { "hh" } else { "h" });
                    if dagger {
                        out.push('A');
                    } else {
                        out.push_str(tanwin.unwrap_or(vowel));
                    }
                }
            }
            _ => {
                if let Some(c) = consonant(ch) {
                    out.push_str(c);
                    if shadda {
                        out.push_str(c);
                    }
                    if let Some(tw) = tanwin {
                        out.push_str(tw);
                    } else if dagger {
                        out.push('A');
                    } else {
                        out.push_str(vowel);
                    }
                }
            }
        }
    }
    out
}

/// Returns true if `spelling` is a user-typed Finglish pronunciation (all ASCII letters/spaces/hyphens,
/// and NOT an internal Parsigo uppercase-phoneme code containing `A`, `S`, `C`, `?`, `;`).
/// Latin letters with accents that some people write Persian with («âzâdi», «žarfā», «šab»), as plain Finglish
pub fn plain_latin(spelling: &str) -> String {
    let mut out = String::new();
    for c in spelling.chars() {
        out.push_str(match c {
            'â' | 'ā' | 'á' | 'à' | 'ä' => "aa", 'Â' | 'Ā' | 'Á' => "Aa",
            'î' | 'ī' | 'í' => "ee", 'û' | 'ū' | 'ú' | 'ü' => "oo", 'ô' | 'ō' | 'ó' | 'ö' => "o", 'é' | 'è' | 'ê' | 'ē' => "e",
            'ž' => "zh", 'Ž' => "Zh", 'š' => "sh", 'Š' => "Sh", 'č' => "ch", 'Č' => "Ch", 'ğ' | 'ḡ' | 'ǧ' => "gh", 'Ğ' => "Gh",
            'ḵ' | 'ḫ' => "kh", 'ʿ' | 'ʾ' | '`' => "'",
            _ => {
                out.push(c);
                continue;
            }
        });
    }
    out
}

pub fn is_plain_finglish_spelling(spelling: &str) -> bool {
    let s = strip(spelling);
    if s.is_empty() {
        return false;
    }
    let has_alpha = s.chars().any(|c| c.is_ascii_alphabetic());
    let all_latin = s.chars().all(|c| c.is_ascii_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’'));
    let title = |w: &str| {
        let mut cs = w.chars();
        cs.next().is_some_and(|c| c.is_ascii_uppercase()) && cs.clone().count() >= 1 && cs.all(|c| !c.is_ascii_uppercase())
    };
    let all_upper = |w: &str| {
        let letters: Vec<char> = w.chars().filter(|c| c.is_ascii_alphabetic()).collect();
        letters.len() >= 2 && letters.iter().all(|c| c.is_ascii_uppercase())
    };
    let has_parsigo_caps = split_ws(s).iter().any(|w| {
        !title(w) && !all_upper(w) && w.chars().any(|c| matches!(c, 'A' | 'S' | 'C' | '?' | ';'))
    });
    has_alpha && all_latin && !has_parsigo_caps
}

/// Heuristic: returns true when a typed Latin text looks like Persian written in Finglish
/// (e.g. "salam chetori man khobam") rather than standard English prose.
pub fn looks_like_finglish(text: &str) -> bool {
    if text.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c)) {
        return false;
    }
    let words: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase())
        .collect();
    if words.is_empty() {
        return false;
    }
    const FINGLISH_CUES: &[&str] = &[
        "salam", "chetori", "chetor", "khob", "khoob", "khub", "khobam", "khoobam", "khubam",
        "kheyli", "kheili", "mikham", "mikhaham", "khana", "ketab", "mersi", "mamnoon", "mamnun",
        "khoda", "khodahafez", "emruz", "emrooz", "farda", "dirooz", "diruz", "inja", "onja",
        "oonja", "koja", "chera", "chi", "hast", "hastam", "hasti", "hastim", "nist", "nistam",
        "baraye", "bale", "areh", "doost", "dust", "daram", "dari", "darim", "irani", "farsi",
        "zaban", "zendegi", "omid", "azadi", "mardom", "shab", "rooz", "ruz", "sobh", "bekheir",
        "bekheyr", "lotfan", "bebakhshid", "moshkel", "komak", "khane", "khoone", "madar", "pedar",
        "baradar", "khahar", "bache", "madrese", "daneshgah", "moalem", "ostad", "refigh", "aziz",
        "delam", "shode", "shod", "mikonam", "mikoni", "mikone", "mikonim", "miram", "miri", "mire",
        "miam", "miyam", "behet", "behem", "vali", "chon", "bood", "bud", "shoma", "hame", "yek",
        "chahar", "panj", "shesh", "haft", "hasht", "hezar", "goft", "goftam", "raft", "raftam",
        "kard", "kardam", "khod", "khodam", "dige", "digar", "alan", "hala", "faghat", "hatman",
        "dorost", "ghalat", "bozorg", "koochik", "kuchik", "ziba", "ghashang", "khoobe", "khube",
    ];
    let mut hits = 0usize;
    let mut digraphs = 0usize;
    for w in &words {
        if FINGLISH_CUES.contains(&w.as_str()) {
            hits += 1;
        }
        if w.contains("kh") || w.contains("gh") || w.contains("zh") || w.ends_with("am") || w.ends_with("im") || w.ends_with("id") {
            digraphs += 1;
        }
    }
    hits >= 1 && (hits * 3 >= words.len() || hits >= 2 || digraphs * 2 >= words.len())
}

/// Converts a single Finglish word (Persian written in Latin letters) into Parsigo phonemes.
pub fn finglish_word_to_phonemes(raw: &str) -> String {
    let w = raw.trim().to_lowercase();
    let w: String = w.chars().filter(|c| c.is_ascii_alphabetic() || *c == '\'' || *c == '’').collect();
    if w.is_empty() {
        return String::new();
    }
    const COMMON: &[(&str, &str)] = &[
        ("salam", "salAm"), ("chetori", "Cetori"), ("chetor", "Cetor"),
        ("khob", "xub"), ("khoob", "xub"), ("khub", "xub"),
        ("khobam", "xubam"), ("khoobam", "xubam"), ("khubam", "xubam"),
        ("khobe", "xube"), ("khoobe", "xube"), ("khube", "xube"),
        ("kheyli", "xeyli"), ("kheili", "xeyli"), ("mikham", "mixAm"), ("mikhaham", "mixAham"),
        ("mikhay", "mixAy"), ("mikhastam", "mixAstam"), ("khana", "xAnA"), ("ketab", "ketAb"),
        ("mersi", "mersi"), ("mamnoon", "mamnun"), ("mamnun", "mamnun"),
        ("khoda", "xodA"), ("hafez", "hAfez"), ("khodahafez", "xodAhAfez"),
        ("emruz", "?emruz"), ("emrooz", "?emruz"), ("farda", "fardA"),
        ("dirooz", "diruz"), ("diruz", "diruz"), ("inja", "?injA"),
        ("onja", "?unjA"), ("oonja", "?unjA"), ("anja", "?AnjA"),
        ("koja", "kojA"), ("chera", "CerA"), ("chi", "Ci"), ("che", "Ce"),
        ("hast", "hast"), ("hastam", "hastam"), ("hasti", "hasti"), ("hastim", "hastim"), ("hastand", "hastand"),
        ("nist", "nist"), ("nistam", "nistam"), ("ast", "?ast"),
        ("baraye", "barAye"), ("baray", "barAye"), ("bale", "bale"), ("na", "na"),
        ("are", "?Are"), ("areh", "?Are"), ("doost", "dust"), ("dust", "dust"),
        ("daram", "dAram"), ("dari", "dAri"), ("dare", "dAre"), ("darim", "dArim"), ("darand", "dArand"),
        ("iran", "?irAn"), ("irani", "?irAni"), ("farsi", "fArsi"), ("zaban", "zabAn"),
        ("zendegi", "zendegi"), ("omid", "?omid"), ("azadi", "?AzAdi"), ("mardom", "mardom"),
        ("shab", "Sab"), ("rooz", "ruz"), ("ruz", "ruz"), ("sobh", "sobh"),
        ("bekheir", "bexeyr"), ("bekheyr", "bexeyr"), ("lotfan", "lotfan"),
        ("bebakhshid", "bebaxSid"), ("moshkel", "moSkel"), ("komak", "komak"),
        ("kar", "kAr"), ("khane", "xAne"), ("khoone", "xune"), ("khune", "xune"),
        ("madar", "mAdar"), ("pedar", "pedar"), ("baradar", "barAdar"), ("khahar", "xAhar"),
        ("bache", "baCCe"), ("madrese", "madrese"), ("daneshgah", "dAneSgAh"),
        ("moalem", "mo?allem"), ("ostad", "?ostAd"), ("refigh", "refiq"), ("aziz", "?aziz"),
        ("delam", "delam"), ("tang", "tang"), ("shode", "Sode"), ("shod", "Sod"),
        ("mikonam", "mikonam"), ("mikoni", "mikoni"), ("mikone", "mikone"), ("mikonim", "mikonim"),
        ("miram", "miram"), ("miri", "miri"), ("mire", "mire"), ("miam", "miyAm"), ("miyam", "miyAm"),
        ("behet", "behet"), ("behem", "behem"), ("ba", "bA"), ("be", "be"),
        ("az", "?az"), ("dar", "dar"), ("ke", "ke"), ("va", "va"), ("ya", "yA"),
        ("ama", "?ammA"), ("amma", "?ammA"), ("vali", "vali"), ("agar", "?agar"), ("age", "?age"),
        ("chon", "Con"), ("ta", "tA"), ("ro", "ro"), ("ra", "rA"),
        ("in", "?in"), ("on", "?un"), ("oon", "?un"), ("an", "?An"),
        ("man", "man"), ("to", "to"), ("oo", "?u"), ("u", "?u"), ("ma", "mA"), ("shoma", "SomA"), ("onha", "?unhA"), ("anha", "?AnhA"),
        ("hame", "hame"), ("yek", "yek"), ("ye", "ye"), ("do", "do"), ("se", "se"),
        ("chahar", "CahAr"), ("char", "CAr"), ("panj", "panj"), ("shesh", "SeS"), ("shish", "SiS"),
        ("haft", "haft"), ("hasht", "haSt"), ("noh", "noh"), ("dah", "dah"), ("sad", "sad"), ("hezar", "hezAr"),
        ("bood", "bud"), ("bud", "bud"), ("boodam", "budam"), ("budam", "budam"),
        ("goft", "goft"), ("goftam", "goftam"), ("raft", "raft"), ("raftam", "raftam"),
        ("kard", "kard"), ("kardam", "kardam"), ("khod", "xod"), ("khodam", "xodam"),
        ("dige", "dige"), ("digar", "digar"), ("alan", "?al?An"), ("hala", "hAlA"),
        ("faghat", "faqat"), ("hatman", "hatman"), ("dorost", "dorost"), ("ghalat", "qalat"),
        ("bozorg", "bozorg"), ("koochik", "kuCik"), ("kuchik", "kuCik"), ("ziba", "zibA"),
        ("ghashang", "qaSang"), ("tehran", "tehrAn"), ("shiraz", "SirAz"), ("tabriz", "tabriz"),
        ("esfahan", "?esfahAn"), ("mashhad", "maShad"), ("sistan", "sistAn"), ("baluchestan", "baluCestAn"),
        ("kordestan", "kordestAn"), ("kurdistan", "kordestAn"),
        ("bekhonam", "bexunam"), ("bekhunam", "bexunam"), ("bekhanam", "bexAnam"),
        ("khondan", "xundan"), ("khandan", "xAndan"), ("neveshtan", "neveStan"),
        ("matn", "matn"), ("seda", "sedA"), ("talafoz", "talaffoz"),
    ];
    if let Some((_, ph)) = COMMON.iter().find(|(k, _)| *k == w.as_str()) {
        return (*ph).to_string();
    }
    let keep_final_h = matches!(w.as_str(), "zereh" | "bedeh" | "fateh" | "motavajjeh" | "movajjeh" | "gereh" | "shobheh" | "tanbeh" | "tarfeh" | "movalleh" | "mostakreh");
    let w = match w.strip_suffix("eh") {
        Some(stem) if stem.len() >= 2 && !keep_final_h => format!("{stem}e"),
        _ => w,
    };
    let b: Vec<char> = w.chars().collect();
    let n = b.len();
    let mut out = String::new();
    let mut i = 0;
    while i < n {
        let c = b[i];
        let next = b.get(i + 1).copied();
        let next2 = b.get(i + 2).copied();
        if i == 0 && matches!(c, 'a' | 'e' | 'i' | 'o' | 'u') {
            out.push('?');
        }
        match (c, next) {
            ('k', Some('h')) => { out.push('x'); i += 2; }
            ('g', Some('h')) => { out.push('q'); i += 2; }
            ('s', Some('h')) => { out.push('S'); i += 2; }
            ('c', Some('h')) => { out.push('C'); i += 2; }
            ('z', Some('h')) => { out.push(';'); i += 2; }
            ('p', Some('h')) => { out.push('f'); i += 2; }
            ('o', Some('o')) | ('o', Some('u')) => { out.push('u'); i += 2; }
            ('e', Some('e')) => { out.push('i'); i += 2; }
            ('a', Some('a')) => { out.push('A'); i += 2; }
            ('e', Some('y')) | ('e', Some('i')) => { out.push_str("ey"); i += 2; }
            ('o', Some('w')) => { out.push('o'); i += 2; }
            ('a', Some('y')) if next2.is_none() || !matches!(next2, Some('a' | 'e' | 'i' | 'o' | 'u')) => {
                out.push_str("Ay"); i += 2;
            }
            ('\'' | '’', _) => { out.push('?'); i += 1; }
            ('a', _) => {
                // Word-final 'a' in Persian Finglish is almost always long /A/ (e.g. "baba", "khana", "farda")
                if i + 1 == n { out.push('A'); } else { out.push('a'); }
                i += 1;
            }
            ('e', _) => { out.push('e'); i += 1; }
            ('i', _) => { out.push('i'); i += 1; }
            ('o', _) => { out.push('o'); i += 1; }
            ('u', _) => { out.push('u'); i += 1; }
            ('w', _) => { out.push('v'); i += 1; }
            ('c', _) => {
                if matches!(next, Some('e' | 'i' | 'y')) { out.push('s'); } else { out.push('k'); }
                i += 1;
            }
            ('x', _) => { out.push_str("ks"); i += 1; }
            (ch, _) if ch.is_ascii_alphabetic() => { out.push(ch); i += 1; }
            _ => { i += 1; }
        }
    }
    out
}

/// Converts a Finglish phrase (one or more words) to space-separated Parsigo phonemes.
pub fn finglish_to_phonemes(text: &str) -> String {
    text.split_whitespace()
        .map(finglish_word_to_phonemes)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Merges user-placed Persian vowel marks (`َ ِ ُ ْ ّ`) onto a base G2P phoneme string so that
/// marking just 1–2 letters (e.g. "بُرش" or "مُبتنی" or "اَشکال") overrides ONLY those letters'
/// vowels/gemination while keeping all unmarked letters' natural Persian vowels intact!
pub fn apply_user_marks(marked_word: &str, base_ph: &str) -> String {
    let word = translate_map(&translate_map(&nfkc(marked_word), YEH_KAF), HEH);
    let mut letters: Vec<(char, String)> = Vec::new();
    // the letters a half-space stands before
    let mut halves: Vec<usize> = Vec::new();
    for ch in word.chars() {
        if ch == '\u{200c}' {
            halves.push(letters.len());
        }
        if is_mark(ch) {
            if let Some(l) = letters.last_mut() {
                l.1.push(ch);
            }
        } else if ('\u{0600}'..='\u{06ff}').contains(&ch) && ch != '\u{200c}' {
            letters.push((ch, String::new()));
        }
    }
    if letters.is_empty() || base_ph.is_empty() {
        return pronounce_word(marked_word);
    }
    // Count how many consonants carry explicit marks; if user marked almost every consonant, trust pronounce_word directly.
    // Count pronounced ه (non-final or final h in base_ph) as a consonant so «دِه», «مِه», «زِره», «دهِی» keep base_ph's unmarked vowels and final h.
    let cons_count = letters.iter().enumerate().filter(|&(i, (c, _))| {
        consonant(*c).is_some() || *c == 'ا' || (*c == 'ه' && (i + 1 < letters.len() || base_ph.ends_with('h')))
    }).count();
    let marked_count = letters.iter().filter(|(_, m)| !m.is_empty()).count();
    // (but not «حَتّی»: that its yeh is said A is not written; nor «دِه»/«زِره» whose unmarked final ه is pronounced h)
    let yeh_said_a = letters.last().is_some_and(|(c, m)| *c == 'ی' && m.is_empty()) && base_ph.ends_with('A');
    let heh_said_h = letters.last().is_some_and(|(c, m)| *c == 'ه' && m.is_empty()) && base_ph.ends_with('h');
    let unmarked_lead = letters.first().is_some_and(|(_, m)| m.is_empty()) && marked_count < cons_count;
    if cons_count > 0 && marked_count * 4 >= cons_count * 3 && cons_count <= 4 && !yeh_said_a && !heh_said_h && !unmarked_lead && halves.is_empty() {
        return pronounce_word(marked_word);
    }
    if letters.len() == 3
        && letters[0].1.chars().find_map(vowel_mark).is_some_and(|v| {
        let first_base_v = base_ph.chars().find(|c| matches!(c, 'a' | 'e' | 'o' | 'A' | 'i' | 'u'));
        matches!(v, "o" | "e") && (first_base_v == Some('a') || (v == "o" && first_base_v == Some('e')))
    })
        && letters[1].1.is_empty()
        && (letters[2].1.is_empty() || letters[2].1 == "\u{0650}" || letters[2].1.chars().all(|m| tanwin_sound(m).is_some()))
        && !letters.iter().skip(1).any(|(c, _)| "اآوی".contains(*c))
        && letters[2].0 != 'ه'
    {
        return pronounce_word(marked_word);
    }
    // Walk through `base_ph`, matching each consonant slot to `letters` and applying explicit marks!
    let ph_chars: Vec<char> = base_ph.chars().collect();
    let is_v = |c: char| matches!(c, 'a' | 'e' | 'o' | 'i' | 'u' | 'A');
    let mut out = String::new();
    let mut p = 0usize;
    let total_letters = letters.len();
    let mut skip_next = false;
    for (idx, (ch, marks)) in letters.iter().enumerate() {
        if skip_next {
            skip_next = false;
            continue;
        }
        let want_v = marks.chars().find_map(vowel_mark);
        let want_sukun = marks.contains(SUKUN);
        let want_shadda = marks.contains(SHADDA);
        let want_tanwin = marks.chars().find_map(tanwin_sound);
        let want_madda = marks.contains(MADDA);
        let want_dagger = marks.contains(DAGGER_ALEF);
        let want_hamza = marks.contains(HAMZA_ABOVE);
        // Handle initial alef ('ا') with explicit vowel/madda mark (e.g. اَشکال -> ?aSkAl, اِشکال -> ?eSkAl, آ -> ?A)
        if idx == 0 && *ch == 'ا' {
            if p < ph_chars.len() && ph_chars[p] == '?' {
                out.push('?');
                p += 1;
            } else {
                out.push('?');
            }
            if p < ph_chars.len() && is_v(ph_chars[p]) {
                if want_madda || want_dagger {
                    out.push('A');
                } else if let Some(v) = want_v {
                    out.push_str(v);
                } else {
                    out.push(ph_chars[p]);
                }
                p += 1;
            } else if want_madda || want_dagger {
                out.push('A');
            } else if let Some(v) = want_v {
                out.push_str(v);
            }
            continue;
        }
        if *ch == 'ا' && idx > 0 && (want_madda || want_dagger) {
            if p < ph_chars.len() && ph_chars[p] == '?' {
                out.push('?');
                p += 1;
            }
            while p < ph_chars.len() && matches!(ph_chars[p], 'a' | 'A' | 'e' | 'o') {
                p += 1;
            }
            out.push('A');
            continue;
        }
        if *ch == 'ا'
            && let Some(tanwin) = want_tanwin
        {
            while p < ph_chars.len() && (is_v(ph_chars[p]) || ph_chars[p] == 'n') {
                p += 1;
            }
            out.push_str(tanwin);
            continue;
        }
        // an alef with a short vowel after a half-space begins a syllable of its own («پی‌اِس‌اِل»): the vowel of the letter before it stays
        if *ch == 'ا' && halves.contains(&idx) && let Some(v) = want_v {
            let before = letters[idx - 1].0;
            if p < ph_chars.len() && (before == 'ی' && ph_chars[p] == 'i' || before == 'و' && ph_chars[p] == 'u') {
                out.push(ph_chars[p]);
                p += 1;
            }
            if p < ph_chars.len() && ph_chars[p] == '?' {
                p += 1;
            }
            if p < ph_chars.len() && matches!(ph_chars[p], 'a' | 'e' | 'o' | 'A') {
                p += 1;
            }
            out.push('?');
            out.push_str(v);
            continue;
        }
        if *ch == 'ی' && want_dagger && idx + 1 == total_letters {
            while p < ph_chars.len() {
                if is_v(ph_chars[p]) || ph_chars[p] == 'y' { p += 1; } else { break; }
            }
            out.push('A');
            continue;
        }
        if *ch == 'ه' && want_hamza && idx + 1 == total_letters {
            if base_ph.ends_with('h') {
                while p < ph_chars.len() {
                    out.push(ph_chars[p]);
                    p += 1;
                }
                if !out.ends_with('e') {
                    out.push('e');
                }
                continue;
            }
            while p < ph_chars.len() {
                p += 1;
            }
            if !out.ends_with('e') {
                out.push('e');
            }
            out.push_str("ye");
            continue;
        }
        if want_hamza && matches!(*ch, 'ا' | 'و' | 'ی') {
            if *ch == 'ی' {
                while p < ph_chars.len() && matches!(ph_chars[p], 'a' | 'e' | 'o' | 'i' | 'y') {
                    out.push(ph_chars[p]);
                    p += 1;
                }
            } else {
                while p < ph_chars.len() && matches!(ph_chars[p], 'a' | 'e' | 'o') {
                    out.push(ph_chars[p]);
                    p += 1;
                }
            }
            if p < ph_chars.len() && ph_chars[p] == '?' {
                out.push('?');
                p += 1;
            } else {
                if *ch == 'و' && p < ph_chars.len() && ph_chars[p] == 'v' {
                    p += 1;
                }
                out.push('?');
            }
            if let Some(v) = want_v {
                if p < ph_chars.len() && matches!(ph_chars[p], 'a' | 'e' | 'o') {
                    p += 1;
                }
                out.push_str(v);
            }
            continue;
        }
        let Some(target_c) = consonant(*ch).or(match *ch { 'ه' => Some("h"), 'و' => Some("v"), 'ی' => Some("y"), _ => None }) else {
            continue;
        };
        let tc = target_c.chars().next().unwrap();
        // Advance in base_ph until we reach this consonant (copying intervening vowels/glides untouched)
        let found = ph_chars[p..].iter().position(|&x| x == tc).filter(|&rel| rel <= 3);
        // A hamza the guess left out («جزءًا» guessed jozA, «ابتداءً» ?ebtedA): put it where the user wrote it, after
        // the vowel before it
        let hamza_letter = matches!(*ch, 'ء' | 'أ' | 'إ' | 'ؤ' | 'ئ');
        // «جزءاً» or «جزءًا»: the tanwin is on the alef or on the hamza before it; the alef's A in the guess is the tanwin
        let tanwin_alef_next = idx + 2 == total_letters
            && letters[idx + 1].0 == 'ا'
            && (want_tanwin.is_some() || letters[idx + 1].1.chars().any(|m| tanwin_sound(m).is_some()));
        if found.is_none() && hamza_letter {
            if !tanwin_alef_next {
                while p < ph_chars.len() && is_v(ph_chars[p]) {
                    out.push(ph_chars[p]);
                    p += 1;
                }
            }
            out.push('?');
            if (want_v.is_some() || want_tanwin.is_some()) && p < ph_chars.len() && matches!(ph_chars[p], 'a' | 'e' | 'o') {
                p += 1;
            }
            if let Some(tw) = want_tanwin {
                out.push_str(tw);
                if idx + 2 == total_letters && letters[idx + 1].0 == 'ا' {
                    while p < ph_chars.len() && (is_v(ph_chars[p]) || ph_chars[p] == 'n') {
                        p += 1;
                    }
                }
            } else if let Some(v) = want_v {
                let next_unvoweled_yeh = letters.get(idx + 1).is_some_and(|(nc, nm)| {
                    *nc == 'ی' && !nm.chars().any(|m| vowel_mark(m).is_some() || tanwin_sound(m).is_some() || matches!(m, SHADDA | HAMZA_ABOVE | DAGGER_ALEF))
                }) && !letters.get(idx + 2).is_some_and(|(c, _)| "اآو".contains(*c));
                if v == "e" && next_unvoweled_yeh {
                    while p < ph_chars.len() && matches!(ph_chars[p], 'i' | 'y') {
                        p += 1;
                    }
                    out.push('i');
                    skip_next = true;
                } else if v == "a" && next_unvoweled_yeh {
                    while p < ph_chars.len() && matches!(ph_chars[p], 'i' | 'y') {
                        p += 1;
                    }
                    out.push_str("ey");
                    skip_next = true;
                } else {
                    out.push_str(v);
                }
            }
            continue;
        }
        // a vav or yeh with a vowel of its own is a consonant, also where the guess heard none («دَوَران» guessed dorAn, «روَد» guessed rud)
        if found.is_none() && matches!(*ch, 'و' | 'ی') && idx > 0 && letters[idx - 1].0 != 'خ' && let Some(v) = want_v {
            if *ch == 'ی' && ph_chars.get(p) == Some(&'i') {
                out.push('i');
                p += 1;
            } else if *ch == 'و' && ph_chars.get(p) == Some(&'u') {
                if out.chars().last().is_some_and(|c| !is_v(c)) {
                    out.push('a');
                }
                p += 1;
            }
            out.push(tc);
            out.push_str(v);
            if p < ph_chars.len() && matches!(ph_chars[p], 'a' | 'e' | 'o') {
                p += 1;
            }
            continue;
        }
        if let Some(rel) = found
            && rel <= 3 {
            for &x in &ph_chars[p..p + rel] {
                out.push(x);
            }
            p += rel;
            // Consume consonant (and existing geminate if present)
            out.push(ph_chars[p]);
            p += 1;
            let had_gem = p < ph_chars.len() && ph_chars[p] == tc;
            if had_gem {
                out.push(ph_chars[p]);
                p += 1;
            } else if want_shadda {
                out.push(tc);
            }
            if want_tanwin.is_some() || want_dagger || want_v.is_some() || want_sukun {
                let orig_v = ph_chars.get(p).copied();
                // Replace/remove short vowel (a/e/o) right after this consonant
                if p < ph_chars.len() && matches!(ph_chars[p], 'a' | 'e' | 'o') {
                    p += 1;
                }
                if want_dagger && p < ph_chars.len() && ph_chars[p] == 'A' {
                    p += 1;
                }
                // the guess has a long A where a short vowel is written, and no letter for the A («عَلی» guessed ?Ali)
                let long_guess = want_v.is_some() && p < ph_chars.len() && ph_chars[p] == 'A' && letters.get(idx + 1).is_some_and(|l| !matches!(l.0, 'ا' | 'آ' | 'ی' | 'و'));
                if long_guess {
                    p += 1;
                }
                if let Some(tw) = want_tanwin {
                    out.push_str(tw);
                    if idx + 2 == total_letters && letters[idx + 1].0 == 'ا' {
                        while p < ph_chars.len() && (is_v(ph_chars[p]) || ph_chars[p] == 'n') {
                            p += 1;
                        }
                    }
                } else if want_dagger {
                    out.push('A');
                    if idx + 2 == total_letters && letters[idx + 1].0 == 'ی' {
                        while p < ph_chars.len() && (is_v(ph_chars[p]) || ph_chars[p] == 'y') {
                            p += 1;
                        }
                        skip_next = true;
                    }
                } else if let Some(v) = want_v {
                    let next_unvoweled_yeh = letters.get(idx + 1).is_some_and(|(nc, nm)| {
                        *nc == 'ی' && !nm.chars().any(|m| vowel_mark(m).is_some() || tanwin_sound(m).is_some() || matches!(m, SHADDA | HAMZA_ABOVE | DAGGER_ALEF))
                    }) && !letters.get(idx + 2).is_some_and(|(c, _)| "اآو".contains(*c));
                    let next_unvoweled_vav = letters.get(idx + 1).is_some_and(|(nc, nm)| {
                        *nc == 'و' && !nm.chars().any(|m| vowel_mark(m).is_some() || tanwin_sound(m).is_some() || matches!(m, SHADDA | HAMZA_ABOVE | DAGGER_ALEF))
                    }) && !letters.get(idx + 2).is_some_and(|(c, _)| "اآوی".contains(*c));
                    if v == "a" && next_unvoweled_yeh && idx + 2 == total_letters && ph_chars.get(p) == Some(&'A') {
                        // («حَتَّی» hattA: the yeh is written, the A is said)
                        skip_next = true;
                    } else if v == "e" && ph_chars.get(p) == Some(&'i') && letters.get(idx + 1).is_some_and(|l| l.0 == 'ی') && !next_unvoweled_yeh {
                        // («زِیاد» ziyAd: the kasra and the yeh are one sound)
                    } else if v == "e" && next_unvoweled_yeh {
                        while p < ph_chars.len() && matches!(ph_chars[p], 'i' | 'y') {
                            p += 1;
                        }
                        out.push('i');
                        skip_next = true;
                    } else if v == "a" && next_unvoweled_yeh {
                        while p < ph_chars.len() && matches!(ph_chars[p], 'i' | 'y') {
                            p += 1;
                        }
                        out.push_str("ey");
                        skip_next = true;
                    } else if v == "o" && next_unvoweled_vav && orig_v == Some('o') && ph_chars.get(p) == Some(&'v') {
                        // («دُول» doval, «مانُور» mAnovr: the vav is a consonant)
                        out.push('o');
                    } else if v == "o" && next_unvoweled_vav {
                        if *ch == 'خ' && orig_v == Some('o') && letters.get(idx + 2).is_some_and(|(c, _)| matches!(c, 'د' | 'ر' | 'ش')) {
                            out.push('o');
                        } else {
                            while p < ph_chars.len() && matches!(ph_chars[p], 'u' | 'v') {
                                p += 1;
                            }
                            out.push('u');
                        }
                        skip_next = true;
                    } else if v == "a" && next_unvoweled_vav {
                        while p < ph_chars.len() && matches!(ph_chars[p], 'u' | 'v') {
                            p += 1;
                        }
                        out.push('o');
                        skip_next = true;
                    } else {
                        // a fatha before an alef is the alef's own sound («بَاب» bAb)
                        let alef_next = v == "a" && p < ph_chars.len() && ph_chars[p] == 'A' && letters.get(idx + 1).is_some_and(|l| l.0 == 'ا');
                        if !alef_next {
                            out.push_str(v);
                        }
                    }
                }
            }
        }
    }
    while p < ph_chars.len() {
        out.push(ph_chars[p]);
        p += 1;
    }
    if out.is_empty() { pronounce_word(marked_word) } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_extended_persian_harekats() {
        assert_eq!(pronounce_word("کامِلاً"), "kAmelan");
        assert_eq!(pronounce_word("فَورًا"), "foran");
        assert_eq!(pronounce_word("مُضافٌ"), "mozAfon");
        assert_eq!(pronounce_word("شَکلٍ"), "Saklen");
        assert_eq!(pronounce_word("آب"), "?Ab");
        assert_eq!(pronounce_word("خانه‌ٔ"), "xAneye");
        assert_eq!(pronounce_word("موسیٰ"), "musA");
        assert_eq!(apply_user_marks("الٰهی", "?elahi"), "?elAhi");
        assert_eq!(apply_user_marks("فوراً", "forA"), "foran");
    }

    #[test]
    fn every_letter_and_mark_is_read() {
        assert_eq!(pronounce_word("رَحمَةً"), "rahmatan");
        assert_eq!(pronounce_word("بَاب"), "bAb");
        assert_eq!(pronounce_word("دَوٌ"), "davon");
        assert_eq!(pronounce_word("دَیٍ"), "dayen");
        assert_eq!(pronounce_word("دَهٌ"), "dahon");
        assert_eq!(pronounce_word("اَهَّدْ"), "?ahhad");
        // the guess's own vowels stay where the user marked nothing
        assert_eq!(apply_user_marks("دَبًا", "dabA"), "daban");
        assert_eq!(apply_user_marks("الٰهی", "?elAhi"), "?elAhi");
        assert_eq!(apply_user_marks("بَاب", "bAb"), "bAb");
        assert_eq!(apply_user_marks("جزءاً", "jazA"), "jaz?an");
        assert_eq!(apply_user_marks("جزءًا", "jazA"), "jaz?an");
        assert_eq!(apply_user_marks("ابتداءً", "?ebtedA"), "?ebtedA?an");
        assert_eq!(apply_user_marks("حُسن", "hasan"), "hosn");
        assert_eq!(apply_user_marks("حُسنِ", "hasan"), "hosne");
        assert_eq!(apply_user_marks("حُسْنِ", "hasan"), "hosne");
        assert_eq!(apply_user_marks("حُکمِ", "hakam"), "hokme");
    }

    #[test]
    fn all_eleven_harekats_work_alone_and_merged() {
        // Standalone pronounce_word across all 11 harakat: َ ِ ُ ْ ّ ً ٌ ٍ ٓ ٔ ٰ
        assert_eq!(pronounce_word("مَرد"), "mard");
        assert_eq!(pronounce_word("مُرد"), "mord");
        assert_eq!(pronounce_word("دُور"), "dur");
        assert_eq!(pronounce_word("نُور"), "nur");
        assert_eq!(pronounce_word("خُوب"), "xub");
        assert_eq!(pronounce_word("گُوش"), "guS");
        assert_eq!(pronounce_word("مُوش"), "muS");
        assert_eq!(pronounce_word("خُود"), "xod");
        assert_eq!(pronounce_word("خُورد"), "xord");
        assert_eq!(pronounce_word("خُوش"), "xoS");
        assert_eq!(pronounce_word("دَور"), "dor");
        assert_eq!(pronounce_word("نَورُوز"), "noruz");
        assert_eq!(pronounce_word("شِیر"), "Sir");
        assert_eq!(pronounce_word("سِیر"), "sir");
        assert_eq!(pronounce_word("شَیر"), "Seyr");
        assert_eq!(pronounce_word("سَیر"), "seyr");
        assert_eq!(pronounce_word("خَیر"), "xeyr");
        assert_eq!(pronounce_word("رَئِیس"), "ra?is");
        assert_eq!(pronounce_word("مُوسٰی"), "musA");
        assert_eq!(pronounce_word("عِیسٰی"), "?isA");
        assert_eq!(pronounce_word("اِلٰهی"), "?elAhi");
        assert_eq!(pronounce_word("فَعّال"), "fa??Al");
        assert_eq!(pronounce_word("مُعَلِّم"), "mo?allem");

        // Merged apply_user_marks on partial/single-letter user marks
        assert_eq!(apply_user_marks("مَرد", "mord"), "mard");
        assert_eq!(apply_user_marks("عَلی", "?Ali"), "?ali");
        assert_eq!(apply_user_marks("دَوَران", "dorAn"), "davarAn");
        assert_eq!(apply_user_marks("دُول", "doval"), "doval");
        assert_eq!(apply_user_marks("حَتّی", "hattA"), "hattA");
        assert_eq!(apply_user_marks("حَتَّی", "hattA"), "hattA");
        assert_eq!(apply_user_marks("زِیاد", "ziyAd"), "ziyAd");
        assert_eq!(apply_user_marks("بَچِّه\u{200c}ی", "baCCe"), "baCCe");
        assert_eq!(apply_user_marks("پی\u{200c}اِس\u{200c}اِل", "piasal"), "pi?es?el");
        assert_eq!(apply_user_marks("مُرد", "mard"), "mord");
        assert_eq!(apply_user_marks("بُرش", "boreS"), "boreS");
        assert_eq!(apply_user_marks("پِسر", "pesar"), "pesar");
        assert_eq!(apply_user_marks("پَسر", "pesar"), "pasar");
        assert_eq!(apply_user_marks("بِبر", "bebar"), "bebar");
        assert_eq!(apply_user_marks("سَپر", "separ"), "sapar");
        assert_eq!(apply_user_marks("مَلِک", "molk"), "malek");
        assert_eq!(apply_user_marks("مُلک", "malak"), "molk");
        assert_eq!(apply_user_marks("عِلم", "?alam"), "?elm");
        assert_eq!(apply_user_marks("کِرم", "karam"), "kerm");
        assert_eq!(apply_user_marks("شُکر", "Sekar"), "Sokr");
        assert_eq!(apply_user_marks("شِکر", "Sekar"), "Sekar");
        assert_eq!(apply_user_marks("شِیر", "Seyr"), "Sir");
        assert_eq!(apply_user_marks("شَیر", "Sir"), "Seyr");
        assert_eq!(apply_user_marks("سِیر", "seyr"), "sir");
        assert_eq!(apply_user_marks("سَیر", "sir"), "seyr");
        assert_eq!(apply_user_marks("دُور", "dor"), "dur");
        assert_eq!(apply_user_marks("دَور", "dur"), "dor");
        assert_eq!(apply_user_marks("خُوب", "xob"), "xub");
        assert_eq!(apply_user_marks("خُورد", "xord"), "xord");
        assert_eq!(apply_user_marks("نَوروز", "noruz"), "noruz");
        assert_eq!(apply_user_marks("فَورًا", "foran"), "foran");
        assert_eq!(apply_user_marks("مُوسٰی", "musA"), "musA");
        assert_eq!(apply_user_marks("مُوسیٰ", "musA"), "musA");
        assert_eq!(apply_user_marks("عِیسٰی", "?isA"), "?isA");
        assert_eq!(apply_user_marks("اِلٰهی", "?elAhi"), "?elAhi");
        assert_eq!(apply_user_marks("قرآن", "qor?An"), "qor?An");
        assert_eq!(apply_user_marks("درآمد", "darAmad"), "darAmad");
        assert_eq!(apply_user_marks("خانه‌ٔ", "xAne"), "xAneye");
        assert_eq!(apply_user_marks("خانهٔ", "xAne"), "xAneye");
        assert_eq!(apply_user_marks("تأثیر", "ta?sir"), "ta?sir");
        assert_eq!(apply_user_marks("تأثیر", "tasir"), "ta?sir");
        assert_eq!(apply_user_marks("سؤال", "so?Al"), "so?Al");
        assert_eq!(apply_user_marks("رَئِیس", "ra?is"), "ra?is");
        assert_eq!(apply_user_marks("مُعَلِّم", "mo?allem"), "mo?allem");
        assert_eq!(apply_user_marks("فَعّال", "fa??Al"), "fa??Al");
        // Final pronounced ه and voweled و/ه must never drop h or unmarked leading vowels
        assert_eq!(pronounce_word("دَه"), "dah");
        assert_eq!(pronounce_word("نُه"), "noh");
        assert_eq!(apply_user_marks("دِه", "dah"), "deh");
        assert_eq!(apply_user_marks("دَه", "deh"), "dah");
        assert_eq!(apply_user_marks("مِه", "mah"), "meh");
        assert_eq!(apply_user_marks("زِره", "zereh"), "zereh");
        assert_eq!(apply_user_marks("وَجه", "vajh"), "vajh");
        assert_eq!(apply_user_marks("فِقه", "feqh"), "feqh");
        assert_eq!(apply_user_marks("دِهی", "dahi"), "dehi");
        assert_eq!(apply_user_marks("دَهی", "dehi"), "dahi");
        assert_eq!(apply_user_marks("دهِی", "dahi"), "dahi");
        assert_eq!(apply_user_marks("روَد", "rud"), "ravad");
        assert_eq!(apply_user_marks("رَوَد", "rud"), "ravad");
        assert_eq!(apply_user_marks("ببُرد", "bebarad"), "beborad");
        assert_eq!(apply_user_marks("بِبُرَّد", "bebarad"), "beborrad");
    }

    #[test]
    fn finglish_as_people_type_it() {
        // a phone keyboard starts with a capital letter; the internal code (salAm, Sab) keeps its meaning
        assert!(is_plain_finglish_spelling("Salam"));
        assert!(is_plain_finglish_spelling("Shiraz Tehran"));
        assert!(!is_plain_finglish_spelling("salAm"));
        assert!(!is_plain_finglish_spelling("?ab"));
        assert_eq!(finglish_to_phonemes(&"Chetori".to_lowercase()), "Cetori");
        assert_eq!(finglish_to_phonemes("khaneh"), "xane");
        assert_eq!(finglish_to_phonemes(&plain_latin("âzâdi")), "?AzAdi");
        assert_eq!(finglish_to_phonemes(&plain_latin("žarfā")), ";arfA");
    }
}


use crate::consts::ABBREV;
use crate::pyre::*;
use crate::vocab::{nllb_sp, translate_dir, translator_ready};
use crate::ffi::ct2::{Options, Translator};
use std::sync::{Mutex, OnceLock};

struct Loaded {
    t: Option<Translator>,
    used: std::time::Instant,
    failed: bool,
}

fn slot() -> &'static Mutex<Loaded> {
    static M: OnceLock<Mutex<Loaded>> = OnceLock::new();
    M.get_or_init(|| {
        let idle = std::env::var("KHANA_MT_IDLE_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(300u64);
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(idle.min(60)));
            let mut l = slot().lock().unwrap_or_else(|e| e.into_inner());
            if l.t.is_some() && l.used.elapsed() > std::time::Duration::from_secs(idle) {
                l.t = None;
            }
        });
        Mutex::new(Loaded { t: None, used: std::time::Instant::now(), failed: false })
    })
}

fn with_model<R>(f: impl FnOnce(&mut Translator) -> R) -> Option<R> {
    if !translator_ready() {
        return None;
    }
    let mut l = slot().lock().unwrap_or_else(|e| e.into_inner());
    if l.t.is_none() && !l.failed {
        // On mobile SoCs (big+mid+little cores), capping CTranslate2 at 2 threads keeps fast cores hot without
        // OpenMP barrier stalls on little cores or starving parallel TTS synthesis.
        let threads = if cfg!(shell) {
            2
        } else {
            (std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) * 3 / 5).clamp(1, 6)
        };
        match Translator::load(&translate_dir(), threads) {
            Ok(t) => l.t = Some(t),
            Err(e) => {
                eprintln!("translation model: {e}");
                l.failed = true;
            }
        }
    }
    let r = l.t.as_mut().map(f);
    l.used = std::time::Instant::now();
    r
}

static ACCURATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_accurate(v: bool) {
    ACCURATE.store(v, std::sync::atomic::Ordering::Relaxed);
}

/// The phone's translation settings; KHANA_MT_MOBILE=1 gives them on a computer too, to compare its output with the phone's
fn mobile() -> bool {
    static M: OnceLock<bool> = OnceLock::new();
    *M.get_or_init(|| cfg!(shell) || std::env::var("KHANA_MT_MOBILE").is_ok())
}

pub fn ready() -> bool {
    translator_ready()
}

const DATE_MONTH: &str = "(?i)^[\"“‘«„(\\[]?(?:januar|februar|märz|maerz|april|mai|juni|juli|august|september|oktober|november|dezember|januari|februari|maart|mei|augustus|december|janvier|février|fevrier|mars|avril|juin|juillet|août|aout|septembre|octobre|novembre|décembre|decembre|enero|febrero|marzo|abril|mayo|junio|julio|agosto|septiembre|octubre|noviembre|diciembre)\\b";

pub fn split_source_sentences(text: &str) -> Vec<String> {
    let parts: Vec<String> = split(r#"(?<=[.!?])\s+(?=["“‘«„(\[]?[\p{L}0-9])"#, text)
        .iter()
        .flat_map(|p| split(r#"(?<=[.!?]["”’»)\]])\s+(?=["“‘«„(\[]?[\p{L}0-9])"#, p))
        .collect();
    let mut out: Vec<String> = Vec::new();
    for p in parts {
        if out.last().is_some_and(|l| search(ABBREV, l) || search(r"(?:(?:^|\s)[A-Z]|\.[A-Z][a-z]?)\.$", l)
            || (search(r"(?:^|\s)\d{1,2}\.$", l) && search(DATE_MONTH, &p))) {
            let l = out.last_mut().unwrap();
            l.push(' ');
            l.push_str(&p);
        } else {
            out.push(p);
        }
    }
    let mut fin = Vec::new();
    for sent in out {
        let mut sent: Vec<char> = sent.chars().collect();
        while sent.len() > 600 {
            let head: String = sent[..600].iter().collect();
            let rfind = |pat: &str| head.rfind(pat).map(|b| head[..b].chars().count() as isize).unwrap_or(-1);
            let cut = rfind("; ").max(rfind(": ")).max(rfind(", "));
            let cut = if cut > 200 {
                cut as usize + 1
            } else {
                sent[..600].iter().rposition(|c| c.is_whitespace()).filter(|&at| at > 0).unwrap_or(600)
            };
            fin.push(strip(&sent[..cut].iter().collect::<String>()).to_string());
            sent = strip(&sent[cut..].iter().collect::<String>()).chars().collect();
        }
        let s: String = sent.iter().collect();
        if !strip(&s).is_empty() {
            fin.push(strip(&s).to_string());
        }
    }
    fin
}

pub fn modern_dutch(s: &str) -> String {
    const WORDS: &[(&str, &str)] = &[
        (r"\b([Ee])ene?r?n?\b", "\\1en"), (r"\b([Hh])unne[rn]?\b", "\\1un"), (r"\b([Dd])ezer\b", "van deze"), (r"\b([Zz])ijner\b", "van zijn"),
        (r"\b[Hh]aar\s+(?=eigen)", "haar "), (r"\bden\b", "de"), (r"\bDen\b", "De"), (r"\bder\b", "van de"), (r"\bDer\b", "Van de"), (r"\bdes\b", "van de"), (r"\bten\s+deele\b", "gedeeltelijk"),
        (r"\b[Gg]eene?\b", "geen"), (r"\bwelker\b", "waarvan"), (r"\bwien\b", "wie"), (r"\bgij\b", "jullie"), (r"\bGij\b", "Jullie"), (r"\buwe?\b", "jullie"),
        (r"\bthans\b", "nu"), (r"\bThans\b", "Nu"), (r"\breeds\b", "al"), (r"\bevenwel\b", "echter"), (r"\bweder\b", "weer"), (r"\bdoch\b", "maar"), (r"\bDoch\b", "Maar"), (r"\bvan zelf\b", "vanzelf"), (r"\bop nieuw\b", "opnieuw"),
        (r"\bschacher\b", "handel"), (r"\bpractijk\b", "praktijk"), (r"\blitteratu", "literatu"), (r"\bekonomi", "economi"), (r"\bcommunisten\b", "communisten"), (r"\bgemeensoldaten\b", "gewone soldaten"),
    ];
    let mut t = sub_fn(r"^\s*[A-Z](?: [A-Z])+\.?\s*$", s, |m| m[0].replace(' ', ""));
    for (a, b) in WORDS {
        t = sub(a, b, &t);
    }
    t = sub(r"\b([Zz])oo(?!n\b|ns\b|m|i)", "\\1o", &t);
    t = sub(r"([a-hj-z])sch(e|en|er|es|land)?\b", "\\1s\\2", &t);
    t = sub(r"\b([Tt])usschen\b", "\\1ussen", &t);
    t = sub_fn(r"(oo|ee)(?=[bdfgklmnprstvz][aeiou])", &t, |m| m[1][..1].to_string());
    sub(r"ieel(e|en)\b", "iël\\1", &t)
}

fn tidy_source(s: &str) -> String {
    let s = translate_map(s, &[('‘', "'"), ('’', "'"), ('‚', "'"), ('‛', "'"), ('“', "\""), ('”', "\""), ('„', "\""), ('«', "\""), ('»', "\"")]);
    let s = sub(r"(\d)\s*[–—]\s*(\d)", r"\1-\2", &s);
    let s = sub(r"\s*[–—]+\s*", ", ", &s);
    let mut s = strip_chars(&sub(r",\s*([,.;:!?])", r"\1", &s), ", ").to_string();
    s = sub(r#"(^|[\s(])["']([\w-]+(?: [\w-]+){0,2})["'](?=[\s.,;:!?)]|$)"#, r"\1\2", &s);
    for (a, b) in SOURCE_FIXES {
        s = sub(a, b, &s);
    }
    s
}

const SOURCE_FIXES: &[(&str, &str)] = &[
    (r"\s*\(ISBN[^)]*\)", ""),
    (r"\s*\bE-?mail:\s*[\w.+-]+@[\w-]+\.[\w.]+", ""),
    (r"\s*\(\s*\)", ""),
    (r"\s*\bE-?mail:\s*$", ""),
    // «the burden … be born by the possessing classes»: an old misspelling of borne, which the model reads as given birth
    (r"\b(be|being)\s+born\s+by\b", "\\1 borne by"),
    // «the outlook is anything but promising»: the model drops the "but" and says the opposite
    (r"(?i)\b(is|are|was|were|be|been|seems?|seemed|looks?|looked|remains?|remained)\s+anything but\b", "\\1 far from"),
];

const FA_FIXES: &[(&str, &str)] = &[
    (r"تنها[\x{200c} ]ترین", "تنهاترین"),
    // «Rosa Luxemburg»: both models read Rosa as روزها (days)
    (r"\bدوصد\b", "دویست"),
    (r"\bروزها(?= لوک[سز]\x{0627}?مب[وُ]?رگ)", "رزا"),
    (r"ایده آل", "ایده\u{200c}آل"),
    ("هفته نامه", "هفته\u{200c}نامه"),
    (r"\bقطعانه", "قاطعانه"),
    (r"\bمیکنه\b", "می\u{200c}کند"),
    (r"کار کنه\b", "کار کند"),
    (r"\bداره\b", "دارد"),
    (r"\bنداره\b", "ندارد"),
    (r"\bمیشه\b", "می‌شود"),
    (r"\bنمیشه\b", "نمی‌شود"),
    (r"\bبشه\b", "بشود"),
    (r"\bمی[\x{200c} ]?تونه\b", "می‌تواند"),
    (r"\bمی[\x{200c} ]?تونن\b", "می‌توانند"),
    (r"\bنمی[\x{200c} ]?تونه\b", "نمی‌تواند"),
    (r"\bمیاد\b", "می‌آید"),
    (r"\bمیده\b", "می‌دهد"),
    (r"\bمی[\x{200c} ]?کنه\b", "می‌کند"),
    (r"\bمی[\x{200c} ]?خوایم\b", "می‌خواهیم"),
    (r"\bبگیره\b", "بگیرد"),
    (r"\bبگیرن\b", "بگیرند"),
    (r"\bباشن\b", "باشند"),
    (r"\bبدید\b", "بدهید"),
    (r"\bازش\b", "از آن"),
    (r"\bهمونطور\b", "همان‌طور"),
    (r"\bخودش رو\b", "خودش را"),
    (r"(\S)شون\b", "\\1شان"),
    (r"\bمیکنید\b", "می‌کنید"),
    (r"\bمیکرد\b", "می‌کرد"),
    (r"\bمیسازد\b", "می‌سازد"),
    (r"\bمیروند\b", "می‌روند"),
    // (?!ً): a word the model already wrote with its tanwin is left alone, not given a second one
    (r"\bاصلا(?![\x{064b}\p{L}])", "اصلاً"),
    (r"\bمعمولا(?![\x{064b}\p{L}])", "معمولاً"),
    (r"\bقطعا(?![\x{064b}\p{L}])", "قطعاً"),
    (r"\bصریحا(?![\x{064b}\p{L}])", "صریحاً"),
    (r"\bبعدا(?![\x{064b}\p{L}])", "بعداً"),
    (r"\bمیخوایم\b", "می‌خواهیم"),
    (r"\bحاصلات\b", "دستاوردهای"),
];

const TERM_FIXES: &[(&str, &str, &str)] = &[
    // (an English pattern, then a Persian one and its replacement when the English matches)
    // «class is fighting class»: a social class, not a classroom
    (r"(?i)\bclass(?:es)?\b(?!.*\b(?:classroom|school|teacher|student|lesson|course|first[- ]class|business class|economy class)\b)", r"کلاس(?=[\x{200c} .،؛:!؟]|$)", "طبقه"),
    // «tribute from the population»: a levy, not praise (tribute to someone stays praise)
    (r"(?i)\b(?:demand|exact|levy|pay|collect)\w*\b.*\btribute\b(?! to)|\bthis tribute\b", "تحسین", "خراج"),
    // «a period of general industrial depression»: an economic slump, not low mood
    (r"(?i)\b(?:industrial|economic|business|general|great|commercial|world)\s+depression\b", "افسردگی", "رکود"),
    // the marxists.org header: «Transcription: Sally Ryan»
    (r"^\s*Transcription\s*:", r"^\s*نقل قول", "رونویسی"),
];

fn collapse_echo(src: &str, fa: &str) -> String {
    let words: Vec<String> = findall(r"[\p{L}\p{N}]+", src).iter().map(|w| w.to_lowercase()).collect();
    if words.is_empty() || words.len() > 2 || (words.len() == 2 && words[0] == words[1]) {
        return fa.to_string();
    }
    let toks = findall(r"[\x{0621}-\x{064A}\x{0671}-\x{06D3}\x{200c}]+", fa);
    let n = toks.len();
    if n < 2 || !n.is_multiple_of(2) || n > 6 || toks[..n / 2] != toks[n / 2..] {
        return fa.to_string();
    }
    let mark = match src.trim_end().chars().last() {
        Some('?') | Some('؟') => "؟",
        Some('!') => "!",
        Some('.') => ".",
        Some('…') => "…",
        _ => "",
    };
    format!("{}{mark}", toks[..n / 2].join(" "))
}

const SPOKEN_IRREGULAR: &[(&str, &str)] = &[
    ("میره", "می‌رود"), ("نمیره", "نمی‌رود"), ("میرن", "می‌روند"), ("نمیرن", "نمی‌روند"), ("بره", "برود"), ("برن", "بروند"),
    ("میشن", "می‌شوند"), ("نمیشن", "نمی‌شوند"), ("بشن", "بشوند"), ("میگه", "می‌گوید"), ("نمیگه", "نمی‌گوید"), ("میگن", "می‌گویند"),
    ("نمیگن", "نمی‌گویند"), ("بگه", "بگوید"), ("بگن", "بگویند"), ("میدن", "می‌دهند"), ("نمیدن", "نمی‌دهند"), ("میان", "می‌آیند"),
    ("همدیگه", "همدیگر"), ("دیگه", "دیگر"), ("آتیش", "آتش"), ("اینو", "این را"), ("اونو", "آن را"), ("خودشو", "خودش را"),
    ("خودمو", "خودم را"), ("خودتو", "خودت را"), ("خودشونو", "خودشان را"), ("اینجوری", "این‌گونه"), ("اونجوری", "آن‌گونه"),
    ("یکی دیگه", "یکی دیگر"), ("چیه", "چیست"), ("منو", "من را"), ("تورو", "تو را"), ("اگه", "اگر"), ("بیاد", "بیاید"),
    ("نیاد", "نیاید"), ("میتونم", "می‌توانم"), ("نمیتونم", "نمی‌توانم"), ("میتونی", "می‌توانی"), ("نمیتونی", "نمی‌توانی"),
    ("میتونیم", "می‌توانیم"), ("نمیتونیم", "نمی‌توانیم"), ("میتونید", "می‌توانید"), ("نمیتونید", "نمی‌توانید"), ("میخواد", "می‌خواهد"), ("نمیخواد", "نمی‌خواهد"), ("بخواد", "بخواهد"), ("میخوان", "می‌خواهند"),
    ("میخواید", "می‌خواهید"), ("تموم", "تمام"), ("تمومه", "تمام است"), ("چطوره", "چطور است"), ("بگیم", "بگوییم"), ("کنه", "کند"), ("بکشه", "بکشد"), ("بکُشه", "بکشد"),
];

fn written_word(w: &str) -> Option<String> {
    let half_spaced = w.contains('\u{200c}');
    let w = w.replace('\u{200c}', "");
    let w = w.as_str();
    if w.chars().count() < 3 || !w.chars().all(|c| ('\u{0621}'..='\u{06cc}').contains(&c)) {
        return None;
    }
    let c = crate::vocab::word_costs();
    let cost = |x: &str| c.get(x).map_or(99.0, |v| v.cost as f64);
    let mi = w.strip_prefix("نمی").or_else(|| w.strip_prefix("می"))
        .is_some_and(|stem| stem.chars().count() >= 3);
    let verb = mi || w.starts_with('ب') || w.ends_with("ستن");
    let mut cands: Vec<String> = Vec::new();
    let mut bases = vec![w.to_string()];
    if let Some(i) = w.find("ون").filter(|_| !w.ends_with("وند")) {
        bases.push(format!("{}ان{}", &w[..i], &w[i + "ون".len()..]));
        bases.push(format!("{}وان{}", &w[..i], &w[i + "ون".len()..]));
    }
    for (k, base) in bases.iter().enumerate() {
        if verb && base.ends_with('ه') {
            cands.push(format!("{}د", base.trim_end_matches('ه')));
        }
        if verb && base.ends_with('ن') && !base.ends_with("دن") && !base.ends_with("تن") || base.ends_with("ستن") {
            cands.push(format!("{base}د"));
        }
        if k > 0 && !(mi && w.ends_with('ه')) {
            cands.push(base.clone());
        }
    }
    for (end, new) in [("ایی", "هایی"), ("ای", "های"), ("ا", "ها")] {
        if let Some(stem) = w.strip_suffix(end) {
            if stem.chars().count() >= 2 && !half_spaced && !stem.ends_with('ه') {
                cands.push(format!("{stem}{new}"));
            }
            break;
        }
    }
    let own = cost(w);
    let best = cands.into_iter().map(|x| (cost(&x), x)).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))?;
    if !(best.0 <= 11.5 && best.0 + 2.5 <= own || best.0 <= 14.5 && own >= 13.5 && best.0 + 1.5 <= own) {
        return None;
    }
    Some(if mi { sub(r"^(ن?می)(?=\S)", "\\1\u{200c}", &best.1) } else { best.1 })
}

pub fn written_forms(s: &str) -> String {
    let mut t = s.to_string();
    for (a, b) in SPOKEN_IRREGULAR {
        if *a == "میان" {
            continue;
        }
        let a = if a.starts_with("می") || a.starts_with("نمی") { a.replacen("می", "می\u{200c}?", 1) } else { a.to_string() };
        // from U+0621: the Persian comma, semicolon and question mark (U+060C, U+061B, U+061F) end a word too
        t = sub(&format!(r"(?<![\x{{0621}}-\x{{06FF}}\x{{200c}}]){a}(?![\x{{0621}}-\x{{06FF}}\x{{200c}}])"), b, &t);
    }
    let t = sub_fn(r"[\x{0621}-\x{06cc}][\x{0621}-\x{06cc}\x{200c}]*", &t, |m| {
        let w = &m[0];
        let parts = || w.split('\u{200c}').map(|p| written_word(p).unwrap_or_else(|| p.to_string())).collect::<Vec<_>>().join("\u{200c}");
        if !w.contains('\u{200c}') || w.starts_with("می\u{200c}") || w.starts_with("نمی\u{200c}") {
            written_word(w).unwrap_or_else(parts)
        } else {
            let p = parts();
            if p != *w { p } else { written_word(w).unwrap_or(p) }
        }
    });
    let t = sub(r"(?<=[\x{0600}-\x{06FF}])(?<!\bبه)(?<!\bاز این)(?<!\bاز همین)(?<!\bاز آن)(?<!\bاز همان)(?<!\bاز هر) رو(?![\x{0600}-\x{06FF}\x{200c}])(?! به ?رو)", " را", &t);
    let t = sub(r"(?<![\x{0600}-\x{06FF}\x{200c}])اون(?= (?:خود|می|نمی|هم |را |که ))", "او", &t);
    sub(r"(?<![\x{0600}-\x{06FF}\x{200c}])اون(?![\x{0600}-\x{06FF}\x{200c}])", "آن", &t)
}

const HE_VERBS: &str = "گفت|پرسید|جواب داد|پاسخ داد|خندید|رفت|آمد|دید|نگاه کرد|خواست|نوشت|فکر کرد|می‌دانست|نمی‌دانست|می‌گفت|می‌گوید|ایستاد|نشست|برگشت|کجا|کی|چرا|چگونه|چطور|بود|شد|کرد|داشت";

fn tidy_farsi(src: &str, s: &str) -> String {
    let once = collapse_echo(src, s);
    let s = once.as_str();
    match strip(src) {
        "a." | "A." => return "الف.".to_string(),
        "b." | "B." => return "ب.".to_string(),
        "c." | "C." => return "ج.".to_string(),
        _ => {}
    }
    if fullmatch(r"\s*\d{1,3}\.\s*", src) {
        return strip(src).chars().map(|c| if c.is_ascii_digit() { char::from_u32('۰' as u32 + (c as u32 - '0' as u32)).unwrap() } else { c }).collect();
    }
    let mut s = translate_map(&sub(r"\s*<unk>\s*", " ", s), &[('ي', "ی"), ('ك', "ک")]);
    for (a, b) in FA_FIXES {
        s = sub(a, b, &s);
    }
    let s = written_forms(&s);
    let mut s: String = s.chars().filter(|c| !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    if !src.chars().any(|c| matches!(c, '"' | '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{ab}' | '\u{bb}' | '\u{2039}' | '\u{203a}')) {
        s = s.replace('"', "");
    }
    s = sub(r"(?<=[\x{0600}-\x{06FF}]ه) (اند|ایم|اید|ام|ای)(?![\x{0600}-\x{06FF}])", "\u{200c}\\1", &s);
    for (en, a, b) in TERM_FIXES {
        if search(en, src) {
            s = sub(a, b, &s);
        }
    }
    if search(r"(?i)\b(?:he|she|him|her|er|sie|ihn|ihr|hij|zij|hem|haar|il|elle|lui)\b", src)
        && !search(r"(?i)\b(?:it|its|es|het|ce|cela|ça)\b", src) {
        s = sub(&format!("(?<![\\x{{0600}}-\\x{{06FF}}\\x{{200c}}])آن(?= (?:{HE_VERBS})(?![\\x{{0600}}-\\x{{06FF}}\\x{{200c}}]))"), "او", &s);
    }
    let s = strip(&roman_in_text(&s)).to_string();
    let s = sub_fn(r"(?<![A-Za-z0-9.])[0-9]+(?:[.][0-9]+)*(?![A-Za-z0-9])", &s, |c| {
        c[0].chars().map(|ch| if ch.is_ascii_digit() { char::from_u32('۰' as u32 + (ch as u32 - '0' as u32)).unwrap() } else { ch }).collect()
    });
    if search(r#"[.!?][’”"')]*$"#, strip(src)) && search(r"[\p{L}\d]$", &s) {
        return s + ".";
    }
    s
}

fn roman_value(t: &str) -> Option<i32> {
    if t.is_empty() || t.len() > 7 || !t.chars().all(|c| "IVXLC".contains(c)) {
        return None;
    }
    let val = |c| match c { 'I' => 1, 'V' => 5, 'X' => 10, 'L' => 50, _ => 100 };
    let v: Vec<i32> = t.chars().map(val).collect();
    Some((0..v.len()).map(|i| if i + 1 < v.len() && v[i] < v[i + 1] { -v[i] } else { v[i] }).sum())
}

fn fa_number(n: i32) -> String {
    n.to_string().chars().map(|d| char::from_u32('۰' as u32 + d.to_digit(10).unwrap_or(0)).unwrap_or(d)).collect()
}

fn roman_heading(p: &str) -> Option<String> {
    roman_value(strip_chars(strip(p), ".")).map(fa_number)
}

fn roman_in_text(s: &str) -> String {
    sub_fn(r"\b[IVX]{2,6}\b", s, |c| {
        let t = g(c, 0).unwrap_or("");
        match roman_value(t) {
            Some(n) if fullmatch(r"X{0,3}(IX|IV|V?I{0,3})", t) => fa_number(n),
            _ => t.to_string(),
        }
    })
}

fn model_words(sentences: &[String], lang: &str) -> Option<Vec<String>> {
    if sentences.is_empty() {
        return Some(Vec::new());
    }
    let sp = nllb_sp()?;
    let src = crate::text::nllb_code(lang);
    let lines: Vec<String> = sentences
        .iter()
        .map(|s| {
            let mut t = vec![src.to_string()];
            let s = if lang == "nl" { modern_dutch(s) } else { s.clone() };
            t.extend(sp.encode_pieces(&tidy_source(&s)));
            t.push("</s>".into());
            t.join(" ")
        })
        .collect();
    let accurate = ACCURATE.load(std::sync::atomic::Ordering::Relaxed);
    let opts = if mobile() && !accurate {
        // Mobile CPU fast mode: greedy beam=1 is ~3x faster with smooth streaming
        Options { beam: 1, max_batch: 8, max_len: 192, repetition_penalty: 1.1 }
    } else if mobile() {
        // Mobile CPU accurate mode: beam=3 for noticeably better Persian fluency
        Options { beam: 3, max_batch: 8, max_len: 260, repetition_penalty: 1.12 }
    } else {
        Options { beam: 3, max_batch: 16, max_len: 300, repetition_penalty: 1.1 }
    };
    let out = with_model(|m| m.translate(&lines.join("\n"), "pes_Arab", &opts))??;
    complete_model_output(sentences,
        out.split('\n')
            .map(|h| {
                let toks: Vec<String> = h.split(' ').filter(|t| !t.is_empty() && *t != "pes_Arab" && *t != "</s>").map(|t| t.to_string()).collect();
                sp.decode_pieces(&toks)
            })
            .collect(),
    )
}

fn complete_model_output(sentences: &[String], words: Vec<String>) -> Option<Vec<String>> {
    if words.len() != sentences.len() || words.iter().zip(sentences).any(|(out, src)| out.trim().is_empty() && !src.trim().is_empty()) {
        return None;
    }
    Some(words)
}

fn word_count(s: &str) -> usize {
    s.split_whitespace().filter(|w| w.chars().any(|c| c.is_alphabetic())).count()
}

fn lost_words(src: &str, fa: &str) -> bool {
    let n = word_count(src);
    let min_ratio = if mobile() && !ACCURATE.load(std::sync::atomic::Ordering::Relaxed) { 0.42 } else { 0.60 };
    n >= 8 && (word_count(fa) as f32) < min_ratio * n as f32
}

fn two_clauses(s: &str) -> Option<(String, String, &'static str)> {
    let mid = s.len() / 2;
    let side_ok = |b: usize, w: usize| word_count(&s[..b]) >= 3 && word_count(&s[b + w..]) >= 3;
    let best = |pat: &str| s.match_indices(pat).map(|(b, _)| b).filter(|&b| side_ok(b, pat.len())).min_by_key(|&b| b.abs_diff(mid));
    let (b, w, sep) = if let Some(b) = best("; ") {
        (b, 2, "؛ ")
    } else if let Some(b) = best(": ") {
        (b, 2, ": ")
    } else {
        (best(", ")?, 2, "، ")
    };
    Some((strip(&s[..b]).to_string(), strip(&s[b + w..]).to_string(), sep))
}

fn recover_lost(sentences: &[String], first: Vec<String>, lang: &str) -> Vec<String> {
    let mut parts: Vec<Vec<(String, String, &'static str)>> =
        sentences.iter().zip(&first).map(|(s, f)| vec![(s.clone(), f.clone(), "")]).collect();
    let passes = if mobile() { 1 } else { 2 };
    for _ in 0..passes {
        let mut asked: Vec<String> = Vec::new();
        for sent in parts.iter_mut() {
            let mut next = Vec::new();
            for (src, fa, sep) in sent.drain(..) {
                match if lost_words(&src, &fa) { two_clauses(&src) } else { None } {
                    Some((l, r, mid)) => {
                        asked.push(l.clone());
                        asked.push(r.clone());
                        next.push((l, String::new(), mid));
                        next.push((r, String::new(), sep));
                    }
                    None => next.push((src, fa, sep)),
                }
            }
            *sent = next;
        }
        if asked.is_empty() {
            break;
        }
        let Some(words) = model_words(&asked, lang) else { break };
        let mut it = words.into_iter();
        for sent in parts.iter_mut() {
            for part in sent.iter_mut().filter(|p| p.1.is_empty()) {
                part.1 = it.next().unwrap_or_default();
            }
        }
    }
    parts
        .iter()
        .zip(first)
        .map(|(sent, f)| {
            let joined: String = sent.iter().map(|(_, fa, sep)| format!("{}{sep}", strip_chars(strip(fa), if sep.is_empty() { "" } else { ".،؛" }))).collect();
            if word_count(&joined) > word_count(&f) { joined } else { f }
        })
        .collect()
}

pub fn translate_sentences(sentences: &[String], lang: &str) -> Vec<String> {
    if sentences.is_empty() {
        return Vec::new();
    }
    let Some(first) = model_words(sentences, lang) else { return sentences.to_vec() };
    let words = recover_lost(sentences, first, lang);
    if std::env::var("KHANA_RAW_TRANSLATION").is_ok() {
        return words;
    }
    words.iter().zip(sentences).map(|(h, src)| tidy_farsi(src, h)).collect()
}

pub fn translate_title(title: &str, lang: &str) -> String {
    split(r"\.\s+", &nfkc(title))
        .iter()
        .map(|p| strip_chars(strip(p), ". ").to_string())
        .filter(|p| !p.is_empty())
        .map(|p| translate_sentences(&[p], lang).join(" "))
        .map(|t| strip_chars(strip(&t), ".").to_string())
        .collect::<Vec<_>>()
        .join("، ")
}

pub fn translate_page(paras: &[String], lang: &str) -> Vec<String> {
    let sents: Vec<Vec<String>> = paras.iter().map(|p| split_source_sentences(&nfkc(p))).collect();
    let flat: Vec<String> = sents.iter().flatten().cloned().collect();
    let tr = translate_sentences(&flat, lang);
    let mut out = Vec::new();
    let mut k = 0;
    for (p, ss) in paras.iter().zip(&sents) {
        if let Some(h) = roman_heading(p) {
            out.push(h);
            k += ss.len();
            continue;
        }
        out.push(tr[k..(k + ss.len()).min(tr.len())].join(" "));
        k += ss.len();
    }
    out
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adverb_tanwin_once() {
        assert_eq!(tidy_farsi("later", "بعدا با او رفتند"), "بعداً با او رفتند");
        assert_eq!(tidy_farsi("later", "بعداً با او رفتند"), "بعداً با او رفتند");
        assert_eq!(tidy_farsi("never", "اصلاً نه"), "اصلاً نه");
        assert_eq!(tidy_farsi("But how about work?", "اما کار چطوره؟"), "اما کار چطور است؟");
        assert_eq!(tidy_farsi("class is fighting class", "طبقه با کلاس مبارزه می‌کند"), "طبقه با طبقه مبارزه می‌کند");
        assert_eq!(tidy_farsi("the first class of the school", "اولین کلاس مدرسه"), "اولین کلاس مدرسه");
        assert_eq!(tidy_source("the burden of war be born by the possessing classes"), "the burden of war be borne by the possessing classes");
        assert_eq!(tidy_source("He was born by the sea."), "He was born by the sea.");
        assert_eq!(tidy_source("The outlook is anything but promising."), "The outlook is far from promising.");
        assert_eq!(tidy_farsi("Rosa Luxemburg", "روزها لوکزامبورگ و روزها لوکسمبرگ؛ روزها گذشت"), "رزا لوکزامبورگ و رزا لوکسمبرگ؛ روزها گذشت");
    }
}

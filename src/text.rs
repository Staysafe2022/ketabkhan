
use crate::consts::*;
use crate::difflib;
use crate::phon::pronounce_word;
use crate::pyre::*;
use crate::vocab::{english_phonemes, farsi_words, nllb_sp};
use std::collections::{HashMap, HashSet};

pub use crate::consts::{HEH, YEH_KAF};

pub const CHARS_PER_TEXT_PAGE: usize = 2200;

/// «قصه ی من»: a ی standing alone after a word in ه is that word's ezafe; a later step made «یمن» (Yemen) of it and the next word
fn lone_yeh_to_its_word(text: &str) -> String {
    sub(r"(?<![\u0600-\u06FF\uFB50-\uFEFC\u200c])([\u0621-\u06CC\uFB50-\uFEFC\u200c]{2,}[هﻩﻪ])\s[یيﯼﻱ](?=\s[\u0621-\u06CC\uFB50-\uFEFC])", "\\1\u{200c}ی", text)
}

/// A heading made bold by printing it twice, a point apart: «چند حرف» came out «چندچند حرف‌حرف». The second copy of a
/// piece that lies almost on the first, with the same text and size, is dropped
pub fn drop_overprints(items: &mut Vec<LayoutItem>) {
    let mark = |c: &char| ('\u{064b}'..='\u{0652}').contains(c);
    let mut seen: std::collections::HashMap<String, Vec<usize>> = std::collections::HashMap::new();
    let mut keep = vec![true; items.len()];
    let mut fuller: Vec<(usize, String)> = Vec::new();
    for (k, i) in items.iter().enumerate() {
        if i.s.trim().is_empty() {
            continue;
        }
        let near = |o: &LayoutItem| (o.size - i.size).abs() < 0.05 * i.size.max(1.0)
            && (o.x0 - i.x0).abs() < 0.2 * i.size && (o.top - i.top).abs() < 0.2 * i.size && (o.x1 - i.x1).abs() < 0.2 * i.size;
        // (the two copies of «عَلَم» may be cut apart with the vowel marks in different pieces)
        let bare: String = i.s.chars().filter(|c| !mark(c)).collect();
        let list = seen.entry(if bare.trim().is_empty() { i.s.clone() } else { bare }).or_default();
        if let Some(&j) = list.iter().find(|&&j| near(&items[j])) {
            keep[k] = false;
            if i.s.chars().filter(mark).count() > items[j].s.chars().filter(mark).count() {
                fuller.push((j, i.s.clone()));
            }
        } else {
            list.push(k);
        }
    }
    for (j, t) in fuller {
        items[j].s = t;
    }
    // Latin text printed twice comes as pieces that each begin with the letter the piece before ended with, on the very
    // same spot: «ya», «as», «sh» for «yash»
    let mut latin: Vec<usize> = (0..items.len()).filter(|&k| keep[k] && !items[k].s.is_empty() && items[k].s.chars().all(|c| c.is_ascii_graphic())).collect();
    latin.sort_by(|&a, &b| items[a].x0.total_cmp(&items[b].x0).then(items[a].x1.total_cmp(&items[b].x1)));
    let mut ends: Vec<(f64, f64, f64, char)> = Vec::new(); // per line: top, size, right end, last letter
    for k in latin {
        let i = &mut items[k];
        let letter = (i.x1 - i.x0) / i.s.len() as f64;
        let last = i.s.chars().last().unwrap();
        let Some(e) = ends.iter_mut().find(|e| (e.0 - i.top).abs() < 0.1 * i.size && (e.1 - i.size).abs() < 0.05 * i.size) else {
            ends.push((i.top, i.size, i.x1, last));
            continue;
        };
        if letter > 0.0 && i.s.starts_with(e.3) && e.2 - i.x0 > 0.5 * letter && e.2 - i.x0 < 1.6 * letter {
            i.s.remove(0);
            i.x0 = e.2.min(i.x1);
            keep[k] = !i.s.is_empty();
        }
        if i.x1 > e.2 {
            (e.2, e.3) = (i.x1, last);
        }
    }
    let mut k = 0;
    items.retain(|_| { k += 1; keep[k - 1] });
}

/// A letter or mark written from right to left (Hebrew to Arabic, and the old ready-shaped forms)
fn rtl_char(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}')
}

pub fn rtl(s: &str) -> bool {
    s.chars().any(rtl_char)
}

fn rtl_count(s: &str) -> usize {
    s.chars().filter(|&c| rtl_char(c)).count()
}

pub fn has_latin(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_alphabetic())
}

fn fa_word_chars() -> &'static str {
    r"\u0621-\u063A\u0641-\u064Aیپچژکگ"
}


/// Quotes set the wrong way round (که»واقعیت … است«و): some books swap « and » all
/// through. When most paragraphs that quote open with », the whole book is turned round,
/// and the marks get the spaces a reader expects. Decided once per book, since a line or a
/// paragraph alone can begin halfway through a quote.
pub fn turn_book_quotes(pages: &mut [Vec<String>]) {
    let (mut right, mut wrong) = (0usize, 0usize);
    for p in pages.iter().flatten() {
        match p.chars().find(|c| *c == '\u{00ab}' || *c == '\u{00bb}') {
            Some('\u{00ab}') => right += 1,
            Some(_) => wrong += 1,
            None => {}
        }
    }
    // A short book has few quotes, but the spaces around them tell as well: « اسم »آدی« و» has a space before » and none
    // after it, every time. Then it is turned round even with one quote.
    let spaced = |opens: &str| pages.iter().flatten().filter(|p| search(&format!(r"(?:^|\s){opens}[^\s.,\u060c\u061b:!?\u061f)\]\u00ab\u00bb]"), p)).count();
    let all_wrong = wrong > right && spaced("\u{00bb}") > 0 && spaced("\u{00ab}") == 0;
    if !all_wrong && (wrong < 5 || wrong < 2 * right) {
        return;
    }
    for p in pages.iter_mut().flatten() {
        if !p.contains(['\u{00ab}', '\u{00bb}']) {
            continue;
        }
        let t: String = p.chars().map(|c| match c { '\u{00ab}' => '\u{00bb}', '\u{00bb}' => '\u{00ab}', c => c }).collect();
        // (the text here may still be in the PDF's presentation forms, so any letter or mark counts)
        let t = sub(r"(?<=[^\s(\[\u00ab\u00bb])\u00ab", " \u{00ab}", &t);
        let t = sub(r"\u00bb(?=[^\s.,\u060c\u061b:!?\u061f)\]\u00ab\u00bb])", "\u{00bb} ", &t);
        let t = sub(r"\u00ab\s+", "\u{00ab}", &t);
        let t = sub(r"\s+\u00bb", "\u{00bb}", &t);
        let t = quote_suffix(&t);
        *p = strip(&sub(r" {2,}", " ", &t)).to_string();
    }
}

/// A suffix or ezafe kasra after a closing quote belongs to the quoted word: «حقیقت»ی is
/// read as «حقیقتی».
fn quote_suffix(t: &str) -> String {
    let t = sub(&format!(r"(?<=[{FA_LETTER}])\u00bb ?(\u06cc|\u0627\u06cc|\u0650)(?![{FA_LETTER}\u200c])"), "\u{200c}\\1\u{00bb}", t);
    let t = t.replace("\u{200c}\u{0650}", "\u{0650}");
    sub(r"\u00bb +(?=[.,\u060c\u061b:!?\u061f)\]])", "\u{00bb}", &t)
}

/// A stretched letter («جامعـه») that a PDF's font turns into a sign: «جامع;;ه», «خ**انواده», «ب=ه», «فرGق». The sign goes where the
/// word is known without it; also where a half is no word, if the sign is none that could stand between two words
fn mend_stretch_signs(t: &str) -> String {
    let run = format!(r"[{FA_LETTER}\u200c]+(?:(?:;{{1,3}}|&{{1,3}}|#{{1,3}}|\*{{1,3}}|={{1,3}}|\?{{1,3}}|[A-Z])[{FA_LETTER}\u200c]+)+");
    if !t.contains(|c: char| matches!(c, ';' | '&' | '#' | '*' | '=' | '?') || c.is_ascii_uppercase()) {
        return t.to_string();
    }
    let words = crate::vocab::farsi_words();
    let known = |w: &str| words.contains(w) || w.split_once('\u{200c}').is_some_and(|(stem, _)| stem.chars().count() > 1 && words.contains(stem));
    sub_fn(&run, t, |c| {
        let sign = |c: char| c.is_ascii();
        let whole: String = c[0].chars().filter(|c| !sign(*c)).collect();
        let half = c[0].split(sign).any(|p| !p.is_empty() && p != "و" && !(p.chars().count() > 1 && known(p)));
        // («گفت;و رفت»: there the sign stands between two words)
        let two = c[0].contains(';') && c[0].split(sign).any(|p| p == "و");
        if !two && !words.is_empty() && (known(&whole) || half && c[0].chars().all(|c| !sign(c) || matches!(c, ';' | '&' | '#' | '*'))) { whole } else { c[0].to_string() }
    })
}

pub fn repair(line: &str, reversed_text: bool, persian_yeh: bool) -> String {
    let mut t = translate_map(&nfkc(line), HEH);
    // (a soft hyphen only says where a line may be broken: at the end of one, the word goes on in the next)
    if t.contains('\u{ad}') {
        t = sub(r"(?<=\w)\u00ad\s+(?=\w)|\u00ad", "", &t);
    }
    if !reversed_text && rtl(&t) {
        t = mend_cut_letters(&t);
    }
    t = sub(FOOTNOTE_REF, " ", &t);
    t = sub(r"(?:https?://|www\.)\S+|[\w.+-]+@[\w-]+\.[\w.]+|[\ue000-\uf8ff]", " ", &t);
    let fw = fa_word_chars();
    t = sub(&format!(r"[\[\]]\s*[\d۰-۹٠-٩]{{1,2}}(?=[{fw}])|(?<=[{fw}])[\d۰-۹٠-٩]{{1,2}}\s*[\[\]]"), " ", &t);
    if rtl(&t) {
        t = sub(CITATION, " ", &t);
        t = sub(PAGE_REF, " ", &t);
        t = sub(r"(?:[\d۰-۹٠-٩]{1,3}\s*\.\s*)?نگاه کنید به\s*[:.]?\s*(?:[\d۰-۹٠-٩]{1,3}\s*\.?)?\s*$", "", strip(&t));
        // («و...» keeps its three dots; the dotted line of a table of contents is only a stop)
        t = sub_fn(r"([،,:؛.])(?:\s*\1)+", &t, |c| {
            if &c[1] == "." && (3..=5).contains(&c[0].matches('.').count()) { "...".into() } else { c[1].to_string() }
        });
    }
    if reversed_text && rtl(&t) {
        t = t.chars().rev().collect();
        t = sub_fn(LTR_RUN_RE, &t, |c| c[0].chars().rev().collect());
        t = translate_map(&t, MIRROR);
    } else if rtl(&t) {
        // English already bracketed the right way round stays as it is: some PDFs mirror
        // only the Persian brackets («پیرسون» (Amy Pearson) beside «سیاه» )۲۰۲۴().
        let held = sub_fn(r"\([A-Za-z][^()\u0600-\u06FF]*\)", &t, |c| c[0].replace('(', "\u{e010}").replace(')', "\u{e011}"));
        if held.chars().find(|c| *c == '(' || *c == ')') == Some(')') {
            t = translate_map(&held, BRACKETS).replace('\u{e010}', "(").replace('\u{e011}', ")");
        }
    }
    if rtl(&t) {
        t = sub(r"(?<=[»”])[\d۰-۹٠-٩]{1,2}(?=\s+[ء-ی])", "", &t);
    }
    t = sub(r"\(\(+", " «", &t);
    t = sub(r"\(\s*»", "»", &t);
    t = sub(r"([(\[«])\s+", r"\1", &t);
    t = sub(r"\s+([)\]»])", r"\1", &t);
    // (not before a dot that starts a Latin word: «in .DLLs», «the .NET»; looked for once in every run of spaces)
    t = sub(r"(?<!\s)\s+([,،؛:!?؟]|\.(?![A-Za-z0-9]))", r"\1", &t);
    // («گفت:اگر», «می‌نویسد:روزی», «برویم؟...چه», «(…)».من»: the next word is glued to the mark before it)
    t = sub(r"([،؛]|(?<!\()[:!؟])(?=[ء-غف-يپچژکگی])", r"\1 ", &t);
    t = sub(r"([!؟](?:\.{2,}|…)|[!؟)»]\.)(?=[ء-غف-يپچژکگی])", r"\1 ", &t);
    t = sub(r"»\((?=[ء-غف-يپچژکگی])", "» (", &t);
    t = sub(&format!(r"(?<=[{FA_LETTER}]{{2}})\.(?=[{FA_LETTER}]{{2}})"), ". ", &t);
    t = sub(&format!(r"(?<=[{FA_LETTER}]{{2}}\.\.\.)(?=[{FA_LETTER}]{{2}}|[(«])"), " ", &t);
    t = sub(r"(?<=[ء-ی])[()](?=[ء-ی])", " ", &t);
    // (left over when a bracketed English title breaks across lines)
    t = sub(r"\s*\(\s*\)\s*", " ", &t);
    if persian_yeh {
        t = translate_map(&t, YEH_KAF);
    }
    t = t.replace('\u{0640}', "");
    t = mend_stretch_signs(&t);
    // («رِا», «استِ»: no kasra ever stands before an alef: this file's font puts them anywhere)
    if t.contains("\u{0650}ا") {
        t = t.replace('\u{0650}', "");
    }
    // («دقیقاا», «صرفاا»: the tanwin read as a second alef)
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])(دقیق|مرتب|کامل|صرف|طبع|نسبت|عمدت|اساس|اصول|ظاهر|مطلق|معمول|مستقیم|فعل|عمل|واقع|قطع|حتم|شدید|عمیق|صریح|رسم|تقریب|احتمال|بعض|غالب|سابق|قبل|بعد|اخیر|لطف|مثل|مسلم|متقابل|مشخص|خصوص|مجموع|مجدد|سریع|فور|اصل|نهایت|ضمن|عموم|ذات|شخص|موقت|تمام|جزئ|علن|عمد|قانون|یقین)اا(?![{FA_LETTER}\u200c])"), "\\1اً", &t);
    // Typesetting slips seen in books: an adverb's tanwin glued to the
    // next word, a stray tanwin standing in for a half-space, and a lone
    // kasra after a space. (Quotes set the wrong way round: turn_book_quotes.)
    t = sub(&format!(r"(?<=[{FA_LETTER}])(\u0627\u064b|\u064b\u0627)(?=[{FA_LETTER}])"), "\\1 ", &t);
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])(\u0646?\u0645\u06cc)\u064b(?=[{FA_LETTER}])"), "\\1\u{200c}", &t);
    t = sub(&format!(r"(?<=[{FA_LETTER}])\u064b(?=[{FA_LETTER}])"), "", &t);
    t = sub(&format!(r"(?<=[{FA_LETTER}\u200c])\s+\u0650(?=\s|$)"), "\u{0650}", &t);
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])([\u064b-\u0652])([{FA_LETTER}])"), r"\2\1", &t);
    t = t.replace("آ\u{0651}", "آ");
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])ماهِی(?![{FA_LETTER}\u200c])"), "ماهیِ", &t);
    if rtl(&t) {
        t = quote_suffix(&t);
    }
    t = sub(r"([\u064b-\u0652])([^\u064b-\u0652\s]{1,2})\1", r"\2\1", &t);
    // A PDF diacritic can split a word right after the mark («مُ رده», «مِ ن», «جُ نگ», «پهِ ن», «چرخَ ش»): rejoin when one side is a single letter and the joined word is known
    t = sub_fn(&format!(r"(?<![{FA_LETTER}\u200c])([{FA_LETTER}]{{1,5}}[\u064e-\u0652])\s+([{FA_LETTER}]{{1,6}})(?![{FA_LETTER}\u200c])"), &t, |c| {
        let bare = |s: &str| translate_map(s, YEH_KAF).chars().filter(|ch| !('\u{064b}'..='\u{0655}').contains(ch)).collect::<String>();
        let (a, b) = (bare(&c[1]), bare(&c[2]));
        if (a.chars().count() == 1 || b.chars().count() == 1) && farsi_words().contains(&format!("{a}{b}")) {
            format!("{}{}", &c[1], &c[2])
        } else {
            c[0].to_string()
        }
    });
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])ک\u0651لی(?![{FA_LETTER}\u200c])"), "کل\u{0651}ی", &t);
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])پ\u0650ر(?![{FA_LETTER}\u200c])"), "پر\u{0650}", &t);
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])ابوال\u064fحسن(?![{FA_LETTER}\u200c])"), "ابوالح\u{064f}س\u{0652}ن", &t);
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])پر\u064eپر(?![{FA_LETTER}\u200c])"), "پ\u{064e}رپ\u{064e}ر", &t);
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])چر\u064eخش(?![{FA_LETTER}\u200c])"), "چرخ\u{064e}ش", &t);
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])راپر(?![{FA_LETTER}\u200c])"), "را پر", &t);
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])عطرعلف"), "عطر علف", &t);
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])ازدنیا(?![{FA_LETTER}\u200c])"), "از دنیا", &t);
    t = strip(&sub(r"[ \t\u00a0]+", " ", &t)).to_string();
    t = sub(r"(?<![\w\u200c])ب(?=آ)", "به ", &t);
    t = sub(r"(?<=[\u0621-\u063A\u0641-\u064A\u067E\u0686\u0698\u06A9\u06AF\u06CC])(?=[0-9۰-۹٠-٩])", " ", &t);
    t = sub(
        r"(?<=[0-9۰-۹٠-٩])(?=[\u0621-\u063A\u0641-\u064A\u067E\u0686\u0698\u06A9\u06AF\u06CC])(?!(?:ام|امین|مین|م)(?![\u0621-\u06CC]))",
        " ",
        &t,
    );
    t = sub(r"الهل(?![\w])", "الله", &t);
    t = sub(r"(?<![\w\u200c])االله(?![\w])", "الله", &t);
    t = sub_fn(r"(?<![\w\u200c])([\u0621-\u06CC]{2,6}) الله(?![\w])", &t, |c| {
        let g1 = &c[1];
        if farsi_words().contains(&translate_map(&format!("{g1}الله"), YEH_KAF)) && !OCR_SHORT_WORDS.contains(&g1) {
            format!("{g1}\u{200c}الله")
        } else {
            c[0].to_string()
        }
    });
    t = sub_fn(MI_PREFIX, &t, |c| format!("{}\u{200c}", &c[1]));
    t = sub_fn(MI_GLUED, &t, |c| format!("{}\u{200c}", &c[1]));
    t = sub_fn(&format!(r"(?<![{FA_LETTER}\u200c])([{FA_LETTER}]{{2,}}(?:ده|ته))(است|اند|ایم|اید)(?![{FA_LETTER}])"), &t, |c| {
        // «گفتهاست» is «گفته‌است», but «وقتهاست» is «وقت‌هاست»: «گفتن» is a verb, «وقتن» is no word
        let stem = c[1].strip_suffix('ه').unwrap_or(&c[1]);
        let costs = crate::vocab::word_costs();
        let cost = |w: &str| costs.get(translate_map(w, YEH_KAF).as_str()).map_or(99.0, |v| v.cost);
        if &c[2] == "است" && cost(stem) < 12.0 && cost(stem) + 1.5 < cost(&c[1]) && cost(&format!("{stem}ن")) > 13.5 {
            return format!("{stem}\u{200c}هاست");
        }
        // «اژدهایم» is «اژدها» with «یم», not a word «اژده»
        if cost(&format!("{}ا", &c[1])) + 2.0 < cost(&c[1]) {
            return c[0].to_string();
        }
        format!("{}\u{200c}{}", &c[1], &c[2])
    });
    // Glued past participle + auxiliary («پوشیدهبودند», «خوابیدهبود», «درآوردهباشد», «چیدهشدهبود»): split before the auxiliary
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])([{FA_LETTER}]{{2,}}(?:ده|ته))(بود(?:م|ی|یم|ید|ند)?|باش(?:م|ی|د|یم|ید|ند))(?![{FA_LETTER}])"), "\\1 \\2", &t);
    t = sub(&format!(r"(?<![{FA_LETTER}\u200c])([{FA_LETTER}]{{2,}}(?:ده|ته))(شده)(?=\s+بود|\s+باش)"), "\\1 \\2", &t);
    t = sub_fn(&format!(r"(?<![{FA_LETTER}])([{FA_LETTER}]{{2,}})ه(ای|ی|اش|ام|ات|اند|ایم|اید|ایی)(?![{FA_LETTER}\u200c])"), &t, |c| {
        let rest = &t[c.get(0).unwrap().end()..];
        if heh_ends_the_word(&c[1], &c[2], rest) { format!("{}ه\u{200c}{}", &c[1], &c[2]) } else { c[0].to_string() }
    });
    let before = t.clone();
    t = sub_fn(WORD_SUFFIX, &t, |c| {
        // «بز آقا گر شد», «گوشت‌های گاو گر», «دچار گری شده»: the mange, not an ending
        let m = c.get(0).unwrap();
        let word = before[..m.start()].rsplit(|ch: char| !ch.is_alphabetic()).next().unwrap_or("");
        if matches!(&c[1], "گر" | "گری") && matches!(word, "گاو" | "آقا" | "دچار") {
            return m.as_str().to_string();
        }
        format!("\u{200c}{}", &c[1])
    });
    t = sub_fn(SPLIT_WORDS, &t, |c| {
        JOINED.iter().find(|(k, _)| *k == &c[1]).map(|(_, v)| v.to_string()).unwrap_or_else(|| c[0].to_string())
    });
    t = sub_fn(PREFIXED_VERB, &t, |c| format!("{}\u{200c}", &c[1]));
    let before = t.clone();
    t = sub_fn(HA_SUFFIX, &t, |c| {
        // «همه جا تر و تمیز است», «خانه را تر و تمیز کرد», «ای وای های های»: words of their own, not endings
        let m = c.get(0).unwrap();
        let word = before[..m.start()].rsplit(|ch: char| !ch.is_alphabetic()).next().unwrap_or("");
        let wet = g(c, 1) == Some("تر") && (word == "جا" || [" و تمیز", " و تازه", " و خشک"].iter().any(|x| before[m.end()..].starts_with(x)));
        if wet || g(c, 1).is_some() && matches!(word, "و" | "را" | "که" | "وای") {
            return m.as_str().to_string();
        }
        format!("\u{200c}{}", g(c, 1).or(g(c, 2)).or(g(c, 3)).unwrap_or(""))
    });
    t = crate::normfa::join_compounds(&t);
    t = sub(r"(?<![ء-غف-يپچژکگی\u200c])نوار\u200c?پیچ", "نوارپیچ", &t);
    // Some PDFs encode the Persian word "تأثیر" as two text spans with
    // an artificial space after "تأ". Keep this narrowly scoped so real
    // word boundaries are preserved.
    t = sub(r"تأ\s+ثیر", "تأثیر", &t);
    // (again: only now does a line have its Persian ی and its half-spaces, as the misprints are written there)
    if reversed_text || !rtl(&t) { t } else { mend_misprints(mend_bracket_stops(t)) }
}

/// Old files lost the half-space after «ه»: «لحظهای», «بچهاش», «میوهای» are لحظه, بچه, میوه with an ending, and «حرفهای» is
/// حرف with «های». The words before and with the «ه» are weighed: «لحظ» is no word (`rest`: the text right after it)
fn heh_ends_the_word(stem: &str, end: &str, rest: &str) -> bool {
    // no verb in the past has a plural («چرا نگفتهای؟»); «کردهای» may be the Kurds
    const PAST: &[&str] = &["شد", "نشد", "دید", "ندید", "گرفت", "نگرفت", "گفت", "نگفت", "انداخت", "گذاشت", "نگذاشت", "کشید", "نکشید", "آورد", "نیاورد", "رفت",
        "نرفت", "آمد", "نیامد", "خورد", "نخورد", "نوشت", "ننوشت", "شنید", "نشنید", "فهمید", "نفهمید", "پوشید", "نشست", "ننشست", "خوابید", "رسید", "نرسید", "پسندید",
        "نکرد", "ترسید", "پرسید", "خرید", "فروخت", "ریخت", "گشت", "برگشت", "افتاد", "ایستاد", "فرستاد",
        "بود", "نبود", "خواند", "نخواند", "برید", "نبرید", "نکند", "تپاند", "خشکید", "گذشت", "نگذشت", "شناخت", "نشناخت", "دانست", "ندانست", "توانست", "نتوانست", "خواست", "نخواست", "شکست", "نشکست", "ساخت", "نساخت", "یافت", "نیافت"];
    let next = rest.chars().find(|x| !matches!(x, ' ' | '\u{0654}'));
    let costs = crate::vocab::word_costs();
    let cost = |w: &str| costs.get(translate_map(w, YEH_KAF).as_str()).map_or(99.0, |v| v.cost);
    let k = translate_map(stem, YEH_KAF);
    if PAST.contains(&k.as_str()) || k == "کرد" && matches!(next, Some(c) if !c.is_alphabetic()) && end != "ی" {
        return end != "ات";
    }
    // («خواهی», «گناهی»: there the «ه» is said, and nothing was lost)
    if k.ends_with('ا') || k == "خان" {
        return k == "خان"; // (a house, far more often than the khans)
    }
    let (bare, with) = (cost(&k), cost(&format!("{k}ه")));
    // Ezafe plural «…های» cannot end a clause or precede «که» or a copula/verb («سفرهای که» → «سفره‌ای که», «پرندهای،» → «پرنده‌ای،»)
    if end == "ای" && with < 15.0 && k.chars().count() >= 3 {
        let next_word = rest.trim_start().split(|c: char| !c.is_alphabetic() && c != '\u{200c}').next().unwrap_or("");
        let stops = next.is_none() || matches!(next, Some('،' | '؛' | '.' | '!' | '؟' | '«' | '»' | ')' | '…' | ',' | ';' | '?'))
            || matches!(next_word, "که" | "است" | "بود" | "شد" | "هست" | "نیست" | "دارد" | "ندارد" | "کرد" | "زد" | "کشید" | "داشت" | "آورد");
        if stops {
            return true;
        }
    }
    // («عاشقانه» and «عاشقان»: the lovers; «قوهای»: swans)
    if with >= 17.0 || bare < with + 2.0 || k.ends_with("ان") && bare < 99.0 || k.chars().count() == 2 && bare < 13.5 {
        return false;
    }
    // a word of its own: «الهام», «اتهام»
    matches!(end, "ای" | "ایم" | "اید" | "ایی") || cost(&format!("{k}ه{end}")) > with + 3.0
}


fn word_char(c: char) -> bool {
    (('\u{0621}'..='\u{06cc}').contains(&c) && !('\u{0660}'..='\u{0669}').contains(&c))
        || ('\u{fb50}'..='\u{fdff}').contains(&c)
        || ('\u{fe70}'..='\u{fefc}').contains(&c)
        || c == '\u{200c}'
}

fn lookup_key(w: &str) -> String {
    translate_map(&translate_map(&nfkc(w), HEH), YEH_KAF).replace(['\u{200c}', '\u{0640}'], "")
}

const UNSEEN: f32 = 20.0;
const FRAGMENT_COST: f32 = 9.3;
const LETTER_NAMES: &[&str] = &["ای", "بی", "سی", "دی", "اف", "جی", "اچ", "آی", "کی", "ال", "ام", "ان", "او", "پی", "کیو", "آر", "اس", "تی", "یو", "وی", "دبلیو", "اکس", "وای", "زد", "زی"];

#[derive(Default)]
pub struct DocWords {
    words: HashMap<String, u32>,
    pairs: std::collections::HashSet<String>,
}

impl DocWords {
    pub fn wipe(&mut self) {
        for (mut w, _) in self.words.drain() {
            crate::ffi::wipe::string(&mut w);
        }
        crate::ffi::wipe::set(&mut self.pairs);
    }

    pub fn count(pages: &[Vec<String>]) -> DocWords {
        let mut raw: HashMap<&str, u32> = HashMap::new();
        let mut raw_pairs: std::collections::HashSet<(&str, &str)> = std::collections::HashSet::new();
        for para in pages.iter().flatten() {
            for w in para.split(|c: char| !word_char(c)).filter(|w| !w.is_empty()) {
                *raw.entry(w).or_default() += 1;
            }
            let toks: Vec<&str> = para.split(' ').collect();
            for t in toks.windows(2) {
                if !t[0].is_empty() && !t[1].is_empty() && t[0].chars().all(word_char) && t[1].chars().all(word_char) {
                    raw_pairs.insert((t[0], t[1]));
                }
            }
        }
        let mut words: HashMap<String, u32> = HashMap::with_capacity(raw.len());
        for (w, n) in raw {
            *words.entry(lookup_key(w)).or_default() += n;
        }
        let pairs = raw_pairs.into_iter().map(|(a, b)| format!("{} {}", lookup_key(a), lookup_key(b))).collect();
        DocWords { words, pairs }
    }

    fn get(&self, key: &str) -> u32 {
        self.words.get(key).copied().unwrap_or(0)
    }

    fn pair(&self, a: &str, b: &str) -> bool {
        self.pairs.contains(&format!("{a} {b}"))
    }
}

const SUFFIXES: &[&str] = &["اند", "است", "ایم", "اید", "ام", "ای", "تر", "ترین", "ها", "های", "هایی", "ی"];
const SPLIT_ENDINGS: &[&str] = &["های", "هایی", "مان", "تان", "شان", "تری", "ترین", "گری", "گرا", "گرایی", "گرایانه", "سازی", "ساز", "شدگان", "شده", "آمیز", "محور", "پوستی", "انه", "گذاری", "گرایان", "هایشان", "هایمان", "هایش", "هایم", "هایت", "شان", "ست", "دار", "ای", "اند", "است", "ام", "ات", "اش", "ها", "ی"];
const SP_ONLY_COST: f32 = 11.0;
const VERY_RARE_COST: f32 = 14.0;

struct Judge<'a> {
    costs: &'static crate::pyre::QuickMap<Box<str>, crate::vocab::WordCost>,
    doc: &'a DocWords,
}

impl Judge<'_> {
    fn in_vocab(&self, k: &str) -> bool {
        self.costs.contains_key(k)
    }

    fn sp_word(&self, k: &str) -> bool {
        crate::vocab::nllb_sp().is_some_and(|sp| sp.encode(k).len() <= 1)
    }

    fn cost(&self, k: &str) -> f32 {
        match self.costs.get(k) {
            Some(c) => c.cost,
            None if self.sp_word(k) => SP_ONLY_COST,
            None => UNSEEN,
        }
    }

    fn future(k: &str) -> bool {
        k.starts_with("خواه") || k.starts_with("نخواه")
    }

    fn broken(&self, k: &str) -> bool {
        if k.chars().count() == 1 {
            return true;
        }
        if self.in_vocab(k) || Self::future(k) {
            return false;
        }
        !(self.sp_word(k) && self.doc.get(k) >= 2)
    }

    fn rare(&self, k: &str) -> bool {
        self.broken(k) || (self.cost(k) >= FRAGMENT_COST && k.chars().count() <= 3) || self.cost(k) >= VERY_RARE_COST
    }

    fn rare_here(&self, k: &str) -> bool {
        self.broken(k) || (self.rare(k) && self.doc.get(k) <= if k.chars().count() <= 3 { 2 } else { 1 })
    }

    fn fragment(&self, k: &str) -> bool {
        k.chars().count() <= 2 && self.broken(k)
    }

    fn kept_apart(ka: &str, kb: &str) -> bool {
        ka.is_empty() || kb.is_empty() || ka == "و" || kb == "و" || Self::future(ka) || Self::future(kb)
            || (LETTER_NAMES.contains(&ka) && LETTER_NAMES.contains(&kb))
            || (ka == "صمد" && kb.starts_with("بهرنگ")) // (the word list has the name glued)
            // two real words whose letters also make another one: «مرغ حیله گر می خواهد», «بابام هم هی قسم می‌خورد»
            || matches!((ka, kb), ("گر", "می") | ("هم", "هی") | ("آه", "ای") | ("از", "آن" | "انها" | "آنها"))
    }

    fn lookup(&self, ka: &str, kb: &str) -> Option<(String, &crate::vocab::WordCost, bool)> {
        let plain = format!("{ka}{kb}");
        let mut best: Option<(String, bool)> = self.in_vocab(&plain).then(|| (plain.clone(), false));
        let respelled = [kb.strip_prefix("ال").map(|r| format!("{ka}لا{r}")), kb.strip_prefix('آ').filter(|r| ka.chars().count() >= 2 && r.chars().count() >= 2).map(|r| format!("{ka}ا{r}"))];
        for k in respelled.into_iter().flatten() {
            if self.in_vocab(&k) && best.as_ref().is_none_or(|b| self.cost(&k) < self.cost(&b.0)) {
                best = Some((k, true));
            }
        }
        let (k, re) = best?;
        let w = self.costs.get(k.as_str())?;
        Some((k, w, re))
    }

    fn written(parts: &[&str], key: &str, w: &crate::vocab::WordCost, respelled: bool) -> String {
        match &w.spelling {
            Some(s) => s.to_string(),
            None if respelled => key.to_string(),
            None => parts.concat(),
        }
    }

    fn join_two(&self, a: &str, b: &str, after_join: bool) -> Option<(String, f32)> {
        let (ka, kb) = (lookup_key(a), lookup_key(b));
        if Self::kept_apart(&ka, &kb) {
            return None;
        }
        let plain_word = self.costs.get(format!("{ka}هی").as_str()).is_some_and(|w| w.spelling.is_none() && w.cost < VERY_RARE_COST);
        if kb == "هی" && !plain_word && self.costs.get(format!("{ka}ه").as_str()).is_some_and(|w| w.cost < VERY_RARE_COST) {
            return Some((format!("{a}ه\u{200c}ی"), self.cost(&format!("{ka}ه"))));
        }
        if kb == "های" && self.costs.get(format!("{ka}ه").as_str()).is_some_and(|w| w.cost < VERY_RARE_COST) && !self.in_vocab(&ka) {
            return Some((format!("{a}ه\u{200c}ای"), self.cost(&format!("{ka}ه"))));
        }
        // Rejoin stems split mid-word when the right fragment carries an ezafe or plural ending (e.g. «چسب» + «یده‌ی» -> «چسبیده‌ی»)
        for (raw_suf, key_suf, zwnj_out) in [
            ("ه\u{200c}ی", "هی", "ه\u{200c}ی"),
            ("ه\u{200c}ای", "های", "ه\u{200c}ای"),
            ("\u{200c}های", "های", "\u{200c}های"),
            ("\u{200c}ها", "ها", "\u{200c}ها"),
            ("\u{200c}یی", "یی", "\u{200c}یی"),
        ] {
            if let Some(b_stem_raw) = b.strip_suffix(raw_suf) {
                let kb_stem = kb.strip_suffix(key_suf).unwrap_or("");
                if !b_stem_raw.is_empty() || raw_suf.starts_with('ه') {
                    let cand_stem = if raw_suf.starts_with('ه') { format!("{ka}{kb_stem}ه") } else { format!("{ka}{kb_stem}") };
                    if (self.broken(&ka) || kb_stem.chars().count() <= 2)
                        && self.costs.get(cand_stem.as_str()).is_some_and(|w| w.cost <= 13.0)
                    {
                        return Some((format!("{a}{b_stem_raw}{zwnj_out}"), self.cost(&cand_stem)));
                    }
                }
            }
        }
        let (key, w, respelled) = self.lookup(&ka, &kb)?;
        let spelling = w.spelling.as_deref().unwrap_or(&key);
        let n_a = ka.chars().count();
        let mut letters = 0usize;
        let mut half_space_at_break = false;
        for c in spelling.chars() {
            if c == '\u{200c}' {
                half_space_at_break |= letters == n_a;
            } else {
                letters += 1;
            }
        }
        let sure = self.broken(&ka)
            || self.broken(&kb)
            || (self.rare(&ka) && self.rare(&kb) && {
                let both_one_piece = self.sp_word(&ka) && self.sp_word(&kb);
                (self.rare_here(&ka) && self.rare_here(&kb) && !both_one_piece)
                    || (w.cost <= 11.0 && !both_one_piece)
                    || w.cost <= 9.0
            })
            || ((self.rare(&ka) || self.rare(&kb))
                && self.doc.get(&key) >= 2
                && self.doc.get(&key) >= self.doc.get(&ka).min(self.doc.get(&kb)))
            || (after_join && half_space_at_break && SUFFIXES.contains(&kb.as_str()))
            || (kb == "ان" && !BEFORE_AN.contains(&ka.as_str()))
            || (ka.ends_with("شنا") && kb == "سی");
        let margin = if half_space_at_break { 0.5 } else { 3.0 };
        if !sure || w.cost + margin >= self.cost(&ka) + self.cost(&kb) {
            return None;
        }
        Some((Self::written(&[a, b], &key, w, respelled), w.cost))
    }

    fn join_three(&self, a: &str, b: &str, c: &str) -> Option<(String, f32)> {
        let (ka, kb, kc) = (lookup_key(a), lookup_key(b), lookup_key(c));
        if Self::kept_apart(&ka, &kb) || Self::kept_apart(&kb, &kc) || !self.fragment(&kb) {
            return None;
        }
        let key = format!("{ka}{kb}{kc}");
        let w = self.costs.get(key.as_str())?;
        if w.cost + 3.0 >= self.cost(&ka) + self.cost(&kb) + self.cost(&kc) {
            return None;
        }
        Some((Self::written(&[a, b, c], &key, w, false), w.cost))
    }

    fn heh_ye(&self, w: &str) -> Option<String> {
        let k = lookup_key(w);
        let stem = k.strip_suffix("هی")?;
        let written_apart = match self.costs.get(k.as_str()) {
            Some(e) => e.spelling.as_deref().is_some_and(|s| s.ends_with("ه\u{200c}ی")),
            None => !self.sp_word(&k),
        };
        if stem.chars().count() < 2 || Self::future(&k) || w.contains('\u{200c}') || !written_apart || !self.in_vocab(&format!("{stem}ه")) {
            return None;
        }
        let base = w.strip_suffix('ی').or_else(|| w.strip_suffix('ي'))?;
        Some(format!("{base}\u{200c}ی"))
    }

    fn dp_segment(&self, chars: &[char], kc: &[char]) -> Option<Vec<String>> {
        let n = kc.len();
        if !(5..=LONGEST_SEGMENTED).contains(&n) {
            return None;
        }
        let mut dp = vec![f32::INFINITY; n + 1];
        let mut prev = vec![0usize; n + 1];
        let mut cnt = vec![0usize; n + 1];
        dp[0] = 0.0;
        for i in 0..n {
            if !dp[i].is_finite() {
                continue;
            }
            for j in (i + 1)..=n {
                let len = j - i;
                let seg: String = kc[i..j].iter().collect();
                let seg_cost = if len == 1 {
                    if seg == "و" && i >= 2 && j + 2 <= n { Some(8.2) } else { None }
                } else if len == 2 && j == n {
                    // Never split a 2-letter suffix (like «نه» in «گویانه») off the end of a word.
                    None
                } else {
                    self.costs.get(seg.as_str()).and_then(|c| {
                        let ok = match len {
                            2 => c.cost <= 9.5,
                            3 => c.cost <= 11.8,
                            _ => c.cost <= 13.0,
                        };
                        ok.then_some(c.cost)
                    })
                };
                if let Some(sc) = seg_cost {
                    let cand = dp[i] + sc + 1.1;
                    if cand < dp[j] {
                        dp[j] = cand;
                        prev[j] = i;
                        cnt[j] = cnt[i] + 1;
                    }
                }
            }
        }
        if !dp[n].is_finite() || cnt[n] < 2 {
            return None;
        }
        let avg = (dp[n] - 1.1 * cnt[n] as f32) / cnt[n] as f32;
        if avg > 11.8 {
            return None;
        }
        let mut parts = Vec::with_capacity(cnt[n]);
        let mut cur = n;
        while cur > 0 {
            let p = prev[cur];
            parts.push(chars[p..cur].iter().collect::<String>());
            cur = p;
        }
        parts.reverse();
        Some(parts)
    }

    /// A word of the full word list, as it stands or with an ending, though too rare to have a cost of its own
    /// («نامسلمانان», «خوشگذران|شان», «انگار|شان», «شوهر|هامون»): not several words typed without their spaces
    fn rare_whole_word(&self, k: &str) -> bool {
        const ENDINGS: &[&str] = &["شان", "مان", "تان", "ها", "های", "هایی", "هایش", "هایم", "هایت", "هایشان", "هایمان", "هایتان", "هامون", "هاتون", "هاشون", "شون", "مون", "تون"];
        let words = crate::vocab::farsi_words();
        // (the list holds some glued pairs too: a whole word needs a second sign that it is one)
        let listed = |w: &str| w.chars().count() >= 4 && words.contains(w);
        let stem_of = |w: &str| ENDINGS.iter().filter_map(|e| w.strip_suffix(e)).any(|l| listed(l) && self.costs.get(l).is_some_and(|c| c.cost < 99.0));
        let negated = k.strip_prefix("نا").is_some_and(|r| r.chars().count() >= 4 && self.in_vocab(r) && words.contains(k));
        negated || stem_of(k)
    }

    fn split_dp(&self, w: &str) -> Option<String> {
        let k = lookup_key(w);
        if self.rare_whole_word(&k) {
            return None;
        }
        let chars: Vec<char> = w.chars().collect();
        let kc: Vec<char> = k.chars().collect();
        if chars.len() != kc.len() || !(9..=LONGEST_SEGMENTED).contains(&chars.len()) {
            return None;
        }
        let whole = self.cost(&k);
        let unknown = whole >= 16.0 || (!self.in_vocab(&k) && !self.sp_word(&k));
        if !unknown {
            return None;
        }
        let with_ending = (2..kc.len()).any(|i| {
            let (l, r): (String, String) = (kc[..i].iter().collect(), kc[i..].iter().collect());
            (SPLIT_ENDINGS.contains(&r.as_str()) || matches!(r.as_str(), "زدایی" | "زدگان" | "زهی" | "مانده" | "گویانه"))
                && self.costs.get(l.as_str()).is_some_and(|c| c.cost < VERY_RARE_COST)
                // «آسیابان|ها», «تقاضا|هائی»: the plural of any known word, however rare
                || (i >= 4 && matches!(r.as_str(), "ها" | "های" | "هایی" | "هائی" | "هاش" | "هاشان" | "هایش" | "هایشان") && self.costs.contains_key(l.as_str()))
        });
        if with_ending {
            return None;
        }
        let parts = self.dp_segment(&chars, &kc)?;
        if parts.len() == 2 {
            let l = lookup_key(&parts[0]);
            let r = lookup_key(&parts[1]);
            if self.cost(&l) > 12.2 || self.cost(&r) > 12.2 {
                return None;
            }
        }
        Some(parts.join(" "))
    }

    /// Repairs a PDF word that was simultaneously split on the left and glued on the right
    /// (e.g. `روا` + `نشناسیلزبین` -> `روان‌شناسی لزبین`, `تر` + `نسوکوییر` -> `ترنس و کوییر`).
    fn bridge_split_glued(&self, a: &str, b: &str) -> Option<(String, String)> {
        let (ka, kb) = (lookup_key(a), lookup_key(b));
        // (a word the book writes again and again is whole: «تو انارخاتون» is not «توان ارخاتون»)
        if Self::kept_apart(&ka, &kb) || self.in_vocab(&kb) || self.sp_word(&kb) || self.doc.get(&kb) >= 4 || self.rare_whole_word(&kb) {
            return None;
        }
        let b_chars: Vec<char> = b.chars().collect();
        let kb_chars: Vec<char> = kb.chars().collect();
        if b_chars.len() != kb_chars.len() || !(4..=LONGEST_RUN).contains(&kb_chars.len()) {
            return None;
        }
        let mut best: Option<(f32, String, String)> = None;
        for i in 2..kb_chars.len().saturating_sub(1) {
            let b2_key: String = kb_chars[i..].iter().collect();
            let b1_raw: String = b_chars[..i].iter().collect();
            let b2_raw: String = b_chars[i..].iter().collect();
            let Some((left_joined, left_cost)) = self.join_two(a, &b1_raw, false) else { continue };
            if left_cost > 12.2 {
                continue;
            }
            let right_fixed = if b2_key.chars().count() >= 2 && self.costs.get(b2_key.as_str()).is_some_and(|c| c.cost <= 13.5) {
                Some((b2_raw.clone(), self.cost(&b2_key)))
            } else if let Some(rest) = b2_key.strip_prefix('و').filter(|r| r.chars().count() >= 3) {
                let rc = self.costs.get(rest).map_or(14.0, |c| c.cost);
                Some((format!("و {}", b_chars[i + 1..].iter().collect::<String>()), 8.0 + rc))
            } else if let Some(parts) = self.dp_segment(&b_chars[i..], &kb_chars[i..]) {
                let c: f32 = parts.iter().map(|p| self.cost(&lookup_key(p))).sum::<f32>() / parts.len() as f32;
                Some((parts.join(" "), c))
            } else if left_cost <= 11.5 && b2_key.chars().count() >= 3 {
                Some((b2_raw.clone(), 15.0))
            } else {
                None
            };
            if let Some((r_str, r_cost)) = right_fixed {
                let score = left_cost + r_cost;
                if best.as_ref().is_none_or(|cur| score < cur.0) {
                    best = Some((score, left_joined, r_str));
                }
            }
        }
        best.map(|(_, l, r)| (l, r))
    }

    fn split_merged(&self, w: &str, only_vav: bool) -> Option<String> {
        let k = lookup_key(w);
        let chars: Vec<char> = w.chars().collect();
        if chars.len() != k.chars().count() || !(4..=LONGEST_RUN).contains(&chars.len()) || (!only_vav && self.doc.get(&k) > 1) {
            return None;
        }
        let whole = self.cost(&k);
        let unknown = whole >= 16.0 || (!self.in_vocab(&k) && !self.sp_word(&k));
        let common = |x: &str| x.chars().count() >= 3 && !SPLIT_ENDINGS.contains(&x) && self.costs.get(x).is_some_and(|c| c.cost <= 13.0);
        let kc: Vec<char> = k.chars().collect();
        let with_ending = (2..kc.len()).any(|i| {
            let (l, r): (String, String) = (kc[..i].iter().collect(), kc[i..].iter().collect());
            SPLIT_ENDINGS.contains(&r.as_str()) && self.costs.get(l.as_str()).is_some_and(|c| c.cost < VERY_RARE_COST)
        });
        if with_ending {
            return None;
        }
        let mut best: Option<(f32, usize)> = None;
        for i in 1..kc.len() - 1 {
            let (l, r): (String, String) = (kc[..i].iter().collect(), kc[i..].iter().collect());
            let ok = if only_vav && i > 1 {
                false
            } else if i == 1 {
                l == "و" && r.chars().count() >= 3 && self.costs.get(r.as_str()).is_some_and(|c| c.cost + 5.5 < whole)
            } else {
                unknown && common(&l) && common(&r) && self.doc.pair(&l, &r)
            };
            if ok {
                let c = self.cost(&l) + self.cost(&r);
                if best.is_none_or(|b| c < b.0) {
                    best = Some((c, i));
                }
            }
        }
        let (_, i) = best?;
        Some(format!("{} {}", chars[..i].iter().collect::<String>(), chars[i..].iter().collect::<String>()))
    }

    /// Words typed without the space after a letter that does not join the next one (ا د ذ ر ز ژ و): on paper the gap
    /// is there, in the text it is not («منظربودکه», «رابالقوه», «ازاواخرسال»). An unknown word is cut only at such
    /// places and only into common words, so the page looks the same and the voice reads each word.
    fn split_unjoined(&self, w: &str) -> Option<String> {
        let chars: Vec<char> = w.chars().collect();
        let n = chars.len();
        if !(4..=40).contains(&n) || !chars.iter().all(|c| word_char(*c)) {
            return None;
        }
        let k = lookup_key(w);
        if self.in_vocab(&k) || self.sp_word(&k) || self.rare_whole_word(&k) {
            return None;
        }
        // a known word with an ending (plural, possessive…) is a word, not two
        let kc: Vec<char> = k.chars().collect();
        let explained = (2..kc.len()).any(|i| {
            let (l, r): (String, String) = (kc[..i].iter().collect(), kc[i..].iter().collect());
            (SPLIT_ENDINGS.contains(&r.as_str()) || UNJOINED_ENDINGS.contains(&r.as_str()))
                && self.costs.get(l.as_str()).is_some_and(|c| c.cost < VERY_RARE_COST)
        });
        if explained {
            return None;
        }
        // a cut inside a half-space-joined part leaves at least two letters on each side («مسلما ن‌مانده» is no word pair)
        let part_len_back = |a: usize, b: usize| chars[a..b].iter().rev().take_while(|c| **c != '\u{200c}').count();
        let piece_cost = |a: usize, b: usize| -> Option<f32> {
            let raw: String = chars[a..b].iter().collect();
            if raw.starts_with('\u{200c}') || raw.ends_with('\u{200c}') {
                return None;
            }
            if raw.contains('\u{200c}') {
                let head: String = chars[a..b].iter().take_while(|c| **c != '\u{200c}').collect();
                if (a > 0 && head.chars().count() < 3 && head != "می" && head != "نمی") || (b < n && part_len_back(a, b) < 2) {
                    return None;
                }
            }
            let pk = lookup_key(&raw);
            if (b == n && UNJOINED_NOT_LAST.contains(&pk.as_str())) || UNJOINED_ENDINGS.contains(&pk.as_str()) || SPLIT_ENDINGS.contains(&pk.as_str())
                || pk.starts_with("ها") && ["ها", "های", "هایی", "هائی", "هاست", "هایش", "هایم", "هایت", "هایشان", "هایمان", "هایتان"].contains(&pk.as_str())
            {
                return None;
            }
            match pk.chars().count() {
                0 => None,
                1 => (pk == "و").then_some(6.0),
                2 => UNJOINED_SHORT.contains(&pk.as_str()).then(|| self.cost(&pk).min(9.0)),
                _ => self.costs.get(pk.as_str()).filter(|c| c.cost <= 13.0).map(|c| c.cost),
            }
        };
        let cut_after = |i: usize| UNJOINING.contains(&chars[i - 1]) && chars[i] != '\u{200c}';
        // best[i]: the cheapest way to cut chars[..i] into accepted pieces, and where its last piece starts
        let mut best: Vec<Option<(f32, usize)>> = vec![None; n + 1];
        best[0] = Some((0.0, 0));
        for b in 1..=n {
            if b < n && !cut_after(b) {
                continue;
            }
            for a in 0..b {
                if a > 0 && !cut_after(a) {
                    continue;
                }
                let (Some((before, _)), Some(c)) = (best[a], piece_cost(a, b)) else { continue };
                if best[b].is_none_or(|x| before + c < x.0) {
                    best[b] = Some((before + c, a));
                }
            }
        }
        let mut cuts = Vec::new();
        let mut at = n;
        while at > 0 {
            let (_, a) = best[at]?;
            cuts.push(a);
            at = a;
        }
        if cuts.len() < 2 {
            return None;
        }
        cuts.reverse();
        cuts.push(n);
        let pieces: Vec<String> = cuts.windows(2).map(|p| chars[p[0]..p[1]].iter().collect::<String>()).collect();
        // «باباکلاه» is no «با با کلاه»
        if pieces.windows(2).any(|p| p[0] == p[1]) {
            return None;
        }
        // a little word (را، که، از…) is what is usually left without its space; without one, only two common words
        // are taken apart: names and compounds («بهادرزهی», «استعمارزدگان») are rarer pieces
        let keys: Vec<String> = pieces.iter().map(|p| lookup_key(p)).collect();
        let little = keys.iter().any(|k| UNJOINED_LITTLE.contains(&k.as_str()));
        let only_vav = little && keys.iter().all(|k| k == "و" || !UNJOINED_LITTLE.contains(&k.as_str()));
        // a word the book writes so more than once with «و» inside it is more likely a name («ماسپرو») than a slip
        if only_vav && keys[0] != "و" && self.doc.get(&k) >= 2 {
            return None;
        }
        let others: Vec<&String> = keys.iter().filter(|k| !UNJOINED_LITTLE.contains(&k.as_str())).collect();
        let short_ok = |limit: f32| others.iter().all(|k| k.chars().count() > 3 || self.cost(k) <= limit);
        // «گویا نه» is «گویانه»: an ending, not «نه»
        if keys.len() >= 2 && keys[keys.len() - 1] == "نه" && keys[keys.len() - 2].ends_with('ا') {
            return None;
        }
        let ok = if little { short_ok(if only_vav { 11.5 } else { 12.0 }) } else { keys.len() <= 3 && others.iter().all(|k| self.cost(k) <= 12.3) && short_ok(10.0) };
        ok.then(|| pieces.join(" "))
    }
}

/// A longer run of letters is not cut into words one by one
const LONGEST_SEGMENTED: usize = 48;
/// A longer run of letters is no words typed without their spaces, but a line of ornament or a damaged file
const LONGEST_RUN: usize = 200;
/// Letters that never join the letter after them: a missing space after one cannot be seen in print
const UNJOINING: &[char] = &['ا', 'آ', 'أ', 'إ', 'د', 'ذ', 'ر', 'ز', 'ژ', 'و', 'ؤ'];
/// The two-letter words a word typed without its space may be cut into
const UNJOINED_SHORT: &[&str] = &["را", "که", "از", "در", "با", "تا", "یا", "به", "بر", "هم", "نه", "چه", "دو", "سه", "ما", "او", "تو", "من", "آن", "شد", "هر"];
/// The little words that are most often typed without their space
const UNJOINED_LITTLE: &[&str] = &["و", "را", "که", "از", "در", "با", "تا", "یا", "به", "بر", "هم", "هر", "اما", "این", "آن", "نیز", "زیرا", "تنها", "اگر", "باید", "برای", "خود"];
/// Pieces that end words rather than stand alone: not the last piece of a cut
const UNJOINED_NOT_LAST: &[&str] = &["مان", "سان", "گون", "ترین", "تر", "انی", "های", "ها", "گران", "زدگان", "زده", "وار", "دان", "ستان", "زار", "مند", "ناک", "انه", "یا", "نیم", "منش", "ستیز", "آلود",
    "زدا", "زدایی", "زدگی", "گرا", "گرایی", "گرایانه", "شناس", "شناسی", "شناختی", "نگار", "نگاری", "پذیر", "پذیری", "ساز", "سازی",
    "گذار", "گذاری", "پرداز", "پردازی", "انگاری", "خواه", "خواهی", "ستیزی", "دوست", "دوستی", "پرست", "پرستی", "گری", "مندی",
    "نشین", "آمیز", "زا", "زایی", "مدار", "محور", "تنگی", "دار", "داری", "دارانه", "وری", "ورز", "ورزی",
    "گونه", "گاه", "گاهی", "گویی", "طلب", "طلبی", "بخش", "بخشی", "فروش", "فروشی", "پسند", "درمانی", "آرایی", "آباد", "نامه", "رفتگی"];
/// Endings that make a known word into another word, not two
const UNJOINED_ENDINGS: &[&str] = &["ان", "یان", "گان", "ات", "ش", "م", "ت", "یم", "ید", "ند", "د", "یش", "یت", "شان", "مان", "تان", "ای", "ایی", "وار", "زار", "ستان", "انه", "دان", "گر", "گری", "ور", "مند", "ناک", "یه", "ی"];

fn reversed_number(t: &str) -> Option<String> {
    let sep = t.chars().find(|c| matches!(c, '،' | ',' | '٬'))?;
    let groups: Vec<&str> = t.split(sep).collect();
    let digits = |g: &str| !g.is_empty() && g.chars().all(|c| c.is_ascii_digit() || ('٠'..='٩').contains(&c) || ('۰'..='۹').contains(&c));
    let zero = |c: char| c == '0' || c == '٠' || c == '۰';
    let (first, last) = (groups[0], groups[groups.len() - 1]);
    let ok = groups.len() >= 2
        && groups.iter().all(|g| digits(g))
        && groups[..groups.len() - 1].iter().all(|g| g.chars().count() == 3)
        && (1..=3).contains(&last.chars().count())
        && first.starts_with(zero)
        && !last.starts_with(zero);
    ok.then(|| groups.iter().rev().copied().collect::<Vec<_>>().join(&sep.to_string()))
}

const BEFORE_AN: &[&str] = &["روی", "از", "در", "به", "با", "بر", "که", "برای", "این", "همه", "تا", "بی", "زیر", "پس", "پیش", "بعد", "قبل", "جای", "مثل", "درباره", "سر", "کنار", "طرف", "وجود", "دل", "آخر", "اول", "خود"];

pub fn join_split_words(text: &str, doc: &DocWords) -> String {
    join_split_words_traced(text, doc, &mut |_, _, _| {})
}

fn leading_word(tok: &str) -> usize {
    tok.chars().take_while(|c| word_char(*c)).map(char::len_utf8).sum()
}

pub fn join_split_words_traced(text: &str, doc: &DocWords, seen: &mut dyn FnMut(&str, &str, &str)) -> String {
    let costs = crate::vocab::word_costs();
    if costs.is_empty() || !text.chars().any(word_char) {
        return text.to_string();
    }
    let judge = Judge { costs, doc };
    let toks: Vec<&str> = text.split(' ').collect();
    let mut out: Vec<(String, bool)> = Vec::new();
    let mut after_join = false;
    let mut i = 0;
    while i < toks.len() {
        let tok = toks[i];
        i += 1;
        let was_join = std::mem::take(&mut after_join);
        let Some((prev, prev_joined)) = out.last_mut() else {
            out.push((tok.to_string(), false));
            continue;
        };
        let a_at = prev.char_indices().rev().take_while(|(_, c)| word_char(*c)).last().map(|(i, _)| i);
        let b_len = leading_word(tok);
        let (Some(a_at), true) = (a_at, b_len > 0) else {
            out.push((tok.to_string(), false));
            continue;
        };
        let (a, b) = (&prev[a_at..], &tok[..b_len]);
        let abbrev = b == "ان" && tok[b_len..] == *"." && toks.get(i).is_some_and(|n| fullmatch(r"\w{1,3}\.", n));
        let mut ab = if abbrev { None } else { judge.join_two(a, b, was_join) };
        let next = toks.get(i).filter(|_| b_len == tok.len()).map(|n| (*n, leading_word(n))).filter(|(_, l)| *l > 0);
        if let Some((next, c_len)) = next.filter(|_| judge.fragment(&lookup_key(b))) {
            let c = &next[..c_len];
            let bc = judge.join_two(b, c, false);
            let abc = judge.join_three(a, b, c);
            let cost = |w: &str| judge.cost(&lookup_key(w));
            let ab_total = ab.as_ref().map(|x| x.1 + cost(c));
            let bc_total = bc.as_ref().map(|x| cost(a) + x.1);
            let abc_total = abc.as_ref().map(|x| x.1);
            let lowest = [ab_total, bc_total, abc_total].into_iter().flatten().fold(f32::INFINITY, f32::min);
            if abc_total == Some(lowest) {
                let joined = abc.map(|x| x.0).unwrap_or_default();
                seen(&format!("{a} {b}"), c, &joined);
                let rest = &next[c_len..];
                *prev = format!("{}{joined}{rest}", &prev[..a_at]);
                *prev_joined = true;
                after_join = rest.is_empty();
                i += 1;
                continue;
            }
            if bc_total == Some(lowest) {
                ab = None;
            }
        }
        if let Some((joined, _)) = ab {
            seen(a, b, &joined);
            let rest = &tok[b_len..];
            *prev = format!("{}{joined}{rest}", &prev[..a_at]);
            *prev_joined = true;
            after_join = rest.is_empty();
            continue;
        }
        if let Some((left_joined, right_rest)) = judge.bridge_split_glued(a, b) {
            seen(a, b, &format!("{left_joined} {right_rest}"));
            let rest = &tok[b_len..];
            *prev = format!("{}{left_joined}", &prev[..a_at]);
            *prev_joined = true;
            out.push((format!("{right_rest}{rest}"), true));
            continue;
        }
        out.push((tok.to_string(), false));
    }
    let mut fixed: Vec<String> = Vec::with_capacity(out.len());
    for (tok, joined) in out {
        let w_len = leading_word(&tok);
        let (w, rest) = tok.split_at(w_len);
        let mended = if w.is_empty() {
            reversed_number(&tok).map(|n| (n, String::new()))
        } else if let Some(m) = judge.heh_ye(w) {
            Some((m, rest.to_string()))
        } else if let Some(m) = judge.split_merged(w, joined) {
            Some((m, rest.to_string()))
        } else if joined {
            None
        } else {
            judge.split_unjoined(w).or_else(|| judge.split_dp(w)).map(|m| (m, rest.to_string()))
        };
        let tok = match mended {
            Some((m, rest)) => {
                seen(&tok, "", &format!("{m}{rest}"));
                format!("{m}{rest}")
            }
            None => tok,
        };
        if let Some(last) = fixed.last_mut() {
            let (kl, kt) = (lookup_key(last), lookup_key(&tok[..leading_word(&tok)]));
            if leading_word(last) == last.len() && kt.chars().count() >= 2 && kl == format!("{kt}به") {
                let m = format!("{last}\u{200c}{tok}");
                seen(last, &tok, &m);
                *last = m;
                continue;
            }
        }
        fixed.push(tok);
    }
    fixed.join(" ")
}

pub fn repair_default(line: &str) -> String {
    repair(line, false, true)
}

/// Typing errors found in free editions; the left side is no word, or one the word list has only as a very rare slip (a test checks this)
const TYPING_ERRORS: &[(&str, &str)] = &[
    ("دان‌سته", "دانسته"), ("آورده‌یی", "آورده‌ای"), ("ذره‌یی", "ذره‌ای"), ("غصه‌یی", "غصه‌ای"), ("عده‌یی", "عده‌ای"), ("حرفه‌ای ربطی", "حرف‌های ربطی"), ("معلون", "معلوم"), ("مرآز", "مرکز"), ("خوشیخت", "خوشبخت"), ("نشینده", "نشنیده"), ("نشیندن", "نشنیدن"), ("یدیگر", "یکدیگر"),
    ("موضوف", "موصوف"), ("موسقیی", "موسیقی"), ("آیآ", "آیا"), ("ایمل", "ایمیل"), ("انترنتی", "اینترنتی"), ("کسرشأن", "کسر شأن"),
    // misprints in the books on the shelf
    ("بررگ", "بزرگ"), ("ننه\u{200c}بررگ", "ننه\u{200c}بزرگ"), ("گرداننگان", "گردانندگان"), ("داتتانهائی", "داستانهائی"), ("داتسانها", "داستانها"), ("داستغاله", "داسغاله"),
    ("گذازند", "گذارند"), ("اقشان می", "افشان می"), ("محبث", "مبحث"), ("اکر می", "اگر می"), ("سازکاری دهند", "سازگاری دهند"), ("لمپنینزیم", "لمپنیزم"),
    ("شرنگ به جای", "شبرنگ به جای"), ("گنجکشها", "گنجشکها"), ("هلوه\u{200c}ای مادرم", "هلوهای مادرم"), ("وبه هیچ", "و به هیچ"), ("وبه زمین", "و به زمین"), ("وبه سرعلم", "و به سر علم"), ("وبه سرعلم\u{200c}شان", "و به سر علم\u{200c}شان"), ("تر وخشکشان", "تر و خشکشان"), ("ملا حسری", "ملا حشری"), ("پنجاه شست", "پنجاه شصت"), ("پنجاه\u{200c}شست", "پنجاه\u{200c}شصت"),
    ("پش مبرنده", "پشم\u{200c}برنده"), ("با شمنج", "باشمنج"), ("با مشاه", "بامشاد"), ("ذعال", "ذغال"), ("رفنتند", "رفتند"), ("برن می", "بر نمی"), ("بلشوی وحشتناکی", "بلبشوی وحشتناکی"), ("شتریان کنار", "شتربان کنار"), ("بفرشیمشون", "بفروشیمشون"), ("تقصر من", "تقصیر من"), ("پشیتیبانی", "پشتیبانی"), ("فولکوریک", "فولکلوریک"), ("چمباته", "چمباتمه"), ("پیادهروی\u{200c}های", "پیاده\u{200c}روی\u{200c}های"), ("خردهپا", "خرده\u{200c}پا"), ("الحمداله", "الحمدالله"), ("خوش و خرم ید", "خوش و خرمید"),
    ("نباشد، به طمع دیگر درس\u{200c}ها", "نباشد، به طبع دیگر درس\u{200c}ها"), ("به شکل پسوند و آخر مضاف", "به شکل پسوند به آخر مضاف"), ("اتاق بزرگ و دوزک دار", "اتاق بزک و دوزک دار"), ("عین الدوله و تحویل و اصلاح", "عین الدوله و تحول و اصلاح"), ("و اگر نتوانستم کمکی به حل", "و اگر توانستم کمکی به حل"),
    ("ثمن بخش به شیرپز", "ثمن بخس به شیرپز"), ("سردرد دلشان باز", "سر درد دلشان باز"), ("کشتزارها سرسبز «بؤوت»", "کشتزار سرسبز «بؤوت»"), ("تا بره\u{200c}ی سالم بزائید", "تا بره\u{200c}ی سالم بزایند"), ("سرکوه هاست", "سر کوه\u{200c}هاست"), ("تا چه قول افتد", "تا چه قبول افتد"), ("گذشته گانشان", "گذشتگانشان"), ("«بای پای» گفتن", "«بای بای» گفتن"), ("انتظار دارم کس که", "انتظار دارم کسی که"), ("چایی و دست آخر گفت گویی", "چایی و دست آخر گفت و گویی"),
    // (fonts that lose «لا» or «ما», or have another letter for «ک»)
    ("اخلقی", "اخلاقی"), ("غیراخلقی", "غیراخلاقی"), ("ائتلف", "ائتلاف"), ("استقلل", "استقلال"), ("انقلبی", "انقلابی"), ("انقلب", "انقلاب"), ("انقلبیون", "انقلابیون"), ("اطلعات", "اطلاعات"), ("اجتعی", "اجتماعی"), ("استعری", "استعماری"),
    ("حرآت", "حرکت"), ("آاهش", "کاهش"), ("آارگری", "کارگری"), ("آارگران", "کارگران"), ("مو سسات", "مؤسسات"), ("مو سسه", "مؤسسه"), ("او مانیسم", "اومانیسم"), ("است طاعت", "استطاعت"), ("است\u{200c}طاعت", "استطاعت"),
    // two words printed as one, or one as two
    ("خط دیگرنوشت", "خط دیگر نوشت"), ("وادب", "و ادب"), ("سنگ وخس", "سنگ و خس"), ("دوبلیت بخت", "دو بلیت بخت"), ("اگردر", "اگر در"), ("درهم تراز این", "درهم\u{200c}تر از این"), ("درهم\u{200c}تراز این", "درهم\u{200c}تر از این"), ("وشب\u{200c}های\u{200c}شان", "و شب\u{200c}های\u{200c}شان"),
    ("اتاقکمرطوب", "اتاقک مرطوب"), ("نوحه اشآهنگ", "نوحه\u{200c}اش آهنگ"), ("زنگرفته", "زن گرفته"), ("بوده اندپرسیدیم", "بوده\u{200c}اند پرسیدیم"), ("الاولادالاطهار", "الاولاد الاطهار"),
    ("باتک درخت", "با تک درخت"), ("کوراوغلوچاپ", "کوراوغلو چاپ"), ("کشتارعمال", "کشتار عمال"), ("وپاشاهای", "و پاشاهای"), ("وکوراوغلو", "و کوراوغلو"),
    ("اندیشمندخوبی", "اندیشمند خوبی"), ("جهانگیرجهانگیراوف", "جهانگیر جهانگیراوف"), ("ازالواط", "از الواط"), ("توشهر بوده", "تو شهر بوده"), ("رامی خواره", "را می\u{200c}خواره"),
    ("اتا قهائی", "اتاقهائی"), ("مسی حوار", "مسیح\u{200c}وار"), ("صداقت رحمهالله", "صداقت رحمه\u{200c}الله"),
    // words the dictionary does not know, or that the shelf writes whole elsewhere
    ("ابا گفت: نه، اجازه", "بابا گفت: نه، اجازه"), ("کمتر گوش می\u{200c}دادم؛", "کمتر گوش می\u{200c}داد؛"), ("برن می‌داشت", "برنمی‌داشت"), ("مث لها", "مثلها"), ("پرا کنده کرد", "پراکنده کرد"), ("یک گفت گو", "یک گفت‌وگو"), ("پرس‌و جو", "پرس‌وجو"), ("رامِی خواره", "را می‌خواره"), ("گنده ش را", "گنده‌اش را"), ("نو باز گشتند", "نو بازگشتند"), ("ناخدا سسی", "ناخداسسی"), ("گردا به دوشسه", "گردابه دوشسه"), ("واغارشا پاد", "واغارشاپاد"), ("را سر گذشت", "را سرگذشت"), ("الارض و مقاربها", "الارض و مغاربها"), ("سنگ وخس", "سنگ و خس"), ("می‌بازدتا", "می‌بازد تا"), ("با شمنج", "باشمنج"), ("جعفراخگری", "جعفر اخگری"),
    // «نظری به ادبیات امروز» (samad-26.pdf), put right from photographs of a printed copy
    ("تر» می‌دهد. همه شعر", "تر» می‌دهد. همه‌ی شعر"),
    ("ما چقدر تنهایم", "ما چقدر تنهاییم"),
    ("همراه بوی گازوییل", "همراه با بوی گازوییل"),
    ("ضمن دیگر بیلی هم در همه قصه‌ها", "ضمن دیگر بیلی‌ها هم در همه‌ی قصه‌ها"),
    ("شهر و «عاشق» ۱ می‌شود", "شهر و «عاشق» می‌شود"),
    ("همهمه جماعت", "همهمه‌ی جماعت"),
    ("گندیده الاغ", "گندیده‌ی الاغ"),
    ("درجه سوم خدا", "درجه‌ی سوم خدا"),
    ("گرسنگی لاشه الاغ", "گرسنگی لاشه‌ی الاغ"),
    ("باید فکر گاو", "باید به فکر گاو"),
    ("دگم شو", "د گم شو"), ("چرا و استادی", "چرا واستادی"),
    ("برداشت ویژه ساعدی", "برداشت ویژه‌ی ساعدی"),
    ("ننه خانوم) می‌کشد", "ننه خانوم) را می‌کشد"),
    ("دست‌هایش را گرفت جلو", "دست‌هایش را بالا گرفت جلو"),
    ("یک گوشه اتاق تل", "یک گوشه‌ی اتاق تل"),
    ("ره آورد سفر", "ره‌آورد سفر"), ("هستیم. موفق باشد", "هستیم. موفق باشید"), ("سر علم هاست", "سر علم‌هاست"), ("مئشه لر قلم", "مئشه‌لر قلم"), ("دردون وارسنون", "دردون وار سنون"),
    ("تاریکی در آورد و بلند کند پشت", "تاریکی درآورند و بلند کنند پشت"),
    ("علَم‌ها به انتظار", "علم‌ها به انتظار"),
    // found by comparing the essays that stand in two or three of the shelf's books (December 2026)
    ("سه مقلد اول", "سه مقدمه\u{200c}ی اول"), ("بزرگی به این مرد بود", "بزرگی به این امر بود"), ("و بادهای خون آلود", "و با دهان خون آلود"), ("به ربود و خاتم", "بربود و خاتم"), ("امام نمی\u{200c}دهد تا", "امان نمی\u{200c}دهد تا"), ("مأموریتش بخش و", "مأموریتش پخش و"), ("بایانی", "بایاتی"), ("انتقاد پایتخت", "انتقال پایتخت"), ("از باک به کوه", "از بابک به کوه"), ("ارزیجان", "ارزنجان"), ("کوراوغلوی سال\u{200c}ها", "کوراوغلوی سال\u{200c}های بعد"), ("از عشقی گمنام", "از عاشقی گمنام"), ("گاهی سوارکاری و", "گاهی سوار گاری و"), ("را سیره می\u{200c}کنند", "را سیر می\u{200c}کنند"), ("سر یشم", "سریشم"), ("یا شست یا", "یا شصت یا"), ("و پیشه\u{200c}ها قلم", "و بیشه\u{200c}ها قلم"), ("بز می\u{200c}دهد", "پز می\u{200c}دهد"), ("و آ به آوردن", "و آیه آوردن"), ("گاو حسن می\u{200c}کند", "گاو حس می\u{200c}کند"), ("موفق باشد. بامشاد", "موفق باشید. بامشاد"), ("روم به پاشم", "روم بپاشم"), ("به جاتر", "بجاتر"), ("باید سالم مناسبی", "باید سالن مناسبی"), ("ناهار دو دیوار", "ناهار دم دیوار"), ("مناسب است با فیزیک", "مناسب است یا فیزیک"), ("خود بخت جداگانه\u{200c}ای", "خود بحث جداگانه\u{200c}ای"), ("آموز باد توجه", "آموز باید توجه"), ("فراوان کفش و کبوتر", "فراوان کفتر و کبوتر"), ("بام بولاغی", "یام بولاغی"), ("چنان قدری و محبوبیتی", "چنان قدرتی و محبوبیتی"), ("نموج و نوسان", "تموج و نوسان"), ("دپیلمه\u{200c}های", "دیپلمه\u{200c}های"), ("پرسش نُامه\u{200c}هایی", "پرسش\u{200c}نامه\u{200c}هایی"), ("این حسنُ را", "این حسن را"), ("نویسنده حسنُ است", "نویسنده حسن است"), ("«عَ لمَ خانه»", "«علم\u{200c}خانه»"), ("عَ لمَ خانه", "علم\u{200c}خانه"), ("علَم خانه", "علم\u{200c}خانه"), ("عَ لَم خانه", "علم\u{200c}خانه"), ("علَم\u{200c}هاَ", "علم\u{200c}ها"), ("ضابط، الله و", "ضابط، لله و"), ("درد «گرم»", "درد «کرم»"), ("در دلی «گرم»", "دردلی «کرم»"), ("در دلی «کرم»", "دردلی «کرم»"), ("ضریحی نویافته اند", "ضریحی نو یافته اند"),
    // misprints of the later editions, by the first printings (Shams, Tabriz 1348) read page by page (December 2026)
    ("بی\u{200c}لک و پیش", "بی\u{200c}لک و پیس"), ("از چه مواردی تشکیل", "از چه موادی تشکیل"), ("نیروی الکتریسته", "نیروی الکتریسیته"), ("بمب جاسوسی", "بمب و جاسوسی"), ("هدف هر عملی شناختن", "هدف هر علمی شناختن"),
    ("دستورهای طبیبان\u{200c}ها از", "دستورهای طبی آن\u{200c}ها از"), ("دانش نو علوم قدیمه", "دانش نو با علوم قدیمه"), ("ولی عجب آن که", "ولی عجیب آن که"), ("افرادی پای بند", "افراد پای\u{200c}بند"),
    ("به کار اندازد ولی", "به کار اندازند ولی"), ("مقدس با تفسیر", "مقدس یا تفسیر"), ("سطح کره\u{200c}ی ما خود", "سطح کره\u{200c}ی ماه خود"), ("شاعران گریزی جز این", "شاعران گزیری جز این"),
    ("مصون\u{200c}های کشیده", "مصوت\u{200c}های کشیده"), ("جمله\u{200c}ی زبر آهنگ", "جمله\u{200c}ی زیر آهنگ"), ("خلقین آراستیندا", "خلقین آراسیندا"), ("ترجمه\u{200c}ی فارس", "ترجمه\u{200c}ی فارسی"),
    ("انسانیت، بیش آن یکی", "انسانیت، پیش آن یکی"), ("دوران شگفتگی", "دوران شکفتگی"), ("تبلیغ نهائی", "تبلیغ نهانی"), ("به حرامسرای", "به حرمسرای"), ("آثار منشور", "آثار منثور"), ("یکی دولت هماهنگ", "یکی دو نت هماهنگ"),
    ("به اصطلاح اشتباه قبلی", "با اصلاح اشتباه قبلی"), ("ایچینه قیزقین", "ایچینه قیرقین"), ("یاخلاییب", "یاخالاییب"), ("تارخ مختصر", "تاریخ مختصر"), ("از آسیاب\u{200c}ها افتاد", "از آسیاها افتاد"),
    ("هیکل\u{200c}هایی به کاه آگنده", "هیکل\u{200c}هایی به کاه آکنده"), ("به اصطلاح اسنادی", "به اصطلاح استادی"), ("داوطلبانه متفرقه", "داوطلبان متفرقه"), ("ستاره\u{200c}ی بلاس", "ستاره\u{200c}ی پلاس"),
    ("سال دیگر و انتشار", "سال دیگر چاپ و انتشار"), ("ضد و نقیصی", "ضد و نقیضی"), ("اثری مثری", "اثر مثری"), ("ابزار:) وقتی", "ابزار) تا وقتی"), ("بقالی اولی", "بقال اولی"), ("مردم مفروض", "مردم مقروض"),
    ("آب و تاب جانب داری", "آب و تاب و جانبداری"), ("دبیرستان با آن کس", "دبیرستان یا آن کس"), ("توی قضیه در بیاورد", "توی قضیه را در بیاورد"), ("محفوظات بر می\u{200c}کنند", "محفوظات پر می\u{200c}کنند"),
    ("خواه افتاد", "خواهد افتاد"), ("گوالله آتماغیم", "گولله آتماغیم"), ("قره گه نه گاو", "قره که نه گاو"), ("آرد گرد چون", "آرد کرد چون"), ("سبزپوش و لای تپه", "سبزپوش بالای تپه"), ("شور و گر است", "شور و گس است"),
    ("باور نکردنی نیست", "باور کردنی نیست"), ("عجب پیر است که روستاییان", "عجب\u{200c}شیر است که روستاییان"), ("تکه شمایل چایی", "تکه شمایل چاپی"), ("خوش رقص\u{200c}هایی", "خوش رقصی\u{200c}هایی"),
    ("مردم ده، قوم خویش", "مردم ده، قوم و خویش"), ("بدی خوی او", "بدخویی او"),
    // two words set as one, or one as two
    ("درآن\u{200c}ها", "در آن\u{200c}ها"), ("برآن\u{200c}ها", "بر آن\u{200c}ها"), ("حکم فرما", "حکم\u{200c}فرما"), ("حکم فرماست", "حکم\u{200c}فرماست"),
    ("گروه انبوه\u{200c}ی از", "گروه انبوهی از"), ("متر گنده اند", "متر کنده\u{200c}اند"), ("متر گنده\u{200c}اند", "متر کنده\u{200c}اند"),
    ("خون بهای یک", "خون\u{200c}بهای یک"),
    // found by reading the whole shelf word by word (December 2026); the doubtful ones by the scans
    ("شکل\u{200c}تری روی دیوار", "شکل تری روی دیوار"), ("آمدن به مدرسه\u{200c}تر بود", "آمدن به مدرسه تر بود"), ("شبنم پاییزی\u{200c}تر بود", "شبنم پاییزی تر بود"), ("حاجی قلی\u{200c}بیشرف", "حاجی\u{200c}قلی بیشرف"),
    ("سرصحبت", "سر صحبت"), ("و زهر چه رنگ تعلق", "و ز هر چه رنگ تعلق"), ("دگیر مانچی", "دگیرمانچی"), ("منتظر تیم", "منتظرتیم"), ("می\u{200c}ناب", "می ناب"), ("چه خبر تو نه", "چه خبرتونه"), ("دشتهایش را با دستمال", "دستهایش"),
    ("نمی\u{200c}گذراند به کویر", "نمی\u{200c}گذارند به کویر"), ("بیان سرغ تو", "بیان سراغ تو"), ("و ستارها را دید", "و ستاره\u{200c}ها را دید"), ("منه\u{200c}ی از این پهلو", "من هی از این پهلو"),
    ("کیسه\u{200c}ای لباسش", "کیس\u{200c}های لباسش"), ("خیالمی کنند", "خیال می\u{200c}کنند"), ("دور و بر بل و بینی", "دور و بر لب و بینی"), ("پری\u{200c}شان سراسیمه", "پریشان سراسیمه"), ("این برو آن بر", "این بر و آن بر"),
    ("به ایستم", "بایستم"), ("برگچه یکم رنگ", "برگچه\u{200c}ی کم\u{200c}رنگ"), ("آینده یمن", "آینده\u{200c}ی من"), ("دره یم\u{200c}اران", "دره\u{200c}ی ماران"), ("کوه\u{200c}ی است که", "کوهی است که"),
    ("ننه یمن", "ننه\u{200c}ی من"), ("در گوش\u{200c}های ایستادند", "در گوشه\u{200c}ای ایستادند"), ("از گوش\u{200c}های خارج شود", "از گوشه\u{200c}ای خارج شود"), ("چشمهای اولدوز\u{200c}تر بود", "چشمهای اولدوز تر بود"), ("دهن\u{200c}درهای کرد", "دهن\u{200c}دره\u{200c}ای کرد"), ("پ\u{064f} رزرق", "پ\u{064f}ر زرق"), ("خوابانیدهبود", "خوابانیده بود"), ("صمد بهرنکی", "صمد بهرنگی"), ("اولدوزچیزی", "اولدوز چیزی"), ("صدایکلفت", "صدای کلفت"), ("ابوالح\u{064f} سن", "ابوالح\u{064f}سن"),
    ("شاه عباس و خانه\u{200c}ای دست\u{200c}نشانده\u{200c}اش", "شاه عباس و خان\u{200c}های دست\u{200c}نشانده\u{200c}اش"), ("تا سرکوچه می\u{200c}آمد", "تا سر کوچه می\u{200c}آمد"), ("ساچی گرد نیمی توتوبدی", "ساچی گردنیمی توتوبدی"),
    ("دید رفیق به با لباس شندرپندری", "دید رفیق بد با لباس شندرپندری"), ("شروع کرد به\u{200c}های\u{200c}های گریه", "شروع کرد به های\u{200c}های گریه"), ("دو برگ گنده می\u{200c}شود", "دو برگ کنده می\u{200c}شود"),
    ("بیش از بانگ خروس", "پیش از بانگ خروس"), ("از پیش آمده\u{200c}ای تهران", "از پیشامدهای تهران"), ("«فتح اله اوف»", "«فتح\u{200c}الله\u{200c}اوف»"), ("گرز دست بر", "گر ز دست بر"), ("نباید به رنجند", "نباید برنجند"),
    ("نگاهمی داشتند", "نگاه می\u{200c}داشتند"), ("راهی جزء جستجو", "راهی جز جستجو"), ("وآن را", "و آن را"), ("تدریس می\u{200c}کند به جرئت", "تدریس می\u{200c}کند. به جرئت"), ("چیر اقدیر", "چیراقدیر"),
    ("ناسازگار افسانه\u{200c}ای آذربایجانند", "ناسازگار افسانه\u{200c}های آذربایجانند"), ("خال سیه\u{200c}ی که", "خال سیهی که"), ("اشتباه قبلی ام شعر", "اشتباه قبلی\u{200c}ام شعر"), ("شوردست نخورده", "شور دست نخورده"),
    ("شهرها و لواند", "شهرها ولو اند"), ("تنورخانه\u{200c}ها را", "تنور خانه\u{200c}ها را"), ("ویس ورامین", "ویس و رامین"), ("خواه\u{200c}ید خواند", "خواهید خواند"),
    ("چوب و ترکه\u{200c}ی هم بزنند", "چوب و ترکه\u{200c}ای هم بزنند"), ("باید خودم برای خودت فوت", "باید خودم برای خودم فوت"), ("نفت درده پیدا نشد", "نفت در ده پیدا نشد"), ("به تبخیر چنین نوشته", "به تبختر چنین نوشته"),
    ("محیط اش برایش", "محیطش برایش"), ("چه دستی گلی", "چه دسته\u{200c}گلی"), ("رگ و راست گفتم", "رک و راست گفتم"), ("خواه\u{200c}ید گفت", "خواهید گفت"), ("کبریتی دیگر روش کردم", "کبریتی دیگر روشن کردم"),
    ("به ره یکی پیشم آمد جوان", "به ره بر یکی پیشم آمد جوان"), ("از این دست حرفه\u{200c}ای تهوع آور", "از این دست حرف\u{200c}های تهوع\u{200c}آور"), ("کم و بیش فوت آیند", "کم و بیش فوت آبند"),
    ("نوعی تشخیص و ریاست", "نوعی تشخص و ریاست"), ("در این سال\u{200c}ها معلمی\u{200c}ام از", "در این سال\u{200c}های معلمی\u{200c}ام از"), ("یک گره\u{200c}ی جغرافیائی", "یک کره\u{200c}ی جغرافیائی"),
    ("بهمان معلم بحث برگشته", "بهمان معلم بخت\u{200c}برگشته"), ("تا نباشد چوب\u{200c}تر", "تا نباشد چوب تر"), ("درمدرسه کتک خورده", "در مدرسه کتک خورده"), ("به مدرسه یمن", "به مدرسه\u{200c}ی من"),
    ("این میل\u{200c}ها سرکوفته کلاس\u{200c}هایی", "این میل\u{200c}های سرکوفته کلاس\u{200c}هایی"), ("اشتباه هاتش کنند", "اشتباهاتش کنند"), ("راه صحیح اش-", "راه صحیحش-"), ("جسارتی چوب\u{200c}تر مدیر", "جسارتی چوب تر مدیر"),
    ("چهارم و پنجم اش", "چهارم و پنجمش"), ("گذشته اند به جای دانش", "گذاشته اند به جای دانش"), ("فارسی اش در خلاف", "فارسی\u{200c}اش: در خلاف"), ("داستانی دُر کتاب\u{200c}ها", "داستانی در کتاب\u{200c}ها"),
    ("زرع قرار کرده آمده", "زرع فرار کرده آمده"), ("دختر هم بازی اش را", "دختر هم\u{200c}بازی\u{200c}اش را"), ("آگاهانه در پیس گیرد", "آگاهانه در پیش گیرد"), ("بعض و قت\u{200c}ها نانش", "بعض وقت\u{200c}ها نانش"),
    ("رفتار صحیح اش جبران", "رفتار صحیحش جبران"), ("مخالف بازی هائی هستند", "مخالف بازی\u{200c}هائی هستند"), ("صبح درمدرسه زیر", "صبح در مدرسه زیر"), ("به درخانه\u{200c}ی یکی", "به در خانه\u{200c}ی یکی"),
    ("ناکامی\u{200c}ها و دروغ، اه از", "ناکامی\u{200c}ها و دروغ\u{200c}ها از"), ("آب، گشت و کار", "آب، کشت و کار"), ("دوازده داستان (به وی) تشکیل", "دوازده داستان (بوی) تشکیل"),
    ("منظومه\u{200c}ی حیدر باب است", "منظومه\u{200c}ی حیدرباباست"), ("یک دانشجو رشته\u{200c}ی", "یک دانشجوی رشته\u{200c}ی"), ("بند و موعظه\u{200c}ای", "پند و موعظه\u{200c}ای"), ("خود بحث اش به", "خود بحثش به"),
    ("است که با شرایط سر کوچه را", "است که یا شرایط سر کوچه را"), ("به صورت صحیح اش تدریس", "به صورت صحیحش تدریس"), ("بی حوصله گی", "بی حوصلگی"), ("یک می\u{200c}حسابی خواهیم زد", "یک می حسابی خواهیم زد"),
    ("مردم نا امید به", "مردم ناامید به"), ("رضاعلیه السلام", "رضا علیه السلام"), ("و تا آخربه ما ظنین", "و تا آخر به ما ظنین"), ("بی آب دروسط", "بی آب در وسط"), ("خود ازنان گندم", "خود از نان گندم"),
    ("حضرت درآن واقع", "حضرت در آن واقع"), ("دروسط صحن", "در وسط صحن"), ("سیدالشهدااست", "سیدالشهداست"), ("می\u{200c}آوردو می\u{200c}زند", "می\u{200c}آورد و می\u{200c}زند"),
    ("معلوم مینفس قربانی شود گناهی", "معلوم می\u{200c}شود گناهی"), ("جهان را پرز نور", "جهان را پر ز نور"), ("مهدی ی موعود", "مهدی موعود"), ("متولی ی سید ابراهیم", "متولی سید ابراهیم"),
    ("کنار زد ومن از خواب", "کنار زد و من از خواب"), ("کنار شهرنیز خلق", "کنار شهر نیز خلق"), ("اولا دال اطهار", "اولادالاطهار"), ("مراه الکتب خطی درباره بحرالانساب", "مرآت\u{200c}الکتب خطی درباره\u{200c}ی بحرالانساب"),
    ("مشحون بال خرافات الاعتبار علیه", "مشحون بالخرافات لا اعتبار علیه"), ("جهل و ندانی که", "جهل و نادانی که"), ("پیاده گان به", "پیادگان به"), ("آهنگر دو در و هفت", "آهنگر دم در و هفت"),
    ("خانواده دری یک روز", "خانواده در یک روز"), ("سرما بِ زنَدَم", "سرما بزندم"), ("قارنی دوید و", "قارنی دویدو"), ("شال شک", "سال شک"), ("رفت و آمده\u{200c}ای یک", "رفت و آمدهای یک"), ("گویند بیحراس", "گویند بی\u{200c}هراس"),
    ("کی اوج عرش", "کای اوج عرش"), ("ترا حماس", "ترا مماس"), ("ئوزون و ورد و سئللره", "ئوزون ووردو سئللره"), ("شمشیر بر آن سیاستش", "شمشیر بران سیاستش"), ("رفته عروسی پادشاه", "رفته عروس پادشاه"), ("مخصوصاَ", "مخصوصاً"),
    ("سرغ پیکره\u{200c}ی", "سراغ پیکره\u{200c}ی"), ("دارای مطالعه\u{200c}ی در زمینه\u{200c}ی", "دارای مطالعه\u{200c}ای در زمینه\u{200c}ی"), ("به تودل داده\u{200c}ام", "به تو دل داده\u{200c}ام"), ("رّا", "را"), ("کاسه گنده س", "کاسه گنده\u{200c}س"), ("أوره ک", "أوره\u{200c}ک"), ("سیندن ییه ر", "سیندن ییه\u{200c}ر"),
    ("یاش\u{200c}ار", "یاشار"), ("جا\u{200c}ی", "جای"), ("آقا\u{200c}ی", "آقای"), ("بابا\u{200c}ی", "بابای"), ("جو\u{200c}ی", "جوی"), ("توان\u{200c}ست", "توانست"),
    ("داستانه\u{200c}ای", "داستان\u{200c}های"), ("اولدوز\u{200c}های\u{200c}های", "اولدوز های\u{200c}های"),
    ("به ش برسه", "به\u{200c}ش برسه"), ("کله ش زده", "کله\u{200c}ش زده"), ("نگفته م نمک", "نگفته\u{200c}م نمک"), ("گذاشته م. میری", "گذاشته\u{200c}م. میری"), ("ننه ت به", "ننه\u{200c}ت به"), ("دده م گئتدی", "دده\u{200c}م گئتدی"), ("وئره م بیرسلام", "وئره\u{200c}م بیر سلام"), ("مقاله\u{200c}ی از هفتگی", "مقاله\u{200c}ای از هفتگی"), ("نگارنده\u{200c}ی و مؤلف", "نگارنده و مؤلف"), ("۱۲۹۰ُ", "۱۲۹۰"),
];

/// Letters a PDF's drawing left apart from their word: «بازرگان|ی», «پُ|رکن», «م|رگز»; a stretching line
/// stored as «ѧ»; and a full stop drawn on the wrong side of a bracket («بودند(.ص ۱۰)»)
pub fn mend_cut_letters(line: &str) -> String {
    let mut t = line.to_string();
    if t.contains('ѧ') {
        t = sub(r"(?<=[\x{0600}-\x{06ff}])ѧ+|ѧ+(?=[\x{0600}-\x{06ff}])", "", &t);
    }
    if t.contains('\u{200c}') {
        // (a tanwin ends its word: «کاملاً|متقابل» are two)
        t = sub(r"(?<=[\x{064e}-\x{0652}])\x{200c}(?=[ء-ی])", "", &t);
        t = sub(r"(?<=[ء-ی]\x{064b})\x{200c}(?=[ء-ی]{2})|(?<=ا\x{064b})\x{200c}(?=[ء-ی]{2})", " ", &t);
        // (خانه‌ی keeps its half-space, and so does گفت‌و)
        t = sub(r"(?<=[ء-ی])(?<!ه)\x{200c}(?=[ابپتجدرزسشفقکگلمنهی](?![\w\x{200c}\x{064b}-\x{0652}]))", "", &t);
        t = sub(r"(?<![\w\x{200c}\x{064b}-\x{0652}\x{0670}])([بپتجدرسشعفقکگلمنه])\x{200c}(?=[ء-ی])", "\\1", &t);
        t = sub(r"(?<![\w\x{200c}])(ن?خواه)\x{200c}(?=(?:ید|یم|ند|د|م|ی)(?![\w\x{200c}]))", "\\1", &t);
    }
    t = mend_bracket_stops(t);
    // a date printed twice over itself
    t = sub(r"(?<!\d)(۱[۳۴]\d\d)\1(?!\d)", "\\1", &t);
    t = sub(r"(?<![\w\x{200c}])خرف(?= هم (?:نمی|می))", "حرف", &t);
    t = sub(r"(?<![\w\x{200c}])معم(?= اگر زبان)", "معلم", &t);
    // «خون بهای», «دو شاهی»: not به and شاه
    t = sub(r"(?<=خون )به\x{200c}ای(?![\w\x{200c}])", "بهای", &t);
    t = sub(r"(?<=یک |دو |سه |پنج |ده |صد |چند )شاه\x{200c}ی(?![\w\x{200c}])", "شاهی", &t);
    t = sub(r"علاقهمند(?=ان|ی|ا?م|$|\W)", "علاقه‌مند", &t);
    t = sub(r"(?<=نفت )درده(?= پیدا)", "در ده", &t);
    t = sub(r"مثلآً?(?![\w\x{200c}])", "مثلاً", &t);
    // the two dashes of «اً» drawn apart from their word: after a space («منصفا ً»), or on the next word («ًنمی‌دانم»), which has none
    if t.contains('\u{064b}') {
        t = sub(r"(?<=[ء-ی]ا) +\x{064b}(?![ء-ی])", "\u{064b}", &t);
        // «اصلا.ً صمدآقا»: drawn past the full stop
        t = sub(r"(?<=[ء-ی]ا)([.…،؛]+)\x{064b}", "\u{064b}\\1", &t);
        t = sub(r"(?<![\w\x{200c}\x{064b}-\x{0652}\x{0670}])(?:([ء-ی])\x{064b}|\x{064b}([ء-ی]))", "\\1\\2", &t);
    }
    mend_misprints(t)
}

/// A full stop drawn on the wrong side of a bracket: «بودند(.ص ۱۰)» opens one, «است(.البته» closes one
fn mend_bracket_stops(mut t: String) -> String {
    // («نشانش(. ضمناً»: nothing opens with a full stop, so it closes)
    if search(r"[\w»]\([.!؟](?:\s|$)", &t) {
        t = sub(r"(?<=[\w»])\(([.!؟])(?=\s|$)", ")\\1", &t);
    }
    if search(r"[\w»]\((?:\.\.\.|[.!؟])\w", &t) {
        // (a cited page opens one, though its closing bracket may be on the next line)
        t = sub(r"(?<=[\w»])\((\.\.\.|[.!؟])(?=ص [۰-۹]|\w[^()]*\))", "\\1 (", &t);
        t = sub(r"(?<=[\w»])\((\.\.\.|[.!؟])(?=\w)", ")\\1 ", &t);
    }
    t
}

/// The misprints of `TYPING_ERRORS` in a line
fn mend_misprints(mut t: String) -> String {
    for (from, to) in TYPING_ERRORS {
        if t.contains(from) {
            t = sub(&format!(r"(?<![\w\x{{200c}}]){}(?![\w\x{{200c}}\x{{064b}}-\x{{0652}}])", from.replace('(', r"\(").replace(')', r"\)")), to, &t);
        }
    }
    // «کار هنری اش», «قبلی ام»: the ending is written on to its word (but «سی ام», the thirtieth)
    if t.contains("ی ا") {
        t = sub(r"(?<=[ء-ی]ی)(?<!\bسی) (اش|ات|ام)(?![\w\x{200c}\x{064b}-\x{0652}])", "\u{200c}\\1", &t);
    }
    // «راه‌ی که», «گاه‌ی»: the «ه» after «ا» is said, and its «ی» is written on to it («راهی», not as in «خانه‌ی»)
    if t.contains("اه\u{200c}ی") {
        t = sub(r"اه\x{200c}ی(?![\w\x{200c}])", "اهی", &t);
    }
    t
}


fn digits_value(d: &str) -> Option<u32> {
    d.chars().try_fold(0u32, |a, c| Some(a * 10 + (c.to_digit(10).or_else(|| "۰۱۲۳۴۵۶۷۸۹".chars().position(|x| x == c).or_else(|| "٠١٢٣٤٥٦٧٨٩".chars().position(|x| x == c)).map(|i| i as u32)))?))
}

pub fn drop_note_marks(p: &str, marks: &[u32]) -> String {
    if marks.is_empty() {
        return p.to_string();
    }
    const BEFORE: &[&str] = &[
        "در", "از", "تا", "به", "و", "با", "بر", "یا", "هر", "این", "آن", "سال", "ساله", "ساعت", "ماه", "روز", "صفحه", "شماره",
        "ماده", "بند", "اصل", "فصل", "قرن", "دهه", "حدود", "حدودا", "تقریبا", "جلد", "بخش", "قسمت", "مرحله", "رتبه", "کلاس",
        "پلاک", "خیابان", "کوچه", "سوره", "آیه", "نمره", "تبصره", "قانون", "مصوبه", "سطر", "دی", "بهمن", "اسفند", "آذر", "آبان",
        "مهر", "شهریور", "مرداد", "تیر", "خرداد", "اردیبهشت", "فروردین", "جدول", "شکل", "نمودار", "تصویر", "عکس", "کدام",
        "شماره\u{200c}ی", "ماده\u{200c}ی", "دقیقه\u{200c}ی", "صفحه\u{200c}ی", "فصل\u{200c}های",
    ];
    const AFTER: &[&str] = &[
        "درصد", "نفر", "سال", "ساله", "سالگی", "ماه", "روز", "ساعت", "دقیقه", "ثانیه", "هزار", "میلیون", "میلیارد", "تومان",
        "ریال", "دلار", "یورو", "کیلو", "کیلومتر", "متر", "درجه", "بار", "عدد", "تا", "نوع", "مورد", "تن", "و", "یا", "دی",
        "بهمن", "اسفند", "آذر", "آبان", "مهر", "شهریور", "مرداد", "تیر", "خرداد", "اردیبهشت", "فروردین", "صفحه", "قرن",
    ];
    let mut out = String::new();
    let mut pos = 0;
    let re = rx(r#"([\p{L}‌]+)([»"”]?)\s?([\d۰-۹٠-٩]{1,3})(?=[\s،؛!?؟»"”)]|[.:](?![\d۰-۹٠-٩])|$)"#);
    for c in re.captures_iter(p).flatten() {
        let (all, word, num) = (c.get(0).unwrap(), &c[1], &c[3]);
        let rest = &p[all.end()..];
        let next = rest.trim_start().split(|ch: char| !ch.is_alphanumeric() && ch != '\u{200c}').next().unwrap_or("");
        let listed = search(r"^\.\s*(?:\S+\s+){1,2}[\d۰-۹٠-٩]{1,3}\.", rest) || search(r"[\d۰-۹٠-٩]{1,3}\.\s*(?:\S+\s+)?$", &p[..all.start()]);
        let is_mark = rtl(word)
            && digits_value(num).is_some_and(|n| marks.contains(&n))
            && !BEFORE.contains(&word)
            && !word.ends_with("ماه")
            && !AFTER.contains(&next)
            && !listed;
        if is_mark {
            out.push_str(&p[pos..all.start()]);
            out.push_str(word);
            out.push_str(&c[2]);
            pos = all.end();
        }
    }
    out.push_str(&p[pos..]);
    out
}

pub fn drop_repeated_phrase(p: &str) -> String {
    const OPENING: usize = 16;
    let words = split_ws(p);
    let w: Vec<&str> = words
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let half = x.len() / 2;
            let doubled = i < OPENING && x.is_char_boundary(half) && x[..half] == x[half..] && x[..half].chars().count() >= 5
                && x.chars().all(|c| c.is_alphabetic());
            if doubled { &x[..half] } else { *x }
        })
        .collect();
    let mut out: Vec<&str> = Vec::new();
    let mut i = 0;
    'next: while i < w.len().min(OPENING) {
        // (a phrase has no comma, and is more than one word over and over)
        let comma = w[i..].iter().position(|x| x.contains(['،', ','])).unwrap_or(w.len() - i);
        let one_word = w[i..].iter().take_while(|x| **x == w[i]).count();
        for n in 2..=((w.len() - i) / 2).min(comma) {
            // («رفت و رفت و نزدیک شد» is how a story is told, not a title printed twice)
            if w[i + n] != w[i] || w[i + n + 1] != w[i + 1] || n <= one_word || (n == 2 && w[i + 1] == "و") {
                continue;
            }
            let unit = &w[i..i + n];
            let k = w[i..].chunks_exact(n).take_while(|c| *c == unit).count();
            if k >= 2 {
                out.extend_from_slice(unit);
                i += k * n;
                continue 'next;
            }
        }
        out.push(w[i]);
        i += 1;
    }
    out.extend_from_slice(&w[i..]);
    if out == words {
        return p.to_string();
    }
    out.join(" ")
}

const CREDIT_START: &str = r"^(?:Source|Written|Published|First [Pp]ublished|From|Translated|Translation|Translator|Transcribed|Transcription|Transcriber|HTML|Mark-?up|Proofed|Proofread|Proofreading|Online Version|Copyleft|CopyLeft|Version|Delivered)\b[^:]{0,30}:";

pub fn is_credits(p: &str) -> bool {
    if !(p.starts_with(|c: char| c.is_ascii_uppercase())) {
        return false;
    }
    if search(CREDIT_START, p) {
        return len(p) < 300 || count(r"(?:^|[.;]\s+|\s)(?:Source|Written|Published|Translat\w*|Transcri\w*|HTML|Mark-?up|Proof\w*|Copyleft|CopyLeft)\b[^:]{0,30}:", p) >= 2;
    }
    p.starts_with("From ") && search(r"^From [A-Z]", p) && count(r"\b(?:Translated by|Transcribed by|Marked up by|Downloaded with thanks|Republished here)\b", p) >= 2
}

pub fn move_credits(pages: &mut [Vec<String>], scanned: &HashSet<usize>) {
    let n = pages.len();
    if n == 0 || scanned.contains(&n) {
        return;
    }
    let Some(k) = (0..n.min(2)).find(|&k| !scanned.contains(&(k + 1)) && !pages[k].is_empty()) else { return };
    let Some(i) = pages[k].iter().take(3).position(|p| is_credits(p)) else { return };
    let p = pages[k].remove(i);
    let p = strip(&sub(r"\b[A-Z][\w ]{0,20}:\s*\?\s*", "", &p)).to_string();
    if !p.is_empty() {
        pages[n - 1].push(p);
    }
}

const PO_BOX_ADDRESS: &str = r"(?:,\s*[A-Z][\w.]*(?: [A-Z][\w.]*){0,3} \d{1,5}[a-z]?)?,?\s*\b(?:P\.\s?O\.|PO|Post Office) ?Box\s+\d+(?:,?\s*(?:\d{4}\s?[A-Z]{2}|[A-Z]{1,2}-?\d{4,5}|\d{5}(?:-\d{4})?)(?:\s+[A-Z][a-z]+(?:[- ][A-Z][a-z]+)?)?)?(?:,\s*(?:[Tt]he )?(?:Netherlands|Holland|USA|U\.S\.A\.|United States|United Kingdom|UK|Germany|Belgium|France)\b)?";

const DOI: &str = r"(?i)(?:\b(?:https?://(?:dx\.)?doi\.org/|doi\b:?\s*)|(?<![\w/.]))10\.\d{4,9}/\S*[^\s.,;:)\]]";
const ISBN: &str = r"(?i)\b(?:e-?)?isbn(?:-1[03])?:?\s*(?:97[89][\s-]?)?\d[\d\s-]{7,14}[\dX]\b(?:\s*\((?:pdf|epub|e-?book|print|hbk|pbk|hardback|paperback)\))?";

pub fn drop_imprint_pages(pages: &mut [Vec<String>]) {
    const MARKS: &[&str] = &[
        r"(?i)\bcover (?:design|illustration|image|photo)\b", r"(?i)\blay-?out\b\s*:", r"(?i)\btypeset(?:ting)?\b", r"\bISBN\b",
        r"\be-?ISBN\b", r"\bDOI\b|\b10\.\d{4,}/", r"(?i)\bcreative commons\b", r"(?i)\b(?:all|some) rights reserved\b",
        r"(?i)\bwithout limiting the rights\b", r"\bnur \d{3}\b", r"(?i)\bprinted (?:in|by)\b", r"(?i)\bcataloging|cataloguing\b",
        r"(?i)\bUniversity Press\b", r"©", r"(?i)\bfirst published\b", r"(?i)\bpublisher\b", r"شابک", r"(?:کلیه|همه‌ی|تمام) حقوق",
    ];
    for page in pages.iter_mut().take(3) {
        for p in page.iter_mut() {
            *p = strip(&sub(r"(?:\[\d{1,3}(?:\.\d{1,3}){3}\]\s*)?Project MUSE \(\d{4}-\d\d-\d\d[^)]*\)", "", p)).to_string();
        }
        page.retain(|p| !search(r"(?i)^\s*zie de opmerkingen over de transcriptie|^\s*see the transcriber", p));
        page.retain(|p| !p.is_empty() && !is_match_start(r"\s*[A-Z][\w&:.’' -]{1,60}\s\((?:19|20)\d\d\),?\s*\d+(?:\s*\(\d+\))?,\s*(?:e?\d+,\s*)?(?:pp?\.\s*)?\d+\s*[–-]\s*\d+\.?\s*$", &sub(r"\s*(?:doi:\s*\S+|https?://\S+)", "", p)));
    }
    for page in pages.iter_mut().take(10) {
        let text = page.join("\n");
        let only_marks = page.iter().all(|p| len(p) < 120 || MARKS.iter().any(|m| search(m, p)));
        if only_marks && MARKS.iter().filter(|m| search(m, &text)).count() >= 3 {
            page.clear();
        }
    }
}

pub fn drop_back_matter(pages: &mut [Vec<String>]) {
    let n = pages.len();
    if n < 8 {
        return;
    }
    let from = n - (n / 5).max(1);
    for k in from..n {
        let prices = pages[k].iter().filter(|p| search(r"(?i)\b(?:prijs|price|preis|prix)\s*:?\s*(?:f|ƒ|fl\.?|\$|£|€)?\s?\d|\bfr\. ?p\. ?p\.", p)).count();
        let notes = pages[k].iter().any(|p| search(r"(?i)\btranscripti[eo]n?\b|\btranscriber|\betekst\b|\be-?text\b|project gutenberg", p));
        let contents = k + 2 >= n && pages[k].iter().any(|p| contents_heading(p));
        if prices >= 3 {
            pages[k].clear();
        } else if notes || contents {
            pages[k..].iter_mut().for_each(|p| p.clear());
            break;
        }
    }
}

pub fn drop_addresses(pages: &mut [Vec<String>]) {
    for p in pages.iter_mut().flatten() {
        if search(r"\bBox\s+\d", p) {
            *p = strip(&sub(r"\s+([;.,])", r"\1", &sub(PO_BOX_ADDRESS, "", p))).to_string();
        }
        if search(r"(?i)\bdoi\b|\b10\.\d{4,9}/|\bisbn", p) {
            let t = sub(ISBN, "", &sub(DOI, "", p));
            let t = sub(r"(?i)\bDOI:?\s*(?=[.,;]|$)", "", &t);
            *p = strip(&sub(r"\s+([;.,])", r"\1", &sub(r"\s{2,}", " ", &t))).to_string();
        }
    }
    for page in pages.iter_mut() {
        page.retain(|p| !p.is_empty());
    }
}

pub fn is_caption(p: &str) -> bool {
    search(
        r"^\s*(?:(?:Figures?|Fig\.|Plates?|Table|Map|Illustration|Photo(?:graph)?|Image|شکل|تصویر|نگاره|جدول|نمودار|پوستر|عکس)\s*[\d۰-۹IVX:]|(?:Sources?|Credits?|Courtesy|Photo(?:graph)?|منبع|ماخذ|مأخذ|عکاس|عکس|تصویر|طرح(?:\s+از)?|برگرفته از)\s*:)",
        p,
    )
}

fn sentence_end(p: &str) -> Option<usize> {
    let re = crate::pyre::rx(r#"[.!?؟…][»”"’')\]]*\s+(?=[«“"‘„(\[]?[\p{Lu}\x{0600}-\x{06FF}\d])"#);
    for m in re.find_iter(p).flatten() {
        let head = &p[..m.end()];
        if search(ABBREV, head.trim_end()) || search(r"(?:^|[\s(.])[A-Z][a-z]?\.\s*$", head) {
            continue;
        }
        return Some(m.end());
    }
    None
}

fn caption_block(page: &[String], foot: bool) -> Option<usize> {
    let n = page.len();
    let at = |k: usize| if foot { n - 1 - k } else { k };
    let mut k = 0;
    while k < n {
        if is_caption(&page[at(k)]) {
            k += 1;
            continue;
        }
        if k > 0
            && let Some(d) = (k..(k + 2).min(n)).find(|&d| is_caption(&page[at(d)])) {
            k = d + 1;
            continue;
        }
        return Some(at(k));
    }
    None
}

pub type PageBoxes = Vec<Vec<Vec<[f64; 5]>>>;

#[cfg(test)]
fn join_across_pages_with_boxes(
    pages: Vec<Vec<String>>,
    boxes: PageBoxes,
) -> (Vec<Vec<String>>, PageBoxes) {
    join_across_pages_guarded(pages, boxes, &[])
}

pub fn join_across_pages_guarded(
    mut pages: Vec<Vec<String>>,
    mut boxes: PageBoxes,
    skip_page: &[bool],
) -> (Vec<Vec<String>>, PageBoxes) {
    let has_boxes = boxes.len() == pages.len();
    let skipped = |idx: usize| skip_page.get(idx).copied().unwrap_or(false);
    // (a short line that several pages have is the name of the chapter)
    let mut seen: HashMap<String, usize> = HashMap::new();
    for p in pages.iter().flatten().filter(|p| p.split_whitespace().count() <= 14) {
        *seen.entry(p.clone()).or_default() += 1;
    }
    let mut carry: Option<(usize, usize, usize)> = None;
    for n in 0..pages.len().saturating_sub(1) {
        if skipped(n) {
            carry = None;
            continue;
        }
        let target = match caption_block(&pages[n], true) {
            Some(i) => Some((n, i)),
            None => carry.filter(|c| c.0 == n).map(|c| (c.1, c.2)),
        };
        carry = None;
        let Some((t, i)) = target else { continue };
        if skipped(t) {
            continue;
        }
        let Some((m, j)) = (n + 1..pages.len().min(n + 3)).find_map(|m| {
            if skipped(m) { None } else { caption_block(&pages[m], false).map(|j| (m, j)) }
        }) else { continue };
        if m == n + 2 && (skipped(n + 1) || !pages[n + 1].iter().any(|p| is_caption(p))) {
            continue;
        }
        let open = !search(r"[.!?؟:؛»)\]…]\s*$", &pages[t][i]) || search(r"(?:^|[\s(])(?:(?:[A-Z][a-z]?\.){1,3}|Dr\.|Mr\.|Mrs\.|Prof\.|St\.)\s*$", &pages[t][i]);
        // Single-line or short unpunctuated blocks at the bottom of page `t` are image labels, headings,
        // or photo captions — never pull the next page's prose onto them!
        let tail_words = pages[t][i].split_whitespace().count();
        let tail_lines = if has_boxes { boxes.get(t).and_then(|b| b.get(i)).map_or(0, |v| v.len()) } else { 2 };
        let short_tail_label = has_boxes
            && (tail_words < 6 || (tail_lines <= 1 && tail_words <= 16 && !search(r"[.!?؟…؛،,:]", &pages[t][i])));
        let only_farsi = |p: &str| rtl(p) && !p.chars().any(|c| c.is_ascii_alphabetic());
        let same_script = !((!rtl(&pages[t][i]) && only_farsi(&pages[m][j])) || (only_farsi(&pages[t][i]) && !rtl(&pages[m][j])));
        let stops = |p: &str| notes_heading(p) || contents_heading(p) || is_caption(p);
        let next_words = pages[m][j].split_whitespace().count();
        let next_has_sent_punct = search(r"[.!?؟…؛]", &pages[m][j]);
        let title_page = {
            let tail: Vec<&str> = pages[t][i].split_whitespace().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
            let head: Vec<&str> = pages[m][j].split_whitespace().take(tail.len()).collect();
            let heading = (next_words <= 5 && !pages[m][j].chars().any(|c| ".!?؟…،,;؛:»”)".contains(c)))
                || (has_boxes && !next_has_sent_punct && next_words <= 14);
            (tail.len() == 2 && tail == head) || heading
        };
        // («… با صدای» | «بلندی فریاد می‌کرد:», «… از ریشه درآورد» | «که با آن …»: the sentence goes on)
        let hangs = search(r"(?:^|\s)(?:و|که|با|از|به|در|تا|یک|این|آن|هر|برای|[^\s]*(?:\x{200c}ی|های|صدای|جای|روی|توی|سوی|پای))\s*$", &pages[t][i]) || search(r"^\s*که\s", &pages[m][j]);
        if open && (hangs && tail_words >= 6 && seen.get(&pages[m][j]).is_none_or(|n| *n < 2) || !short_tail_label && !title_page) && same_script && !stops(&pages[t][i]) && !stops(&pages[m][j]) {
            let cut = sentence_end(&pages[m][j]);
            let first = match cut {
                Some(e) => {
                    let (head, rest) = pages[m][j].split_at(e);
                    let (head, rest) = (head.trim_end().to_string(), rest.trim_start().to_string());
                    pages[m][j] = rest;
                    head
                }
                None => {
                    if has_boxes && j < boxes[m].len() {
                        boxes[m].remove(j);
                    }
                    pages[m].remove(j)
                }
            };
            let last = &mut pages[t][i];
            last.push(' ');
            last.push_str(&first);
            carry = Some((n + 1, t, i));
        }
    }
    (pages, boxes)
}

pub const MAX_PARAGRAPH_CHARS_IN_PAGE: usize = 8000;

fn split_long(p: String) -> Vec<String> {
    // (a sign such as «ﷺ» is read as a whole sentence: many of them make a text many times as long as it looks)
    let p = if p.chars().filter(|c| matches!(c, '\u{fdf0}'..='\u{fdfd}')).nth(100).is_some() { nfkc(&p) } else { p };
    let chars: Vec<char> = p.chars().collect();
    if chars.len() <= MAX_PARAGRAPH_CHARS_IN_PAGE {
        return vec![p];
    }
    let mut out = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let end = (start + MAX_PARAGRAPH_CHARS_IN_PAGE).min(chars.len());
        let mut cut = end;
        if end < chars.len() {
            let from = start + MAX_PARAGRAPH_CHARS_IN_PAGE / 2;
            let sentence = (from..end).rev().find(|&i| matches!(chars[i], '.' | '!' | '?' | '؟' | '؛' | '…') && chars.get(i + 1).is_some_and(|c| c.is_whitespace()));
            cut = match sentence {
                Some(i) => i + 1,
                None => (from..end).rev().find(|&i| chars[i].is_whitespace()).map_or(end, |i| i + 1),
            };
        }
        let piece: String = chars[start..cut].iter().collect();
        let piece = strip(&piece);
        if !piece.is_empty() {
            out.push(piece.to_string());
        }
        start = cut;
    }
    out
}

pub fn chunk_text_pages(paragraphs: Vec<String>) -> Vec<Vec<String>> {
    let mut pages = Vec::new();
    let mut cur = Vec::new();
    let mut size = 0;
    for p in paragraphs.into_iter().flat_map(split_long) {
        size += len(&p);
        cur.push(p);
        if size >= CHARS_PER_TEXT_PAGE {
            pages.push(std::mem::take(&mut cur));
            size = 0;
        }
    }
    if !cur.is_empty() || pages.is_empty() {
        pages.push(cur);
    }
    pages
}

/// The upper half of windows-1256, in which old Windows programs saved Persian and Arabic text
const CP1256: &str = "€پ‚ƒ„…†‡ˆ‰ٹ‹Œچژڈگ‘’“”•–—ک™ڑ›œ\u{200c}\u{200d}ں\u{a0}،¢£¤¥¦§¨©ھ«¬\u{ad}®¯°±²³´µ¶·¸¹؛»¼½¾؟ہءآأؤإئابةتثجحخدذرزسشصض×طظعغ\u{640}فقكàلâمنهوçèéêëىيîï\u{64b}\u{64c}\u{64d}\u{64e}ô\u{64f}\u{650}÷\u{651}ù\u{652}ûü\u{200e}\u{200f}ے";

fn from_cp1256(data: &[u8]) -> String {
    let upper: Vec<char> = CP1256.chars().collect();
    data.iter().map(|&b| if b < 128 { b as char } else { upper[b as usize - 128] }).collect()
}

/// How much of a text is what books are made of: letters of our scripts, signs and spaces (1 is all of it)
fn plain_share(s: &str) -> f64 {
    let plain = |c: char| matches!(c, '\t' | '\n' | '\r' | ' '..='~' | '\u{a0}'..='\u{24f}' | '\u{600}'..='\u{6ff}' | '\u{200b}'..='\u{203a}' | '\u{feff}');
    s.chars().filter(|&c| plain(c)).count() as f64 / s.chars().count().max(1) as f64
}

/// Whether what was read from a file is a text at all, and not a picture or a program under the name of one. A damaged text may hold
/// a few signs that no text has.
pub fn looks_like_text(s: &str) -> bool {
    let (mut all, mut odd) = (0usize, 0usize);
    for c in s.chars() {
        all += 1;
        odd += usize::from(c == '\u{fffd}' || c.is_control() && !matches!(c, '\t'..='\r' | '\u{1a}' | '\u{85}'));
    }
    odd * 5 < all.max(1)
}

/// The text of a file that does not say how it was saved
pub fn decode_text(data: &[u8]) -> String {
    let d = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    if let Ok(s) = std::str::from_utf8(d) {
        return s.to_string();
    }
    let utf16 = |b: &[u8], unit: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|&c| unit(c)).collect::<Vec<_>>());
    if let Some(b) = data.strip_prefix(b"\xff\xfe") {
        return utf16(b, u16::from_le_bytes);
    }
    if let Some(b) = data.strip_prefix(b"\xfe\xff") {
        return utf16(b, u16::from_be_bytes);
    }
    // (without its mark, UTF-16 is only believed when it reads as text: any bytes at all make some signs of it)
    for unit in [u16::from_le_bytes as fn([u8; 2]) -> u16, u16::from_be_bytes] {
        let s = utf16(&data[..data.len().min(4000) & !1], unit);
        if data.len().is_multiple_of(2) && plain_share(&s) > 0.95 {
            return utf16(data, unit);
        }
    }
    let s = String::from_utf8_lossy(d);
    // (a few wrong bytes are a damaged UTF-8 file; where most letters are wrong, it is another way of writing them)
    let (wrong, foreign) = (s.chars().filter(|&c| c == '\u{fffd}').count(), s.chars().filter(|c| !c.is_ascii()).count());
    if wrong * 4 > foreign {
        let old = from_cp1256(d);
        let persian = old.chars().filter(|c| ('\u{600}'..='\u{6ff}').contains(c)).count();
        if persian * 10 > old.chars().filter(|c| !c.is_ascii()).count() * 7 {
            return old;
        }
    }
    s.into_owned()
}

/// The sign a name stands for in HTML («&eacute;»), beside the five of XML itself
pub fn named_sign(name: &str) -> Option<char> {
    // (the names of the signs 160 to 255, in their order)
    const LATIN: &str = "nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr deg plusmn sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 iquest Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil egrave eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash ugrave uacute ucirc uuml yacute thorn yuml";
    const OTHERS: &[(&str, char)] = &[
        ("zwnj", '\u{200c}'), ("zwj", '\u{200d}'), ("lrm", '\u{200e}'), ("rlm", '\u{200f}'), ("ndash", '–'), ("mdash", '—'), ("hellip", '…'), ("lsquo", '‘'), ("rsquo", '’'),
        ("sbquo", '‚'), ("ldquo", '“'), ("rdquo", '”'), ("bdquo", '„'), ("lsaquo", '‹'), ("rsaquo", '›'), ("bull", '•'), ("prime", '′'), ("Prime", '″'), ("dagger", '†'), ("Dagger", '‡'),
        ("permil", '‰'), ("euro", '€'), ("trade", '™'), ("minus", '−'), ("ensp", ' '), ("emsp", ' '), ("thinsp", ' '), ("OElig", 'Œ'), ("oelig", 'œ'), ("Scaron", 'Š'), ("scaron", 'š'), ("Yuml", 'Ÿ'),
    ];
    let latin = LATIN.split(' ').position(|n| n == name).and_then(|i| char::from_u32(160 + i as u32));
    latin.or_else(|| OTHERS.iter().find(|o| o.0 == name).map(|o| o.1))
}

pub fn split_paragraphs(text: &str) -> Vec<String> {
    split(r"\n\s*\n|\r\n?|[\n\x0B\x0C\u2028\u2029]", text).iter().map(|p| strip(p).to_string()).filter(|p| !p.is_empty()).collect()
}


pub fn known_ratio(paras: &[String]) -> Option<f64> {
    let vocab = farsi_words();
    let mut words = Vec::new();
    for p in paras {
        for w in findall(r"[\u0621-\u06CC\u200c]{2,}", &translate_map(p, YEH_KAF)) {
            words.push(w.replace('\u{200c}', ""));
        }
    }
    if words.len() < 15 || vocab.is_empty() {
        return None;
    }
    Some(words.iter().filter(|w| vocab.contains(*w)).count() as f64 / words.len() as f64)
}

/// The Persian words of a text, and how many of them are a letter left on its own, with the number of letters in all
fn letter_counts(paras: &[String]) -> (usize, usize, usize) {
    let (mut words, mut loose, mut letters) = (0, 0, 0);
    for p in paras {
        for w in findall(r"[\u0621-\u065F\u0670\u067E\u0686\u0698\u06A9\u06AF\u06CC\u200c]+", &translate_map(p, YEH_KAF)) {
            let bare: Vec<char> = w.chars().filter(|&c| !matches!(c, '\u{0640}' | '\u{064b}'..='\u{065f}' | '\u{0670}' | '\u{200c}')).collect();
            if bare.is_empty() {
                continue;
            }
            words += 1;
            letters += bare.len();
            // (words of one letter, and the letters typists and reference notes leave standing alone)
            if bare.len() == 1 && !"وبآیصمهء".contains(bare[0]) {
                loose += 1;
            }
        }
    }
    (words, loose, letters)
}

/// A text layer broken into loose letters (a font that stores Persian letter by letter, or under the wrong letters):
/// a tenth of its words or more are a single letter. Typed Persian pages stay under half of that.
pub fn loose_letters(paras: &[String]) -> bool {
    let (words, loose, _) = letter_counts(paras);
    words >= 40 && loose * 10 >= words
}

/// The OCR of a page broken into loose letters is taken when it reads real Persian words and most of the page
pub fn reads_past_loose_letters(native: &[String], ocr: &[String]) -> bool {
    let ((_, _, native_letters), (words, _, letters)) = (letter_counts(native), letter_counts(ocr));
    words >= 15 && !loose_letters(ocr) && letters * 10 >= native_letters * 6 && known_ratio(ocr).is_some_and(|k| k >= 0.7)
}

/// Two faults of some Persian fonts in a PDF's text: the half-space stored as a colon («می:گذراند», «چهره:ی») and the
/// stretched line between two letters stored as «?» or «=» («س?رمایه»). Mended only in a book where it keeps happening,
/// since one such place may be a colon or a mark the writer meant.
pub fn mend_stray_marks(mut pages: Vec<Vec<String>>) -> Vec<Vec<String>> {
    const L: &str = r"[\u0621-\u063A\u0641-\u065F\u067E\u0686\u0698\u06A9\u06AF\u06CC]";
    // (yeh in any of its three forms, as typed)
    const Y: &str = "[یيى]";
    let joint = format!(r"(?:(?<=(?<!{L})م{Y})|(?<=(?<!{L})نم{Y})|(?<=(?<!{L})برم{Y})|(?<=(?<!{L})درم{Y})):(?={L}{{2}})|(?<=[هە]):(?=(?:{Y}|ا{Y}|ها|ها{Y}|ها{Y}{Y})(?!{L}))");
    let stretch = format!(r"(?<={L})[?=]+(?={L})");
    for (pattern, by, at_least) in [(joint, "\u{200c}", 5), (stretch, "", 10)] {
        // (a stretching line typed inside a word, «مـی:روم», is only decoration, and hides the place)
        let found: usize = pages.iter().flatten().map(|p| findall(&pattern, &p.replace('\u{0640}', "")).len()).sum();
        if found >= at_least {
            for p in pages.iter_mut().flatten() {
                *p = sub(&pattern, by, &p.replace('\u{0640}', ""));
            }
        }
    }
    pages
}

pub fn latin_gibberish(paras: &[String]) -> bool {
    let toks: Vec<&str> = paras.iter().flat_map(|p| split_ws(p)).filter(|t| has_latin(t) && !rtl(t)).collect();
    if toks.len() < 30 {
        return false;
    }
    let cmu = crate::vocab::cmu();
    let longer: Vec<String> = toks.iter().map(|t| sub(r"[^A-Za-z']", "", t).to_lowercase()).filter(|w| len(w) >= 3).collect();
    let eng = longer.iter().filter(|w| cmu.contains_key(*w)).count() as f64 / longer.len().max(1) as f64;
    let odd = toks.iter().filter(|t| search(r#"[A-Za-z][.:;_=!?¥°'"\-][A-Za-z.:;]|\d[A-Za-z]|[A-Za-z]\d"#, t)).count() as f64
        / toks.len() as f64;
    eng < 0.5 && odd >= 0.3
}

fn odd_symbol(ch: char) -> bool {
    if ('\u{0600}'..='\u{06ff}').contains(&ch) || "\u{200c}\u{200d}\u{200e}\u{200f}".contains(ch) || is_space(ch) || is_digit(ch) {
        return false;
    }
    if (32..127).contains(&(ch as u32)) && !is_alpha(ch) {
        return false;
    }
    let cat = category(ch);
    !(cat.starts_with('P') || cat.starts_with('Z') || cat.starts_with('M'))
}

pub fn fix_font_symbols(pages: Vec<Vec<String>>) -> (Vec<Vec<String>>, Vec<(char, String)>) {
    let vocab = farsi_words();
    if vocab.is_empty() {
        return (pages, Vec::new());
    }
    let nfkc_keep = |p: &str| -> String {
        split(r"([¼½¾])", p).iter().map(|part| if "¼½¾".contains(part.as_str()) && !part.is_empty() { part.clone() } else { nfkc(part) }).collect()
    };
    let pages: Vec<Vec<String>> = pages.iter().map(|pg| pg.iter().map(|p| nfkc_keep(p)).collect()).collect();
    let sp = nllb_sp();
    let mut tokens: Vec<(char, Vec<(String, usize)>)> = Vec::new();
    for page in &pages {
        for p in page {
            for w in findall(r#"[^\s«»()\[\].,،؛:!?؟"'0-9۰-۹]+"#, p) {
                if search(LIG_FA, &w) {
                    let mut seen: Vec<char> = Vec::new();
                    for ch in w.chars() {
                        if seen.contains(&ch) {
                            continue;
                        }
                        seen.push(ch);
                        if odd_symbol(ch) {
                            let e = match tokens.iter().position(|(c, _)| *c == ch) {
                                Some(i) => &mut tokens[i].1,
                                None => {
                                    tokens.push((ch, Vec::new()));
                                    &mut tokens.last_mut().unwrap().1
                                }
                            };
                            match e.iter_mut().find(|(x, _)| *x == w) {
                                Some(x) => x.1 += 1,
                                None => e.push((w.clone(), 1)),
                            }
                        }
                    }
                }
            }
        }
    }
    let mut fix: Vec<(char, String)> = Vec::new();
    for (ch, words) in &tokens {
        let total: usize = words.iter().map(|x| x.1).sum();
        if total < 3 {
            continue;
        }
        let cands = ["", "ما", "نم", "نر", "لا", "لم", "مم", "تم", "یم", "هم", "نت", "تن", "تر", "مت", "سم", "لل"];
        let hits = |rep: &str| -> usize {
            words.iter().filter(|(w, _)| vocab.contains(&w.replace(*ch, rep).replace('\u{200c}', ""))).map(|x| x.1).sum()
        };
        let common = |rep: &str| -> f64 {
            match sp {
                None => 0.0,
                Some(sp) => {
                    let per = |x: &str| {
                        let x = sub(r"[^\w]", "", x);
                        sp.encode(&x).len() as f64 / len(&x).max(1) as f64
                    };
                    -words.iter().map(|(w, n)| *n as f64 * per(&w.replace(*ch, rep))).sum::<f64>()
                }
            }
        };
        let mut top: Vec<&str> = cands.to_vec();
        top.sort_by_key(|b| std::cmp::Reverse(hits(b)));
        let h = hits(top[0]);
        if h < 3 || (h as f64) < 0.5 * total as f64 {
            continue;
        }
        let mut best: Option<(&str, f64, usize)> = None;
        for r in &top {
            if r.is_empty() || (hits(r) as f64) < 0.85 * h as f64 {
                continue;
            }
            let k = (common(r), hits(r));
            if best.is_none_or(|(_, c, hh)| (k.0, k.1).partial_cmp(&(c, hh)) == Some(std::cmp::Ordering::Greater)) {
                best = Some((r, k.0, k.1));
            }
        }
        let mut best = best.map(|b| b.0).unwrap_or("");
        if (hits("") as f64) >= 1.5 * hits(best).max(1) as f64 || best.is_empty() {
            best = "";
        }
        if hits(best) >= 3 && hits(best) as f64 >= 0.5 * total as f64 {
            fix.push((*ch, best.to_string()));
        }
    }
    if fix.is_empty() {
        return (pages, fix);
    }
    let lig = rx(LIG_FA);
    let is_fa = |s: &str| s.chars().next().is_some_and(|c| lig.is_match(&c.to_string()).unwrap_or(false));
    let subp = |p: &str| -> String {
        let cs: Vec<char> = p.chars().collect();
        let mut out = String::new();
        for (i, c) in cs.iter().enumerate() {
            match fix.iter().find(|(k, _)| k == c) {
                Some((_, rep)) => {
                    let before = if i > 0 { cs[i - 1].to_string() } else { " ".to_string() };
                    let after = if i + 1 < cs.len() { cs[i + 1].to_string() } else { " ".to_string() };
                    if is_fa(&before) || is_fa(&after) {
                        out.push_str(rep);
                    } else {
                        out.push(*c);
                    }
                }
                None => out.push(*c),
            }
        }
        out
    };
    let pages = pages.iter().map(|pg| pg.iter().map(|p| subp(p)).collect()).collect();
    (pages, fix)
}


const OTHER_WORDS: &[(&str, &[&str])] = &[
    ("de", &["der", "die", "das", "und", "nicht", "ist", "ein", "eine", "zu", "den", "mit", "sich", "auf", "für", "dem", "von", "auch", "werden", "wird", "nur"]),
    ("fr", &["le", "la", "les", "et", "des", "est", "une", "que", "pas", "dans", "pour", "qui", "sur", "avec", "du", "ce", "sont", "mais", "ont", "aux"]),
    ("es", &["el", "los", "las", "que", "y", "del", "por", "con", "una", "para", "es", "se", "su", "como", "pero", "más", "fue", "sus", "esta", "entre"]),
    ("it", &["il", "di", "che", "e", "per", "una", "non", "con", "del", "della", "sono", "gli", "nel", "alla", "anche", "come", "più", "dei", "delle", "questo"]),
    ("pt", &["o", "os", "que", "e", "do", "da", "em", "um", "uma", "para", "com", "não", "por", "mais", "dos", "das", "como", "mas", "foi", "ao"]),
    ("tr", &["ve", "bir", "bu", "için", "ile", "olarak", "olan", "gibi", "daha", "çok", "ama", "ise", "kadar", "değil", "sonra", "her", "ancak", "veya", "çünkü", "artık"]),
    ("az", &["və", "bir", "bu", "üçün", "ilə", "kimi", "çox", "amma", "qədər", "deyil", "hər", "çünki", "mən", "sən", "biz", "onlar", "öz", "elə", "belə", "nə", "yox", "var"]),
    ("pl", &["i", "w", "na", "z", "że", "się", "nie", "do", "to", "jest", "jak", "ale", "po", "co", "przez", "dla", "od", "są", "już", "tylko"]),
];

/// Frequent South Azerbaijani (Arabic-script) words vs Persian stopwords, used only when RTL letters dominate
const AZB_WORDS: &[&str] = &[
    "منیم", "سنین", "اونون", "بیزیم", "سیزین", "اونلار", "اوچون", "ایله", "کیمی", "چوخ", "یاخشی", "دئییل", "دئدی", "دئدیم", "دئیر",
    "گؤز", "گؤزل", "گئدیر", "گئدیب", "گلیب", "گلمیش", "اؤز", "اؤزو", "اؤزوم", "ائله", "بئله", "هئچ", "نئجه", "نییه", "بیر", "داها",
    "یوخ", "یوخدور", "وار", "واردیر", "اولار", "اولدو", "اولوب", "ائدیب", "ائدیر", "سؤز", "سؤزو", "گئجه", "ائو", "ائوده", "قارا", "بؤیوک", "کیچیک",
];
const FA_WORDS: &[&str] = &[
    "از", "به", "در", "که", "را", "است", "این", "آن", "برای", "بود", "شد", "خود", "نیز", "اما", "ولی", "اگر", "با", "هم", "های", "می",
];

pub fn nllb_code(lang: &str) -> &'static str {
    match lang {
        "nl" => "nld_Latn",
        "de" => "deu_Latn",
        "fr" => "fra_Latn",
        "es" => "spa_Latn",
        "it" => "ita_Latn",
        "pt" => "por_Latn",
        "tr" => "tur_Latn",
        "az" => "azj_Latn",
        "azb" => "azb_Arab",
        "pl" => "pol_Latn",
        _ => "eng_Latn",
    }
}

const WEB_ADDRESS: &str = r"(?i)(?:https?://|www\.)\S+";
const STAMP_NOISE: &str = r"(?i)(?:https?://|www\.)\S+|\b[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+\.(?:com|org|net|ir|info|io|co)\b|(?:telegram|t\.me)/\S+|Scanned\s+(?:with|by)\s+(?:CamScanner|TapScanner|Adobe\s+Scan|Fast\s+Scanner|ClearScanner|Tiny\s+Scanner)|[\u{fffc}*_\-|/•·]+";

/// A page whose own text is only a web address, archive stamp, scanner watermark, or object placeholder over a scanned page
pub fn address_stamp(paras: &[String]) -> bool {
    !paras.is_empty() && paras.iter().all(|p| strip(&sub(STAMP_NOISE, "", p)).is_empty())
}

pub fn detect_language(pages: &[Vec<String>]) -> &'static str {
    let joined: Vec<&str> = pages.iter().take(30).flat_map(|p| p.iter().map(|s| s.as_str())).collect();
    let sample: String = joined.join(" ").chars().take(60000).collect();
    // (web addresses say nothing of a book's language, and «com» is a Portuguese word)
    let sample = sub(WEB_ADDRESS, " ", &sample);
    let r = rtl_count(&sample);
    let latin = sample.chars().filter(|c| c.is_ascii_alphabetic()).count();
    if r >= latin || (latin < 40 && r > 0) {
        let rtl_sample = translate_map(&sample, YEH_KAF);
        let rtl_words = findall(r"[\u{0621}-\u{06CC}\u{0670}]+", &rtl_sample);
        let azb = rtl_words.iter().filter(|w| AZB_WORDS.contains(&w.as_str())).count();
        let fa = rtl_words.iter().filter(|w| FA_WORDS.contains(&w.as_str())).count();
        // Only classify as South Azerbaijani when Azeri words strongly dominate Persian stopwords
        // (Persian books with embedded Azeri verses or quotes must remain "fa").
        if azb >= 6 && azb > fa * 2 {
            return "azb";
        }
        return "fa";
    }
    let low = sample.to_lowercase();
    let words = findall(r"[^\W\d_]+", &low);
    let score = |list: &[&str]| words.iter().filter(|w| list.contains(&w.as_str())).count();
    let en = score(EN_WORDS);
    let nl = score(NL_WORDS);
    let other = OTHER_WORDS.iter().map(|(l, list)| (*l, score(list))).max_by_key(|x| x.1);
    if let Some((l, n)) = other
        && n >= 4 && n * 2 > en * 3 && n > nl {
        return l;
    }
    if nl > en { "nl" } else { "en" }
}


pub fn latin_only_paragraph(p: &str) -> bool {
    !rtl(p) && search(r"[A-Za-zÀ-ÿ]{3,}", p)
}

const PARAGRAPH_OPENER: &str = r"^\s*(?:و\s+اما|اما|ولی|و\s+برای|به\s+(?:این|همین)\s+دلیل|از\s+(?:این|همین)\s*\x{200c}?رو|بنابراین|با\s+این\s+(?:حال|همه)|از\s+(?:سوی|طرف)\s+دیگر)(?:[\s،,]|$)";

pub fn archive_path(p: &str) -> bool {
    let t = p.trim();
    t.chars().count() < 200 && t.chars().filter(|c| *c == '>' || *c == '›').count() >= 2
}

pub fn price_line(p: &str) -> bool {
    const AMOUNT: &str = r"(?:US|CAN|CDN|UK|AUS|NZ|EUR)?\s*[$£€¥]\s*[\d۰-۹٠-٩]+(?:[.,٫٬][\d۰-۹٠-٩]+)?\s*(?:USA|USD|US|CAND|CAN|CAD|CDN|UK|GBP|AUS|AUD|NZ|EUR)?";
    fullmatch(&format!(r"\s*{AMOUNT}(?:\s*[/|،,;·\-–]?\s*{AMOUNT})*\s*[.،]?\s*"), p)
}

pub fn drop_fa_citations(text: &str) -> String {
    if !text.contains('(') {
        return text.to_string();
    }
    sub(
        r"\s*\(\s*[ء-یٰ\u200c]+(?:\s+[ء-یٰ\u200c]+){0,3}\s*[,،.]?\s*(?:[ء-ی]\.?[,،]?\s*)?[,،]?\s*(?:1[34]|19|20)[\d۰-۹٠-٩]{2}[a-z]?(?:\s*[:،,]\s*(?:ص\.?\s*)?[\d۰-۹٠-٩]+(?:\s*[\-–]\s*[\d۰-۹٠-٩]+)?)?\s*\.?\s*\)",
        "",
        text,
    )
}

pub fn drop_glosses(text: &str) -> String {
    let text = &drop_fa_citations(text);
    if !rtl(text) || !has_latin(text) {
        return text.to_string();
    }
    let text = sub_fn(
        r"\s*[\[(]\s*([A-Za-zÀ-ÿ][A-Za-zÀ-ÿ'’\-]*(?:\s+[A-Za-zÀ-ÿ][A-Za-zÀ-ÿ'’\-]*){0,5})\s*[\])]",
        text,
        |c| {
            let g = &c[1];
            if !g.contains(' ') && len(g) <= 6 && g.chars().all(|ch| ch.is_uppercase()) { c[0].to_string() } else { String::new() }
        },
    );
    let text = sub(
        r"\s*[\[(]\s*[A-ZÀ-Þ][A-Za-zÀ-ÿ0-9 ,.:;&'’\-–/]{0,90}?(?:1[5-9]|20)\d\d[a-z]?[A-Za-zÀ-ÿ0-9 ,.:;&'’\-–/]{0,30}\s*[\])]",
        "",
        &text,
    );
    let text = text.as_str();
    if !has_latin(text) {
        return text.to_string();
    }
    let toks: Vec<&str> = text.split(' ').collect();
    let skel_fa = |w: &str| sub(r"[aeoiuAy?\-]", "", &pronounce_word(w)).to_lowercase();
    let skel_en = |w: &str| {
        let ph = english_phonemes(w).unwrap_or_else(|| w.to_lowercase());
        sub(r"[aeiouy?]", "", &ph.to_lowercase().replace("ph", "f").replace("th", "s").replace('c', "k"))
    };
    let mut keep: Vec<String> = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        let word = sub(r"[^A-Za-zÀ-ÿ]", "", t);
        if !word.is_empty() && len(&word) >= 3 && !search(r"[ء-ی]", t) {
            let mut near = Vec::new();
            for j in [i as isize - 1, i as isize + 1] {
                if j >= 0 && (j as usize) < toks.len() {
                    let w = sub(r"[^\w]", "", toks[j as usize]);
                    if !w.is_empty() && rtl(&w) {
                        near.push(w);
                    }
                }
            }
            let se = skel_en(&word);
            if near.iter().any(|w| difflib::ratio_str(&skel_fa(w), &se, true) >= 0.6) {
                keep.push(strip_chars(&sub(r"[A-Za-zÀ-ÿ]+", "", t), "()[] ").to_string());
                continue;
            }
        }
        keep.push(t.to_string());
    }
    strip(&sub(r"\s{2,}", " ", &keep.join(" ")).replace(" ،", "،")).to_string()
}

const NOTES_HEAD_MORE: &str = r"^\s*(?:(?:پی|پا)[\x{200c} ]?(?:نوشت|نویس)(?:[\x{200c} ]?ها)?|یادداشت[\x{200c} ]ها|منابع و ارجاعات|فهرست منابع|ارجاعات|Endnotes|ENDNOTES|Notes and [Rr]eferences|Works [Cc]ited|Archives|Literature|Noten|Literatuur|Anmerkungen|Literatur|Quellen|(?i:archives|archival (?:sources|material|collections)|(?:primary|secondary|unpublished|printed) sources|sources(?: and (?:literature|references|bibliography))?|(?:selected |select )?bibliography|bibliografie|references(?: cited)?|literature cited|further reading|sources consulted|quellen und literatur|(?:general |name |subject )?index(?: of (?:names|persons|subjects))?|personenregister|list of (?:figures|illustrations|tables|plates|maps|abbreviations)|about the (?:authors?|editors?|contributors)|(?:notes on |list of )?contributors|acknowledge?ments?|dankwoord|danksagung|remerciements)|سپاس[\x{200c} ]?گزاری|سپاسگزاری|قدردانی|تشکر و قدردانی|فهرست(?: تصاویر| شکل[\x{200c} ]?ها| جدول[\x{200c} ]?ها)|کتاب[\x{200c} ]?شناسی|آرشیوها|اسناد آرشیوی|مآخذ|نمایه|فهرست راهنما|فهرست اعلام)\s*[:.]?\s*$";

pub fn notes_heading(t: &str) -> bool {
    let t = nfkc(t);
    is_match_start(NOTES_HEAD, &t) || is_match_start(NOTES_HEAD_MORE, &t)
}

const INTRO_HEAD: &str = r"\s*(?:[\d۰-۹]{1,2}[\s.]+)?(?:مقدمه|پیش[\x{200c} ]?گفتار|پیش[\x{200c} ]?درآمد|درآمد|دیباچه|سرآغاز|سخن مترجم|یادداشت مترجم|یادداشت ناشر|(?i:introduction|preface|foreword|prologue|voorwoord|voorrede|inleiding|einleitung|vorwort))(?:[\s:.،,]|$)";

pub fn contents_heading(p: &str) -> bool {
    is_match_start(r"\s*(?:(?i:table of )?(?i:contents)|(?i:inhoud(?:sopgave)?)|فهرست(?:[\x{200c} ]مطالب)?)\s*[:.]?\s*$", p)
}

pub fn tidy_contents(paras: &[String]) -> Vec<String> {
    let leader = r"(?:\.\s?){3,}|(?:…\s?)+|(?:_\s?){3,}";
    let digits = r"[\d۰-۹٠-٩]{1,3}";
    let listed = paras.iter().filter(|p| search(&format!(r"(?:{leader})\s*{digits}\s*$|^\s*{digits}\s*(?:{leader})"), p)).count();
    let heading = paras.iter().any(|p| contents_heading(p));
    let numbered = paras.iter().filter(|p| search(&format!(r"[\p{{L}}.)»’]\s+{digits}\s*$"), p)).count();
    let page_is_contents = heading || listed >= 2 || (numbered >= 3 && numbered * 2 >= paras.len());
    paras
        .iter()
        .map(|p| {
            let mut t = sub(&format!(r"\s*(?:{leader})\s*{digits}(?=\s|$)|^\s*{digits}\s*(?:{leader})\s*"), " ", p);
            if t != *p {
                t = strip(&sub(&format!(r"\s*(?:{leader})\s*"), " ", &t)).to_string();
            }
            t = sub_fn(&format!(r"^(\s*{digits}\s+\S.*?)\s({digits})\s+(\p{{Lu}}.*)$"), &t, |m| {
                if search(r"[.!?؟،,]$", &m[1]) { m[0].to_string() } else { format!("{}. {}", &m[1], &m[3]) }
            });
            if page_is_contents {
                t = sub(&format!(r"(?<=[\p{{L}}.)»’])\s+{digits}\s*$"), "", &t);
            }
            t
        })
        .collect()
}

fn note_like(p: &str) -> bool {
    is_match_start(NOTE_ITEM, p)
        || is_match_start(r"\s*\*", p)
        || search(CITATION_LINE, p)
        || search(r"\b(?:[Pp]apers|Archie[fv]|Archives?|Archivo|Library|Collection|Nachlass)\b", p)
        || search(r"^\s*\d{1,2}\s+\S.*\s\d{1,3}\s+[A-Z]", p)
        || search(r"^\s*(?:Index|Bibliography|Notes|Contents)\s+\d{1,3}\s*$", p)
        || search(r"\b(?:[\d۰-۹]{1,3}(?:[-–][\d۰-۹]{1,3})?n?[,،]\s*){2}[\d۰-۹]{1,3}\b", p)
        || search(r"\bنک\.|ن\. ?ک\.|بنگرید|نگاه کنید به|\bهمان[.،]|\bص\.? ?[\d۰-۹]|\bصص\b|\b(?:1[34]|19|20)\d\d\b|[۱][۳۴۹][۰-۹]{2}|۲۰[۰-۹]{2}", p)
}

pub type NotesState = HashMap<usize, bool>;

#[derive(Clone, Copy, Default)]
pub struct NoteHints {
    pub labels: usize,
    pub last_label: Option<f64>,
}

pub fn note_hints(raw: &[String]) -> NoteHints {
    let at: Vec<usize> = raw.iter().enumerate().filter(|(_, p)| is_match_start(NOTE_LABEL, p)).map(|(i, _)| i).collect();
    NoteHints { labels: at.len(), last_label: at.last().map(|i| (*i as f64 + 1.0) / raw.len() as f64) }
}

/// Whether a paragraph, as it stands in the file, may prove to be the heading of the notes once it is put right. A heading is a few
/// words, and putting a text right takes away web addresses and foreign references, but hardly a Persian letter.
pub fn may_head_notes(raw: &str) -> bool {
    const LETTERS: usize = 100;
    let persian = raw.chars().filter(|c| ('\u{600}'..='\u{6ff}').contains(c) || ('\u{fb50}'..='\u{fefc}').contains(c)).take(LETTERS + 1).count();
    persian <= LETTERS && (persian > 0 || raw.contains("://") || raw.contains("www.") || raw.contains('@') || raw.chars().filter(|c| c.is_alphabetic()).take(LETTERS + 1).count() <= LETTERS)
}

/// The paragraphs of a page without its notes. `prev_page` gives an earlier page and whether notes stood before it; it gives none when
/// that page has no notes for certain: none before it, and no heading of theirs on it.
pub fn skip_notes_hinted(notes: &mut NotesState, n: usize, paras: &[String], hints: NoteHints, prev_page: &mut dyn FnMut(usize, bool) -> Option<(Vec<String>, NoteHints)>) -> Vec<String> {
    let labels = hints.labels;
    let mut state = if n > 1 { *notes.get(&(n - 1)).unwrap_or(&false) } else { false };
    if n > 1 && !notes.contains_key(&(n - 1)) {
        let mut k = n - 1;
        while k > 1 && !notes.contains_key(&(k - 1)) {
            k -= 1;
        }
        for m in k..n {
            let after_notes = m > 1 && *notes.get(&(m - 1)).unwrap_or(&false);
            match prev_page(m, after_notes) {
                Some((prev, prev_hints)) => {
                    skip_notes_hinted(notes, m, &prev, prev_hints, prev_page);
                }
                None => {
                    notes.insert(m, false);
                }
            }
        }
        state = *notes.get(&(n - 1)).unwrap_or(&false);
    }
    let paras: Vec<&String> = paras.iter().filter(|p| !strip(p).is_empty()).collect();
    if state && !paras.is_empty() {
        let items = paras.iter().filter(|p| is_match_start(NOTE_ITEM, p)).count().max(labels);
        if items < 2 && items * 3 < paras.len() && paras.iter().filter(|p| note_like(p)).count() * 2 < paras.len() {
            state = false;
        }
    }
    let mut out = Vec::new();
    for (k, p) in paras.iter().enumerate() {
        if is_match_start(NOTES_HEAD, p) || is_match_start(NOTES_HEAD_MORE, p) {
            // a file that opens with this heading is the notes themselves, kept as a chapter of their own
            if n == 1 && out.iter().map(|q: &String| len(q)).sum::<usize>() < 200 {
                out.push((*p).clone());
                continue;
            }
            state = true;
            continue;
        }
        if state && len(p) < 70 && is_match_start(INTRO_HEAD, p) && !search(r"[\d۰-۹][\s.]*$|\.\s?\.", p) {
            let next_prose = paras.get(k + 1).is_some_and(|q| len(q) > 150 && !is_match_start(NOTE_ITEM, q) && !is_match_start(r"[A-Z][\w'’-]+,\s+[A-Z]", q));
            if next_prose {
                state = false;
            }
        }
        let notes_follow = hints.last_label.is_some_and(|f| (k as f64 + 0.5) / paras.len() as f64 <= f);
        if state && !notes_follow && len(p) < 160 && !is_caption(p) && !search(r"[.:؛]$", strip(p)) {
            let prose = |i: usize| {
                paras.get(i).is_some_and(|q| {
                    if is_match_start(r"\s*(?:Abstract|Summary|Introduction|چکیده|خلاصه|مقدمه)\b", q) {
                        return true;
                    }
                    let digits = q.chars().filter(|c| c.is_numeric()).count();
                    let refs = r"\bet al\b|\b[Ii]bid\b|\bpp?\.\s?\d|\bvol\.|\beds?\.|\bPress\b|\bJournal\b|https?://|www\.|\bnote \d|[’'],?\s+in\b|\bنک\.|ن\. ?ک\.|\bهمان[.،]|بنگرید|نگاه کنید به|\bص\.? ?[\d۰-۹]|\bصص\b";
                    len(q) > 150 && (!note_like(q) || ((digits * 40 < len(q) || digits <= 10) && !search(refs, q)))
                        && !is_match_start(NOTE_ITEM, q) && !is_match_start(r"\s*\*", q) && !is_match_start(r"[A-Z][\w'’-]+,\s+[A-Z]", q)
                })
            };
            let short = |i: usize| paras.get(i).is_some_and(|q| !note_like(q) && len(q) < 80);
            let titled = !is_match_start(NOTE_ITEM, p) && !search(r"\b(?:1[5-9]|20)\d\d\b", p);
            if (!note_like(p) && len(p) < 80 && prose(k + 1)) || ((!note_like(p) || titled) && short(k + 1) && prose(k + 2)) {
                state = false;
            }
        }
        if !state {
            out.push((*p).clone());
        }
    }
    notes.insert(n, state);
    out
}

pub fn garbled(p: &str) -> bool {
    let words = split_ws(p);
    let bad = words
        .iter()
        .filter(|w| {
            let farsi = w.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
            let latin = w.chars().any(|c| c.is_ascii_alphabetic());
            (farsi && latin) || w.chars().any(|c| "¿¡ÔÕÐÞ".contains(c) || ('\u{0300}'..='\u{036F}').contains(&c))
        })
        .count();
    bad >= 2 && bad * 5 >= words.len()
}

pub fn has_letters(p: &str) -> bool {
    count(r"[^\W\d_]", p) > 1
}




#[derive(Clone, Debug)]
pub struct LayoutItem {
    pub s: String,
    pub x0: f64,
    pub top: f64,
    pub x1: f64,
    pub bot: f64,
    pub size: f64,
    pub rtl: bool,
}

pub struct LLine {
    pub text: String,
    top: f64,
    bot: f64,
    x0: f64,
    x1: f64,
    size: f64,
    /// The raised footnote numbers taken out of this line's text
    raised: Vec<u32>,
}

const CONNECTING_FORMS: &[(char, char)] = &[
    ('\u{fb54}', '\u{fb55}'),
    ('\u{fb58}', '\u{fb59}'),
    ('\u{fb5c}', '\u{fb5d}'),
    ('\u{fb60}', '\u{fb61}'),
    ('\u{fb64}', '\u{fb65}'),
    ('\u{fb68}', '\u{fb69}'),
    ('\u{fb6c}', '\u{fb6d}'),
    ('\u{fb70}', '\u{fb71}'),
    ('\u{fb74}', '\u{fb75}'),
    ('\u{fb78}', '\u{fb79}'),
    ('\u{fb7c}', '\u{fb7d}'),
    ('\u{fb80}', '\u{fb81}'),
    ('\u{fb90}', '\u{fb91}'),
    ('\u{fb94}', '\u{fb95}'),
    ('\u{fb98}', '\u{fb99}'),
    ('\u{fb9c}', '\u{fb9d}'),
    ('\u{fba2}', '\u{fba3}'),
    ('\u{fba8}', '\u{fba9}'),
    ('\u{fbac}', '\u{fbad}'),
    ('\u{fbd5}', '\u{fbd6}'),
    ('\u{fbe6}', '\u{fbe9}'),
    ('\u{fbf8}', '\u{fbf8}'),
    ('\u{fbfb}', '\u{fbfb}'),
    ('\u{fbfe}', '\u{fbff}'),
    ('\u{fc97}', '\u{fcf4}'),
    ('\u{fd2d}', '\u{fd3b}'),
    ('\u{fd50}', '\u{fd50}'),
    ('\u{fd52}', '\u{fd57}'),
    ('\u{fd59}', '\u{fd59}'),
    ('\u{fd5c}', '\u{fd5d}'),
    ('\u{fd60}', '\u{fd61}'),
    ('\u{fd63}', '\u{fd63}'),
    ('\u{fd65}', '\u{fd65}'),
    ('\u{fd68}', '\u{fd68}'),
    ('\u{fd6b}', '\u{fd6b}'),
    ('\u{fd6d}', '\u{fd6d}'),
    ('\u{fd70}', '\u{fd70}'),
    ('\u{fd72}', '\u{fd73}'),
    ('\u{fd77}', '\u{fd77}'),
    ('\u{fd7d}', '\u{fd7d}'),
    ('\u{fd83}', '\u{fd83}'),
    ('\u{fd86}', '\u{fd86}'),
    ('\u{fd88}', '\u{fd8a}'),
    ('\u{fd8c}', '\u{fd8f}'),
    ('\u{fd92}', '\u{fd95}'),
    ('\u{fd98}', '\u{fd98}'),
    ('\u{fd9d}', '\u{fd9d}'),
    ('\u{fdb4}', '\u{fdb5}'),
    ('\u{fdb8}', '\u{fdb8}'),
    ('\u{fdba}', '\u{fdba}'),
    ('\u{fdc3}', '\u{fdc5}'),
    ('\u{fe77}', '\u{fe77}'),
    ('\u{fe79}', '\u{fe79}'),
    ('\u{fe7b}', '\u{fe7b}'),
    ('\u{fe7d}', '\u{fe7d}'),
    ('\u{fe7f}', '\u{fe7f}'),
    ('\u{fe8b}', '\u{fe8c}'),
    ('\u{fe91}', '\u{fe92}'),
    ('\u{fe97}', '\u{fe98}'),
    ('\u{fe9b}', '\u{fe9c}'),
    ('\u{fe9f}', '\u{fea0}'),
    ('\u{fea3}', '\u{fea4}'),
    ('\u{fea7}', '\u{fea8}'),
    ('\u{feb3}', '\u{feb4}'),
    ('\u{feb7}', '\u{feb8}'),
    ('\u{febb}', '\u{febc}'),
    ('\u{febf}', '\u{fec0}'),
    ('\u{fec3}', '\u{fec4}'),
    ('\u{fec7}', '\u{fec8}'),
    ('\u{fecb}', '\u{fecc}'),
    ('\u{fecf}', '\u{fed0}'),
    ('\u{fed3}', '\u{fed4}'),
    ('\u{fed7}', '\u{fed8}'),
    ('\u{fedb}', '\u{fedc}'),
    ('\u{fedf}', '\u{fee0}'),
    ('\u{fee3}', '\u{fee4}'),
    ('\u{fee7}', '\u{fee8}'),
    ('\u{feeb}', '\u{feec}'),
    ('\u{fef3}', '\u{fef4}'),
];

fn cut_evidence(left: &str) -> Option<bool> {
    let c = left.chars().last()?;
    let base = nfkc(&c.to_string());
    if base.chars().last().is_some_and(|b| "اآأإٱدذرزژوؤة".contains(b)) {
        return Some(false);
    }
    if ('\u{fb50}'..='\u{fdff}').contains(&c) || ('\u{fe70}'..='\u{feff}').contains(&c) {
        return Some(!CONNECTING_FORMS.iter().any(|(a, b)| (*a..=*b).contains(&c)));
    }
    None
}

/// A letter drawn as if nothing joins it from before: an initial or isolated form, or a plain letter
fn fresh_form(c: char) -> bool {
    const ISOLATED: &str = "\u{fb56}\u{fb7a}\u{fb8a}\u{fb8e}\u{fb92}\u{fba4}\u{fba6}\u{fbfc}\u{fe80}\u{fe81}\u{fe83}\u{fe85}\u{fe87}\u{fe89}\u{fe8d}\u{fe8f}\u{fe93}\u{fe95}\u{fe99}\u{fe9d}\u{fea1}\u{fea5}\u{fea9}\u{feab}\u{fead}\u{feaf}\u{feb1}\u{feb5}\u{feb9}\u{febd}\u{fec1}\u{fec5}\u{fec9}\u{fecd}\u{fed1}\u{fed5}\u{fed9}\u{fedd}\u{fee1}\u{fee5}\u{fee9}\u{feed}\u{feef}\u{fef1}\u{fef5}\u{fef7}\u{fef9}\u{fefb}";
    ('\u{0621}'..='\u{06d3}').contains(&c) || ISOLATED.contains(c) || CONNECTING_FORMS.iter().any(|(a, b)| *a == c && *b as u32 == *a as u32 + 1)
}

/// A half-space has no glyph, so many PDFs lose it, but the shapes still show it: in «ﺑﭽﻪﻫﺎ» the first heh is drawn as
/// a word's end and the second as a beginning («بچه‌ها», not «بچهها»). Puts it back inside each piece. `plain_isolated`:
/// the page's font gives isolated letters as plain ones («روحاﻧﮕﯿﺰ»), so a plain letter that should join also shows it.
fn half_spaces_from_shapes(piece: &str, plain_isolated: bool) -> String {
    let form = |c: char| ('\u{fb50}'..='\u{fdff}').contains(&c) || ('\u{fe70}'..='\u{fefc}').contains(&c);
    // (a piece of plain letters only, «ددهاش», shows it too on such a page, but only its heh is trusted there: a few words
    // may be set in another font, which gives every letter as plain)
    let drawn = piece.chars().any(form);
    if !drawn && !(plain_isolated && piece.contains('ه')) {
        return piece.to_string();
    }
    let mark = |c: char| ('\u{064b}'..='\u{0655}').contains(&c) || c == '\u{0670}';
    let joins_next = |c: char| ('\u{0626}'..='\u{06d3}').contains(&c) && c.is_alphabetic() && c != '\u{0640}' && cut_evidence(&c.to_string()).is_none();
    let mut out = String::with_capacity(piece.len() + 8);
    let mut last: Option<(char, bool)> = None; // the letter before, and whether a joined letter stood before it
    for c in piece.chars() {
        if mark(c) {
            out.push(c);
            continue;
        }
        if !c.is_alphabetic() || c == '\u{0640}' {
            out.push(c);
            last = None;
            continue;
        }
        let mut broken = false;
        if let Some((l, joined)) = last {
            broken = fresh_form(c) && if form(l) { cut_evidence(&l.to_string()) == Some(true) } else { plain_isolated && !joined && joins_next(l) && (drawn || l == 'ه') };
            if broken {
                out.push('\u{200c}');
            }
        }
        let joined = !broken && last.is_some_and(|(l, _)| if form(l) { cut_evidence(&l.to_string()) == Some(false) && !nfkc(&l.to_string()).ends_with(['ا', 'آ', 'أ', 'إ', 'د', 'ذ', 'ر', 'ز', 'ژ', 'و', 'ؤ', 'ة']) } else { joins_next(l) });
        out.push(c);
        last = Some((c, joined));
    }
    // (a few fonts draw an end form inside a word, «خستگ|ی», «گ|رفتن»: a real word whose first part is none stays whole)
    if let Some((first, _)) = out.split_once('\u{200c}') {
        let costs = crate::vocab::word_costs();
        let cost = |w: &str| costs.get(translate_map(&nfkc(w.trim_matches(|c: char| !c.is_alphabetic())), YEH_KAF).as_str()).map_or(99.0, |v| v.cost);
        if first.chars().filter(|c| c.is_alphabetic()).count() < 2 && cost(piece) < 99.0 || cost(first) > cost(piece) + 3.0 {
            return piece.to_string();
        }
    }
    out
}

/// A stable sort for an order that may contradict itself: of three lines that overlap two by two, each may come before the
/// next. The standard sort panics on such a page, and the book would not open.
fn sort_leniently<T>(v: &mut [T], order: impl Fn(&T, &T) -> std::cmp::Ordering) {
    for k in 1..v.len() {
        let mut j = k;
        while j > 0 && order(&v[j - 1], &v[j]) == std::cmp::Ordering::Greater {
            v.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// Whether the page's font gives only isolated letters as plain ones: nearly every other letter comes in its drawn form
fn plain_is_isolated(items: &[LayoutItem]) -> bool {
    let (mut forms, mut plain) = (0usize, 0usize);
    for i in items {
        // (a plain letter at a word's end, «آن», is only an isolated one and says nothing: what counts is one inside a word)
        let cs: Vec<char> = i.s.chars().collect();
        for (k, &c) in cs.iter().enumerate().filter(|(_, c)| c.is_alphabetic()) {
            if ('\u{fb50}'..='\u{fdff}').contains(&c) || ('\u{fe70}'..='\u{fefc}').contains(&c) {
                forms += 1;
            } else if cs.get(k + 1).is_some_and(|n| n.is_alphabetic()) && ('\u{0626}'..='\u{06d3}').contains(&c) && cut_evidence(&c.to_string()).is_none() {
                plain += 1;
            }
        }
    }
    forms >= 20 && plain * 10 < forms
}

fn is_number_piece(s: &str) -> bool {
    s.chars().any(|c| c.is_numeric()) && !s.chars().any(|c| c.is_alphabetic())
}

pub fn drop_vertical_text(items: &mut Vec<LayoutItem>) -> usize {
    let short = |i: &LayoutItem| { let n = i.s.trim().chars().count(); (1..=4).contains(&n) && (i.x1 - i.x0) <= 1.6 * i.size };
    let mut by_top: Vec<usize> = (0..items.len()).filter(|&k| !items[k].s.trim().is_empty()).collect();
    by_top.sort_by(|&a, &b| items[a].top.partial_cmp(&items[b].top).unwrap_or(std::cmp::Ordering::Equal));
    let tops: Vec<f64> = by_top.iter().map(|&k| items[k].top).collect();
    let near = |top: f64, reach: f64| {
        let lo = tops.partition_point(|t| *t < top - reach);
        let hi = tops.partition_point(|t| *t <= top + reach);
        lo..hi
    };
    let apart = |k: usize| {
        let i = &items[k];
        !near(i.top, 0.5 * i.size).any(|q| {
            let o = &items[by_top[q]];
            by_top[q] != k && !short(o) && (o.x0 - i.x1).max(i.x0 - o.x1) < i.size
        })
    };
    let idx: Vec<usize> = by_top.iter().copied().filter(|&k| short(&items[k]) && apart(k)).collect();
    let mut gone = vec![false; items.len()];
    let mut used = vec![false; items.len()];
    let mut n = 0;
    for (pos, &k) in idx.iter().enumerate() {
        if used[k] {
            continue;
        }
        let mid = |i: &LayoutItem| (i.x0 + i.x1) / 2.0;
        let mut col = vec![k];
        let mut last = k;
        for &j in idx[pos + 1..].iter().take(400) {
            let (a, b) = (&items[last], &items[j]);
            let step = b.top - a.top;
            if step > 0.9 * a.size.max(b.size) {
                break;
            }
            if step > 0.0 && (mid(a) - mid(b)).abs() <= a.size.max(b.size) && (a.size - b.size).abs() < 0.2 * a.size {
                col.push(j);
                last = j;
            }
        }
        for &j in &col {
            used[j] = true;
        }
        if col.len() >= 3 && col.len() <= 60 {
            for &j in &col {
                gone[j] = true;
            }
            n += col.len();
        }
    }
    if n == 0 || n > 12 && n * 6 > items.len() {
        return 0;
    }
    let mut k = 0;
    items.retain(|_| { k += 1; !gone[k - 1] });
    n
}

pub fn mend_reversed_numbers(pages: &mut [Vec<LayoutItem>]) -> usize {
    fn digits_of(s: &str) -> Option<(String, String)> {
        let t = s.trim_end_matches(|c: char| c.is_whitespace() || ('\u{e000}'..='\u{f8ff}').contains(&c)).trim_start();
        let val = |c: char| match c {
            '0'..='9' => Some(c as u32 - '0' as u32),
            '\u{06f0}'..='\u{06f9}' => Some(c as u32 - 0x06f0),
            '\u{0660}'..='\u{0669}' => Some(c as u32 - 0x0660),
            _ => None,
        };
        let block = |c: char| c as u32 / 16;
        let first = t.chars().next()?;
        if t.chars().count() < 2 || !t.chars().all(|c| val(c).is_some() && block(c) == block(first)) {
            return None;
        }
        Some((t.chars().map(|c| char::from_digit(val(c).unwrap(), 10).unwrap()).collect(), t.to_string()))
    }
    let year = |d: &str| d.parse::<u32>().is_ok_and(|y| (1300..=1499).contains(&y) || (1800..=2099).contains(&y));
    let (mut back, mut fwd) = (0, 0);
    for it in pages.iter().flatten() {
        if let Some((d, _)) = digits_of(&it.s)
            && d.len() == 4 {
            let r: String = d.chars().rev().collect();
            match (year(&d), year(&r)) {
                (false, true) => back += 1,
                (true, false) => fwd += 1,
                _ => {}
            }
        }
    }
    if back < 2 || (fwd > 0 && back < fwd) {
        return 0;
    }
    let years_only = fwd > 0;
    let farsi = |s: &str| s.chars().any(|c| ('\u{0621}'..='\u{06cc}').contains(&c));
    let mut turned = 0;
    for page in pages.iter_mut() {
        let lines: Vec<(f64, f64)> = page.iter().filter(|i| farsi(&i.s)).map(|i| (i.top, i.size)).collect();
        for it in page.iter_mut() {
            let Some((d, core)) = digits_of(&it.s) else { continue };
            let in_farsi_line = lines.iter().any(|(top, size)| (top - it.top).abs() < 0.5 * size.max(it.size));
            let year_back = d.len() == 4 && !year(&d) && year(&d.chars().rev().collect::<String>());
            let should_flip = if years_only {
                year_back && in_farsi_line
            } else {
                (d.len() != 4 && (d.len() >= 3 || in_farsi_line)) || year_back
            };
            if should_flip {
                let rev: String = core.chars().rev().collect();
                it.s = it.s.replacen(&core, &rev, 1);
                turned += 1;
            }
        }
    }
    turned
}

#[cfg(test)]
fn paragraphs_from_layout(items: &[LayoutItem], page_h: f64) -> Vec<String> {
    paragraphs_from_lines(&layout_lines(items, page_h))
}

fn leading_marks_moved(items: &[LayoutItem]) -> Vec<LayoutItem> {
    let mut v: Vec<LayoutItem> = items.to_vec();
    let is_mark = |c: &char| ('\u{064b}'..='\u{0652}').contains(c);
    for k in 0..v.len().saturating_sub(1) {
        let lead: String = v[k].s.chars().take_while(is_mark).collect();
        let n = lead.chars().count();
        if n == 0 || n == v[k].s.chars().count() || !v[k].rtl || !v[k + 1].rtl {
            continue;
        }
        if (v[k].top - v[k + 1].top).abs() >= 0.5 * (v[k].bot - v[k].top).min(v[k + 1].bot - v[k + 1].top) {
            continue;
        }
        v[k].s = v[k].s.chars().skip(n).collect();
        v[k + 1].s.push_str(&lead);
    }
    v
}

fn word_cut_in_two(left: &str, right: &str) -> bool {
    let is_letter = |c: char| ('\u{0621}'..='\u{06cc}').contains(&c);
    let plain = |t: String| translate_map(&t.chars().filter(|c| *c != '\u{0640}' && !('\u{064b}'..='\u{0652}').contains(c)).collect::<String>(), YEH_KAF);
    let tail: String = left.chars().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect();
    let (left, right) = (nfkc(&tail), nfkc(right));
    let l = plain(left.chars().rev().take_while(|c| is_letter(*c)).collect::<Vec<_>>().into_iter().rev().collect());
    let r = plain(right.chars().take_while(|c| is_letter(*c)).collect());
    let (nl, nr) = (l.chars().count(), r.chars().count());
    if nl == 0 || nr == 0 {
        return false;
    }
    const STAND_ALONE: &[&str] = &["می", "نمی", "بی", "به", "هم", "نا", "یک", "دو", "سه", "تک", "پی", "پس", "تن", "کم", "پر", "دی", "در", "بر", "از", "آن", "این"];
    const ENDINGS: &[&str] = &["ها", "ی", "ای", "ام", "ات", "اش", "تر", "ان", "اند", "ایم", "اید", "رو", "گر", "گو", "زا", "کن", "سو", "ماه", "بار", "وار",
                               "های", "هایی", "هایش", "هایم", "هایت", "هایشان", "هایمان", "ترین", "است", "شان", "مان", "تان", "گری", "گرا", "گرایی", "وار"];
    if STAND_ALONE.contains(&l.as_str()) || (ENDINGS.contains(&r.as_str()) && !(nl == 1 && l != "و")) {
        return false;
    }
    let c = crate::vocab::word_costs();
    let word = |x: &str| x.chars().count() >= 2 && c.get(x).is_some_and(|v| v.cost <= 13.0);
    let cost = |x: &str| c.get(x).map_or(99.0, |v| v.cost as f64);
    let whole = format!("{l}{r}");
    let cw = cost(&whole);
    if cw <= 12.8 && cw + 2.0 < cost(&l) + cost(&r) && !(nl >= 3 && r.starts_with('و') && word(&l) && word(&r[char::len_utf8('و')..])) {
        return true;
    }
    if let Some(stem) = whole.strip_suffix("هی").filter(|s| !s.ends_with('ه') && r.ends_with("هی")) {
        let heh_stem = format!("{stem}ه");
        if cost(&heh_stem) <= 12.8 && (!word(&l) || nr <= 3) {
            return true;
        }
    }
    let pair = nl >= 3 && word(&l) && nr >= 3 && r.starts_with('و') || nr >= 3 && word(&r);
    if !pair && (nl.min(nr) > 2 || !word(&l) || !word(&r) || nr == 1) {
        if (nr == 1 || !word(&l) || !word(&r)) && cw <= 13.0 && cw + 2.0 < cost(&l) + cost(&r) {
            return true;
        }
        if nl.min(nr) > 2 {
            return false;
        }
    }
    if nl.min(nr) > 2 {
        return false;
    }
    let short = if nl <= nr { &l } else { &r };
    let fragment = (short.chars().count() == 2 && !word(short)) || (nl == 1 && l != "و");
    ((!word(&l) && !word(&r)) || fragment) && c.get(whole.as_str()).is_some_and(|v| v.cost <= 13.5)
}

fn mend_heh_cuts(line: &str) -> String {
    if !line.contains('\u{200c}') {
        return line.to_string();
    }
    let c = crate::vocab::word_costs();
    let cost = |x: &str| c.get(x).map_or(99.0, |v| v.cost);
    const ENDINGS: &[&str] = &["ها", "های", "هایی", "هایش", "هایشان", "ی", "ای", "ام", "ات", "اش", "اند", "ایم", "اید", "است", "ان", "تر", "ترین", "شان", "مان", "تان"];
    // (the PDF's drawn letter forms too: in «ﺷﺪه|اﺳﺖ» only the heh and the alef may be plain letters)
    sub_fn(r"([ء-ی\x{fb50}-\x{fdff}\x{fe70}-\x{fefc}]*[ه\x{fba6}\x{fba7}\x{fee9}\x{feea}])\x{200c}([ء-ی\x{fb50}-\x{fdff}\x{fe70}-\x{fefc}]+)", line, |m| {
        let plain = |t: &str| translate_map(&nfkc(t), YEH_KAF);
        let (h, r) = (plain(&m[1]), plain(&m[2]));
        let first_no_word = h.chars().count() == 1 || cost(&h) >= 99.0;
        if first_no_word && !ENDINGS.contains(&r.as_str()) && cost(&format!("{h}{r}")) <= 12.5 { format!("{}{}", &m[1], &m[2]) } else { m[0].to_string() }
    })
}

pub fn join_spaced_letters(piece: &str) -> String {
    let t = strip(piece);
    if fullmatch(r"\p{Ll} \p{Ll}", t) && t.is_ascii() {
        return piece.replace(' ', "");
    }
    if !search(r"[A-Za-zÀ-ÿ] [A-Za-zÀ-ÿ] [A-Za-zÀ-ÿ]", piece) {
        return piece.to_string();
    }
    sub_fn(r"(?<![A-Za-zÀ-ÿ])[A-Za-zÀ-ÿ](?: [A-Za-zÀ-ÿ]){2,}(?![A-Za-zÀ-ÿ])", piece, |m| {
        if m[0].chars().any(|c| c.is_lowercase()) { m[0].replace(' ', "") } else { m[0].to_string() }
    })
}

/// A cut (\u{e001}) between two pieces that are each a word, where the two together are not one («انهدام|کودکی» in a
/// title set word by word), is a space; a suffix or «می» keeps the half-space («خانه|ها», «می|روم»).
fn two_words_at_cuts(text: &str) -> String {
    const BOUND: &[char] = &[' ', '\u{200c}', '\u{e001}'];
    const SUFFIX: &[&str] = &["ها", "های", "هایی", "ی", "ای", "ایی", "تر", "ترین", "ام", "ات", "اش", "مان", "تان", "شان", "اند", "ایم", "اید", "است", "گر", "گری", "وار", "انه"];
    let parts: Vec<&str> = text.split('\u{e001}').collect();
    let mut out = String::from(parts[0]);
    for part in parts.iter().skip(1) {
        let left = out.rsplit(BOUND).next().unwrap_or("");
        let right = part.split(BOUND).next().unwrap_or("");
        let word = |w: &str| w.chars().filter(|c| c.is_alphabetic()).count() >= 2 && crate::vocab::in_vocab(&strip(w).replace('\u{0640}', ""));
        let l = strip(left).trim_end_matches(|c: char| ('\u{064b}'..='\u{0652}').contains(&c));
        let r = strip(right).trim_end_matches(|c: char| ('\u{064b}'..='\u{0652}').contains(&c) || !c.is_alphabetic());
        let apart = word(l) && word(r) && !SUFFIX.contains(&r) && !matches!(l, "می" | "نمی") && !crate::vocab::in_vocab(&format!("{l}{r}"));
        out.push(if apart { ' ' } else { '\u{e001}' });
        out.push_str(part);
    }
    out
}

/// Some Persian PDFs keep quote marks, and the punctuation beside them, as pieces of their own
/// in screen order: "» ." at the end of a sentence reads ". »", and in "(Amy Pearson) «" the
/// mark belongs to the Persian name on its right, not to the English.
fn screen_order_quotes(items: &[LayoutItem]) -> Vec<LayoutItem> {
    let rtl_n: usize = items.iter().map(|i| rtl_count(&i.s)).sum();
    let ltr_n: usize = items.iter().map(|i| i.s.chars().filter(|c| c.is_ascii_alphabetic()).count()).sum();
    if rtl_n <= ltr_n {
        return items.to_vec();
    }
    let quote = |c: char| c == '\u{ab}' || c == '\u{bb}';
    let punct = |c: char| quote(c) || matches!(c, '(' | ')' | '-' | '–' | '\u{201c}' | '\u{201d}' | ' ' | '.' | ',' | ':' | ';' | '!' | '?' | '\u{60c}' | '\u{61b}' | '\u{61f}');
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        let t = i.s.as_str();
        if !i.rtl && t.chars().count() > 1 && t.chars().any(quote) && t.chars().all(punct) {
            out.push(LayoutItem { s: t.chars().rev().collect(), ..i.clone() });
            continue;
        }
        // «قرن ۱۶، علاقه»: the number and its comma as one piece in screen order, «،۱۶», with a space before it
        if !i.rtl && fullmatch(r"[\u060c\u061b][\d۰-۹٠-٩]+", t)
            && items.iter().any(|o| o.rtl && (o.top - i.top).abs() < 0.3 * i.size && o.x0 - i.x1 > 0.1 * i.size && o.x0 - i.x1 < i.size)
        {
            let mark: String = t.chars().take(1).collect();
            out.push(LayoutItem { s: format!("{}{mark}", &t[mark.len()..]), ..i.clone() });
            continue;
        }
        let english = !i.rtl && t.chars().any(|c| c.is_ascii_alphabetic()) && rtl_count(t) == 0;
        let (lead, trail) = (t.starts_with(quote), t.ends_with(quote));
        if english && (lead || trail) && t.chars().count() > 2 {
            // the marks become pieces of their own where they stand on the page
            let w = 0.5 * i.size;
            let mut core = t;
            let mut x0 = i.x0;
            let mut x1 = i.x1;
            if lead {
                let q = &core[..2];
                core = &core[2..];
                out.push(LayoutItem { s: q.to_string(), x1: i.x0 + w, ..i.clone() });
                x0 = i.x0 + w + if core.starts_with(' ') { 0.3 * i.size } else { 0.0 };
            }
            if trail {
                let q = &core[core.len() - 2..];
                core = &core[..core.len() - 2];
                out.push(LayoutItem { s: q.to_string(), x0: i.x1 - w, ..i.clone() });
                x1 = i.x1 - w - if core.ends_with(' ') { 0.3 * i.size } else { 0.0 };
            }
            out.push(LayoutItem { s: core.trim().to_string(), x0, x1, ..i.clone() });
            continue;
        }
        out.push(i.clone());
    }
    out
}

const LOST_GLYPH: char = '\u{fffd}';
/// What a lost glyph inside a Persian word may have been: nothing (a stretch, «اس�ت»), or a pair of letters
/// that fonts draw as one («اجت�عی» is «اجتماعی»)
const LOST_FILLS: &[&str] = &["", "ما", "م", "نم", "لا", "مم", "تم", "یم", "هم", "من", "نت", "تن", "تر", "مت", "سم", "لل", "ن"];

/// Fills the glyphs a PDF's font gave no text for (U+FFFD) in the book's pieces, before lines are made of them. The
/// letters are filled only when one choice makes many of the book's damaged words real words; each word then takes the
/// choice that makes it a word. Any other book is left as it is (`layout_lines` drops the marks: stretched letters).
pub fn fill_lost_glyphs(pages: &mut [Vec<LayoutItem>]) {
    if !pages.iter().flatten().any(|i| i.s.contains(LOST_GLYPH)) {
        return;
    }
    let texts: Vec<Vec<String>> = pages.iter().map(|pg| pg.iter().map(|i| if i.s.contains(LOST_GLYPH) { nfkc(&i.s) } else { String::new() }).collect()).collect();
    let vocab = farsi_words();
    let in_word = |c: char| ('\u{0600}'..='\u{06ff}').contains(&c) || c == '\u{200c}' || c == LOST_GLYPH;
    let words_of = |p: &str| -> Vec<String> {
        p.split(|c: char| !in_word(c)).filter(|w| w.contains(LOST_GLYPH) && w.chars().any(|c| c != LOST_GLYPH && c != '\u{200c}')).map(str::to_string).collect()
    };
    let mut damaged: HashMap<String, usize> = HashMap::new();
    for p in texts.iter().flatten() {
        for w in words_of(p) {
            *damaged.entry(w).or_default() += 1;
        }
    }
    let costs = crate::vocab::word_costs();
    // how common the word is with these letters filled in (lower is more common), if it is a word at all
    let word_cost = |w: &str, rep: &str| -> Option<f32> {
        let filled = w.replace(LOST_GLYPH, rep);
        let listed = vocab.contains(&translate_map(&filled, YEH_KAF).replace('\u{200c}', "")).then_some(11.0);
        match (costs.get(lookup_key(&filled).as_str()).map(|c| c.cost), listed) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    };
    let known = |w: &str, rep: &str| word_cost(w, rep).is_some();
    let total: usize = damaged.values().sum();
    let hits = |rep: &str| damaged.iter().filter(|(w, _)| known(w, rep)).map(|(_, n)| *n).sum::<usize>();
    let mut ranked: Vec<(&str, usize)> = LOST_FILLS.iter().map(|r| (*r, hits(r))).collect();
    ranked.sort_by_key(|b| std::cmp::Reverse(b.1));
    let (best, h) = ranked[0];
    if vocab.is_empty() || best.is_empty() || h < 3 || h * 10 < total * 3 || h * 5 < hits("") * 6 {
        return;
    }
    // the book's usual letters first, then the other letters seen in this book, then nothing (a stretched letter)
    let order: Vec<&str> = std::iter::once(best).chain(ranked.iter().filter(|(r, n)| *n >= 2 && !r.is_empty() && *r != best).map(|(r, _)| *r)).chain(std::iter::once("")).collect();
    let choice = |w: &str, piece_end: bool| -> String {
        // a piece that stops at «�ی» stops at a half-space: the verb's «می» («�ی» + «توانند»)
        if piece_end && w.ends_with("\u{fffd}ی") && known(w, "م") {
            return "م".to_string();
        }
        // the most common word wins; the book's usual letters a little ahead of the others, nothing last
        let prior = |i: usize, r: &str| if i == 0 { 0.0 } else if r.is_empty() { 3.0 } else { 1.5 };
        let pick = |cost: &dyn Fn(&str) -> Option<f32>| -> Option<String> {
            order.iter().enumerate().filter_map(|(i, r)| cost(r).map(|c| (c + prior(i, r), *r)))
                .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)).map(|(_, r)| r.to_string())
        };
        if let Some(r) = pick(&|r| word_cost(w, r)) {
            return r;
        }
        // «�ی‌توانند»: the damaged part of a word written with a half-space
        let parts: Vec<&str> = w.split('\u{200c}').filter(|p| p.contains(LOST_GLYPH)).collect();
        if w.contains('\u{200c}') && !parts.is_empty() {
            let part_cost = |r: &str| -> Option<f32> {
                if r.is_empty() { return None; }
                parts.iter().map(|p| word_cost(p, r)).sum()
            };
            if let Some(r) = pick(&part_cost) {
                return r;
            }
        }
        best.to_string()
    };
    let fill_text = |p: &str| -> String {
        let mut out = String::with_capacity(p.len());
        let mut word = String::new();
        let flush = |word: &mut String, out: &mut String, piece_end: bool| {
            if word.contains(LOST_GLYPH) {
                let rep = if word.chars().any(|c| c != LOST_GLYPH && c != '\u{200c}') { choice(word, piece_end) } else { String::new() };
                out.push_str(&word.replace(LOST_GLYPH, &rep));
            } else {
                out.push_str(word);
            }
            word.clear();
        };
        for c in p.chars() {
            if in_word(c) {
                word.push(c);
            } else {
                flush(&mut word, &mut out, false);
                out.push(c);
            }
        }
        flush(&mut word, &mut out, true);
        out
    };
    for (pg, tx) in pages.iter_mut().zip(&texts) {
        for (item, t) in pg.iter_mut().zip(tx) {
            if !t.is_empty() {
                item.s = fill_text(t);
            }
        }
    }
}

/// Two faults of justified Word PDFs, mended before the letters are read. A short word stretched with many filler
/// glyphs («ﻪѧѧѧѧѧﺕ» for «ته») has so few Persian letters that the PDF reader took it for left-to-right text and left it
/// backwards; and the one-glyph «ﷲ», which already holds its alef, with that alef written before it once more.
fn mend_drawn_word(s: &str) -> String {
    let mut t = s.to_string();
    if t.contains('ѧ') {
        let (all, fa) = (t.chars().count(), rtl_count(&t));
        if all > 4 && fa > 1 && (fa as f64) < 0.3 * all as f64 && t.chars().all(|c| c == 'ѧ' || rtl_char(c)) {
            t = t.split('ѧ').filter(|p| !p.is_empty()).rev().collect();
        }
    }
    if t.contains('\u{fdf2}') {
        // («انشا|الله», «ماشا|الله» and «یا|الله» have an alef of their own)
        t = sub(r"(?<![شﺷﺸﺵﺶیﻳﻴ\x{fbfc}-\x{fbff}])[ا\x{fe8d}\x{fe8e}]\x{fdf2}", "\u{fdf2}", &t);
    }
    t
}

pub fn layout_lines(items: &[LayoutItem], page_h: f64) -> Vec<LLine> {
    let plain_isolated = plain_is_isolated(items);
    let items: Vec<LayoutItem> = items.iter().map(|i| LayoutItem { s: half_spaces_from_shapes(&join_spaced_letters(&sub(r"\+{3,}", "", &mend_drawn_word(&i.s.replace('\u{fffd}', "")))), plain_isolated), ..i.clone() }).collect();
    // (a page cited in brackets, «(ص ۱۸۹)», with more digits than letters comes as if it ran from the left: «۱۸۹ ص»)
    let items: Vec<LayoutItem> = items.into_iter().map(|i| if i.rtl { i } else { LayoutItem { s: sub(r"^(\s*)([۰-۹٠-٩]{1,4}) (ص|\u{febb}|\u{feb9})(\s*)$", "\\1\\3 \\2\\4", &i.s), ..i } }).collect();
    let items = leading_marks_moved(&items);
    let items = screen_order_quotes(&items);
    let mut items: Vec<&LayoutItem> = items.iter().filter(|i| !strip(&i.s).is_empty() && i.bot > i.top).collect();
    let numbers = items.iter().filter(|i| i.s.chars().count() <= 6 && i.s.trim().chars().all(|c| c.is_numeric())).count();
    let marks: Vec<usize> = if numbers > 2000 { Vec::new() } else { (0..items.len()).filter(|&k| is_note_mark(items[k], &items)).collect() };
    // (a raised footnote number is left out of the text, but its line remembers it: see cites_note)
    let mut raised: Vec<(f64, f64, u32)> = Vec::new();
    for k in marks.into_iter().rev() {
        let m = items.remove(k);
        if let Some(n) = digits_value(strip(&m.s)) {
            raised.push((m.top, m.bot, n));
        }
    }
    items.sort_by(|a, b| a.top.partial_cmp(&b.top).unwrap_or(std::cmp::Ordering::Equal));
    let mut groups: Vec<Vec<&LayoutItem>> = Vec::new();
    let (mut t, mut b) = (f64::MAX, f64::MIN);
    for it in items {
        let joins = !groups.is_empty() && {
            let overlap = it.bot.min(b) - it.top.max(t);
            overlap > 0.5 * (it.bot - it.top).min(b - t)
        } && {
            // Text drawn over other text of a very different size is not part of its line:
            // some PDFs print a small running header across a large title (ISSG «بدن و سیاست»).
            let stacked = |o: &&LayoutItem| {
                let across = it.x1.min(o.x1) - it.x0.max(o.x0);
                let ratio = it.size.max(o.size) / it.size.min(o.size).max(0.1);
                across > 0.5 * (it.x1 - it.x0).min(o.x1 - o.x0) && ratio >= 1.6
            };
            !groups.last().unwrap().iter().any(stacked)
        };
        if joins {
            groups.last_mut().unwrap().push(it);
            t = t.min(it.top);
            b = b.max(it.bot);
        } else {
            groups.push(vec![it]);
            t = it.top;
            b = it.bot;
        }
    }
    let mut split: Vec<Vec<&LayoutItem>> = Vec::new();
    let mut work_groups = groups;
    while let Some(mut g) = work_groups.pop() {
        g.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal));
        let mut cut = None;
        let n = g.len();
        let (mut lmax_x1, mut lmin_x0, mut lsum_mid, mut lbig) = (vec![f64::MIN; n + 1], vec![f64::MAX; n + 1], vec![0.0; n + 1], vec![f64::MIN; n + 1]);
        for k in 0..n {
            lmax_x1[k + 1] = lmax_x1[k].max(g[k].x1);
            lmin_x0[k + 1] = lmin_x0[k].min(g[k].x0);
            lsum_mid[k + 1] = lsum_mid[k] + g[k].top + g[k].bot;
            lbig[k + 1] = lbig[k].max(g[k].size);
        }
        let (mut rmax_x1, mut rmin_x0, mut rbig) = (vec![f64::MIN; n + 1], vec![f64::MAX; n + 1], vec![f64::MIN; n + 1]);
        for k in (0..n).rev() {
            rmax_x1[k] = rmax_x1[k + 1].max(g[k].x1);
            rmin_x0[k] = rmin_x0[k + 1].min(g[k].x0);
            rbig[k] = rbig[k + 1].max(g[k].size);
        }
        for k in 1..n {
            let reach = lmax_x1[k];
            let gap = g[k].x0 - reach;
            let size = g[k].size.min(g[k - 1].size);
            let mid_l = lsum_mid[k] / (2.0 * k as f64);
            let mid_r = (lsum_mid[n] - lsum_mid[k]) / (2.0 * (n - k) as f64);
            let (big_l, big_r) = (lbig[k], rbig[k]);
            let other_size = (big_l - big_r).abs() > 0.04 * big_l.max(big_r);
            let distinct_style = (mid_l - mid_r).abs() > 0.25 * size || (big_l - big_r).abs() > 0.08 * big_l.max(big_r);
            let wide_l = lmax_x1[k] - lmin_x0[k] > 6.0 * size;
            let wide_r = rmax_x1[k] - rmin_x0[k] > 6.0 * size;
            let col_split = gap > 0.5 * size && ((mid_l - mid_r).abs() > 0.25 * size || other_size) && wide_l && wide_r;
            let baseline_col_split = gap > 1.75 * size && wide_l && wide_r;
            let aside_label_split = gap > 2.4 * size && distinct_style && (wide_l || wide_r);
            let wide_gap_split = gap > 3.5 * size;
            if col_split || baseline_col_split || aside_label_split || wide_gap_split {
                cut = Some(k);
                break;
            }
        }
        match cut {
            Some(k) => {
                let r = g.split_off(k);
                work_groups.push(r);
                split.push(g);
            }
            None => split.push(g),
        }
    }
    // (count letters, not pieces: English notes come in many small or empty pieces)
    let page_rtl: usize = split.iter().flat_map(|g| g.iter()).map(|i| rtl_count(&i.s)).sum();
    let page_ltr: usize = split.iter().flat_map(|g| g.iter()).map(|i| i.s.chars().filter(|c| c.is_alphabetic() && !rtl_char(*c)).count()).sum();
    let rtl_page = page_rtl > page_ltr;
    sort_leniently(&mut split, |a, b| {
        let t = |g: &Vec<&LayoutItem>| g.iter().map(|x| x.top).fold(f64::MAX, f64::min);
        let x0 = |g: &Vec<&LayoutItem>| g.iter().map(|i| i.x0).fold(f64::MAX, f64::min);
        let x1 = |g: &Vec<&LayoutItem>| g.iter().map(|i| i.x1).fold(f64::MIN, f64::max);
        let sz = |g: &Vec<&LayoutItem>| g.iter().map(|i| i.size).fold(0.0f64, f64::max);
        let (ta, tb) = (t(a), t(b));
        if (ta - tb).abs() <= 0.4 * sz(a).min(sz(b)) {
            if rtl_page {
                x1(b).partial_cmp(&x1(a)).unwrap_or(std::cmp::Ordering::Equal)
            } else {
                x0(a).partial_cmp(&x0(b)).unwrap_or(std::cmp::Ordering::Equal)
            }
        } else {
            ta.partial_cmp(&tb).unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| x0(a).partial_cmp(&x0(b)).unwrap_or(std::cmp::Ordering::Equal))
        }
    });
    let groups = split;
    let farsi_end = |t: &str| t.chars().last().is_some_and(|c| rtl_char(c) && c.is_alphabetic());
    let farsi_start = |t: &str| t.chars().next().is_some_and(|c| rtl_char(c) && c.is_alphabetic());
    // Some PDFs («خانه اینجاست») set each word as its own piece, touching the next with no space and no gap. On a line
    // made that way (no gap or space anywhere, and pieces of word length), pieces that touch are separate words, even
    // when the first ends in a letter that does not join (از|مرغها|تقاضا|شد), which otherwise reads as one word cut by
    // tracking. Taken only where the page has enough such lines; lines with gaps keep the usual rule.
    let touch_lines: Vec<(usize, bool)> = groups
        .iter()
        .map(|g| {
            let rl: usize = g.iter().map(|i| rtl_count(&i.s)).sum();
            let lt: usize = g.iter().map(|i| i.s.chars().filter(|c| c.is_alphabetic() && !rtl_char(*c)).count()).sum();
            if rl <= lt || g.iter().any(|i| strip(&i.s).contains(' ')) {
                return (0, false);
            }
            let mut g = g.clone();
            g.sort_by(|a, b| b.x1.partial_cmp(&a.x1).unwrap_or(std::cmp::Ordering::Equal));
            let (mut touching, mut gapped, mut letters) = (0usize, 0usize, 0usize);
            for k in 1..g.len() {
                let (p, it) = (g[k - 1], g[k]);
                if !(farsi_end(&p.s) && farsi_start(&it.s)) {
                    continue;
                }
                if p.x0 - it.x1 > 0.05 * it.size.min(p.size) || p.s.ends_with(' ') || it.s.starts_with(' ') {
                    gapped += 1;
                } else {
                    touching += 1;
                    letters += strip(&p.s).chars().filter(|c| c.is_alphabetic() && *c != '\u{0640}').count();
                }
            }
            // A justified line may still have one wide gap; a line of word pieces split at the stretch mark
            // (بهشـ|ـون) has a gap between every two words
            (touching, touching > 0 && touching >= 4 * gapped && letters >= 3 * touching)
        })
        .collect();
    let word_page = touch_lines.iter().filter(|t| t.1).map(|t| t.0).sum::<usize>() >= 12;
    // the body text's size: the size most letters on the page have
    let body_size = {
        let mut by: Vec<(f64, usize)> = groups.iter().flatten().map(|i| (i.size, i.s.chars().count())).collect();
        by.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let half = by.iter().map(|x| x.1).sum::<usize>() / 2;
        let mut acc = 0;
        by.iter().find(|x| { acc += x.1; acc > half }).map_or(0.0, |x| x.0)
    };
    let mut lines: Vec<LLine> = Vec::new();
    for (mut g, (_, touch_line)) in groups.into_iter().zip(touch_lines) {
        let word_items = word_page && touch_line;
        let rtl_letters: usize = g.iter().map(|i| rtl_count(&i.s)).sum();
        let ltr_letters: usize = g.iter().map(|i| i.s.chars().filter(|c| c.is_alphabetic() && !rtl_char(*c)).count()).sum();
        // On a Persian page a line with any Persian in it runs right to left, even when English
        // fills most of it (a note citing an English book), or its Persian words come out backwards.
        let right_to_left = rtl_letters > ltr_letters || (rtl_page && rtl_letters > 0);
        if right_to_left {
            g.sort_by(|a, b| b.x1.partial_cmp(&a.x1).unwrap_or(std::cmp::Ordering::Equal));
            let latin = |s: &str| s.chars().any(|c| c.is_ascii_alphabetic()) && rtl_count(s) == 0;
            let neutral = |s: &str| rtl_count(s) == 0 && !s.chars().any(|c| c.is_alphabetic());
            let mut k = 0;
            while k < g.len() {
                let mut j = k + 1;
                if latin(&g[k].s) {
                    // an English run inside a right-to-left line reads left to right
                    let mut end = j;
                    while j < g.len() && (latin(&g[j].s) || neutral(&g[j].s)) {
                        j += 1;
                        if latin(&g[j - 1].s) {
                            end = j;
                        }
                    }
                    g[k..end].reverse();
                    j = end;
                } else if is_number_piece(&g[k].s) {
                    while j < g.len() && is_number_piece(&g[j].s) && g[j - 1].x0 - g[j].x1 <= 0.05 * g[j].size.min(g[j - 1].size) {
                        j += 1;
                    }
                    g[k..j].reverse();
                }
                k = j;
            }
        } else {
            g.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal));
        }
        let mut touch = vec![false; g.len()];
        let mut zwnj_gap = vec![false; g.len()];
        let mut space = vec![false; g.len()];
        for k in 1..g.len() {
            let (p, it) = (g[k - 1], g[k]);
            // (inside an English run of a right-to-left line the pieces go left to right)
            let gap = if right_to_left { (p.x0 - it.x1).max(it.x0 - p.x1) } else { it.x0 - p.x1 };
            let sz = it.size.min(p.size);
            let fa_pair = right_to_left && farsi_end(&p.s) && farsi_start(&it.s);
            let p_trim = strip(&p.s);
            let it_trim = strip(&it.s);
            let heh_ezafe_gap = fa_pair
                && !p.s.ends_with(' ')
                && !it.s.starts_with(' ')
                && gap <= 0.24 * sz
                && p_trim.chars().count() >= 2
                && p_trim.ends_with(['ه', 'ة'])
                && !matches!(p_trim, "به" | "نه" | "که" | "چه" | "سه")
                && matches!(it_trim, "ی" | "ي" | "ای" | "ها" | "های" | "هایی");
            let compound_stem_gap = fa_pair
                && !p.s.ends_with(' ')
                && !it.s.starts_with(' ')
                && gap <= 0.19 * sz
                && p_trim.chars().count() >= 2
                && !matches!(p_trim, "از" | "در" | "به" | "با" | "بر" | "تا" | "یا" | "که" | "و" | "را" | "هم" | "این" | "آن")
                && matches!(it_trim, "پوش" | "پیچ" | "پاش" | "باف" | "دوز" | "سوز" | "ساز" | "شکن" | "گیر" | "گذار" | "نشین" | "نواز" | "نگار" | "شناس" | "پرداز" | "فروش" | "وار" | "گونه" | "آمیز" | "انگیز" | "محور");
            // Persian PDFs often add 0.06..0.17em tracking/kerning inside a single word (especially after non-connecting letters);
            // keep such pieces joined when glyph evidence or Persian vocabulary confirms they belong to one word.
            let same_word_gap = fa_pair
                && !p.s.ends_with(' ')
                && !it.s.starts_with(' ')
                && gap > 0.05 * sz
                && (heh_ezafe_gap
                    || compound_stem_gap
                    || (gap <= 0.13 * sz && (cut_evidence(&p.s) == Some(false) || word_cut_in_two(&p.s, &it.s)))
                    || (gap <= 0.19 * sz && word_cut_in_two(&p.s, &it.s)));
            if gap > 0.05 * sz && !same_word_gap {
                space[k] = !p.s.ends_with(' ') && !it.s.starts_with(' ');
            } else if word_items && !fa_pair && farsi_start(&it.s) && p.s.ends_with(['.', '،', '؛', ':', '!', '؟', '?', ',', ')', '»']) {
                space[k] = true;
            } else if fa_pair {
                touch[k] = true;
                zwnj_gap[k] = heh_ezafe_gap || (compound_stem_gap && cut_evidence(&p.s) != Some(false));
            }
        }
        let mut text = String::new();
        let mut cuts = 0;
        let mut k = 0;
        while k < g.len() {
            if space[k] {
                text.push(' ');
            }
            let mut j = k + 1;
            while j < g.len() && touch[j] {
                j += 1;
            }
            for m in k..j {
                if m > k {
                    if zwnj_gap[m] {
                        text.push('\u{200c}');
                    } else {
                        let before_lam_alef = nfkc(&g[m].s).starts_with("لا");
                        let lone = |t: &str| !strip(t).is_empty() && strip(t).chars().all(|c| matches!(c, 'ي' | 'ی' | 'ك' | 'ک'));
                        let ezafe = lone(&g[m].s) && g[m - 1].s.ends_with(['ه', 'ة']) && !(m + 1 < j);
                        let stretched = g[m - 1].s.trim_end().ends_with('\u{0640}') || g[m].s.trim_start().starts_with(|c: char| c == '\u{0640}' || ('\u{064b}'..='\u{0652}').contains(&c));
                        let font_change = (lone(&g[m].s) && !ezafe) || lone(&g[m - 1].s) || stretched;
                        if ezafe {
                            text.push('\u{200c}');
                        } else if !font_change && g[m - 1].s.ends_with(['\u{feea}', '\u{fba5}']) && g[m].s.starts_with(char::is_alphabetic) {
                            // («سرمایهداری»: an end heh never stands inside a word, though the word list has it as one)
                            text.push('\u{200c}');
                        } else if word_items && !font_change && !word_cut_in_two(&text, &g[m].s) {
                            text.push(' ');
                        } else if !font_change && !word_cut_in_two(&text, &g[m].s) && cut_evidence(&g[m - 1].s).unwrap_or(!before_lam_alef) {
                            text.push('\u{e001}');
                            cuts += 1;
                        }
                    }
                }
                text.push_str(&g[m].s);
            }
            k = j;
        }
        let mut sizes: Vec<f64> = g.iter().map(|i| i.size).collect();
        sizes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let cut_rep = if cuts >= 3 && cuts > 2 * text.matches(' ').count() { " " } else { "\u{200c}" };
        // only in titles: in body text a cut between two words is a compound (آسیب‌پذیر, پیش‌بینی)
        if cut_rep != " " && cuts > 0 && body_size > 0.0 && sizes[sizes.len() / 2] >= 1.2 * body_size {
            text = two_words_at_cuts(&text);
        }
        text = text.replace('\u{e001}', cut_rep);
        let text = lone_yeh_to_its_word(&mend_heh_cuts(&split_ws(&text).join(" ")));
        let text = if right_to_left { translate_chars(&text, "٠١٢٣٤٥٦٧٨٩", "۰۱۲۳۴۵۶۷۸۹") } else { text };
        let (top, bot) = (g.iter().map(|x| x.top).fold(f64::MAX, f64::min), g.iter().map(|x| x.bot).fold(f64::MIN, f64::max));
        if fullmatch(r"[\d۰-۹٠-٩\-–—\s]{1,8}", &text) && (bot < page_h * 0.08 || top > page_h * 0.9) {
            continue;
        }
        lines.push(LLine {
            text,
            top,
            bot,
            x0: g.iter().map(|x| x.x0).fold(f64::MAX, f64::min),
            x1: g.iter().map(|x| x.x1).fold(f64::MIN, f64::max),
            size: sizes[sizes.len() / 2],
            raised: raised.iter().filter(|r| r.0 < bot && r.1 > top).map(|r| r.2).collect(),
        });
    }
    order_side_columns(lines)
}

/// Detect image-backed PDF pages where a non-empty text layer is likely to have
/// lost its visual line structure. Those pages can be rendered and OCRed locally.
pub fn hybrid_page_needs_ocr(items: &[LayoutItem], page_h: f64, paragraphs: &[String]) -> bool {
    if items.is_empty() || paragraphs.is_empty() {
        return false;
    }
    let text_chars: usize = items.iter().map(|i| i.s.chars().count()).sum();
    let lines = layout_lines(items, page_h);
    // A picture with only a running header or page number for text («کتاب هم‌اندیشی چپ ۷۰۲»): the picture may be a
    // scanned page (documents reproduced in a book). It is read by OCR; the header stays the fallback when the OCR finds
    // no real text there (artwork), as ocr_candidate_better decides.
    if text_chars < 100 && lines.len() <= 3 {
        return true;
    }
    // (an archive's stamp of a few lines over each scanned page is such a header too)
    if text_chars < 400 && items.iter().filter(|i| !i.s.trim().is_empty()).all(|i| i.bot < 0.1 * page_h || i.top > 0.9 * page_h) {
        return true;
    }
    if text_chars < 180 {
        return false;
    }

    // A full page of text represented by only one or two baselines is a strong
    // sign that an OCR text layer or PDF's reading order has been flattened.
    if lines.len() <= 2 {
        return true;
    }

    if paragraphs.len() > 2 || lines.len() < 10 {
        return false;
    }
    let words: usize = lines.iter().map(|l| split_ws(&l.text).len()).sum();
    let words_per_line = words as f64 / lines.len() as f64;
    let total_punct = paragraphs.iter().map(|p| p.chars().filter(|c| matches!(c, '.' | '!' | '?' | '؟' | '؛' | '،')).count()).sum::<usize>();
    // Short, unpunctuated rows are characteristic of contents pages, name lists,
    // and captions. Never trigger OCR on normal prose paragraphs that already contain punctuation.
    words_per_line <= 4.5 && total_punct * 3 < lines.len()
}

fn order_column_run(mut run: Vec<LLine>, rtl_page: bool, out: &mut Vec<LLine>) {
    if run.len() < 3 {
        out.append(&mut run);
        return;
    }
    let mut sizes: Vec<f64> = run.iter().map(|l| l.size).collect();
    sizes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med_size = sizes[sizes.len() / 2].max(1.0);
    let mut best: Option<(f64, f64)> = None;
    for l in run.iter() {
        let g = l.x1;
        if run.iter().all(|m| m.x1 <= g + 1.0 || m.x0 >= g - 1.0) {
            let (a, b) = (run.iter().filter(|m| m.x1 <= g + 1.0).count(), run.iter().filter(|m| m.x0 >= g - 1.0).count());
            if a + b != run.len() || a == 0 || b == 0 {
                continue;
            }
            let max_l = run.iter().filter(|m| m.x1 <= g + 1.0).map(|m| m.x1).fold(f64::MIN, f64::max);
            let min_r = run.iter().filter(|m| m.x0 >= g - 1.0).map(|m| m.x0).fold(f64::MAX, f64::min);
            let gutter = min_r - max_l;
            let ok = (a >= 2 && b >= 2) || (run.len() >= 4 && gutter >= 1.5 * med_size);
            if ok && best.is_none_or(|(_, bg)| gutter > bg) {
                best = Some((g, gutter));
            }
        }
    }
    match best {
        Some((g, _)) => {
            let (l_col, r_col): (Vec<LLine>, Vec<LLine>) = run.drain(..).partition(|m| m.x1 <= g + 1.0);
            if rtl_page {
                order_column_run(r_col, rtl_page, out);
                order_column_run(l_col, rtl_page, out);
            } else {
                order_column_run(l_col, rtl_page, out);
                order_column_run(r_col, rtl_page, out);
            }
        }
        None => out.append(&mut run),
    }
}

fn order_side_columns(lines: Vec<LLine>) -> Vec<LLine> {
    let (left, right) = (lines.iter().map(|l| l.x0).fold(f64::MAX, f64::min), lines.iter().map(|l| l.x1).fold(f64::MIN, f64::max));
    let width = right - left;
    if lines.len() < 4 || width <= 0.0 {
        return lines;
    }
    let rtl_page = lines.iter().filter(|l| rtl(&l.text)).count() * 2 > lines.len();
    let narrow = |l: &LLine| l.x1 - l.x0 < 0.6 * width;
    let mut out: Vec<LLine> = Vec::new();
    let mut run: Vec<LLine> = Vec::new();
    for l in lines {
        if narrow(&l) {
            run.push(l);
        } else {
            order_column_run(std::mem::take(&mut run), rtl_page, &mut out);
            out.push(l);
        }
    }
    order_column_run(run, rtl_page, &mut out);
    out
}

fn is_note_mark(m: &LayoutItem, items: &[&LayoutItem]) -> bool {
    let t = strip(&m.s);
    if !fullmatch(r"[\d۰-۹٠-٩]{1,3}", t) {
        return false;
    }
    let base = |i: &LayoutItem| i.bot - 0.2 * i.size;
    items.iter().any(|w| {
        let gap = (w.x0 - m.x1).max(m.x0 - w.x1);
        let after = || if rtl(&w.s) { w.x0 >= m.x1 - 0.2 * w.size } else { w.x1 <= m.x0 + 0.2 * w.size };
        w.size >= 1.25 * m.size
            && gap < 0.5 * w.size
            && m.top < w.bot
            && m.bot > w.top
            && base(w) - base(m) > 0.15 * w.size
            && after()
            && !is_number_piece(&w.s)
    })
}

fn is_rule_line(t: &str) -> bool {
    let s = strip(t);
    let mut n = 0usize;
    for c in s.chars() {
        if c.is_whitespace() {
            continue;
        }
        if matches!(c, '_' | '-' | '–' | '—' | '─' | '━' | '═' | 'ـ' | '=' | '¯' | '⎯') {
            n += 1;
        } else {
            return false;
        }
    }
    n >= 3
}

/// A line of stars or other ornaments between two scenes of a story («* * *», «✵✵✵»). It has no words, and it is not
/// the start of a footnote: the story goes on after it.
fn is_ornament_line(t: &str) -> bool {
    let s = strip(t);
    !s.is_empty() && s.chars().all(|c| c.is_whitespace() || matches!(c, '*' | '∗' | '⁎' | '⁂' | '٭' | '•' | '●' | '○' | '◆' | '◇' | '■' | '□' | '★' | '☆') || ('\u{2720}'..='\u{274b}').contains(&c))
}

fn is_footnote_cue(line: &str) -> bool {
    if note_number(line).is_some() {
        return true;
    }
    // (the words of a note also begin ordinary sentences: «همان طور که», «نکته», «رک و راست», and a line of dialogue
    // «ـ مادر». So each counts only in the form a note has: «همان، ص ۵», «ر.ک», «نک به», «ـ م.»)
    is_match_start(
        r"\s*(?:\*{1,3}|†|‡|[\(\[]\s*[\d۰-۹٠-٩]{1,3}\s*[\)\]]|پانویس|پاورقی|همان(?:[\s\u{200c}]*جا|\s+(?:کتاب|منبع|مأخذ|ماخذ|اثر))?(?=\s*(?:[،,\.:;؛]|$|[\d۰-۹٠-٩]|صص?\.?\s*[\d۰-۹٠-٩]|صفحه))|ر\.\s*ک\.?|رک\s*[\.:]|نک(?:[\.:]|\s+به(?!\p{L}))|مترجم\s*[:\-]|ـ\s*م(?![\p{L}\u{200c}])\.?)",
        line,
    )
}

pub fn drop_footnote_lines(lines: &mut Vec<LLine>, page_h: f64) -> Vec<u32> {
    // (a single star alone on its line may be a footnote's mark, set apart from its text)
    lines.retain(|l| !(is_ornament_line(&l.text) && l.text.chars().filter(|c| !c.is_whitespace()).count() >= 2));
    let mut weights: Vec<(f64, usize)> = Vec::new();
    for l in lines.iter() {
        if is_rule_line(&l.text) {
            continue;
        }
        let n = len(&l.text);
        match weights.iter_mut().find(|(k, _)| (*k - l.size).abs() < 0.05) {
            Some(w) => w.1 += n,
            None => weights.push((l.size, n)),
        }
    }
    let Some(&(body, _)) = weights.iter().max_by_key(|w| w.1) else {
        lines.retain(|l| !is_rule_line(&l.text));
        return Vec::new();
    };
    let mut numbers: Vec<u32> = Vec::new();

    // 1) Explicit footnote separator rule (vector PDF rule emitted as "─────" or literal text rule "_____")
    if let Some(rule_idx) = (0..lines.len()).find(|&k| {
        is_rule_line(&lines[k].text)
            && lines[k].top > 0.42 * page_h
            && lines[..k].iter().filter(|l| !is_rule_line(&l.text)).count() >= 2
    }) {
        let below_lines = &lines[rule_idx + 1..];
        // (a line drawn between two parts of a story is not a footnote line, however low: what is under it must look
        // like a note)
        let looks_like_notes = !below_lines.is_empty()
            && below_lines.len() <= 18
            && below_lines.iter().any(|l| is_footnote_cue(&l.text) || l.size < body * 0.98);
        if looks_like_notes {
            numbers.extend(below_lines.iter().filter_map(|l| note_number(&l.text)));
            lines.truncate(rule_idx);
        }
    }
    // Always remove bare horizontal rule lines so TTS never reads "_____"
    lines.retain(|l| !is_rule_line(&l.text));

    let body_bottom = lines
        .iter()
        .filter(|l| l.size >= body * 0.96 && !(l.top > 0.60 * page_h && is_footnote_cue(&l.text)))
        .map(|l| l.bot)
        .fold(f64::NEG_INFINITY, f64::max);
    let below = |l: &LLine| l.size < body * 0.96 && l.top >= body_bottom - 2.0;
    let body_lines: Vec<&LLine> = lines.iter().filter(|l| l.size >= body * 0.96).collect();
    let right = body_lines.iter().map(|l| l.x1).fold(f64::NEG_INFINITY, f64::max);
    let left = body_lines.iter().map(|l| l.x0).fold(f64::INFINITY, f64::min);
    let at_margin = |l: &LLine| if rtl(&l.text) { (l.x1 - right).abs() <= 0.35 * body } else { (l.x0 - left).abs() <= 0.35 * body };
    let start = (0..lines.len()).find(|&k| {
        let l = &lines[k];
        below(l) && l.top > 0.48 * page_h && (at_margin(l) || is_footnote_cue(&l.text) || k == 0 || l.top - lines[k - 1].bot >= 0.85 * body)
    });
    let mut mid: Vec<usize> = Vec::new();
    let mut k = 0;
    while k < lines.len() {
        if lines[k].size < body * 0.85 && is_match_start(r"\s*(?:\[[\d۰-۹]{1,3}\]|\*)", &lines[k].text) {
            let from = k;
            while k < lines.len() && lines[k].size < body * 0.85 {
                k += 1;
            }
            if lines[k..].iter().any(|l| l.size >= body * 0.96) {
                mid.extend(from..k);
            }
        } else {
            k += 1;
        }
    }
    let mut mid_marks: Vec<u32> = mid.iter().filter_map(|&k| fullmatch_groups(r"\s*\[([\d۰-۹]{1,3})\].*", &lines[k].text).and_then(|g| digits_value(g[1].as_deref()?))).collect();
    for &k in mid.iter().rev() {
        lines.remove(k);
    }
    if let Some(start) = start.filter(|_| mid.is_empty()) {
        let first_top = lines[start].top;
        let is_note = |l: &LLine| below(l) && l.top >= first_top;
        numbers.extend(lines.iter().filter(|l| is_note(l)).filter_map(|l| note_number(&l.text)));
        lines.retain(|l| !is_note(l));
    } else if let Some(gap_start) = (1..lines.len()).find(|&idx| {
        // Same-size Persian footnote block separated from body by a clear vertical gap in the bottom 45%
        let l = &lines[idx];
        l.top > 0.55 * page_h
            && l.top - lines[idx - 1].bot >= 0.85 * body
            && is_footnote_cue(&l.text)
            // Running text numbers its points too («۲- وزیر…»), and where paragraphs stand well apart they looked
            // like notes and were never read: a numbered line starts notes only if the text above cites that number
            && note_number(&l.text).is_none_or(|n| cites_note(&lines[..idx], n))
            && lines[idx..].len() <= 14
            && lines[idx..].iter().all(|u| u.size <= body * 1.02)
    }) {
        numbers.extend(lines[gap_start..].iter().filter_map(|l| note_number(&l.text)));
        lines.truncate(gap_start);
    }
    numbers.append(&mut mid_marks);
    numbers
}

/// Whether the text refers to footnote `n`: a raised number, a number set against a word («کلمه۱»), or one in
/// brackets after a word («کلمه (۱)»)
fn cites_note(lines: &[LLine], n: u32) -> bool {
    lines.iter().any(|l| {
        l.raised.contains(&n)
            || drop_note_marks(&l.text, &[n]) != l.text
            || rx(r#"\p{L}[»"”'’\)\]\.,،؛:]?([\d۰-۹٠-٩]{1,3})(?![\d۰-۹٠-٩\p{L}])|\S\s?[\(\)\[\]]\s*([\d۰-۹٠-٩]{1,3})\s*[\(\)\[\]]"#)
                .captures_iter(&l.text)
                .flatten()
                .any(|c| c.get(1).or_else(|| c.get(2)).and_then(|d| digits_value(d.as_str())) == Some(n))
    })
}

fn note_number(line: &str) -> Option<u32> {
    let g = fullmatch_groups(r"\s*(?:\.\s*([\d۰-۹٠-٩]{1,3})|[\(\[]?([\d۰-۹٠-٩]{1,3})\s*[\)\].\-–—:])(?:\s.*)?", line)?;
    digits_value(g[1].as_deref().or(g[2].as_deref())?)
}

/// Drops running headers and footers (a line at the top or bottom repeated on many pages) and returns their text,
/// digits left out, so the same lines can be found in a page read by OCR (`drop_running_paragraphs`)
pub fn drop_running_lines(pages: &mut [(Vec<LLine>, f64)]) -> Vec<String> {
    let key = |t: &str| split_ws(&sub(r"[\d۰-۹٠-٩]+", "", t)).join(" ");
    let edge = |l: &LLine, h: f64| l.bot < h * 0.1 || l.top > h * 0.9;
    let folio = |t: &str| {
        let g = fullmatch_groups(r"\s*(?:(\d{1,4})\s+\D.*|.*\D\s+(\d{1,4}))\s*", t)?;
        let ascii: String = g[1].as_deref().or(g[2].as_deref())?.chars().map(|c| match c {
            '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            _ => c,
        }).collect();
        ascii.parse::<i64>().ok()
    };
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut numbered: HashMap<(String, i64), usize> = HashMap::new();
    // where each small edge line is found: a book of articles repeats each article's title over its own pages only
    let body: Vec<f64> = pages
        .iter()
        .map(|(lines, h)| {
            let mut s: Vec<f64> = lines.iter().filter(|l| !edge(l, *h)).map(|l| l.size).collect();
            s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            s.get(s.len() / 2).copied().unwrap_or(0.0)
        })
        .collect();
    let small = |l: &LLine, i: usize| body[i] > 0.0 && l.size <= body[i] * 1.02;
    let mut near: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, (lines, h)) in pages.iter().enumerate() {
        let keys: HashSet<String> = lines.iter().filter(|l| edge(l, *h)).map(|l| key(&l.text)).filter(|k| !k.is_empty()).collect();
        for k in keys {
            *seen.entry(k).or_default() += 1;
        }
        let keys: HashSet<String> = lines
            .iter()
            .filter(|l| edge(l, *h) && small(l, i))
            .map(|l| key(&l.text))
            .filter(|k| k.chars().filter(|c| c.is_alphabetic()).count() >= 4)
            .collect();
        for k in keys {
            near.entry(k).or_default().push(i);
        }
        let keys: HashSet<(String, i64)> =
            lines.iter().filter(|l| edge(l, *h)).filter_map(|l| Some((key(&l.text), folio(&l.text)? - i as i64))).filter(|(k, _)| k.chars().any(char::is_alphabetic)).collect();
        for k in keys {
            *numbered.entry(k).or_default() += 1;
        }
    }
    let n = pages.len();
    let mut running: HashSet<String> = seen.into_iter().filter(|(_, c)| *c >= 3 && *c * 4 >= n).map(|(k, _)| k).collect();
    running.extend(numbered.into_iter().filter(|(_, c)| *c >= 2).map(|((k, _), _)| k));
    // at least three times, each within four pages of another: dropped only where it is no bigger than the body text, so
    // the article's own title on its first page stays
    let nearby: HashSet<String> = near
        .into_iter()
        .filter(|(k, at)| !running.contains(k) && at.len() >= 3 && at.iter().all(|&i| at.iter().any(|&j| j != i && j.abs_diff(i) <= 4)))
        .map(|(k, _)| k)
        .collect();
    if running.is_empty() && nearby.is_empty() {
        return Vec::new();
    }
    for (i, (lines, h)) in pages.iter_mut().enumerate() {
        let h = *h;
        lines.retain(|l| !(edge(l, h) && (running.contains(&key(&l.text)) || (nearby.contains(&key(&l.text)) && body[i] > 0.0 && l.size <= body[i] * 1.02))));
    }
    let mut out: Vec<String> = running.into_iter().chain(nearby).collect();
    out.sort();
    out
}

/// A page read by OCR has the book's running header or footer as its first or last short paragraphs, sometimes misread
/// («خانه ابن جاست» for «خانه اینجاست»); drops those that are close to a running line of the book's own text.
pub fn drop_running_paragraphs(paras: &mut Vec<String>, running: &[String]) {
    if running.is_empty() {
        return;
    }
    let squash = |t: &str| -> String { t.chars().filter(|c| c.is_alphabetic() && *c != '\u{200c}').collect() };
    let keys: Vec<String> = running.iter().map(|r| squash(r)).filter(|k| k.chars().count() >= 3).collect();
    let is_running = |p: &str| {
        let k = squash(p);
        split_ws(p).len() <= 8 && k.chars().count() >= 3 && keys.iter().any(|r| crate::difflib::ratio_str(&k, r, false) >= 0.75)
    };
    for _ in 0..3 {
        if paras.first().is_some_and(|p| is_running(p)) {
            paras.remove(0);
        } else {
            break;
        }
    }
    for _ in 0..2 {
        if paras.len() > 1 && paras.last().is_some_and(|p| is_running(p)) {
            paras.pop();
        } else {
            break;
        }
    }
}

/// A typist's contact lines at the end of a text taken from the web («آدرس پستی: XX, UK۳ N۱BM …, London WC», «ایمل:»,
/// «آدرس اینترنتی کتابخانه:»): the web addresses are never read, so what is left is a label, or a postal code spelled out
/// letter by letter in the wrong language
pub fn is_contact_line(p: &str) -> bool {
    fullmatch(r"\s*(?:(?:آدرس\s+اینترنتی(?:\s+کتابخانه)?|آدرس\s+پستی|ای\u200c?میل|ایمیل|ایمل)\s*[:：]\s*)+[A-Za-z0-9۰-۹٠-٩,.\-/\s]*", p)
}

/// The paragraphs of a page without its contact lines (and the boxes with them, when they are kept paragraph by paragraph)
pub fn drop_contact_lines(paras: &mut Vec<String>, boxes: &mut Vec<Vec<[f64; 5]>>) {
    // (looked at as they will be read: the web addresses and the PDF's letter forms are gone by then; only a short
    // paragraph with a colon can be one, so the rest are not cleaned twice)
    let is_one = |p: &String| p.chars().count() < 260 && p.contains(':') && is_contact_line(&repair_default(p));
    if !paras.iter().any(&is_one) {
        return;
    }
    let keep: Vec<bool> = paras.iter().map(|p| !is_one(p)).collect();
    let mut k = keep.iter();
    if boxes.len() == paras.len() {
        let mut j = keep.iter();
        boxes.retain(|_| *j.next().unwrap_or(&true));
    }
    paras.retain(|_| *k.next().unwrap_or(&true));
}

#[cfg(test)]
pub fn paragraphs_from_lines(lines: &[LLine]) -> Vec<String> {
    paragraphs_with_boxes(lines, wide_leading(std::iter::once(lines))).0
}

/// An English word broken at the end of a line whose hyphen the PDF's text lost («com» / «plete»): the two pieces
/// make a word together and one of them is no word on its own
fn word_broken_at_line_end(line: &str, next: &str) -> bool {
    let left: String = line.chars().rev().take_while(|c| c.is_ascii_alphabetic()).collect::<Vec<_>>().into_iter().rev().collect();
    let right: String = next.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    if left.len() < 2 || right.len() < 2 || !right.starts_with(|c: char| c.is_ascii_lowercase()) {
        return false;
    }
    let known = |w: &str| crate::vocab::english_phonemes(w).is_some();
    known(&format!("{left}{right}")) && (!known(&left) || !known(&right))
}

/// English words a scan's text layer broke with a space («nec essary», «b etter»): two pieces that make a word together,
/// one of them no word on its own
fn english_words_mended(p: &str) -> String {
    if rtl(p) || !p.contains(' ') {
        return p.to_string();
    }
    let known = |w: &str| crate::vocab::english_phonemes(w).is_some();
    let letters = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphabetic());
    let mut out: Vec<String> = Vec::new();
    for tok in p.split(' ') {
        if let Some(prev) = out.last_mut() {
            let core: String = tok.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
            let rest = &tok[core.len()..];
            let joins = letters(prev) && letters(&core) && core.starts_with(|c: char| c.is_ascii_lowercase())
                && !rest.chars().any(|c| c.is_ascii_alphanumeric()) && prev.len() + core.len() >= 4
                && known(&format!("{prev}{core}")) && (!known(prev) || !known(&core));
            if joins {
                prev.push_str(tok);
                continue;
            }
        }
        out.push(tok.to_string());
    }
    out.join(" ")
}

/// The usual distance between two lines of a page, in line heights («کلاغ سیاهه» is set wide: 1.29, and 1.54 between its paragraphs)
fn page_leading(lines: &[LLine]) -> Option<f64> {
    // (only between lines of the page's own letter size: the two lines of a title stand closer)
    let mut sizes: Vec<f64> = lines.iter().map(|l| l.size).collect();
    sizes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let body = *sizes.get(sizes.len() / 2)?;
    let mut gaps: Vec<f64> = lines.windows(2).filter(|w| w.iter().all(|l| (l.size - body).abs() <= 0.1 * body))
        .map(|w| (w[1].top - w[0].bot) / (w[0].bot - w[0].top).max(w[1].bot - w[1].top).max(1.0)).filter(|g| *g > 0.0 && *g < 2.0).collect();
    gaps.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    // (a few lines show nothing: they can be a verse)
    if gaps.len() < 4 {
        return None;
    }
    // (the smallest distance that is there more than once: the others are between paragraphs)
    gaps.windows(2).find(|w| w[1] <= w[0] * 1.02).map(|w| w[1])
}

/// The same for a whole book: most of its pages are set wide, and alike
pub fn wide_leading<'a>(pages: impl Iterator<Item = &'a [LLine]>) -> Option<f64> {
    let mut all: Vec<f64> = pages.filter_map(page_leading).collect();
    all.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let usual = *all.get(all.len() / 2)?;
    (usual >= 1.2 && all.iter().filter(|g| (**g - usual).abs() <= 0.03 * usual).count() * 10 >= all.len() * 7).then_some(usual)
}

/// On a page set wide: the line `l` goes on where `p` stopped, for its first word had no room left there. (A line of verse, a
/// title and what somebody says stop before the line is full)
fn runs_on(p: &LLine, l: &LLine, lines: &[LLine]) -> bool {
    let right = rtl(&p.text);
    let ended = search(r#"[.!?؟:…]\s*[»"”)\]]?\s*$"#, &p.text);
    if right != rtl(&l.text) || ended && search(r"^\s*[-–—•*]", &l.text) {
        return false;
    }
    let same_col = |o: &&LLine| (o.x1.min(p.x1) - o.x0.max(p.x0)) > 0.5 * (o.x1 - o.x0).min(p.x1 - p.x0);
    let edge = |f: fn(f64, f64) -> f64, of: fn(&LLine) -> f64| lines.iter().filter(same_col).map(of).reduce(f).unwrap_or(0.0);
    let (left_edge, right_edge) = (edge(f64::min, |o| o.x0), edge(f64::max, |o| o.x1));
    let h = l.bot - l.top;
    // (a line that begins further in than the others opens a paragraph)
    let (room, indent) = if right { (p.x0 - left_edge, right_edge - l.x1) } else { (right_edge - p.x1, l.x0 - left_edge) };
    let letters = l.text.chars().count().max(1) as f64;
    let first = l.text.split_whitespace().next().map_or(0, |w| w.chars().count()) as f64;
    indent < 0.8 * h && (room <= (l.x1 - l.x0) * (first + 1.0) / letters * 1.5 + 0.5 * h || !ended && p.x1 - p.x0 >= 0.8 * (right_edge - left_edge))
}

/// `wide`: the line distance of a book set wide (see `wide_leading`)
pub fn paragraphs_with_boxes(lines: &[LLine], wide: Option<f64>) -> (Vec<String>, Vec<Vec<[f64; 5]>>) {
    let mut widths: Vec<f64> = lines.iter().map(|l| l.x1 - l.x0).collect();
    widths.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let full = widths.get(widths.len() * 4 / 5).copied().unwrap_or(0.0);
    let bucket = |size: f64| (size * 2.0).round() as i64;
    let mut by_size: HashMap<i64, Vec<f64>> = HashMap::new();
    for w in lines.windows(2) {
        if (w[1].size - w[0].size).abs() > 0.15 * w[0].size.max(w[1].size) {
            continue;
        }
        let g = (w[1].top - w[0].bot) / (w[0].bot - w[0].top).max(w[1].bot - w[1].top).max(1.0);
        if g > 0.0 && g < 1.2 {
            by_size.entry(bucket(w[0].size)).or_default().push(g);
        }
    }
    let median = |v: &mut Vec<f64>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        v[v.len() / 2]
    };
    let mut all: Vec<f64> = by_size.values().flatten().copied().collect();
    let usual_all = if all.len() >= 5 { median(&mut all) } else { 0.0 };
    let usual_by: HashMap<i64, f64> = by_size.iter_mut().filter(|(_, v)| v.len() >= 5).map(|(k, v)| (*k, median(v))).collect();
    let close_gap_for = |size: f64| 0.6f64.max(usual_by.get(&bucket(size)).copied().unwrap_or(usual_all) * 1.3);
    let col_full = |p: &LLine| {
        let mut w: Vec<f64> = lines
            .iter()
            .filter(|l| (l.x1.min(p.x1) - l.x0.max(p.x0)) > 0.5 * (l.x1 - l.x0).min(p.x1 - p.x0))
            .map(|l| l.x1 - l.x0)
            .collect();
        w.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        w.get(w.len() * 4 / 5).copied().unwrap_or(full)
    };
    let mut paras: Vec<String> = Vec::new();
    let mut pboxes: Vec<Vec<[f64; 5]>> = Vec::new();
    let mut prev: Option<&LLine> = None;
    for l in lines {
        let heading = |t: &str| notes_heading(t) || contents_heading(t);
        let same_para = !heading(&l.text) && !prev.is_some_and(|p| heading(&p.text)) && prev.is_some_and(|p| {
            let gap = l.top - p.bot;
            let h = (p.bot - p.top).max(l.bot - l.top);
            let x_overlap = p.x1.min(l.x1) - p.x0.max(l.x0);
            let same_col = x_overlap > 0.15 * (p.x1 - p.x0).min(l.x1 - l.x0).max(1.0);
            let same_edges = (p.x0 - l.x0).abs() < 2.0 && (p.x1 - l.x1).abs() < 2.0 && (p.x1 - p.x0) >= 0.45 * full;
            let close = gap >= -0.35 * h && same_col && (gap < 0.6 * h || (gap < close_gap_for(l.size) * h && ((p.x1 - p.x0) >= 0.75 * col_full(p) || same_edges) && rtl(&p.text) == rtl(&l.text))
                || wide.is_some_and(|usual| gap <= usual * 1.04 * h && runs_on(p, l, lines)));
            let same_size = (l.size - p.size).abs() <= 0.15 * p.size.max(l.size);
            let col_w = col_full(p);
            let pw = p.x1 - p.x0;
            let lw = l.x1 - l.x0;
            let start_shift = if rtl(&p.text) { (p.x1 - l.x1).abs() } else { (p.x0 - l.x0).abs() };
            let end_shift = if rtl(&p.text) { (p.x0 - l.x0).abs() } else { (p.x1 - l.x1).abs() };
            let opposite_edges = (p.x0 - l.x0) * (p.x1 - l.x1) < 0.0;
            let first_in_para = pboxes.last().is_none_or(|b| b.len() <= 1);
            let body_continuation = col_w >= 16.0 * h
                && pw >= 0.72 * col_w
                && start_shift <= 4.0 * h
                && (!opposite_edges
                    || lw >= 0.72 * col_w
                    || first_in_para
                    || (end_shift >= start_shift * 2.0 && !search(r#"[.!?؟:»"”)\]]$"#, &p.text)));
            let centered_pair = !body_continuation
                && ((opposite_edges && start_shift > 0.45 * h && end_shift > 0.45 * h)
                    || (start_shift > 1.2 * h && end_shift > 1.2 * h));
            let short_pair = pw < 0.65 * col_w && lw < 0.65 * col_w && !same_edges;
            let ended = pw < 0.75 * col_w && !same_edges && search(r"[.!?؟:»)\]…]$", &p.text);
            let label = search(r"^\s*(?:Keywords|Key words|Abstract|Title|کلیدواژه(?:\x{200c}?ها)?|کلید واژه(?:\x{200c}?ها)?|واژگان کلیدی|چکیده)\s*:", &l.text);
            let turn = search(r#"[.!?؟…]\s*[»"”)\]]?\s*$"#, &p.text) && search(PARAGRAPH_OPENER, &l.text);
            close && same_size && !centered_pair && !short_pair && !ended && !label && !turn
        });
        let lb = [l.x0, l.top, l.x1, l.bot, if rtl(&l.text) { 1.0 } else { 0.0 }];
        match (same_para, paras.last_mut(), pboxes.last_mut()) {
            (true, Some(last), Some(last_b)) => {
                if search(r"[A-Za-z]-$", last) && is_match_start(r"[a-z]", &l.text) {
                    // A hyphen at the end of a line either splits one word (con-/versation) or
                    // belongs to a compound (reverse-/engineer): it stays when both halves are
                    // words and the two written together are not.
                    let left: String = last[..last.len() - 1].chars().rev().take_while(|c| c.is_ascii_alphabetic()).collect::<Vec<_>>().into_iter().rev().collect();
                    let right: String = l.text.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
                    let known = |w: &str| crate::vocab::english_phonemes(w).is_some();
                    let compound = left.len() > 1 && right.len() > 1 && known(&left) && known(&right) && !known(&format!("{left}{right}"));
                    if !compound {
                        last.pop();
                    }
                } else if !word_broken_at_line_end(last, &l.text) {
                    last.push(' ');
                }
                last.push_str(&l.text);
                last_b.push(lb);
            }
            _ => {
                paras.push(l.text.clone());
                pboxes.push(vec![lb]);
            }
        }
        prev = Some(l);
    }
    let paras = paras.iter().map(|p| english_words_mended(p)).collect();
    (paras, pboxes)
}

#[cfg(test)]
mod pdf_layout_tests {
    use super::*;

    // «خانه اینجاست»: each word its own piece, touching the next with no space or gap
    fn touching_words(words: &[&str], top: f64) -> Vec<LayoutItem> {
        let mut x1 = 540.0;
        words.iter().map(|w| {
            let x0 = x1 - 7.0 * w.chars().count() as f64;
            let it = LayoutItem { s: (*w).into(), x0, top, x1, bot: top + 14.0, size: 12.0, rtl: true };
            x1 = x0;
            it
        }).collect()
    }

    // («کلاغ سیاهه»: every line was its own paragraph, and its voice stopped in the middle of the sentence)
    #[test]
    fn the_lines_of_a_page_set_wide_are_one_paragraph() {
        let line = |text: &str, x0: f64, x1: f64, top: f64| LLine { text: text.into(), x0, x1, top, bot: top + 12.0, size: 12.0, raised: Vec::new() };
        let p = paragraphs_from_lines(&[
            line("بینی دراز از زیر برگ جست زد بیرون و داد زد: چه خبره؟ این سروصدا", 57.0, 358.0, 100.0),
            line("چیست؟", 340.0, 374.0, 127.5),
            line("همه‌ی دوستانش، پشه‌ها، وزوزکنان می‌پریدند. به قدری هیاهو راه انداخته", 52.0, 358.0, 158.0),
            line("بودند که سر در نمی‌آورد چه خبر است. فریادهای دم کلفت هم از دور به گوش", 49.0, 374.0, 185.5),
            line("می‌رسید.", 330.0, 374.0, 213.0),
            line("– اوه، اوه، خدایا! خرسی آمد تو باتلاق. روی علف‌ها نشست و پانصد پشه را له", 47.0, 374.0, 244.0),
            line("و لورده کرد.", 300.0, 374.0, 271.5),
        ]);
        assert_eq!(p.len(), 3, "{p:#?}");
        assert!(p[1].contains("راه انداخته بودند که") && p[1].ends_with("به گوش می‌رسید."), "{p:#?}");
        // verse on such a page: the lines stop before the page does
        let verse = [("ای گل زرد من", 220.0), ("خندان شو در باغ", 200.0), ("باران آمد و رفت", 205.0), ("دنیا همه سبز شد", 210.0), ("و ما خندیدیم", 222.0), ("این بیت بلندتر از همه‌ی بیت‌های دیگر این شعر است", 80.0), ("تمام", 340.0)];
        let lines: Vec<LLine> = verse.iter().enumerate().map(|(i, (t, x0))| line(t, *x0, 374.0, 100.0 + 27.5 * i as f64)).collect();
        assert!(paragraphs_from_lines(&lines).len() >= 6, "{:#?}", paragraphs_from_lines(&lines));
    }

    #[test]
    fn touching_word_pieces_are_separate_words() {
        let mut items = Vec::new();
        for (k, line) in [
            ["دیروز", "کتابها", "را", "آوردند", "و", "روی", "میز", "گذاشتند."],
            ["امروز", "مادرم", "از", "بازار", "برگشت", "و", "نان", "آورد."],
            ["فردا", "همه", "باهم", "به", "شهر", "دیگری", "سفر", "میکنیم."],
        ].iter().enumerate() {
            items.extend(touching_words(line, 100.0 + 20.0 * k as f64));
        }
        let text: Vec<String> = layout_lines(&items, 800.0).into_iter().map(|l| l.text).collect();
        assert_eq!(text[0], "دیروز کتابها را آوردند و روی میز گذاشتند.");
        assert_eq!(text[1], "امروز مادرم از بازار برگشت و نان آورد.");
    }

    #[test]
    fn words_stretched_by_filler_glyphs_are_not_read_backwards() {
        assert_eq!(nfkc(&mend_drawn_word("ﻪѧѧѧѧѧﺕ")), "ته");
        assert_eq!(nfkc(&mend_drawn_word("ﯽѧѧѧѧѧﻡ")), "می");
        // enough letters: the reader had them in order already
        assert_eq!(mend_drawn_word("ﺧѧﺮوار"), "ﺧѧﺮوار");
        assert_eq!(nfkc(&mend_drawn_word("ﻋﺒﺪاﷲ")), "عبدالله");
        assert_eq!(nfkc(&mend_drawn_word("واﷲ")), "والله");
        assert_eq!(nfkc(&mend_drawn_word("ﷲ")), "الله");
        assert_eq!(nfkc(&mend_drawn_word("انشاﷲ")), "انشاالله");
        assert_eq!(nfkc(&mend_drawn_word("ماشااﷲ")), "ماشاالله");
        assert_eq!(nfkc(&mend_drawn_word("یاﷲ")), "یاالله");
        assert_eq!(nfkc(&mend_drawn_word("ﯾﺎﷲ")), "یاالله");
    }

    #[test]
    fn text_printed_twice_for_boldness_is_read_once() {
        let piece = |s: &str, x0: f64, x1: f64, top: f64| LayoutItem { s: s.into(), x0, x1, top, bot: top + 11.0, size: 11.0, rtl: !s.is_ascii() };
        let left = |mut v: Vec<LayoutItem>| { drop_overprints(&mut v); v.into_iter().map(|i| i.s).collect::<Vec<_>>() };
        // «عَلَم», cut apart differently in the two copies
        assert_eq!(left(vec![piece("َﻋ", 328.6, 334.6, 471.3), piece("ﻠ", 326.0, 328.6, 471.3), piece("ﻢ", 324.3, 328.2, 471.3),
            piece("َﻋ", 328.1, 334.1, 470.8), piece("َﻠ", 325.5, 328.1, 470.8), piece("ﻢ", 323.8, 327.8, 470.8)]), ["َﻋ", "َﻠ", "ﻢ"]);
        // an e-mail address
        assert_eq!(left(vec![piece("y", 139.0, 145.0, 484.0), piece("ya", 139.0, 150.0, 483.5), piece("as", 144.0, 154.0, 483.5),
            piece("sh", 150.0, 160.0, 483.5), piece("h", 154.5, 160.0, 483.5)]).concat(), "yash");
        // a letter really written twice stays
        assert_eq!(left(vec![piece("yaho", 100.0, 120.0, 50.0), piece("oo", 120.0, 130.0, 50.0)]).concat(), "yahooo");
    }

    #[test]
    fn pieces_of_one_word_stay_joined_on_a_spaced_page() {
        // Usual Persian PDF: words have real gaps; a word cut at a letter that does not join stays one word
        let items = vec![
            LayoutItem { s: "به".into(), x0: 520.0, top: 100.0, x1: 540.0, bot: 114.0, size: 12.0, rtl: true },
            LayoutItem { s: "دا".into(), x0: 495.0, top: 100.0, x1: 515.0, bot: 114.0, size: 12.0, rtl: true },
            LayoutItem { s: "نشگاه".into(), x0: 455.0, top: 100.0, x1: 495.0, bot: 114.0, size: 12.0, rtl: true },
            LayoutItem { s: "رفتم".into(), x0: 420.0, top: 100.0, x1: 450.0, bot: 114.0, size: 12.0, rtl: true },
        ];
        let text: Vec<String> = layout_lines(&items, 800.0).into_iter().map(|l| l.text).collect();
        assert_eq!(text, ["به دانشگاه رفتم"]);
    }

    #[test]
    fn baseline_aligned_persian_columns_stay_separate_and_ordered_rtl() {
        let items = vec![
            // Right column (read first in Persian)
            LayoutItem { s: "این ستون راست صفحه‌ی اول است".into(), x0: 320.0, top: 100.0, x1: 540.0, bot: 114.0, size: 12.0, rtl: true },
            LayoutItem { s: "و در خط دوم ادامه پیدا می‌کند.".into(), x0: 320.0, top: 120.0, x1: 540.0, bot: 134.0, size: 12.0, rtl: true },
            // Left column (same font size & exact same baseline y!)
            LayoutItem { s: "این متن ستون چپ همان صفحه است".into(), x0: 50.0, top: 100.0, x1: 270.0, bot: 114.0, size: 12.0, rtl: true },
            LayoutItem { s: "که باید بعد از ستون راست خوانده شود.".into(), x0: 50.0, top: 120.0, x1: 270.0, bot: 134.0, size: 12.0, rtl: true },
        ];
        let paras = paragraphs_from_layout(&items, 800.0);
        assert_eq!(paras, vec![
            "این ستون راست صفحه‌ی اول است و در خط دوم ادامه پیدا می‌کند.",
            "این متن ستون چپ همان صفحه است که باید بعد از ستون راست خوانده شود.",
        ]);
    }

    #[test]
    fn picture_label_beside_body_column_does_not_interrupt_sentence() {
        let items = vec![
            LayoutItem { s: "مردم در خیابان‌های شهر جمع شدند".into(), x0: 300.0, top: 100.0, x1: 540.0, bot: 114.0, size: 12.0, rtl: true },
            LayoutItem { s: "و برای جشن بهار شعر خواندند و تا".into(), x0: 300.0, top: 120.0, x1: 540.0, bot: 134.0, size: 12.0, rtl: true },
            // Short smaller-font picture label on the left at the same vertical band
            LayoutItem { s: "میدان شهر ۱۳۹۰".into(), x0: 60.0, top: 121.0, x1: 140.0, bot: 131.0, size: 9.5, rtl: true },
            LayoutItem { s: "غروب در میدان باقی ماندند.".into(), x0: 300.0, top: 140.0, x1: 540.0, bot: 154.0, size: 12.0, rtl: true },
        ];
        let paras = paragraphs_from_layout(&items, 800.0);
        assert_eq!(paras[0], "مردم در خیابان‌های شهر جمع شدند و برای جشن بهار شعر خواندند و تا غروب در میدان باقی ماندند.");
        assert_eq!(paras[1], "میدان شهر ۱۳۹۰");
    }

    #[test]
    fn join_across_pages_does_not_mix_picture_captions_across_pages() {
        let pages = vec![
            vec!["در این بخش روند رویدادهای تاریخی را بررسی می‌کنیم و نشان می‌دهیم که چگونه".to_string()],
            vec!["جشن بزرگ مردم در پارک شهر در بهار سال نود".to_string()],
            vec!["این دگرگونی به سرعت در همه‌ی شهرها گسترش یافت. سپس مرحله‌ی تازه‌ای آغاز شد.".to_string()],
        ];
        let boxes = vec![
            vec![vec![[60.0, 680.0, 520.0, 694.0, 1.0]]],
            vec![vec![[120.0, 620.0, 460.0, 632.0, 1.0]]],
            vec![vec![[60.0, 80.0, 520.0, 94.0, 1.0]]],
        ];
        let (joined, _) = join_across_pages_with_boxes(pages.clone(), boxes);
        // Page 2's unpunctuated 12-word photo caption must stay on Page 2, never glued onto Page 1!
        assert_eq!(joined[0], pages[0]);
        assert_eq!(joined[1], pages[1]);
    }

    #[test]
    fn cover_names_over_background_picture_stay_separate() {
        let items = vec![
            LayoutItem { s: "علی رضایی".into(), x0: 360.0, top: 200.0, x1: 440.0, bot: 214.0, size: 12.0, rtl: true },
            LayoutItem { s: "مریم احمدی".into(), x0: 140.0, top: 200.0, x1: 220.0, bot: 214.0, size: 12.0, rtl: true },
            LayoutItem { s: "سارا محمدی".into(), x0: 250.0, top: 222.0, x1: 340.0, bot: 236.0, size: 12.0, rtl: true },
            LayoutItem { s: "حسین کریمی".into(), x0: 235.0, top: 244.0, x1: 355.0, bot: 258.0, size: 12.0, rtl: true },
        ];
        let paras = paragraphs_from_layout(&items, 800.0);
        assert_eq!(paras, vec!["علی رضایی", "مریم احمدی", "سارا محمدی", "حسین کریمی"]);
    }

    #[test]
    fn english_words_a_scan_broke_are_mended() {
        assert!(word_broken_at_line_end("the means of pro", "duction were"));
        assert!(!word_broken_at_line_end("they went to", "school"));
        assert!(!word_broken_at_line_end("in the", "Central"));
        assert_eq!(english_words_mended("The b ourgeoisie and the s ocialist p arties fought capitalis t rule."), "The bourgeoisie and the socialist parties fought capitalist rule.");
        // two real words stay apart
        assert_eq!(english_words_mended("a part of the new s"), "a part of the new s");
        assert_eq!(english_words_mended("in to the a part"), "in to the a part");
        // Persian text is left alone
        assert_eq!(english_words_mended("خانه ما"), "خانه ما");
    }

    #[test]
    fn words_typed_without_the_space_after_an_unjoining_letter_are_cut() {
        let doc = DocWords::default();
        let mended = join_split_words("خطری رابالقوه می‌دانستند ازاواخرسال دوانسان ازهمین منظربودکه شکوهمندراباخطرشیوع", &doc);
        for want in ["را بالقوه", "از اواخر سال", "دو انسان", "منظر بود که", "شکوهمند را با خطر شیوع"] {
            assert!(mended.contains(want), "{want} missing in: {mended}");
        }
        // names, compounds and words with endings stay whole
        for whole in ["بهادرزهی", "عبدالقادری", "یادزدایی", "استعمارزدگان", "مسلمان‌مانده", "پیامبرگویانه", "ابزارگرایانه‌ی"] {
            let out = join_split_words(whole, &doc);
            assert!(!out.contains(' '), "{whole} was cut: {out}");
        }
    }

    #[test]
    fn words_of_the_behrangi_books_are_not_cut_or_glued() {
        let doc = DocWords::default();
        let read = |t: &str| repair_default(&join_split_words(&repair_default(t), &doc));
        let wrong: Vec<String> = [
            ("با زنان تنه لش و خوشگذرانشان تمام روز", "خوشگذرانشان"),
            ("بیچاره شوهرهامون حالا تنهائی حوصله", "شوهرهامون"),
            ("دشمن شماره یک نامسلمانان بوده است", "نامسلمانان"),
            ("بی خبر از ادبیات هم انگارشان را قوت", "هم انگارشان"),
            ("اما اولدوز هایهای گریه می‌کرد", "اولدوز های"),
            ("چون که اژدهایم جلو آب را گرفته است", "اژدهایم"),
            ("لباس سیاه پوشیده بود او را دید", "سیاه پوشیده بود"),
            ("همان روز لباس سیاه پوشیده اند", "سیاه پوشیده"),
        ].iter().map(|(t, want)| (read(t), want)).filter(|(out, want)| !out.contains(**want)).map(|(out, want)| format!("{want}: {out}")).collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn a_ligature_the_font_gave_no_letters_for_is_filled_from_the_book_words() {
        let item = |s: &str| LayoutItem { s: s.into(), x0: 100.0, top: 100.0, x1: 400.0, bot: 114.0, size: 12.0, rtl: true };
        let mut pages = vec![vec![
            item("تحولات اجت\u{fffd}عی و ح\u{fffd}یت از ه\u{fffd}ن گفت\u{fffd}ن"),
            item("اجت\u{fffd}عی و استث\u{fffd}ر و حاک\u{fffd}ن در این \u{fffd}ونه"),
            item("مردم \u{fffd}ی"),
        ]];
        fill_lost_glyphs(&mut pages);
        let text: Vec<&str> = pages[0].iter().map(|i| i.s.as_str()).collect();
        assert_eq!(text, ["تحولات اجتماعی و حمایت از همان گفتمان", "اجتماعی و استثمار و حاکمان در این نمونه", "مردم می"]);

        // stretched letters («اس\u{fffd}ت»): left for the lines to drop, as before
        let mut stretched = vec![vec![item("این اس\u{fffd}ت و آن ش\u{fffd}ده و ک\u{fffd}ه گفت ب\u{fffd}ه او اس\u{fffd}ت")]];
        let before = stretched.clone();
        fill_lost_glyphs(&mut stretched);
        assert_eq!(stretched[0][0].s, before[0][0].s);
    }

    #[test]
    fn the_half_space_lost_after_heh_comes_back() {
        if crate::vocab::word_costs().is_empty() {
            return eprintln!("no word lists: not checked");
        }
        for (old, new) in [("لحظهای صبر کرد.", "لحظه\u{200c}ای صبر کرد."), ("از درختی میوهای کند.", "از درختی میوه\u{200c}ای کند."), ("ننهاش گفت", "ننه\u{200c}اش گفت"),
            ("چرا نگفتهای؟", "چرا نگفته\u{200c}ای؟"), ("این کار را کردهای؟", "این کار را کرده\u{200c}ای؟"), ("قصهی آه", "قصه\u{200c}ی آه"), ("در خانهای کوچک", "در خانه\u{200c}ای کوچک"),
            ("سفرهای که بازش کنی", "سفره\u{200c}ای که بازش کنی"), ("آهویی، پرندهای، چیزی", "آهویی، پرنده\u{200c}ای، چیزی"),
            ("تلاش بی\u{200c}فایدهای بود.", "تلاش بی\u{200c}فایده\u{200c}ای بود."), ("خبر ناراحت\u{200c}کنندهای است.", "خبر ناراحت\u{200c}کننده\u{200c}ای است."),
            ("یاشار دهن\u{200c}درهای کرد.", "یاشار دهن\u{200c}دره\u{200c}ای کرد."), ("کله\u{200c}ی خشکیدهای آورد.", "کله\u{200c}ی خشکیده\u{200c}ای آورد."),
            ("یتیم بودهای.", "یتیم بوده\u{200c}ای."), ("در کتاب خواندهای.", "در کتاب خوانده\u{200c}ای."),
            ("یعنی م\u{064f} رده؟", "یعنی م\u{064f}رده؟"), ("م\u{0650} ن و من کرد.", "م\u{0650}ن و من کرد."),
            ("په\u{0650} ن و لجن", "په\u{0650}ن و لجن"), ("صدای چرخ\u{064e} ش دیگر", "صدای چرخ\u{064e}ش دیگر"),
            ("ج\u{064f} نگ خزه", "ج\u{064f}نگ خزه"), ("دهن پ\u{064f} رکن", "دهن پ\u{064f}رکن"),
            ("میز پ\u{064f} رزرق و برق", "میز پ\u{064f}ر زرق و برق"), ("داد\u{0650} سخن", "داد\u{0650} سخن"), ("ده\u{0650} من", "ده\u{0650} من"),
            ("پوشیدهبودند", "پوشیده بودند"), ("خوابیدهبود", "خوابیده بود"), ("درآوردهباشد", "درآورده باشد"), ("درماندهبودیم", "درمانده بودیم"), ("چیدهشدهبود", "چیده شده بود")] {
            assert_eq!(repair_default(old), new);
        }
        for w in ["حرفهای", "دستهای", "کتابهای", "قوهای", "چشمهای", "شبهای", "خواهی", "گناهی", "ماهی", "تنهایی", "الهام", "اتهام", "عاشقانه", "کوهی", "بچههای", "گروهی", "شاهی", "راههای", "اژدهایم", "کارخانه\u{200c}دارهای", "تخته\u{200c}سنگهای"] {
            let got = repair_default(&format!("{w} خوب"));
            assert!(!got.contains("ه\u{200c}ا") && !got.contains("ه\u{200c}ی"), "{w}: {got}");
        }
        assert!(!repair_default("کردهای ایران").contains("کرده\u{200c}"));
    }

    #[test]
    fn pdf_compound_and_ezafe_words_stay_joined() {
        let doc = DocWords::default();
        let mended = repair_default(&join_split_words("بسته‌ی نوار پیچ و مرد تبر پوش با کاغذ چسبیده ی قدیمی و چسب یده‌ی دیگر", &doc));
        assert!(mended.contains("نوارپیچ"), "got: {mended}");
        assert!(mended.contains("تبر\u{200c}پوش"), "got: {mended}");
        assert!(mended.contains("چسبیده\u{200c}ی قدیمی"), "got: {mended}");
        assert!(mended.contains("چسبیده\u{200c}ی دیگر"), "got: {mended}");
    }

    #[test]
    fn glued_and_split_persian_pdf_words_are_repaired() {
        let doc = DocWords::default();
        assert_eq!(join_split_words(&repair_default("مشخصاتظاهریکتاب:"), &doc), "مشخصات ظاهری کتاب:");
        assert_eq!(join_split_words(&repair_default("عنواناصلی:"), &doc), "عنوان اصلی:");
        assert_eq!(join_split_words(&repair_default("مشخصاتناشر:"), &doc), "مشخصات ناشر:");
        let line = join_split_words(&repair_default("روا نشناسیلزبین،گی،دوجنسگرا،تر نسوکوییر"), &doc);
        assert!(line.contains("گی، "), "expected comma spacing in: {line}");
        assert!(line.contains("روان") && line.contains("شناسی") && line.contains("لزبین"), "expected repaired روان‌شناسی لزبین in: {line}");
    }

    #[test]
    fn indented_ragged_left_rtl_paragraph_stays_whole() {
        let items = vec![
            LayoutItem { s: "مادر و بچه، صبح تا شام دنبال همدیگر می‌افتادند و گاهی هم قاطی ماهی".into(), x0: 58.0, top: 217.0, x1: 363.0, bot: 228.0, size: 11.0, rtl: true },
            LayoutItem { s: "های دیگر می‌شدند و تندتند، توی یک‌تکه جا، می‌رفتند و بر می‌گشتند. این بچه،".into(), x0: 52.0, top: 238.6, x1: 376.0, bot: 249.6, size: 11.0, rtl: true },
            LayoutItem { s: "یکی یک دانه بود چون از ده هزار تخمی که مادر گذاشته بود تنها همین یک".into(), x0: 59.5, top: 260.2, x1: 376.0, bot: 271.2, size: 11.0, rtl: true },
            LayoutItem { s: "بچه سالم در آمده بود.".into(), x0: 283.0, top: 281.8, x1: 376.0, bot: 292.8, size: 11.0, rtl: true },
            LayoutItem { s: "چند روزی بود که ماهی کوچولو تو فکر بود و خیلی کم حرف می‌زد. با تنبلی و".into(), x0: 51.3, top: 307.4, x1: 363.2, bot: 318.4, size: 11.0, rtl: true },
            LayoutItem { s: "بی‌میلی از این‌طرف به آن‌طرف می‌رفت و بر می‌گشت و بیشتر وقت‌ها هم از".into(), x0: 68.8, top: 329.0, x1: 376.0, bot: 340.0, size: 11.0, rtl: true },
            LayoutItem { s: "مادرش عقب می‌افتاد. مادر خیال می‌کرد بچه‌اش کسالتی دارد که به‌زودی برطرف".into(), x0: 51.7, top: 350.6, x1: 352.4, bot: 361.6, size: 11.0, rtl: true },
            LayoutItem { s: "خواهد شد، اما نگو که درد ماهی سیاه از چیز دیگری است!".into(), x0: 135.9, top: 372.2, x1: 376.0, bot: 383.2, size: 11.0, rtl: true },
        ];
        let paras = paragraphs_from_layout(&items, 600.0);
        assert_eq!(paras.len(), 2, "got: {paras:?}");
        assert!(paras[0].contains("قاطی ماهی های دیگر می‌شدند"));
    }

    #[test]
    fn short_final_line_with_right_jitter_stays_in_paragraph() {
        let items = vec![
            LayoutItem { s: "این بند اول متن کتاب است که چند".into(), x0: 55.0, top: 78.4, x1: 376.0, bot: 89.4, size: 11.0, rtl: true },
            LayoutItem { s: "ماهی سیاه کوچولو گفت که این داستان".into(), x0: 55.0, top: 100.0, x1: 376.0, bot: 111.0, size: 11.0, rtl: true },
            LayoutItem { s: "به اینجا می‌رسد و از جویبار بیرون".into(), x0: 50.0, top: 121.6, x1: 376.0, bot: 132.6, size: 11.0, rtl: true },
            LayoutItem { s: "می‌رود.".into(), x0: 290.0, top: 143.2, x1: 356.0, bot: 154.2, size: 11.0, rtl: true },
            LayoutItem { s: "تیتر میانی".into(), x0: 170.0, top: 168.0, x1: 250.0, bot: 179.0, size: 11.0, rtl: true },
            LayoutItem { s: "ادامه خط اول متن در سطر بعدی است".into(), x0: 52.0, top: 192.0, x1: 375.0, bot: 203.0, size: 11.0, rtl: true },
            LayoutItem { s: "و در سطر دوم هم مطلب ادامه دارد".into(), x0: 54.0, top: 213.6, x1: 376.0, bot: 224.6, size: 11.0, rtl: true },
            LayoutItem { s: "و این هم سطر آخر همان بند است.".into(), x0: 58.0, top: 235.2, x1: 376.0, bot: 246.2, size: 11.0, rtl: true },
        ];
        let paras = paragraphs_from_layout(&items, 600.0);
        assert_eq!(paras.len(), 3, "got: {paras:?}");
        assert!(paras[0].ends_with("بیرون می‌رود."));
        assert_eq!(paras[1], "تیتر میانی");
    }

    #[test]
    fn misplaced_pdf_diacritics_and_spaced_enclitics_are_repaired() {
        assert_eq!(repair_default("ماهِی پیر و آّب و ِپهن و َدم"), "ماهیِ پیر و آب و پِهن و دَم");
        assert_eq!(
            repair_default("کّلی و پِر و ابوالُحسن و پرَپر و چرَخش"),
            "کلّی و پرِ و ابوالحُسْن و پَرپَر و چرخَش"
        );
        assert_eq!(repair_default("بچه ات و همه اش و زمانه یی و گنده گنده یی"), "بچه‌ات و همه‌اش و زمانه‌یی و گنده گنده‌یی");
        assert_eq!(repair_default("زیر سنگی گرفت خوابید.نصف شب بیدار شد."), "زیر سنگی گرفت خوابید. نصف شب بیدار شد.");
        assert_eq!(repair_default("دره راپر کرده بود و عطرعلف‌های کوهی"), "دره را پر کرده بود و عطر علف‌های کوهی");
        assert_eq!(repair_default("ازدنیا گردی"), "از دنیا گردی");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn right_to_left_letters_are_the_ones_of_the_pattern() {
        let r = crate::pyre::rx("[\u{590}-\u{8ff}\u{fb1d}-\u{fdff}\u{fe70}-\u{feff}]");
        for c in '\0'..=char::MAX {
            assert_eq!(super::rtl_char(c), r.is_match(c.encode_utf8(&mut [0; 4])).unwrap(), "{c:?}");
        }
        assert_eq!(super::rtl_count("a کتاب 1"), 4);
    }

    #[test]
    fn a_web_address_stamp_is_no_page_text_and_no_language() {
        let stamp = vec!["www.iran-archive.com".to_string()];
        assert!(super::address_stamp(&stamp));
        assert!(!super::address_stamp(&["متن کتاب www.iran-archive.com".to_string()]));
        assert_eq!(super::detect_language(&vec![stamp; 8]), "fa");
    }

    #[test]
    fn a_full_stop_and_a_cut_word_go_back_to_their_place() {
        assert_eq!(mend_cut_letters("نه، اصلا.\u{064b} رفت"), "نه، اصلاً. رفت");
        assert_eq!(mend_misprints("از همان راه‌ی که گاه‌ی خانه‌ی ما".into()), "از همان راهی که گاهی خانه‌ی ما");
        assert_eq!(mend_misprints("سر برن می‌داشت".into()), "سر برنمی‌داشت");
        assert_eq!(mend_misprints("گفت: دگم شو برو.".into()), "گفت: د گم شو برو.");
        assert_eq!(mend_misprints("زنش گفت: چرا و استادی؟".into()), "زنش گفت: چرا واستادی؟");
        assert_eq!(mend_misprints("پرس‌و جو کرد".into()), "پرس‌وجو کرد");
        assert_eq!(mend_misprints("همه‌شان رامِی خواره".into()), "همه‌شان را می‌خواره");
        assert_eq!(mend_misprints("پرس و جو کرد".into()), "پرس و جو کرد");
        assert_eq!(mend_misprints("در کار هنری اش از اشتباه قبلی ام".into()), "در کار هنری\u{200c}اش از اشتباه قبلی\u{200c}ام");
        assert_eq!(mend_misprints("روز سی ام، دستی اشک او را پاک کرد".into()), "روز سی ام، دستی اشک او را پاک کرد");
    }

    #[test]
    fn azerbaijani_is_detected_without_touching_persian_books() {
        let azb = vec![vec!["بیر گؤزل قارا بالیق چوخ یاخشی اؤز یولونو گئدیر، دئدی منیم سؤزوم بئله دئییل، بیزیم ائوده هئچ کیم یوخدور.".to_string()]];
        let az = vec![vec!["Balaca qara balıq çox yaxşı öz yolunu gedir və deyir ki, bu mənim üçün daha gözəl bir yoldur, amma heç kim deyil.".to_string()]];
        let fa_with_azeri = vec![vec!["در این قصه مادر به پسرش گفت که این راه بسیار دور است و باید از آن بگذری. آی قیز گؤزل سؤز دئدی، اما پسرک به راه خود ادامه داد و از رودخانه گذشت.".to_string()]];
        assert_eq!(super::detect_language(&azb), "azb");
        assert_eq!(super::nllb_code("azb"), "azb_Arab");
        assert_eq!(super::detect_language(&az), "az");
        assert_eq!(super::nllb_code("az"), "azj_Latn");
        assert_eq!(super::detect_language(&fa_with_azeri), "fa");
    }

    #[test]
    fn stray_marks_are_mended_only_where_they_recur() {
        let broken = vec![vec!["او می:زیست و نمی:دانست؛ چهره:ی او، ادامه:ی کار و خانه:ها. می:کرد".to_string()]];
        assert_eq!(super::mend_stray_marks(broken)[0][0], "او می\u{200c}زیست و نمی\u{200c}دانست؛ چهره\u{200c}ی او، ادامه\u{200c}ی کار و خانه\u{200c}ها. می\u{200c}کرد");
        let once = vec![vec!["گفت می:روم و س?رمایه".to_string()]];
        assert_eq!(super::mend_stray_marks(once.clone()), once);
        let stretched = vec![vec!["س?رمایه ب??ه م??ی ".repeat(4)]];
        assert_eq!(super::mend_stray_marks(stretched)[0][0], "سرمایه به می ".repeat(4));
    }

    #[test]
    fn loose_letters_are_told_from_typed_persian() {
        let typed = vec!["حافظه ی جمعی ما و نسل آینده، ص ۱۲ و م. ۱۹۷۹ را به یاد دارد که هیچ گاه فراموش نشود. ".repeat(4)];
        let broken = vec!["داد ا ن ر د و ده ا ق درم ا ر ز ن داد ا د ک ا ز ". repeat(4)];
        assert!(!super::loose_letters(&typed));
        assert!(super::loose_letters(&broken));
        assert!(super::address_stamp(&["Scanned with CamScanner".into()]));
        assert!(super::address_stamp(&["Reza.Golshan.com \u{fffc} www.KetabFarsi.com".into()]));
        assert!(super::address_stamp(&["\u{fffc} \u{fffc}".into()]));
        assert!(!super::address_stamp(&["Scanned with CamScanner و متن واقعی کتاب".into()]));
    }

    use super::*;

    #[test]
    fn cut_letters_go_back_to_their_word() {
        for (bad, good) in [
            ("بازرگان‌ی و تنهای‌ی", "بازرگانی و تنهایی"), ("دهن پُ‌رکن", "دهن پُرکن"), ("م‌رگز ن‌شان سرخرم‌ن", "مرگز نشان سرخرمن"),
            ("آبهѧا و شمسѧی)", "آبها و شمسی)"), ("کاملاً‌متقابل", "کاملاً متقابل"), ("خواه‌ید خواند", "خواهید خواند"),
            ("بار آمده بودند(.ص ۱۰)", "بار آمده بودند. (ص ۱۰)"), ("(درس خوانده شود(.آیین نامه", "(درس خوانده شود). آیین نامه"),
            ("تاریخ: ۱۳۸۴۱۳۸۴", "تاریخ: ۱۳۸۴"), ("معلون نیست", "معلوم نیست"), ("خون به‌ای یک", "خون‌بهای یک"), ("دو شاه‌ی", "دو شاهی"), ("و خرف هم نمی‌زد", "و حرف هم نمی‌زد"),
            ("منصفا ً هیچ است", "منصفاً هیچ است"), ("ًنمی‌دانم دیگر", "نمی‌دانم دیگر"), ("فًراوان", "فراوان"), ("پولها ًو کله قند", "پولها و کله قند"), ("خواهید ًبزنید", "خواهید بزنید"),
            ("ننه بررگ گفت", "ننه بزرگ گفت"), ("اتاقکمرطوب و تاریکی", "اتاقک مرطوب و تاریکی"), ("مسی حوار است", "مسیح‌وار است"), ("اکر می خواهیم", "اگر می خواهیم"),
        ] {
            assert_eq!(mend_cut_letters(bad), good);
        }
        for same in ["بسم‌اللّٰه‌گویان", "خانه‌ی ما", "گفت‌و گو", "گفت‌وگو", "می‌روم", "کتاب‌ها", "بچه‌ام", "و‌تر", "ماهیِ بزرگ", "الف) ب", "سال ۱۳۱۳", "کاملاً", "نسبتًا خوب", "اصلاً نه"] {
            assert_eq!(mend_cut_letters(same), same);
        }
        for same in ["بز حاجی مهدی آقا گر شد", "این گوشت\u{200c}های گاو گر", "دچار گری شده", "همه جا تر و تمیز است", "خانه را تر و تمیز کرد", "ای وای های!", "دید جا تر است"] {
            assert_eq!(repair(same, false, true), same);
        }
        assert_eq!(repair("بزرگ تر و کتاب ها", false, true), "بزرگ\u{200c}تر و کتاب\u{200c}ها");
        // (the page reader calls repair itself)
        assert_eq!(repair("بازرگان\u{200c}ی بودند(.ص ۱۰) و آبهѧا", false, true), repair("بازرگانی بودند. (ص ۱۰) و آبها", false, true));
        // a misprint that is only whole once its half-spaces are
        assert_eq!(repair("عده\u{200c}ای از دپیلمه\u{200c}های بیکار", false, true), "عده\u{200c}ای از دیپلمه\u{200c}های بیکار");
        // three dots stay three, on their own side of a bracket; a table of contents' dotted line is one stop
        assert_eq!(repair("شناخت جهان و . . . نموداری از ذهن اوست", false, true), "شناخت جهان و... نموداری از ذهن اوست");
        assert_eq!(repair("آقای(...اسم و شهرت من) با مقدمه", false, true), "آقای... (اسم و شهرت من) با مقدمه");
        assert_eq!(repair("مؤخره ............... ۹۹", false, true), "مؤخره. ۹۹");
        assert_eq!(repair("(بالای آن نشانش(. ضمناً بد نیست", false, true), "(بالای آن نشانش). ضمناً بد نیست");
        // misprints of the later editions, put right once and only once
        assert_eq!(repair(&repair("یک کارد (ابزار:) وقتی در گنجه است", false, true), false, true), "یک کارد (ابزار) تا وقتی در گنجه است");
        assert_eq!(repair("آب چاه کمی شور و گر است و برآن\u{200c}ها", false, true), "آب چاه کمی شور و گس است و بر آن\u{200c}ها");
        assert_eq!(repair("ریخت جلو گاوش(.ص ۷۰) مشدی", false, true), "ریخت جلو گاوش. (ص ۷۰) مشدی");
        assert_eq!(repair("یافته بود(.ص ۴۱ امیر", false, true), "یافته بود. (ص ۴۱ امیر");
        assert_eq!(repair("حسنی (پسر ننه خانوم) می\u{200c}کشد رو خودش", false, true), "حسنی (پسر ننه خانوم) را می\u{200c}کشد رو خودش");
        assert_eq!(repair("گذشته را مسلم دان\u{200c}سته بود", false, true), "گذشته را مسلم دانسته بود");
        // the next word glued to the mark before it
        assert_eq!(repair("پادشاه گفت:اگر دخترم را خوب کنی،هر چه بخواهی می\u{200c}دهم", false, true), "پادشاه گفت: اگر دخترم را خوب کنی، هر چه بخواهی می\u{200c}دهم");
        assert_eq!(repair("را «دوه دیشی»(یک نوع خار) نامید؟بله (:بهار) گفت", false, true), "را «دوه دیشی» (یک نوع خار) نامید؟ بله (:بهار) گفت");
        // signs and letters that a PDF's font leaves inside words
        for (printed, meant) in [
            ("این جامع;;ه و خ**انواده\u{200c}های ما", "این جامعه و خانواده\u{200c}های ما"), ("ب=ه او نم&ی گوید", "به او نمی\u{200c}گوید"), ("مباد?له با هم فرGق دارد", "مبادله با هم فرق دارد"),
            ("گفت;و رفت", "گفت;و رفت"), ("مارکس*می\u{200c}گوید", "مارکس*می\u{200c}گوید"), ("الف=ب", "الف=ب"), ("کتاب?مدرسه", "کتاب?مدرسه"),
            ("دقیقاا و صرفاا همین است", "دقیقاً و صرفاً همین است"), ("خداا، باباا آمد", "خداا، باباا آمد"), ("کتاب رِا به مردِم داد", "کتاب را به مردم داد"), ("کتابِ خوبِ او", "کتابِ خوبِ او"),
            ("ارزش اخلقی و اجتعی", "ارزش اخلاقی و اجتماعی"), ("این مو سسات بزرگ", "این مؤسسات بزرگ"),
        ] {
            assert_eq!(repair(printed, false, true), meant);
        }
        let words = crate::vocab::farsi_words();
        for (from, _) in TYPING_ERRORS {
            let rare = crate::vocab::word_costs().get(*from).is_some_and(|w| w.cost >= 15.0);
            assert!(!words.contains(*from) || rare, "«{from}» is a word");
            // (each line of the list is a pattern: it must be one, and find its misprint)
            assert_ne!(mend_misprints(from.to_string()), *from, "«{from}» is not put right");
        }
    }

    #[test]
    fn a_lone_yeh_goes_to_the_word_before() {
        assert_eq!(lone_yeh_to_its_word("گفت قصه ي من و دوست تازه ی من"), "گفت قصه\u{200c}ی من و دوست تازه\u{200c}ی من");
        assert_eq!(lone_yeh_to_its_word("به یمن رفت"), "به یمن رفت");
        assert_eq!(lone_yeh_to_its_word("\u{fed7}\u{febc}\u{feea} \u{64a} \u{fee3}\u{fee6}"), "\u{fed7}\u{febc}\u{feea}\u{200c}ی \u{fee3}\u{fee6}");
    }

    #[test]
    fn a_typists_contact_lines_are_not_read() {
        for t in ["آدرس اینترنتی کتابخانه: آدرس پستی: XX, UK۳ N۱BM IWSN, London WC", "ایمل:", "آدرس اینترنتی کتابخانه:", "ایمیل: ", "آدرس پستی: XX, UK۳ N۱BM Kargar, London WC"] {
            assert!(is_contact_line(t), "{t}");
        }
        for t in ["بازنویس: یاشار آذری", "آدرس خانه‌ی او را پرسید.", "منبع: انتشارات روزبهان", "ایمل گفت: نه."] {
            assert!(!is_contact_line(t), "{t}");
        }
        let mut paras: Vec<String> = ["متن", "ایمل:", "پایان"].iter().map(|s| s.to_string()).collect();
        let mut boxes = vec![vec![[0.0; 5]], vec![[1.0; 5]], vec![[2.0; 5]]];
        drop_contact_lines(&mut paras, &mut boxes);
        assert_eq!(paras, ["متن", "پایان"]);
        assert_eq!(boxes, vec![vec![[0.0; 5]], vec![[2.0; 5]]]);
    }

    #[test]
    fn a_heading_printed_twice_is_read_once() {
        let it = |s: &str, x: f64, top: f64| LayoutItem { s: s.into(), x0: x, top, x1: x + 30.0, bot: top + 16.0, size: 16.0, rtl: true };
        let mut page = vec![it("جهان", 283.6, 134.8), it("شناخت", 315.6, 134.8), it("جهان", 283.0, 134.1), it("شناخت", 314.9, 134.1),
            // the same word again on the next line is text, not a shadow
            it("جهان", 283.6, 160.0)];
        drop_overprints(&mut page);
        assert_eq!(page.iter().map(|i| i.s.as_str()).collect::<Vec<_>>(), ["جهان", "شناخت", "جهان"]);
    }

    fn line(text: &str, top: f64) -> LLine {
        let items = [LayoutItem { s: text.to_string(), x0: 50.0, top, x1: 350.0, bot: top + 12.0, size: 12.0, rtl: true }];
        layout_lines(&items, 600.0).remove(0)
    }

    #[test]
    fn a_stamp_over_a_scanned_page_is_not_its_text() {
        let line = |s: &str, top: f64| LayoutItem { s: s.into(), x0: 494.0, top, x1: 594.0, bot: top + 6.5, size: 6.5, rtl: false };
        let stamp = [line("Bill Bland Internet Archive", 6.0), line("www.marxists.org", 13.0), line("Transcribed/formatted", 19.5), line("by The American Party of Labor, 2022, and others", 26.0)];
        let paras = vec!["Bill Bland Internet Archive".to_string()];
        assert!(hybrid_page_needs_ocr(&stamp, 850.0, &paras));
        let mut page = stamp.to_vec();
        page.push(line("A short caption in the middle of the page, under its picture.", 400.0));
        assert!(!hybrid_page_needs_ocr(&page, 850.0, &paras));
    }

    #[test]
    fn overlapping_lines_do_not_stop_the_reader() {
        // scattered pieces of very different sizes, as a bad OCR layer over a scan leaves them
        let mut seed = 7u64;
        let mut next = |n: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) % n) as f64
        };
        for _ in 0..60 {
            let items: Vec<LayoutItem> = (0..80)
                .map(|_| {
                    let (x, y, size) = (next(500), 50.0 + next(300), 4.0 + next(60));
                    LayoutItem { s: "x.".into(), x0: x, top: y, x1: x + 8.0, bot: y + size, size, rtl: false }
                })
                .collect();
            layout_lines(&items, 800.0);
        }
        let mut v = vec![3, 1, 2, 1];
        sort_leniently(&mut v, |a, b| a.cmp(b));
        assert_eq!(v, [1, 1, 2, 3]);
    }

    #[test]
    fn half_space_comes_back_from_the_letter_shapes() {
        // «بچه‌ها»: the first heh is drawn as an end, the second as a beginning
        let w = half_spaces_from_shapes("\u{fe91}\u{fa7c}\u{feea}\u{feeb}\u{fe8e}".replace('\u{fa7c}', "\u{fb7d}").as_str(), true);
        assert_eq!(w.matches('\u{200c}').count(), 1);
        // «دده‌اش» in plain letters: only on a page whose font draws the joined letters
        assert_eq!(half_spaces_from_shapes("ددهاش", true), "دده\u{200c}اش");
        assert_eq!(half_spaces_from_shapes("ددهاش", false), "ددهاش");
        // «شده‌است» as the PDF has it, against «شد» with nothing to mark
        assert_eq!(nfkc(&half_spaces_from_shapes("\u{feb7}\u{feaa}\u{0647}\u{0627}\u{feb3}\u{fe96}", true)), "شده\u{200c}است");
        assert_eq!(nfkc(&half_spaces_from_shapes("\u{feb7}\u{feaa}", true)), "شد");
        // «خستگی» with an end form of «گ» inside it: a font's slip, the word is whole
        assert_eq!(nfkc(&half_spaces_from_shapes("\u{fea7}\u{feb4}\u{fe98}\u{fb93}\u{06cc}", true)), "خستگی");
    }

    #[test]
    fn a_plain_letter_at_a_word_end_does_not_hide_the_drawn_ones() {
        let item = |s: &str| LayoutItem { s: s.into(), x0: 50.0, top: 100.0, x1: 90.0, bot: 112.0, size: 12.0, rtl: true };
        // «آن» ends in a plain, isolated «ن»; «شد» is drawn: the page's plain letters are isolated ones
        let page: Vec<LayoutItem> = (0..12).flat_map(|_| [item("\u{fe81}ن"), item("\u{feb7}\u{feaa}")]).collect();
        assert!(plain_is_isolated(&page));
        // a page in plain letters says nothing about shapes
        assert!(!plain_is_isolated(&[item("کتاب خوبی است")]));
    }

    #[test]
    fn a_page_cited_in_brackets_keeps_its_order() {
        let cite = |s: &str| layout_lines(&[LayoutItem { s: s.into(), x0: 50.0, top: 100.0, x1: 90.0, bot: 112.0, size: 12.0, rtl: false }], 600.0).remove(0).text;
        assert_eq!(cite("۱۸۹ ص"), "ص ۱۸۹");
        assert_eq!(cite("۱۸۹"), "۱۸۹");
    }

    #[test]
    fn a_short_book_with_swapped_quotes_is_turned_round() {
        let mut wrong = vec![vec!["اسم »آدی« و زنش".to_string()]];
        turn_book_quotes(&mut wrong);
        assert_eq!(wrong[0][0], "اسم «آدی» و زنش");
        let mut good = vec![vec!["اسم «آدی» و زنش".to_string()]];
        turn_book_quotes(&mut good);
        assert_eq!(good[0][0], "اسم «آدی» و زنش");
    }

    #[test]
    fn the_story_goes_on_after_a_line_of_stars() {
        let mut lines: Vec<LLine> = [("پدر رفت و مادر ماند.", 100.0), ("بچه‌ها خوابیدند.", 120.0), ("* * *", 400.0), ("صبح شد و همه بیدار شدند.", 430.0), ("آفتاب زده بود.", 450.0)]
            .iter().map(|(t, y)| line(t, *y)).collect();
        drop_footnote_lines(&mut lines, 600.0);
        assert_eq!(lines.len(), 4);
        assert!(lines[3].text.contains("آفتاب"));
        assert!(is_ornament_line("✵✵✵") && !is_ornament_line("* پانویس"));
    }

    #[test]
    fn numbered_points_at_the_foot_of_a_page_are_read() {
        // paragraphs set well apart, the second half of the page a numbered list: nothing above cites the numbers
        let mut lines: Vec<LLine> = [("کتاب خوبی است و خواندنی.", 100.0), ("اما باید چند نکته گفت:", 118.0), ("۱- نخست این که فهرست ندارد.", 380.0),
            ("و این کار را سخت می‌کند.", 398.0), ("۲- دوم این که چاپ آن بد است.", 440.0)].iter().map(|(t, y)| line(t, *y)).collect();
        assert!(drop_footnote_lines(&mut lines, 600.0).is_empty());
        assert_eq!(lines.len(), 5);
    }

    #[test]
    fn a_numbered_note_the_text_cites_is_not_read() {
        for cited in ["این واژه۱ را بعضی نمی‌دانند.", "این واژه (۱) را بعضی نمی‌دانند.", "این واژه ۱ را بعضی نمی‌دانند."] {
            let mut lines: Vec<LLine> = [("کتاب خوبی است و خواندنی.", 100.0), (cited, 118.0), ("۱- واژه‌ای ترکی است.", 400.0)].iter().map(|(t, y)| line(t, *y)).collect();
            assert_eq!(drop_footnote_lines(&mut lines, 600.0), vec![1], "{cited}");
            assert_eq!(lines.len(), 2, "{cited}");
        }
        // the same with a raised number, which is not in the line's text by then; and a starred note needs no number
        let item = |s: &str, x0: f64, x1: f64, top: f64, size: f64| LayoutItem { s: s.into(), x0, top, x1, bot: top + size, size, rtl: true };
        let mut lines = layout_lines(&[item("کتاب خوبی است و خواندنی.", 50.0, 350.0, 100.0, 12.0), item("بعضی نمی‌دانند این واژه", 62.0, 350.0, 118.0, 12.0),
            item("۱", 56.0, 61.0, 116.0, 8.0), item("۱- واژه‌ای ترکی است.", 50.0, 350.0, 400.0, 12.0)], 600.0);
        assert_eq!(lines.len(), 3);
        assert!(!lines[1].text.contains('۱'));
        drop_footnote_lines(&mut lines, 600.0);
        assert_eq!(lines.len(), 2);
        let mut starred: Vec<LLine> = [("کتاب خوبی است و خواندنی.", 100.0), ("اما باید چند نکته گفت:", 118.0), ("* قلیچ: شمشیر", 400.0)].iter().map(|(t, y)| line(t, *y)).collect();
        drop_footnote_lines(&mut starred, 600.0);
        assert_eq!(starred.len(), 2);
    }

    #[test]
    fn a_drawn_line_is_a_footnote_line_only_with_a_note_under_it() {
        let after = |under: &str| {
            let mut lines: Vec<LLine> = [("کتاب خوبی است و خواندنی.", 100.0), ("اما باید چند چیز گفت.", 118.0), ("_____", 380.0), (under, 400.0)].iter().map(|(t, y)| line(t, *y)).collect();
            drop_footnote_lines(&mut lines, 600.0);
            lines.len()
        };
        assert_eq!(after("فصل تازه‌ای از قصه آغاز شد."), 3);
        assert_eq!(after("* نگاه کنید به کتاب."), 2);
        assert_eq!(after("۱) تاریخ مشروطه، ص ۵."), 2);
    }

    #[test]
    fn words_that_only_look_like_note_marks_are_read() {
        let after = |foot: &str| {
            let mut lines: Vec<LLine> = [("کتاب خوبی است و خواندنی.", 100.0), ("اما باید چند چیز گفت.", 118.0), (foot, 400.0)].iter().map(|(t, y)| line(t, *y)).collect();
            drop_footnote_lines(&mut lines, 600.0);
            lines.len()
        };
        for said in ["همان طور که گفتم کار آسان نیست.", "همانجا نشست و گریه کرد.", "نکته‌ی دیگر این است.", "رک و راست بگویم.", "ـ مادر، کجایی؟", "همان صمد است."] {
            assert_eq!(after(said), 3, "{said}");
        }
        for note in ["همان، ص ۱۲.", "همانجا، ص ۴.", "همان ص ۱۲", "ر.ک. تاریخ مشروطه، ص ۵.", "نک به همان کتاب.", "ـ م.", "* نگاه کنید به کتاب."] {
            assert_eq!(after(note), 2, "{note}");
        }
    }

    #[test]
    fn a_storytellers_repetition_is_kept() {
        assert_eq!(drop_repeated_phrase("رفت و رفت و رسید به کوه"), "رفت و رفت و رسید به کوه");
    }

    #[test]
    fn plural_with_is_and_perfect_tense_are_told_apart() {
        let r = |s: &str| repair(s, false, false);
        assert_eq!(r("مال آن وقتهاست"), "مال آن وقت\u{200c}هاست");
        assert_eq!(r("او گفتهاست"), "او گفته\u{200c}است");
    }
}

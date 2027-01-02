//! Persian PDFs whose text layer does not hold real Persian letters, mended before lines are made of the pieces:
//! an old font with its own letter codes in mirror order, alefs kept as Hebrew ones, every letter kept twice, and
//! stretching signs kept as digits. A page whose letters nothing explains is left to the OCR.
use crate::pyre::{nfkc, split_ws};
use crate::text::LayoutItem;
use crate::vocab::{cmu, in_vocab};
use std::collections::HashMap;

/// The old font's codes (as pdf.js gives them) and what is drawn for each. Found by setting a printed page beside its
/// codes, and checked over 36 books: 99 of 100 words are real Persian words. The backtick is the stretching sign; «J»
/// alone is a tanvin set above the line.
const OLD_FONT: &[(char, &str)] = &[
    ('£', "ا"), ('Z', "ا"), ('ı', "اً"), ('Ù', "اً"), ('Å', "اً"), ('\u{f8ff}', "أ"), ('Ì', "ه\u{0654}"), ('\u{7f}', "…"), ('Ñ', "…"), ('Ú', "آ"), ('Û', "آ"), ('∆', "أ"), ('~', "أ"), ('Y', "ء"), ('°', "ئ"), ('…', "ئ"), ('¢', "ئ"),
    ('À', "ئ"), ('Ë', "ئ"), ('»', "ؤ"), ('Ä', "ؤ"), ('Ö', "ب"), ('§', "ب"), ('Ã', "ب"), ('ß', "پ"), ('à', "پ"), ('œ', "پ"), ('^', "پ"), ('•', "ت"), ('Õ', "ت"),
    ('Ü', "ت"), ('\\', "ت"), ('á', "ث"), ('¶', "ث"), ('Œ', "ث"), ('â', "ج"), ('®', "ج"), ('_', "ج"), ('å', "چ"), ('´', "چ"), ('”', "چ"), ('c', "چ"),
    ('©', "ح"), ('ä', "ح"), ('a', "ح"), ('—', "ح"), ('ã', "خ"), ('™', "خ"), ('“', "خ"), ('b', "خ"), ('d', "د"), ('¨', "د"), ('e', "ذ"), ('≠', "ذ"),
    ('Æ', "ر"), ('f', "ر"), ('g', "ز"), ('Ø', "ز"), ('∞', "ژ"), ('h', "ژ"), ('ç', "س"), ('±', "س"), ('i', "س"), ('‘', "س"), ('é', "ش"), ('≤', "ش"),
    ('j', "ش"), ('’', "ش"), ('è', "ص"), ('÷', "ص"), ('≥', "ص"), ('k', "ص"), ('ê', "ض"), ('¥', "ض"), ('l', "ض"), ('◊', "ض"), ('µ', "ط"), ('ë', "ط"),
    ('ÿ', "ط"), ('m', "ط"), ('∂', "ظ"), ('í', "ظ"), ('n', "ظ"), ('Ÿ', "ظ"), ('o', "ع"), ('∑', "ع"), ('⁄', "ع"), ('ì', "ع"), ('î', "غ"), ('∏', "غ"),
    ('p', "غ"), ('¤', "غ"), ('ï', "ف"), ('π', "ف"), ('q', "ف"), ('‹', "ف"), ('∫', "ق"), ('ñ', "ق"), ('r', "ق"), ('›', "ق"), ('ò', "ک"), ('ﬂ', "ک"),
    ('º', "ک"), ('t', "ک"), ('‡', "گ"), ('\u{2126}', "گ"), ('\u{03a9}', "گ"), ('ô', "گ"), ('u', "گ"), ('ö', "ل"), ('æ', "ل"), ('v', "ل"), ('·', "ل"), ('Î', "لا"), ('Í', "لا"),
    ('˚', "لم"), ('˙', "لی"), ('˘', "لی"), ('õ', "م"), ('ø', "م"), ('‚', "م"), ('w', "م"), ('¸', "م"), ('ú', "ن"), ('„', "ن"), ('¿', "ن"), ('x', "ن"),
    ('z', "و"), ('¬', "و"), ('‰', "ه"), ('¡', "ه"), ('y', "ه"), ('ù', "ه"), ('Ç', "ه\u{0654}"), ('È', "ه\u{0654}"), ('û', "ی"), ('≈', "ی"), ('Á', "ی"), ('}', "ی"),
    (',', "،"), ('/', "."), (';', "؛"), ('E', "؟"), ('?', "؟"), ('A', "«"), ('@', "»"), ('(', ")"), (')', "("), ('C', "["), ('B', "]"), ('É', "…"), ('&', "/"),
    (':', ":"), ('!', "!"), ('.', "."), ('-', "-"), ('–', "–"), ('*', "*"), ('"', "\""), ('\'', "'"), ('[', "ب"), (']', "ن"), ('+', "+"), ('=', "="), ('%', "%"), ('#', "#"), ('|', "ی"), ('`', ""),
];

fn table() -> &'static HashMap<char, &'static str> {
    static T: std::sync::OnceLock<HashMap<char, &'static str>> = std::sync::OnceLock::new();
    T.get_or_init(|| OLD_FONT.iter().copied().collect())
}

/// Whether the book is set in the old font: its commonest codes make up most of the text
fn is_old_font(pages: &[Vec<LayoutItem>]) -> bool {
    let (mut all, mut common, mut re, mut ye) = (0usize, 0usize, 0usize, 0usize);
    for c in pages.iter().flatten().flat_map(|i| i.s.chars()).filter(|c| !c.is_whitespace() && *c != '`') {
        all += 1;
        common += "£ZdÆfõ≈Öúû‰¬".contains(c) as usize;
        re += (c == 'Æ') as usize;
        ye += (c == '≈') as usize;
    }
    all > 150 && common * 5 > all * 2 && re * 60 > all && ye * 80 > all
}

/// One piece of the old font's text in reading order and real letters. Its numbers are the only parts not in mirror order.
fn decode_old(s: &str) -> Option<String> {
    let t = table();
    let mut out = String::new();
    let back: Vec<char> = s.chars().rev().collect();
    let mut k = 0;
    while k < back.len() {
        let c = back[k];
        if c.is_ascii_digit() {
            let mut e = k + 1;
            while e < back.len() && (back[e].is_ascii_digit() || (matches!(back[e], '&' | '.' | '-') && back.get(e + 1).is_some_and(|d| d.is_ascii_digit()))) {
                e += 1;
            }
            out.extend(back[k..e].iter().rev().map(|d| if *d == '&' { '/' } else { *d }));
            k = e;
            continue;
        }
        if c.is_whitespace() {
            out.push(c);
        } else {
            out.push_str(t.get(&c)?);
        }
        k += 1;
    }
    Some(out)
}

fn plain_word(w: &str) -> String {
    w.chars().filter(|c| c.is_alphabetic()).collect()
}

fn decode_old_font(pages: &mut [Vec<LayoutItem>]) -> bool {
    if !is_old_font(pages) {
        return false;
    }
    for page in pages.iter_mut() {
        page.retain(|i| i.s.trim() != "J");
        for i in page.iter_mut() {
            let s = i.s.trim();
            if s.is_empty() || s.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let Some(d) = decode_old(&i.s) else { continue };
            // A name in Latin letters is set in another font, in its own order («Wien, 1918»)
            if s.is_ascii() && !s.contains('`') {
                let words: Vec<String> = split_ws(&d).iter().map(|w| plain_word(w)).filter(|w| w.chars().count() > 1).collect();
                let real = words.iter().filter(|w| in_vocab(w)).count();
                let english = split_ws(s).iter().map(|w| plain_word(w).to_lowercase()).filter(|w| w.len() > 2).any(|w| cmu().contains_key(&w));
                if real * 2 < words.len() || (english && real < words.len()) {
                    continue;
                }
            }
            i.s = d;
            i.rtl = true;
        }
    }
    true
}

fn arabic(c: char) -> bool {
    ('\u{0600}'..='\u{06ff}').contains(&c) || ('\u{fb50}'..='\u{fdff}').contains(&c) || ('\u{fe70}'..='\u{fefc}').contains(&c)
}

/// The letter itself, whatever its form: both kinds of yeh, kaf and heh are one letter here
fn base(c: char) -> Option<char> {
    if !arabic(c) {
        return None;
    }
    let n = nfkc(&c.to_string());
    let mut it = n.chars();
    let b = it.next()?;
    if it.next().is_some() {
        return None;
    }
    Some(match b { 'ي' | 'ى' => 'ی', 'ك' => 'ک', '\u{06be}' | '\u{06c1}' | '\u{06d5}' => 'ه', '٬' => '،', b => b })
}

/// «دﺩرﺭ» is «در»: the font's table names each letter's two codes, and the PDF gives both. A code that comes again starts
/// the next letter, so a real double letter stays.
fn single_letters(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut group: Vec<char> = Vec::new();
    for c in s.chars() {
        let b = base(c);
        let same = b.is_some() && group.first().is_some_and(|g| base(*g) == b) && !group.contains(&c) && (group.len() > 1 || doubles(group[0], c));
        if same {
            group.push(c);
            continue;
        }
        group.clear();
        if b.is_some() {
            group.push(c);
        }
        out.push(c);
    }
    out
}

/// Two codes one after the other for one drawn letter: a plain letter and its form, or a Persian and an Arabic yeh alike
fn doubles(a: char, b: char) -> bool {
    let plain = |c: char| ('\u{0600}'..='\u{06ff}').contains(&c);
    let twin_heh = ('\u{fba9}'..='\u{fbad}').contains(&a);
    a != b && base(a).is_some() && base(a) == base(b) && (plain(a) || twin_heh || (('\u{fbfc}'..='\u{fbff}').contains(&a) && ('\u{fef1}'..='\u{fef4}').contains(&b)))
}

fn mend_doubled(pages: &mut [Vec<LayoutItem>]) {
    let (mut pairs, mut letters) = (0usize, 0usize);
    for i in pages.iter().flatten() {
        let cs: Vec<char> = i.s.chars().collect();
        letters += cs.iter().filter(|c| arabic(**c)).count();
        pairs += cs.windows(2).filter(|w| doubles(w[0], w[1])).count();
    }
    if letters < 100 || pairs * 8 < letters {
        return;
    }
    for i in pages.iter_mut().flatten() {
        i.s = single_letters(&i.s);
    }
}

/// The first forms of the letters that join the next one (each one's middle form follows it)
const CONNECTING: &[u32] = &[
    0xfb58, 0xfb7c, 0xfb90, 0xfb94, 0xfbac, 0xfbfe, 0xfe8b, 0xfe91, 0xfe97, 0xfe9b, 0xfe9f, 0xfea3, 0xfea7, 0xfeb3, 0xfeb7, 0xfebb, 0xfebf, 0xfec3, 0xfec7, 0xfecb,
    0xfecf, 0xfed3, 0xfed7, 0xfedb, 0xfedf, 0xfee3, 0xfee7, 0xfeeb, 0xfef3,
];

/// The lone forms, which nothing joins from before
const FRESH: &[u32] = &[
    0xfb56, 0xfb7a, 0xfb8a, 0xfb8e, 0xfb92, 0xfba4, 0xfba6, 0xfbaa, 0xfbfc, 0xfe80, 0xfe81, 0xfe83, 0xfe85, 0xfe87, 0xfe89, 0xfe8d, 0xfe8f, 0xfe93, 0xfe95, 0xfe99, 0xfe9d, 0xfea1,
    0xfea5, 0xfea9, 0xfeab, 0xfead, 0xfeaf, 0xfeb1, 0xfeb5, 0xfeb9, 0xfebd, 0xfec1, 0xfec5, 0xfec9, 0xfecd, 0xfed1, 0xfed5, 0xfed9, 0xfedd, 0xfee1, 0xfee5, 0xfee9, 0xfeed, 0xfeef,
    0xfef1, 0xfef5, 0xfef7, 0xfef9, 0xfefb,
];

/// «ﻣ999ﯽ» is «می», «ﺑ;;ﻮد» is «بود»: the font's stretching sign is kept as whatever sign its table has there, once or many
/// times over, another one in each book. A sign that often stands between two letters drawn as joined is one.
fn mend_stretched(pages: &mut [Vec<LayoutItem>]) {
    let opens = |c: char| CONNECTING.contains(&(c as u32)) || CONNECTING.contains(&(c as u32).wrapping_sub(1));
    let goes_on = |c: char| ('\u{fb50}'..='\u{fefc}').contains(&c) && !FRESH.contains(&(c as u32)) && !CONNECTING.contains(&(c as u32)) && base(c).is_some_and(|b| b.is_alphabetic());
    let sign = |c: char| !arabic(c) && !c.is_whitespace() && !matches!(c, '\u{200c}' | '\u{200d}' | '\u{200e}' | '\u{200f}' | 'א' | '\u{fffd}');
    // (pieces of one sign: where each starts, ends, and what is on both sides)
    let runs = |cs: &[char]| -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut k = 0;
        while k < cs.len() {
            let mut e = k + 1;
            if sign(cs[k]) {
                while e < cs.len() && sign(cs[e]) {
                    e += 1;
                }
                if k > 0 && e < cs.len() {
                    out.push((k, e));
                }
            }
            k = e;
        }
        out
    };
    let mut tied: HashMap<char, usize> = HashMap::new();
    let mut letters = 0usize;
    for i in pages.iter().flatten() {
        let cs: Vec<char> = i.s.chars().collect();
        letters += cs.iter().filter(|c| arabic(**c)).count();
        for (k, e) in runs(&cs) {
            if opens(cs[k - 1]) && goes_on(cs[e]) {
                for (n, c) in cs[k..e].iter().enumerate() {
                    if !cs[k..k + n].contains(c) {
                        *tied.entry(*c).or_default() += 1;
                    }
                }
            }
        }
    }
    tied.retain(|_, n| *n >= 12 && *n * 400 >= letters);
    if tied.is_empty() {
        return;
    }
    for i in pages.iter_mut().flatten() {
        let cs: Vec<char> = i.s.chars().collect();
        let mut cut = vec![false; cs.len()];
        for (k, e) in runs(&cs) {
            let joined = opens(cs[k - 1]) || goes_on(cs[e]);
            if arabic(cs[k - 1]) && arabic(cs[e]) && joined && cs[k..e].iter().all(|c| tied.contains_key(c)) {
                cut[k..e].fill(true);
            }
        }
        if cut.contains(&true) {
            i.s = cs.iter().zip(&cut).filter(|(_, x)| !**x).map(|(c, _)| *c).collect();
        }
    }
}

/// The same code stands for «ا» and «لا» there («ﻣﯿאدى» is «میلادی»): a word that is none with plain alefs, or a far
/// rarer one, is read with the lam-alefs that make it a word
fn alefs_and_lam_alefs(s: &str) -> String {
    let costs = crate::vocab::word_costs();
    let cost = |w: &str| {
        let key: String = nfkc(w).chars().map(|c| match c { 'ي' | 'ى' => 'ی', 'ك' => 'ک', c => c }).collect();
        costs.get(key.as_str()).map_or(99.0, |v| v.cost)
    };
    let mut out = String::with_capacity(s.len() + 4);
    for w in s.split_inclusive(|c: char| !(arabic(c) && c.is_alphabetic() || c == 'א')) {
        let end = w.char_indices().next_back().filter(|(_, c)| !(arabic(*c) && c.is_alphabetic() || *c == 'א')).map_or(w.len(), |(k, _)| k);
        let (word, rest) = w.split_at(end);
        let n = word.chars().filter(|c| *c == 'א').count().min(5);
        let read = |mask: usize| {
            let mut k = 0;
            word.chars().fold(String::new(), |mut o, c| {
                if c == 'א' {
                    o.push_str(if k < 5 && mask >> k & 1 == 1 { "لا" } else { "ا" });
                    k += 1;
                } else {
                    o.push(c);
                }
                o
            })
        };
        let plain = read(0);
        let best = (1..1usize << n).map(|m| (cost(&read(m)) + 2.5, m)).fold((cost(&plain), 0), |a, b| if b.0 < a.0 { b } else { a });
        out.push_str(&if best.1 == 0 { plain } else { read(best.1) });
        out.push_str(rest);
    }
    out
}

/// «אﯾﺮאن» is «ایران»: some fonts' alef is named as the Hebrew one
fn mend_hebrew_alef(pages: &mut [Vec<LayoutItem>]) {
    let (mut alef, mut hebrew, mut persian) = (0usize, 0usize, 0usize);
    for c in pages.iter().flatten().flat_map(|i| i.s.chars()) {
        alef += (c == 'א') as usize;
        hebrew += ('\u{05d1}'..='\u{05ea}').contains(&c) as usize;
        persian += arabic(c) as usize;
    }
    if alef == 0 || hebrew * 4 > alef || persian < 4 * alef {
        return;
    }
    for i in pages.iter_mut().flatten() {
        if i.s.contains('א') {
            i.s = alefs_and_lam_alefs(&i.s);
            i.rtl = true;
        }
    }
}

/// «آﺎرﮔﺮ» is «کارگر»: a font whose real «آ» has its own code (ﺁ) and whose «ک» is named as the plain one
fn mend_kaf(pages: &mut [Vec<LayoutItem>]) {
    let (mut real, mut wrong) = (0usize, 0usize);
    for i in pages.iter().flatten() {
        let cs: Vec<char> = i.s.chars().collect();
        real += cs.iter().filter(|c| matches!(c, '\u{fe81}' | '\u{fe82}')).count();
        wrong += cs.windows(2).filter(|w| w[0] == 'آ' && matches!(w[1], 'ا' | '\u{fe8d}' | '\u{fe8e}')).count();
    }
    if real < 5 || wrong < 5 {
        return;
    }
    let costs = crate::vocab::word_costs();
    let cost = |w: &str| {
        let key: String = nfkc(w).chars().map(|c| match c { 'ي' | 'ى' => 'ی', 'ك' => 'ک', c => c }).collect();
        costs.get(key.as_str()).map_or(99.0, |v| v.cost)
    };
    let letter = |c: char| arabic(c) && c.is_alphabetic();
    for i in pages.iter_mut().flatten().filter(|i| i.s.contains('آ')) {
        let mut out = String::with_capacity(i.s.len());
        for w in i.s.split_inclusive(|c: char| !letter(c)) {
            let word = w.trim_end_matches(|c: char| !letter(c));
            let kaf = word.replace('آ', "ک");
            let (a, k) = (cost(word), cost(&kaf));
            let inside = word.chars().skip(1).any(|c| c == 'آ') || word.contains("آا") || word.contains("آ\u{fe8e}");
            out.push_str(if word.chars().count() > 1 && (k < a || (k == a && inside)) { &kaf } else { word });
            out.push_str(&w[word.len()..]);
        }
        i.s = out;
    }
}

pub fn mend(pages: &mut [Vec<LayoutItem>]) {
    if decode_old_font(pages) {
        return;
    }
    mend_hebrew_alef(pages);
    mend_doubled(pages);
    mend_stretched(pages);
    mend_kaf(pages);
}

/// Pages whose pieces are no words of any language («ÏÍAkjÎ¿ ÆÛÎI»): the font's letters are not named at all. Asked only
/// in a book most of whose pages are so, since a page of formulas or a list of symbols looks the same.
pub fn unreadable_pages(pages: &[Vec<LayoutItem>]) -> Vec<bool> {
    let wordlike = |t: &str| -> bool {
        let w = t.trim_matches(|c: char| !c.is_alphanumeric());
        if t.chars().any(|c| arabic(c) || c == '\u{fffd}' || ('\u{e000}'..='\u{f8ff}').contains(&c)) {
            return true;
        }
        let cs: Vec<char> = w.chars().collect();
        if cs.is_empty() || (cs.len() == 1 && cs[0].is_alphabetic()) {
            return matches!(t, "-" | "–" | "—" | "•" | "&" | "…") || "aAIOàéyeouU".contains(w) && !w.is_empty() || t.ends_with('.') && !w.is_empty();
        }
        if cs.iter().all(|c| !c.is_alphabetic()) || w.contains("://") || w.contains("www") || w.contains('@') {
            return true;
        }
        let letter = |c: &char| c.is_alphabetic() || matches!(c, '\'' | '’' | '-' | '‐' | '\u{00ad}' | '.');
        let small = cs[1..].iter().all(|c| !c.is_uppercase() || matches!(c, '-' | '’'));
        let parts = w.split(['-', '’', '\'', '.']).all(|p| p.chars().skip(1).all(|c| !c.is_uppercase()) || p.chars().all(|c| !c.is_lowercase()));
        cs.iter().all(letter) && (small || parts)
    };
    // (each page: how many pieces, and the share of them that are no word)
    let counted: Vec<(usize, f64)> = pages
        .iter()
        .map(|p| {
            let seen: Vec<bool> = p.iter().flat_map(|i| split_ws(&i.s).into_iter().map(wordlike).collect::<Vec<_>>()).collect();
            (seen.len(), if seen.is_empty() { 0.0 } else { seen.iter().filter(|g| !**g).count() as f64 / seen.len() as f64 })
        })
        .collect();
    let share: Vec<Option<f64>> = counted.iter().map(|&(len, s)| (len >= 30).then_some(s)).collect();
    let (of, n) = (share.iter().flatten().count(), share.iter().flatten().filter(|s| **s >= 0.4).count());
    // A page whose letters the PDF gives only as «unknown» (�): its font has no table of letters, and nothing can be read
    // from it but the picture
    let unknown = pages.iter().map(|p| {
        let cs = p.iter().flat_map(|i| i.s.chars()).filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation());
        let (all, bad) = cs.fold((0usize, 0usize), |(a, b), c| {
            (a + 1, b + usize::from(c == '\u{fffd}' || c.is_control() || ('\u{e000}'..='\u{f8ff}').contains(&c)))
        });
        all >= 30 && bad * 2 > all
    });
    // An isolated old-font cover/title page in an otherwise normal Persian book (e.g. «UOœ« ·b vÖb“ vF«Ë ÂuNH»):
    // tokens that glue non-ASCII Latin-1/Mac-Roman symbols to ASCII letters never occur in normal prose.
    let old_font_tokens = |p: &[LayoutItem]| -> usize {
        p.iter()
            .flat_map(|i| split_ws(&i.s))
            .filter(|t| {
                !wordlike(t)
                    && t.chars().any(|c| c.is_ascii_alphabetic())
                    && t.chars().any(|c| !c.is_ascii() && !arabic(c) && !matches!(c, '’' | '‘' | '“' | '”' | '–' | '—' | '…' | '\u{00ad}'))
            })
            .count()
    };
    // (in such a book a short page, a title page, has the same false letters: too few to weigh alone, so most of its
    // pieces must be no word)
    let bad_book = n * 2 > of;
    share
        .into_iter()
        .zip(unknown)
        .zip(counted)
        .enumerate()
        .map(|(idx, ((s, u), (len, short)))| {
            u || (len >= 6 && short >= 0.5 && old_font_tokens(&pages[idx]) >= 4)
                || (bad_book && (s.is_some_and(|s| s >= 0.25) || ((3..30).contains(&len) && short >= 0.5)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(s: &str) -> Vec<LayoutItem> {
        s.split('|').enumerate().map(|(k, w)| LayoutItem { s: w.to_string(), x0: 10.0 * k as f64, top: 10.0, x1: 10.0 * k as f64 + 9.0, bot: 20.0, size: 10.0, rtl: false }).collect()
    }

    #[test]
    fn the_title_page_of_a_book_of_false_letters_goes_to_the_ocr_too() {
        // (a Persian scan read as English: «شش مقاله درباره‌ی شناخت و تاریخ» came out so)
        let junk = "&X.rc.a oatc J o;o-:U gtoqlti\" .rK1,r;Lqe: r ;l^Ll^L;rl,tii; *il; :le{.ta d*r: , tf \"-* ;ta;l 6iy \"r\"-rl .r.,, lr.rK.l.^ ^\"Ct+ utr . srF o[Jt ts'l-r ur-l il dl,- ef I Olr<t olrao.r";
        let page = items(&junk.split(' ').collect::<Vec<_>>().join("|"));
        let title = items("4rU^|U;l,i;:|el_JU|9|\\.^e\"|Li^S|6oltl.lc");
        let english_title = items("Six|Essays|on|Knowledge|and|History");
        assert_eq!(unreadable_pages(&[title.clone(), page.clone(), page.clone(), english_title.clone()]), [true, true, true, false]);
        // (a book of real words keeps its short pages as they are)
        let good = items(&["knowledge"; 40].join("|"));
        assert_eq!(unreadable_pages(&[title, good.clone(), good]), [false, false, false]);
    }

    #[test]
    fn a_page_of_unknown_letters_goes_to_the_ocr() {
        let bad = items(&["\u{fffd}\u{fffd}\u{fffd}\u{fffd}"; 20].join("|"));
        let pua = items(&["\u{e001}\u{e002}\u{e003}\u{e004}"; 20].join("|"));
        let good = items(&["کتاب"; 20].join("|"));
        assert_eq!(unreadable_pages(&[bad, pua, good.clone()]), [true, true, false]);
        // An isolated Mac-Persian old-font title page in an otherwise normal book also goes to OCR
        let cover = items("UOœ«|·b|vÖb“|vF«Ë|ÂuNH|Èu|t|‘ö|ÈËdO|Ë|vU“|—œ|X«|·b|ماکسیم|گورکی");
        assert_eq!(unreadable_pages(&[cover, good.clone(), good]), [true, false, false]);
    }

    #[test]
    fn the_old_font_is_read_from_its_codes() {
        assert_eq!(decode_old("Æ`áZ").unwrap(), "اثر");
        assert_eq!(decode_old("}Z ‰`¶ä£`§õ È`õ£`úgZÆ`ÜA „`≈¿ö Æ`áZ").unwrap(), "اثر لنین «ترازنامه\u{0654} مباحثه ای");
        assert_eq!(decode_old("dÎ≈õ 2002&10&12").unwrap(), "2002/10/12 میلاد");
        let mut book = vec![items(&"'û¬`ã Õ`é¬`úÆ`ç „`≈≈∑Ü fd ·`æõ ›`ä x¬`õZÆ`≈à|/Õï£û f£≤•úZ ‰≈çzf fd v£ç x£øù Æ§•òZ fd z|Wien, 1918|J|1916|z|".repeat(8))];
        mend(&mut book);
        let t: Vec<&str> = book[0].iter().map(|i| i.s.as_str()).collect();
        assert!(t[0].starts_with("پیرامون حق ملل در تعیین سرنوشت خوی"), "{}", t[0]);
        assert_eq!(&t[1..5], ["و در اکتبر همان سال در روسیه انتشار یافت.", "Wien, 1918", "1916", "و"]);
    }

    #[test]
    fn doubled_letters_become_one() {
        assert_eq!(nfkc(&single_letters("دﺩرﺭ ﺑﺎرﺭهﻩ اﺍﻋﺘﺼﺎبﺏ")), "در باره اعتصاب");
        assert_eq!(nfkc(&single_letters("آﺁﻧﮫﮭﻬﺎ ﺗﻨﮫﮭﻬﺎ")).replace('\u{06be}', "ه"), "آنها تنها");
        assert_eq!(nfkc(&single_letters("ﻣﺼﻤﻤﺎﻧﻪ")), "مصممانه");
        let mut plain = vec![items(&"ﻣﺼﻤﻤﺎﻧﻪ|دد|ﻣﻠﻞ|".repeat(20))];
        mend(&mut plain);
        assert_eq!(plain[0][1].s, "دد");
    }

    #[test]
    fn stretching_signs_and_hebrew_alefs_are_mended() {
        let mut p = vec![items(&"ه999ﺮ|ﻣ999ﯽ|ﺷ999ﻮد|۹۹|1999|ﺳ9#ﺖ|".repeat(14))];
        mend(&mut p);
        assert_eq!(p[0].iter().take(5).map(|i| nfkc(&i.s)).collect::<Vec<_>>(), ["هر", "می", "شود", "۹۹", "1999"]);
        let mut p = vec![items(&"ﺑ;;ﻮرژوازی|ﺳﺖ;|ﭘﺮوﻟ;;ﺘﺎرﻳﺎ|".repeat(12))];
        mend(&mut p);
        assert_eq!(p[0].iter().take(3).map(|i| nfkc(&i.s)).collect::<Vec<_>>(), ["بورژوازی", "ست;", "پرولتاريا"]);
        let mut p = vec![items(&"آﺎرﮔﺮ|آﻪ|آن|ﻣﺎرآﺲ|ﺁورد|آﺮد،|".repeat(6))];
        mend(&mut p);
        assert_eq!(p[0].iter().take(6).map(|i| nfkc(&i.s)).collect::<Vec<_>>(), ["کارگر", "که", "آن", "مارکس", "آورد", "کرد،"]);
        let mut p = vec![items("رא|אﯾﺮאن|ﻓﻌאﻟﯿﻦ|ﺟﻨﺒﺶ|ﺗﺨﺮﯾﺐ|ﺳﺮﮐﻮﺑﯽ")];
        mend(&mut p);
        assert_eq!(nfkc(&p[0][1].s), "ایران");
        for (raw, word) in [("ﻣﯿאدى،", "میلادى،"), ("ﺑאאﺗﺮﻳﻦ", "بالاترين"), ("ﻓﻌאאن", "فعالان"), ("ﮐאא", "کالا"), ("ﺳﺮﻣאﯾﻪ", "سرمایه"), ("دورאن", "دوران")] {
            let got = nfkc(&alefs_and_lam_alefs(raw));
            assert!(got == word, "{raw}: {got}");
        }
    }

    #[test]
    fn only_letters_without_names_go_to_the_ocr() {
        let bad = items(&"B_I|OJZ¿|ÏÃBIjÈ¿|fÄÍÌö|Ë|".repeat(12));
        assert_eq!(unreadable_pages(std::slice::from_ref(&bad)), [true]);
        for good in ["Die|Geschichte|der|Müller-Lüdenscheidt|AG,|S.|12|", "The|U.S.|workers’|councils|(1936)|", "اثر|لنین|در|"] {
            assert_eq!(unreadable_pages(&[items(&good.repeat(12))]), [false], "{good}");
        }
    }
}

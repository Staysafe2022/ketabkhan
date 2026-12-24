//! The hard words of a page: old and village words with a short meaning in plain Persian (glossary.tsv), and, on a scanned page,
//! the words the reader of pictures may have got wrong.

use std::collections::HashMap;
use std::sync::LazyLock;

const LIST: &str = include_str!("glossary.tsv");

/// Word (or two words, with a space) → the word as listed and its meaning
static WORDS: LazyLock<HashMap<String, (&'static str, &'static str)>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    for line in LIST.lines().filter(|l| !l.starts_with('#')) {
        if let Some((names, meaning)) = line.split_once('\t') {
            let shown = names.split('|').next().unwrap_or(names);
            for n in names.split('|') {
                m.insert(flat(n), (shown, meaning));
            }
        }
    }
    m
});

/// A word on the page: its paragraph, and where it starts there (UTF-16 units, as the page counts)
pub struct Found {
    pub p: usize,
    pub at: usize,
    pub word: String,
    pub shown: &'static str,
    pub meaning: &'static str,
}

/// Endings joined with a half-space, and those written on to a word of four letters or more
const APART: &[&str] = &["ها", "های", "هایی", "هایش", "هایم", "هایت", "هایشان", "هایمان", "هایتان", "ای", "ی", "اش", "ام", "ات", "شان", "مان", "تان"];
const JOINED: &[&str] = &["هایشان", "هایمان", "هایتان", "هایش", "هایم", "هایت", "هایی", "های", "ها", "شان", "مان", "تان", "ش", "م", "ت", "ی"];

/// The letters alone: one «ی» and «ک», no vowel marks, nothing round it
fn flat(w: &str) -> String {
    crate::lexicon::core(w).chars().filter(|c| !('\u{064b}'..='\u{0655}').contains(c) && *c != '\u{0670}').map(|c| match c {
        'ي' | 'ى' => 'ی',
        'ك' => 'ک',
        c => c,
    }).collect::<String>().trim_matches('\u{200c}').to_string()
}

fn meaning(w: &str) -> Option<(&'static str, &'static str)> {
    if let Some(x) = WORDS.get(w) {
        return Some(*x);
    }
    if let Some((stem, end)) = w.rsplit_once('\u{200c}')
        && APART.contains(&end) && let Some(x) = WORDS.get(stem) {
        return Some(*x);
    }
    JOINED.iter().find_map(|e| {
        let stem = w.strip_suffix(e)?;
        (stem.chars().count() >= if e.starts_with("ها") { 3 } else { 4 }).then(|| WORDS.get(stem).copied()).flatten()
    })
}

/// Words of a text with their places
fn words(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let (mut at, mut start, mut from) = (0, None, 0);
    for (b, c) in text.char_indices() {
        if c.is_whitespace() {
            if let Some(s) = start.take() {
                out.push((s, &text[from..b]));
            }
        } else if start.is_none() {
            start = Some(at);
            from = b;
        }
        at += c.len_utf16();
    }
    if let Some(s) = start {
        out.push((s, &text[from..]));
    }
    out
}

/// The hard words of a page, each once, in the order they come
pub fn hard(paras: &[String]) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    for (p, text) in paras.iter().enumerate() {
        let w = words(text);
        let key: Vec<String> = w.iter().map(|x| flat(x.1)).collect();
        let mut k = 0;
        while k < w.len() {
            let pair = key.get(k + 1).and_then(|n| WORDS.get(&format!("{} {n}", key[k])).copied());
            let after = key.get(k + 1).map_or("", String::as_str);
            // «چاق و چله» is plump, and «کپه‌ی مرگ» no heap
            let other = key[k] == "چله" && k > 1 && key[k - 2] == "چاق" || key[k].starts_with("کپه") && after.starts_with("مرگ");
            if let Some((shown, meaning)) = pair.or_else(|| if other { None } else { meaning(&key[k]) })
                && !out.iter().any(|f| f.shown == shown) {
                let word = if pair.is_some() { format!("{} {after}", key[k]) } else { key[k].clone() };
                out.push(Found { p, at: w[k].0, word, shown, meaning });
            }
            k += if pair.is_some() { 2 } else { 1 };
        }
    }
    out
}

/// The words of a scanned page that no word list has, each once: the reader of pictures may have got them wrong
pub fn doubtful(paras: &[String]) -> Vec<(usize, usize, String)> {
    let mut out: Vec<(usize, usize, String)> = Vec::new();
    for (p, text) in paras.iter().enumerate() {
        for (at, w) in words(text) {
            let k = flat(w);
            let persian = k.chars().all(|c| ('\u{0621}'..='\u{06cc}').contains(&c) && c.is_alphabetic() || c == '\u{200c}');
            if persian && k.chars().count() >= 3 && meaning(&k).is_none() && crate::ocr::strange_word(&k) && !out.iter().any(|x| x.2 == k) {
                out.push((p, at, k));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(t: &str) -> Vec<String> {
        hard(&[t.to_string()]).into_iter().map(|f| f.shown.to_string()).collect()
    }

    #[test]
    fn the_list_is_whole() {
        let mut seen = std::collections::HashSet::new();
        for l in LIST.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
            let (names, meaning) = l.split_once('\t').unwrap_or_else(|| panic!("no tab: {l}"));
            assert!(meaning.ends_with('.') && meaning.chars().count() <= 130, "{l}");
            for n in names.split('|') {
                assert!(n.trim() == n && !n.is_empty() && seen.insert(flat(n)), "twice or empty: {n}");
            }
        }
        assert!(seen.len() > 200);
    }

    #[test]
    fn hard_words_are_found_with_their_endings() {
        assert_eq!(found("پیرزن چارقدش را سر کرد و قشون‌ها رفتند."), ["چارقد", "قشون"]);
        assert_eq!(found("گیوه\u{200c}های نو، كرسي و دهقانان"), ["گیوه", "کرسی"]);
        assert_eq!(found("هزارها کفچه ماهی در آب بود"), ["کفچه ماهی"]);
        assert_eq!(found("حسابی چاق و چله شدند"), Vec::<String>::new());
        assert_eq!(found("خانم به خانه رفت و زینت نان خرید"), Vec::<String>::new());
    }

    #[test]
    fn words_no_list_has_are_doubtful() {
        if crate::vocab::word_costs().is_empty() {
            return eprintln!("no word lists: doubtful words not checked");
        }
        let d = |t: &str| doubtful(&[t.to_string()]).into_iter().map(|x| x.2).collect::<Vec<_>>();
        assert_eq!(d("کودکان در کوچه بازی می\u{200c}کردند و کتاب\u{200c}هایشان را خواندند."), Vec::<String>::new());
        assert_eq!(d("مادر کتلپچ را گقزت و رفت."), ["کتلپچ", "گقزت"]);
    }

    #[test]
    fn places_are_as_the_page_counts_them() {
        let f = hard(&["یک".to_string(), "😀 او  «قنات» را دید".to_string()]);
        assert_eq!((f[0].p, f[0].at, f[0].word.as_str()), (1, 7, "قنات"));
    }
}

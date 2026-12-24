
use crate::consts::*;
use crate::lexicon::LexiconG2P;
use crate::normfa::normalize_for_model;
use crate::g2p::transliterate_text;
use crate::pyre::*;
use crate::spm::SentencePiece;
use std::collections::HashMap;

pub const STRONG_GAP: f64 = 0.3;
pub const PHRASE_GAP: f64 = 0.2;
pub const SENTENCE_GAP: f64 = 0.45;
/// A long phrase cut where nothing is written: a breath, not a stop
pub const JOIN_GAP: f64 = 0.09;
/// Two pieces of one phrase: only as long as a word's own closing sound
pub const CHUNK_GAP: f64 = 0.02;
const CHUNK_TOKENS: usize = 12;
const CHUNK_HEADROOM: usize = 2;
const TAIL_MERGE_CAP: usize = 14;
const MIN_CHUNK_WORDS: usize = 3;
const MIN_CHUNK_TOKENS: usize = 6;
const RUNT_TAIL_TOKENS: usize = 2;
const LOOKBACK_LIGHTVERB: usize = 5;
const LOOKBACK_PREP: usize = 3;

pub fn split_sentences(text: &str) -> Vec<String> {
    split(SENTENCE_SPLIT, strip(text)).iter().map(|t| strip(t).to_string()).filter(|t| !t.is_empty()).collect()
}

pub fn letter_words(tp: &str) -> Vec<&str> {
    split_ws(tp).into_iter().filter(|w| w.chars().any(is_alnum)).collect()
}

fn split_phrases(sentence: &str) -> Vec<String> {
    split(PHRASE_SPLIT, strip(sentence)).into_iter().filter(|t| !strip(t).is_empty() && !letter_words(t).is_empty()).collect()
}

fn strong_end(p: &str) -> bool {
    STRONG_LEADIN.iter().any(|e| rstrip(p).ends_with(e))
}

fn merge_short_phrases(phrases: Vec<String>, min_words: usize, keep: &mut dyn FnMut(&str) -> bool) -> Vec<String> {
    let protected = |p: &str, keep: &mut dyn FnMut(&str) -> bool| strong_end(p) && keep(p);
    let mut out: Vec<String> = Vec::new();
    for p in phrases {
        let merge = match out.last() {
            Some(last) => letter_words(last).len() < min_words && !protected(&last.clone(), keep),
            None => false,
        };
        if merge {
            let l = out.last_mut().unwrap();
            l.push(' ');
            l.push_str(&p);
        } else {
            out.push(p);
        }
    }
    if out.len() >= 2 && letter_words(out.last().unwrap()).len() < min_words && !protected(&out[out.len() - 2].clone(), keep) {
        let last = out.pop().unwrap();
        let l = out.last_mut().unwrap();
        l.push(' ');
        l.push_str(&last);
    }
    out
}

fn split_long_phrase(tp: &str, max_words: usize) -> Vec<String> {
    let words = split_ws(tp);
    if words.len() <= max_words {
        return vec![tp.to_string()];
    }
    let mut cut = None;
    for (i, w) in words.iter().enumerate() {
        if TEXT_PREPS.contains(w) && i >= 4 && words.len() - i >= 3 {
            cut = Some(i);
        }
    }
    // («…باز کنید و | در صفحه…»: the «و» goes with what follows it)
    cut = cut.map(|i| if words[i - 1] == "و" && i > 4 { i - 1 } else { i });
    if cut.is_none() && words.len() > 14 {
        let mid = words.len() / 2;
        let num_like = |s: &str| {
            let c = strip_chars(s, "«»()\"'.,;:!?،؛:-\u{200c}");
            NF_ONES.contains(&c)
                || NF_TEENS.contains(&c)
                || NF_TENS.contains(&c)
                || NF_HUNDREDS.contains(&c)
                || ["صفر", "هزار", "میلیون", "میلیارد", "تریلیون"].contains(&c)
        };
        // («دور و بر», «گرد و غبار» are one thing: cut apart, their first word is read as another)
        let pair = |a: &str, b: &str| {
            [("دور", "بر"), ("گرد", "غبار"), ("گرد", "خاک"), ("خرت", "پرت"), ("پرس", "جو"), ("جنب", "جوش"), ("سر", "سر")]
                .iter().any(|(x, y)| a == *x && b.starts_with(y))
        };
        let joins = |i: usize| words[i] == "و" && !(num_like(words[i - 1]) && num_like(words[i + 1]));
        let near_mid = |at: &usize| at.abs_diff(mid);
        cut = (4..words.len().saturating_sub(3)).filter(|&i| joins(i) && !pair(words[i - 1], words[i + 1])).min_by_key(near_mid);
        // the only «و» is inside such a pair: cut after the pair, not inside it (nor at some word further on)
        cut = cut.or_else(|| (4..words.len().saturating_sub(3)).filter(|&i| joins(i) && pair(words[i - 1], words[i + 1])).map(|i| i + 2).filter(|&c| c + 3 <= words.len()).min_by_key(near_mid));
        if cut.is_none() {
            cut = (max_words.min(words.len() - 3)..words.len().saturating_sub(2)).find(|&i| {
                words[i] != "و"
                    && words[i - 1] != "و"
                    && !["هزار", "میلیون", "میلیارد", "تریلیون"].contains(&words[i])
            });
        }
    }
    match cut {
        None => vec![tp.to_string()],
        Some(c) => {
            let mut out = split_long_phrase(&words[..c].join(" "), max_words);
            out.extend(split_long_phrase(&words[c..].join(" "), max_words));
            out
        }
    }
}

fn merge_leading_light_verbs(phrases: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in phrases {
        let words = letter_words(&p);
        let first = words.first().map(|w| strip_chars(w, "«»()\"'.,;:!?،؛:-").to_string()).unwrap_or_default();
        let key = first.replace('\u{200c}', "");
        if !out.is_empty() && (TEXT_LIGHT_VERBS.contains(&key.as_str()) || key == "را") {
            let l = out.last_mut().unwrap();
            l.push(' ');
            l.push_str(&p);
        } else {
            out.push(p);
        }
    }
    out
}

pub fn plan_phrases(sentence: &str, g2p: &LexiconG2P, tok: &SentencePiece) -> Result<Vec<(String, f64)>, String> {
    let mut cache: HashMap<String, bool> = HashMap::new();
    let mut err: Option<String> = None;
    let mut clean = |tp: &str| -> bool {
        if let Some(v) = cache.get(tp) {
            return *v;
        }
        let want = match normalize_for_model(&transliterate_text(tp)) {
            Ok(n) => letter_words(&n.replace(['؟', '?', ':'], "")).len(),
            Err(e) => {
                err.get_or_insert(e);
                0
            }
        };
        let ph = match g2p.phonemise(tp, true) {
            Ok(p) => p,
            Err(e) => {
                err.get_or_insert(e);
                String::new()
            }
        };
        let v = !ph.is_empty() && split_ws(&ph).len() == want;
        cache.insert(tp.to_string(), v);
        v
    };
    let merged = merge_short_phrases(split_phrases(sentence), 2, &mut clean);
    if let Some(e) = err {
        return Err(e);
    }
    let merged = merge_leading_light_verbs(merged);
    let mut out = Vec::new();
    let mut prev_tp: Option<String> = None;
    for tp in merged {
        let ph_tp = g2p.phonemise(&tp, true)?;
        let parts = if !ph_tp.is_empty() && tok.encode(&ph_tp).len() <= CHUNK_TOKENS + CHUNK_HEADROOM {
            vec![tp.clone()]
        } else {
            split_long_phrase(&tp, 9)
        };
        for (k, q) in parts.into_iter().enumerate() {
            let ph = if q == tp { ph_tp.clone() } else { g2p.phonemise(&q, true)? };
            if ph.is_empty() {
                continue;
            }
            let ph = number_rhythm(&ph);
            let strong = prev_tp.as_deref().is_some_and(strong_end);
            out.push((ph, if k > 0 { JOIN_GAP } else if strong { STRONG_GAP } else { PHRASE_GAP }));
            prev_tp = Some(q);
        }
    }
    Ok(out)
}


fn function_word(w: &str) -> bool {
    TTS_FUNCTION_WORDS.contains(&w) || ["Ce", "ham", "na", "?agar", "?amA", "Con", "zirA", "hattA", "?ammA"].contains(&w)
}

fn conjunction(w: &str) -> bool {
    TTS_CONJUNCTIONS.contains(&w) || ["?amA", "?ammA"].contains(&w)
}

fn light_verb(w: &str) -> bool {
    TTS_LIGHT_VERBS.contains(&w)
}

fn number_rank(w: &str) -> Option<u8> {
    let b = w.trim_end_matches('1');
    match b {
        "terilyun" => Some(7),
        "milyArd" => Some(6),
        "milyun" => Some(5),
        "hezAr" => Some(4),
        "sad" | "devist" | "divist" | "dovist" | "sisad" | "CArsad" | "CArSad" | "CAhArsad" | "CahArsad"
        | "CehArsad" | "CehArSad" | "pAnsad" | "pAnSad" | "SeSsad" | "haftsad" | "haStsad"
        | "nohsad" => Some(3),
        "bist" | "si" | "Cehel" | "panjAh" | "Sast" | "haftAd" | "haStAd" | "navad" => Some(2),
        "dah" | "yAzdah" | "davAzdah" | "sizdah" | "CAhArdah" | "CahArdah" | "CehArdah"
        | "CArdah" | "pAnzdah" | "SAnzdah" | "hefdah" | "hejdah" | "hijdah" | "nuzdah" => Some(1),
        "sefr" | "yek" | "do" | "se" | "CAr" | "CAhAr" | "CahAr" | "CehAr" | "panj" | "SeS"
        | "haft" | "haSt" | "noh" => Some(1),
        _ if w != "?o" && NUMBER_PH.contains(&b) => Some(1),
        _ => None,
    }
}

fn number_word(w: &str) -> bool {
    number_rank(w).is_some()
}

/// The number in a word that may carry an ezafe or be an ordinal: «بیست و دوِ آبان» → "doye1" is "do", «بیست و دوم» "dovvom" too.
fn number_in(w: &str) -> Option<&str> {
    if number_word(w) {
        return Some(w);
    }
    let bare = ["ye1", "ye", "e1"].iter().find_map(|s| w.strip_suffix(s)).filter(|b| number_word(b));
    let ordinal = || match w.trim_end_matches("e1").trim_end_matches("in") {
        "dovvom" => Some("do"),
        "sevvom" => Some("se"),
        o => o.strip_suffix("om").filter(|b| number_word(b)),
    };
    bare.or_else(ordinal)
}

fn number_rank_ez(w: &str) -> Option<u8> {
    number_in(w).and_then(number_rank)
}

/// Never said after «بیست و»
fn ten_to_nineteen(w: &str) -> bool {
    w.trim_end_matches('1').ends_with("dah")
}

fn number_with_e(w: &str) -> Option<&str> {
    let base = w.strip_suffix('e')?;
    (base.len() >= 3 && base != "dah" && number_word(base)).then_some(base)
}

fn canonical_number_ph(w: &str) -> String {
    let (core, suf) = if let Some(b) = w.strip_suffix("e1") {
        (b, "e1")
    } else if let Some(b) = w.strip_suffix('1') {
        (b, "1")
    } else if let Some(b) = number_with_e(w) {
        (b, "e")
    } else {
        (w, "")
    };
    let fixed = match core {
        "CArSad" | "CehArSad" | "CehArsad" | "CArsad" | "CAhArsad" => "CahArsad",
        "CehAr" | "CAhAr" => "CahAr",
        "CehArdah" | "CAhArdah" | "CArdah" => "CahArdah",
        "pAnSad" => "pAnsad",
        "divist" | "dovist" => "devist",
        "haftdah" | "hafdah" | "hifdah" => "hefdah",
        _ => return w.to_string(),
    };
    format!("{fixed}{suf}")
}

pub fn number_rhythm(ph: &str) -> String {
    let mut w: Vec<String> = split_ws(ph).iter().map(|s| canonical_number_ph(s)).collect();
    for i in 0..w.len() {
        if let Some(base) = w[i].strip_suffix("e1")
            && number_word(base) {
            w[i] = base.to_string();
            continue;
        }
        let after_number = i >= 2 && (w[i - 1] == "?o" || w[i - 1] == "va") && number_word(&w[i - 2]);
        let before_number = (i + 2 < w.len() && (w[i + 1] == "?o" || w[i + 1] == "va") && number_rank_ez(&w[i + 2]).is_some())
            || (i + 1 < w.len() && number_rank(&w[i + 1]).is_some_and(|r| r >= 4));
        if let Some(base) = number_with_e(&w[i])
            && (after_number || before_number) {
            w[i] = base.to_string();
        }
    }
    for i in 1..w.len() {
        if w[i] == "va"
            && let (Some(r_prev), Some(r_next)) = (number_rank(&w[i - 1]), w.get(i + 1).and_then(|n| number_rank_ez(n)))
                && r_prev > r_next && !(r_prev == 2 && number_in(&w[i + 1]).is_some_and(ten_to_nineteen)) {
                    w[i] = "?o".to_string();
                    continue;
                }
        if w[i] == "?o" && number_word(&w[i - 1]) && !w.get(i + 1).is_some_and(|n| number_rank_ez(n).is_some()) {
            w[i] = "va".to_string();
        }
    }
    w.join(" ")
}

pub fn number_atoms(words: &[String]) -> Vec<String> {
    const PREFIXES: &[&str] = &["sAle", "sAle1", "qarne", "qarne1", "safheye", "safheye1", "mAhe", "mAhe1"];
    const UNITS: &[&str] = &[
        "sAl", "sAle", "sAle1", "milAdi", "Samsi", "xorSidi", "darsad", "darsade", "darsade1",
        "safhe", "nafar", "mAh", "ruz", "qarn",
    ];
    let advance_num = |mut j: usize| -> usize {
        while j < words.len() {
            if j + 1 < words.len() && words[j] == "?o"
                && let (Some(rp), Some(rn)) = (number_rank(&words[j - 1]), number_rank(&words[j + 1]))
                    && rp > rn {
                        j += 2;
                        continue;
                    }
            if let (Some(rp), Some(rn)) = (number_rank(&words[j - 1]), number_rank(&words[j]))
                && rn >= 4 && rp < rn {
                j += 1;
                continue;
            }
            break;
        }
        j
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if PREFIXES.contains(&words[i].as_str()) && words.get(i + 1).is_some_and(|n| number_word(n)) {
            let mut j = advance_num(i + 2);
            if words.get(j).is_some_and(|n| UNITS.contains(&n.as_str())) && j - i <= 8 {
                j += 1;
            }
            if j - i <= 9 {
                out.push(words[i..j].join(" "));
                i = j;
                continue;
            }
        }
        if number_word(&words[i]) {
            let mut j = advance_num(i + 1);
            if words.get(j).is_some_and(|n| UNITS.contains(&n.as_str())) && j - i <= 8 {
                j += 1;
            }
            out.push(words[i..j].join(" "));
            i = j;
        } else {
            out.push(words[i].clone());
            i += 1;
        }
    }
    out
}

pub struct Chunker<'a> {
    pub tok: &'a SentencePiece,
}

impl Chunker<'_> {
    fn n(&self, s: &str) -> usize {
        self.tok.encode(s).len()
    }

    fn pack_words(&self, words: &[String], max_tokens: usize, slack: usize) -> Vec<String> {
        let mut chunks: Vec<String> = Vec::new();
        let mut cur: Vec<String> = Vec::new();
        for w in words {
            let mut cand = cur.clone();
            cand.push(w.clone());
            let n = self.n(&cand.join(" "));
            let over = !cur.is_empty() && n > max_tokens + slack;
            let bound = (!cur.is_empty() && cur.last().unwrap().ends_with('1')) || light_verb(w) || w == "rA";
            if over && !(bound && n <= max_tokens + CHUNK_HEADROOM) {
                let mut cut = cur.len();
                let lo = cur.len() as isize - LOOKBACK_LIGHTVERB as isize;
                let mut k = cur.len() as isize - 1;
                while k > lo.max(-1) {
                    if light_verb(&cur[k as usize]) || cur[k as usize] == "rA" {
                        cut = k as usize + 1;
                        break;
                    }
                    k -= 1;
                }
                if cut == cur.len() {
                    let lo = cur.len() as isize - LOOKBACK_PREP as isize;
                    let mut k = cur.len() as isize - 1;
                    while k > lo.max(-1) {
                        if TTS_PREPS.contains(&cur[k as usize].as_str()) && cur.len() - k as usize <= 2 {
                            cut = k as usize;
                            break;
                        }
                        k -= 1;
                    }
                }
                if cut >= MIN_CHUNK_WORDS && self.n(&cur[..cut].join(" ")) >= MIN_CHUNK_TOKENS {
                    chunks.push(cur[..cut].join(" "));
                    cur = cur[cut..].to_vec();
                } else {
                    chunks.push(cur.join(" "));
                    cur = Vec::new();
                }
                cur.push(w.clone());
            } else {
                cur.push(w.clone());
            }
        }
        if !cur.is_empty() {
            chunks.push(cur.join(" "));
        }
        chunks
    }

    fn fix_boundaries(&self, mut chunks: Vec<String>) -> Vec<String> {
        let min_words = 3;
        let mut i = 1;
        while i < chunks.len() {
            let prev: Vec<String> = split_ws(&chunks[i - 1]).iter().map(|s| s.to_string()).collect();
            let nxt: Vec<String> = split_ws(&chunks[i]).iter().map(|s| s.to_string()).collect();
            let last = prev.last().map(|s| s.as_str()).unwrap_or("");
            let left_bound = prev.len() >= 2 && (prev[prev.len() - 2].ends_with('1') || light_verb(last) || last == "rA");
            let first = nxt.first().map(|s| s.as_str());
            let mut bad = false;
            if prev.len() > min_words {
                if last.ends_with('1') {
                    bad = true;
                } else if !left_bound && first.is_some_and(|f| f.ends_with('1')) {
                    bad = true;
                } else if !left_bound && function_word(last) {
                    bad = true;
                } else if !left_bound && first.is_some_and(conjunction) {
                    bad = true;
                } else if !left_bound && last.ends_with('e') && first.is_some_and(|f| f.starts_with('?')) {
                    bad = true;
                }
            }
            if bad && !number_word(last) {
                chunks[i - 1] = prev[..prev.len() - 1].join(" ");
                chunks[i] = format!("{} {}", prev[prev.len() - 1], chunks[i]);
            } else {
                i += 1;
            }
        }
        chunks
    }

    fn enforce_budget(&self, mut chunks: Vec<String>, max_tokens: usize) -> Vec<String> {
        for _ in 0..3 {
            if chunks.iter().all(|c| self.n(c) <= max_tokens + CHUNK_HEADROOM) {
                return chunks;
            }
            let mut repacked = Vec::new();
            for c in &chunks {
                if self.n(c) <= max_tokens + CHUNK_HEADROOM {
                    repacked.push(c.clone());
                } else {
                    let ws = number_atoms(&split_ws(c).iter().map(|s| s.to_string()).collect::<Vec<_>>());
                    repacked.extend(self.pack_words(&ws, max_tokens, CHUNK_HEADROOM));
                }
            }
            chunks = self.fix_boundaries(repacked);
        }
        chunks
    }

    pub fn chunk_phonemes(&self, phonemes: &str) -> Vec<String> {
        let max_tokens = CHUNK_TOKENS;
        let words: Vec<String> = number_atoms(&split_ws(phonemes).iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let pack = |slack: usize| -> Vec<String> {
            let c = self.pack_words(&words, max_tokens, slack);
            let c = self.fix_boundaries(c);
            let mut c = self.enforce_budget(c, max_tokens);
            if c.len() >= 2 {
                let tail = self.n(&c[c.len() - 1]);
                let merged = self.n(&format!("{} {}", c[c.len() - 2], c[c.len() - 1]));
                if tail <= RUNT_TAIL_TOKENS && merged <= TAIL_MERGE_CAP {
                    let last = c.pop().unwrap();
                    let l = c.last_mut().unwrap();
                    *l = format!("{l} {last}");
                }
            }
            c
        };
        let mut chunks = pack(CHUNK_HEADROOM);
        if chunks.len() >= 2 {
            let last = chunks.last().unwrap();
            if letter_words(last).len() < MIN_CHUNK_WORDS || self.n(last) < MIN_CHUNK_TOKENS {
                chunks = pack(0);
            }
        }
        // «…این | دفعه که تور مرد ماهیگیر را | در می‌برید»: a piece that short is said badly, and the cuts are in the wrong places
        let poor = |c: &[String]| c.len() >= 2 && c.iter().any(|p| self.n(p) < MIN_CHUNK_TOKENS || p.rsplit(' ').next().is_some_and(determiner));
        if poor(&chunks)
            && let Some(better) = self.best_cuts(&words).filter(|b| b.len() <= chunks.len() && !poor(b)) {
            chunks = better;
        }
        chunks.into_iter().map(|c| spoken(&c)).collect()
    }

    /// The whole phrase cut where the sense allows, into pieces of about the same length
    fn best_cuts(&self, words: &[String]) -> Option<Vec<String>> {
        let n = words.len();
        let last = |i: usize| words[i].rsplit(' ').next().unwrap_or("");
        let first = |i: usize| words[i].split(' ').next().unwrap_or("");
        // the cost of a cut before word i
        let cut = |i: usize| -> f64 {
            let (p, w) = (last(i - 1), first(i));
            if p.ends_with('1') || determiner(p) || p == "va" || p == "?o" || w == "?o" || w == "rA" { return 40.0; }
            if p != "rA" && function_word(p) || light_verb(w) { return 20.0; }
            // «بر | پشت», «جست | زد», «نه | یی»
            if matches!(p, "bar" | "tu" | "bi" | "piSe") || matches!(w, "yi" | "?i" | "zad" | "zadam" | "zadand" | "zade" | "mizanad" | "mizanand" | "konam" | "konim" | "konid") { return 20.0; }
            if w == "ke" || conjunction(w) { return 0.0; }
            // «… را | در می‌برید»: the verb stays with what it is done to, when there is room
            if p == "rA" { return 5.0; }
            if TTS_PREPS.contains(&w) { 2.0 } else { 4.0 }
        };
        let mut best: Vec<Option<(f64, usize)>> = vec![None; n + 1];
        best[0] = Some((0.0, 0));
        for end in 1..=n {
            for start in (0..end).rev() {
                let size = self.n(&words[start..end].join(" "));
                if size > CHUNK_TOKENS + CHUNK_HEADROOM { break; }
                let Some((before, _)) = best[start] else { continue };
                let short = if size < MIN_CHUNK_TOKENS { 30.0 } else { 0.15 * (CHUNK_TOKENS as f64 - size as f64).max(0.0).powi(2) };
                let cost = before + 6.0 + short + if start > 0 { cut(start) } else { 0.0 };
                if best[end].is_none_or(|(c, _)| cost < c) { best[end] = Some((cost, start)); }
            }
        }
        let mut out = Vec::new();
        let mut end = n;
        while end > 0 {
            let (_, start) = best[end]?;
            if start > 0 && cut(start) >= 20.0 { return None; }
            out.push(words[start..end].join(" "));
            end = start;
        }
        out.reverse();
        Some(out)
    }
}

/// The phonemes as the voice is given them
fn spoken(chunk: &str) -> String {
    // «تورِ مرد ماهیگیر»: the voice says the e of "ture" so short that «تور مرد» is heard, or stops after it
    // (only here: «طورِ دیگری» with it sounds like «تور» or «پور», and "duree" like «دوره»)
    let words: Vec<&str> = chunk.split(' ').collect();
    let net = |i: usize| words[i] == "ture1" && words.get(i + 1).is_some_and(|w| w.starts_with("mard") || w.starts_with("mAhi"));
    (0..words.len()).map(|i| if net(i) { "turee".to_string() } else { words[i].replace('1', "") }).collect::<Vec<_>>().join(" ")
}

fn determiner(w: &str) -> bool {
    matches!(w, "?in" | "?An" | "har" | "hiC" | "hamin" | "hamAn" | "Cand" | "yek")
}

#[cfg(test)]
mod tests {
    use super::number_rhythm;

    #[test]
    fn long_phrases_are_cut_where_the_sense_allows() {
        let path = crate::vocab::models_dir().join("parsigo/model/tokenizer_ph.model");
        let Ok(tok) = crate::spm::SentencePiece::load(&path) else { return };
        let cut = super::Chunker { tok: &tok }.chunk_phonemes("delam mixAhad ?in daf?e ke ture1 marde1 mAhigir rA dar mibarid");
        assert_eq!(cut, ["delam mixAhad ?in daf?e", "ke turee marde mAhigir rA dar mibarid"]);
        assert_eq!(super::Chunker { tok: &tok }.chunk_phonemes("ture1 digari goft"), ["ture digari goft"]);
    }

    #[test]
    fn a_long_phrase_is_cut_before_the_and_not_after_it() {
        let cut = super::split_long_phrase("برای وب از کروم و برای پیام از سیگنال استفاده کنید", 8);
        assert!(cut.iter().all(|p| !p.ends_with(" و")), "{cut:?}");
        assert_eq!(cut.join(" "), "برای وب از کروم و برای پیام از سیگنال استفاده کنید");
    }

    #[test]
    fn number_rhythm_preserves_non_number_words_ending_in_e() {
        assert_eq!(number_rhythm("hafte mAh sAl"), "hafte mAh sAl");
        assert_eq!(number_rhythm("yek hafte"), "yek hafte");
        assert_eq!(
            number_rhythm("panje va CAre va sade va hezAre va yeke"),
            "panje va CAre va sade va hezAre va yeke"
        );
        assert_eq!(number_rhythm("biste va panj"), "bist ?o panj");
        assert_eq!(number_rhythm("biste va panje1"), "bist ?o panj");
        assert_eq!(number_rhythm("sade va panjAh"), "sad ?o panjAh");
        assert_eq!(number_rhythm("panje hezAr"), "panj hezAr");
        assert_eq!(number_rhythm("bist va CahAr"), "bist ?o CahAr");
        assert_eq!(number_rhythm("bist va davAzdah"), "bist va davAzdah");
        // «بیست و دوم»: one number, also when it is an ordinal
        assert_eq!(number_rhythm("ruze1 bist ?o dovvome1 mAh"), "ruze1 bist ?o dovvome1 mAh");
        assert_eq!(number_rhythm("bist va yekom"), "bist ?o yekom");
        assert_eq!(number_rhythm("hezAr ?o dovist ?o panjAh"), "hezAr ?o devist ?o panjAh");
        assert_eq!(number_rhythm("do ?o mardom"), "do va mardom");
    }
}


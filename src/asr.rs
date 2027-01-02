
use crate::consts::{NAMES, NUMBER_PH};
use crate::difflib::{Op, SequenceMatcher};
use crate::phon::pronounce_word;
use crate::pyre::*;
use crate::vocab::{asr_dir, english_ph};
use std::collections::HashMap;
#[cfg(not(windows))]
use crate::ffi::vosk::SharedModel;
use std::sync::OnceLock;

pub const HEARD_MIN: f64 = 0.75;

#[cfg(not(windows))]
fn model() -> Option<&'static vosk::Model> {
    static M: OnceLock<Option<SharedModel>> = OnceLock::new();
    M.get_or_init(|| {
        let d = asr_dir();
        if !d.is_dir() {
            return None;
        }
        vosk::set_log_level(vosk::LogLevel::Error);
        vosk::Model::new(d.to_string_lossy()).map(SharedModel)
    })
    .as_ref()
    .map(|m| &m.0)
}

#[cfg(windows)]
fn model() -> Option<&'static ()> {
    None
}

pub fn ready() -> bool {
    model().is_some()
}

fn skeleton_fa(text: &str) -> String {
    split_ws(text).iter().map(|w| sub(r"[aeoiuAy?\-]", "", &pronounce_word(w))).collect()
}

#[cfg(windows)]
pub fn transcribe16(_pcm: &[i16], _grammar: Option<&[String]>) -> String {
    String::new()
}

#[cfg(not(windows))]
pub fn transcribe16(pcm: &[i16], grammar: Option<&[String]>) -> String {
    let Some(m) = model() else { return String::new() };
    // A plain recognizer is borrowed from a small pool and reset after use: building a new one costs more than
    // listening to a one-second section (measured 174 ms fresh vs 26 ms reused for 1.8 s of speech, same words heard),
    // and an export listens to every section. A grammar-limited recognizer is still made for its one use.
    let pooled = grammar.is_none();
    let rec = match grammar {
        Some(g) => vosk::Recognizer::new_with_grammar(m, 16000.0, g)
            .or_else(|| vosk::Recognizer::new(m, 16000.0)),
        None => RECOGNIZERS.lock().unwrap_or_else(|e| e.into_inner()).pop().or_else(|| vosk::Recognizer::new(m, 16000.0)),
    };
    let Some(mut rec) = rec else { return String::new() };
    // Feed in 0.25s chunks (4000 samples @ 16kHz) so Vosk's streaming decoder stays responsive on mobile
    for chunk in pcm.chunks(4000) {
        let _ = rec.accept_waveform(chunk);
    }
    let text = match rec.final_result() {
        vosk::CompleteResult::Single(s) => s.text.to_string(),
        vosk::CompleteResult::Multiple(m) => m.alternatives.first().map(|a| a.text.to_string()).unwrap_or_default(),
    };
    if pooled {
        rec.reset();
        let mut pool = RECOGNIZERS.lock().unwrap_or_else(|e| e.into_inner());
        if pool.len() < 8 {
            pool.push(rec);
        }
    }
    text
}

/// Ready plain recognizers (at most one per worker that listened at the same time; see transcribe16).
#[cfg(not(windows))]
static RECOGNIZERS: std::sync::Mutex<Vec<vosk::Recognizer>> = std::sync::Mutex::new(Vec::new());

/// Drops pooled Kaldi/Vosk recognizers on lock or forget so prior recognition state does not linger in RAM.
pub fn clear() {
    #[cfg(not(windows))]
    RECOGNIZERS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub fn heard_score(phonemes: &str, speech: &[f32], rate: usize) -> (Option<f64>, Vec<String>) {
    let raw: Vec<String> = split_ws(phonemes).iter().map(|w| w.replace('1', "")).collect();
    // Vosk often writes a spoken number as digits (for example 57), while the TTS input is
    // phonemized as «پنجاه و هفت». Check multi-part number phrases, but keep isolated numbers
    // unchecked because short numeric utterances are unreliable for this local recognizer.
    let number_parts = raw.iter().filter(|w| NUMBER_PH.contains(&w.as_str()) && !["?o", "vo"].contains(&w.as_str())).count();
    let check_number_parts = number_parts >= 2;
    let mut pairs: Vec<(String, bool)> = Vec::new();
    {
        let eng = english_ph().lock().unwrap_or_else(|e| e.into_inner());
        for w in &raw {
            let skip = (NUMBER_PH.contains(&w.as_str()) && !check_number_parts) || NAMES.contains(&w.as_str()) || eng.contains(w);
            let s = sub(r"[aeoiuAy?1\-]", "", &w.replace("zh", ";"));
            if !s.is_empty() {
                pairs.push((s, skip));
            }
        }
    }
    let checked_chars: usize = pairs.iter().filter(|(_, skip)| !*skip).map(|(s, _)| len(s)).sum();
    let words: Vec<&String> = pairs.iter().map(|p| &p.0).collect();
    let want: String = words.iter().map(|s| s.as_str()).collect();
    // Skip ASR check for standalone numbers (e.g. "286") or proper names where Vosk's spelling differs
    // and would otherwise trigger false retries/stalls.
    if model().is_none() || checked_chars < 4 || len(&want) < 4 || (speech.len() as f64) < rate as f64 * 0.3 {
        return (None, Vec::new());
    }
    let pcm16 = if rate == 16000 {
        speech.to_vec()
    } else if rate > 0 {
        let g = crate::audio::gcd(16000, rate);
        crate::audio::resample_poly(speech, 16000 / g, rate / g)
    } else {
        return (None, Vec::new());
    };
    let heard_raw = transcribe16(&crate::audio::to_pcm16(&pcm16), None);
    let heard = crate::normfa::numbers_to_words(&heard_raw);
    let got = skeleton_fa(&heard);
    let wa: Vec<char> = want.chars().collect();
    let ga: Vec<char> = got.chars().collect();
    let mut sm = SequenceMatcher::new(&wa, &ga, false);
    let mut hit = vec![false; wa.len()];
    for (a, _, size) in sm.get_matching_blocks() {
        for h in hit.iter_mut().skip(a).take(size) {
            *h = true;
        }
    }
    let mut problems = Vec::new();
    let mut pos = 0;
    for (k, (w, unchecked)) in pairs.iter().enumerate() {
        let n = len(w);
        let h = &hit[pos..pos + n];
        pos += n;
        if *unchecked {
            continue;
        }
        let mean = h.iter().filter(|x| **x).count() as f64 / n as f64;
        if n >= 2 && mean < 0.34 {
            problems.push(format!("-{w}{}", if k == words.len() - 1 { "$" } else if k == 0 { "^" } else { "" }));
        } else if n >= 3 && (h.iter().filter(|x| !**x).count() >= 2 || !h[0]) {
            problems.push(format!("~{w}"));
        }
    }
    if let Some((w0, unchecked)) = pairs.first()
        && !*unchecked && len(w0) == 1 && !hit[0] && !problems.iter().any(|p| p.ends_with('^')) {
        problems.push(format!("-{w0}^"));
    }
    let extra: usize = sm.get_opcodes().iter().filter(|o| o.0 == Op::Insert).map(|o| o.4 - o.3).sum();
    if extra >= 4 {
        problems.push(format!("+{extra}"));
    }
    if sm.get_opcodes().iter().any(|o| o.0 == Op::Insert && o.1 == 0 && o.4 - o.3 >= 2) {
        problems.push("+^".into());
    }
    let mut said: HashMap<&str, usize> = HashMap::new();
    for w in &words {
        *said.entry(w.as_str()).or_default() += 1;
    }
    let heard_skels: Vec<String> = split_ws(&heard).iter().map(|h| skeleton_fa(h)).collect();
    let has_consecutive_want = words.windows(2).any(|w| w[0] == w[1]);
    if !has_consecutive_want {
        for pair in heard_skels.windows(2) {
            if len(&pair[0]) >= 2 && pair[0] == pair[1] {
                problems.push(format!("+{}", pair[0]));
            }
        }
    }
    let mut heard_counts: Vec<(String, usize)> = Vec::new();
    for s in heard_skels {
        match heard_counts.iter_mut().find(|x| x.0 == s) {
            Some(x) => x.1 += 1,
            None => heard_counts.push((s, 1)),
        }
    }
    for (w, n) in heard_counts {
        let s = *said.get(w.as_str()).unwrap_or(&0);
        if len(&w) >= 2 && 0 < s && s < n {
            problems.push(format!("+{w}"));
        }
    }
    (Some(sm.ratio()), problems)
}

pub fn heard_ok(heard: Option<f64>, problems: &[String]) -> bool {
    let Some(h) = heard else { return true };
    let missing: Vec<&String> = problems.iter().filter(|p| p.starts_with('-') || p.starts_with('~')).collect();
    h >= HEARD_MIN
        && problems.len() == missing.len()
        && missing.len() < 2
        && !missing.iter().any(|p| len(strip_chars(p, "-~$^")) >= 3 || p.ends_with('$') || p.ends_with('^'))
}

pub fn heard_clear_fault(heard: Option<f64>, problems: &[String]) -> bool {
    let Some(h) = heard else { return false };
    h < 0.6 || problems.iter().any(|p| p.ends_with('^')) || problems.iter().filter(|p| p.starts_with('-')).count() >= 2
}

pub fn heard_bad(heard: Option<f64>, problems: &[String]) -> bool {
    let Some(h) = heard else { return false };
    h < 0.6 || problems.iter().any(|p| p.starts_with('+') || p.ends_with('$') || p.ends_with('^')) || problems.iter().filter(|p| p.starts_with('-')).count() >= 2
}

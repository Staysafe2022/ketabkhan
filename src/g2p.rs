
use crate::consts::*;
use crate::normfa::normalize_for_model;
use crate::onnx;
use crate::pyre::*;
use ort::Session;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

pub struct OnnxG2P {
    enc: Session,
    dec: Session,
    /// the same decoder with a memory, which takes only the newest letter at each step
    dec_memory: Option<Session>,
    max_len: usize,
    memo: Mutex<HashMap<String, String>>,
    /// The pieces a text was read in, and whether the model lost its way in them
    pieces: Mutex<HashMap<String, (String, bool)>>,
}

fn lookup<'a>(m: &'a [(&str, &str)], k: &str) -> Option<&'a str> {
    m.iter().find(|(a, _)| *a == k).map(|(_, v)| *v)
}

pub fn transliterate_word(w: &str) -> String {
    if strip_chars(w, "-").contains('-') {
        let parts: Vec<&str> = w.split('-').filter(|p| !p.is_empty()).collect();
        if parts.len() > 1 {
            return parts.iter().map(|p| transliterate_word(p)).collect::<Vec<_>>().join(" ");
        }
    }
    let lw = w.to_lowercase();
    if let Some(e) = lookup(G2P_LATIN_EXCEPTIONS, &lw) {
        return e.to_string();
    }
    let n = len(w);
    if is_upper(w) && (2..=5).contains(&n) && w.chars().all(is_alpha) {
        return lw.chars().map(|c| lookup(G2P_LETTER_NAMES, &c.to_string()).unwrap_or("").to_string()).collect::<Vec<_>>().join("\u{200c}");
    }
    let cs: Vec<char> = lw.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < cs.len() {
        let two: String = cs[i..(i + 2).min(cs.len())].iter().collect();
        if let Some(d) = lookup(G2P_LATIN_DIGRAPHS, &two) {
            out.push_str(d);
            i += 2;
        } else {
            out.push_str(lookup(G2P_LATIN_CHAR, &cs[i].to_string()).unwrap_or(""));
            i += 1;
        }
    }
    let sc: Vec<char> = out.chars().collect();
    if sc.len() >= 2 && sc[0] == 'س' && CLUSTER_START.contains(sc[1]) {
        out = format!("ا{out}");
    }
    if out.is_empty() { w.to_string() } else { out }
}

pub fn transliterate_text(text: &str) -> String {
    sub_fn(G2P_LATIN_WORD, text, |c| transliterate_word(&c[0]))
}

fn g2p_windows(text: &str) -> Vec<String> {
    let words = split_ws(text);
    const WINDOW: usize = 30;
    if words.len() <= WINDOW {
        return vec![text.to_string()];
    }
    let mut cut = None;
    for i in WINDOW / 2..(words.len() as isize - 4).min(WINDOW as isize - 3).max(0) as usize {
        if G2P_G2P_CUT_WORDS.contains(&words[i]) {
            cut = Some(i);
        }
    }
    let cut = cut.unwrap_or(WINDOW / 2);
    let mut out = g2p_windows(&words[..cut].join(" "));
    out.extend(g2p_windows(&words[cut..].join(" ")));
    out
}

const SHORT_WINDOW_WORDS: usize = 3;

fn input_pieces(w: &str) -> usize {
    w.split(|c: char| c.is_whitespace() || c == '\u{200c}').filter(|p| p.chars().any(|c| c.is_alphabetic())).count()
}

fn repeated_short(w: &str, out: &str) -> bool {
    let n = input_pieces(w);
    (1..=SHORT_WINDOW_WORDS).contains(&n) && !w.chars().any(|c| c.is_numeric()) && split_ws(out).len() > n
}

fn without_final_marks(w: &str) -> Option<&str> {
    let b = w.trim_end_matches(|c: char| c == '.' || c == '!' || c == '…' || c.is_whitespace());
    (b.len() < w.len() && !b.is_empty()).then_some(b)
}

// Persian script writes every consonant except h, v, y and the glottal stop, so the consonants
// of a window's text and of its phonemes should match almost one to one. A word the model
// dropped, doubled or swallowed shows up as consonants missing from or added to its output.
fn script_consonant(c: char) -> Option<char> {
    Some(match c {
        'ب' => 'b', 'پ' => 'p', 'ت' | 'ط' | 'ة' => 't', 'ث' | 'س' | 'ص' => 's', 'ج' => 'j', 'چ' => 'c', 'خ' => 'x', 'د' => 'd',
        'ذ' | 'ز' | 'ض' | 'ظ' => 'z', 'ر' => 'r', 'ژ' => ';', 'ش' => '$', 'غ' | 'ق' => 'q', 'ف' => 'f', 'ک' | 'ك' => 'k',
        'گ' => 'g', 'ل' => 'l', 'م' => 'm', 'ن' => 'n',
        _ => return None,
    })
}

// Doubled consonants collapse (tashdid, and a word ending where the next begins).
fn collapsed(chars: impl Iterator<Item = char>) -> Vec<char> {
    let mut out: Vec<char> = Vec::new();
    for c in chars {
        if out.last() != Some(&c) {
            out.push(c);
        }
    }
    out
}

fn text_skeleton(text: &str) -> Vec<char> {
    collapsed(text.chars().filter_map(script_consonant))
}

fn phoneme_skeleton(ph: &str) -> Vec<char> {
    let ph = ph.replace("sh", "$").replace("zh", ";").replace("ch", "c").replace("kh", "x");
    collapsed(ph.chars().filter(|c| "bptsjcxdzr;$qfkglmn".contains(*c)))
}

/// Consonants the phonemes lack or add compared with the text: 0 for a faithful reading.
fn skeleton_misses(text: &str, ph: &str) -> usize {
    if text.chars().any(|c| c.is_ascii_alphabetic()) {
        return 0;
    }
    let a = text_skeleton(text);
    let b = phoneme_skeleton(ph);
    let mut sm = crate::difflib::SequenceMatcher::new(&a, &b, false);
    let same: usize = sm.get_matching_blocks().iter().map(|m| m.2).sum();
    a.len().max(b.len()) - same
}

/// As many consonants as may be said of a text: hardly more than it has. A reading with more of them is wrong, whatever comes after.
/// (The tanvin of «کاملاً» is said with an «n»; one word alone goes on for a few rounds, which are then folded into one; a figure or a
/// Latin letter is said with sounds of its own, so nothing can be told.)
fn most_consonants(text: &str) -> Option<usize> {
    if text.chars().any(|c| c.is_ascii_alphabetic() || c.is_numeric()) {
        return None;
    }
    let own = text_skeleton(text).len() + text.chars().filter(|c| matches!(c, '\u{64b}'..='\u{64d}')).count();
    Some(if split_ws(text).len() > 1 { own + own / 4 + 8 } else { 4 * own + 12 })
}

/// The model often reads «هفده» (17) as "haftad" (70): one consonant off, but a different
/// number. When the text has هفده and no هفتاد, every "haftad" in the output is hefdah.
fn fix_seventeen(text: &str, raw: &str) -> String {
    let has = |w: &str| split_ws(text).iter().any(|x| x.trim_matches(|c: char| !c.is_alphabetic()) == w);
    if !has("هفده") || has("هفتاد") {
        return raw.to_string();
    }
    split_ws(raw)
        .iter()
        .map(|w| match w.strip_prefix("h/ft/d").or_else(|| w.strip_prefix("haftad")) {
            Some(rest) if rest.is_empty() || rest.starts_with('e') || rest.starts_with('1') => format!("hefd/h{rest}"),
            _ => w.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The model sometimes spells ق/غ the Finglish way, "gh", which the voice says as g+h («اعتقادات» → e'teghadat).
/// A real g+h only meets at a «ها» suffix (سنگ‌ها sanghA), so every other "gh" becomes q when the text has ق or غ.
/// When no گ stands before a ه in the text, there is no such suffix at all («رفقای» → rofaghAye is q too).
fn fix_gh(text: &str, raw: &str) -> String {
    if !text.contains(['ق', 'غ']) || !raw.contains("gh") {
        return raw.to_string();
    }
    let g_then_h = text.contains("گه") || text.contains("گ\u{200c}ه");
    split_ws(raw)
        .iter()
        .map(|w| {
            let mut out = String::new();
            let mut rest = *w;
            while let Some(i) = rest.find("gh") {
                let after = &rest[i + 2..];
                let suffix = g_then_h && after.starts_with('a') && {
                    let tail = &after[1..];
                    tail.is_empty() || tail.starts_with(['y', 'i', '$', 'm', '1'])
                };
                out.push_str(&rest[..i]);
                out.push_str(if suffix { "gh" } else { "q" });
                rest = after;
            }
            out.push_str(rest);
            out
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// G2P_PRON_FIX for one word; a word with a marked ezafe («فقدانِ» foqdAne1) is fixed by its bare form.
fn pron_fix(w: &str) -> String {
    if let Some(v) = lookup(G2P_PRON_FIX, w) {
        return v.to_string();
    }
    let bare = w.strip_suffix("ye1").filter(|b| b.ends_with(['A', 'u', 'i', 'o', 'e'])).or_else(|| w.strip_suffix("e1"));
    if let Some(v) = bare.and_then(|b| lookup(G2P_PRON_FIX, b))
        && !v.contains(' ') && !v.ends_with('1') {
        return format!("{v}{}", if v.ends_with(['A', 'u', 'i', 'o', 'e']) { "ye1" } else { "e1" });
    }
    w.to_string()
}

/// skeleton_misses for finished phonemes (S for sh, C for ch), as the lexicon layer holds them.
pub fn phoneme_misses(text: &str, ph: &str) -> usize {
    skeleton_misses(text, &ph.replace('S', "$").replace('C', "c"))
}

/// A window whose phonemes drop, double or swallow a word (two or more consonants off).
const BAD_MISSES: usize = 2;

/// What the decoder with a memory (tools/build_g2p_memory.py) keeps from one step to the next: the input, and the output that fills it
const MEMORY: [(&str, &str); 8] = [("past_k0", "transpose_1"), ("past_v0", "transpose_2"), ("past_k1", "transpose_9"), ("past_v1", "transpose_10"),
    ("past_ck0", "transpose_5"), ("past_cv0", "transpose_6"), ("past_ck1", "transpose_13"), ("past_cv1", "transpose_14")];

fn spelled(ids: &[i64]) -> String {
    String::from_utf8_lossy(&ids.iter().filter(|i| (3..=258).contains(*i)).map(|&i| (i - 3) as u8).collect::<Vec<u8>>()).into_owned()
}

/// The place of the greatest number, the first of equals
fn likeliest(scores: &[f32]) -> i64 {
    let mut best = 0;
    for (i, x) in scores.iter().enumerate() {
        if *x > scores[best] {
            best = i;
        }
    }
    best as i64
}

/// Has the model lost its way? (a true reading takes at most three steps for a letter, which is two bytes)
fn gone_round(dec: &[i64], letters: usize, most: Option<usize>) -> bool {
    dec.len().is_multiple_of(16) && most.is_some_and(|most| dec.len() > 3 * letters + 40 || phoneme_skeleton(&spelled(dec)).len() > most)
}

impl OnnxG2P {
    pub fn new(dir: &Path) -> ort::Result<Self> {
        // Tiny ByT5 G2P runs ~100 autoregressive steps/sentence; 1 intra-op thread on mobile avoids
        // cross-core barrier synchronization and contention with concurrent FlowLM/Mimi workers.
        let threads = if cfg!(shell) { Some(1) } else { Some(4) };
        Ok(OnnxG2P {
            enc: onnx::session(&dir.join("g2p_encoder.onnx"), threads)?,
            dec: onnx::session(&dir.join("g2p_decoder.onnx"), threads)?,
            dec_memory: Some(dir.join("g2p_decoder_memory.onnx")).filter(|f| f.is_file() && std::env::var_os("KHANA_G2P_NO_MEMORY").is_none()).map(|f| onnx::session(&f, Some(1))).transpose()?,
            max_len: 512,
            memo: Mutex::new(HashMap::new()),
            pieces: Mutex::new(HashMap::new()),
        })
    }

    pub fn clear_memo(&self) {
        self.memo.lock().unwrap().clear();
        self.pieces.lock().unwrap().clear();
    }

    /// The sounds of a piece of text, and whether the model lost its way: now and then it says the same words over and over, up to
    /// its last step (five seconds on a Mac, and far longer on a phone).
    fn decode_greedy(&self, text: &str) -> (String, bool) {
        if let Some(known) = self.pieces.lock().unwrap().get(text) {
            return known.clone();
        }
        let said = self.decode_steps(text);
        let mut m = self.pieces.lock().unwrap();
        if m.len() > 4000 {
            m.clear();
        }
        m.insert(text.to_string(), said.clone());
        said
    }

    fn decode_steps(&self, text: &str) -> (String, bool) {
        let ids: Vec<i64> = text.bytes().map(|b| b as i64 + 3).collect();
        if ids.is_empty() {
            return (String::new(), false);
        }
        let most = most_consonants(text);
        let n = ids.len();
        let enc_out = self.enc.run(ort::inputs!["input_ids" => ort::Tensor::from_array(([1usize, n], ids)).unwrap()].unwrap()).unwrap();
        let (eshape, edata) = enc_out[0].try_extract_raw_tensor::<f32>().unwrap();
        let eshape: Vec<usize> = eshape.iter().map(|x| *x as usize).collect();
        let enc_hidden: ort::DynValue = ort::Tensor::from_array((eshape, edata.to_vec())).unwrap().into_dyn();
        drop(enc_out);
        let mut dec: Vec<i64> = vec![0];
        let mut lost = false;
        if let Some(session) = &self.dec_memory {
            let mut hidden = enc_hidden;
            let mut kept: Vec<ort::DynValue> = MEMORY.iter().map(|_| crate::tts::tensor_f32(vec![1, 6, 0, 64], Vec::new())).collect();
            for _ in 0..self.max_len {
                if gone_round(&dec, n, most) {
                    lost = true;
                    break;
                }
                let newest: ort::DynValue = ort::Tensor::from_array(([1usize, 1], vec![dec[dec.len() - 1]])).unwrap().into_dyn();
                let mut feeds = vec![("decoder_input_ids", ort::SessionInputValue::from(newest)), ("encoder_hidden", ort::SessionInputValue::from(hidden))];
                feeds.extend(MEMORY.iter().zip(kept.drain(..)).map(|(name, value)| (name.0, ort::SessionInputValue::from(value))));
                let mut out = session.run(feeds).unwrap();
                let best = likeliest(out["logits"].try_extract_raw_tensor::<f32>().unwrap().1);
                kept.extend(MEMORY.iter().map(|name| out.remove(name.1).unwrap()));
                if best == 1 {
                    break;
                }
                dec.push(best);
                hidden = crate::tts::tensor_f32(vec![1, 0, 512], Vec::new());
            }
            return (spelled(&dec), lost);
        }
        for _ in 0..self.max_len {
            if gone_round(&dec, n, most) {
                lost = true;
                break;
            }
            let dec_in: ort::DynValue = ort::Tensor::from_array(([1usize, dec.len()], dec.clone())).unwrap().into_dyn();
            let out = self
                .dec
                .run(vec![
                    ("decoder_input_ids", ort::SessionInputValue::from(dec_in)),
                    // (an ort `view()` adds a reference it never gives back, so the encoder output of every
                    // decoded piece of text stayed in memory for good: ~170 MB per hour of exported audio)
                    ("encoder_hidden", enc_hidden.view().try_upgrade().map(ort::SessionInputValue::from).unwrap_or_else(ort::SessionInputValue::from)),
                ])
                .unwrap();
            let (shape, logits) = out[0].try_extract_raw_tensor::<f32>().unwrap();
            let v = *shape.last().unwrap() as usize;
            let last = &logits[logits.len() - v..];
            let best = likeliest(last);
            if best == 1 {
                break;
            }
            dec.push(best);
        }
        (spelled(&dec), lost)
    }

    /// Decode a window; when its phonemes miss or add a word, decode its halves apart (and a
    /// lone word in other spellings) and keep whichever reading follows the text closest.
    fn decode_checked(&self, w: &str) -> (String, usize) {
        let (out, lost) = self.decode_window(w);
        let misses = skeleton_misses(w, &out);
        if std::env::var_os("KHANA_G2P_TRACE").is_some() {
            eprintln!("G2PWIN {misses} | {w} | {out} | {:?} {:?}", text_skeleton(w).iter().collect::<String>(), phoneme_skeleton(&out).iter().collect::<String>());
        }
        if misses < BAD_MISSES && !lost {
            return (out, misses);
        }
        let words = split_ws(w);
        let mut best = (out, misses);
        if words.len() > 1 {
            // cut before a joining word when one is near the middle, so ezafe chains stay whole
            let mid = words.len() / 2;
            let cut = (1..words.len()).filter(|&i| G2P_G2P_CUT_WORDS.contains(&words[i])).min_by_key(|&i| i.abs_diff(mid)).filter(|&i| i.abs_diff(mid) <= mid / 2 + 1).unwrap_or(mid);
            let (l, lm) = self.decode_checked(&words[..cut].join(" "));
            let (r, rm) = self.decode_checked(&words[cut..].join(" "));
            if lost || lm + rm < best.1 {
                best = (format!("{l} {r}"), lm + rm);
            }
        } else {
            for alt in [w.replace('\u{200c}', " "), w.replace('\u{200c}', "")] {
                if alt == w {
                    continue;
                }
                let o = self.decode_window(&alt).0;
                let m = skeleton_misses(w, &o);
                if m < best.1 && split_ws(&o).len() <= input_pieces(w).max(1) {
                    best = (o, m);
                }
            }
        }
        if std::env::var_os("KHANA_G2P_DEBUG").is_some() {
            eprintln!("G2PFIX {misses}->{} | {w} | {}", best.1, best.0);
        }
        best
    }

    fn decode_window(&self, w: &str) -> (String, bool) {
        let out = self.decode_greedy(w);
        if repeated_short(w, &out.0)
            && let Some(bare) = without_final_marks(w) {
            let again = self.decode_greedy(bare);
            if split_ws(&again.0).len() < split_ws(&out.0).len() {
                return again;
            }
        }
        out
    }

    pub fn phonemise(&self, text: &str, keep_ezafe: bool) -> Result<String, String> {
        let t = transliterate_text(text);
        let t = normalize_for_model(&t)?;
        let t = t.replace(['؟', '?', ':'], "");
        if let Some(cached) = self.memo.lock().unwrap().get(&t).cloned() {
            return Ok(if keep_ezafe { cached } else { cached.replace('1', "") });
        }
        let raw = g2p_windows(&t).iter().map(|w| self.decode_checked(w).0).collect::<Vec<_>>().join(" ");
        let raw = fix_seventeen(&t, &raw);
        let raw = fix_gh(&t, &raw);
        let out = translate_map(&raw, TO_PHONEMES);
        let out = split_ws(&out).iter().map(|w| pron_fix(w)).collect::<Vec<_>>().join(" ");
        {
            let mut m = self.memo.lock().unwrap();
            if m.len() > 24000 {
                m.clear();
            }
            m.insert(t, out.clone());
        }
        Ok(if keep_ezafe { out } else { out.replace('1', "") })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_that_goes_round_and_round_is_told_from_a_true_one() {
        for (text, said) in [
            ("تجربه‌ی زیسته‌ی طبقه‌ی کارگر", "tajrobeye1 zisteye1 tabaqeye1 kArgar"),
            ("کاملاً حتماً", "kAmelan hatman"),
            ("سلام", "salAm"),
        ] {
            let most = most_consonants(text).unwrap();
            assert!(phoneme_skeleton(said).len() <= most, "{text} is taken for a round");
            assert!(phoneme_skeleton(&[said; 12].join(" ")).len() > most, "{text} may go on for ever");
        }
        // (how a figure or a Latin letter is said cannot be told from its letters)
        assert_eq!((most_consonants("سال ۱۳۵۷"), most_consonants("کتاب PDF")), (None, None));
    }
}

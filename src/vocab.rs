
use crate::pyre::*;
use crate::spm::SentencePiece;
use crate::pyre::{QuickMap, QuickSet};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

static MODELS: OnceLock<PathBuf> = OnceLock::new();
static LOCK_ENV_OVERRIDES: AtomicBool = AtomicBool::new(false);

/// Disables environment-variable path/model overrides (`KHANA_MODELS`, `KHANA_TRANSLATE_MODEL`, `KHANA_LIBRARY_DIR`)
/// in packaged GUI applications so an untrusted launcher environment cannot redirect models or exports.
pub fn lock_env_overrides() {
    LOCK_ENV_OVERRIDES.store(true, Ordering::SeqCst);
}

pub fn env_overrides_allowed() -> bool {
    !LOCK_ENV_OVERRIDES.load(Ordering::SeqCst)
}

pub fn set_models_dir(p: PathBuf) {
    let _ = MODELS.set(p);
}

#[cfg(not(shell))]
pub fn web_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    if let Some(d) = exe.parent() {
        let w = d.join("web");
        if w.is_dir() {
            return w;
        }
    }
    if let Some(c) = exe.parent().and_then(|p| p.parent()) {
        let w = c.join("Resources/web");
        if w.is_dir() {
            return w;
        }
    }
    dev_root().join("web")
}

#[cfg(not(shell))]
pub fn dev_root() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.ancestors()
        .find(|d| d.file_name().is_some_and(|n| n == "target"))
        .and_then(|t| t.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| {
            if cfg!(any(debug_assertions, test)) {
                std::env::current_dir().unwrap_or_default()
            } else {
                exe.parent().map(std::path::Path::to_path_buf).unwrap_or_default()
            }
        })
}

#[cfg(shell)]
pub fn web_dir() -> PathBuf {
    crate::platform::web_dir()
}

pub fn shared_models_dir() -> PathBuf {
    crate::platform::data_dir().join("models")
}

fn has_tts_model(dir: &std::path::Path) -> bool {
    dir.join("parsigo/model/onnx/flow_lm_step.onnx").is_file()
}

pub fn models_dir() -> &'static PathBuf {
    MODELS.get_or_init(|| {
        if env_overrides_allowed()
            && let Ok(p) = std::env::var("KHANA_MODELS") {
            return PathBuf::from(p);
        }
        let exe = std::env::current_exe().unwrap_or_default();
        if let Some(d) = exe.parent() {
            let m = d.join("models");
            if has_tts_model(&m) {
                return m;
            }
        }
        if let Some(c) = exe.parent().and_then(|p| p.parent()) {
            let r = c.join("Resources/models");
            if has_tts_model(&r) {
                return r;
            }
        }
        #[cfg(not(shell))]
        {
            let shared = shared_models_dir();
            if has_tts_model(&shared) {
                return shared;
            }
        }
        if let Some(d) = exe.parent() {
            let m = d.join("models");
            if m.is_dir() {
                return m;
            }
        }
        if let Some(c) = exe.parent().and_then(|p| p.parent()) {
            let r = c.join("Resources/models");
            if r.is_dir() {
                return r;
            }
        }
        #[cfg(not(shell))]
        return dev_root().join("models");
        #[cfg(shell)]
        PathBuf::from("models")
    })
}

pub fn asr_dir() -> PathBuf {
    models_dir().join("asr/vosk-model-small-fa-0.5")
}

/// Hy-MT3, the translator the full apps carry
pub const HY_MT: &str = "hy-mt3-1.8b";

fn has_translator(dir: &std::path::Path) -> bool {
    dir.join("model.bin").is_file() || crate::ffi::llm::usable(dir)
}

fn resolve_translate_in_dirs(dirs: &[PathBuf]) -> PathBuf {
    let asked = if env_overrides_allowed() {
        std::env::var("KHANA_TRANSLATE_MODEL")
            .ok()
            .filter(|n| !n.is_empty() && !n.contains('/') && !n.contains('\\') && !n.contains("..") && !n.chars().any(|c| c.is_control()))
    } else {
        None
    };
    let names: Vec<&str> = match &asked {
        Some(name) => vec![name],
        None => vec![HY_MT, "nllb-200-3.3B", "nllb-200-1.3B", "nllb-200-600M"],
    };
    for name in &names {
        for dir in dirs {
            let cand = dir.join(name);
            if has_translator(&cand) {
                return cand;
            }
        }
    }
    dirs.first().cloned().unwrap_or_default().join(names[names.len() - 1])
}

pub fn translate_dir() -> PathBuf {
    #[cfg(not(shell))]
    let dirs = vec![models_dir().join("translate"), shared_models_dir().join("translate")];
    #[cfg(shell)]
    let dirs = vec![models_dir().join("translate")];
    resolve_translate_in_dirs(&dirs)
}

pub fn farsi_words() -> &'static QuickSet<String> {
    static W: OnceLock<QuickSet<String>> = OnceLock::new();
    W.get_or_init(|| read_fst_symbols(&asr_dir().join("graph/Gr.fst")).unwrap_or_default())
}

fn read_fst_symbols(path: &std::path::Path) -> Option<QuickSet<String>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut d = Vec::new();
    f.by_ref().take(12_000_000).read_to_end(&mut d).ok()?;
    let i32_at = |p: usize| -> Option<i32> { Some(i32::from_le_bytes(d.get(p..p + 4)?.try_into().ok()?)) };
    let i64_at = |p: usize| -> Option<i64> { Some(i64::from_le_bytes(d.get(p..p + 8)?.try_into().ok()?)) };
    let mut p = 4usize;
    for _ in 0..2 {
        p += 4 + i32_at(p)? as usize;
    }
    p += 4 + 4 + 8 + 8 * 3;
    p += 4;
    p += 4 + i32_at(p)? as usize + 8;
    let size = i64_at(p)?;
    p += 8;
    let mut words = QuickSet::with_capacity_and_hasher(size as usize, Default::default());
    for _ in 0..size {
        let n = i32_at(p)? as usize;
        let raw = d.get(p + 4..p + 4 + n)?;
        let s = String::from_utf8_lossy(raw).replace(['\u{fffd}', '\u{200c}'], "");
        words.insert(s);
        p += 4 + n + 8;
    }
    Some(words)
}

pub struct WordCost {
    pub cost: f32,
    pub spelling: Option<Box<str>>,
}

pub fn word_costs() -> &'static QuickMap<Box<str>, WordCost> {
    static W: OnceLock<QuickMap<Box<str>, WordCost>> = OnceLock::new();
    W.get_or_init(|| read_unigram_costs(&asr_dir().join("graph/Gr.fst")).unwrap_or_default())
}

fn read_unigram_costs(path: &std::path::Path) -> Option<QuickMap<Box<str>, WordCost>> {
    let d = std::fs::read(path).ok()?;
    let bytes = |p: usize, n: usize| d.get(p..p.checked_add(n)?);
    let i32_at = |p: usize| -> Option<i32> { Some(i32::from_le_bytes(bytes(p, 4)?.try_into().ok()?)) };
    let i64_at = |p: usize| -> Option<i64> { Some(i64::from_le_bytes(bytes(p, 8)?.try_into().ok()?)) };
    let u64_at = |p: usize| -> Option<u64> { Some(u64::from_le_bytes(bytes(p, 8)?.try_into().ok()?)) };
    let f32_at = |p: usize| -> Option<f32> { Some(f32::from_le_bytes(bytes(p, 4)?.try_into().ok()?)) };
    let len_at = |p: usize| -> Option<usize> { usize::try_from(i32_at(p)?).ok() };
    let mut p = 4usize;
    let fst_type = std::str::from_utf8(bytes(p + 4, len_at(p)?)?).ok()?;
    if fst_type != "ngram" {
        return None;
    }
    for _ in 0..2 {
        p += 4 + len_at(p)?;
    }
    let flags = i32_at(p + 4)?;
    p += 4 + 4 + 8 + 8 * 3;
    let mut names: QuickMap<i64, String> = QuickMap::default();
    for table in 0..2 {
        if flags & (1 << table) == 0 {
            continue;
        }
        p += 4;
        p += 4 + len_at(p)? + 8;
        let size = i64_at(p)?;
        p += 8;
        for _ in 0..size {
            let n = len_at(p)?;
            let key = i64_at(p + 4 + n)?;
            if table == 0 {
                names.insert(key, String::from_utf8_lossy(bytes(p + 4, n)?).replace('\u{fffd}', ""));
            }
            p += 4 + n + 8;
        }
    }
    let ns = usize::try_from(u64_at(p)?).ok()?;
    let nf = usize::try_from(u64_at(p + 8)?).ok()?;
    let nfin = usize::try_from(u64_at(p + 16)?).ok()?;
    p += 24;
    let words64 = |bits: usize| bits.div_ceil(64) * 8;
    p += words64(ns * 2 + 1);
    let future = p;
    p += words64(nf + ns + 1) + words64(ns);
    p += (ns + 1) * 4;
    let future_words = p;
    p += nf * 4 + (ns + 1) * 4 + nfin * 4;
    let future_probs = p;
    if future_probs + (nf + 1) * 4 != d.len() {
        return None;
    }
    let bit = |i: usize| -> Option<bool> { Some((u64_at(future + i / 64 * 8)? >> (i % 64)) & 1 == 1) };
    if bit(0)? {
        return None;
    }
    let mut out: QuickMap<Box<str>, WordCost> = QuickMap::default();
    let mut i = 0usize;
    while i < nf && bit(1 + i)? {
        let name = names.get(&(i32_at(future_words + i * 4)? as i64));
        let cost = f32_at(future_probs + i * 4)?;
        if let Some(name) = name.filter(|n| !n.is_empty() && !n.starts_with('<') && !n.starts_with('#')) {
            let key = name.replace('\u{200c}', "");
            let spelling = (key != *name).then(|| name.as_str().into());
            let e = out.entry(key.into()).or_insert(WordCost { cost: f32::INFINITY, spelling: None });
            if cost < e.cost {
                *e = WordCost { cost, spelling };
            }
        }
        i += 1;
    }
    Some(out)
}

/// The speech model's word pairs: how likely a word is after another (-ln P), with the model's own backoff.
/// Read from the same n-gram file as the single-word costs: each one-word context is a child of the root of its
/// context tree, and each context lists the words that may follow it, sorted, with their costs
pub struct WordPairs {
    labels: QuickMap<Box<str>, u32>,
    after: QuickMap<u32, u32>,
    zeros: Vec<u32>,
    words: Vec<u32>,
    costs: Vec<f32>,
    backoff: Vec<f32>,
}

impl WordPairs {
    fn label(&self, w: &str) -> Option<u32> {
        self.labels.get(w).or_else(|| self.labels.get(w.replace('\u{200c}', "").as_str())).copied()
    }

    fn find(&self, state: usize, word: u32) -> Option<f32> {
        let (a, b) = (*self.zeros.get(state)? as usize, *self.zeros.get(state + 1)? as usize);
        let off = a - state;
        let list = self.words.get(off..off + (b - a - 1))?;
        list.binary_search(&word).ok().map(|i| self.costs[off + i])
    }

    /// The cost of a word on its own; None for a word the model lacks
    pub fn alone(&self, w: &str) -> Option<f32> {
        self.find(0, self.label(w)?)
    }

    /// The cost of `next` after `prev` (its own cost after the backoff when the pair was never seen)
    pub fn after(&self, prev: &str, next: &str) -> Option<f32> {
        let n = self.label(next)?;
        let alone = self.find(0, n)?;
        let Some(state) = self.label(prev).and_then(|p| self.after.get(&p)).map(|s| *s as usize) else {
            return Some(alone);
        };
        Some(self.find(state, n).unwrap_or(self.backoff.get(state).copied().unwrap_or(0.0) + alone))
    }

    /// The likeliest words after `prev`, for checking the reader
    pub fn likeliest_after(&self, prev: &str, k: usize) -> Vec<(String, f32)> {
        let names: QuickMap<u32, &str> = self.labels.iter().map(|(w, l)| (*l, &**w)).collect();
        let Some(state) = self.label(prev).and_then(|p| self.after.get(&p)).map(|s| *s as usize) else { return vec![] };
        let (a, b) = (self.zeros[state] as usize, self.zeros[state + 1] as usize);
        let off = a - state;
        let mut v: Vec<(String, f32)> = (off..off + (b - a - 1)).map(|i| (names.get(&self.words[i]).unwrap_or(&"?").to_string(), self.costs[i])).collect();
        v.sort_by(|x, y| x.1.total_cmp(&y.1));
        v.truncate(k);
        v
    }
}

pub fn word_pairs() -> Option<&'static WordPairs> {
    static W: OnceLock<Option<WordPairs>> = OnceLock::new();
    W.get_or_init(|| read_word_pairs(&asr_dir().join("graph/Gr.fst"))).as_ref()
}

fn read_word_pairs(path: &std::path::Path) -> Option<WordPairs> {
    let d = std::fs::read(path).ok()?;
    let bytes = |p: usize, n: usize| d.get(p..p.checked_add(n)?);
    let i32_at = |p: usize| -> Option<i32> { Some(i32::from_le_bytes(bytes(p, 4)?.try_into().ok()?)) };
    let i64_at = |p: usize| -> Option<i64> { Some(i64::from_le_bytes(bytes(p, 8)?.try_into().ok()?)) };
    let u64_at = |p: usize| -> Option<u64> { Some(u64::from_le_bytes(bytes(p, 8)?.try_into().ok()?)) };
    let len_at = |p: usize| -> Option<usize> { usize::try_from(i32_at(p)?).ok() };
    let mut p = 4usize;
    if std::str::from_utf8(bytes(p + 4, len_at(p)?)?).ok()? != "ngram" {
        return None;
    }
    for _ in 0..2 {
        p += 4 + len_at(p)?;
    }
    let flags = i32_at(p + 4)?;
    p += 4 + 4 + 8 + 8 * 3;
    let mut labels: QuickMap<Box<str>, u32> = QuickMap::default();
    for table in 0..2 {
        if flags & (1 << table) == 0 {
            continue;
        }
        p += 4;
        p += 4 + len_at(p)? + 8;
        let size = i64_at(p)?;
        p += 8;
        for _ in 0..size {
            let n = len_at(p)?;
            let key = i64_at(p + 4 + n)?;
            if table == 0 {
                let name = String::from_utf8_lossy(bytes(p + 4, n)?).to_string();
                if !name.is_empty() {
                    labels.entry(name.replace('\u{200c}', "").into()).or_insert(key as u32);
                    labels.entry(name.into()).or_insert(key as u32);
                }
            }
            p += 4 + n + 8;
        }
    }
    let ns = usize::try_from(u64_at(p)?).ok()?;
    let nf = usize::try_from(u64_at(p + 8)?).ok()?;
    let nfin = usize::try_from(u64_at(p + 16)?).ok()?;
    p += 24;
    let words64 = |bits: usize| bits.div_ceil(64) * 8;
    let context = p;
    p += words64(ns * 2 + 1);
    let future = p;
    p += words64(nf + ns + 1) + words64(ns);
    let context_words = p;
    p += (ns + 1) * 4;
    let future_words = p;
    p += nf * 4;
    let backoffs = p;
    p += (ns + 1) * 4 + nfin * 4;
    let future_probs = p;
    if future_probs + (nf + 1) * 4 != d.len() {
        return None;
    }
    let bit = |base: usize, i: usize| -> Option<bool> { Some((u64_at(base + i / 64 * 8)? >> (i % 64)) & 1 == 1) };
    let mut zeros = Vec::with_capacity(ns + 1);
    for i in 0..nf + ns + 1 {
        if !bit(future, i)? {
            zeros.push(i as u32);
        }
    }
    // the root's children: the bits between the context tree's first and second zero; a child at bit `pos` is
    // state `pos - 1` (one zero before it), and that state's word is the context word of the same number
    let mut first = None;
    let mut after = QuickMap::default();
    for i in 0..ns * 2 + 1 {
        if !bit(context, i)? {
            if first.is_some() {
                break;
            }
            first = Some(i);
        } else if first.is_some() {
            let state = i - 1;
            after.insert(i32_at(context_words + state * 4)? as u32, state as u32);
        }
    }
    let words = (0..nf).map(|i| i32_at(future_words + i * 4).map(|x| x as u32)).collect::<Option<Vec<u32>>>()?;
    let f32_at = |p: usize| -> Option<f32> { Some(f32::from_le_bytes(bytes(p, 4)?.try_into().ok()?)) };
    let costs = (0..nf).map(|i| f32_at(future_probs + i * 4)).collect::<Option<Vec<f32>>>()?;
    let backoff = (0..ns + 1).map(|i| f32_at(backoffs + i * 4)).collect::<Option<Vec<f32>>>()?;
    Some(WordPairs { labels, after, zeros, words, costs, backoff })
}

pub fn in_vocab(w: &str) -> bool {
    farsi_words().contains(&w.replace('\u{200c}', ""))
}


pub fn cmu() -> &'static QuickMap<String, Vec<String>> {
    static C: OnceLock<QuickMap<String, Vec<String>>> = OnceLock::new();
    C.get_or_init(|| {
        let mut m: QuickMap<String, Vec<String>> = QuickMap::default();
        let Ok(text) = std::fs::read_to_string(models_dir().join("cmudict.dict")) else { return m };
        for line in text.lines() {
            let line = strip(line);
            let line = line.split('#').next().unwrap_or("");
            let parts = split_ws(line);
            if parts.is_empty() {
                continue;
            }
            let word = sub(r"\(\d+\)$", "", parts[0]);
            m.entry(word).or_insert_with(|| parts[1..].iter().map(|s| s.to_string()).collect());
        }
        m
    })
}

const ARPA: &[(&str, &str)] = &[
    ("AA", "A"), ("AE", "a"), ("AH", "a"), ("AO", "o"), ("AW", "Av"), ("AY", "Ay"), ("EH", "e"), ("ER", "er"),
    ("EY", "ey"), ("IH", "i"), ("IY", "i"), ("OW", "o"), ("OY", "oy"), ("UH", "u"), ("UW", "u"),
    // («th» as Persian writes it: «Thatcher» تاچر, «Smith» اسمیت, «mother» مادر)
    ("B", "b"), ("CH", "C"), ("D", "d"), ("DH", "d"), ("F", "f"), ("G", "g"), ("HH", "h"), ("JH", "j"),
    ("K", "k"), ("L", "l"), ("M", "m"), ("N", "n"), ("NG", "ng"), ("P", "p"), ("R", "r"), ("S", "s"),
    ("SH", "S"), ("T", "t"), ("TH", "t"), ("V", "v"), ("W", "v"), ("Y", "y"), ("Z", "z"), ("ZH", ";"),
];

pub fn english_ph() -> &'static Mutex<HashSet<String>> {
    static E: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(HashSet::new()))
}

pub fn clear_english_ph() {
    crate::ffi::wipe::set(&mut english_ph().lock().unwrap_or_else(|e| e.into_inner()));
}

pub fn english_phonemes(word: &str) -> Option<String> {
    let w = word.to_lowercase().replace('’', "'");
    let c = cmu();
    let prons = c.get(&w).or_else(|| c.get(&sub(r"'s$", "", &w)))?;
    let mut out = String::new();
    for ph in prons {
        let base = ph.trim_end_matches(|c| "012".contains(c));
        let stress = &ph[base.len()..];
        let mut sound: String = if base == "AH" && stress == "0" {
            "e".into()
        } else {
            ARPA.iter().find(|(k, _)| *k == base).map(|(_, v)| v.to_string()).unwrap_or_default()
        };
        if out.is_empty() && ["a", "e", "o", "i", "u", "A"].iter().any(|v| sound.starts_with(v)) {
            sound = format!("?{sound}");
        }
        out.push_str(&sound);
    }
    if out.is_empty() {
        return None;
    }
    let mut seen = english_ph().lock().unwrap_or_else(|e| e.into_inner());
    if seen.len() < 4096 {
        seen.insert(out.clone());
    }
    Some(out)
}

pub fn set_source_lang(lang: &str) {
    SOURCE_DUTCH.store(lang == "nl", std::sync::atomic::Ordering::Relaxed);
}
static SOURCE_DUTCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn source_is_dutch() -> bool {
    SOURCE_DUTCH.load(std::sync::atomic::Ordering::Relaxed)
}

static FINGLISH_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_finglish(on: bool) {
    FINGLISH_MODE.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn is_finglish() -> bool {
    FINGLISH_MODE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Names a Persian book writes as they are said in their own language (فوکو, سارتر, لوکاچ, نیچه), not as an English
/// dictionary says them («Foucault», «Lukács»), and acronyms read as words (ناتو)
const NAMES: &[(&str, &str)] = &[
    ("adorno", "?Adorno"), ("althusser", "?Altuser"), ("bakunin", "bAkunin"), ("barthes", "bArt"), ("beauvoir", "bovvAr"),
    ("bourdieu", "burdiyo"), ("brecht", "bereSt"), ("bukharin", "buxArin"), ("camus", "kAmu"), ("castro", "kAstro"),
    ("chekhov", "Cexof"), ("deleuze", "doluz"), ("derrida", "deridA"), ("descartes", "dekArt"), ("dostoevsky", "dAstAyefski"),
    ("dostoyevsky", "dAstAyefski"), ("engels", "?engels"), ("foucault", "fuko"), ("freud", "froyd"), ("goethe", "gote"),
    ("gogol", "gogol"), ("gorky", "gorki"), ("gramsci", "grAmSi"), ("guevara", "gevArA"), ("habermas", "hAbermAs"),
    ("hegel", "hegel"), ("heidegger", "hAydeger"), ("horkheimer", "horkhAymer"), ("husserl", "huserl"), ("jacques", ";Ak"),
    ("jean", ";An"), ("jung", "yung"), ("kafka", "kAfkA"), ("kropotkin", "kropotkin"), ("lacan", "lAkAn"), ("lenin", "lenin"),
    ("liebknecht", "libkneSt"), ("lorca", "lorkA"), ("lukacs", "lukAC"), ("luxemburg", "lokzAmburg"), ("mao", "mA?o"),
    ("marcuse", "mArkuze"), ("marx", "mArks"), ("montesquieu", "monteskiyo"), ("nasa", "nAsA"), ("nato", "nAto"), ("imei", "?Ay ?em ?i ?Ay"), ("khan", "xAn"), ("vanadium", "vanAdiyom"),
    ("neruda", "nerudA"), ("nietzsche", "niCe"), ("opec", "?opek"), ("picasso", "pikAso"), ("plekhanov", "plexAnof"),
    ("proudhon", "prudon"), ("pushkin", "puSkin"), ("rousseau", "ruso"), ("sartre", "sArtr"), ("savak", "sAvAk"),
    ("schiller", "Siler"), ("stalin", "?estAlin"), ("theodor", "te?odor"), ("tolstoy", "tolstoy"), ("trotsky", "torotski"),
    ("unicef", "yunisef"), ("voltaire", "volter"),
    ("epub", "?ipAb"), ("docx", "dAks"), ("pptx", "pAvrpoynt"), ("wav", "vev"), ("mp3", "?empitri"), ("ocr", "?osi?Ar"),
];

/// The English names of the letters, as a Persian reader says them («بی بی سی»)
const LETTERS: [&str; 26] = ["?ey", "bi", "si", "di", "?i", "?ef", "ji", "?eC", "?Ay", "jey", "key", "?el", "?em", "?en", "?o", "pi", "kyu", "?Ar",
    "?es", "ti", "yu", "vi", "dAbelyu", "?eks", "vAy", "zed"];

fn plain_latin(word: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    word.nfd().filter(|c| c.is_ascii()).collect::<String>().to_lowercase().replace('’', "'")
}

/// An English word the dictionary does not have, said from its parts: a known word with an ending or a prefix
/// («decolonization», «podcasts», «Thatcherism»), or two known words («smartphones»)
pub fn english_by_parts(word: &str) -> Option<String> {
    let w = plain_latin(word);
    if w.len() < 5 || !w.chars().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    let known = |s: &str| if s.len() >= 3 { english_phonemes(s) } else { None };
    // the stem as written, with its «e» back («producing»), or without a doubled last letter («running»)
    let stem = |s: &str| -> Option<String> {
        known(s).or_else(|| known(&format!("{s}e"))).or_else(|| {
            let b = s.as_bytes();
            (b.len() >= 4 && b[b.len() - 1] == b[b.len() - 2]).then(|| known(&s[..s.len() - 1])).flatten()
        }).or_else(|| s.strip_suffix('i').and_then(|r| known(&format!("{r}y"))))
    };
    let plural = |p: &str| -> &str {
        if p.ends_with(['s', 'z', 'S', 'C', 'j', ';']) { "iz" } else if p.ends_with(['p', 't', 'k', 'f']) { "s" } else { "z" }
    };
    const ENDINGS: &[(&str, &str)] = &[
        ("izations", "izeySenz"), ("isations", "izeySenz"), ("ization", "izeySen"), ("isation", "izeySen"), ("ments", "ments"),
        ("ment", "ment"), ("ness", "nes"), ("isms", "izemz"), ("ism", "izem"), ("ists", "ists"), ("ist", "ist"), ("ized", "Ayzd"),
        ("izes", "Ayziz"), ("ize", "Ayz"), ("ity", "eti"), ("less", "les"), ("ful", "fol"), ("ally", "ali"), ("ly", "li"), ("ing", "ing"),
        ("ers", "erz"), ("er", "er"), ("ed", ""), ("es", ""), ("s", ""),
    ];
    for (end, sound) in ENDINGS {
        let Some(s) = w.strip_suffix(end) else { continue };
        if s.len() < 3 {
            continue;
        }
        if let Some(p) = stem(s) {
            let tail = match *end {
                "s" | "es" => plural(&p).to_string(),
                "ed" => (if p.ends_with(['t', 'd']) { "id" } else if p.ends_with(['p', 'k', 'f', 's', 'S', 'C']) { "t" } else { "d" }).to_string(),
                _ => sound.to_string(),
            };
            return Some(format!("{p}{tail}"));
        }
    }
    const PREFIXES: &[(&str, &str)] = &[
        ("counter", "kAvnter"), ("inter", "?inter"), ("multi", "malti"), ("super", "super"), ("under", "?ander"), ("trans", "terans"),
        ("anti", "?Anti"), ("over", "?over"), ("post", "post"), ("self", "self"), ("semi", "semi"), ("non", "nAn"), ("neo", "ni?o"),
        ("dis", "dis"), ("pre", "pri"), ("sub", "sab"), ("de", "di"), ("re", "ri"), ("un", "?an"),
    ];
    for (pre, sound) in PREFIXES {
        let Some(rest) = w.strip_prefix(pre) else { continue };
        if rest.len() < 4 {
            continue;
        }
        if let Some(p) = english_phonemes(rest).or_else(|| english_by_parts(rest)) {
            return Some(format!("{sound}{}", p.trim_start_matches('?')));
        }
    }
    // two words: the longest known first part
    (4..=w.len() - 3).rev().find_map(|i| Some(format!("{}{}", english_phonemes(&w[..i])?, english_phonemes(&w[i..])?.trim_start_matches('?'))))
}

pub fn latin_phonemes(word: &str) -> Option<String> {
    if let Some((_, ph)) = NAMES.iter().find(|(k, _)| *k == plain_latin(word)) {
        return Some(ph.to_string());
    }
    // A short word in capitals inside Persian text is an abbreviation, said letter by letter («UN», «WHO»), unless it is
    // one of the small words of an English title in capitals
    let caps = word.chars().all(|c| c.is_ascii_uppercase());
    if caps && (2..=3).contains(&word.len()) && !["THE", "AND", "OF", "TO", "IN", "ON", "AT", "BY", "FOR", "OR", "AN", "IS", "ARE", "WAS", "NOT", "BUT", "ITS", "WAR", "MAN", "NEW", "OLD", "BIG", "RED", "ONE", "TWO", "OUR", "MY", "WE", "HE", "SHE", "YOU", "ME", "BE", "DO", "SO", "NO", "UP", "IT", "AS", "IF", "ALL", "OUT", "HOW", "WHY", "DAY", "BOY", "SEA"].contains(&word) {
        return Some(word.bytes().map(|b| LETTERS[(b - b'A') as usize]).collect::<Vec<_>>().join(""));
    }
    if is_finglish() {
        let ph = crate::phon::finglish_word_to_phonemes(word);
        if !ph.is_empty() {
            return Some(ph);
        }
    }
    let abbreviation = word.chars().count() <= 6 && word.chars().all(|c| c.is_uppercase());
    if !source_is_dutch() || abbreviation {
        return english_phonemes(word).or_else(|| if abbreviation { None } else { english_by_parts(word).or_else(|| foreign_phonemes(word)) });
    }
    let out = dutch_phonemes(word)?;
    let mut eph = english_ph().lock().unwrap_or_else(|e| e.into_inner());
    if eph.len() < 4096 {
        eph.insert(out.clone());
    }
    Some(out)
}

pub fn foreign_phonemes(word: &str) -> Option<String> {
    let mut w = String::new();
    for c in word.to_lowercase().chars() {
        match c {
            'á' | 'à' | 'â' | 'ã' | 'å' => w.push('a'),
            'ä' | 'é' | 'è' | 'ê' | 'ë' | 'ě' | 'ę' => w.push('e'),
            'í' | 'ì' | 'î' | 'ï' | 'ı' => w.push('i'),
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => w.push('o'),
            'ú' | 'ù' | 'û' | 'ü' => w.push('u'),
            'ç' | 'ś' => w.push('s'),
            'ş' | 'š' => w.push_str("sh"),
            'č' | 'ć' => w.push_str("tsch"),
            'ž' | 'ż' => w.push_str("zh"),
            'ñ' | 'ń' => w.push_str("ny"),
            'ł' => w.push('l'),
            'ß' => w.push('s'),
            'ğ' => {}
            c if c.is_ascii_lowercase() => w.push(c),
            _ => {}
        }
    }
    if w.chars().count() < 3 {
        return None;
    }
    const VOWELS: &str = "aeiouy";
    const SOUNDS: &[(&str, &str)] = &[
        ("tzsch", "C"), ("tsch", "C"), ("eau", "o"), ("sch", "S"), ("cht", "xt"), ("sci", "Si"), ("oir", "vAr"),
        ("sh", "S"), ("kh", "x"), ("zh", ";"), ("gh", "q"), ("ph", "f"), ("th", "t"), ("ck", "k"), ("qu", "k"), ("ng", "ng"),
        ("ai", "Ay"), ("ay", "Ay"), ("ei", "Ay"), ("ey", "ey"), ("ie", "i"), ("ee", "i"), ("oo", "u"), ("ou", "u"), ("au", "o"), ("eu", "o"), ("oi", "oy"),
        ("oy", "oy"), ("aa", "A"),
        ("a", "A"), ("b", "b"), ("d", "d"), ("e", "e"), ("f", "f"), ("g", "g"), ("h", "h"), ("i", "i"), ("j", "j"), ("k", "k"), ("l", "l"), ("m", "m"),
        ("n", "n"), ("o", "o"), ("p", "p"), ("q", "k"), ("r", "r"), ("s", "s"), ("t", "t"), ("u", "u"), ("v", "v"), ("w", "v"), ("x", "ks"), ("z", "z"),
    ];
    let b: Vec<char> = w.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        let rest: String = b[i..].iter().collect();
        let prev_vowel = i > 0 && VOWELS.contains(b[i - 1]);
        let next = b.get(i + 1).copied();
        let (sound, used): (String, usize) = if rest.starts_with("ch") {
            ((if i == 0 { "C" } else if prev_vowel { "x" } else { "k" }).to_string(), 2)
        } else if b[i] == 'c' {
            ((if next.is_some_and(|n| "eiy".contains(n)) { "s" } else { "k" }).to_string(), 1)
        } else if b[i] == 'y' {
            ((if next.is_some_and(|n| "aeiou".contains(n)) && !prev_vowel { "y" } else { "i" }).to_string(), 1)
        } else {
            match SOUNDS.iter().find(|(k, _)| rest.starts_with(k)) {
                Some((k, v)) => (v.to_string(), k.len()),
                None => (String::new(), 1),
            }
        };
        if !(used == 1 && i > 0 && b[i - 1] == b[i] && !VOWELS.contains(b[i])) {
            out.push_str(&sound);
        }
        i += used;
    }
    if out.is_empty() {
        return None;
    }
    if out.chars().next().is_some_and(|c| "aeiouA".contains(c)) {
        out.insert(0, '?');
    }
    let mut eph = english_ph().lock().unwrap_or_else(|e| e.into_inner());
    if eph.len() < 4096 {
        eph.insert(out.clone());
    }
    Some(out)
}

pub fn dutch_phonemes(word: &str) -> Option<String> {
    let w: String = word
        .to_lowercase()
        .replace('’', "'")
        .replace("oû", "oe")
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 's',
            c => c,
        })
        .filter(|c| c.is_ascii_lowercase())
        .collect();
    if w.is_empty() {
        return None;
    }
    match w.as_str() {
        "van" => return Some("fAn".into()),
        "de" => return Some("de".into()),
        "het" => return Some("het".into()),
        "en" => return Some("?en".into()),
        _ => {}
    }
    const VOWELS: &str = "aeiouy";
    const SOUNDS: &[(&str, &str)] = &[
        ("ieuw", "iv"), ("eeuw", "ev"), ("ouw", "Av"), ("auw", "Av"), ("aai", "Ay"), ("ooi", "oy"), ("oei", "uy"), ("sch", "sx"), ("tie", "tsi"),
        ("aa", "A"), ("ae", "A"), ("au", "Av"), ("ou", "Av"), ("ee", "e"), ("ei", "ey"), ("ey", "ey"), ("ij", "ey"), ("eu", "o"), ("ie", "i"), ("oe", "u"),
        ("oo", "o"), ("ui", "oy"), ("uu", "u"), ("ch", "x"), ("ng", "ng"), ("gh", "x"), ("ph", "f"), ("th", "t"), ("tj", "C"), ("sj", "S"), ("dj", "j"), ("qu", "kv"),
        ("ts", "ts"), ("ck", "k"), ("a", "A"), ("b", "b"), ("d", "d"), ("e", "e"), ("f", "f"), ("g", "x"), ("h", "h"), ("i", "i"), ("j", "y"), ("k", "k"),
        ("l", "l"), ("m", "m"), ("n", "n"), ("o", "o"), ("p", "p"), ("q", "k"), ("r", "r"), ("s", "s"), ("t", "t"), ("v", "v"), ("w", "v"), ("x", "ks"), ("z", "z"),
    ];
    let c: Vec<char> = w.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        let rest: String = c[i..].iter().collect();
        let n = c.len();
        if rest == "sch" && i > 0 {
            out.push('s');
            break;
        }
        if rest == "lijk" && i > 0 {
            out.push_str("lek");
            break;
        }
        if i > 0 && c[i] == c[i - 1] && !VOWELS.contains(c[i]) {
            i += 1;
            continue;
        }
        let sound = match c[i] {
            'c' => if matches!(c.get(i + 1), Some('e' | 'i' | 'y')) { Some(("c", "s")) } else if rest.starts_with("ch") { None } else { Some(("c", "k")) },
            'y' => Some(("y", if c.get(i + 1).is_some_and(|x| VOWELS.contains(*x)) { "y" } else { "i" })),
            'b' if i + 1 == n => Some(("b", "p")),
            'd' if i + 1 == n && !rest.starts_with("dj") => Some(("d", "t")),
            'u' if !SOUNDS.iter().any(|(s, _)| s.len() > 1 && s.starts_with('u') && rest.starts_with(s)) => {
                let closed = i > 0 && match (c.get(i + 1), c.get(i + 2)) {
                    (Some(x), Some(y)) => !VOWELS.contains(*x) && !VOWELS.contains(*y),
                    (Some(x), None) => !VOWELS.contains(*x),
                    _ => false,
                };
                Some(("u", if closed { "o" } else { "u" }))
            }
            _ => None,
        };
        let (take, ph) = sound.or_else(|| SOUNDS.iter().find(|(s, _)| rest.starts_with(s)).copied())?;
        if out.is_empty() && "aeiouA".contains(&ph[..1]) {
            out.push('?');
        }
        out.push_str(ph);
        i += take.len();
    }
    Some(farsi_onset(&out))
}

pub fn farsi_onset(ph: &str) -> String {
    let c: Vec<char> = ph.chars().collect();
    let consonant = |x: char| !"aeiouAy?".contains(x);
    if c.len() < 3 || !consonant(c[0]) || !consonant(c[1]) {
        return ph.to_string();
    }
    let rest: String = c[1..].iter().collect();
    if c[0] == 's' || c[0] == 'S' {
        return format!("?e{ph}");
    }
    format!("{}e{rest}", c[0])
}


pub fn translator_ready() -> bool {
    has_translator(&translate_dir())
}

/// Loads the word lists that the first page of any book asks for, so that it need not wait for them
pub fn load_ahead() {
    word_costs();
    farsi_words();
    nllb_sp();
    cmu();
}

pub fn nllb_sp() -> Option<&'static SentencePiece> {
    static S: OnceLock<Option<SentencePiece>> = OnceLock::new();
    S.get_or_init(|| {
        for p in [
            translate_dir().join("sentencepiece.bpe.model"),
            models_dir().join("translate/sentencepiece.bpe.model"),
            models_dir().join("ocr/sentencepiece.bpe.model"),
        ] {
            if p.is_file()
                && let Ok(sp) = SentencePiece::load(&p) {
                return Some(sp);
            }
        }
        None
    })
    .as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_inside_persian_text_is_said_the_persian_way() {
        if cmu().is_empty() {
            return; // (the dictionary is a model file; without it there is nothing to say)
        }
        let say = |w: &str| latin_phonemes(w).unwrap_or_default();
        // «th» as Persian writes it
        assert_eq!(say("mother"), "mader");
        assert!(say("think").starts_with('t'), "{}", say("think"));
        // names as Persian books know them
        assert_eq!(say("Foucault"), "fuko");
        assert_eq!(say("Lukács"), "lukAC");
        assert_eq!(say("NATO"), "nAto");
        // abbreviations letter by letter; capital titles stay words
        assert_eq!(say("UN"), "yu?en");
        assert_eq!(say("WHO"), "dAbelyu?eC?o");
        assert_eq!(say("THE"), english_phonemes("the").unwrap());
        // words the dictionary lacks, from their parts
        assert_eq!(say("decolonization"), format!("di{}", english_phonemes("colonization").unwrap().trim_start_matches('?')));
        assert!(say("smartphones").starts_with("smArt"), "{}", say("smartphones"));
        assert!(say("podcasts").ends_with('s'), "{}", say("podcasts"));
    }

    #[test]
    fn shared_models_dir_and_translate_fallback() {
        let base = std::env::temp_dir().join(format!("khana-vocab-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let primary = base.join("primary");
        let shared = base.join("shared");
        std::fs::create_dir_all(&primary).unwrap();
        std::fs::create_dir_all(shared.join("nllb-200-600M")).unwrap();
        std::fs::write(shared.join("nllb-200-600M/model.bin"), b"test").unwrap();

        let resolved = resolve_translate_in_dirs(&[primary.clone(), shared.clone()]);
        assert_eq!(resolved, shared.join("nllb-200-600M"));

        std::fs::create_dir_all(shared.join("nllb-200-3.3B")).unwrap();
        std::fs::write(shared.join("nllb-200-3.3B/model.bin"), b"test").unwrap();
        let resolved_big = resolve_translate_in_dirs(&[primary.clone(), shared.clone()]);
        assert_eq!(resolved_big, shared.join("nllb-200-3.3B"));

        // Hy-MT3's model counts only where its engine is
        let hy = shared.join(HY_MT);
        std::fs::create_dir_all(&hy).unwrap();
        std::fs::write(hy.join("model.gguf"), b"test").unwrap();
        assert_eq!(has_translator(&hy), crate::ffi::llm::usable(&hy));
        // and is then taken before the older ones
        let first = resolve_translate_in_dirs(&[primary, shared.clone()]);
        assert_eq!(first, if has_translator(&hy) { hy } else { shared.join("nllb-200-3.3B") });

        let _ = std::fs::remove_dir_all(&base);
    }
}



use crate::prosody;
use crate::asr;
use crate::audio::{self, median, rms};
use crate::lexicon::LexiconG2P;
use crate::onnx;
use crate::planner::{self, Chunker, CHUNK_GAP, JOIN_GAP, SENTENCE_GAP};
use crate::pyre::*;
use crate::spm::SentencePiece;
use ort::{Session, Tensor};
use rand::{RngExt, SeedableRng};
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

pub const RATE: usize = 24000;

type PlannedPhrases = Vec<(String, f64)>;
type PlannedSentence = (f64, PlannedPhrases, prosody::Kind);
type ChunkResultCell = Mutex<Option<Result<Vec<f32>, String>>>;
type SentInputCell = Mutex<Option<Vec<(usize, Vec<f32>, f64)>>>;

/// Minimum share of loud-enough 40 ms windows in a take that is accepted at once.
/// 0.50 rejected most takes of quieter voices (voice 10: 174 of ~240 scored takes), forcing 2-3 takes per chunk.
const MIN_SOLID_FRAC: f64 = 0.42;
const PACE_LOW: f64 = 0.72;
const PACE_HIGH: f64 = 1.6;
const PACE_TRIES: usize = if cfg!(shell) { 3 } else { 4 };
static MAX_TRIES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(PACE_TRIES);
static READ_RTF: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x4000_0000); // 2.0f32

/// Records recent synthesis speed (speech_seconds / wall_seconds) so retries adapt to prevent stalls.
pub fn set_read_rtf(rtf: f64) {
    if rtf.is_finite() && rtf > 0.05 {
        let clamped = (rtf as f32).clamp(0.1, 20.0);
        READ_RTF.store(clamped.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }
}

fn read_rtf() -> f64 {
    f32::from_bits(READ_RTF.load(std::sync::atomic::Ordering::Relaxed)) as f64
}

pub static PROFILE: [std::sync::atomic::AtomicU64; 6] = [const { std::sync::atomic::AtomicU64::new(0) }; 6];
/// Why a take was not used: 0 clearly truncated, 1 noisy, 2 frozen or stuttered, 3 no end marker (retried),
/// 4 rejected while generating (exploded frame), 5 scored but not accepted (the best of the takes is kept),
/// 6 rejected mid-generation by the frozen-latent check.
/// 12-15 split «incomplete»: no end marker, short against the global estimate, short against the voice's
/// learned pace, too long. 16 sums solid/expected (in %) over scored takes and 17 counts them.
/// 18 sums the speech density (in %) over the same takes as 17.
/// 19 a take that passed the sound checks but Vosk heard a repeated or skipped word (tablet).
pub static REASONS: [std::sync::atomic::AtomicU64; 20] = [const { std::sync::atomic::AtomicU64::new(0) }; 20];
fn reason(i: usize) {
    REASONS[i].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}
fn lap(slot: usize, t: std::time::Instant) {
    PROFILE[slot].fetch_add(t.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
}

static HEAT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn set_heat(level: u8) {
    let prev = HEAT.swap(level.min(3), std::sync::atomic::Ordering::Relaxed);
    if level < prev {
        SLOTS.turn.notify_all();
    }
}

pub fn heat() -> u8 {
    HEAT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn cool_down() {
    match heat() {
        0 | 1 => {}
        2 => std::thread::sleep(std::time::Duration::from_millis(250)),
        _ => {
            for _ in 0..150 {
                if heat() < 3 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
        }
    }
}

static LOW_BATTERY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_power(percent: u8, charging: bool) {
    let low = LOW_BATTERY.load(std::sync::atomic::Ordering::Relaxed);
    let now = !charging && (percent <= 20 || low && percent <= 25);
    LOW_BATTERY.store(now, std::sync::atomic::Ordering::Relaxed);
}

pub fn low_battery() -> bool {
    LOW_BATTERY.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn wait_for_power(cancelled: &dyn Fn() -> bool) {
    while low_battery() && !cancelled() {
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}

pub fn set_max_tries(n: usize) {
    MAX_TRIES.store(n.clamp(1, PACE_TRIES), std::sync::atomic::Ordering::Relaxed);
}
pub const PARAGRAPH_GAP: f64 = 0.95;
pub(crate) const MISSING_SPEECH: &str = "ساختن صدای بخشی از متن کامل نشد. دوباره تلاش کنید یا مدل صدا را عوض کنید.";

static COMMA_PAUSE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3F26_6666);

pub fn set_comma_pause(kind: &str) {
    let f: f32 = match kind {
        "tight" => 0.12,
        "short" => 0.3,
        "long" => 1.0,
        "wide" => 1.2,
        _ => 0.65,
    };
    COMMA_PAUSE.store(f.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

fn comma_pause() -> f64 {
    f32::from_bits(COMMA_PAUSE.load(std::sync::atomic::Ordering::Relaxed)) as f64
}

pub static LISTEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub static LISTEN_LIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The tablet's one-listen-per-take word check (repeats and skips); see generate_checked.
pub static SHELL_LISTEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);


struct Slots {
    state: Mutex<(usize, Vec<u64>)>,
    turn: std::sync::Condvar,
}
static SLOTS: Slots = Slots { state: Mutex::new((0, Vec::new())), turn: std::sync::Condvar::new() };
static TICKETS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1 << 62);
pub fn mobile_low_ram() -> bool {
    static LOW_RAM: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LOW_RAM.get_or_init(|| {
        if !cfg!(shell) {
            return false;
        }
        std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|s| s.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok()))
            .is_some_and(|kb| kb < 5_200_000)
    })
}

pub fn export_slots() -> usize {
    if !cfg!(shell) { return 3; }
    if mobile_low_ram() { return 2; }
    static LARGE_MEMORY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static FAST_CORES: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let large = *LARGE_MEMORY.get_or_init(|| {
        std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|s| s.lines().find(|l| l.starts_with("MemTotal:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse::<u64>().ok()))
            .is_some_and(|kb| kb >= 7_000_000)
    });
    let cores = *FAST_CORES.get_or_init(|| std::thread::available_parallelism().map_or(4, |n| n.get()));
    let h = heat();
    if large && cores >= 8 && h == 0 {
        4
    } else if large && h <= 1 {
        3
    } else {
        2
    }
}

fn slot_count() -> usize {
    static CORES: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let cores = *CORES.get_or_init(|| std::thread::available_parallelism().map_or(4, |n| n.get()));
    if cfg!(shell) {
        // Use a third slot only on cool, higher-memory devices; fall back to two
        // when memory or heat makes extra parallelism counterproductive.
        export_slots()
    } else {
        cores.saturating_sub(2).clamp(2, 12)
    }
}
pub fn wake_waiters() {
    SLOTS.turn.notify_all();
}
struct Slot;
impl Slot {
    fn take(ticket: u64, cancel: &(dyn Fn() -> bool + Sync)) -> Result<Slot, String> {
        let mut st = SLOTS.state.lock().unwrap_or_else(|e| e.into_inner());
        st.1.push(ticket);
        loop {
            if cancel() {
                if let Some(i) = st.1.iter().position(|t| *t == ticket) {
                    st.1.swap_remove(i);
                }
                drop(st);
                SLOTS.turn.notify_all();
                return Err("cancelled".to_string());
            }
            if st.0 < slot_count() && st.1.iter().min() == Some(&ticket) {
                break;
            }
            let (guard, _) = SLOTS.turn.wait_timeout(st, std::time::Duration::from_millis(60)).unwrap_or_else(|e| e.into_inner());
            st = guard;
        }
        if let Some(i) = st.1.iter().position(|t| *t == ticket) {
            st.1.swap_remove(i);
        }
        st.0 += 1;
        drop(st);
        SLOTS.turn.notify_all();
        Ok(Slot)
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        SLOTS.state.lock().unwrap_or_else(|e| e.into_inner()).0 -= 1;
        SLOTS.turn.notify_all();
    }
}


#[derive(Clone)]
pub enum Arr {
    F32(Vec<usize>, Vec<f32>),
    Bool(Vec<usize>, Vec<bool>),
    I64(Vec<usize>, Vec<i64>),
}

fn parse_npy(b: &[u8]) -> Result<Arr, String> {
    if b.len() < 10 || &b[..6] != b"\x93NUMPY" {
        return Err("not npy".into());
    }
    let (hlen, off): (usize, usize) = if b[6] == 1 {
        (u16::from_le_bytes([b[8], b[9]]) as usize, 10)
    } else {
        if b.len() < 12 {
            return Err("truncated npy".into());
        }
        (u32::from_le_bytes(b[8..12].try_into().map_err(|_| "npy header")?) as usize, 12)
    };
    let end = off.checked_add(hlen).filter(|&e| e <= b.len()).ok_or("npy header out of bounds")?;
    let header = std::str::from_utf8(&b[off..end]).map_err(|e| e.to_string())?;
    let descr = header.split("'descr':").nth(1).and_then(|s| s.split('\'').nth(1)).ok_or("descr")?;
    let shape_s = header.split("'shape':").nth(1).and_then(|s| s.split('(').nth(1)).and_then(|s| s.split(')').next()).ok_or("shape")?;
    let mut shape = Vec::new();
    for tok in shape_s.split(',').map(|x| x.trim()).filter(|x| !x.is_empty()) {
        shape.push(tok.parse::<usize>().map_err(|_| "bad npy shape")?);
    }
    let data = &b[end..];
    let n = shape.iter().try_fold(1usize, |acc, &d| acc.checked_mul(d)).ok_or("npy shape overflow")?;
    Ok(match descr {
        "<f4" => {
            let bytes = n.checked_mul(4).filter(|&m| m <= data.len()).ok_or("npy f32 truncated")?;
            Arr::F32(shape, data[..bytes].as_chunks::<4>().0.iter().map(|&c| f32::from_le_bytes(c)).collect())
        }
        "|b1" => {
            if n > data.len() {
                return Err("npy bool truncated".into());
            }
            Arr::Bool(shape, data[..n].iter().map(|x| *x != 0).collect())
        }
        "<i8" => {
            let bytes = n.checked_mul(8).filter(|&m| m <= data.len()).ok_or("npy i64 truncated")?;
            Arr::I64(shape, data[..bytes].as_chunks::<8>().0.iter().map(|&c| i64::from_le_bytes(c)).collect())
        }
        d => return Err(format!("dtype {d}")),
    })
}

pub fn load_npz(path: &Path) -> Result<Vec<(String, Arr)>, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| e.to_string())?;
        let name = e.name().map(|s| s.to_string()).unwrap_or_default();
        let mut b = Vec::new();
        e.read_to_end(&mut b).map_err(|e| e.to_string())?;
        out.push((name.trim_end_matches(".npy").to_string(), parse_npy(&b)?));
    }
    Ok(out)
}

fn f32s(a: &Arr) -> &[f32] {
    match a {
        Arr::F32(_, v) => v,
        _ => panic!("not f32"),
    }
}

fn input<'v>(v: &'v ort::DynValue) -> ort::SessionInputValue<'v> {
    v.view().try_upgrade().map(ort::SessionInputValue::from).unwrap_or_else(ort::SessionInputValue::from)
}

pub(crate) fn tensor_f32(shape: Vec<usize>, data: Vec<f32>) -> ort::DynValue {
    if shape.contains(&0) {
        return crate::ffi::onnx::empty_f32(&shape);
    }
    Tensor::from_array((shape, data)).unwrap().into_dyn()
}

fn copy_value(v: &ort::DynValue) -> Result<ort::DynValue, String> {
    let ort::ValueType::Tensor { ty, dimensions } = v.dtype() else { return Err("not a tensor".into()) };
    let shape: Vec<usize> = dimensions.iter().map(|x| *x as usize).collect();
    let e = |e: ort::Error| e.to_string();
    Ok(match ty {
        ort::TensorElementType::Float32 => {
            if shape.contains(&0) { tensor_f32(shape, Vec::new()) } else { tensor_f32(shape, v.try_extract_raw_tensor::<f32>().map_err(e)?.1.to_vec()) }
        }
        ort::TensorElementType::Bool => value_of(&Arr::Bool(shape.clone(), if shape.contains(&0) { Vec::new() } else { v.try_extract_raw_tensor::<bool>().map_err(e)?.1.to_vec() })),
        ort::TensorElementType::Int64 => value_of(&Arr::I64(shape.clone(), if shape.contains(&0) { Vec::new() } else { v.try_extract_raw_tensor::<i64>().map_err(e)?.1.to_vec() })),
        t => return Err(format!("state type {t:?}")),
    })
}

fn value_of(a: &Arr) -> ort::DynValue {
    match a.clone() {
        Arr::F32(s, v) => tensor_f32(s, v),
        Arr::Bool(s, v) => {
            if s.contains(&0) {
                return tensor_f32(s, Vec::new());
            }
            Tensor::from_array((s, v)).unwrap().into_dyn()
        }
        Arr::I64(s, v) => Tensor::from_array((s, v)).unwrap().into_dyn(),
    }
}


pub struct Engine {
    pub sp: SentencePiece,
    lut: Vec<f32>,
    spk_proj: Vec<f32>,
    bos_voice: Vec<f32>,
    emb_std: Vec<f32>,
    emb_mean: Vec<f32>,
    ldim: usize,
    dim: usize,
    l: usize,
    h: usize,
    d: usize,
    cap: usize,
    steps_per_latent: usize,
    decoder_frames: usize,
    temp: f64,
    tps_est: f64,
    gen_pad: f64,
    frame_rate: f64,
    s_flow: Session,
    flow_split_cache: bool,
    s_enc: Session,
    s_dec: Session,
    s_dec_k8: Option<Session>,
    s_dec_k16: Option<Session>,
    dec_in: Vec<String>,
    dec_init: Vec<Arr>,
    cache_slots: Vec<usize>,
    small_slots: Vec<usize>,
    dec_out_small: Vec<usize>,
    dec_out_kv: Vec<usize>,
    voice_memo: Mutex<Vec<(String, Arc<VoicePrompt>)>>,
    voice_build: Mutex<()>,
    flow_pool: Mutex<Vec<(Vec<ort::DynValue>, usize)>>,
    dec_pool: Mutex<Vec<(ort::DynValue, Vec<ort::DynValue>)>>,
    pub g2p: LexiconG2P,
    pace: Mutex<HashMap<String, Vec<f64>>>,
    /// Per voice: solid speech / the global token estimate, from clean finished takes (accepted or not).
    /// Voices differ widely (one measured 0.43), so the length checks use this voice's own scale.
    length_scale: Mutex<HashMap<String, Vec<f64>>>,
    /// Per voice: share of loud 40 ms windows in clean finished takes. Some voices pause more inside a
    /// clause, so the sparse-speech floor follows the voice's own typical density.
    density: Mutex<HashMap<String, Vec<f64>>>,
    pitch: Mutex<HashMap<String, Vec<f64>>>,
    /// When the learned voice values were last written (ms since the epoch); see `save_stats`.
    stats_saved: std::sync::atomic::AtomicU64,
    pub natural: std::sync::atomic::AtomicBool,
    rng: Mutex<rand::rngs::StdRng>,
}

enum ChunkGeneration {
    Audio { latents: Vec<Vec<f32>>, hit_eos: bool },
    DecoderLimit,
    Rejected,
}

/// «پایان متن.» as the app says it after a book, like a title, without the joining «-e» («پایانِ متن» in a book's sentence keeps it)
const END_SOUNDS: &str = "pAyAn matn";

/// The sounds as the speech model is to be given them, where it garbles the plain ones (found by letting every voice say
/// the same sentences again and again). The reading stays as it was: only the model sees this.
/// - s and h side by side («مسهل» moshel, «مذهب» mazhab) are «ش» and «ژ» to it, in every voice: 14 of 80 such words were
///   misheard, 2 with the two sounds apart. (Not before A: «چیزها» and «اسهال» are said right.)
/// - g before h («گرگها» gorghA) is devoiced to «ک» («گورکا»): putting a space before h keeps «گ» clear.
/// - «یکهو» (yekho) has k+h read as a digraph («یک کو», «یک خو»): spoken as natural «یهو» (yeho), all four voices say it cleanly.
/// - «جو», «دو» (jow, dow) end in a clear v ("jav", and the next word with it: «جو هم» was heard as «عجبم»): written jo, all
///   four voices say them as people do.
/// - voice 1, voice 2 and voice 3 drop the final d of «-ند» verbs (goftand → «گفتن»): a longer d keeps it clear.
/// - voice 2 and voice 4 say «دزدها» as «دوست‌ها» (longer z before h only — not in «دزدی» where zz turns into «دوزیدی»)
///   and drop «ق/غ» before h («باغهای» → «باهای», «کلاغها» → «کلاها»; longer q).
/// - voice 3 drops the final r of «دیگر» (digar → «دیگه»): a longer r keeps it clear.
/// - «پایان متن.», said alone at the end of every book: voices 1 and 2 lose its p («آیان») and add a vowel to its end
///   («ماتنه»), voice 4 says «متین».
fn spelled_for(voice: &str, chunk: &str) -> String {
    if chunk.trim() == END_SOUNDS {
        return match voice {
            "seda14" | "seda2" => "ppAyAn matn",
            "seda4" => "pAyAn maten",
            _ => END_SOUNDS,
        }.to_string();
    }
    let t = sub(r"([sz])h(?!A)", "\\1 h", chunk);
    let t = t.replace("gh", "g h");
    let t = sub(r"\byekho\b", "yeho", &t);
    let t = sub(r"ow(?![aeiouA])", "o", &t);
    // («اژدها» was heard as «اشتها» in every voice)
    let t = sub(r"\?e;dehA", "?e;edehA", &t);
    let add_verb_d = |s: &str| {
        sub_fn(r"\b([A-Za-z?;]+and)\b", s, |c| {
            let w = &c[1];
            let non_verb = matches!(
                w,
                "Cand" | "boland" | "farzand" | "band" | "qand" | "mAnand" | "labxand" | "payvand" | "xodAvand"
                    | "samand" | "kamand" | "pasand" | "pand" | "gand" | "tand" | "fand" | "zand" | "sand" | "land"
                    | "darband" | "pAband" | "delband" | "sarboland" | "kArmand" | "dAneSmand" | "honarmand"
            ) || w.ends_with("mand") || w.ends_with("vand") || w.ends_with("band") || w.ends_with("pasand") || w.ends_with("boland") || w.ends_with("xand");
            if non_verb { w.to_string() } else { format!("{w}d") }
        })
    };
    match voice {
        // (this quick voice swallows a «ق» or «خ» that begins the phrase: «قبله», «قصه», «خاله»; «گ», «ک», «قی» and «غذا» gain nothing by it)
        "seda14" => sub(r"\A(q(?=[eouA])|x(?=[eA]))", "\\1\\1", &add_verb_d(&t)),
        "seda2" => add_verb_d(&t.replace("dozdh", "dozzdh").replace("qh", "qqh")),
        "seda3" => add_verb_d(&sub(r"\bdigar(e1?)?\b", "digarr\\1", &t)),
        "seda4" => t.replace("dozdh", "dozzdh").replace("qh", "qqh"),
        _ => t,
    }
}

struct Voice<'a> {
    id: &'a str,
    cache: &'a [f32],
    off: usize,
    quick: bool,
    prompt_pitch: Option<f64>,
}

type VoicePrompt = (Vec<f32>, usize, Option<f64>);

// Per export, in memory only. Reuse an identical, verified take of the same
// phonemes and voice prompt, before applying this occurrence's cadence or gaps.
#[derive(Default)]
pub(crate) struct ExportSpeech {
    cache: Mutex<(usize, VecDeque<ExportTake>)>,
}

struct ExportTake {
    voice_id: String,
    prompt: Weak<VoicePrompt>,
    phonemes: String,
    samples: Arc<[f32]>,
}

impl ExportSpeech {
    const SAMPLE_BUDGET: usize = 2 * 1024 * 1024;
    const MAX_TAKES: usize = 256;

    fn take(&self, voice_id: &str, prompt: &Weak<VoicePrompt>, phonemes: &str) -> Option<Arc<[f32]>> {
        let (_, takes) = &mut *self.cache.lock().unwrap();
        let index = takes.iter().position(|v| {
            v.voice_id == voice_id && v.prompt.ptr_eq(prompt) && v.phonemes == phonemes
        })?;
        let take = takes.remove(index).unwrap();
        let audio = take.samples.clone();
        takes.push_back(take);
        Some(audio)
    }

    fn remember(&self, voice_id: &str, prompt: &Weak<VoicePrompt>, phonemes: &str, samples: &[f32]) {
        if samples.is_empty() || samples.len() > Self::SAMPLE_BUDGET {
            return;
        }
        let audio = Arc::from(samples);
        let (used, takes) = &mut *self.cache.lock().unwrap();
        if takes.iter().any(|v| v.voice_id == voice_id && v.prompt.ptr_eq(prompt) && v.phonemes == phonemes) {
            return;
        }
        while *used + samples.len() > Self::SAMPLE_BUDGET || takes.len() >= Self::MAX_TAKES {
            *used -= takes.pop_front().unwrap().samples.len();
        }
        *used += samples.len();
        takes.push_back(ExportTake {
            voice_id: voice_id.to_owned(),
            prompt: prompt.clone(),
            phonemes: phonemes.to_owned(),
            samples: audio,
        });
    }
}

impl Engine {
    pub fn new(parsigo: &Path) -> Result<Engine, String> {
        let dir = parsigo.join("onnx");
        let man: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let c = &man["constants"];
        let u = |k: &str| c[k].as_u64().unwrap() as usize;
        let f = |k: &str| c[k].as_f64().unwrap();
        let w = load_npz(&dir.join("weights.npz"))?;
        let get = |k: &str| f32s(&w.iter().find(|x| x.0 == k).unwrap().1).to_vec();
        let enc_threads = std::env::var("KHANA_TTS_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(2usize);
        // Both FlowLM and Mimi run 1 single frame/token step at a time (50+ sub-millisecond calls/sentence)
        // across concurrent chunk workers sharing each Session: 1 intra-op thread eliminates ~4,500
        // cross-core thread-pool barriers per sentence on both Apple Silicon and mobile big.LITTLE SoCs!
        let step_threads = std::env::var("KHANA_TTS_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(1usize);
        let opts = |p: &Path| onnx::session(p, Some(enc_threads)).map_err(|e| e.to_string());
        let s_flow = onnx::session(&dir.join("flow_lm_step.onnx"), Some(step_threads)).map_err(|e| e.to_string())?;
        let flow_split_cache = s_flow.inputs.iter().any(|i| i.name == "c0");
        let s_dec = onnx::session(&dir.join("mimi_decoder_step_kv.onnx"), Some(step_threads)).map_err(|e| e.to_string())?;
        let s_dec_k8 = dir.join("mimi_decoder_k8.onnx").is_file()
            .then(|| onnx::session(&dir.join("mimi_decoder_k8.onnx"), Some(step_threads)).ok())
            .flatten();
        let dec_in: Vec<String> = s_dec.inputs.iter().map(|i| i.name.clone()).collect();
        let k16 = dir.join("mimi_decoder_k16.onnx");
        let s_dec_k16 = if k16.is_file() {
            Some(onnx::session(&k16, Some(step_threads)).map_err(|e| e.to_string())?)
        } else { None };
        let dec_out: Vec<String> = s_dec.outputs.iter().map(|o| o.name.clone()).collect();
        let init = load_npz(&dir.join("decode_state_init.npz"))?;
        let n_state = dec_in.len() - 1;
        let cache_slots: Vec<usize> = init.iter().enumerate().filter(|(_, (k, _))| k.ends_with(".cache")).map(|(i, _)| i).collect();
        let steps_per_latent = u("mimi_steps_per_latent");
        if steps_per_latent == 0 { return Err("invalid speech decoder step size".into()); }
        let decoder_frames = cache_slots.iter().filter_map(|&i| match &init[i].1 {
            Arr::F32(shape, _) => shape.get(2).map(|cap| cap / steps_per_latent),
            _ => None,
        }).min().filter(|&frames| frames > 1).ok_or("invalid speech decoder cache")?;
        let small_slots: Vec<usize> = (0..n_state).filter(|i| !cache_slots.contains(i)).collect();
        let dec_out_small: Vec<usize> = dec_out.iter().enumerate().filter(|(_, n)| n.ends_with('o') && *n != "audio").map(|(i, _)| i).collect();
        let dec_out_kv: Vec<usize> = dec_out.iter().enumerate().filter(|(_, n)| n.starts_with("kv")).map(|(i, _)| i).collect();
        let base = crate::g2p::OnnxG2P::new(&dir).map_err(|e| e.to_string())?;
        let mut stats = load_stats();
        Ok(Engine {
            sp: SentencePiece::load(&parsigo.join("tokenizer_ph.model")).map_err(|e| e.to_string())?,
            lut: get("lut_weight"),
            spk_proj: get("speaker_proj"),
            bos_voice: get("bos_before_voice"),
            emb_std: get("emb_std"),
            emb_mean: get("emb_mean"),
            ldim: u("ldim"),
            dim: u("dim"),
            l: u("layers"),
            h: u("heads"),
            d: u("dim_per_head"),
            cap: u("cache_capacity"),
            steps_per_latent,
            decoder_frames,
            temp: f("temp"),
            tps_est: f("tokens_per_second_estimate"),
            gen_pad: f("gen_seconds_padding"),
            frame_rate: f("frame_rate"),
            s_flow,
            flow_split_cache,
            s_enc: opts(&dir.join("mimi_encoder.onnx"))?,
            s_dec,
            s_dec_k8,
            s_dec_k16,
            dec_in,
            dec_init: init.into_iter().map(|x| x.1).collect(),
            cache_slots,
            small_slots,
            dec_out_small,
            dec_out_kv,
            voice_memo: Mutex::new(Vec::new()),
            voice_build: Mutex::new(()),
            flow_pool: Mutex::new(Vec::new()),
            dec_pool: Mutex::new(Vec::new()),
            g2p: LexiconG2P::new(base),
            pace: Mutex::new(stats.remove("pace").unwrap_or_default()),
            length_scale: Mutex::new(stats.remove("length_scale").unwrap_or_default()),
            density: Mutex::new(stats.remove("density").unwrap_or_default()),
            pitch: Mutex::new(stats.remove("pitch").unwrap_or_default()),
            stats_saved: std::sync::atomic::AtomicU64::new(0),
            natural: std::sync::atomic::AtomicBool::new(true),
            rng: Mutex::new(std::env::var("KHANA_TTS_SEED")
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
                .map(rand::rngs::StdRng::seed_from_u64)
                .unwrap_or_else(rand::make_rng)),
        })
    }

    fn kv_len(&self) -> usize {
        self.l * 2 * self.cap * self.h * self.d
    }

    fn alloc_flow_cache(&self) -> Vec<ort::DynValue> {
        if self.flow_split_cache {
            let layer_len = 2 * self.cap * self.h * self.d;
            (0..self.l).map(|_| Tensor::from_array(([2, self.cap, self.h, self.d], vec![0f32; layer_len])).unwrap().into_dyn()).collect()
        } else {
            vec![Tensor::from_array(([self.l, 2, self.cap, self.h, self.d], vec![0f32; self.kv_len()])).unwrap().into_dyn()]
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn flow_step(&self, seq: &[f32], seq_len: usize, text_emb: &[f32], text_len: usize, offset: usize, noise: &[f32], cache: &mut [ort::DynValue])
        -> Result<(Vec<f32>, bool, usize), String> {
        let s = seq_len + text_len;
        if offset + s > self.cap {
            return Err(format!("flow cache overflow: offset {offset} + {s} new tokens exceeds capacity {}", self.cap));
        }
        let sequence = tensor_f32(vec![1, seq_len, self.ldim], seq.to_vec());
        let text = tensor_f32(vec![1, text_len, self.dim], text_emb.to_vec());
        let offset_input = Tensor::from_array((Vec::<usize>::new(), vec![offset as i64]))
            .map_err(|e| e.to_string())?.into_dyn();
        let noise = tensor_f32(vec![1, self.ldim], noise.to_vec());
        self.run_flow_step(&sequence, &text, &offset_input, &noise, offset, cache)
    }

    fn run_flow_step(
        &self,
        sequence: &ort::DynValue,
        text: &ort::DynValue,
        offset_input: &ort::DynValue,
        noise: &ort::DynValue,
        offset: usize,
        cache: &mut [ort::DynValue],
    ) -> Result<(Vec<f32>, bool, usize), String> {
        const LAYER_NAMES: [&str; 6] = ["c0", "c1", "c2", "c3", "c4", "c5"];
        let out = if self.flow_split_cache {
            let mut feeds: Vec<(&str, ort::SessionInputValue)> = Vec::with_capacity(4 + self.l);
            feeds.push(("sequence", input(sequence)));
            feeds.push(("text_emb", input(text)));
            feeds.push(("offset", input(offset_input)));
            feeds.push(("noise", input(noise)));
            for (li, c) in cache.iter().enumerate() {
                let name = LAYER_NAMES.get(li).ok_or("too many flow cache layers")?;
                feeds.push((name, input(c)));
            }
            self.s_flow.run(feeds).map_err(|e| e.to_string())?
        } else {
            self.s_flow.run(vec![
                ("sequence", input(sequence)),
                ("text_emb", input(text)),
                ("offset", input(offset_input)),
                ("noise", input(noise)),
                ("cache", input(&cache[0])),
            ]).map_err(|e| e.to_string())?
        };
        let lat = out[0].try_extract_raw_tensor::<f32>().map_err(|e| e.to_string())?.1.to_vec();
        let eos = match out[1].try_extract_raw_tensor::<f32>() {
            Ok((_, v)) => v.first().copied().unwrap_or(0.0) != 0.0,
            Err(_) => out[1].try_extract_raw_tensor::<bool>().map_err(|e| e.to_string())?.1.first().copied().unwrap_or(false),
        };
        let (shape, kv) = out[2].try_extract_raw_tensor::<f32>().map_err(|e| e.to_string())?;
        let kvs = shape[2] as usize;
        let row = self.h * self.d;
        // Frames for each cache lane are contiguous.
        let frame_values = kvs * row;
        if self.flow_split_cache {
            for (li, cache_slot) in cache.iter_mut().enumerate().take(self.l) {
                let (_, c) = cache_slot.try_extract_raw_tensor_mut::<f32>().map_err(|e| e.to_string())?;
                for kv_idx in 0..2 {
                    let a = li * 2 + kv_idx;
                    let src = a * frame_values;
                    let dst = (kv_idx * self.cap + offset) * row;
                    c[dst..dst + frame_values].copy_from_slice(&kv[src..src + frame_values]);
                }
            }
        } else {
            let (_, c) = cache[0].try_extract_raw_tensor_mut::<f32>().map_err(|e| e.to_string())?;
            for a in 0..self.l * 2 {
                let src = a * frame_values;
                let dst = (a * self.cap + offset) * row;
                c[dst..dst + frame_values].copy_from_slice(&kv[src..src + frame_values]);
            }
        }
        Ok((lat, eos, offset + kvs))
    }

    pub fn warm_voice(&self, wav: &Path) {
        let _ = self.voice_cache(wav);
    }

    fn voice_cache(&self, wav: &Path) -> Result<Arc<VoicePrompt>, String> {
        let mtime = std::fs::metadata(wav).and_then(|m| m.modified()).map(|t| format!("{t:?}")).unwrap_or_default();
        let key = format!("{}|{mtime}", wav.display());
        {
            let mut memo = self.voice_memo.lock().unwrap();
            if let Some(i) = memo.iter().position(|x| x.0 == key) {
                let hit = memo.remove(i);
                let v = hit.1.clone();
                memo.push(hit);
                return Ok(v);
            }
        }
        let _one = self.voice_build.lock().unwrap_or_else(|e| e.into_inner());
        {
            let memo = self.voice_memo.lock().unwrap();
            if let Some(hit) = memo.iter().find(|x| x.0 == key) {
                return Ok(hit.1.clone());
            }
        }
        let (mut a, sr) = audio::read_wav(wav)?;
        if !(4000..=192_000).contains(&(sr as usize)) {
            return Err(format!("unusable sample rate {sr}"));
        }
        if sr as usize != RATE {
            let g = crate::audio::gcd(sr as usize, RATE);
            a = audio::resample_poly(&a, RATE / g, sr as usize / g);
        }
        let mut a = audio::dehum(a, RATE);
        // Trim leading/trailing dead air and cut >5s prompts (e.g. 10s donated_andrea / donated_aryobe)
        // at a natural low-energy micro-pause instead of slicing mid-vowel at 5.000s.
        if a.len() > 2 * RATE {
            let (s0, e0) = self.speech_bounds(&a);
            let start = if s0 > (0.35 * RATE as f64) as usize && e0.saturating_sub(s0) >= 2 * RATE { s0 } else { 0 };
            let end = if e0 + (0.15 * RATE as f64) as usize <= a.len() && e0.saturating_sub(start) >= 2 * RATE {
                (e0 + (0.08 * RATE as f64) as usize).min(a.len())
            } else {
                a.len()
            };
            if start > 0 || end < a.len() {
                a = a[start..end].to_vec();
            }
        }
        if a.len() > 5 * RATE {
            let lo = (3.8 * RATE as f64) as usize;
            let hi = (5.0 * RATE as f64) as usize;
            let win = (0.025 * RATE as f64) as usize;
            let step = (0.010 * RATE as f64) as usize;
            let mut best_cut = 5 * RATE;
            let mut best_rms = f64::INFINITY;
            let mut pos = lo;
            while pos + win <= hi {
                let r = rms(&a[pos..pos + win]);
                if r < best_rms {
                    best_rms = r;
                    best_cut = pos + win / 2;
                }
                pos += step;
            }
            a.truncate(best_cut);
            let (_s0, e0) = self.speech_bounds(&a);
            if e0 >= 2 * RATE && e0 + (0.12 * RATE as f64) as usize <= a.len() {
                a.truncate(e0 + (0.08 * RATE as f64) as usize);
            }
        }
        let mut a = trim_hot_onset(a);
        // Normalize prompt loudness into the sweet spot [0.068..0.115] using soft tanh peak limiting so
        // quiet prompts with a single plosive spike (e.g. donated_roscoe / donated_aryobe) get full body gain
        // and never condition FlowLM to trail off into a whisper at the end of sentences.
        let r_prompt = rms(&a);
        if r_prompt > 1e-4 && !(0.068..=0.115).contains(&r_prompt) {
            let target_rms = r_prompt.clamp(0.068, 0.115);
            let gain = ((target_rms / r_prompt) as f32).clamp(0.5, 2.2);
            for x in a.iter_mut() {
                let y = *x * gain;
                *x = if y.abs() <= 0.50 {
                    y
                } else {
                    y.signum() * (0.50 + 0.18 * ((y.abs() - 0.50) / 0.18).tanh())
                };
            }
        }
        let tail_fade = ((0.012 * RATE as f64) as usize).min(a.len() / 8);
        if tail_fade > 1 {
            let n_a = a.len();
            for i in 0..tail_fade {
                a[n_a - tail_fade + i] *= 1.0 - (i as f32 / tail_fade as f32);
            }
        }
        let (prompt_pitch, _) = audio::voice_quality(&a, RATE);
        let n = a.len();
        let lat = {
            let tensor = Tensor::from_array(([1usize, 1, n], a.clone())).map_err(|e| e.to_string())?;
            crate::ffi::wipe::f32s(&mut a);
            let out = self
                .s_enc
                .run(ort::inputs!["audio" => tensor].map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            let (shape, v) = out[0].try_extract_raw_tensor::<f32>().map_err(|e| e.to_string())?;
            (shape[1] as usize, v.to_vec())
        };
        let (t, lat) = lat;
        let mut text_emb = self.bos_voice.clone();
        for i in 0..t {
            for o in 0..self.dim {
                let mut s = 0f32;
                for k in 0..self.ldim {
                    s += lat[i * self.ldim + k] * self.spk_proj[o * self.ldim + k];
                }
                text_emb.push(s);
            }
        }
        let mut cache = self.alloc_flow_cache();
        let (_, _, off) = self.flow_step(&[], 0, &text_emb, t + 1, 0, &vec![0f32; self.ldim], &mut cache)?;
        // Store only the active voice prefix (0..off) instead of the full 384-slot KV buffer (~3 MB vs ~18 MB),
        // so all built-in voices + "صدای من" stay hot in RAM and switching voices is instant.
        let row = self.h * self.d;
        let mut compact = Vec::with_capacity(self.l * 2 * off * row);
        if self.flow_split_cache {
            for cache_slot in cache.iter().take(self.l) {
                let full = cache_slot.try_extract_raw_tensor::<f32>().map_err(|e| e.to_string())?.1;
                for kv_idx in 0..2 {
                    let src = kv_idx * self.cap * row;
                    compact.extend_from_slice(&full[src..src + off * row]);
                }
            }
        } else {
            let full = cache[0].try_extract_raw_tensor::<f32>().map_err(|e| e.to_string())?.1;
            for a in 0..self.l * 2 {
                let src = a * self.cap * row;
                compact.extend_from_slice(&full[src..src + off * row]);
            }
        }
        let v = Arc::new((compact, off, prompt_pitch));
        let mut memo = self.voice_memo.lock().unwrap();
        memo.push((key, v.clone()));
        while memo.len() > 12 {
            memo.remove(0);
        }
        Ok(v)
    }

    fn decode_all(&self, latents: &[Vec<f32>], cancel: &(dyn Fn() -> bool + Sync)) -> Result<Vec<f32>, String> {
        if latents.len() > self.decoder_frames {
            return Err("speech decoder context limit exceeded".into());
        }
        struct DecGuard<'a> {
            pool: &'a Mutex<Vec<(ort::DynValue, Vec<ort::DynValue>)>>,
            item: Option<(ort::DynValue, Vec<ort::DynValue>)>,
        }
        impl Drop for DecGuard<'_> {
            fn drop(&mut self) {
                if let Some(it) = self.item.take() {
                    let mut p = self.pool.lock().unwrap_or_else(|e| e.into_inner());
                    if p.len() < 12 {
                        p.push(it);
                    }
                }
            }
        }
        let pooled = self.dec_pool.lock().unwrap().pop();
        let mut guard = DecGuard {
            pool: &self.dec_pool,
            item: Some(match pooled {
                Some((latent, mut st)) => {
                    for (dst, init) in st.iter_mut().zip(&self.dec_init) {
                        match init {
                            Arr::F32(_, v) => {
                                if let Ok((_, d)) = dst.try_extract_raw_tensor_mut::<f32>()
                                    && d.len() == v.len() {
                                    d.copy_from_slice(v);
                                    continue;
                                }
                                *dst = value_of(init);
                            }
                            Arr::Bool(_, v) => {
                                if let Ok((_, d)) = dst.try_extract_raw_tensor_mut::<bool>()
                                    && d.len() == v.len() {
                                    d.copy_from_slice(v);
                                    continue;
                                }
                                *dst = value_of(init);
                            }
                            Arr::I64(_, v) => {
                                if let Ok((_, d)) = dst.try_extract_raw_tensor_mut::<i64>()
                                    && d.len() == v.len() {
                                    d.copy_from_slice(v);
                                    continue;
                                }
                                *dst = value_of(init);
                            }
                        }
                    }
                    (latent, st)
                }
                None => {
                    let st: Vec<ort::DynValue> = self.dec_init.iter().map(value_of).collect();
                    let latent = Tensor::from_array(([1, 1, self.ldim], vec![0f32; self.ldim]))
                        .map_err(|e| e.to_string())?
                        .into_dyn();
                    (latent, st)
                }
            }),
        };
        let (latent, st) = guard.item.as_mut().unwrap();
        let mut latent_k8 = if self.s_dec_k8.is_some() {
            Some(Tensor::from_array(([1usize, 8, self.ldim], vec![0f32; 8 * self.ldim])).map_err(|e| e.to_string())?.into_dyn())
        } else {
            None
        };
        let mut out = Vec::with_capacity(latents.len() * 1920);
        let mut latent_k16 = if self.s_dec_k16.is_some() && latents.len() >= 16 {
            Some(tensor_f32(vec![1, 16, self.ldim], vec![0.0; 16 * self.ldim]))
        } else { None };
        let mut off = 0usize;
        let mut idx = 0usize;
        while idx < latents.len() {
            if cancel() {
                return Err("cancelled".to_string());
            }
            let batch = if idx + 16 <= latents.len() && self.s_dec_k16.is_some() {
                self.s_dec_k16.as_ref().zip(latent_k16.as_mut()).map(|(s,t)| (16,s,t))
            } else if idx + 8 <= latents.len() {
                self.s_dec_k8.as_ref().zip(latent_k8.as_mut()).map(|(s,t)| (8,s,t))
            } else { None };
            let batch_k = batch.as_ref().map_or(1, |b| b.0);
            let res = if let Some((_, session, l8)) = batch {
                {
                    let (_, values) = l8.try_extract_raw_tensor_mut::<f32>().map_err(|e| e.to_string())?;
                    for b in 0..batch_k {
                        let lt = &latents[idx + b];
                        let base = b * self.ldim;
                        for k in 0..self.ldim {
                            values[base + k] = lt[k] * self.emb_std[k] + self.emb_mean[k];
                        }
                    }
                }
                let mut feeds: Vec<(&str, ort::SessionInputValue)> = Vec::with_capacity(1 + st.len());
                feeds.push(("latent", input(l8)));
                for (i, s) in st.iter().enumerate() {
                    feeds.push((self.dec_in[1 + i].as_str(), input(s)));
                }
                session.run(feeds).map_err(|e| e.to_string())?
            } else {
                let lt = &latents[idx];
                {
                    let (_, values) = latent.try_extract_raw_tensor_mut::<f32>().map_err(|e| e.to_string())?;
                    for (k, value) in values.iter_mut().enumerate() {
                        *value = lt[k] * self.emb_std[k] + self.emb_mean[k];
                    }
                }
                let mut feeds: Vec<(&str, ort::SessionInputValue)> = Vec::with_capacity(1 + st.len());
                feeds.push(("latent", input(latent)));
                for (i, s) in st.iter().enumerate() {
                    feeds.push((self.dec_in[1 + i].as_str(), input(s)));
                }
                self.s_dec.run(feeds).map_err(|e| e.to_string())?
            };
            idx += batch_k;
            out.extend_from_slice(res[0].try_extract_raw_tensor::<f32>().map_err(|e| e.to_string())?.1);
            for (j, &o) in self.dec_out_small.iter().enumerate() {
                let slot = self.small_slots[j];
                let copied_in_place = if let (Ok((src_sh, src_s)), Ok((dst_sh, dst_s))) = (
                    res[o].try_extract_raw_tensor::<f32>(),
                    st[slot].try_extract_raw_tensor_mut::<f32>(),
                ) {
                    if src_sh == dst_sh && src_s.len() == dst_s.len() {
                        dst_s.copy_from_slice(src_s);
                        true
                    } else {
                        false
                    }
                } else if let (Ok((src_sh, src_s)), Ok((dst_sh, dst_s))) = (
                    res[o].try_extract_raw_tensor::<i64>(),
                    st[slot].try_extract_raw_tensor_mut::<i64>(),
                ) {
                    if src_sh == dst_sh && src_s.len() == dst_s.len() {
                        dst_s.copy_from_slice(src_s);
                        true
                    } else {
                        false
                    }
                } else if let (Ok((src_sh, src_s)), Ok((dst_sh, dst_s))) = (
                    res[o].try_extract_raw_tensor::<bool>(),
                    st[slot].try_extract_raw_tensor_mut::<bool>(),
                ) {
                    if src_sh == dst_sh && src_s.len() == dst_s.len() {
                        dst_s.copy_from_slice(src_s);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !copied_in_place {
                    st[slot] = copy_value(&res[o])?;
                }
            }
            let steps = self.steps_per_latent * batch_k;
            let mut next_off = off + steps;
            for (j, &o) in self.dec_out_kv.iter().enumerate() {
                let slot = self.cache_slots[j];
                let kv = res[o].try_extract_raw_tensor::<f32>().map_err(|e| e.to_string())?.1;
                let (shape, c) = st[slot].try_extract_raw_tensor_mut::<f32>().map_err(|e| e.to_string())?;
                let tcap = shape[2] as usize;
                let row = (shape[3] * shape[4]) as usize;
                let lead = (shape[0] * shape[1]) as usize;
                let write_at = if off + steps <= tcap {
                    off
                } else {
                    let keep = tcap.saturating_sub(steps);
                    for a in 0..lead {
                        let lane = a * tcap * row;
                        c.copy_within(lane + steps * row..lane + tcap * row, lane);
                    }
                    next_off = tcap;
                    keep
                };
                for a in 0..lead {
                    let src = a * steps * row;
                    let dst = (a * tcap + write_at) * row;
                    let lane_end = (a + 1) * tcap * row;
                    let count = (steps * row).min(lane_end.saturating_sub(dst));
                    if count != 0 {
                        c[dst..dst + count].copy_from_slice(&kv[src..src + count]);
                    }
                }
            }
            off = next_off;
        }
        Ok(out)
    }

    fn generate_chunk(&self, voice: &Voice, tokens: &[u32], temp_scale: f64, retry_available: bool, rng: &mut rand::rngs::StdRng, cancel: &(dyn Fn() -> bool + Sync)) -> Result<ChunkGeneration, String> {
        let mut text_emb = Vec::with_capacity(tokens.len() * self.dim);
        for &t in tokens {
            let t = t as usize;
            text_emb.extend_from_slice(&self.lut[t * self.dim..(t + 1) * self.dim]);
        }
        let sd = (self.temp * temp_scale).max(0.14).sqrt();
        let mut noise = || -> Vec<f32> { (0..self.ldim).map(|_| (rng.sample::<f64, _>(rand_distr::StandardNormal) * sd) as f32).collect() };
        let row = self.h * self.d;
        struct FlowGuard<'a> {
            pool: &'a Mutex<Vec<(Vec<ort::DynValue>, usize)>>,
            cache: Option<Vec<ort::DynValue>>,
            used: usize,
        }
        impl Drop for FlowGuard<'_> {
            fn drop(&mut self) {
                if let Some(c) = self.cache.take() {
                    let mut p = self.pool.lock().unwrap_or_else(|e| e.into_inner());
                    if p.len() < 12 {
                        p.push((c, self.used));
                    }
                }
            }
        }
        let pooled = self.flow_pool.lock().unwrap().pop();
        let mut guard = match pooled {
            Some((mut cache, prev_used)) => {
                let clear_to = prev_used.max(voice.off).min(self.cap);
                if self.flow_split_cache {
                    for (li, cache_slot) in cache.iter_mut().enumerate().take(self.l) {
                        if let Ok((_, buf)) = cache_slot.try_extract_raw_tensor_mut::<f32>() {
                            for kv_idx in 0..2 {
                                let a = li * 2 + kv_idx;
                                let src = a * voice.off * row;
                                let dst = kv_idx * self.cap * row;
                                buf[dst..dst + voice.off * row].copy_from_slice(&voice.cache[src..src + voice.off * row]);
                                if clear_to > voice.off {
                                    buf[dst + voice.off * row..dst + clear_to * row].fill(0.0);
                                }
                            }
                        }
                    }
                } else if let Ok((_, buf)) = cache[0].try_extract_raw_tensor_mut::<f32>() {
                    for a in 0..self.l * 2 {
                        let src = a * voice.off * row;
                        let dst = a * self.cap * row;
                        buf[dst..dst + voice.off * row].copy_from_slice(&voice.cache[src..src + voice.off * row]);
                        if clear_to > voice.off {
                            buf[dst + voice.off * row..dst + clear_to * row].fill(0.0);
                        }
                    }
                }
                FlowGuard { pool: &self.flow_pool, cache: Some(cache), used: voice.off }
            }
            None => {
                let mut cache = self.alloc_flow_cache();
                if self.flow_split_cache {
                    for (li, cache_slot) in cache.iter_mut().enumerate().take(self.l) {
                        if let Ok((_, buf)) = cache_slot.try_extract_raw_tensor_mut::<f32>() {
                            for kv_idx in 0..2 {
                                let a = li * 2 + kv_idx;
                                let src = a * voice.off * row;
                                let dst = kv_idx * self.cap * row;
                                buf[dst..dst + voice.off * row].copy_from_slice(&voice.cache[src..src + voice.off * row]);
                            }
                        }
                    }
                } else if let Ok((_, buf)) = cache[0].try_extract_raw_tensor_mut::<f32>() {
                    for a in 0..self.l * 2 {
                        let src = a * voice.off * row;
                        let dst = a * self.cap * row;
                        buf[dst..dst + voice.off * row].copy_from_slice(&voice.cache[src..src + voice.off * row]);
                    }
                }
                FlowGuard { pool: &self.flow_pool, cache: Some(cache), used: voice.off }
            }
        };
        let cache = guard.cache.as_mut().unwrap();
        let nan = vec![f32::NAN; self.ldim];
        let (lat, _, mut off) = self.flow_step(&nan, 1, &text_emb, tokens.len(), voice.off, &noise(), cache)?;
        guard.used = off;
        if exploded_frame(&lat) {
            reason(4);
            return Ok(ChunkGeneration::Rejected);
        }
        let mut latents = vec![lat];
        // Generous post-EOS frames + adaptive minimum step floor prevent premature EOS spikes (especially in
        // 8-bit quantized mobile FlowLM or fast-paced voices) from cutting off the final word or syllable.
        let frames_after_eos = 5;
        let est_tps = {
            let p = self.pace.lock().unwrap();
            p.get(voice.id).filter(|v| v.len() >= 4).map(|v| median(&mut v.clone()).clamp(2.0, 3.8)).unwrap_or(self.tps_est)
        };
        let min_eos_step = if tokens.len() >= 4 {
            ((tokens.len() as f64 / (est_tps * 1.12)) * self.frame_rate).floor() as usize
        } else {
            (tokens.len() * 3).max(4)
        };
        let max_gen_len = (((tokens.len() as f64 / (est_tps * 0.65).max(1.65) + self.gen_pad + 1.4) * self.frame_rate).ceil() as usize)
            .min(self.cap.saturating_sub(off + 1));
        // A generated frame always has the same input shapes. Keep its tensors
        // for the whole chunk instead of rebuilding four ONNX inputs per frame.
        let empty_text = tensor_f32(vec![1, 0, self.dim], Vec::new());
        let mut sequence = tensor_f32(vec![1, 1, self.ldim], vec![0.0; self.ldim]);
        let mut noise_input = tensor_f32(vec![1, self.ldim], vec![0.0; self.ldim]);
        let mut offset_input = Tensor::from_array((Vec::<usize>::new(), vec![0i64]))
            .map_err(|e| e.to_string())?.into_dyn();
        let tensor_error = |e: ort::Error| e.to_string();
        let mut eos_step: Option<usize> = None;
        for step in 0..max_gen_len {
            let finished = eos_step.is_some_and(|end| step >= end + frames_after_eos);
            // The last usable frame can also be the natural end of the chunk.
            // Only request a split if another frame would exceed the decoder window.
            if latents.len() == self.decoder_frames && !finished {
                return Ok(ChunkGeneration::DecoderLimit);
            }
            if step % 2 == 1 && cancel() {
                return Err("cancelled".to_string());
            }
            let last = latents.last().unwrap();
            sequence.try_extract_raw_tensor_mut::<f32>().map_err(tensor_error)?.1.copy_from_slice(last);
            offset_input.try_extract_raw_tensor_mut::<i64>().map_err(tensor_error)?.1[0] = off as i64;
            for value in noise_input.try_extract_raw_tensor_mut::<f32>().map_err(tensor_error)?.1 {
                *value = (rng.sample::<f64, _>(rand_distr::StandardNormal) * sd) as f32;
            }
            // The ending frame is discarded. Advance the RNG as before so a
            // subsequent retry still receives the same noise sequence.
            if finished {
                break;
            }
            let (lat, eos, o) = self.run_flow_step(&sequence, &empty_text, &offset_input, &noise_input, off, cache)?;
            off = o;
            guard.used = off;
            if eos && step >= min_eos_step && eos_step.is_none() {
                eos_step = Some(step);
            }
            if exploded_frame(&lat) {
                reason(4);
                return Ok(ChunkGeneration::Rejected);
            }
            latents.push(lat);
            // A frozen run outside the six frames excluded by the final check
            // stays rejected even if the remaining frames recover. Keep the final
            // take's original fallback behavior.
            if retry_available && latents.len() >= 16 && latents.len() % 8 == 0
                && has_frozen_latents(&latents, true)
            {
                reason(6);
                return Ok(ChunkGeneration::Rejected);
            }
        }
        Ok(ChunkGeneration::Audio { latents, hit_eos: eos_step.is_some() })
    }


    fn dead_air_regions(&self, p: &[f32], rel_floor: f64, win: f64, density: f64) -> Vec<(usize, usize)> {
        let r = rms(p);
        if r < 1e-6 || r.is_nan() || p.len() < 3 {
            return Vec::new();
        }
        let quiet: Vec<bool> = p.iter().map(|x| (x.abs() as f64) < rel_floor * r).collect();
        let w = ((win * RATE as f64) as usize).max(1);
        let dens = window_mean(&quiet.iter().map(|q| if *q { 1.0 } else { 0.0 }).collect::<Vec<f32>>(), w);
        let solid: Vec<bool> = dens.iter().map(|d| *d as f64 >= density).collect();
        let mut out: Vec<(usize, usize)> = Vec::new();
        let mut i = 0;
        while i < solid.len() {
            if solid[i] {
                let a = i;
                while i < solid.len() && solid[i] {
                    i += 1;
                }
                let (mut s, mut e) = (a, i);
                while s > 0 && quiet[s - 1] {
                    s -= 1;
                }
                while e < p.len() && quiet[e] {
                    e += 1;
                }
                out.push((s, e));
            } else {
                i += 1;
            }
        }
        let mut merged: Vec<(usize, usize)> = Vec::new();
        for (s, e) in out {
            if let Some(m) = merged.last_mut()
                && s <= m.1 {
                m.1 = m.1.max(e);
                continue;
            }
            merged.push((s, e));
        }
        merged
    }

    fn solid_fraction(&self, speech: &[f32]) -> f64 {
        if speech.len() < 3 {
            return 1.0;
        }
        let w = ((0.04 * RATE as f64) as usize).max(1);
        let n = speech.len() / w;
        if n == 0 {
            return 1.0;
        }
        let floor = 0.05f64.min(0.5 * rms(speech));
        (0..n).filter(|i| rms(&speech[i * w..(i + 1) * w]) >= floor).count() as f64 / n as f64
    }

    fn speech_bounds(&self, p: &[f32]) -> (usize, usize) {
        let r = rms(p);
        if r < 1e-6 || r.is_nan() {
            return (0, p.len());
        }
        // Gentle boundary threshold + generous padding preserves soft Persian fricatives/plosives and quiet final words at chunk edges
        let loud: Vec<f32> = p.iter().map(|x| if x.abs() as f64 >= 0.008 * r { 1.0 } else { 0.0 }).collect();
        let w = ((0.025 * RATE as f64) as usize).max(1);
        let dens = window_mean(&loud, 2 * w);
        let idx: Vec<usize> = dens.iter().enumerate().filter(|(_, d)| **d >= 0.12).map(|(i, _)| i).collect();
        if idx.is_empty() {
            return (0, p.len());
        }
        let start = idx[0].saturating_sub((0.095 * RATE as f64) as usize);
        let end = (idx[idx.len() - 1] + (0.210 * RATE as f64) as usize).min(p.len());
        (start, end)
    }

    fn compress_pauses(&self, a: &[f32], max_pause: f64, keep: f64) -> Vec<f32> {
        let regions: Vec<(usize, usize)> = self
            .dead_air_regions(a, 0.03, 0.25, 0.90)
            .into_iter()
            .filter(|(s, e)| e - s > (max_pause * RATE as f64) as usize)
            .collect();
        if regions.is_empty() {
            return a.to_vec();
        }
        let f = ((0.008 * RATE as f64) as usize).max(1);
        let mut out = Vec::with_capacity(a.len());
        let mut pos = 0;
        for (s, e) in regions {
            out.extend_from_slice(&a[pos.min(a.len())..s.max(pos).min(a.len())]);
            let mut seg = a[s..(s + (keep * RATE as f64) as usize).min(e)].to_vec();
            if seg.len() > 2 * f {
                let ramp = audio::linspace(1.0, 0.0, f);
                let n = seg.len();
                for i in 0..f {
                    seg[n - f + i] *= ramp[i];
                }
            }
            out.extend(seg);
            let nxt = &a[e.min(a.len())..(e + f).min(a.len())];
            if nxt.len() == f {
                let ramp = audio::linspace(0.0, 1.0, f);
                out.extend(nxt.iter().zip(ramp.iter()).map(|(x, r)| x * r));
            } else {
                out.extend_from_slice(nxt);
            }
            pos = e + f;
        }
        if pos < a.len() {
            out.extend_from_slice(&a[pos..]);
        }
        out
    }

    /// A gap below zero is a join inside a phrase, where nothing is written: the two takes' own silence there goes and only the
    /// gap is left (with it, each join was heard as a stop of a quarter of a second in the middle of a phrase).
    fn stitch(&self, segments: Vec<(Vec<f32>, f64)>) -> Vec<f32> {
        if segments.is_empty() {
            return Vec::new();
        }
        let mut levels: Vec<f64> = segments.iter().filter(|(p, _)| !p.is_empty()).map(|(p, _)| rms(p)).collect();
        let target = if levels.is_empty() { 0.0 } else { median(&mut levels) };
        let f = ((0.008 * RATE as f64) as usize).max(1);
        let mut out = Vec::new();
        let joined: Vec<bool> = segments.iter().map(|(_, g)| *g < 0.0).chain([false]).collect();
        for (i, (mut p, gap)) in segments.into_iter().enumerate() {
            let gap = gap.abs();
            if joined[i] || joined[i + 1] {
                p = trim_join(p, joined[i], joined[i + 1]);
            }
            let r = rms(&p);
            if r > 1e-6 && target > 1e-6 {
                let g = (target / r).clamp(0.4, 2.5) as f32;
                for x in p.iter_mut() {
                    *x *= g;
                }
            }
            if p.len() > 2 * f {
                let n = p.len();
                let denom = f as f32;
                for i in 0..f {
                    let w = 0.5 * (1.0 - (std::f32::consts::PI * i as f32 / denom).cos());
                    p[i] *= w;
                    p[n - f + i] *= 1.0 - w;
                }
            }
            if gap > 0.0 {
                out.extend(std::iter::repeat_n(0f32, (gap * RATE as f64) as usize));
            }
            out.extend(p);
        }
        let peak = out.iter().fold(0f32, |m, x| m.max(x.abs()));
        if peak > 0.98 {
            let g = 0.98 / peak;
            for x in out.iter_mut() {
                *x *= g;
            }
        }
        // The individual clips have been cleaned already. Keep the requested clause gaps.
        out
    }


    fn generate_checked(&self, voice: &Voice, chunk: &str, rng: &mut rand::rngs::StdRng, depth: usize, cache: Option<(&ExportSpeech, &Weak<VoicePrompt>)>, cancel: &(dyn Fn() -> bool + Sync)) -> Result<Vec<f32>, String> {
        let encoded = self.sp.encode(&spelled_for(voice.id, chunk));
        let tokens = encoded.len();
        if tokens == 0 {
            return Ok(Vec::new());
        }
        let learned_pitch = {
            let p = self.pitch.lock().unwrap();
            p.get(voice.id).filter(|v| v.len() >= 5).map(|v| median(&mut v.clone()))
        };
        let (usual, pitch_tol) = match learned_pitch {
            Some(u) => (Some(u), 0.22),
            None => (voice.prompt_pitch, 0.32),
        };
        let rate = {
            let p = self.pace.lock().unwrap();
            p.get(voice.id).filter(|v| v.len() >= 5).map(|v| median(&mut v.clone()))
        };
        let expected_raw = tokens as f64 / self.tps_est;
        let length_scale = {
            let p = self.length_scale.lock().unwrap();
            // A voice not learned yet starts from the other voices' median (every voice measured speaks at about
            // 50-55% of the manifest's estimate), else 0.55; starting at 1.0 failed its first ~10 takes as too short.
            p.get(voice.id).filter(|v| v.len() >= 5).map(|v| median(&mut v.clone()).clamp(0.30, 1.60)).unwrap_or_else(|| {
                let mut others: Vec<f64> = p.values().filter(|v| v.len() >= 5).map(|v| median(&mut v.clone())).collect();
                if others.is_empty() { 0.55 } else { median(&mut others).clamp(0.30, 1.60) }
            })
        };
        let expected_loose = expected_raw * length_scale;
        // At most the fixed floor; for a voice that is typically sparser, 80% of its own median (never below 0.30).
        let min_frac = {
            let p = self.density.lock().unwrap();
            p.get(voice.id).filter(|v| v.len() >= 5).map(|v| (0.80 * median(&mut v.clone())).clamp(0.30, MIN_SOLID_FRAC)).unwrap_or(MIN_SOLID_FRAC)
        };
        let word_count = words_count_of(chunk);
        let mut best: Option<Vec<f32>> = None;
        let mut best_key: Option<[f64; 12]> = None;
        let mut best_voiced = false;
        let mut best_complete = false;
        let mut best_same_voice = false;
        let mut best_heard: Option<(Option<f64>, Vec<String>)> = None;
        let allow_repeat = chunk_has_reduplication(chunk);
        let mut cut_short = 0;
        let mut hit_decoder_limit = false;
        let mut last_wrong: Option<(Vec<String>, bool, bool, bool)> = None;
        let rtf = read_rtf();
        let base_tries = MAX_TRIES.load(std::sync::atomic::Ordering::Relaxed);
        let adaptive_tries = if voice.quick {
            1
        } else if cfg!(shell) {
            if rtf < 1.30 {
                1
            } else {
                base_tries.min(2)
            }
        } else if rtf < 1.15 {
            1
        } else if rtf < 1.55 {
            base_tries.min(2)
        } else {
            base_tries
        };
        // Cap live/mobile retries at 3 so clean takes still return immediately on take 0 while
        // stuttered or truncated clauses get a deterministic low-temperature (0.55) retry before splitting.
        let hard_cap = if voice.quick || cfg!(shell) {
            3
        } else {
            adaptive_tries.clamp(2, 3)
        };
        // On the tablet (and desktop quick-start chunks) the full listening pass is off, so repeated or
        // skipped words used to pass. One fast Vosk listen per voiced take now catches those clear faults.
        let shell_listen = ((cfg!(shell) && !voice.quick) || (!cfg!(shell) && voice.quick))
            && SHELL_LISTEN.load(std::sync::atomic::Ordering::Relaxed)
            && asr::ready();
        let mut best_words_ok = true;
        for take in 0..(hard_cap + 2) {
            if take >= hard_cap && best_same_voice {
                break;
            }
            if take >= adaptive_tries && best_voiced && best_complete && best_same_voice && best_words_ok {
                break;
            }
            PROFILE[5].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if take == 0 {
                PROFILE[4].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            if cancel() {
                return Err("cancelled".to_string());
            }
            let temp_scale = match take {
                0 => if tokens <= 4 || word_count <= 2 || (voice.quick && word_count == 1) {
                    0.65
                } else if word_count >= 9 || tokens >= 22 {
                    0.68
                } else {
                    0.74
                },
                1 => 0.62,
                2 => 0.50,
                3 => 0.42,
                _ => 0.36,
            };
            // Never sleep to cool down while starting up or refilling a low playback buffer
            if !voice.quick {
                cool_down();
            }
            let t = std::time::Instant::now();
            let retry_available = take + 1 < hard_cap || (!best_same_voice && take + 1 < hard_cap + 2);
            let generated = self.generate_chunk(voice, &encoded, temp_scale, retry_available, rng, cancel)?;
            lap(0, t);
            let (latents, hit_eos) = match generated {
                ChunkGeneration::Audio { latents, hit_eos } => (latents, hit_eos),
                ChunkGeneration::Rejected => {
                    continue;
                }
                ChunkGeneration::DecoderLimit => {
                    hit_decoder_limit = true;
                    let words = split_ws(chunk);
                    if words.len() >= 2 {
                        // Regenerate the smaller phrases once instead of retrying the same
                        // oversized chunk. A split always reduces the number of words.
                        let half = words.len() / 2;
                        let mut first = self.generate_checked(voice, &words[..half].join(" "), rng, depth + 1, None, cancel)?;
                        let second = self.generate_checked(voice, &words[half..].join(" "), rng, depth + 1, None, cancel)?;
                        if !first.is_empty() && !second.is_empty() {
                            first.extend(std::iter::repeat_n(0f32, (RATE as f64 * 0.055) as usize));
                            first.extend(second);
                            return Ok(first);
                        }
                        break;
                    }
                    continue;
                }
            };
            let frozen = has_frozen_latents(&latents, hit_eos);
            let stuttered = !allow_repeat && has_latent_stutter(&latents);
            let clipped_eos = !hit_eos && word_count <= 18;
            if frozen || stuttered || (clipped_eos && retry_available) {
                if frozen || stuttered { reason(2); } else { reason(3); }
                continue;
            }
            let t = std::time::Instant::now();
            let a = self.decode_all(&latents, cancel)?;
            lap(1, t);
            let t_check = std::time::Instant::now();
            let finite_ok = !a.is_empty() && a.iter().all(|x| x.is_finite() && x.abs() < 4.0);
            let (s0, e0) = if finite_ok { self.speech_bounds(&a) } else { (0, 0) };
            let speech = if finite_ok && e0 > s0 {
                audio::settle_tail(self.compress_pauses(&a[s0..e0], 0.22, 0.09), RATE)
            } else {
                Vec::new()
            };
            let dur = speech.len() as f64 / RATE as f64;
            let r = if speech.is_empty() { 0.0 } else { rms(&speech) };
            let frac = if speech.is_empty() { 0.0 } else { self.solid_fraction(&speech) };
            let solid = frac * dur;
            let regions = if speech.is_empty() { Vec::new() } else { self.dead_air_regions(&speech, 0.03, 0.25, 0.90) };
            let dead = regions.iter().map(|(i, j)| j - i).max().map(|m| m as f64 / RATE as f64).unwrap_or(0.0);
            let loud_ok = finite_ok && r >= 0.02;
            let mut dur_ok = 0.30 * expected_loose <= solid && solid <= 1.6 * expected_loose;
            let ratio = match rate {
                Some(rt) if tokens >= 3 => solid / (tokens as f64 / rt),
                _ => 1.0,
            };
            // Reject markedly short takes before they can become a fallback.
            // A learned voice pace or a missing end marker corroborates that speech is missing.
            if clearly_truncated(word_count, solid / expected_loose, ratio, hit_eos) {
                reason(0);
                lap(2, t_check);
                continue;
            }
            let pace_ok = (PACE_LOW..=PACE_HIGH).contains(&ratio);
            // Reject noisy takes before ranking so a retry fallback cannot select them.
            if !loud_ok || audio::is_digital_noise(&speech, RATE) || audio::has_digital_burst(&speech, RATE) {
                reason(1);
                lap(2, t_check);
                continue;
            }
            let (pitch, pitch_start, pitch_mid, pitch_tail, voiced_frac) = audio::voice_quality_thirds(&speech, RATE);
            let voiced_ok = dur < 0.65 || (pitch.is_some() && voiced_frac >= 0.08);
            let whole_voice_ok = match (pitch, usual) {
                (Some(p), Some(u)) => (p / u).log2().abs() < pitch_tol,
                (None, Some(_)) if dur >= 0.65 => false,
                _ => voiced_ok,
            };
            let tail_tol = (pitch_tol + 0.08).min(0.34);
            let segs: Vec<f64> = [pitch_start, pitch_mid, pitch_tail].into_iter().flatten().collect();
            let intra_voice_ok = if segs.len() >= 2 {
                let (lo, hi) = segs.iter().fold((f64::INFINITY, 0.0f64), |(a, b), &v| (a.min(v), b.max(v)));
                let shift_ok = (hi / lo).log2().abs() < 0.34;
                // Allow natural declarative downward declination slightly further than upward jumps.
                let usual_ok = usual.is_none_or(|u| {
                    segs.iter().all(|&s| {
                        let d = (s / u).log2();
                        if d < 0.0 { (-d) < (tail_tol + 0.04).min(0.38) } else { d < tail_tol }
                    })
                });
                shift_ok && usual_ok
            } else {
                true
            };
            let same_voice = whole_voice_ok && intra_voice_ok;
            lap(2, t_check);
            // In quick/low-buffer or mobile live mode, accept immediately once voice is clean, non-noisy,
            // non-stuttering, finished cleanly (hit_eos), not skipped (too short), AND not bloated (repeated words!),
            // skipping the expensive Vosk ASR resample + Kaldi decode pass whose result would be unused here.
            let min_solid_frac = if tokens >= 6 { 0.62 } else { 0.50 };
            // Length only against the voice's calibrated scale. The learned pace (`rate`) measures the same thing
            // (tokens per second of solid speech) but is learned only from accepted takes, so it drifts fast and
            // failed 350 of 1776 sections on a long export; it still feeds pace_ok and clearly_truncated.
            let not_skipped = solid >= min_solid_frac * expected_loose;
            // Against the voice's own learned length the spread is wide (short clauses vary most), so allow 1.8x;
            // a stutter or repeated phrase is caught separately by the latent-stutter check.
            // (+0.45 s: a one- or two-word piece such as «صفحه‌ی یازده» carries a fixed onset and slower citation
            // pace that the per-token estimate misses; on the table of contents such pieces failed 2-4x.)
            let not_bloated = solid <= 1.54 * expected_loose + 0.42;
            let complete = (hit_eos || word_count > 16) && not_skipped && not_bloated;
            #[cfg(debug_assertions)]
            if std::env::var_os("KHANA_TAKE_DEBUG").is_some() {
                eprintln!(
                    "take{take} tok={tokens} solid={solid:.2} exp={expected_loose:.2} x={:.2} frac={frac:.2} eos={hit_eos} voiced={voiced_ok} same={same_voice} p={:.0} ps={:.0} pt={:.0} u={:.0} | {chunk}",
                    solid / expected_loose.max(0.01),
                    pitch.unwrap_or(0.0),
                    pitch_start.unwrap_or(0.0),
                    pitch_tail.unwrap_or(0.0),
                    usual.unwrap_or(0.0)
                );
            }
            if expected_raw > 0.0 {
                REASONS[16].fetch_add((100.0 * solid / expected_raw).round() as u64, std::sync::atomic::Ordering::Relaxed);
                reason(17);
                REASONS[18].fetch_add((100.0 * frac).round() as u64, std::sync::atomic::Ordering::Relaxed);
                // Learn this voice's length scale only from takes that ended cleanly in the right voice.
                if hit_eos && voiced_ok && same_voice && dead <= 0.30 && tokens >= 4 && solid > 0.2 {
                    let mut p = self.length_scale.lock().unwrap();
                    let v = p.entry(voice.id.to_string()).or_default();
                    v.push(solid / expected_raw);
                    if v.len() > 60 {
                        let drop_n = v.len() - 60;
                        v.drain(..drop_n);
                    }
                    drop(p);
                    let mut d = self.density.lock().unwrap();
                    let v = d.entry(voice.id.to_string()).or_default();
                    v.push(frac);
                    if v.len() > 60 {
                        let drop_n = v.len() - 60;
                        v.drain(..drop_n);
                    }
                    drop(d);
                    self.save_stats(false);
                }
            }
            let listen_active = !voice.quick && !cfg!(shell) && LISTEN.load(std::sync::atomic::Ordering::Relaxed);
            let audio_ok = voiced_ok && same_voice && complete && frac >= min_frac && dead <= 0.30;
            // (only for a take that would otherwise be accepted: a take retried anyway needs no listening)
            let pre_heard = if shell_listen && audio_ok {
                let t = std::time::Instant::now();
                let h = asr::heard_score(chunk, &speech, RATE);
                lap(3, t);
                Some(h)
            } else {
                None
            };
            let words_bad = pre_heard.as_ref().is_some_and(|(h, m)| asr::heard_bad(*h, m));
            if audio_ok && words_bad {
                reason(19);
            }
            // Diagnostics: which test stopped a scored take from being accepted at once (a take can fail several).
            if !listen_active && !audio_ok {
                if !voiced_ok { reason(7); }
                if !same_voice { reason(8); }
                if !complete {
                    reason(9);
                    if !(hit_eos || word_count > 16) { reason(12); }
                    if solid < min_solid_frac * expected_loose { reason(13); }
                    if !not_bloated { reason(15); }
                }
                if frac < min_frac { reason(10); }
                if dead > 0.30 { reason(11); }
            }
            if !listen_active && audio_ok && !words_bad {
                if pace_ok && tokens >= 6 && solid > 0.2 {
                    let mut p = self.pace.lock().unwrap();
                    let v = p.entry(voice.id.to_string()).or_default();
                    v.push(tokens as f64 / solid);
                    if v.len() > 60 {
                        let drop_n = v.len() - 60;
                        v.drain(..drop_n);
                    }
                }
                if let Some(pi) = pitch
                    && dur > 1.0 {
                    let mut p = self.pitch.lock().unwrap();
                    let v = p.entry(voice.id.to_string()).or_default();
                    v.push(pi);
                    if v.len() > 40 {
                        let drop_n = v.len() - 40;
                        v.drain(..drop_n);
                    }
                }
                if let Some((memo, prompt)) = cache {
                    memo.remember(voice.id, prompt, chunk, &speech);
                }
                return Ok(speech);
            }
            let t = std::time::Instant::now();
            let had_pre_heard = pre_heard.is_some();
            let (heard, missing) = if let Some(h) = pre_heard {
                h
            } else if voiced_ok && listen_active && adaptive_tries > 1 {
                asr::heard_score(chunk, &speech, RATE)
            } else {
                (None, Vec::new())
            };
            lap(3, t);
            let words_ok = if shell_listen {
                !words_bad
            } else if LISTEN_LIGHT.load(std::sync::atomic::Ordering::Relaxed) || cfg!(shell) {
                !asr::heard_clear_fault(heard, &missing)
            } else {
                asr::heard_ok(heard, &missing)
            };
            let heard_clean = heard.is_some() && words_ok && missing.is_empty() && heard.unwrap() >= 0.9;
            if heard_clean {
                dur_ok = solid <= 1.6 * expected_loose;
            }
            let solid_ok = frac >= min_frac + 0.05 || heard_clean && frac >= min_frac.min(0.40);
            let b = |x: bool| if x { 1.0 } else { 0.0 };
            let key = [b(voiced_ok), b(same_voice), b(complete), b(hit_eos), b(words_ok), b(solid_ok), b(dur_ok), b(pace_ok || heard_clean), -(missing.len() as f64), heard.unwrap_or(1.0),
                       -(1.0 - ratio).abs(), if dead <= 0.35 { 0.0 } else { -dead }];
            if best_key.is_none_or(|bk| key.partial_cmp(&bk) == Some(std::cmp::Ordering::Greater)) {
                best = Some(speech.clone());
                best_key = Some(key);
                best_voiced = voiced_ok;
                best_complete = complete;
                best_same_voice = same_voice;
                best_words_ok = words_ok;
                best_heard = Some((heard, missing.clone()));
            }
            reason(5);
            if !listen_active && voiced_ok && same_voice && complete && solid_ok && dead <= 0.35 && !words_bad && (!shell_listen || had_pre_heard) {
                return Ok(speech);
            }
            if voiced_ok && same_voice && hit_eos && words_ok && dur_ok && (pace_ok || heard_clean) && solid_ok && dead <= 0.35 {
                if pace_ok && tokens >= 6 && solid > 0.2 {
                    let mut p = self.pace.lock().unwrap_or_else(|e| e.into_inner());
                    let v = p.entry(voice.id.to_string()).or_default();
                    v.push(tokens as f64 / solid);
                    let n = v.len();
                    if n > 60 {
                        v.drain(..n - 60);
                    }
                }
                if let Some(pi) = pitch
                    && dur > 1.0 {
                    let mut p = self.pitch.lock().unwrap_or_else(|e| e.into_inner());
                    let v = p.entry(voice.id.to_string()).or_default();
                    v.push(pi);
                    let n = v.len();
                    if n > 40 {
                        v.drain(..n - 40);
                    }
                }
                if let Some((memo, prompt)) = cache {
                    memo.remember(voice.id, prompt, chunk, &speech);
                }
                self.save_stats(false);
                return Ok(speech);
            }
            if missing.len() == 1 && missing[0].ends_with('$') && heard.is_some_and(|h| h >= 0.85) {
                cut_short += 1;
            }
            if cut_short >= 2 && best_voiced {
                break;
            }
            let mut miss_sorted = missing.clone();
            miss_sorted.sort();
            let wrong_now = (miss_sorted, words_ok, dur_ok, pace_ok);
            let repeats = last_wrong.as_ref() == Some(&wrong_now) && voiced_ok && same_voice;
            last_wrong = Some(wrong_now);
            if repeats && take >= 1 && best_voiced && best_complete {
                if let Some((h, m)) = &best_heard
                    && !asr::heard_bad(*h, m) {
                    return Ok(best.unwrap());
                }
                break;
            }
            if take >= 2 && best_voiced && best_same_voice && best_complete
                && let Some((h, m)) = &best_heard
                    && !asr::heard_bad(*h, m) {
                        return Ok(best.unwrap());
                    }
        }
        let words = split_ws(chunk);
        let split_headroom = if cfg!(shell) { 2.40 } else { 1.25 };
        if !best_voiced || !best_complete || (!voice.quick && !cfg!(shell) && rtf >= split_headroom) || (shell_listen && !best_words_ok) {
            if (!best_voiced || !best_complete) && words.len() >= 2 && (depth == 0 || (depth == 1 && best.is_none())) {
                let half = words.len() / 2;
                let a = self.generate_checked(voice, &words[..half].join(" "), rng, depth + 1, None, cancel)?;
                let b = self.generate_checked(voice, &words[half..].join(" "), rng, depth + 1, None, cancel)?;
                if !a.is_empty() && !b.is_empty() {
                    let mut joined = a;
                    joined.extend(std::iter::repeat_n(0f32, (RATE as f64 * 0.055) as usize));
                    joined.extend(b);
                    return Ok(joined);
                }
            }
            if let Some((h, m)) = &best_heard
                && h.is_some() && asr::heard_bad(*h, m) && words.len() >= 2 && depth == 0 {
                let half = words.len() / 2;
                let a = self.generate_checked(voice, &words[..half].join(" "), rng, 1, None, cancel)?;
                let b = self.generate_checked(voice, &words[half..].join(" "), rng, 1, None, cancel)?;
                if !a.is_empty() && !b.is_empty() {
                    let mut joined = a;
                    joined.extend(std::iter::repeat_n(0f32, (RATE as f64 * 0.06) as usize));
                    joined.extend(b);
                    let (heard, missing) = asr::heard_score(chunk, &joined, RATE);
                    if heard.is_some() && missing.len() <= m.len() {
                        return Ok(joined);
                    }
                }
            }
        }
        if hit_decoder_limit && best.as_ref().is_none_or(Vec::is_empty) {
            return Err("بخشی از متن برای پردازش صدا بیش از حد طولانی است.".into());
        }
        Ok(best.unwrap_or_default())
    }


    pub fn plan_text(&self, text: &str) -> Vec<(f64, Vec<(String, f64)>)> {
        self.plan_text_kinds(text).into_iter().map(|(g, p, _)| (g, p)).collect()
    }

    pub fn plan_text_kinds(&self, text: &str) -> Vec<PlannedSentence> {
        self.plan_text_near(text, "", "")
    }

    /// `before`, `after`: the book's text around this one, which tells the tense of verbs written alike (see tense.rs)
    pub fn plan_text_near(&self, text: &str, before: &str, after: &str) -> Vec<PlannedSentence> {
        let mut raw_sents: Vec<(usize, String)> = Vec::new();
        for (pi, para) in split(r"\n\s*\n", text).into_iter().enumerate() {
            for sent in planner::split_sentences(&para) {
                raw_sents.push((pi, sent));
            }
        }
        if raw_sents.is_empty() {
            return Vec::new();
        }
        let planned: Vec<Mutex<Option<PlannedPhrases>>> = (0..raw_sents.len()).map(|_| Mutex::new(None)).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let plan_workers = if cfg!(shell) { 2usize } else { 4usize };
        std::thread::scope(|s| {
            for _ in 0..plan_workers.min(raw_sents.len()) {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if i >= raw_sents.len() {
                        break;
                    }
                    let sent = &raw_sents[i].1;
                    let plan = match planner::plan_phrases(sent, &self.g2p, &self.sp) {
                        Ok(p) => Some(p),
                        Err(_) => {
                            let clean = sub(r"[^؀-ۿ‌A-Za-z0-9\s.,،؛:!?؟«»()\-]", " ", sent);
                            if strip(&clean).is_empty() {
                                None
                            } else {
                                planner::plan_phrases(&clean, &self.g2p, &self.sp).ok()
                            }
                        }
                    };
                    *planned[i].lock().unwrap() = plan;
                });
            }
        });
        let mut sentences = Vec::with_capacity(raw_sents.len());
        let mut last: Option<prosody::Kind> = None;
        let mut cur_para: Option<usize> = None;
        let mut gap = PARAGRAPH_GAP;
        let mut told = before.to_string();
        let sents: Vec<(usize, String)> = raw_sents.clone();
        for (i, (pi, sent)) in raw_sents.into_iter().enumerate() {
            if i > 0 {
                told.push(if sents[i - 1].0 == pi { ' ' } else { '\n' });
                told.push_str(&sents[i - 1].1);
            }
            if cur_para != Some(pi) {
                gap = last.map_or(PARAGRAPH_GAP, |k| prosody::gap_after(k, PARAGRAPH_GAP));
                cur_para = Some(pi);
            }
            let Some(mut plan) = planned[i].lock().unwrap().take() else { continue };
            let next: Vec<&str> = sents[i + 1..].iter().take(4).map(|s| s.1.as_str()).collect();
            let is_taught = |w: &str| self.g2p.taught(w);
            crate::tense::settle(&sent, crate::tense::tail(&told), &format!("{}\n{after}", next.join(" ")), &is_taught, &mut plan);
            let checked = |plan: &mut Vec<(String, f64)>| crate::checked::settle(&sent, (crate::tense::tail(&told), &format!("{} {after}", next.join(" "))), &is_taught, plan);
            checked(&mut plan);
            if sent.trim() == crate::app::END_WORD && !self.g2p.taught("پایان") && !self.g2p.taught("متن") {
                plan = vec![(END_SOUNDS.to_string(), 0.0)];
            }
            if !plan.is_empty() {
                let mut kind = prosody::kind_of(&sent);
                // a piece that stops in the middle of a sentence is no title, nor does its voice fall
                if i + 1 == sents.len() && matches!(kind, prosody::Kind::Title | prosody::Kind::Statement) && !sent.trim_end().ends_with(['.', '»', ')', '"']) && goes_on(after) {
                    kind = prosody::Kind::Continues;
                    if let Some(ph) = plan.last_mut().map(|p| &mut p.0)
                        && let Some(said) = split_ws(ph).last().map(|w| w.to_string())
                        && let Some(word) = planner::last_word_before(&sent, after, &said, &self.g2p)
                        && let Some(prefix) = ph.trim_end().strip_suffix(&said)
                    {
                        *ph = format!("{prefix}{word}");
                        checked(&mut plan);
                    }
                }
                sentences.push((gap, plan, kind));
                gap = prosody::gap_after(kind, SENTENCE_GAP);
                last = Some(kind);
            }
        }
        sentences
    }

    pub fn synthesize_text(&self, text: &str, voice_id: &str, wav: &Path, workers: usize, quick: bool, cancel: &(dyn Fn() -> bool + Sync)) -> Result<Vec<f32>, String> {
        self.synthesize_text_in_order(text, voice_id, wav, workers, quick, None, cancel)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn synthesize_text_in_order(&self, text: &str, voice_id: &str, wav: &Path, workers: usize, quick: bool, order: Option<u64>, cancel: &(dyn Fn() -> bool + Sync)) -> Result<Vec<f32>, String> {
        self.synthesize_text_with_speed(text, voice_id, wav, 1.0, workers, quick, false, order, cancel)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn synthesize_text_with_speed(&self, text: &str, voice_id: &str, wav: &Path, speed: f64, workers: usize, quick: bool, skip_prosody: bool, order: Option<u64>, cancel: &(dyn Fn() -> bool + Sync)) -> Result<Vec<f32>, String> {
        let sentences = self.plan_text_kinds(text);
        if sentences.is_empty() && !planner::letter_words(text).is_empty() {
            return Err(MISSING_SPEECH.to_string());
        }
        self.synthesize_planned_in_order(&sentences, voice_id, wav, speed, workers, quick, skip_prosody, order, cancel)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn synthesize_planned_in_order(
        &self,
        sentences: &[PlannedSentence],
        voice_id: &str,
        wav: &Path,
        speed: f64,
        workers: usize,
        quick: bool,
        skip_prosody: bool,
        order: Option<u64>,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Vec<f32>, String> {
        self.synthesize_planned(sentences, voice_id, wav, speed, workers, quick, skip_prosody, order, None, cancel)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn synthesize_planned(
        &self,
        sentences: &[PlannedSentence],
        voice_id: &str,
        wav: &Path,
        speed: f64,
        workers: usize,
        quick: bool,
        skip_prosody: bool,
        order: Option<u64>,
        export: Option<&ExportSpeech>,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Vec<f32>, String> {
        if sentences.is_empty() {
            return Ok(Vec::new());
        }
        let speed = speed.clamp(0.5, 2.5);
        if cancel() {
            return Err("cancelled".to_string());
        }
        let vc = self.voice_cache(wav)?;
        if cancel() {
            return Err("cancelled".to_string());
        }
        let voice = Voice { id: voice_id, cache: &vc.0, off: vc.1, quick, prompt_pitch: vc.2 };
        let prompt = export.map(|_| Arc::downgrade(&vc));
        let cache = export.zip(prompt.as_ref());
        let chunker = Chunker { tok: &self.sp };
        let mut jobs: Vec<(usize, usize, String, f64)> = Vec::new();
        for (si, (_, plan, _)) in sentences.iter().enumerate() {
            for (pi, (phrase, pgap)) in plan.iter().enumerate() {
                for (ci, chunk) in chunker.chunk_phonemes(strip(phrase)).into_iter().enumerate() {
                    // (below zero: a join where nothing is written, see `stitch`; the pause chosen for commas is not for it)
                    let gap = if pi == 0 && ci == 0 { 0.0 } else if ci > 0 { -CHUNK_GAP } else if *pgap == JOIN_GAP { -JOIN_GAP } else { *pgap * comma_pause() };
                    jobs.push((si, pi, chunk, gap));
                }
            }
        }
        let seeds: Vec<u64> = {
            let mut r = self.rng.lock().unwrap();
            (0..jobs.len()).map(|_| r.random::<u64>()).collect()
        };
        let results: Vec<ChunkResultCell> = (0..jobs.len()).map(|_| Mutex::new(None)).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let ticket = order.unwrap_or_else(|| TICKETS.fetch_add(1, std::sync::atomic::Ordering::SeqCst));
        let n_workers = workers.max(slot_count()).max(1);
        std::thread::scope(|s| {
            for _ in 0..n_workers.min(jobs.len().max(1)) {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if i >= jobs.len() {
                        break;
                    }
                    let chunk = &jobs[i].2;
                    if let Some(audio) = cache.and_then(|(memo, prompt)| memo.take(voice.id, prompt, chunk)) {
                        *results[i].lock().unwrap() = Some(Ok(audio.to_vec()));
                        continue;
                    }
                    let r = match Slot::take(ticket, cancel) {
                        Err(e) => Err(e),
                        Ok(_slot) => {
                            if cancel() {
                                Err("cancelled".to_string())
                            } else {
                                let mut rng = rand::rngs::StdRng::seed_from_u64(seeds[i]);
                                let mut result = self.generate_checked(&voice, chunk, &mut rng, 0, cache, cancel);
                                // ONNX Runtime can return a null data pointer for an empty
                                // intermediate tensor. A new generation of this one chunk is
                                // safe; keep all normal speech-quality checks enabled.
                                for _ in 0..2 {
                                    if cancel() || !result.as_ref().err().is_some_and(|e|
                                        e.contains("GetTensorMutableData") && e.contains("not be null")) { break; }
                                    result = self.generate_checked(&voice, chunk, &mut rng, 0, cache, cancel);
                                }
                                result
                            }
                        }
                    };
                    *results[i].lock().unwrap() = Some(r);
                });
            }
        });
        let mut by_sent: Vec<Vec<(usize, Vec<f32>, f64)>> = vec![Vec::new(); sentences.len()];
        for (j, r) in jobs.into_iter().zip(results) {
            let a = r.into_inner().unwrap().unwrap_or_else(|| Err("no result".into()))?;
            if a.is_empty() {
                continue;
            }
            by_sent[j.0].push((j.1, a, j.3));
        }
        let natural = !skip_prosody && self.natural.load(std::sync::atomic::Ordering::Relaxed);
        let sent_inputs: Vec<SentInputCell> = by_sent.into_iter().map(|v| Mutex::new(Some(v))).collect();
        let sent_outputs: Vec<Mutex<Option<Vec<f32>>>> = (0..sentences.len()).map(|_| Mutex::new(None)).collect();
        let next_sent = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..n_workers.min(sentences.len().max(1)) {
                s.spawn(|| loop {
                    let si = next_sent.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if si >= sentences.len() || cancel() {
                        break;
                    }
                    let mut phrase_chunks = sent_inputs[si].lock().unwrap().take().unwrap_or_default();
                    if phrase_chunks.is_empty() {
                        continue;
                    }
                    let (_, plan, kind) = &sentences[si];
                    let n_phrases = plan.len();
                    if natural && n_phrases > 1 {
                        for k in 0..phrase_chunks.len() {
                            let pi = phrase_chunks[k].0;
                            let is_phrase_end = k + 1 < phrase_chunks.len() && phrase_chunks[k + 1].0 != pi;
                            if is_phrase_end && pi + 1 < n_phrases && phrase_chunks[k + 1].2 >= 0.0 {
                                let audio_chunk = std::mem::take(&mut phrase_chunks[k].1);
                                phrase_chunks[k].1 = prosody::shape_clause(audio_chunk, RATE);
                            }
                        }
                    }
                    let segs: Vec<(Vec<f32>, f64)> = phrase_chunks.into_iter().map(|(_, a, g)| (a, g)).collect();
                    let said = self.stitch(segs);
                    let shaped = if natural {
                        prosody::shape_with_speed(said, RATE, *kind, speed)
                    } else if (speed - 1.0).abs() >= 0.008 && !said.is_empty() {
                        crate::stretch::stretch(&said, speed, RATE)
                    } else {
                        said
                    };
                    *sent_outputs[si].lock().unwrap() = Some(shaped);
                });
            }
        });
        if cancel() {
            return Err("cancelled".to_string());
        }
        let mut parts: Vec<f32> = Vec::new();
        let mut first = true;
        for (si, (gap, _, _)) in sentences.iter().enumerate() {
            let Some(said) = sent_outputs[si].lock().unwrap().take() else { continue };
            if !first {
                parts.extend(std::iter::repeat_n(0f32, ((*gap / speed) * RATE as f64) as usize));
            }
            first = false;
            parts.extend(said);
        }
        Ok(parts)
    }

    pub fn forget_pace(&self, voice_id: &str) {
        self.pace.lock().unwrap().remove(voice_id);
        self.length_scale.lock().unwrap().remove(voice_id);
        self.density.lock().unwrap().remove(voice_id);
        self.pitch.lock().unwrap().remove(voice_id);
        self.save_stats(true);
    }

    /// Write the learned per-voice values so the next export starts calibrated. Unforced writes happen at
    /// most every 5 s (several workers learn at once); a missed last update is learned again next time.
    fn save_stats(&self, force: bool) {
        use std::sync::atomic::Ordering;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let last = self.stats_saved.load(Ordering::Relaxed);
        if !force && now < last + 5000 {
            return;
        }
        if self.stats_saved.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_err() && !force {
            return;
        }
        let all = serde_json::json!({
            "version": STATS_VERSION,
            "pace": *self.pace.lock().unwrap(),
            "length_scale": *self.length_scale.lock().unwrap(),
            "density": *self.density.lock().unwrap(),
            "pitch": *self.pitch.lock().unwrap(),
        });
        let dir = crate::platform::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = crate::vault::write_bytes(&dir.join("voice_stats.json"), all.to_string().as_bytes());
    }

    /// Drops cached voice prompts (including any cloned personal voice) and pooled FlowLM/Mimi KV-cache
    /// tensors from RAM, wiping float buffers before freeing.
    pub fn clear_voice_memo(&self) {
        let mut memo = self.voice_memo.lock().unwrap_or_else(|e| e.into_inner());
        for (mut key, mut prompt) in memo.drain(..) {
            crate::ffi::wipe::string(&mut key);
            if let Some(p) = Arc::get_mut(&mut prompt) {
                crate::ffi::wipe::f32s(&mut p.0);
            }
        }
        for (mut caches, _) in self.flow_pool.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            for v in &mut caches {
                if let Ok((_, slice)) = v.try_extract_raw_tensor_mut::<f32>() {
                    crate::ffi::wipe::f32s(slice);
                }
            }
        }
        for (mut latent, mut states) in self.dec_pool.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            if let Ok((_, slice)) = latent.try_extract_raw_tensor_mut::<f32>() {
                crate::ffi::wipe::f32s(slice);
            }
            for v in &mut states {
                if let Ok((_, slice)) = v.try_extract_raw_tensor_mut::<f32>() {
                    crate::ffi::wipe::f32s(slice);
                }
            }
        }
    }

    /// Clears all learned per-voice acoustic stats from RAM (called on «پاک کردن همه»).
    pub fn clear_stats(&self) {
        self.pace.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.length_scale.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.density.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.pitch.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

/// Bump when what the learned values mean changes, so old files are ignored instead of misread.
const STATS_VERSION: u64 = 2;

fn load_stats() -> HashMap<String, HashMap<String, Vec<f64>>> {
    let Ok(bytes) = crate::vault::read_bytes(&crate::platform::data_dir().join("voice_stats.json")) else {
        return HashMap::new();
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return HashMap::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return HashMap::new();
    };
    if v.get("version").and_then(|x| x.as_u64()) != Some(STATS_VERSION) {
        return HashMap::new();
    }
    ["pace", "length_scale", "density", "pitch"]
        .into_iter()
        .filter_map(|k| {
            let m: HashMap<String, Vec<f64>> = serde_json::from_value(v.get(k)?.clone()).ok()?;
            let m = m.into_iter().map(|(id, xs)| (id, xs.into_iter().filter(|x| x.is_finite()).collect())).collect();
            Some((k.to_string(), m))
        })
        .collect()
}

fn clearly_truncated(words: usize, duration_fraction: f64, relative_pace: f64, hit_eos: bool) -> bool {
    words >= 3 && duration_fraction < 0.55 && (!hit_eos || relative_pace < 0.70)
}

fn words_count_of(chunk: &str) -> usize {
    split_ws(chunk).len()
}

/// Detects model output that the decoder quality gate cannot accept.
fn exploded_frame(frame: &[f32]) -> bool {
    let mut norm_squared = 0.0;
    for &value in frame {
        if !value.is_finite() || value.abs() > 12.0 {
            return true;
        }
        norm_squared += value * value;
    }
    norm_squared.sqrt() > 18.0
}

/// Catches sustained frozen latent trajectories inside speech (excluding trailing post-EOS silence frames).
fn has_frozen_latents(latents: &[Vec<f32>], hit_eos: bool) -> bool {
    let check_len = if hit_eos { latents.len().saturating_sub(6) } else { latents.len() };
    if check_len < 10 {
        return false;
    }
    let mut frozen_run = 0usize;
    let mut prev_norm = 0.0f32;
    for (idx, v) in latents[..check_len].iter().enumerate() {
        let norm = v.iter().map(|&x| x * x).sum::<f32>().sqrt();
        if idx > 0 && norm > 1.5 && prev_norm > 1.5 {
            let dot: f32 = v.iter().zip(&latents[idx - 1]).map(|(a, b)| a * b).sum();
            let cos = dot / (norm * prev_norm);
            if cos > 0.996 {
                frozen_run += 1;
                if frozen_run >= 8 {
                    return true;
                }
            } else {
                frozen_run = 0;
            }
        } else {
            frozen_run = 0;
        }
        prev_norm = norm;
    }
    false
}

/// Returns true if the phoneme chunk itself contains an intentional adjacent repetition
/// (e.g. Persian reduplications like "کم‌کم" -> "kamkam" or "دور دور" -> "dur dur").
fn chunk_has_reduplication(chunk: &str) -> bool {
    let words = split_ws(chunk);
    for w in words.windows(2) {
        if w[0].len() >= 2 && w[0] == w[1] {
            return true;
        }
    }
    for w in words {
        let b = w.as_bytes();
        if b.len() >= 6 && b.len() % 2 == 0 && b[..b.len() / 2] == b[b.len() / 2..] {
            return true;
        }
    }
    false
}

/// Detects autoregressive syllable/word repetition loops (e.g. "شکل‌گیری‌گیری") directly in the
/// 12.5 Hz latent trajectory before decoding.
fn has_latent_stutter(latents: &[Vec<f32>]) -> bool {
    let n = latents.len();
    if n < 10 {
        return false;
    }
    let norms: Vec<f32> = latents.iter().map(|v| v.iter().map(|x| x * x).sum::<f32>().sqrt()).collect();
    let mut sorted_norms: Vec<f64> = norms.iter().map(|&x| x as f64).collect();
    let med_norm = median(&mut sorted_norms) as f32;
    if med_norm <= 1e-4 || med_norm.is_nan() {
        return false;
    }
    let cos = |a: usize, b: usize| -> f32 {
        let d = norms[a] * norms[b];
        if d < 1e-6 {
            return 0.0;
        }
        let dot: f32 = latents[a].iter().zip(&latents[b]).map(|(x, y)| x * y).sum();
        dot / d
    };
    // Nearby windows overlap. Compute each comparison once while keeping the
    // same test, order of additions and thresholds for every window.
    let adjacent: Vec<f32> = (0..n - 1).map(|i| cos(i, i + 1)).collect();
    let mut lagged = Vec::with_capacity(n);
    for k in 4..=48usize {
        let w = if k <= 32 { k.clamp(5, 8) } else { 10 };
        if n < k + w {
            break;
        }
        lagged.clear();
        lagged.extend((0..n - k).map(|i| cos(i, i + k)));
        let (avg_thresh, min_thresh) = if k <= 32 { (0.955, 0.90) } else { (0.945, 0.88) };
        for t in 0..=(n - k - w) {
            let active = (0..w).all(|j| norms[t + j] >= 0.50 * med_norm && norms[t + k + j] >= 0.50 * med_norm);
            if !active {
                continue;
            }
            let internal_sim: f32 = adjacent[t..t + w - 1].iter().copied().sum();
            if internal_sim / (w - 1) as f32 > 0.86 {
                continue;
            }
            let mut min_c = 1.0f32;
            let mut sum_c = 0.0f32;
            for &c in &lagged[t..t + w] {
                if c < min_c {
                    min_c = c;
                }
                sum_c += c;
            }
            if sum_c / w as f32 >= avg_thresh && min_c >= min_thresh {
                return true;
            }
        }
    }
    false
}

/// The quiet edge of a take taken off at the start and / or the end; a little is left, so a soft first or last consonant stays
fn trim_join(p: Vec<f32>, start: bool, end: bool) -> Vec<f32> {
    let h = RATE / 200;
    let levels: Vec<f64> = p.chunks(h).map(rms).collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f64::total_cmp);
    let floor = sorted.get(sorted.len() * 9 / 10).copied().unwrap_or(0.0) * 0.03;
    let (Some(a), Some(b)) = (levels.iter().position(|l| *l > floor), levels.iter().rposition(|l| *l > floor)) else { return p };
    let from = if start { a.saturating_sub(2) * h } else { 0 };
    let to = if end { ((b + 5) * h).min(p.len()) } else { p.len() };
    if to <= from + RATE / 10 { p } else { p[from..to].to_vec() }
}

fn window_mean(x: &[f32], w: usize) -> Vec<f32> {
    let n = x.len();
    let mut c = vec![0f64; n + 1];
    for i in 0..n {
        c[i + 1] = c[i] + x[i] as f64;
    }
    let start = (w - 1) / 2;
    (0..n)
        .map(|i| {
            let k = i + start;
            let lo = (k as isize - w as isize + 1).max(0) as usize;
            let hi = (k + 1).min(n);
            ((c[hi] - c[lo.min(hi)]) / w as f64) as f32
        })
        .collect()
}

pub fn trim_hot_onset(a: Vec<f32>) -> Vec<f32> {
    let sr = RATE;
    if a.len() < sr {
        return a;
    }
    let h = ((0.01 * sr as f64) as usize).max(1);
    let nf = a.len() / h;
    let peak = a.iter().fold(0f32, |m, x| m.max(x.abs())) as f64;
    if nf < 8 || peak < 1e-6 {
        return a;
    }
    let frames: Vec<f64> = (0..nf).map(|i| rms(&a[i * h..(i + 1) * h])).collect();
    let loud: Vec<bool> = frames.iter().map(|f| *f > 0.02 * peak).collect();
    let mut speech: Vec<f64> = frames.iter().zip(&loud).filter(|(_, l)| **l).map(|(f, _)| *f).collect();
    if speech.is_empty() {
        return a;
    }
    let typical = median(&mut speech);
    let onset = loud.iter().position(|l| *l).unwrap_or(0);
    let attack = &frames[onset..(onset + 30).min(frames.len())];
    let loud_enough = typical * 10f64.powf(4.0 / 20.0);
    let attack_rms = (attack.iter().map(|x| x * x).sum::<f64>() / attack.len() as f64).sqrt();
    let attack_max = attack.iter().fold(0f64, |m, x| m.max(*x));
    let hot = attack_rms > loud_enough || (peak >= 0.99 && attack_max > loud_enough);
    if !hot {
        return a;
    }
    let drop = onset * h + (0.3 * sr as f64) as usize;
    if (a.len() as f64 - drop as f64) < 1.5 * sr as f64 {
        return a;
    }
    let mut out = a[drop..].to_vec();
    let f = ((0.02 * sr as f64) as usize).max(1);
    if out.len() > 2 * f {
        let ramp = audio::linspace(0.0, 1.0, f);
        for i in 0..f {
            out[i] *= ramp[i];
        }
    }
    out
}

pub fn voice_file(models: &Path, extra: bool, wav: &str) -> PathBuf {
    if extra { models.join("voices").join(wav) } else { models.join("parsigo/voices").join(wav) }
}

/// Skip URLs, emails, numeric citation brackets ([1], [۱۲-۱۴]), and page/reference citations ((ص ۱۲), (ر.ک: ...), (pp. 10-12))
/// during narration while keeping the visible book text untouched.
pub fn speech_skip_noise(text: &str) -> String {
    let t = sub(r"(?i)\b(?:https?://|ftp://|www\.)[^\s()<>«»\x22'،؛؟]+(?<![.,;:!?])", " ", text);
    let t = sub(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b", " ", &t);
    let t = sub(r"\[\s*[0-9۰-۹]+(?:\s*[-–—,،]\s*[0-9۰-۹]+)*\s*\]", "", &t);
    // (only where the bracket is a reference and nothing else: «(صومعه علیا)», «(همان که آمد)», «(یادداشتی کوتاه)», «(رک و راست)» are read)
    let t = sub(r"\(\s*صص?\.?\s*[:،]?\s*[0-9۰-۹][^()]{0,40}\)|\(\s*(?:ر\.\s*ک\.?|رک[.:]|نک(?![\p{L}\x{200c}]))[^()]{0,60}\)", "", &t);
    let t = sub(r"\(\s*(?:همان[\x{200c} ]?جا|همان|پاورقی|یادداشت)\.?\s*(?:[:،]?\s*(?:صص?\.?\s*)?[0-9۰-۹][^()]{0,40})?\)", "", &t);
    let t = sub(r"(?i)\(\s*(?:pp?\.|cf\.|ibid\.?|op\.?\s*cit\.?|see\s+pp?\.)[^()]{0,40}\)", "", &t);
    let t = sub(r"[ \t]+([.،؛؟!])", "\\1", &t);
    let t = sub(r"[ \t]{2,}", " ", &t);
    t.lines().map(|l| l.trim()).collect::<Vec<_>>().join("\n")
}

/// Splits Persian poetry hemistichs (separated by tabs, 3+ spaces, verse markers, or line breaks) into
/// separate spoken units (`\n\n`) so each hemistich receives its own poetic pause.
pub fn speech_poetry(text: &str) -> String {
    let t = sub(r"[ \t]*\t+[ \t]*", "\n\n", text);
    let t = sub(r"[ ]{3,}", "\n\n", &t);
    let t = sub(r"[ \t]+[*•✦❖][ \t]+", "\n\n", &t);
    let t = sub(r"[ \t]*\n[ \t]*", "\n\n", &t);
    sub(r"\n{3,}", "\n\n", &t)
}

/// «سوم», «سی‌ام», «بیست و یکم».
fn persian_ordinal(n: u64) -> String {
    let w = crate::normfa::number_to_words(n);
    if let Some(r) = w.strip_suffix("سه") { format!("{r}سوم") } else if w.ends_with('ی') { format!("{w}\u{200c}ام") } else { format!("{w}م") }
}

fn digit_number(s: &str) -> u64 {
    s.chars().filter_map(|c| match c {
        '0'..='9' => Some(c as u64 - '0' as u64),
        '۰'..='۹' => Some(c as u64 - '۰' as u64),
        '٠'..='٩' => Some(c as u64 - '٠' as u64),
        _ => None,
    }).fold(0, |a, d| a.saturating_mul(10).saturating_add(d))
}

/// Old print sets a small word fast to the one after it («بعلت», «بهر حال», «دراختیار», «وحتی»), and the model then reads one
/// strange word (belate, bahre hAl). Only where the whole is no word of its own: «بدل», «درهم», «باثبات» and «بچه» are,
/// and what the model reads well («بخاطر», «ازجمله») stays
/// Arabic phrases that are said as one word («بسم الله الرحمن الرحیم»): their words tied together, for `lexicon::CRIES`
fn arabic_phrases(text: &str) -> String {
    let text = text.replace('ﷲ', "الله").replace('ﷺ', "صلی الله علیه و آله و سلم");
    if !text.contains("لله") && !text.contains("السلام") && !text.contains("الرح") {
        return text;
    }
    const MARKS: &str = r"[\x{064b}-\x{0652}\x{0670}]*";
    const GAP: &str = r"[ \x{200c}]?";
    const PHRASES: &[&str] = &["بسم الله الرحمن الرحیم", "بسم الله", "ان شاء الله", "ان شا الله", "ما شاء الله", "الحمد لله", "رب العالمین", "لا اله الا الله",
        "الله اکبر", "سبحان الله", "استغفر الله", "علیه السلام", "علیها السلام", "علیهم السلام", "صلی الله علیه", "رضی الله عنه"];
    static FORMS: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    let forms = FORMS.get_or_init(|| PHRASES.iter().map(|p| {
        let letter = |c: char| match c {
            ' ' => GAP.to_string(),
            'ی' => format!("[یيى]{MARKS}"),
            'ک' => format!("[کك]{MARKS}"),
            'ا' => format!("[اإأٱ]{MARKS}"),
            'ء' => "ء?".to_string(),
            c => format!("{c}{MARKS}"),
        };
        (format!(r"(?<![\p{{L}}\x{{200c}}]){}(?![\p{{L}}\x{{200c}}])", p.chars().map(letter).collect::<String>()), p.replace(' ', "\u{200c}"))
    }).collect());
    let text = forms.iter().fold(text, |t, (form, tied)| sub(form, tied, &t));
    sub("(?<=صلی\u{200c}الله\u{200c}علیه) و ?آله( و ?سلم)?", " و\u{200c}آله\u{200c}و\u{200c}سلم", &text)
}

/// «تولید کننده», «امکان پذیر», «جمع بندی»: two halves of one word that a book sets apart. Read alone, the first half takes an
/// «-e» that is not there ("tolide konande"); tied by a half-space the word is said as one. Only for speech.
fn speech_halves(text: &str) -> String {
    const ALONE: &str = r"(?<![\p{L}\p{M}\x{200c}])";
    const END: &str = r"(?![\p{L}\p{M}])";
    // second halves that never stand alone
    const ALWAYS: &str = "(?:نا)?پذیر(?:ی|ان|تر|ترین)?|کنند(?:ه|گان|گی)|دهند(?:ه|گان|گی)|پرداز(?:ی|ان|انه)|بندی|یابی|آمیز|آمیزی|انگیز|انگیزی|گرایی|گرائی|گرایان|گرایانه|پرستی|پرستان|پرستانه|ستیزی|ستیزان|ستیزانه\
        |شناسی|شناسان|شناسانه|شناسانه|شکنی|شکنانه|سازی|گیری|گذاری|گذاران|گذارانه|طلبی|طلبان|طلبانه|خواهانه|نگاری|نگاران|نویسی|نویسان|فروشی|فروشان|زدایی|زدائی|گردانی|پروری|پرورانه|مندی|مندان|مندانه|هائی|هائیکه|هائی\u{200c}که";
    // first words that are words of their own before them («هر سازی», «صدای سازی», «نمی شناسی»)
    const NOT_FIRST: &str = "نمی|این|آن|هیچ|چند|همه|کدام|چنین|چنان|برای|بدون|مثل|مانند|ولی|اما|اگر|وقتی|چون|زیرا|است|بود|شد|شده|باشد|شود|کرد|کرده|داد|داده|گفت|آنها|اینها|ایشان|مرا|ترا|او|وی|نیز|حتی|فقط|تنها|باید|شاید|چگونه|کی|چرا|هنوز|دیگر|یکی|مگر|جز|بجز|پیش از|بعد|سپس|آنگاه|یعنی|خود\u{200c}را";
    let t = sub_fn(&format!(r"{ALONE}(?!(?:{NOT_FIRST})[ \t])([\x{{0621}}-\x{{064a}}\x{{0671}}-\x{{06cc}}\x{{200c}}]{{3,}})[ \t]+({ALWAYS})(?=(?:\x{{200c}}[\p{{L}}]+)?{END})"), text, |c| {
        // («صدای سازی», «دست‌های بندی»: the first word already leads to the next)
        if c[1].ends_with("ای") || c[1].ends_with("های") || c[2].starts_with("سازی") && c[1].ends_with("یی") || c[1].ends_with("\u{200c}ی") { c[0].to_string() } else { format!("{}\u{200c}{}", &c[1], &c[2]) }
    });
    // pairs of which the second half is a word of its own elsewhere
    const PAIRS: &[(&str, &str)] = &[
        ("سازمان|شکل|جهت|سامان|خط|نظم|خدمات|رأی|رای|پوشش|آب|بار|وام|سود|آگاهی|پاسخ|اطلاع", "دهی"),
        ("قانون|بنیان|پایه|سرمایه|بنیاد|سیاست|تأثیر|تاثیر|اثر|نام|تخم|بدعت|امانت|خدمت", "گذار"),
        ("اصلاح|جاه|فرصت|سلطنت|تجزیه|برابری|مساوات|شهرت|قدرت|آزادی|استقلال|ریاست|رفاه|منفعت|جنگ|صلح|توسعه|انحصار", "طلب"),
        ("آزادی|جمهوری|عدالت|تمامیت|ترقی|زیاده|خیر|افزون|مشروطه|ملت|دولت|وطن|تعالی", "خواه|خواهی|خواهان"),
        ("نسل|آدم|مردم|کودک|برادر|نقشه|خط|لشکر|لوله|سیم|زحمت|بهره", "کش|کشی|کشان"),
        ("پیش|خوش|بد|واقع|جهان|روشن|باریک|ریز|ذره|تیز|کوته|خود", "بین|بینی|بینانه"),
        ("زور|دروغ|یاوه|کلی|پاسخ|بیهوده|گزافه|چرند|پیش|تناقض|راست|رک|مبالغه|قصه|خوش|تملق", "گو|گویی|گوئی|گویان|گویانه"),
        ("صرفه|پی|چاره|بهانه|کینه|ماجرا|برتری|سود|سلطه|مداخله|حقیقت|عیب|راه|توطئه|ستیزه|پرخاش", "جو|جویی|جوئی|جویان|جویانه"),
        ("شهر|حاشیه|کوچ|چادر|عقب|خانه|اجاره|بالا|روستا|صحرا|کاخ|کوخ|کلبه|زاغه|گوشه|شب|ته|سرحد|مرز", "نشین|نشینی|نشینان"),
        ("منطق|حقوق|ریاضی|تاریخ|سیاست|قدر|فیزیک|شیمی|اقتصاد|موسیقی|زبان|جغرافی|نکته", "دان|دانان|دانی"),
        ("روزنامه|تاریخ|وقایع|نامه|چهره|خبر|رویداد", "نگار"),
        ("رمان|داستان|تاریخ|روزنامه|نمایشنامه|نمایش\u{200c}نامه|فیلمنامه|پیش|زیر|دست|مقاله|شرح", "نویس"),
        ("ملی|اصول|واقع|قوم|ذات|فرد|جمع|عمل|عقل|آرمان|سنت|بنیاد|تجربه|چپ|راست|درون|برون|مادی|هم", "گرا"),
        ("وطن|میهن|نژاد|ملت|بت|خدا|یکتا|خرافه|شاه|پول", "پرست"),
        ("سرنوشت|دوران|تاریخ|زمینه|چاره|کار|مجسمه|خانه|آهنگ|فیلم", "ساز"),
        ("دست|چشم|همه|سخت|جلو|ماهی|نتیجه|گوشه", "گیر"),
        ("چانه|گمانه|گشت|سینه|لاف|پرسه|مشت", "زنی"),
        ("ماشین|زیور|ابزار|آهن|جواهر|یراق|ورق", "آلات"),
        ("سرسام|اعجاب|شگفت|زیان|الزام|رنج|نان|تعجب|پیام|حیرت|خفقان|اشتغال|درد|شرم|خواب|اضطراب|مرگ|دهشت|وحشت|سود", "آور|آوری"),
        ("علاقه|بهره|قانون|نیاز|قدرت|ثروت|هنر|خرد|اندیش|دانش|سود|ارزش|هدف|توان|نظام", "مند"),
        ("خود", "بیگانه|بیگانگی|انگیخته|انگیختگی|بخودی|پرستی|خواهی|مختاری|مختار|کفایی|کفائی|محوری|سانسوری|گردانی|سازی|کشی"),
        ("دست", "مزد|مزدی|مزدها|آوردها|آوردهای"),
        ("ریشه", "کن|کنی"),
        ("راه", "حلی"),
        ("توطئه|فتنه|آشوب|سلطه|غارت|ستم|حیله|دسیسه|مداخله|سفسطه|افشا|شورش|یورش|پژوهش|گزارش|سازش|اشغال|استثمار|اخلال", "گر|گری|گران|گرانه"),
        ("فلاکت|مصیبت|خشونت|اسف|رقت|حسرت|تأسف|تاسف|نکبت|فاجعه|خفت|ذلت|محنت|مشقت|ملالت|کسالت|اندوه|جنایت|خیانت|فضاحت|ادبار", "بار|باری|بارتر|بارترین"),
    ];
    let t = PAIRS.iter().fold(t, |t, (a, b)| sub(&format!(r"{ALONE}({a})[ \t]+({b})(?=(?:\x{{200c}}[\p{{L}}]+)?{END})"), "\\1\u{200c}\\2", &t));
    let t = sub(&format!(r"{ALONE}گرد\x{{200c}}?هم[ \t\x{{200c}}]?آ[یئ]ی"), "گردهمایی", &t);
    // «شخصیت اش»: his is part of the word before it
    let t = sub(&format!(r"([\x{{0621}}-\x{{064a}}\x{{0671}}-\x{{06cc}}]{{3,}})[ \t]+اش{END}(?!\x{{200c}})"), "\\1\u{200c}اش", &t);
    // «توخالی ای بیش نیست», «حکومتی ای که»: one of a kind, not a call
    let t = sub(r"(?<=[\x{0621}-\x{064a}\x{0671}-\x{06cc}]{3}ی)[ \t]+ای(?=[ \t]+(?:که|بیش|است|بود|را|برای)(?![\p{L}\x{200c}]))", "\u{200c}ای", &t);
    // «اعضاء کمیته», «اجراء برنامه»: the old spelling leaves out the «ی» that joins
    sub(&format!(r"{ALONE}(اعضا|اجرا|ارتقا|القا|بقا|احیا|ارضا|افشا|الغا|ماورا|ابقا|اعتلا|اعطا|ورا|ازا)ء[ \t]+(?!(?:و|را|که|از|به|در|با|بر|تا|یا|هم|نیز|اما|ولی|چنین|چنان|چون|است|هست|هستند|بود|بودند|شد|شدند|شده|شدن|شود|شوند|کرد|کردن|کردند|کرده|کن|کند|کنم|کنی|کنند|کنیم|کنید|بکن|بکند|بکنند|نمود|نمودن|نمودند|نموده|نماید|نمایند|داد|داده|دادن|دهد|دهند|یافت|یافته|یابد|یابند|گردید|گردد|گشت|اند|نکرد|نکردند|نکرده|نکند|نکنند|نشد|نشده|نشود|نبود|نیست|نیستند|دارد|دارند|داشت|داشتند|باید|نباید|باشد|باشند|خواهد|خواهند)(?![\p{{L}}])|ن?می[ \t\x{{200c}}]|ال)(?=[\p{{L}}])"), "\\1ی ", &t)
}

fn speech_unglue(text: &str) -> String {
    const ALONE: &str = r"(?<![\p{L}\p{M}\x{200c}])";
    const END: &str = r"(?![\p{L}\p{M}\x{200c}])";
    let split = |t: &str, small: &str, said: &str, next: &str| sub(&format!("{ALONE}{small}({next}){END}"), &format!("{said} \\1"), t);
    let t = split(text, "ب", "به", "علت|همین|شکل|رسمیت|اصطلاح|وقوع|نوبه|راستی|سادگی|دشمن|دشمنان|درون|عکس|نحو|نحوی|اندازه|قدری|ندرت|لحاظ|جلو|زیر|مبارزه\
        |رهبری|چشم|اتفاق|قتل|دنیا|حرکت|سال|ملت|یکدیگر|واقع|حکم|حق|حد|حدی|اینکه|میدان|انجام|یکباره|یکی|داخل|عمق|نزد|شرط|شرطی|غیر|شما|زندگی|جهت|تعرض|انقیاد|خدمت\
        |چنگ|قصد|شرح|استثناء|استثنا|استثنای|همه|عقب|توده|اسم|سطح|زندان|حقیقت|حضور|جریان|ایران|امید|هوا|همدیگر|نیرو|میل|صراحت|دهقانان|حزب|انقلاب|پرولتاریا\
        |نتیجه|محل|مبلغ|طبقه|سبک|زبانی|تحقق|انسان|ارث|احتمال|اتکاء|اتکا|مدت|عبارت|عبارتی|منزله|راه|ضد|لب|صف|سود");
    let t = split(&t, "ب", "به", "همان(?= (?:گونه|اندازه|ترتیب|صورت|شکل|نحو|دلیل|علت|طریق|نسبت|میزان|شیوه|روش|معنی|معنا|جا|حال|زودی|سادگی|راحتی|قدر|شدت|روز|راه|مقدار|درجه|طور|منوال|سبک|جهت|سرعت|سو)(?:ی|\u{200c}ای|یی)?(?![\\p{L}]))");
    let t = split(&t, "ب", "به", "درد(?= ن?(?:می[ \u{200c}]?|ب)?خور)|یاد(?= (?:ن?می[ \u{200c}]?|ن|بی|نی)?(?:آور|آر|داشت|دار)| (?:او|آن|شهید|شهدا|گذشته|روز)[\\p{L}\u{200c}]* )");
    let t = split(&t, "ب", "به", "هر(?= (?:حال|صورت|روی|رو|جهت|ترتیب|قیمت|شکل|طریق|نحو|سو|طرف|کس|یک|کدام|دلیل|علت|اندازه|گونه|جا|میزان|وسیله|عنوان|قدر|مقدار|حالت|تقدیر|زحمت|فرد|نوع)(?:ی|\u{200c}ای|یی)?[ .،؛:)])");
    // (not «خلیل بیک آمد»)
    let t = split(&t, "ب", "به", "یک(?= (?:نفر|تن|عده|گروه|دسته|کشور|شهر|ده|جا|جای|خانه|کار|عمل|جنبش|جنگ|مبارزه|انقلاب|حزب|سازمان|جامعه|طبقه|نظام|دولت|حکومت|جمهوری|قدرت|نیروی|رژیم|سیستم|نیمه|رشته\
        |سلسله|سری|اندازه|میزان|نسبت|درجه|مقدار|وظیفه|معنا|معنی|مفهوم|موضع|مرحله|دوره|تغییر|تحول|باره|سو|طرف|چیز|روز|سال|ماه|هفته|ساعت|لحظه|شکل|صورت|نوع|حالت|وضع|وضعیت|شیوه|روش|راه|نقطه|نکته|مسئله\
        |مساله|امر|اصل|هدف|نتیجه|نظر|نگاه|چشم|ضربه|حمله|دیگر|بار|جوی|زبان|سیاست|بحران|قیام|اعتصاب|نهاد|اداره|کارخانه|کارگر|سرباز|زن|مرد|بچه|آدم|انسان|کودک|فرد|پدیده|واقعیت|عامل|وسیله|پایگاه)(?:ی|\u{200c}ای|\u{200c}ی)?[ .،؛:)])");
    // «آنستکه», «اینستکه», «درین», «اینوجود»: as old print sets them
    let t = sub(&format!("{ALONE}(آن|این|چنین|همان|همین)[\u{200c}]?ست[\u{200c}]?که{END}"), "\\1 است که", &t);
    let t = sub(&format!("{ALONE}استکه{END}"), "است که", &t);
    let t = sub(&format!("{ALONE}درین{END}"), "در این", &t);
    let t = sub(&format!("{ALONE}اینوجود{END}"), "این وجود", &t);
    let t = sub(&format!("{ALONE}(ب|به)[ ]?این(ترتیب|صورت|وسیله|طریق|علت|دلیل|منظور|معنی|معنا|لحاظ){END}"), "به این \\2", &t);
    let t = sub(&format!("{ALONE}(این|بدین|همین)(ترتیب|وسیله|طریق|علت|دلیل|منظور|معنی|معنا|لحاظ|رو){END}"), "\\1 \\2", &t);
    let t = sub(&format!("{ALONE}بطور{END}"), "به طور", &t);
    let t = split(&t, "یک", "یک", "نوع|نوعی|عده|عده\u{200c}ای|جور|مشت|چنین|قسمت|سلسله");
    // «سه مقاله را در برداشت», «نکته‌ها را در بردارد»: holds in it («در برداشت محصول»: at the harvest)
    let t = sub(&format!("{ALONE}در[ ]+بردار(د|ند|نده|نده\u{200c}ی|ندگان){END}"), "در بر دار\\1", &t);
    let t = sub(&format!("{ALONE}را((?:[ ]+(?:نیز|هم|همچنین|همواره|همیشه|تنها|فقط))?)[ ]+در[ ]+برداشت(ه|ند)?{END}"), "را\\1 در بر داشت\\2", &t);
    // «مقدمه ئی», «رفته ئیم», «نیکو ئی»: the old «ئی» is never a word of its own
    let t = sub(&format!("(?<=[\\p{{L}}]ه)[ \u{200c}]?ئی(م|د)?{END}"), "\u{200c}ای\\1", &t);
    let t = sub(&format!("(?<=[\\p{{L}}][او])[ \u{200c}]ئی{END}"), "ئی", &t);
    // «اقتصادیاند»: the half-space is lost
    let t = sub(&format!("{ALONE}([\\p{{L}}]{{3,}}ی)اند{END}"), "\\1\u{200c}اند", &t);
    let t = split(&t, "در", "در", "اختیار|اقتصاد|وسط|ابتدا|اول|آن|یک|جهت|آنزمان|آنوقت");
    let t = split(&t, "از", "از", "میان|راه|مردم|ابتدا|یکسو|اینرو|آن|این|یک|نو");
    let t = split(&t, "اگر", "اگر", "این|آن");
    let t = split(&t, "بنا", "بنا", "به|بر");
    let t = split(&t, "بر", "بر", "ضد|علیه|اثر|مبنای|آن|این|آنها|اینها|اینکه|آنکه");
    let t = split(&t, "با", "با", "این|آن|اینکه|آنکه|اینحال");
    let t = split(&t, "و", "و", "حتی|این|آن|آنها|اینها|اینکه|آنکه|آمد|وقتی|نیز|نه|اگر");
    // «واز کرد»: opened, as it is spoken
    let t = split(&t, "و", "و", r"از(?= (?!و |کرد|کن|بکن|نکن|می|نمی|شد|شو|بش|نش|بود|است|هست|باش|مون|موند|بمون|گذاش|بذار|گذار|گشت)\p{L})");
    // Glued doubled words («یواشیواش», «گندهگنده», «خندانخندان»): G2P garbles 4+ letter halves as one token
    sub_fn(r"(?<![\p{L}\u{200c}])([\u{0621}-\u{06CC}]{4,})\1(?![\p{L}\u{200c}])", &t, |c| {
        let half = &c[1];
        let distinct = half.chars().collect::<std::collections::HashSet<_>>().len();
        if distinct >= 2 && crate::vocab::farsi_words().contains(half) { format!("{half} {half}") } else { c[0].to_string() }
    })
}

/// What the voice would otherwise spell out or misread: a date written with slashes, «۳ام», the calendar after a year
/// («۱۳۰۹ ق.», «ه.ش», «ق.م»), «ر.ک.», «ج ۲», «صص» and a minus sign. The page on screen keeps them as written.
fn speech_abbreviations(text: &str) -> String {
    const MONTHS: [&str; 12] = ["فروردین", "اردیبهشت", "خرداد", "تیر", "مرداد", "شهریور", "مهر", "آبان", "آذر", "دی", "بهمن", "اسفند"];
    let date = |whole: &str, y: &str, m: &str, d: &str| {
        let (m, d) = (digit_number(m), digit_number(d));
        if (1..=12).contains(&m) && (1..=31).contains(&d) { format!("{} {} {y}", persian_ordinal(d), MONTHS[m as usize - 1]) } else { whole.to_string() }
    };
    let t = sub_fn(r"(?<![\d/.])([1۱][34۳۴]\d\d)/(\d{1,2})/(\d{1,2})(?![\d/])", text, |c| date(&c[0], &c[1], &c[2], &c[3]));
    let t = sub_fn(r"(?<![\d/.])(\d{1,2})/(\d{1,2})/([1۱][34۳۴]\d\d)(?![\d/])", &t, |c| date(&c[0], &c[3], &c[2], &c[1]));
    // a two-digit year («۱۴/۴/۴۶», «۴۰/۲/۶» in Samad's letters): the end that is above 31 can only be the year
    let t = sub_fn(r"(?<![\d/.])(\d{1,2})/(\d{1,2})/(\d{1,2})(?![\d/])", &t, |c| match (digit_number(&c[1]), digit_number(&c[3])) {
        (d, y) if d <= 31 && y > 31 => date(&c[0], &c[3], &c[2], &c[1]),
        (y, d) if d <= 31 && y > 31 => date(&c[0], &c[1], &c[2], &c[3]),
        _ => c[0].to_string(),
    });
    let t = sub_fn(r"(?<![\d.])(\d{1,4})\x{200c}?(امین|مین|ام)(?![\p{L}])", &t, |c| {
        let w = persian_ordinal(digit_number(&c[1]));
        if c[2].ends_with('ن') { format!("{w}ین") } else { w }
    });
    // the calendar after a number; an abbreviation's last period stays when it also ends the line
    let mut t = sub(r"(?<=\d)[ \t]?ق[ \t]?\.[ \t]?م(?![\p{L}])(?:\.(?![ \t]*(?:\n|$)))?", " پیش از میلاد", &t);
    for (letter, word) in [("ق", "قمری"), ("ش", "شمسی")] {
        t = sub(&format!(r"(?<=\d)[ \t]?ه[\x{{640}}\x{{200d}}]?[ \t]?\.[ \t]?{letter}(?![\p{{L}}])(?:\.(?![ \t]*(?:\n|$)))?"), &format!(" هجری {word}"), &t);
    }
    for (letter, word, figures) in [("ق", "قمری", r"\d\d\d"), ("ش", "شمسی", r"\d\d\d"), ("م", "میلادی", r"\d\d\d\d")] {
        t = sub(&format!(r"(?<={figures})[ \t]?{letter}(?=\.[ \t]*(?:\n|$))"), &format!(" {word}"), &t);
        t = sub(&format!(r"(?<={figures})[ \t]?{letter}(?:\.(?![\p{{L}}])|(?=[)\]»،؛]))"), &format!(" {word}"), &t);
    }
    let t = sub(r"(?<![\p{L}])ر[ \t]?\.[ \t]?ک(?![\p{L}])[ \t]?\.?[ \t]?:?", "رجوع کنید به ", &t);
    let t = sub(r"(?<![\p{L}])صص\.?[ \t]*(?=\d)", "صفحه\u{200c}های ", &t);
    let t = sub(r"([،؛(][ \t]?)ج\.?[ \t]*(?=\d)", "\\1جلد ", &t);
    let t = sub(r"(?<![\p{L}.])ج\.[ \t]*(?=\d)", "جلد ", &t);
    // (not a dash that opens a line, nor one of a pair round a page number)
    sub(r"(?<=[ \t(])[-−](?=\d)(?!\d+[ \t]*[-–−])", "منفی ", &t)
}

/// Numbers as people write them, said as people say them: «۳/۵ کیلو» and «۱۲/۰۰۰ نفر» (one stroke, two meanings), «٪۵۰», «۱۰۰$»,
/// «½», «ساعت ۱۵:۳۰», «قرن ۱۸م», «۲۵°», «۲ + ۲ = ۴». Dates are left to `speech_abbreviations`.
fn speech_numbers(text: &str) -> String {
    if !text.chars().any(|c| c.is_numeric()) {
        return text.to_string();
    }
    const HALVES: &[(&str, &str)] = &[("½", "نیم"), ("¼", "یک چهارم"), ("¾", "سه چهارم"), ("⅓", "یک سوم"), ("⅔", "دو سوم"), ("⅕", "یک پنجم"), ("⅛", "یک هشتم"), ("⅜", "سه هشتم"), ("⅝", "پنج هشتم"), ("⅞", "هفت هشتم")];
    let mut t = sub_fn(r"(\d[ \t]?)?([½¼¾⅓⅔⅕⅛⅜⅝⅞])(?=(\p{L}?))", text, |c| {
        let w = HALVES.iter().find(|h| h.0 == &c[2]).map_or("", |h| h.1);
        let space = if g(c, 3).is_some_and(|s| !s.is_empty()) { " " } else { "" };
        match g(c, 1) { Some(d) => format!("{} و {w}{space}", d.trim_end()), None => format!("{w}{space}") }
    });
    // money and per cent before or after the figure
    const MONEY: &[(&str, &str)] = &[("$", "دلار"), ("€", "یورو"), ("£", "پوند")];
    const FIGURE: &str = r"\d+(?:[.,٬٫/]\d+)*";
    let coin = |s: &str| MONEY.iter().find(|m| m.0 == s).map_or("", |m| m.1);
    t = sub_fn(&format!(r"([$€£])[ \t]?({FIGURE})([ \t]*(?:هزار|میلیون|میلیارد|تریلیون)(?![\p{{L}}]))?"), &t, |c| format!("{}{} {}", &c[2], g(c, 3).unwrap_or(""), coin(&c[1])));
    t = sub_fn(&format!(r"({FIGURE})[ \t]?([$€£])"), &t, |c| format!("{} {}", &c[1], coin(&c[2])));
    t = sub(&format!(r"(?<!\d)(?<!\d[ \t])[%٪][ \t]?({FIGURE})(?![ \t]?[%٪])"), "\\1 درصد", &t);
    t = sub(r"(?<=\d)[ \t]?°[ \t]?C(?![A-Za-z])", " درجه\u{200c}ی سانتی\u{200c}گراد", &t);
    t = sub(r"(?<=\d)[ \t]?°(?=\p{L})", " درجه ", &t);
    t = sub(r"(?<=\d)[ \t]?°", " درجه", &t);
    // «ساعت ۱۵:۳۰», «از ۸:۳۰ صبح تا ۱۰:۴۵», «ساعت ۱۰/۳۰»; «دقیقه‌ی ۱۵:۳۶» of a film. Not the verse «۲:۲۵»
    let clock = t.clone();
    let strip_lead_zero = |s: &str| {
        let trimmed = s.trim_start_matches(['0', '۰', '٠']);
        if trimmed.is_empty() { s.chars().last().map_or_else(|| "۰".to_string(), |c| c.to_string()) } else { trimmed.to_string() }
    };
    t = sub_fn(r"(?<![\d:/.])(\d{1,2})([:/.])(\d\d)(?![\d:/%٪])", &clock, |c| {
        let m = c.get(0).unwrap();
        let (h, min) = (digit_number(&c[1]), digit_number(&c[3]));
        let (hs, mins) = (strip_lead_zero(&c[1]), strip_lead_zero(&c[3]));
        let before: String = { let mut b: Vec<char> = clock[..m.start()].chars().rev().take_while(|x| !matches!(x, '\n' | '؛' | '!' | '؟')).take(34).collect(); b.reverse(); b.into_iter().collect() };
        let after = clock[m.end()..].trim_start();
        if h > 24 || min > 59 { return c[0].to_string(); }
        if &c[2] == ":" && search(r"دقیقه(?:\x{200c}?ی|ٔ|ِ)?[ \t]*$", &before) {
            return if min == 0 { hs } else { format!("{hs} و {mins} ثانیه") };
        }
        let hour = if &c[2] == ":" { search(r"(?<![\p{L}])ساع(?:ت|ات)", &before) || search(r"^(?:صبح|عصر|شب|ظهر|بامداد|بعد ?از ?ظهر|نیمه|دقیقه)(?![\p{L}])", after) } else { search(r"(?<![\p{L}])ساعت[ \t]+$", &before) };
        if !hour { c[0].to_string() }
        else if min == 0 { hs }
        else if after.starts_with("دقیقه") { format!("{hs} و {mins}") }
        else { format!("{hs} و {mins} دقیقه") }
    });
    // «۱/۲ لیوان» half a glass, «۱/۲ میلیون» one point two million
    t = sub_fn(r"(?<![\d/.٫])(\d)/(\d)(?=[ \t]+(?:لیوان|پیمانه|قاشق|فنجان|استکان|کیلو|لیتر)(?![\p{L}]))", &t, |c| match (digit_number(&c[1]), digit_number(&c[2])) {
        (1, 2) => "نیم".into(), (1, 3) => "یک سوم".into(), (2, 3) => "دو سوم".into(), (1, 4) => "یک چهارم".into(), (3, 4) => "سه چهارم".into(),
        _ => c[0].to_string(),
    });
    // «۵/۶ ساعت که موتور کار کرد»: five or six hours. (A decimal everywhere else: «۴/۵ ساعت», «به بزرگی ۵/۶ ساعت ۴ بامداد», «۷/۸ سال نوری»)
    let whole = t.clone();
    t = sub_fn(r"(?<![\d/.٫])([5-8۵-۸])/([6-9۶-۹])(?=[ \t]+ساعت که[ \t])", &whole, |c| {
        let average = ["میانگین", "متوسط", "معدل", "به مدت"].iter().any(|w| whole[..c.get(0).unwrap().start()].contains(w));
        if digit_number(&c[2]) == digit_number(&c[1]) + 1 && !average { format!("{} {}", &c[1], &c[2]) } else { c[0].to_string() }
    });
    // thousands: «۲۰۰/۰۰۰», «۲۵۰.۰۰۰», «۱.۲۵۰.۰۰۰», and «۱۲/۵۰۰ نفر»
    const COUNTED: &str = r"[ \t]*(?:نفر|تومان|تومن|ریال|دلار|یورو|مارک|فرانک|کارگر|سرباز|کشته|زخمی|زندانی|خانوار|خانواده|دانشجو|کیلومتر|متر|تن|هکتار|بشکه|دستگاه|جلد|نسخه|واحد|روبل|لیره|پوند)";
    let join = |c: &fancy_regex::Captures| c[0].chars().filter(|x| x.is_numeric()).collect::<String>();
    t = sub_fn(r"(?<![\d/.,٬٫])\d{1,3}(?:/[0۰٠]{3})+(?![\d/])", &t, join);
    t = sub_fn(r"(?<![\d/.,٬٫])\d{1,3}(?:\.[0۰٠]{3})+(?![\d.])", &t, join);
    t = sub_fn(r"(?<![\d/.,٬٫])\d{1,3}(?:(?:\.\d{3}){2,}|(?:/\d{3}){2,})(?![\d/.])", &t, join);
    t = sub_fn(&format!(r"(?<![\d/.,٬٫])\d{{1,3}}[/.]\d{{3}}(?!\d)(?={COUNTED}(?![\p{{L}}]))"), &t, join);
    // decimals: «۳/۵ کیلو», «۱۲/۵ درصد», «نمره‌ی ۱۸/۷۵»
    t = sub(r"(?<![\d/.٫])(\d{1,3})/(\d{1,2})(?![\d/٫])(?=[ \t\x{200c}]*(?:میلیون|میلیارد|تریلیون|هزار|درصد|٪|%|برابر|کیلو|متر|سانت|میلی|لیتر|هکتار|تن(?![\p{L}])|گرم|ریشتر|درجه|دلار|یورو|پوند|اینچ|سال(?![\p{L}])|ساعت|ماه(?![\p{L}])|نمره|امتیاز))", "\\1.\\2", &t);
    t = sub(r"((?<![\p{L}])(?:نمره|معدل|میانگین|ضریب|نرخ)[\p{L}\x{200c}ٔ]*[ \t]+(?:\p{L}+[ \t]+)?)(\d{1,3})/(\d{1,2})(?![\d/٫])", "\\1\\2.\\3", &t);
    // «قرن ۱۸م», «کنگره‌ی ۲۰م»; «۱۸ م.» with a space is the calendar
    t = sub_fn(r"((?<![\p{L}])(?:قرن|قرون|سده|هزاره|کنگره|دوره|کلاس|طبقه|روز|نفر|نسل|رتبه|مقام|ردیف|مرحله|فصل|بند|ماده|اصل|چاپ|انترناسیونال)(?:\x{200c}?ی|ٔ|ِ|\x{200c}?های)?[ \t]+(?:\d{1,2}[ \t]*(?:و|تا|-)[ \t]*)?)(\d{1,2})\x{200c}?م(?![\p{L}\x{200c}.])", &t,
        |c| format!("{}{}", &c[1], persian_ordinal(digit_number(&c[2]))));
    t = sub(r"(کیلومتر|متر)[ \t]?/[ \t]?(ساعت|ثانیه|دقیقه)(?![\p{L}])", "\\1 بر \\2", &t);
    // sums; «۳۰ × ۴۰ سانتی‌متر» is a size
    t = sub(r"(?<=\d)[ \t]*[×xX][ \t]*(?=\d+(?:[.٫]\d+)?[ \t]*(?:[×xX]|سانت|متر|میلی|اینچ|پیکسل))", " در ", &t);
    for (sign, word) in [(r"\+", "به\u{200c}علاوه\u{200c}ی"), ("×", "ضرب در"), ("÷", "تقسیم بر"), ("=", "مساوی")] {
        t = sub(&format!(r"(?<=\d)[ \t]*{sign}[ \t]*(?=\d)"), &format!(" {word} "), &t);
    }
    t
}

/// «ص. بهرنگی», «آقای م. ن. دانش», «غ. ساعدی»: an initial before a name is said by its name («صاد بهرنگی»), and does not end
/// the sentence. (Not «و.»; a page number or a calendar is written out before this.)
fn initials(text: &str) -> String {
    const LETTER: &str = "[ابپتثجچحخدذرزژسشصضطظعغفقکگلمنهی]";
    // «ب- نوشته‌اند», «ج- به دو قسمت», «و ب- گفت‌وگو»: a letter that counts list items at line start or after conjunction/punctuation
    let text = &sub_fn(&format!(r"(?m)^([ \t]*)({LETTER})[ \t]?[-–—ـ)](?=[ \t]+[\p{{L}}«])"), text, |c| format!("{}{}:", &c[1], letter_name(&c[2])));
    let text = &sub_fn(&format!(r"((?:[،؛.!؟(][ \t]*|(?<![\p{{L}}\x{{200c}}])و[ \t]+))((?!ص-){LETTER})[ \t]?[-–—ـ)](?=[ \t]+[\p{{L}}«])"), text, |c| format!("{}{}:", &c[1], letter_name(&c[2])));
    sub_fn(&format!(r"(?<![\p{{L}}\p{{M}}\x{{200c}}.])((?:{LETTER}\.[ \t]?)+)(?=([\p{{L}}]*))"), text, |c| {
        let letters: Vec<&str> = c[1].split('.').map(str::trim).filter(|l| !l.is_empty()).collect();
        let before_christ = letters.first() == Some(&"ق") && (letters.get(1) == Some(&"م") || &c[2] == "م");
        // «گنده س.» at the end of a line is a verb cut short, not a name
        if before_christ || c[2].is_empty() && letters.len() < 2 {
            return c[0].to_string();
        }
        if let ["ه", "ق" | "ش"] = letters[..] {
            return format!("هجری {}{}", if letters[1] == "ق" { "قمری" } else { "شمسی" }, if c[2].is_empty() { "" } else { " " });
        }
        let said = letters.iter().map(|l| letter_name(l)).collect::<Vec<_>>().join(" ");
        said + if c[2].is_empty() { "." } else { " " }
    })
}

/// Whether the text after a piece goes on in the same line
fn goes_on(after: &str) -> bool {
    after.trim_start_matches([' ', '\t', '\u{a0}', '«', '"', '“', '(', '[']).starts_with(char::is_alphanumeric)
}

fn letter_name(letter: &str) -> &str {
    const NAMES: &[(&str, &str)] = &[
        ("ا", "الف"), ("ب", "بِه"), ("پ", "پِه"), ("ت", "تِه"), ("ث", "ثِه"), ("ج", "جیم"), ("چ", "چِه"), ("ح", "حِه"), ("خ", "خِه"), ("د", "دال"),
        ("ذ", "ذال"), ("ر", "رِه"), ("ز", "زِه"), ("ژ", "ژِه"), ("س", "سین"), ("ش", "شین"), ("ص", "صاد"), ("ض", "ضاد"), ("ط", "طا"), ("ظ", "ظا"),
        ("ع", "عین"), ("غ", "غین"), ("ف", "فِه"), ("ق", "قاف"), ("ک", "کاف"), ("ك", "کاف"), ("گ", "گاف"), ("ل", "لام"), ("م", "میم"), ("ن", "نون"),
        ("ه", "هِه"), ("ی", "یِه"), ("ي", "یِه"), ("ى", "یِه"),
    ];
    NAMES.iter().find(|x| x.0 == letter).map_or(letter, |x| x.1)
}

fn normalize_presentation_forms(text: &str) -> std::borrow::Cow<'_, str> {
    // Arabic/Persian Presentation Forms letters (excluding honorific ligatures U+FDF0..=U+FDFF such as ﷺ and ﷲ)
    let is_pres = |c: char| ('\u{fb50}'..='\u{fdef}').contains(&c) || ('\u{fe70}'..='\u{fefc}').contains(&c);
    if !text.chars().any(is_pres) {
        return std::borrow::Cow::Borrowed(text);
    }
    use unicode_normalization::UnicodeNormalization;
    // Restore ZWNJ where a final/isolated dual-joining glyph meets an initial/isolated glyph,
    // then decompose presentation forms to standard letters.
    const NON_LEFT_JOIN: &str = "اآأإدذرزژوؤةۀء";
    let is_final_or_isolated = |c: char| -> bool {
        matches!(
            c,
            '\u{fe89}' | '\u{fe8a}' | '\u{fe8f}' | '\u{fe90}' | '\u{fe95}' | '\u{fe96}' | '\u{fe99}' | '\u{fe9a}'
            | '\u{fe9d}' | '\u{fe9e}' | '\u{fea1}' | '\u{fea2}' | '\u{fea5}' | '\u{fea6}' | '\u{feb1}' | '\u{feb2}'
            | '\u{feb5}' | '\u{feb6}' | '\u{feb9}' | '\u{feba}' | '\u{febd}' | '\u{febe}' | '\u{fec1}' | '\u{fec2}'
            | '\u{fec5}' | '\u{fec6}' | '\u{fec9}' | '\u{feca}' | '\u{fecd}' | '\u{fece}' | '\u{fed1}' | '\u{fed2}'
            | '\u{fed5}' | '\u{fed6}' | '\u{fed9}' | '\u{feda}' | '\u{fedd}' | '\u{fede}' | '\u{fee1}' | '\u{fee2}'
            | '\u{fee5}' | '\u{fee6}' | '\u{fee9}' | '\u{feea}' | '\u{feef}' | '\u{fef0}' | '\u{fef1}' | '\u{fef2}'
            | '\u{fb56}' | '\u{fb57}' | '\u{fb7a}' | '\u{fb7b}' | '\u{fb8e}' | '\u{fb8f}' | '\u{fb92}' | '\u{fb93}'
            | '\u{fba6}' | '\u{fba7}' | '\u{fbfc}' | '\u{fbfd}'
        )
    };
    let is_initial_or_isolated = |c: char| -> bool {
        matches!(
            c,
            '\u{fe80}' | '\u{fe81}' | '\u{fe83}' | '\u{fe85}' | '\u{fe87}' | '\u{fe89}' | '\u{fe8b}' | '\u{fe8d}'
            | '\u{fe8f}' | '\u{fe91}' | '\u{fe93}' | '\u{fe95}' | '\u{fe97}' | '\u{fe99}' | '\u{fe9b}' | '\u{fe9d}'
            | '\u{fe9f}' | '\u{fea1}' | '\u{fea3}' | '\u{fea5}' | '\u{fea7}' | '\u{fea9}' | '\u{feab}' | '\u{fead}'
            | '\u{feaf}' | '\u{feb1}' | '\u{feb3}' | '\u{feb5}' | '\u{feb7}' | '\u{feb9}' | '\u{febb}' | '\u{febd}'
            | '\u{febf}' | '\u{fec1}' | '\u{fec3}' | '\u{fec5}' | '\u{fec7}' | '\u{fec9}' | '\u{fecb}' | '\u{fecd}'
            | '\u{fecf}' | '\u{fed1}' | '\u{fed3}' | '\u{fed5}' | '\u{fed7}' | '\u{fed9}' | '\u{fedb}' | '\u{fedd}'
            | '\u{fedf}' | '\u{fee1}' | '\u{fee3}' | '\u{fee5}' | '\u{fee7}' | '\u{fee9}' | '\u{feeb}' | '\u{feed}'
            | '\u{feef}' | '\u{fef1}' | '\u{fef3}' | '\u{fef5}' | '\u{fef7}' | '\u{fef9}' | '\u{fefb}'
            | '\u{fb56}' | '\u{fb58}' | '\u{fb7a}' | '\u{fb7c}' | '\u{fb8a}' | '\u{fb8e}' | '\u{fb90}' | '\u{fb92}'
            | '\u{fb94}' | '\u{fba4}' | '\u{fba6}' | '\u{fba8}' | '\u{fbfc}' | '\u{fbfe}'
        )
    };
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 16);
    for i in 0..chars.len() {
        let c = chars[i];
        if is_pres(c) {
            for d in c.nfkc() {
                out.push(match d {
                    'ي' | 'ى' => 'ی',
                    'ك' => 'ک',
                    _ => d,
                });
            }
        } else {
            out.push(c);
        }
        if let Some(&nxt) = chars.get(i + 1)
            && (is_pres(c) || is_pres(nxt))
            && (nxt.is_alphabetic() || is_pres(nxt))
        {
            let cut = is_final_or_isolated(c)
                || (('\u{0626}'..='\u{06cc}').contains(&c) && !NON_LEFT_JOIN.contains(c));
            if cut && (is_initial_or_isolated(nxt) || ('\u{0621}'..='\u{06d3}').contains(&nxt)) {
                out.push('\u{200c}');
            }
        }
    }
    std::borrow::Cow::Owned(out)
}

pub fn speech_clean(text: &str) -> String {
    let text = normalize_presentation_forms(text);
    let text = text.replace(['\u{06be}', '\u{06c1}'], "ه");
    let text = text.as_str();
    // «the 20th century»: an English ordinal is said as the Persian one («بیستم»), not as a number and the letters «t h»
    let text = &sub_fn(r"(?<![\w.])(\d{1,4})(?:st|nd|rd|th)(?![A-Za-z])", text, |c| {
        let n: u64 = c[1].parse().unwrap_or(0);
        if n == 1 { "اول".into() } else { persian_ordinal(n) }
    });
    // «راه ارومی – تبریز», «اجتماعی – سیاسی»: a long dash between two words stops the voice for a moment, as the short one does
    let text = &sub(r"(?<=[\p{L}\d»)])[ \t]+[–—][ \t]+(?=[\p{L}«(])", " - ", text);
    let text = &arabic_phrases(text);
    // Compound «‑دار» adjectives written with a space («خنده دار»): G2P merges them into one token, which otherwise drops «دار» during alignment
    let text = &sub(r"(?<![\p{L}\x{200c}])(خنده|معنی|معنا|سایه|مایه|پایه|ریشه|شعله|جلوه|حاشیه|دسته|لکه|تکه|جثه|دامنه)[ \t]+دار(?![\p{L}\x{200c}])", "\\1\u{200c}دار", text);
    // Spaced «می رفتی» / «می شه» / «نمی شن» / «می کردند» / «می خندیدند» / «می کشم» / «می درم» / «می خوام» / «می دونم»:
    // G2P merges «می» with the verb into one token, which otherwise shifts alignment or stutters «mi mixandidand»
    let text = &sub(r"(?<![\p{L}\x{200c}])(ن?می)[ \t]+(رفت(?:م|ی|یم|ید|ند|ه)?|کرد(?:م|ی|یم|ید|ند|ه)?|کن(?:م|ی|د|یم|ید|ند|ه)?|شه|شن|شم|شی|شیم|شین|شد(?:م|ی|یم|ید|ند|ه)?|شود|شوند|شویم|شوید|شوی|شوم|خند(?:م|ی|د|یم|ید|ند|یدم|یدی|ید|یدیم|یدید|یدند)?|کش(?:م|ی|د|یم|ید|ند|یدم|یدی|ید|یدیم|یدید|یدند)?|در(?:م|ی|د|یم|ید|ند)|خوام|خوای|خواد|خوایم|خواین|خوان|خواست(?:م|ی|یم|ید|ند)?|دون(?:م|ی|ه|یم|ید|ین|ند|ن)|گشت(?:م|ی|یم|ید|ند)?|لمید(?:م|ی|یم|ید|ند)?)(?![\p{L}\x{200c}])", "\\1\u{200c}\\2", text);
    // Spaced plural «های» («تُنگ های», «لب های»): G2P otherwise drops «های» after diacritics or inserts a bogus ezafe («labe1 hAye1»)
    let text = &sub_fn(
        r"([\x{0621}-\x{06CC}\x{064b}-\x{0652}\x{200c}]+)[ \t]+(های(?:ی|ش|م|ت|شان|مان|تان)?)(?![\x{0621}-\x{06CC}\x{200c}])(?!(?:[ \t]+(?:و[ \t]+هوی|های)(?![\x{0621}-\x{06CC}\x{200c}])))",
        text,
        |c| {
            let prev = &c[1];
            if matches!(prev, "با" | "از" | "به" | "و" | "یا" | "که" | "تا" | "را") {
                c[0].to_string()
            } else {
                format!("{prev}\u{200c}{}", &c[2])
            }
        },
    );
    // Spaced «بی آزی» / «بی آزار» / «بی انصاف»: G2P otherwise merges them into one vowelless-break token («biAzi», «biAzAr») and shifts alignment
    let text = &sub(r"(?<![\p{L}\x{200c}])بی[ \t]+(?!(?:از|او|این|آن|اگر|اما|است)(?![\x{0621}-\x{06CC}\x{200c}]))([آاأإع][\x{0621}-\x{06CC}\x{200c}]+)", "بی\u{200c}\\1", text);
    // Spaced possessive suffixes («همه شان», «همه مان», «همه تان», «دست شان», «توفیق تان»): join with ZWNJ while preserving noun «شأن» («در شان», «شان و منزلت», «شان نزول»)
    let text = &sub_fn(
        r"([\x{0621}-\x{06CC}\x{200c}]{2,})[ \t]+(تان|مان|شان)(?![\x{0621}-\x{06CC}\x{200c}])(?!(?:[ \t]+(?:و[ \t]+(?:منزلت|مقام|شوکت|مرتبه|جلال)|نزول|والا)(?![\x{0621}-\x{06CC}\x{200c}])))",
        text,
        |c| {
            let prev = &c[1];
            if matches!(
                prev,
                "در" | "از" | "به" | "با" | "که" | "تا" | "را" | "این" | "آن" | "یک" | "هر" | "هم" | "بر" | "بی"
                    | "دون" | "کسر" | "حفظ" | "درخور" | "شایسته" | "شایسته\u{200c}ی" | "مطابق" | "مناسب" | "صاحب" | "دارای" | "یا" | "است"
            ) {
                c[0].to_string()
            } else {
                format!("{prev}\u{200c}{}", &c[2])
            }
        },
    );
    let text = &sub(r"(?<![\p{L}\x{200c}])مقاله[ \t]+چ([هۀ])(?![\p{L}\x{200c}])", "مقاله\u{200c}چ\\1", text);
    let text = &sub(r"(?<![\p{L}\x{200c}])چشم[ \t]+پوشی(?![\p{L}\x{200c}])", "چشم\u{200c}پوشی", text);
    // «گفت که ای زن»: who is called stands apart, or the two short words are said as one ("kei")
    let text = &sub(r"(?<![\p{L}\x{200c}])که[ \t]+(ای[ \t]+\p{L})", "که، \\1", text);
    // (one word that the model says as two)
    let text = &sub(r"(?<![\p{L}\x{200c}])وصفش(?=[ \t]+در[ \t])", "وصف\u{200c}ش", text);
    let text = &sub(r"(?<![\p{L}\x{200c}])پس\x{200c}مانده(?=\x{200c}ی)", "پسمانده", text);
    let text = &sub(r"(?<![\p{L}\x{200c}])عزراییل", "عزرائیل", text);
    // (and one that it says twice over: "porsoju voju")
    let text = &sub(r"(?<![\p{L}\x{200c}])پرس\x{200c}?و\x{200c}?جو(?![\p{L}\x{200c}])", "پرس و جو", text);
    // («ساقه چه ام», my little stem: not the question word)
    let text = &sub(r"(?<![\p{L}\x{200c}])(ساقه|ریشه)[ \t]چه(?=[ \t](?:ام|و|داشتم)(?![\p{L}\x{200c}]))", "\\1\u{200c}چه", text);
    // (places of the books where it leaves a word out, or says two as one: a short stop brings the word back)
    let text = &sub(r"(سر راه(?= کاری به کار)|با نگاه اول(?= کوراوغلو)|ساری قیه»?(?= دره و آب)|(?<=گرفت و )آسیا(?= و آسیابان))", "\\1،", text);
    // («مرد شخم‌زن»: said as two words, "Soxm zan"; written together it is one)
    let text = &sub(r"(?<![\p{L}\x{200c}])شخم\x{200c}زن(?![\p{L}])", "شخمزن", text);
    // («ننه‌م میگه», my mother: read "naneham", her and too)
    let text = &sub(r"(?<![\p{L}\x{200c}])ننه\x{200c}م(?![\p{L}\x{200c}])", "ننهم", text);
    // («بیا کفش‌ها را», «ولی کفش‌هایش»: G2P merges short words onto «کفش‌ها» and drops h)
    let text = &sub(r"(?<![\p{L}\x{200c}])بیا(?=[ \t]+کفش\x{200c}?ها)", "بیا!", text);
    let text = &sub(r"(?<![\p{L}\x{200c}])ولی(?=[ \t]+کفش\x{200c}?ها)", "ولی،", text);
    // («پیف ف ف!», a cat's hiss: the lone letter is no word, and was said "fa")
    let text = &sub(r"(?<![\p{L}\x{200c}])پیف(?:[ \t]+ف)+(?![\p{L}\x{200c}])", "پیف", text);
    // (and these lose the doubled letter: "hoqe bAz", "bi maze")
    let text = &sub(r"(?<![\p{L}\x{200c}])حقه\x{200c}باز(?![\p{L}\x{200c}])", "حقه باز", text);
    let text = &sub(r"(?<![\p{L}\x{200c}])بی\x{200c}مزه(?=\x{200c})", "بی مزه", text);
    let text = &sub(r"(?<![\p{L}\x{200c}])بی\x{200c}مزه(?![\p{L}\x{200c}])", "بی\u{200c}مزّه", text);
    // «گفت: «…می‌آیم.» مادرش»: a mark inside the quotes does not stop the voice there, one after them does. Only for what somebody
    // says or writes, after a colon: quoted words inside a sentence («معنی «کجا؟» در این جمله», «با گفتن «بسم‌الله.» شروع کرد») belong to it,
    // and so do those with their verb after them («: «هورا!» کشیدند»)
    const SPOKEN: &str = r"(:[ \t\n]*«[^«»]*";
    const ITS_OWN: &str = r"(?:(?:را|ها|های|هایی|ا?ی|است|نیست(?:ند)?|هست(?:ند)?|ن?بود(?:م|ی|یم|ید|ند)?|باشد|شد(?:م|ی|یم|ید|ند|ه)?|شود|رفتن|دار(?:د|ند)|داشت(?:ند)?|بگوید|بگویند|(?:نوشت|خواند|نامید|کرد|زد|داد|کشید|گذاشت|سرود|شنید)(?:م|ی|یم|ید|ند|ه|ه\x{200c}?اند)?)(?![\p{L}])|ن?م[یي][\x{200c} ]?)";
    let text = &sub(&format!(r"{SPOKEN}[\p{{L}}\x{{200c}}]{{2}})\.»(?=[ \t]*(?:و|که|گفت(?:م|ی|یم|ید|ند)?|پرسید(?:م|ی|یم|ید|ند)?)(?![\p{{L}}\x{{200c}}]))"), "\\1»،", text);
    let text = &sub(&format!(r"{SPOKEN}[\p{{L}}\x{{200c}}]{{2}})\.»(?=[ \t]*(?!{ITS_OWN})[\p{{L}}«(])"), "\\1».", text);
    let text = &sub(&format!(r"{SPOKEN}(?:[!؟]|(?<! و)(?<! و )…|(?<! و\.)(?<! و \.)\.\.))»(?=[ \t]*(?!{ITS_OWN})[\p{{L}}«(])"), "\\1»،", text);
    // («ص- یک», over a page)
    let text = &sub(r"(?<![\w\x{200c}])ص- (?=(?:یک|دو|سه|چهار|پنج)(?![\p{L}\x{200c}]))", "صفحه\u{200c}ی ", text);
    // «۳۰۰ گرم», «۵۰۰ گرمی», the weight: after a figure the voice says "garm" (warm) or "rami", after the number in words it says it right
    let text = &sub_fn(r"(?<![\d./٫,٬])(\d{1,4})(?=[ \t\x{200c}]+گرم(?:ی)?(?![\p{L}\x{200c}]))", text, |c| crate::normfa::number_to_words(digit_number(&c[1])));
    // «فی المثل», for instance: one word
    let text = &sub(r"(?<![\p{L}\x{200c}])فی المثل(?![\p{L}\x{200c}])", "فی\u{200c}المثل", text);
    // «سبع السموات و الارض»: the seven heavens of the Koran, said as one and apart from the word before
    let text = &sub(r"(?:(?<=\p{L})[ \t]+«)?سبع السم[او]?وات و ?الارض", "، سبع\u{200c}السماوات والارض", text);
    let text = &speech_halves(&speech_unglue(&speech_abbreviations(&speech_numbers(text))));
    // «مثلن», «واقعن»: some writers write the ‑an as it is heard; the voice knows «مثلاً». (A line of metre, «فعولن فعلن», stays)
    let text = &if search(r"(?:فعول|مفاعیل|فاعلات|مفتعل|مستفعل)ن", text) { text.to_string() } else {
        sub(r"(?<![\p{L}\x{200c}])(مثل|اصل|واقع|عمل|کامل|حتم|معمول|فعل|تقریب|لطف|بعد|قبل|مطلق|صرف|ظاهر|احتمال|دقیق|اساس|عمدت|نسبت|شدید|مستقیم|رسم|طبع|ضرورت|لزوم|اتفاق|قطع|سریع|خصوص|مخصوص|مجموع|جد|حقیقت|نهایت|ذات|غالب|موقت|صراحت|عمیق|قانون|اجبار|شخص|عمد|حدود|تمام|مشخص|متقابل|متعاقب|اخیر|اول|ثانی|ثالث|دائم|مرتب|مسلم|یقین|مجدد|مکرر|فور|عین|عموم|نوع|ندرت|منطق|نتیجت|الزام|ابد|تلویح|صریح|اجمال|تدریج|منحصر|مختصر|مفصل|مشترک|اکثر|احیان|تصادف|شفاه|کتب|قهر|مطمئن|یقین|موکد|مؤکد|متناوب|تحقیق)ن(?![\p{L}\x{200c}])", "\\1اً", text)
    };
    // «بی امان»: without mercy (not faith, "?emAn"); «اومانیسم» is one word
    let text = &sub(r"(?<![\p{L}\x{200c}])بی[ \x{200c}]?امان(?![\p{L}])", "بی اَمان", text);
    let text = &sub(r"(?<![\p{L}])اومانیسم(?![\p{L}])", "اُمانیسم", text);
    // «مبارزة طبقاتی»: the font has no «ۀ»
    let text = &sub(r"(?<=[\x{0621}-\x{06cc}]{2})(?<![او])ة(?=[ \t]+(?!ال)[\x{0621}-\x{06cc}])", "ه\u{200c}ی", text);
    // Drawn-out exclamations split by an ellipsis («آ...خ!», «پو...ف!»): G2P hallucinates nonsense on the split letters.
    let text = &sub(r"(?<![\x{0621}-\x{06CC}\x{200c}])(آ|پو|وا|او|ای|هو|هوی|ا|ن|ب)(?:\.{2,}|…)(خ|ف|ی|ه|و|ع)(?![\x{0621}-\x{06CC}\x{200c}])", r"\1\2", text);
    // Two Persian words glued across an ellipsis («توانم...آه»): put a space after the ellipsis.
    let text = &sub(r"(?<=[\x{0621}-\x{06CC}])(\.{2,}|…)(?=[\x{0621}-\x{06CC}])", r"\1 ", text);
    // Standalone «ه‌ه» triggers a long repeated-syllable hallucination in G2P.
    let text = &sub(r"(?<![\x{0621}-\x{06CC}\x{200c}])ه\x{200c}ه(?![\x{0621}-\x{06CC}\x{200c}])", "هه", text);
    // A cry or a drawn-out word («آآآخ», «سلاااام», «نه‌ه‌ه»): the voice reads the word; of the letters the model makes a stammer.
    // (Three the same in a row, or each after a half space: «خونه‌هه» and «تنهایی‌ی» are words and stay)
    let text = &sub_fn(r"([\x{0621}-\x{064A}پچژکگی])(?:\1{2,}|(?:\x{200c}\1){2,})", text, |c| {
        let m = c.get(0).unwrap();
        let word = |c: char| c.is_alphabetic() || c == '\u{200c}';
        let alone = !text[..m.start()].ends_with(word) && !text[m.end()..].starts_with(word);
        if alone { c[1].repeat(2) } else { c[1].to_string() }
    });
    // A letter that is spoken of has a name: «س» و «ش» (sin, Sin); the model makes some sound or other of it, or a very long one
    // (not «و»: quoted, it is mostly the word «and»)
    let text = &sub_fn(r"(?<=«)([ا-یپچژکگ])(?=»)|(?<![\p{L}\x{200c}])(حرف|حرفِ|حروف|حروفِ) ([ابپتثجچحخدذرزژسشصضطظعغفقکگلمنهی])(?![\p{L}\p{M}\x{200c}.])", text, |c| match c.get(1) {
        Some(l) => letter_name(l.as_str()).to_string(),
        None => format!("{} {}", &c[2], letter_name(&c[3])),
    });
    let text = &initials(text);
    // A table of contents arrives as one paragraph: «…به خانه برگشت/ 105 - مریم کاظمی/ باغ…/ 111».
    // End each entry at its page number so the voice stops there instead of running «bargaSt 105 Maryam» together.
    // (not between two numbers: a date that ends a paragraph is no page number)
    let t = sub(r"(?:(?<![0-9۰-۹])/\s*|/\s+)([0-9۰-۹]+)\s*(?:-\s*|$)", "، صفحه\u{200c}ی \\1. ", text);
    let t = sub(r"\s+/\s+", "، ", &t);
    let t = sub(r"(?<=[\x{0621}-\x{06D3}])/(?=[\x{0621}-\x{06D3}])", "، ", &t);
    // Any other slash not inside a date or fraction (1390/11/22) is a pause too.
    let t = sub(r"(?<![0-9۰-۹])/|/(?![0-9۰-۹])", "، ", &t);
    // A list dash glued to the next word («-صدایی که…») is not read.
    // Mid-paragraph it starts a new entry («نقد و بررسی -مهدی استعدادی»): end the sentence there.
    let t = sub(r"(?<=[^\s.!?؟،:؛])\s+-(?=[\x{0621}-\x{06D3}])", ". ", &t);
    let t = sub(r"(?<!\S)-(?=[\x{0621}-\x{06D3}])", "", &t);
    // A list number with its dash («یکم- سیاست…», «دوم- …») is a pause, not a joined word.
    let t = sub(r"(?m)^(\s*[\x{0621}-\x{06D3}\x{200c}]+)\s*-\s+(?=[\x{0621}-\x{06D3}])", "\\1. ", &t);
    let t = sub(r"(?<=[\x{0621}-\x{06D3}])\s*-\s+(?=[\x{0621}-\x{06D3}])", "، ", &t);
    let t = sub(r"،(\s*،)+", "،", &t);
    let t = sub(r"،\s*\.", ".", &t);
    // A footnote number glued to a year after a month or «سال»: «آذر 13553» is 1355 with note 3.
    let t = sub(
        r"(?<![\x{0621}-\x{06D3}])(فروردین|اردیبهشت|خرداد|تیر|مرداد|شهریور|مهر|آبان|آذر|دی|بهمن|اسفند|سال)(\s+)(1[34][0-9]{2}|۱[۳۴][۰-۹]{2})[0-9۰-۹]{1,2}(?![0-9۰-۹])",
        "\\1\\2\\3",
        &t,
    );
    // Some PDFs break a word before its hamza: «ت‌أمل», «ت‌أثیر», «مت‌أسفانه» are one word.
    let t = sub(r"(?<=[\x{0621}-\x{06D3}])\x{200c}(?=[أؤئ])", "", &t);
    // «نیزبه», «نیزمحصول»: نیز glued to the next word in the book's typesetting
    let t = sub(r"(^|[^\x{0621}-\x{06D3}\x{200c}])نیز(به|در|از|با|محصول)(?=[^\x{0621}-\x{06D3}\x{200c}]|$)", "\\1نیز \\2", &t);
    // «زمانی‌که»: a که glued by a half-space makes the G2P say «که» twice; spaced, it is read once
    // («این‌که» and «آن‌که» are read right glued, and splitting them moves the next word's ezafe)
    let t = sub(r"(?<![\x{0621}-\x{06D3}\x{200c}])((?!این\x{200c}|آن\x{200c})[\x{0621}-\x{06D3}]+)\x{200c}که(?![\x{0621}-\x{06D3}\x{200c}])", r"\1 که", &t);
    let t = sub(r"چهل\x{200c}تکه", "چهل تکه", &t);
    // «هاهاهاها»: as one run the voice goes on laughing after the word's end; three separate laughs end where they should
    let t = sub(r"(?<![\w\x{200c}])ها(?:[\s\x{200c}،]*ها){2,}ه?(?![\w\x{200c}])", "هاه هاه هاه", &t);
    // «ماهی گیر», «ماهی یی», «سگها», «بع بع»
    let t = sub(r"(?<![\w\x{200c}])ماهی[ \x{200c}]گیر", "ماهیگیر", &t);
    let t = sub(r"(?<![\w\x{200c}])ماهی یی(?![\w\x{200c}])", "ماهی\u{200c}ای", &t);
    // (as two words the voice swallows the first)
    let t = sub(r"(?<![\w\x{200c}])پس پسکی(?![\w\x{200c}])", "پس\u{200c}پسکی", &t);
    let t = sub(r"(?<![\w\x{200c}])سگها", "سگ\u{200c}ها", &t);
    let t = sub(r"(?<![\w\x{200c}])([بم])ع \1ع(?![\w\x{200c}])", "\\1ع\u{200c}\\1ع", &t);
    // «هیچ‌یک از»: glued, the G2P says یک twice ("hiCyek yek"); «میان بُر» is one word, میان‌بر
    let t = sub(r"(?<![\x{0621}-\x{06D3}])هیچ\x{200c}یک(?![\x{0621}-\x{06D3}\x{200c}])", "هیچ یک", &t);
    // «تاحدی», «تاحدودی», «تاحد ممکن»: «تا حد» glued (no Persian word begins with تاحد); as one word the G2P reads it تعهدی
    let t = sub(r"(?<![\x{0621}-\x{06D3}\x{200c}])تا\x{200c}?حد", "تا حد", &t);
    // Two Persian words glued across «؟», «!», «؛», «،» («گفت؟سارتر»): put a space after the punctuation so they are not merged into one word.
    let t = sub(r"(?<=[\x{0621}-\x{06CC}])([؟!؛،])(?=[\x{0621}-\x{06CC}])", "\\1 ", &t);
    // «بود.این»: a sentence glued to the next by its period (no space) is read as one run, with no pause;
    // three letters before and two after, and no period after that word, so ق.م, ج.ا and «جان.اف.کندی» stay as they are
    let t = sub(r"(?<=[\x{0621}-\x{06CC}]{3})\.(?=[\x{0621}-\x{06CC}]{2}(?![\x{0621}-\x{06CC}\x{200c}]*\.[\x{0621}-\x{06CC}]))", ". ", &t);
    // a two-letter word of its own («چپ روی ست.نگران»), not one inside a chain of initials, nor an English letter's name («جان اف.کندی»)
    let t = sub(r"(^|[\s«(])(?!(?:اف|جی|اس|ال|دی|تی|بی|پی|کی|ام|ان|وی|سی|آر|اچ|ایکس)\.)([\x{0621}-\x{06CC}]{2})\.(?=[\x{0621}-\x{06CC}]{2}(?![\x{0621}-\x{06CC}\x{200c}]*\.[\x{0621}-\x{06CC}]))", "\\1\\2. ", &t);
    let t = sub(r"(?<![\x{0621}-\x{06D3}])میان[ \x{200c}]?بُر", "میان\u{200c}بر", &t);
    // «بیش‌ازحد»: glued, حد takes an ezafe it doesn't have
    let t = sub(r"(?<![\x{0621}-\x{06D3}])(بیش|زیاد|کم|پیش|پس|بعد)\x{200c}?از\x{200c}?(حد|این|آن)(?![\x{0621}-\x{06D3}])", r"\1 از \2", &t);
    let t = sub(r"_+", " ", &t);
    let t = sub(r"‌+(?=\s)|(?<=\s)‌+", "", &t);
    let t = sub(r"(?<![\w\x{200c}])ص(?:\.\s*|\s+)(?=[\d۰-۹])", "صفحه\u{200c}ی ", &t);
    sub(r"(?<!\S)[^\w\s«»()]+(?!\S)", " ", &t)
}



#[cfg(test)]
mod decoder_window_check {
    use super::*;

    #[test]
    fn export_cache_reuses_only_an_exact_voice_and_phrase() {
        let prompt = Arc::new((Vec::new(), 0, None));
        let current = Arc::downgrade(&prompt);
        let other = Arc::new((Vec::new(), 0, None));
        let changed = Arc::downgrade(&other);
        let export = ExportSpeech::default();
        export.remember("seda1", &current, "ketAb", &[0.2, 0.3]);
        assert_eq!(&*export.take("seda1", &current, "ketAb").unwrap(), &[0.2, 0.3]);
        assert!(export.take("seda2", &current, "ketAb").is_none());
        assert!(export.take("seda1", &changed, "ketAb").is_none());
        assert!(export.take("seda1", &current, "ketAbhA").is_none());
        for i in 0..ExportSpeech::MAX_TAKES {
            export.remember("seda1", &current, &format!("phrase {i}"), &[0.7]);
        }
        assert!(export.take("seda1", &current, "ketAb").is_none());
    }

    #[test]
    fn table_of_contents_entries_end_at_their_page_number() {
        let toc = "- رضا نوری/ و.بالاخره به خانه برگشت/ 105 - مریم کاظمی/ باغ و خاطره/ 111";
        let said = speech_clean(toc).split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(said, "رضا نوری، و.بالاخره به خانه برگشت، صفحه\u{200c}ی 105. مریم کاظمی، باغ و خاطره، صفحه\u{200c}ی 111.");
        assert_eq!(speech_clean("در 1390/11/22 رفت"), "در بیست و دوم بهمن 1390 رفت");
    }

    #[test]
    fn adverbs_written_as_they_are_heard() {
        assert!(super::speech_clean("مثلن اگر واقعن بیاید، حتمن می‌گویم.").starts_with("مثلاً اگر واقعاً بیاید، حتماً"));
        for same in ["فعولن فعولن فعولن فعلن", "شهر کلن در آلمان", "گفتن و شنیدن", "بدن آدم"] {
            assert_eq!(super::speech_clean(same).trim_end_matches('.'), same);
        }
    }

    #[test]
    fn numbers_as_people_write_them() {
        let say = |a: &str, b: &str| assert_eq!(super::speech_numbers(a), b, "{a}");
        for (a, b) in [
            // one stroke: a decimal, thousands, or a part
            ("۳/۵ کیلو گوشت", "۳.۵ کیلو گوشت"), ("۱۲/۵ درصد", "۱۲.۵ درصد"), ("۱/۵ میلیون نفر", "۱.۵ میلیون نفر"), ("نمره‌ی ۱۸/۷۵ گرفت", "نمره‌ی ۱۸.۷۵ گرفت"), ("زلزله‌ی ۶/۴ ریشتری", "زلزله‌ی ۶.۴ ریشتری"),
            ("۲۰۰/۰۰۰ تومان", "۲۰۰۰۰۰ تومان"), ("۱۲/۰۰۰ نفر", "۱۲۰۰۰ نفر"), ("۲۵۰.۰۰۰ ریال", "۲۵۰۰۰۰ ریال"), ("۱.۲۵۰.۰۰۰ تومان", "۱۲۵۰۰۰۰ تومان"), ("۳/۴۵۰ نفر", "۳۴۵۰ نفر"),
            ("۱/۲ لیوان شیر", "نیم لیوان شیر"), ("۳/۴ پیمانه شکر", "سه چهارم پیمانه شکر"), ("۱/۲ میلیون", "۱.۲ میلیون"),
            ("½ لیوان", "نیم لیوان"), ("۲½ لیوان", "۲ و نیم لیوان"), ("¾ راه", "سه چهارم راه"),
            // signs before or after
            ("٪۵۰ مردم", "۵۰ درصد مردم"), ("%50 مردم", "50 درصد مردم"), ("۵۰٪ مردم", "۵۰٪ مردم"), ("از ۴۰٪ به ۵۰٪ رسید", "از ۴۰٪ به ۵۰٪ رسید"),
            ("۱۰۰$ داد", "۱۰۰ دلار داد"), ("$100", "100 دلار"), ("$3 میلیارد", "3 میلیارد دلار"), ("€۲۰", "۲۰ یورو"),
            ("هوا ۲۵° است", "هوا ۲۵ درجه است"), ("۲۵°C", "۲۵ درجه‌ی سانتی‌گراد"), ("۲ + ۲ = ۴", "۲ به‌علاوه‌ی ۲ مساوی ۴"), ("۵ × ۳", "۵ ضرب در ۳"), ("۳۰ × ۴۰ سانتی‌متر", "۳۰ در ۴۰ سانتی‌متر"),
            // the clock
            ("ساعت ۱۵:۳۰ آمد", "ساعت ۱۵ و ۳۰ دقیقه آمد"), ("ساعت ۸:۰۰ صبح", "ساعت ۸ صبح"), ("ساعت ۸:۳۰ تا ۱۰:۴۵", "ساعت ۸ و ۳۰ دقیقه تا ۱۰ و ۴۵ دقیقه"), ("ساعت ۱۰/۳۰ رفت", "ساعت ۱۰ و ۳۰ دقیقه رفت"),
            ("ساعت ۱۰:۳۰ دقیقه", "ساعت ۱۰ و ۳۰ دقیقه"), ("دقیقه‌ی 15:36 فیلم", "دقیقه‌ی 15 و 36 ثانیه فیلم"), ("۶:۱۵ عصر", "۶ و ۱۵ دقیقه عصر"),
            // the century, and what stays as it is
            ("قرن ۱۸م", "قرن هجدهم"), ("سده‌ی ۱۹م بود", "سده‌ی نوزدهم بود"), ("قرن ۱۸ و ۱۹م", "قرن ۱۸ و نوزدهم"), ("سال ۱۹۱۷ م.", "سال ۱۹۱۷ م."),
            ("۱۳۸۰/۳/۵", "۱۳۸۰/۳/۵"), ("۱۴/۴/۴۶", "۱۴/۴/۴۶"), ("آیه‌ی ۲:۲۵", "آیه‌ی ۲:۲۵"), ("متی ۵:۱۲ می‌گوید", "متی ۵:۱۲ می‌گوید"), ("ص ۱۲/۴", "ص ۱۲/۴"), ("۳.۱۴", "۳.۱۴"), ("پاره‌ی ۲-۳", "پاره‌ی ۲-۳"), ("کتاب و قلم", "کتاب و قلم"),
        ] {
            say(a, b);
        }
    }

    #[test]
    fn speech_clean_joins_and_splits_words() {
        assert_eq!(speech_clean("هاهاهاهاها."), "هاه هاه هاه.");
        assert_eq!(speech_clean("آن‌ها ها را دیدند"), "آن‌ها ها را دیدند");
        assert_eq!(speech_clean("همینکه ماهی گیر تور انداخت"), "همینکه ماهیگیر تور انداخت");
        assert_eq!(speech_clean("و.بالاخره"), "و.بالاخره");
        assert_eq!(speech_clean("درست زمانی\u{200c}که او آمد و این\u{200c}که رفت."), "درست زمانی که او آمد و این\u{200c}که رفت.");
        assert_eq!(speech_clean("یک چهل\u{200c}تکه و بیش\u{200c}ازحد و زیادازحد."), "یک چهل تکه و بیش از حد و زیاد از حد.");
        assert_eq!(speech_clean("هیچ\u{200c}یک از میان بُرهای سیاسی، هیچ\u{200c}یکی."), "هیچ یک از میان\u{200c}برهای سیاسی، هیچ\u{200c}یکی.");
        assert_eq!(speech_clean("تاحدی و تاحدودی، متعهدی"), "تا حدی و تا حدودی، متعهدی");
        // the mark inside a bracket or quotes, and the stop after it
        assert_eq!(speech_clean("گفت: «آمدم.» مادرش گفت: «رفتم.» و گفت: «نه!» او گفت: «برو...» بعد"), "گفت: «آمدم». مادرش گفت: «رفتم»، و گفت: «نه!»، او گفت: «برو...»، بعد");
        assert_eq!(speech_clean("«بیا!» را گفت، «دوره کنید!» می\u{200c}گذرانند، «رفتم.» را شنید"), "«بیا!» را گفت، «دوره کنید!» می\u{200c}گذرانند، «رفتم.» را شنید");
        assert_eq!(speech_clean("شعار «زنده باد آزادی.» بود و «چرا؟» نوشت"), "شعار «زنده باد آزادی.» بود و «چرا؟» نوشت");
        // five or six; but a decimal stays one
        // (quoted words inside a sentence, and those with their own verb after them, belong to it)
        for same in ["با گفتن «بسم\u{200c}الله.» شروع کرد", "جمله\u{200c}ی «هوا سرد است.» بنویسید", "معنی «کجا؟» در این جمله", "«پدرت مرد؟» پرسید", "پیرزن گفت: «بسم\u{200c}الله!» کرد و نشست",
            "همه گفتند: «هورا!» کشیدند", "پدرم (خدا رحمتش کند.) معلم بود", "چون: «حافظ، مولوی و ...» در این شهر", "روی دیوار: «زنده باد آزادی.» نوشتند"] {
            assert_eq!(speech_clean(same), same);
        }
        assert_eq!(speech_clean("۳۰۰ گرم آرد و ۲/۵ گرم نمک"), "سیصد گرم آرد و ۲.۵ گرم نمک");
        assert_eq!(speech_clean("۵/۶ ساعت که موتور کار کرد و ۳/۵ کیلو"), "۵ ۶ ساعت که موتور کار کرد و ۳.۵ کیلو");
        assert_eq!(speech_clean("بزرگی ۵/۶ ساعت ۴ بامداد، ۷/۸ سال نوری"), "بزرگی ۵.۶ ساعت ۴ بامداد، ۷.۸ سال نوری");
        assert_eq!(speech_clean("۴/۵ ساعت، ۳/۴ ساعت، میانگین ۵/۶ ساعت"), "۴.۵ ساعت، ۳.۴ ساعت، میانگین ۵.۶ ساعت");
        assert_eq!(speech_clean("آآآخ، سلاااام! نه\u{200c}ه\u{200c}ه، خیییلی"), "آخ، سلام! نه، خیلی");
        assert_eq!(speech_clean("زن بابا فریاد زد: آ...خ! پو...ف! توانم...آه ه\u{200c}ه:"), "زن بابا فریاد زد: آخ! پوف! توانم... آه هه:");
        assert_eq!(speech_clean("می رفتی و می رفتم و چشم پوشی و تبلیغات دامنه دار"), "می\u{200c}رفتی و می\u{200c}رفتم و چشم\u{200c}پوشی و تبلیغات دامنه\u{200c}دار");
        assert_eq!(speech_clean("سیراب که می شه و دور نمی شن و لب های پیرزن و گفت؟سارتر"), "سیراب که می\u{200c}شه و دور نمی\u{200c}شن و لب\u{200c}های پیرزن و گفت؟ سارتر");
        assert_eq!(speech_clean("انسان بی آزی و حیوانات بی آزار و بی این کار"), "انسان بی\u{200c}آزی و حیوانات بی\u{200c}آزار و بی این کار");
        assert_eq!(speech_clean("همه شان و توفیق تان و در شان او و شان و منزلت و مقاله چۀ ناقص"), "همه\u{200c}شان و توفیق\u{200c}تان و در شان او و شان و منزلت و مقاله\u{200c}چۀ ناقص");
        assert_eq!(speech_clean("با های و هوی و های های گریه کرد"), "با های و هوی و های\u{200c}های گریه کرد");
        assert_eq!(speech_clean("گفت که ای زن، بیا؛ دید که ایستاده"), "گفت که، ای زن، بیا؛ دید که ایستاده");
        assert_eq!(speech_clean("وصفش در پس\u{200c}مانده\u{200c}ی غذا؛ وصفش را گفت و پس مانده بود"), "وصف\u{200c}ش در پسمانده\u{200c}ی غذا؛ وصفش را گفت و پس مانده بود");
        assert_eq!(speech_clean("حقه\u{200c}باز و حقه\u{200c}بازی بی\u{200c}مزه، بی\u{200c}مزه\u{200c}ترین"), "حقه باز و حقه\u{200c}بازی بی\u{200c}مزّه، بی مزه\u{200c}ترین");
        assert_eq!(speech_clean("ﻣﺎﻫﯽ ﺳﯿﺎه ﮐﻮﭼﻮﻟﻮ و ﺑﭽﻪﻫﺎ"), "ماهی سیاه کوچولو و بچه\u{200c}ها");
        assert_eq!(speech_clean("خونه\u{200c}هه و تنهایی\u{200c}ی من"), "خونه\u{200c}هه و تنهایی\u{200c}ی من");
        // a letter spoken of is said by its name
        assert_eq!(speech_clean("با «س» و «ش»، حرف ب و «سیر»"), "با «سین» و «شین»، حرف بِه و «سیر»");
        assert_eq!(speech_clean("حرف من و حرف م. آزاد"), "حرف من و حرف میم آزاد");
        assert_eq!(speech_clean("ص. بهرنگی، آقای م. ن. دانش، تألیف س. م. جاد"), "صاد بهرنگی، آقای میم نون دانش، تألیف سین میم جاد");
        assert_eq!(speech_clean("ص. ب."), "صاد بِه.");
        assert_eq!(speech_clean("سده‌ی سوم ق.م و سده‌ی سوم ه. ق. بود، ص. ۱۲"), "سده‌ی سوم ق.م و سده‌ی سوم هجری قمری بود، صفحه‌ی ۱۲");
        assert_eq!(speech_clean("«و» ربط"), "«و» ربط");
        assert_eq!(speech_clean("از میان برد.از آن پس، ۵۰ ق.م، کرد.در جان.اف.کندی، جان اف.کندی، روی ست.نگران"), "از میان برد. از آن پس، ۵۰ پیش از میلاد، کرد. در جان.اف.کندی، جان اف.کندی، روی ست. نگران");
    }

    #[test]
    fn words_that_old_print_sets_fast_to_the_next() {
        for (written, said) in [
            ("بعلت باران و بهمین دلیل", "به علت باران و به همین دلیل"), ("بهر حال آمد", "به هر حال آمد"), ("بهر صورت، می‌رویم", "به هر صورت، می‌رویم"),
            ("دراختیار ما", "در اختیار ما"), ("برضد دشمن", "بر ضد دشمن"), ("ازمیان مردم", "از میان مردم"), ("آمد وحتی نشست واین را گفت", "آمد و حتی نشست و این را گفت"),
            ("رفت وآمد", "رفت و آمد"), ("آمد واز آن پس ماند", "آمد و از آن پس ماند"), ("بدرد نمی‌خورد", "به درد نمی‌خورد"), ("بیاد دارم", "به یاد دارم"),
            ("بیک نفر گفت", "به یک نفر گفت"), ("بیکدیگر نگاه کردند", "به یکدیگر نگاه کردند"), ("علاوه براین", "علاوه بر این"),
        ] {
            assert_eq!(speech_unglue(written), said);
        }
        // words of their own, and what the model reads well
        for same in ["خلیل بیک آمد", "در را واز کرد", "دهنش واز می‌ماند", "بدل شد", "درهم شکست", "حکومت باثبات", "بچه آمد", "از بهر خدا", "بهر چه آمدی", "زود بیاد خانه", "پیراهن را بدرد", "بخاطر او", "بعلتی",
            "تنگه‌ی بسفر", "براساس", "برنامه", "بازار", "درخت", "ازدواج", "وارد", "واقع", "بحران", "بهرام"] {
            assert_eq!(speech_unglue(same), same);
        }
    }

    #[test]
    fn dates_ordinals_calendars_and_short_forms_are_said_in_words() {
        let n = |t: &str| speech_clean(t);
        assert_eq!(n("تاریخ ۱۴۰۴/۷/۲۵ بود"), "تاریخ بیست و پنجم مهر ۱۴۰۴ بود");
        assert_eq!(n("در ۲۲/۱۱/۱۳۵۷ رخ داد"), "در بیست و دوم بهمن ۱۳۵۷ رخ داد");
        assert_eq!(n("تبریز ۱۴/۴/۴۶"), "تبریز چهاردهم تیر ۴۶");
        assert_eq!(n("تبریز ۴۰/۲/۶"), "تبریز ششم اردیبهشت ۴۰");
        assert_eq!(n("شروع ۱۳/۹/۲۰۰۵"), "شروع ۱۳/۹/۲۰۰۵");
        assert_eq!(n("بند ۳/۲/۱"), "بند ۳/۲/۱");
        assert_eq!(n("فصل ۳ام و سالگرد ۳۰امین"), "فصل سوم و سالگرد سی\u{200c}امین");
        assert_eq!(n("سال ۱۳۰۹ ق. که"), "سال ۱۳۰۹ قمری که");
        assert_eq!(n("در ۱۲۸۶ ش. پایان یافت"), "در ۱۲۸۶ شمسی پایان یافت");
        assert_eq!(n("درگذشت ۱۳۹۴ م."), "درگذشت ۱۳۹۴ میلادی.");
        assert_eq!(n("(۱۳۵۲ ه.ش)"), "(۱۳۵۲ هجری شمسی)");
        assert_eq!(n("ر.ک. ص ۲۱۶، ج ۲"), "رجوع کنید به صفحه\u{200c}ی ۲۱۶، جلد ۲");
        assert_eq!(n("دما -۵ درجه"), "دما منفی ۵ درجه");
        // left as they are: a range, a page number between dashes, a letter of its own, an English date
        assert_eq!(n("on 2024/10/5"), "on 2024/10/5");
        for same in ["سال‌های ۱۳۵۷-۱۳۶۰", "صفحه -۵- است", "بند ج و بند م", "on 2024/13/40 here", "۲۰ متر"] {
            assert_eq!(n(same), same);
        }
    }

    #[test]
    fn preserves_readable_parenthetical_words() {
        let sentence = "او گفت (good morning) و رفت.";
        assert_eq!(speech_clean(sentence), sentence);
    }

    #[test]
    fn speech_skip_noise_strips_urls_and_citations_only() {
        assert_eq!(
            speech_skip_noise("این مطلب [۱] در منبع آمده (ص ۱۲۳) و در https://example.com/a است."),
            "این مطلب در منبع آمده و در است."
        );
        assert_eq!(
            speech_skip_noise("برای نمونه (ر.ک: فصل دوم) و (همان‌جا) یا www.example.org و user@example.com را ببینید [12-14]."),
            "برای نمونه و یا و را ببینید."
        );
        assert_eq!(
            speech_skip_noise("See details (pp. 10-12) and (cf. chapter 2)."),
            "See details and."
        );
        let keep_en = "او گفت (good morning) و رفت.";
        assert_eq!(speech_skip_noise(keep_en), keep_en);
        let keep_fa = "این کتاب (چاپ اول) در سال ۱۳۵۷ و تاریخ 1390/11/22 چاپ شد.";
        assert_eq!(speech_skip_noise(keep_fa), keep_fa);
        // (a bracket that only begins like a reference is read)
        for same in ["باش سوما (صومعه علیا) ده است.", "نویسنده (صمد بهرنگی) گفت.", "آن مرد (همان که آمد) رفت.", "(یادداشتی کوتاه) و (رک و راست)"] {
            assert_eq!(speech_skip_noise(same), same);
        }
        assert_eq!(speech_skip_noise("متن (صص ۱۲-۱۴) و (ص. ۵) و (همان، ص ۷) و (نک: فصل ۳) و (پاورقی ۲) بود."), "متن و و و و بود.");
    }

    #[test]
    fn speech_poetry_splits_hemistichs() {
        assert_eq!(
            speech_poetry("الا یا ایها الساقی\tادر کاسا و ناولها\nکه عشق آسان نمود اول   ولی افتاد مشکل‌ها"),
            "الا یا ایها الساقی\n\nادر کاسا و ناولها\n\nکه عشق آسان نمود اول\n\nولی افتاد مشکل‌ها"
        );
        assert_eq!(
            speech_poetry("بشنو از نی چون حکایت می‌کند * از جدایی‌ها شکایت می‌کند"),
            "بشنو از نی چون حکایت می‌کند\n\nاز جدایی‌ها شکایت می‌کند"
        );
        let normal = "که عشق آسان نمود اول";
        assert_eq!(speech_poetry(normal), normal);
    }

    #[test]
    fn fallback_rejects_corroborated_truncation() {
        assert!(clearly_truncated(5, 0.51, 0.66, true));
        assert!(clearly_truncated(4, 0.51, 1.0, false));
        assert!(!clearly_truncated(2, 0.51, 0.66, false));
        assert!(!clearly_truncated(5, 0.75, 0.66, true));
        assert!(!clearly_truncated(5, 0.51, 1.0, true));
    }

    #[test]
    fn early_rejection_preserves_the_decoder_quality_threshold() {
        assert!(!exploded_frame(&[0.0, 0.1, -0.5]));
        assert!(exploded_frame(&[f32::NAN]));
        assert!(exploded_frame(&[10.0, 10.0, 10.0, 10.0]));

        let frozen = vec![vec![1.0; 32]; 16];
        assert!(!has_frozen_latents(&frozen[..15], true));
        assert!(has_frozen_latents(&frozen, true));
        let mut recovered = frozen;
        recovered.extend(vec![vec![0.05; 32]; 16]);
        assert!(has_frozen_latents(&recovered, true));
        assert!(has_frozen_latents(&recovered, false));
    }

    #[test]
    fn decoder_accepts_full_window_and_guards_overflow() {
        let engine = Engine::new(&crate::vocab::models_dir().join("parsigo/model")).unwrap();
        assert_eq!(engine.decoder_frames, 128);
        let mut frames = vec![vec![0.12; engine.ldim]; engine.decoder_frames];
        let audio = engine.decode_all(&frames, &|| false).unwrap();
        assert_eq!(audio.len(), engine.decoder_frames * 1920);
        assert!(audio.iter().all(|v| v.is_finite()));
        frames.push(vec![0.12; engine.ldim]);
        assert_eq!(engine.decode_all(&frames, &|| false).unwrap_err(), "speech decoder context limit exceeded");
    }
}

#[cfg(test)]
mod join_tests {
    use super::*;

    #[test]
    fn only_the_quiet_edge_at_a_join_goes() {
        let ms = RATE / 1000;
        let voice = |n: usize| (0..n * ms).map(|i| (i as f32 * 0.05).sin() * 0.3).collect::<Vec<f32>>();
        let take: Vec<f32> = [vec![0.0; 150 * ms], voice(400), vec![0.0; 200 * ms]].concat();
        let both = trim_join(take.clone(), true, true).len() / ms;
        assert!((400..=440).contains(&both), "{both} ms");
        let end = trim_join(take.clone(), false, true).len() / ms;
        assert!((550..=590).contains(&end), "{end} ms");
        assert_eq!(trim_join(take.clone(), false, false).len(), take.len());
        // nothing but silence, or a very short sound: left as it is
        assert_eq!(trim_join(vec![0.0; 300 * ms], true, true).len(), 300 * ms);
        assert_eq!(trim_join(Vec::new(), true, true).len(), 0);
    }
}

#[cfg(test)]
mod spelling_tests {
    use super::spelled_for;

    #[test]
    fn the_speech_model_gets_sounds_it_can_say() {
        for v in ["seda14", "seda2", "seda3", "seda4", "mine"] {
            assert_eq!(spelled_for(v, "yek moshele1 qavi va mazhabe1 mardom"), "yek mos hele1 qavi va maz habe1 mardom", "{v}");
            let right = "CizhA va lebAshAye1 Sahr va ?eshAl";
            assert_eq!(spelled_for(v, right), right, "{v}");
        }
        for v in ["seda2", "seda4"] {
            assert_eq!(spelled_for(v, "sare1 rAh dozdhA va kalAqhA"), "sare1 rAh dozzdhA va kalAqqhA", "{v}");
        }
        // «دزدی» (dozdi) must NEVER get doubled z (seda2 turns dozzdi into «دوزیدی»)
        for v in ["seda14", "seda2", "seda3", "seda4", "mine"] {
            assert_eq!(spelled_for(v, "be jorme1 dozdi va dozdaki"), "be jorme1 dozdi va dozdaki", "{v}");
        }
        assert_eq!(spelled_for("seda4", "yonje va jow ham | jowe1 deymi | dow Savad"), "yonje va jo ham | jowe1 deymi | do Savad");
        for v in ["seda14", "seda2", "seda3", "seda4", "mine"] {
            assert_eq!(spelled_for(v, "hameye1 gorghA va yekho"), "hameye1 gorg hA va yeho", "{v}");
        }
        assert_eq!(spelled_for("seda3", "hAlA digar va digarAn"), "hAlA digarr va digarAn");
        // the words that close a book, and no others like them
        assert_eq!(["seda14", "seda2", "seda3", "seda4"].map(|v| spelled_for(v, "pAyAn matn")), ["ppAyAn matn", "ppAyAn matn", "pAyAn matn", "pAyAn maten"]);
        assert_eq!(spelled_for("seda4", "dar pAyAne1 matn"), "dar pAyAne1 matn");
        assert_eq!(["qebleye1 ?Alam", "xAle ?Amad", "qazA xord", "qirAt ?Amad", "?in qesse"].map(|p| spelled_for("seda14", p)), ["qqebleye1 ?Alam", "xxAle ?Amad", "qazA xord", "qirAt ?Amad", "?in qesse"]);
        assert_eq!(spelled_for("seda3", "qesseye1 ?e;dehA"), "qesseye1 ?e;edehA");
        for v in ["seda14", "seda2", "seda3"] {
            assert_eq!(spelled_for(v, "mAhi rizehA goftand va raftand"), "mAhi rizehA goftandd va raftandd", "{v}");
        }
        for v in ["seda14", "seda3", "mine"] {
            assert_eq!(spelled_for(v, "sare1 rAh dozdhA va kalAqhA"), "sare1 rAh dozdhA va kalAqhA", "{v}");
        }
        for v in ["seda14", "seda2", "seda4", "mine"] {
            assert_eq!(spelled_for(v, "hAlA digar"), "hAlA digar", "{v}");
        }
        for v in ["seda4", "mine"] {
            assert_eq!(spelled_for(v, "mAhi rizehA goftand"), "mAhi rizehA goftand", "{v}");
        }
    }
}

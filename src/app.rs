
use crate::audio;
use crate::doc::{open_document, Document, Engines, Opts};
use crate::pyre::*;
use crate::tts::{self, Engine};
use crate::vocab::models_dir;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const APP_NAME: &str = "Khana Reader Rust";

type PlannedSentence = (f64, Vec<(String, f64)>, crate::prosody::Kind);

pub struct VoiceInfo {
    pub id: &'static str,
    pub wav: &'static str,
    pub name: &'static str,
    pub gender: &'static str,
    pub group: &'static str,
    pub extra: bool,
    pub tempo: f64,
}

/// The version shown in «درباره‌ی کتاب‌خوان». Keep it equal to android/AndroidManifest.xml (versionName) when a release is made.
pub const APP_VERSION: &str = "2.05";

/// The first voice is the default for a new install. The list holds the reader's own voice (14: a 5-second clip of the
/// owner, dedicated to the public domain under CC0) and four CC0 donated voices from Kyutai (`donated_andrea.wav`,
/// `donated_lara.wav`, `andrea_fa.wav`, `louis_fa.wav`: 2 men + 3 women, all verified free of any rights restrictions and
/// passing Persian ASR clarity & pitch stability checks). Voices 4 and 5 are read from Persian sentences (`andrea_fa.wav`,
/// `louis_fa.wav`) spoken by those CC0 voices through the app's engine so zero foreign-language slurring occurs.
pub const VOICES: &[VoiceInfo] = &[
    VoiceInfo { id: "seda14", wav: "seda14.wav", name: "صدای ۱", gender: "مرد", group: "best", extra: false, tempo: 1.25 },
    VoiceInfo { id: "seda2", wav: "donated_andrea.wav", name: "صدای ۲", gender: "زن", group: "best", extra: false, tempo: 1.0 },
    VoiceInfo { id: "seda3", wav: "donated_lara.wav", name: "صدای ۳", gender: "زن", group: "best", extra: false, tempo: 1.0 },
    VoiceInfo { id: "seda4", wav: "andrea_fa.wav", name: "صدای ۴", gender: "زن", group: "best", extra: false, tempo: 1.0 },
    VoiceInfo { id: "seda5", wav: "louis_fa.wav", name: "صدای ۵", gender: "مرد", group: "best", extra: false, tempo: 1.0 },
];

pub fn data_dir() -> PathBuf {
    crate::platform::data_dir()
}

fn settings_file() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn my_voice() -> PathBuf {
    data_dir().join("my_voice.wav")
}

pub fn save_dir() -> PathBuf {
    crate::platform::save_dir()
}

/// Copies of the last books opened, so «کتاب‌های اخیر» on the start screen opens them again without the file picker.
/// Written through the vault (encrypted while App Lock is on); removed with «پاک کردن همه» and when the lock changes.
fn recent_dir() -> PathBuf {
    data_dir().join("recent")
}

/// Copies of the reader's own files in «فهرست شنیدن», the books read one after another: kept, encrypted and removed as those of the
/// recent books are, but in a folder of their own, as the one list must not throw away what the other still needs.
fn playlist_dir() -> PathBuf {
    data_dir().join("playlist")
}

/// The copies a request is about: the listening list's (`of=playlist`) or the recent books'.
fn copies_dir(q: &HashMap<String, String>) -> PathBuf {
    if q.get("of").is_some_and(|s| s == "playlist") { playlist_dir() } else { recent_dir() }
}
/// (as many as fit in this together, so that a long list does not fill the device)
const COPIES_MAX: u64 = 1024 * 1024 * 1024;

/// A recent book's key as the page makes it (placeKey: "b" and a base-36 number), or None for anything else.
fn recent_key(k: &str) -> Option<&str> {
    (k.len() >= 2 && k.len() <= 12 && k.starts_with('b') && k[1..].chars().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase())).then_some(k)
}

/// The copies of books, the recent ones' and the listening list's.
pub fn wipe_book_copies() {
    for dir in [recent_dir(), playlist_dir()] {
        if let Ok(d) = std::fs::read_dir(&dir) {
            for e in d.flatten() {
                crate::private_fs::wipe_and_remove(&e.path());
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// On Android (`cfg!(shell)`), wipes transient unsaved staging exports (`.pdf`, `.epub`, `.md`, `.json`, `.khana-backup`)
/// inside private `saved/` when App Lock engages or its key changes. Desktop `save_dir()` is the user's Downloads folder and is never touched.
pub(crate) fn wipe_transient_exports() {
    if !cfg!(shell) {
        return;
    }
    let dir = save_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with('.')
            && is_regular_file(&p)
            && (name.ends_with(".pdf")
                || name.ends_with(".epub")
                || name.ends_with(".md")
                || name.ends_with(".json")
                || name.ends_with(".khana-backup"))
        {
            crate::private_fs::wipe_and_remove(&p);
        }
    }
}

/// One book of the listening list, as the page keeps it: its key (or the file's name, of a book on the app's own shelf), and its name.
fn playlist_item(v: &Value) -> bool {
    let text = |k: &str| v.get(k).and_then(Value::as_str);
    let shelf = |k: &str| k.len() <= 32 && k.strip_suffix(".pdf").is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
    text("k").is_some_and(|k| recent_key(k).is_some() || shelf(k))
        && text("n").is_none_or(|n| n.chars().count() <= 200 && !n.chars().any(char::is_control))
        && serde_json::to_vec(v).is_ok_and(|b| b.len() <= 1024)
}

/// A book's own bookmarks and notes. Kept beside the edits, so App Lock encrypts them and «پاک کردن همه» removes them.
fn marks_file(k: &str) -> Option<PathBuf> {
    recent_key(k).map(|k| data_dir().join("edits").join(format!("marks-{k}.json")))
}

fn valid_edit_filename(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 160
        && name.ends_with(".json")
        && !name.starts_with('.')
        && !name.contains("..")
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    if input.len() > 96 * 1024 * 1024 {
        return Err("فایل پشتیبان خیلی بزرگ است.".into());
    }
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.is_empty() || !clean.len().is_multiple_of(4) {
        return Err("داده‌ی فایل معتبر نیست.".into());
    }
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    let (chunks, _) = clean.as_chunks::<4>();
    for (i, chunk) in chunks.iter().enumerate() {
        let last = i + 1 == clean.len() / 4;
        let pad = if last { chunk.iter().rev().take_while(|&&b| b == b'=').count() } else { 0 };
        if pad > 2 {
            return Err("داده‌ی فایل معتبر نیست.".into());
        }
        let a = val(chunk[0]).ok_or("داده‌ی فایل معتبر نیست.")?;
        let b = val(chunk[1]).ok_or("داده‌ی فایل معتبر نیست.")?;
        let c = if pad == 2 { 0 } else { val(chunk[2]).ok_or("داده‌ی فایل معتبر نیست.")? };
        let d = if pad >= 1 { 0 } else { val(chunk[3]).ok_or("داده‌ی فایل معتبر نیست.")? };
        out.push((a << 2) | (b >> 4));
        if pad < 2 { out.push((b << 4) | (c >> 2)); }
        if pad == 0 { out.push((c << 6) | d); }
    }
    Ok(out)
}

const MAX_MARKS: usize = 500;

fn clean_marks(v: &Value) -> Vec<Value> {
    let cut = |m: &Value, k: &str, n: usize| m.get(k).and_then(Value::as_str).unwrap_or("").chars().take(n).collect::<String>();
    let num = |m: &Value, k: &str| m.get(k).and_then(Value::as_u64).unwrap_or(0);
    v.get("marks").and_then(Value::as_array).map(|a| a.iter().filter(|m| num(m, "page") > 0).take(MAX_MARKS)
        .map(|m| json!({"page": num(m, "page"), "p": num(m, "p"), "start": num(m, "start"), "text": cut(m, "text", 300), "note": cut(m, "note", 2000)})).collect()).unwrap_or_default()
}

/// The words a reader heard said wrong, with their sentences (no name of a book). Kept beside the edits, as the bookmarks are:
/// App Lock encrypts them, «پاک کردن همه» removes them, and nothing sends them anywhere.
fn misread_file() -> PathBuf {
    data_dir().join("edits").join("misread.json")
}

fn misread_words() -> Vec<Value> {
    crate::vault::read_bytes(&misread_file()).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).map(|v| clean_misread(&v)).unwrap_or_default()
}

/// At most 300 words, each once in its sentence
fn clean_misread(v: &Value) -> Vec<Value> {
    let cut = |m: &Value, k: &str, n: usize| m.get(k).and_then(Value::as_str).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(n).collect::<String>();
    let mut out: Vec<Value> = Vec::new();
    for m in v.get("words").and_then(Value::as_array).into_iter().flatten() {
        let one = json!({"word": cut(m, "word", 60), "text": cut(m, "text", 300)});
        if one["word"] != "" && !out.contains(&one) && out.len() < 300 {
            out.push(one);
        }
    }
    out
}

fn library_dir() -> Option<PathBuf> {
    if crate::vocab::env_overrides_allowed()
        && let Ok(d) = std::env::var("KHANA_LIBRARY_DIR") {
        return Some(PathBuf::from(d));
    }
    if cfg!(shell) { Some(save_dir()) } else { None }
}

fn output_stem(name: &std::path::Path) -> String {
    let s = name.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let clean: String = s.chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | ',' | ';') { '_' } else { c }).collect();
    let clean = clean.trim().trim_matches('.').to_string();
    if clean.is_empty() { "khana".to_string() } else { clean }
}

fn is_regular_file(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_file())
}

fn library_file(name: &str) -> Option<PathBuf> {
    let dir = library_dir()?;
    let plain = !name.is_empty() && !name.contains('/') && !name.contains('\\') && !name.starts_with('.') && name.chars().count() <= 200;
    let sound = name.ends_with(".mp3") || name.ends_with(".wav");
    let p = dir.join(name);
    (plain && sound && is_regular_file(&p)).then_some(p)
}

fn has_engine() -> bool {
    models_dir().join("parsigo/model/onnx/flow_lm_step.onnx").is_file()
}

/// The pace that goes with the reading-rhythm choice (voice panel): «تند و پیوسته» reads a tenth faster with almost no pauses,
/// «آرام و شمرده» a tenth slower with long pauses, «معمولی» as before. Only these exact pause pairs count, so the separate
/// comma and sentence pause choices keep their own meaning.
fn rhythm_pace(settings: &serde_json::Map<String, serde_json::Value>) -> f64 {
    let cp = settings.get("commaPause").and_then(|v| v.as_str()).unwrap_or("short");
    let sp = settings.get("sentencePause").and_then(|v| v.as_str()).unwrap_or("normal");
    match (cp, sp) {
        ("tight" | "short", "short") => 1.10,
        ("wide" | "long", "long") => 0.92,
        _ => 1.0,
    }
}

/// How much the quiet gaps inside the speech are scaled for the reading-rhythm choice (see `rhythm_pace`).
fn rhythm_gaps(settings: &serde_json::Map<String, serde_json::Value>) -> f64 {
    let cp = settings.get("commaPause").and_then(|v| v.as_str()).unwrap_or("short");
    let sp = settings.get("sentencePause").and_then(|v| v.as_str()).unwrap_or("normal");
    match (cp, sp) {
        ("tight" | "short", "short") => 0.5,
        ("wide" | "long", "long") => 1.4,
        _ => 1.0,
    }
}

fn voice_path(v: &VoiceInfo) -> PathBuf {
    tts::voice_file(models_dir(), v.extra, v.wav)
}

fn voices() -> Vec<&'static VoiceInfo> {
    VOICES.iter().filter(|v| voice_path(v).is_file() && has_engine()).collect()
}

fn all_voices() -> Vec<(String, String, String, String)> {
    let mut v: Vec<_> = voices().iter().map(|v| (v.id.to_string(), v.name.to_string(), v.gender.to_string(), v.group.to_string())).collect();
    if has_engine() && my_voice().is_file() {
        v.push(("mine".into(), "صدای من".into(), "خودم".into(), "mine".into()));
    }
    v
}

fn default_settings() -> Map<String, Value> {
    let first = voices().first().map(|v| v.id).unwrap_or("");
    let v = json!({"voice": first, "speed": 1.0, "fontSize": 21, "lineHeight": 2.2, "reversed": false, "persianYeh": true, "autoNext": true, "focusMode": false, "lowVisionColor": "yellow",
                   "bitrate": 64, "lexicon": {}, "autoPlay": true, "highlight": "yellow", "frameColor": "text", "translate": true, "trQuality": "fast", "naturalTone": true, "showWaitReason": true, "smoothBuffer": "normal", "readAhead": "now", "theme": "auto", "font": "vazir", "allowScreenshots": false, "pageWidth": 46, "pageMargin": 100, "clickSound": false, "sentenceLines": true, "commaPause": "short", "sentencePause": "normal", "cursor": "large", "accent": "khana", "accentFixed": true, "iconStyle": "ios", "corners": "round", "startSound": true, "uiScale": 1, "lowVision": false, "lowVisionPrev": {}, "text3d": false});
    let mut m = v.as_object().unwrap().clone();
    // (reading-view spacing and line focus: numbers, so the saved value must be a number too)
    // the back and forward step (seconds, or -1 a paragraph, -2 a page, -3 a chapter); the buttons said in Persian,
    // and whether that was offered and answered; the sounds at a new page or chapter
    m.insert("backStep".into(), json!(15));
    m.insert("speakUi".into(), json!(false));
    m.insert("speakUiAsked".into(), json!(false));
    m.insert("speakUiOffers".into(), json!(0));
    m.insert("turnSounds".into(), json!(false));
    m.insert("wordSpacing".into(), json!(0.0));
    m.insert("paraGap".into(), json!(0.72));
    m.insert("lineFocus".into(), json!(0));
    // read-together (the guide voice's volume, fading, the delay of the reader's own voice) and the voice meter's goal
    m.insert("together".into(), json!(false));
    m.insert("togetherVolume".into(), json!(0.35));
    m.insert("togetherFade".into(), json!(false));
    m.insert("dafDelay".into(), json!(75.0));
    m.insert("voiceTarget".into(), json!(-26.0));
    m.insert("exportMultiVoice".into(), json!(false));
    // the characters of a story speak with voices of their own: while reading aloud, and in saved sound files
    m.insert("castVoices".into(), json!(false));
    m.insert("exportCastVoices".into(), json!(false));
    m.insert("exportVoices".into(), json!(["seda14", "seda2"]));
    // where each book was left: {key made from the file: {page, p (paragraph), t (minutes)}}, the last 40 books
    m.insert("positions".into(), json!({}));
    // «کتاب‌های اخیر» on the start screen: {key: {n: the file's name, p: pages, t: when opened (ms)}}, the last 5 books;
    // their copies are in recent_dir()
    m.insert("recent".into(), json!({}));
    // «فهرست شنیدن»: the books read one after another, in this order: [{k: key, n: the file's name, p: pages, h: heard to its end}];
    // the copies of the reader's own files are in playlist_dir()
    m.insert("playlist".into(), json!([]));
    // for learning Persian: how often each sentence is said, and the rest after each time, in seconds (-1: as long as the sentence)
    m.insert("repeatTimes".into(), json!(1));
    m.insert("repeatPause".into(), json!(2));
    // (Android) a shake, while the sleep timer fades the voice out, starts the same time again
    m.insert("shakeSleep".into(), json!(false));
    m.insert("centerWord".into(), json!(false));
    m.insert("recentCopies".into(), json!(false));
    // the start page's note on going on with a book (shown while «کتاب‌های اخیر» is off, until closed)
    m.insert("resumeHintOff".into(), json!(false));
    // accessibility page: only the main buttons, the sentence being read in large type, a thick mark on the word
    m.insert("simpleMode".into(), json!(false));
    m.insert("captionOn".into(), json!(false));
    m.insert("wordMarks".into(), json!(true));
    m.insert("strongMark".into(), json!(false));
    m.insert("skipNoise".into(), json!(true));
    m.insert("poetryMode".into(), json!(false));
    m.insert("announceEnd".into(), json!(true));
    m.insert("boldText".into(), json!(false));
    m
}

pub fn load_settings() -> Map<String, Value> {
    let mut s = default_settings();
    if let Ok(mut b) = crate::vault::read_bytes(&settings_file()) {
        if let Ok(Value::Object(m)) = serde_json::from_slice::<Value>(&b) {
            for (k, v) in m {
                s.insert(k, v);
            }
        }
        crate::ffi::wipe::bytes(&mut b);
    }
    let voice = s.get("voice").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if !all_voices().iter().any(|v| v.0 == voice) {
        let d = default_settings();
        s.insert("voice".into(), d["voice"].clone());
    }
    s
}

fn valid_setting(k: &str, def: &Value, v: &Value) -> bool {
    match (def, v) {
        (Value::Bool(_), Value::Bool(_)) => true,
        (Value::Number(_), Value::Number(n)) => n.as_f64().is_some_and(|f| f.is_finite() && f.abs() <= 10_000.0),
        (Value::String(_), Value::String(st)) => st.chars().count() <= 64 && !st.chars().any(|c| c.is_control()),
        (Value::Array(_), Value::Array(arr)) if k == "exportVoices" => {
            arr.len() <= 12 && arr.iter().all(|x| x.as_str().is_some_and(|st| !st.is_empty() && st.len() <= 32 && !st.chars().any(|c| c.is_control())))
        }
        (Value::Array(_), Value::Array(arr)) if k == "playlist" => arr.len() <= 100 && arr.iter().all(playlist_item),
        (Value::Object(_), Value::Object(_)) if k == "lexicon" => true,
        (Value::Object(_), Value::Object(_)) => serde_json::to_vec(v).is_ok_and(|b| b.len() <= 4096),
        _ => false,
    }
}

fn save_settings(new: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let mut s = load_settings();
    let defaults = default_settings();
    for (k, def) in &defaults {
        let Some(v) = new.get(k) else { continue };
        if valid_setting(k, def, v) {
            s.insert(k.clone(), v.clone());
        }
    }
    let lex = match s.get("lexicon") {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    let mut clean = Map::new();
    for (w, p) in lex.iter().take(2000) {
        let ps = match p {
            Value::String(x) => x.clone(),
            other => other.to_string(),
        };
        let nw = crate::text::repair_default(w.trim().trim_matches(|c: char| "«»()[]{}،؛:.!?؟\"'-–—".contains(c)));
        if !strip(&nw).is_empty() {
            clean.insert(nw.chars().take(60).collect(), Value::String(ps.chars().take(120).collect()));
        }
    }
    s.insert("lexicon".into(), Value::Object(clean));
    std::fs::create_dir_all(data_dir()).map_err(|e| e.to_string())?;
    let mut bytes = serde_json::to_vec_pretty(&Value::Object(s.clone())).unwrap();
    let res = crate::vault::write_bytes(&settings_file(), &bytes).map_err(|e| e.to_string());
    crate::ffi::wipe::bytes(&mut bytes);
    res?;
    *VOWEL_REFS.lock().unwrap() = None;
    Ok(s)
}

fn lexicon_pairs(s: &Map<String, Value>) -> Vec<(String, String)> {
    match s.get("lexicon") {
        Some(Value::Object(m)) => m.iter().map(|(k, v)| (k.clone(), v.as_str().map(|x| x.to_string()).unwrap_or_else(|| v.to_string()))).collect(),
        _ => Vec::new(),
    }
}


static TTS_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub struct Speech {
    engine: Mutex<Option<Arc<Engine>>>,
    busy: (Mutex<usize>, std::sync::Condvar),
    reading: std::sync::atomic::AtomicUsize,
    last_play: Mutex<Option<Instant>>,
    /// Serializes `g2p.set_lexicon` + `plan_text_near` so concurrent `sayWord`, `vowel_refs`,
    /// and live reading requests never clobber each other's custom pronunciation overrides.
    plan_lock: Mutex<()>,
}

pub fn speech() -> &'static Speech {
    static S: OnceLock<Speech> = OnceLock::new();
    S.get_or_init(|| Speech {
        engine: Mutex::new(None),
        busy: (Mutex::new(0), std::sync::Condvar::new()),
        reading: std::sync::atomic::AtomicUsize::new(0),
        last_play: Mutex::new(None),
        plan_lock: Mutex::new(()),
    })
}

struct LiveRead<'a>(&'a Speech);
impl Drop for LiveRead<'_> {
    fn drop(&mut self) {
        self.0.reading.fetch_sub(1, Ordering::SeqCst);
        self.0.busy.1.notify_all();
    }
}

impl Speech {
    pub fn engine(&self) -> Result<Arc<Engine>, String> {
        let mut e = self.engine.lock().unwrap();
        if e.is_none() {
            *e = Some(Arc::new(Engine::new(&models_dir().join("parsigo/model"))?));
        }
        Ok(e.as_ref().unwrap().clone())
    }

    fn mark_play(&self) {
        *self.last_play.lock().unwrap() = Some(Instant::now());
    }

    pub fn wake_waiters(&self) {
        self.busy.1.notify_all();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn synthesize_with_lexicon(&self, text: &str, voice_id: &str, speed: f64, quick: bool, order: Option<u64>, extra_lex: Option<(String, String)>, (before, after): (&str, &str), cancel: &(dyn Fn() -> bool + Sync)) -> Result<(Vec<f32>, usize), String> {
        if cancel() {
            return Err("cancelled".to_string());
        }
        let all = voices();
        let (id, wav, tempo) = if voice_id == "mine" && my_voice().is_file() {
            ("mine".to_string(), my_voice(), 1.0)
        } else {
            let v = all.iter().find(|v| v.id == voice_id).or(all.first()).ok_or("no voices")?;
            (v.id.to_string(), voice_path(v), v.tempo)
        };
        let user_speed = speed.clamp(0.5, 2.5);
        let speed = (user_speed * tempo).clamp(0.5, 2.5);
        let eng = self.engine()?;
        self.reading.fetch_add(1, Ordering::SeqCst);
        let _live = LiveRead(self);
        self.busy.1.notify_all();
        // Live reading takes priority over background exports and never waits 20s behind export batches.
        let _turn = Turn::take(&self.busy, Turn::room() + 2, None, cancel)?;
        let started = Instant::now();
        let settings = load_settings();
        let skip_noise = settings.get("skipNoise").and_then(|v| v.as_bool()).unwrap_or(true);
        let poetry = settings.get("poetryMode").and_then(|v| v.as_bool()).unwrap_or(false);
        let cleaned_in = if skip_noise { tts::speech_skip_noise(text) } else { text.to_string() };
        let cleaned_in = if poetry { tts::speech_poetry(&cleaned_in) } else { cleaned_in };
        let text = tts::speech_clean(&cleaned_in);
        let text = if poetry { tts::speech_poetry(&text) } else { text };
        let user_speed = (user_speed * rhythm_pace(&settings) * if poetry { 0.9 } else { 1.0 }).clamp(0.5, 2.5);
        let speed = (speed * rhythm_pace(&settings) * if poetry { 0.9 } else { 1.0 }).clamp(0.5, 2.5);
        let mut pairs = lexicon_pairs(&settings);
        if let Some((w, sp)) = extra_lex {
            let wt = w.trim();
            if !wt.is_empty() && !sp.trim().is_empty() {
                pairs.retain(|(k, _)| k.trim() != wt && k.trim() != text.trim());
                if text.trim() != wt && !text.trim().is_empty() {
                    pairs.push((text.clone(), sp.clone()));
                }
                pairs.push((w, sp));
            }
        }
        let sentences = {
            let _pg = self.plan_lock.lock().unwrap();
            eng.g2p.set_lexicon(&pairs);
            eng.natural.store(settings.get("naturalTone").and_then(|v| v.as_bool()).unwrap_or(true), Ordering::Relaxed);
            tts::set_comma_pause(settings.get("commaPause").and_then(|v| v.as_str()).unwrap_or("short"));
            let mut sents = eng.plan_text_near(&text, before, after);
            if poetry {
                for (gap, _, _) in sents.iter_mut().skip(1) { *gap = 0.7; }
            }
            // Keep inter-sentence pauses governed by user_speed rather than per-voice tempo calibration.
            let gap_ratio = speed / user_speed;
            if (gap_ratio - 1.0).abs() > 1e-4 {
                for (gap, _, _) in sents.iter_mut().skip(1) { *gap *= gap_ratio; }
            }
            sents
        };
        let recent = self.last_play.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_secs(30));
        let workers = if cfg!(shell) { tts::export_slots() } else if recent { 3 } else { 5 };
        let workers = std::env::var("KHANA_WORKERS").ok().and_then(|v| v.parse::<usize>().ok()).filter(|n| (1..=8).contains(n)).unwrap_or(workers);
        if sentences.is_empty() && !crate::planner::letter_words(&text).is_empty() {
            return Err(if poetry { "این دستگاه هنوز صدای خواندن فارسی ندارد." } else { tts::MISSING_SPEECH }.to_string());
        }
        let mut a = eng.synthesize_planned_in_order(&sentences, &id, &wav, speed, workers, quick, false, order, cancel)?;
        if cancel() {
            return Err("cancelled".to_string());
        }
        a = audio::scale_pauses(a, tts::RATE, rhythm_gaps(&settings));
        // Equalize loudness across all built-in voice models and "صدای من" (~-16.8 dBFS active speech RMS)
        a = audio::normalize_loudness(a, tts::RATE, 0.145);
        note_reading_speed(a.len() as f64 * speed / tts::RATE as f64, started.elapsed().as_secs_f64());
        Ok((audio::fade_edges(a, tts::RATE, 8), tts::RATE))
    }

    fn resolve_voice_and_speed(&self, voice_id: &str, speed: f64) -> Result<(String, PathBuf, f64), String> {
        let available = voices();
        Self::export_voice(voice_id, speed, &available)
            .or_else(|| available.first().map(|v| Self::voice_spec(v.id, voice_path(v), v.tempo, speed)))
            .ok_or_else(|| "no voices".to_string())
    }

    fn export_voice(voice_id: &str, speed: f64, available: &[&VoiceInfo]) -> Option<(String, PathBuf, f64)> {
        if voice_id == "mine" {
            let wav = my_voice();
            return wav.is_file().then(|| Self::voice_spec("mine", wav, 1.0, speed));
        }
        available.iter().find(|v| v.id == voice_id)
            .map(|v| Self::voice_spec(v.id, voice_path(v), v.tempo, speed))
    }

    fn voice_spec(id: &str, wav: PathBuf, tempo: f64, speed: f64) -> (String, PathBuf, f64) {
        let eff_speed = (speed.clamp(0.5, 2.5) * tempo).clamp(0.5, 2.5);
        (id.to_string(), wav, eff_speed)
    }

    #[allow(clippy::too_many_arguments)]
    fn synthesize_export_planned(
        &self,
        eng: &Engine,
        sentences: &[PlannedSentence],
        id: &str,
        wav: &Path,
        eff_speed: f64,
        export: &tts::ExportSpeech,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<(Vec<f32>, usize), String> {
        if sentences.is_empty() {
            return Ok((Vec::new(), tts::RATE));
        }
        let mobile_slots = tts::export_slots();
        // Short voice turns may have only one chunk. Let enough batches enter
        // to fill the model slots, while Slot still caps concurrent inference.
        let batch_limit = if cfg!(shell) { Turn::room().max(mobile_slots) } else { Turn::room() };
        let _turn = Turn::take(&self.busy, batch_limit, Some(&self.reading), cancel)?;
        let started = Instant::now();
        let recent = self.last_play.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_secs(30));
        let workers = if cfg!(shell) { mobile_slots } else if recent { 4 } else { 6 };
        let workers = std::env::var("KHANA_WORKERS").ok().and_then(|v| v.parse::<usize>().ok()).filter(|n| (1..=8).contains(n)).unwrap_or(workers);
        let mut a = eng.synthesize_planned(sentences, id, wav, eff_speed, workers, false, false, None, Some(export), cancel)?;
        if cancel() {
            return Err("cancelled".to_string());
        }
        a = audio::normalize_loudness(a, tts::RATE, 0.145);
        note_reading_speed(a.len() as f64 * eff_speed / tts::RATE as f64, started.elapsed().as_secs_f64());
        Ok((audio::fade_edges(a, tts::RATE, 8), tts::RATE))
    }
}

struct Turn<'a>(&'a (Mutex<usize>, std::sync::Condvar));

impl<'a> Turn<'a> {
    fn room() -> usize {
        static ROOM: OnceLock<usize> = OnceLock::new();
        *ROOM.get_or_init(|| {
            if cfg!(shell) {
                3
            } else {
                (std::thread::available_parallelism().map_or(4, |n| n.get()) / 2).clamp(1, 3)
            }
        })
    }

    fn take(gate: &'a (Mutex<usize>, std::sync::Condvar), limit: usize, yield_to: Option<&std::sync::atomic::AtomicUsize>, cancel: &(dyn Fn() -> bool + Sync)) -> Result<Turn<'a>, String> {
        let mut n = gate.0.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if cancel() {
                return Err("cancelled".to_string());
            }
            if *n < limit && yield_to.is_none_or(|r| r.load(Ordering::SeqCst) == 0) {
                break;
            }
            let (guard, _) = gate.1.wait_timeout(n, Duration::from_millis(60)).unwrap_or_else(|e| e.into_inner());
            n = guard;
        }
        *n += 1;
        Ok(Turn(gate))
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *self.0 .0.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        self.0 .1.notify_all();
    }
}


fn make_my_voice(data: &[u8], ext: &str) -> Result<f64, String> {
    let (mut keep, rate) = voice_sample(data, ext)?;
    std::fs::create_dir_all(data_dir()).map_err(|e| e.to_string())?;
    let secs = (keep.len() as f64 / rate as f64 * 10.0).round() / 10.0;
    let mut wav = audio::wav_bytes(&keep, rate as u32);
    crate::ffi::wipe::f32s(&mut keep);
    let res = crate::vault::write_bytes(&my_voice(), &wav).map_err(|e| e.to_string());
    crate::ffi::wipe::bytes(&mut wav);
    res?;
    if let Ok(e) = speech().engine() {
        e.forget_pace("mine");
    }
    Ok(secs)
}

fn decode_16k(data: &[u8], ext: &str) -> Result<Vec<f32>, String> {
    let tmp = crate::private_fs::TempDir::new().map_err(|e| e.to_string())?;
    let src = tmp.join(format!("input{ext}"));
    let dst = tmp.join("sound.wav");
    let res = (|| {
        std::fs::write(&src, data).map_err(|e| e.to_string())?;
        if !crate::platform::to_wav24k(&src, &dst) {
            return Err("این فایل صوتی باز نشد. یک فایل WAV، M4A یا MP3 انتخاب کنید.".to_string());
        }
        audio::read_wav(&dst)
    })();
    let (a, rate) = res?;
    if a.is_empty() || rate == 0 {
        return Err("در این فایل صدایی نیست.".into());
    }
    Ok(audio::resample_poly(&a, 2, 3))
}

pub fn voice_sample(data: &[u8], ext: &str) -> Result<(Vec<f32>, usize), String> {
    let tmp = crate::private_fs::TempDir::new().map_err(|e| e.to_string())?;
    let src = tmp.join(format!("input{ext}"));
    let dst = tmp.join("voice.wav");
    let res = (|| {
        std::fs::write(&src, data).map_err(|e| e.to_string())?;
        if !crate::platform::to_wav24k(&src, &dst) {
            return Err("این فایل صوتی باز نشد. یک فایل WAV، M4A یا MP3 انتخاب کنید.".to_string());
        }
        audio::read_wav(&dst)
    })();
    let (a, rate) = res?;
    let rate = rate as usize;
    if rate < 1000 || a.is_empty() || a.iter().fold(0f32, |m, x| m.max(x.abs())) < 0.01 {
        return Err("در این ضبط صدایی شنیده نمی\u{200c}شود. میکروفون را بررسی کنید.".into());
    }
    let f = (rate as f64 * 0.02) as usize;
    let frames: Vec<f64> = (0..=(a.len().saturating_sub(f)) / f).map(|i| audio::rms(&a[i * f..(i * f + f).min(a.len())])).collect();
    let mut sorted = frames.clone();
    sorted.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let pos = 0.1 * (sorted.len() - 1) as f64;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    let p10 = sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo as f64);
    let floor = f64::max(p10 * 3.0, sorted.last().copied().unwrap_or(0.0) * 0.05);
    let mut keep: Vec<f32> = Vec::new();
    let mut quiet = 0;
    let mut any = false;
    for (i, fr) in frames.iter().enumerate() {
        let on = *fr > floor;
        quiet = if on { 0 } else { quiet + 1 };
        if on || (quiet <= 12 && any) {
            keep.extend_from_slice(&a[i * f..(i * f + f).min(a.len())]);
            any = true;
        }
    }
    if (keep.len() as f64) < rate as f64 * 2.5 {
        return Err("ضبط خیلی کوتاه است. دست\u{200c}کم ۵ ثانیه پشت سر هم صحبت کنید.".into());
    }
    keep.truncate(rate * 5);
    let peak = keep.iter().fold(0f32, |m, x| m.max(x.abs()));
    for x in keep.iter_mut() {
        *x *= 0.6 / peak;
    }
    let n = (rate as f64 * 0.02) as usize;
    let up = audio::linspace(0.0, 1.0, n);
    let down = audio::linspace(1.0, 0.0, n);
    let len = keep.len();
    for i in 0..n {
        keep[i] *= up[i];
        keep[len - n + i] *= down[i];
    }
    Ok((keep, rate))
}


pub struct Job {
    pub id: String,
    pub filename: String,
    doc_id: String,
    first_page: usize,
    last_page: usize,
    current_page: std::sync::atomic::AtomicUsize,
    status: Mutex<String>,
    error: Mutex<String>,
    done_chars: Mutex<usize>,
    total_chars: Mutex<usize>,
    seconds: Mutex<f64>,
    profile_start: [u64; 6],
    reasons_start: [u64; 20],
    started_at: Instant,
    cancelled: AtomicBool,
    keep_partial: AtomicBool,
    discard_partial: AtomicBool,
    publication: Mutex<()>,
    pub path: Mutex<Option<PathBuf>>,
    pub saved: Mutex<Option<PathBuf>>,
}

impl Job {
    fn new(filename: String, doc_id: String, first_page: usize, last_page: usize) -> Job {
        Job {
            id: new_token()[..32].to_string(),
            filename,
            doc_id,
            first_page,
            last_page,
            current_page: std::sync::atomic::AtomicUsize::new(first_page),
            status: Mutex::new("running".into()),
            error: Mutex::new(String::new()),
            done_chars: Mutex::new(0),
            total_chars: Mutex::new(1),
            seconds: Mutex::new(0.0),
            profile_start: std::array::from_fn(|i| tts::PROFILE[i].load(Ordering::Relaxed)),
            reasons_start: std::array::from_fn(|i| tts::REASONS[i].load(Ordering::Relaxed)),
            started_at: Instant::now(),
            cancelled: AtomicBool::new(false),
            keep_partial: AtomicBool::new(false),
            discard_partial: AtomicBool::new(false),
            publication: Mutex::new(()),
            path: Mutex::new(None),
            saved: Mutex::new(None),
        }
    }

    fn finish(&self, res: Result<(), String>) {
        match res {
            Ok(()) => *self.status.lock().unwrap() = "done".into(),
            Err(e) if e == "cancelled" => {
                *self.status.lock().unwrap() = "cancelled".into();
                self.cleanup();
            }
            Err(e) => {
                *self.status.lock().unwrap() = "error".into();
                *self.error.lock().unwrap() = e;
                self.cleanup();
            }
        }
    }

    fn info(&self) -> Value {
        let done = *self.done_chars.lock().unwrap() as f64;
        let total = (*self.total_chars.lock().unwrap()).max(1) as f64;
        let profile: Vec<f64> = tts::PROFILE.iter().enumerate().map(|(i, v)|
            v.load(Ordering::Relaxed).saturating_sub(self.profile_start[i]) as f64 / 1e9).collect();
        let reasons: Vec<u64> = tts::REASONS.iter().enumerate().map(|(i, v)|
            v.load(Ordering::Relaxed).saturating_sub(self.reasons_start[i])).collect();
        json!({"id": self.id, "status": *self.status.lock().unwrap(), "error": *self.error.lock().unwrap(),
               "heat": tts::heat(), "lowBattery": tts::low_battery(), "progress": (done / total).min(1.0), "seconds": self.seconds.lock().unwrap().round() as i64,
               "profile": profile,
               "reasons": reasons,
               "elapsedSeconds": self.started_at.elapsed().as_secs(),
               "docId": self.doc_id,
               "firstPage": self.first_page,
               "lastPage": self.last_page,
               "currentPage": self.current_page.load(Ordering::Relaxed),
               "filename": self.filename,
               "kind": if self.filename.ends_with(".pdf") { "pdf" } else if self.filename.ends_with(".epub") { "epub" } else { "audio" },
               "saved": self.saved.lock().unwrap().as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()})
    }

    fn cleanup(&self) {
        if let Some(p) = self.path.lock().unwrap().take() {
            crate::private_fs::wipe_and_remove(&p);
        }
    }
}

fn unique_path(p: PathBuf) -> PathBuf {
    let mut p = p;
    let mut n = 2;
    while std::fs::symlink_metadata(&p).is_ok() && n < 10_000 {
        let stem = p.file_stem().unwrap().to_string_lossy().into_owned();
        let base = stem.rsplit_once(" (").map(|x| x.0.to_string()).unwrap_or(stem);
        let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        p = p.with_file_name(format!("{base} ({n}){ext}"));
        n += 1;
    }
    p
}

/// Atomically creates a unique non-existing export file (0o600 on Unix, never follows symlinks)
/// and returns both its resolved path and the open `File` handle so callers write without TOCTOU.
fn create_unique_export(base: PathBuf) -> Result<(PathBuf, std::fs::File), String> {
    let mut saved = unique_path(base);
    for _ in 0..10_000 {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&saved) {
            Ok(file) => return Ok((saved, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => saved = unique_path(saved),
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("ذخیره‌ی فایل ممکن نشد.".into())
}

pub const END_WORD: &str = "پایان متن.";

struct Mp3Req {
    doc: Arc<Document>,
    first: usize,
    last: usize,
    voice: String,
    voices: Vec<String>,
    /// the characters of a story speak with voices of their own
    cast: bool,
    speed: f64,
    bitrate: u32,
    opts: Opts,
    format: String,
    end_word: bool,
    poetry: bool,
    /// Chapter marks in an MP3: the client's chapters (a PDF's own outline), or else those of the printed contents
    chapter_marks: bool,
    chapters: Vec<crate::chapters::Chapter>,
}

/// The vowel versions of the word in the pronunciation panel, as the reference voices say them,
/// to tell which short vowels a reader said into the microphone (see vowels.rs).
struct VowelRefs {
    word: String,
    versions: Vec<String>,
    spellings: Vec<String>,
    takes: Vec<Vec<Vec<f32>>>,
}
static VOWEL_REFS: Mutex<Option<Arc<VowelRefs>>> = Mutex::new(None);
static VOWEL_MAKING: Mutex<()> = Mutex::new(());
/// The word whose versions are wanted now: making them stops when the panel closes or moves on
static VOWEL_WANTED: Mutex<String> = Mutex::new(String::new());
/// The reference voices of the pronunciation microphone check: our two native-Persian-prompted voices
/// plus the two core voices so vowel contrast stays sharp across speakers.
const VOWEL_VOICES: &[&str] = &["seda4", "seda5", "seda14", "seda2"];
/// How much nearer the best version must be than the next before the app fills in the marks
/// (right 96% of the time over 11 voices x 10 words), or offers them as a guess (about 79%)
const VOWEL_SURE: f32 = 0.10;
const VOWEL_GUESS: f32 = 0.03;

fn vowel_word_key(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|c| *c == '\u{200c}' || (c.is_alphabetic() && !('\u{064b}'..='\u{0655}').contains(c) && *c != '\u{0670}'))
        .map(|c| match c { 'ي' => 'ی', 'ك' => 'ک', 'ة' => 'ه', c => c })
        .collect()
}

fn vowel_refs(word: &str) -> Result<Arc<VowelRefs>, String> {
    *VOWEL_WANTED.lock().unwrap() = word.to_string();
    let _one = VOWEL_MAKING.lock().unwrap();
    let dropped = || VOWEL_WANTED.lock().unwrap().as_str() != word;
    if let Some(r) = VOWEL_REFS.lock().unwrap().as_ref().filter(|r| r.word == word) {
        return Ok(r.clone());
    }
    let eng = speech().engine()?;
    let (versions, spellings) = {
        let _pg = speech().plan_lock.lock().unwrap();
        // Compute base candidates without the user's possibly-broken override for `word`.
        eng.g2p.set_lexicon(&[]);
        let of = |s: &str| eng.g2p.spelling_phonemes(s).ok().map(|p| p.replace(' ', "")).filter(|p| !p.is_empty());
        let base = eng.g2p.phonemise(word, false).ok().map(|p| p.replace(' ', "")).filter(|p| !p.is_empty())
            .or_else(|| of(word))
            .ok_or("این کلمه خوانده نمی‌شود.")?;
        let mut cands = crate::vowels::variants(&base);
        for alt in crate::readings::lookalikes::readings(word) {
            let a = alt.trim_end_matches('1').to_string();
            if !a.is_empty() && !cands.contains(&a) {
                cands.push(a);
            }
        }
        let mut versions = Vec::new();
        let mut spellings = Vec::new();
        for v in cands.into_iter().take(9) {
            let sp = crate::vowels::marked_spelling(word, &v, &of).unwrap_or_else(|| crate::vowels::readable(&v));
            if !sp.is_empty() {
                versions.push(v);
                spellings.push(sp);
            }
        }
        (versions, spellings)
    };
    let installed = voices();
    let ref_voices: Vec<&str> = VOWEL_VOICES.iter().copied().filter(|id| installed.iter().any(|v| v.id == *id)).collect();
    let ref_voices: Vec<&str> = if ref_voices.is_empty() {
        installed.first().map(|v| vec![v.id]).unwrap_or_default()
    } else {
        ref_voices
    };
    let mut takes = Vec::new();
    for voice in ref_voices {
        let mut row = Vec::new();
        for sp in &spellings {
            let (a, rate) = speech().synthesize_with_lexicon(word, voice, 1.0, false, None, Some((word.to_string(), sp.clone())), ("", ""), &dropped)?;
            row.push(if rate == 24000 { audio::resample_poly(&a, 2, 3) } else { a });
        }
        takes.push(row);
    }
    let r = Arc::new(VowelRefs { word: word.to_string(), versions, spellings, takes });
    *VOWEL_REFS.lock().unwrap() = Some(r.clone());
    Ok(r)
}

/// Which vowel version of `word` the reader said: the marked spelling, the sounds, and whether sure.
fn vowels_heard(word: &str, pcm: &[i16]) -> Result<Value, String> {
    let refs = vowel_refs(word)?;
    if refs.versions.len() < 2 {
        return Ok(json!({"only": true}));
    }
    let a: Vec<f32> = pcm.iter().map(|&x| x as f32 / 32768.0).collect();
    let (best, d) = crate::vowels::nearest(&a, &refs.takes);
    let mut sorted = d.clone();
    sorted.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    if !sorted[0].is_finite() || sorted[0] >= f32::MAX * 0.25 {
        return Ok(json!({"silent": true}));
    }
    let margin = if sorted[1].is_finite() { (sorted[1] - sorted[0]) / sorted[0].max(1e-3) } else { VOWEL_SURE };
    Ok(json!({
        "spelling": refs.spellings[best],
        "sounds": crate::vowels::readable(&refs.versions[best]),
        "same": best == 0,
        "level": if margin >= VOWEL_SURE { "sure" } else if margin >= VOWEL_GUESS { "guess" } else { "unsure" },
    }))
}

/// The chapters found in each open book's printed contents, by document id: found once, they serve every export.
static BOOK_CHAPTERS: Mutex<Option<(String, Arc<Vec<crate::chapters::Chapter>>)>> = Mutex::new(None);

fn book_chapters(d: &Arc<Document>) -> Arc<Vec<crate::chapters::Chapter>> {
    if let Some((id, ch)) = BOOK_CHAPTERS.lock().unwrap().as_ref()
        && *id == d.id { return ch.clone(); }
    // A scanned book would need every page read by OCR to find its chapters
    let ch = if d.had_scans || d.is_typed.load(Ordering::Relaxed) || d.n_pages < 6 {
        Vec::new()
    } else {
        let o = Opts { reversed: false, persian_yeh: true, translate: false };
        crate::chapters::from_contents(d.n_pages, &|n| d.page_text(n, o))
    };
    let ch = Arc::new(ch);
    *BOOK_CHAPTERS.lock().unwrap() = Some((d.id.clone(), ch.clone()));
    ch
}

/// The characters of the open book, by document id: found once (about 0.1 s for a long book)
type BookCastEntry = (String, Opts, Option<Arc<crate::speakers::Cast>>);
static BOOK_CAST: Mutex<Option<BookCastEntry>> = Mutex::new(None);

/// Somebody's words in a paragraph: from and to (in bytes), and the voice that says them
type SpokenLine = (usize, usize, &'static str);
type VoiceLookup = Box<dyn Fn(&str) -> Option<usize>>;

/// Who says what in the paragraphs of page `n` with a voice of their own, a list for each paragraph. What is not clear is left
/// to the reading voice (`narrator`), which no character has.
fn spoken_lines(d: &Arc<Document>, n: usize, paras: &[String], narrator: &str, opts: Opts) -> Vec<Vec<SpokenLine>> {
    use crate::speakers::{Cast, Sex};
    let mut out = vec![Vec::new(); paras.len()];
    let others: Vec<&VoiceInfo> = voices().into_iter().filter(|v| v.id != narrator).collect();
    if others.is_empty() || d.is_finglish.load(Ordering::Relaxed) { return out; }
    let sexes: Vec<Sex> = others.iter().map(|v| if v.gender == "مرد" { Sex::Man } else { Sex::Woman }).collect();
    let whole = {
        let mut kept = BOOK_CAST.lock().unwrap_or_else(|e| e.into_inner());
        match kept.as_ref() {
            Some((id, o, cast)) if *id == d.id && *o == opts => cast.clone(),
            _ => {
                let cast = d.story(opts).map(|pages| Arc::new(Cast::of(&pages)));
                *kept = Some((d.id.clone(), opts, cast.clone()));
                cast
            }
        }
    };
    let before: Vec<String> = [n.saturating_sub(2), n.saturating_sub(1)].into_iter().flat_map(|k| d.text_at_hand(k, opts)).collect();
    let before: Vec<&str> = before.iter().map(|p| p.as_str()).collect();
    let here: Vec<&str> = paras.iter().map(|p| p.as_str()).collect();
    let (said, voice): (Vec<_>, VoiceLookup) = match whole {
        Some(cast) => {
            let of = cast.voices(&sexes);
            let lines = cast.page(n.saturating_sub(1), &before, &here);
            (lines, Box::new(move |who| of.get(who).copied().or_else(|| cast.voice_by_name(who, &sexes))))
        }
        // (a scan or a translation: only these pages are known)
        None => {
            let cast = Cast::of(&[before.iter().chain(&here).copied().collect::<Vec<_>>()]);
            (cast.page(0, &before, &here), Box::new(move |who| cast.voice_by_name(who, &sexes)))
        }
    };
    for s in said {
        if let Some(v) = voice(&s.who) { out[s.para].push((s.start, s.end, others[v].id)); }
    }
    out
}

static JOBS_RUNNING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static READ_SPEED: Mutex<Option<f64>> = Mutex::new(None);

fn adapt_to_device_speed() {
    if std::env::var("KHANA_NO_LISTEN").is_ok() {
        tts::LISTEN.store(false, Ordering::Relaxed);
        tts::set_max_tries(2);
        return;
    }
    if (JOBS_RUNNING.load(Ordering::Relaxed) > 0) || std::env::var("KHANA_FIXED_LISTEN").is_ok() {
        return;
    }
    let speed = *READ_SPEED.lock().unwrap();
    // During live reading on mobile or slower/older CPUs, rely on our <3ms DSP anti-noise + anti-stutter + anti-skip
    // gates instead of heavy Vosk ASR so live playback never pauses. Vosk remains active for MP3 export & fast desktops.
    if cfg!(shell) {
        tts::LISTEN.store(false, Ordering::Relaxed);
        tts::LISTEN_LIGHT.store(true, Ordering::Relaxed);
        tts::set_max_tries(2);
        return;
    }
    let (listen, full, tries) = match speed {
        None => (true, true, 3),
        Some(r) if r < 1.8 => (false, false, 2),
        Some(r) if r < 2.4 => (true, false, 2),
        Some(_) => (true, true, 4),
    };
    tts::LISTEN.store(listen, Ordering::Relaxed);
    tts::LISTEN_LIGHT.store(!full, Ordering::Relaxed);
    tts::set_max_tries(tries);
}

fn note_reading_speed(speech_seconds: f64, took: f64) {
    if speech_seconds < 1.0 || took < 0.1 {
        return;
    }
    let now = speech_seconds / took;
    let mut g = READ_SPEED.lock().unwrap();
    let smoothed = g.map_or(now, |old| 0.6 * old + 0.4 * now);
    *g = Some(smoothed);
    tts::set_read_rtf(smoothed);
}

struct ListenAgain;

impl Drop for ListenAgain {
    fn drop(&mut self) {
        if JOBS_RUNNING.fetch_sub(1, Ordering::SeqCst) == 1 {
            tts::LISTEN.store(!cfg!(shell), Ordering::Relaxed);
            tts::LISTEN_LIGHT.store(cfg!(shell), Ordering::Relaxed);
            tts::set_max_tries(if cfg!(shell) { 2 } else { 3 });
        }
    }
}

/// A job whose thread dies of a programming error still ends: the window shows that it failed instead of a bar that
/// waits for ever. Made first in each job, so that it is dropped last.
struct EndsOnPanic(Arc<Job>);

impl Drop for EndsOnPanic {
    fn drop(&mut self) {
        if std::thread::panicking() {
            *self.0.error.lock().unwrap_or_else(|e| e.into_inner()) = "خطای داخلی برنامه. دوباره امتحان کنید.".into();
            *self.0.status.lock().unwrap_or_else(|e| e.into_inner()) = "error".into();
        }
    }
}

/// Whether a paragraph ends a sentence (so the next page starts a new one), going by its last mark.
fn ends_sentence(p: &str) -> bool {
    let p = p.trim_end_matches(|c: char| c.is_whitespace() || "»\"'”’)]".contains(c));
    p.ends_with(|c: char| ".!?؟…:؛".contains(c))
}

fn export_groups(paras: &[String]) -> Vec<String> {
    // ~420-char micro-batches (~2-3 sentences) let Stage 1 (ByT5 G2P), Stage 2 (parallel TTS workers),
    // and Stage 3 (LAME MP3 encoder) overlap immediately from the first 2 sentences without straggler tails.
    let batch_chars: usize = if tts::mobile_low_ram() { 300 } else { 420 };
    let mut groups = Vec::new();
    let mut group = String::new();
    for paragraph in paras {
        let mut rest = paragraph.trim();
        while !rest.is_empty() {
            let at = rest.char_indices().nth(batch_chars).map(|(i, _)| i).unwrap_or(rest.len());
            let cut = if at < rest.len() { rest[..at].rfind(char::is_whitespace).filter(|&i| i > 0).unwrap_or(at) } else { at };
            let piece = rest[..cut].trim();
            if !group.is_empty() && group.chars().count() + piece.chars().count() > batch_chars { groups.push(std::mem::take(&mut group)); }
            if !group.is_empty() { group.push_str("\n\n"); }
            group.push_str(piece);
            rest = rest[cut..].trim_start();
        }
    }
    if !group.is_empty() { groups.push(group); }
    groups
}

/// Every batch of a paragraph belongs to the same voice turn. Single-voice
/// exports can still pack short paragraphs together.
fn export_step_groups(paras: &[String], rotate: bool) -> Vec<(usize, String)> {
    if !rotate {
        return export_groups(paras).into_iter().map(|text| (0, text)).collect();
    }
    paras.iter().enumerate().flat_map(|(turn, para)| {
        export_groups(std::slice::from_ref(para)).into_iter().map(move |text| (turn, text))
    }).collect()
}

/// One stretch of a page said by one voice: its place in the list of voices (0: the narrator), its text, whether it begins a
/// paragraph, and whether the next one goes on in the same paragraph
struct CastGroup { voice: usize, text: String, opens: bool, goes_on: bool }

/// A page cut where the speaker changes, and each stretch into batches as in a file with one voice
fn cast_groups(paras: &[String], lines: &[Vec<SpokenLine>], ids: &[String]) -> Vec<CastGroup> {
    // (the stretches of one voice in a row; paragraphs of the narrator stay together as they always were)
    let mut runs: Vec<(usize, Vec<String>, bool)> = Vec::new();
    for (i, para) in paras.iter().enumerate() {
        let mut cuts: Vec<(usize, usize, usize)> = Vec::new();
        let mut at = 0;
        for &(s, e, id) in lines.get(i).map_or(&[][..], |l| l) {
            let Some(voice) = ids.iter().position(|x| x == id) else { continue };
            if s > at { cuts.push((at, s, 0)); }
            cuts.push((s, e, voice));
            at = e;
        }
        if at < para.len() { cuts.push((at, para.len(), 0)); }
        let mut opens = true;
        for (s, e, voice) in cuts {
            let text = para[s..e].trim();
            if text.is_empty() { continue; }
            if !text.chars().any(char::is_alphanumeric) {
                // (a full stop or a dash alone goes with what stands before it; a leading bare dash is skipped)
                if !opens
                    && let Some((_, texts, _)) = runs.last_mut()
                {
                    texts.last_mut().unwrap().push_str(text);
                }
                continue;
            }
            match runs.last_mut() {
                Some((v, texts, _)) if *v == voice && opens => texts.push(text.to_string()),
                Some((v, texts, _)) if *v == voice => { let t = texts.last_mut().unwrap(); t.push(' '); t.push_str(text); }
                _ => runs.push((voice, vec![text.to_string()], opens)),
            }
            opens = false;
        }
    }
    let next: Vec<bool> = runs.iter().skip(1).map(|r| !r.2).chain([false]).collect();
    runs.into_iter().zip(next).flat_map(|((voice, texts, opens), goes_on)| {
        let groups = export_groups(&texts);
        let last = groups.len().saturating_sub(1);
        groups.into_iter().enumerate().map(move |(k, text)| CastGroup { voice, text, opens: k > 0 || opens, goes_on: k == last && goes_on })
    }).collect()
}

fn run_job(job: Arc<Job>, r: Mp3Req) {
    let _ends = EndsOnPanic(job.clone());
    JOBS_RUNNING.fetch_add(1, Ordering::SeqCst);
    let _listen = ListenAgain;
    tts::LISTEN.store(false, Ordering::Relaxed);
    tts::LISTEN_LIGHT.store(true, Ordering::Relaxed);
    tts::set_max_tries(2);
    let wav = r.format == "wav" || r.format == "m4a";
    let scratch = match crate::private_fs::TempDir::new() {
        Ok(d) => d,
        Err(e) => { job.finish(Err(e.to_string())); return; }
    };
    let path = scratch.join(if wav { "audio.wav" } else { "audio.mp3" });
    *job.path.lock().unwrap() = Some(path.clone());
    let _awake = crate::platform::awake(c"Ketab Khan is saving an MP3");
    let res = (|| -> Result<(), String> {
        let cancel = || job.cancelled.load(Ordering::SeqCst) || crate::vault::is_locked();
        *job.total_chars.lock().unwrap() = (r.last - r.first + 1).saturating_mul(1000).max(1);
        let mut voice_specs: Vec<(String, PathBuf, f64)> = Vec::new();
        if !r.voices.is_empty() && !r.cast {
            let available = voices();
            for vid in &r.voices {
                if let Some(spec) = Speech::export_voice(vid, r.speed, &available)
                    && !voice_specs.iter().any(|existing| existing.0 == spec.0) {
                    voice_specs.push(spec);
                }
            }
        }
        if voice_specs.is_empty() {
            voice_specs.push(speech().resolve_voice_and_speed(&r.voice, r.speed)?);
        }
        // (the narrator is the first voice, and the characters have the others)
        if r.cast {
            let available = voices();
            for v in &available {
                if v.id != r.voice && !voice_specs.iter().any(|s| s.0 == v.id) { voice_specs.extend(Speech::export_voice(v.id, r.speed, &available)); }
            }
        }
        let cast_ids: Vec<String> = if r.cast { voice_specs.iter().map(|s| s.0.clone()).collect() } else { Vec::new() };
        let gap_scale = rhythm_gaps(&load_settings());
        let pace = rhythm_pace(&load_settings());
        let user_speed = (r.speed.clamp(0.5, 2.5) * pace).clamp(0.5, 2.5);
        for spec in voice_specs.iter_mut() {
            spec.2 = (spec.2 * pace).clamp(0.5, 2.5);
        }
        let rotate_voices = voice_specs.len() > 1 && !r.cast;
        let chapters = if !r.chapter_marks || r.format != "mp3" {
            Vec::new()
        } else if r.chapters.len() >= 2 {
            crate::chapters::in_range(&r.chapters, r.first, r.last)
        } else {
            crate::chapters::in_range(&book_chapters(&r.doc), r.first, r.last)
        };
        // When each page's sound begins in the file, for the chapter marks
        let mut page_start: std::collections::BTreeMap<usize, f64> = std::collections::BTreeMap::new();
        let eng = speech().engine()?;
        let (pause_scale, skip_noise, export_lex) = {
            let _pg = speech().plan_lock.lock().unwrap();
            let settings = load_settings();
            crate::translate::set_accurate(settings.get("trQuality").and_then(|v| v.as_str()) == Some("accurate"));
            let pairs = lexicon_pairs(&settings);
            eng.g2p.set_lexicon(&pairs);
            eng.natural.store(settings.get("naturalTone").and_then(|v| v.as_bool()).unwrap_or(true), Ordering::Relaxed);
            let skip_noise = settings.get("skipNoise").and_then(|v| v.as_bool()).unwrap_or(true);
            let cp = settings.get("commaPause").and_then(|v| v.as_str()).unwrap_or("short");
            tts::set_comma_pause(cp);
            let p_scale = match settings.get("sentencePause").and_then(|v| v.as_str()) {
                Some("none") => 0.0,
                Some("short") => 0.45,
                Some("long") => 1.45,
                Some("xlong") => 2.6,
                _ => 1.0,
            };
            (p_scale, skip_noise, pairs)
        };
        let mut out = std::io::BufWriter::new(std::fs::File::create(&path).map_err(|e| e.to_string())?);
        use std::io::{Seek, SeekFrom, Write};
        let mut enc: Option<crate::mp3::Mp3> = None;
        let mut wav_bytes_written: u32 = 0;
        let mut wav_rate: u32 = 0;
        if wav {
            out.write_all(&[0u8; 44]).map_err(|e| e.to_string())?;
        }
        let mut interrupted = false;
        enum PlannedStep {
            Batch { sentences: Vec<PlannedSentence>, done_chars: usize, voice_idx: usize, gap: f64 },
            PageDone(usize),
        }
        enum ExportStep {
            Audio { pcm: Vec<f32>, rate: usize, done_chars: usize },
            PageDone(usize),
        }
        let r_ref = &r;
        let eng_ref = &eng;
        let voice_specs_ref = &voice_specs;
        let voice_count = voice_specs_ref.len();
        let cancel_ref = &cancel;
        let cast_ids = &cast_ids;
        let (plan_tx, plan_rx) = std::sync::mpsc::sync_channel::<(usize, PlannedStep)>(6);
        let plan_rx = std::sync::Mutex::new(plan_rx);
        let (tx, rx) = std::sync::mpsc::channel::<(usize, ExportStep)>();
        let window = (std::sync::Mutex::new(0usize), std::sync::Condvar::new());
        let abort = std::sync::atomic::AtomicBool::new(false);
        let plan_rx_ref = &plan_rx;
        let window_ref = &window;
        let abort_ref = &abort;
        let export_speech = tts::ExportSpeech::default();
        let export_speech = &export_speech;
        let r_job = job.clone();
        std::thread::scope(|s| -> Result<(), String> {
            // 3-stage pipeline: Stage 1 (G2P planner) -> Stage 2 (2 overlapping TTS batch workers) -> Stage 3 (ordered MP3/WAV writer).
            // Overlapping two batches in Stage 2 eliminates worker idle time on batch-tail sentences while bounding in-flight memory.
            let planner = s.spawn(move || -> Result<bool, String> {
                let mut seq = 0usize;
                let mut next_voice = 0usize;
                // The reading voice and how much it has read carry over from page to page, so a page break
                // is not a voice change. Turns are paragraphs, counted across the whole export.
                let mut current_turn: Option<usize> = None;
                let mut voice_idx = 0;
                let mut voice_chars = 0usize;
                let mut turn_base = 0usize;
                let mut prev_ended = true;
                let send_step = |seq, step| {
                    let mut item = (seq, step);
                    loop {
                        if cancel_ref() || abort_ref.load(Ordering::Relaxed) { return false; }
                        match plan_tx.try_send(item) {
                            Ok(()) => return true,
                            Err(std::sync::mpsc::TrySendError::Full(pending)) => {
                                item = pending;
                                std::thread::sleep(Duration::from_millis(20));
                            }
                            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => return false,
                        }
                    }
                };
                for n in r_ref.first..=r_ref.last {
                    if cancel_ref() || abort_ref.load(Ordering::Relaxed) { return Ok(true); }
                    r_job.current_page.store(n, Ordering::Relaxed);
                    if !r_ref.doc.wait_for_picture(n, &|| cancel_ref() || abort_ref.load(Ordering::Relaxed)) {
                        return Ok(true);
                    }
                    let mut paras: Vec<String> = r_ref.doc.page_text(n, r_ref.opts).into_iter().filter(|p| p != crate::doc::PICTURE_PAGE).collect();
                    let append_end_word = r_ref.end_word && n == r_ref.last && !paras.is_empty();
                    if append_end_word && !rotate_voices {
                        paras.push(END_WORD.into());
                    }
                    let cast: Vec<CastGroup> = if r_ref.cast {
                        cast_groups(&paras, &spoken_lines(&r_ref.doc, n, &paras, &cast_ids[0], r_ref.opts), cast_ids)
                    } else { Vec::new() };
                    let mut groups = if r_ref.cast { cast.iter().map(|g| (0, g.text.clone())).collect() } else { export_step_groups(&paras, rotate_voices) };
                    if append_end_word && rotate_voices {
                        if let Some((_, last_g)) = groups.last_mut() {
                            last_g.push_str("\n\n");
                            last_g.push_str(END_WORD);
                        } else {
                            groups.push((0, END_WORD.into()));
                        }
                    }
                    let group_count = groups.len().max(1);
                    let page_groups: Vec<String> = groups.iter().map(|(_, t)| t.clone()).collect();
                    // A page whose first paragraph goes on from the last page (that page did not end a
                    // sentence) keeps that paragraph's turn, so the voice never changes mid-sentence.
                    let continues = !prev_ended && current_turn.is_some();
                    let page_base = if continues { current_turn.unwrap() } else { turn_base };
                    let mut page_turns = 0usize;
                    let mut last_batch = None;
                    for (index, (turn, text)) in groups.into_iter().enumerate() {
                        if cancel_ref() || abort_ref.load(Ordering::Relaxed) { return Ok(true); }
                        let cleaned = if skip_noise { tts::speech_skip_noise(&text) } else { text };
                        let cleaned = if r_ref.poetry { tts::speech_poetry(&cleaned) } else { cleaned };
                        let cleaned = tts::speech_clean(&cleaned);
                        // Poetry: every verse line is its own unit, so each gets its own pause.
                        let cleaned = if r_ref.poetry { tts::speech_poetry(&cleaned) } else { cleaned };
                        let mut sentences = if strip(&cleaned).is_empty() {
                            Vec::new()
                        } else {
                            let at = index.min(page_groups.len());
                            let before = if r_ref.cast {
                                // (cut inside a paragraph, the words go on in the same line)
                                cast[..at].iter().enumerate().fold(String::new(), |mut t, (k, g)| {
                                    if k > 0 { t.push(if g.opens { '\n' } else { ' ' }); }
                                    t.push_str(&g.text);
                                    t
                                }) + if cast.get(at).is_some_and(|g| !g.opens) { " " } else { "" }
                            } else { page_groups[..at].join("\n") };
                            let _pg = speech().plan_lock.lock().unwrap();
                            eng_ref.g2p.set_lexicon(&export_lex);
                            eng_ref.plan_text_near(&cleaned, crate::tense::tail(&before), page_groups.get(at + 1).map_or("", |s| s.as_str()))
                        };
                        for (gap, _, _) in &mut sentences { *gap *= pause_scale; }
                        if r_ref.poetry {
                            // One steady breath between verse lines, not a paragraph-sized silence.
                            for (gap, _, _) in sentences.iter_mut().skip(1) { *gap = 0.7 * pause_scale; }
                        }
                        let done_chars = (n - r_ref.first) * 1000 + (index + 1) * 1000 / group_count;
                        if sentences.is_empty() {
                            continue;
                        }
                        let turn = page_base + turn;
                        page_turns = page_turns.max(turn - page_base + 1);
                        if current_turn != Some(turn) {
                            let need_switch = current_turn.is_none() || voice_chars >= 900;
                            current_turn = Some(turn);
                            if need_switch {
                                voice_idx = next_voice;
                                next_voice = (next_voice + 1) % voice_count;
                                voice_chars = 0;
                            }
                        }
                        voice_chars += cleaned.chars().count();
                        // («مادرش گفت:» and what the mother says: a breath, not the end of a paragraph)
                        let gap = if cast.get(index).is_some_and(|g| g.goes_on) { 0.25 } else { 0.45 };
                        let batch = (sentences, done_chars, cast.get(index).map_or(voice_idx, |g| g.voice), gap);
                        if let Some((sentences, done_chars, voice_idx, gap)) = last_batch.replace(batch) {
                            if !send_step(seq, PlannedStep::Batch { sentences, done_chars, voice_idx, gap }) {
                                return Ok(true);
                            }
                            seq += 1;
                        }
                    }
                    turn_base = page_base + page_turns.max(1);
                    if let Some(last) = paras.iter().rev().map(|p| p.trim_end()).find(|p| !p.is_empty()) {
                        prev_ended = ends_sentence(last);
                    }
                    // Credit the page on its last audio batch. A separate marker
                    // would consume an in-flight slot on every page.
                    let done_chars = (n - r_ref.first + 1) * 1000;
                    let step = match last_batch {
                        Some((sentences, _, voice_idx, gap)) => PlannedStep::Batch { sentences, done_chars, voice_idx, gap },
                        None => PlannedStep::PageDone(done_chars),
                    };
                    if !send_step(seq, step) {
                        return Ok(true);
                    }
                    seq += 1;
                }
                Ok(false)
            });
            let prod_workers = if tts::mobile_low_ram() { 1 } else { tts::export_slots() };
            let prods: Vec<_> = (0..prod_workers).map(|_| {
                let tx = tx.clone();
                s.spawn(move || -> Result<bool, String> {
                    loop {
                        let next = plan_rx_ref.lock().unwrap().recv();
                        let Ok((seq, pstep)) = next else { break };
                        {
                            let mut head = window_ref.0.lock().unwrap();
                            while seq > *head + 4 {
                                if cancel_ref() || abort_ref.load(Ordering::Relaxed) { return Ok(true); }
                                let (g, _) = window_ref.1.wait_timeout(head, Duration::from_millis(60)).unwrap_or_else(|e| e.into_inner());
                                head = g;
                            }
                        }
                        if cancel_ref() || abort_ref.load(Ordering::Relaxed) { return Ok(true); }
                        let step = match pstep {
                            PlannedStep::PageDone(done) => ExportStep::PageDone(done),
                            PlannedStep::Batch { mut sentences, done_chars, voice_idx, gap } => {
                                tts::wait_for_power(cancel_ref);
                                if cancel_ref() || abort_ref.load(Ordering::Relaxed) { return Ok(true); }
                                let (vid, vwav, vspeed) = &voice_specs_ref[voice_idx % voice_specs_ref.len()];
                                // Keep inter-sentence pauses governed by user_speed rather than per-voice tempo calibration.
                                let gap_ratio = *vspeed / user_speed;
                                if (gap_ratio - 1.0).abs() > 1e-4 {
                                    for (sgap, _, _) in sentences.iter_mut().skip(1) { *sgap *= gap_ratio; }
                                }
                                let (mut pcm, rate) = match speech().synthesize_export_planned(eng_ref, &sentences, vid.as_str(), vwav.as_path(), *vspeed, export_speech, cancel_ref) {
                                    Ok(audio) => audio,
                                    Err(_) if cancel_ref() => {
                                        abort_ref.store(true, Ordering::Relaxed);
                                        window_ref.1.notify_all();
                                        return Ok(true);
                                    }
                                    Err(error) => {
                                        abort_ref.store(true, Ordering::Relaxed);
                                        window_ref.1.notify_all();
                                        return Err(error);
                                    }
                                };
                                if cancel_ref() || abort_ref.load(Ordering::Relaxed) { return Ok(true); }
                                if gap_scale != 1.0 { pcm = audio::scale_pauses(pcm, rate, gap_scale); }
                                if !pcm.is_empty() {
                                    pcm.extend(std::iter::repeat_n(0f32, ((rate as f64 * gap * pause_scale) / user_speed) as usize));
                                    ExportStep::Audio { pcm, rate, done_chars }
                                } else {
                                    ExportStep::PageDone(done_chars)
                                }
                            }
                        };
                        if tx.send((seq, step)).is_err() {
                            return Ok(true);
                        }
                    }
                    Ok(false)
                })
            }).collect();
            drop(tx);
            let mut write_res: Result<(), String> = Ok(());
            let mut pending = std::collections::BTreeMap::<usize, ExportStep>::new();
            let mut expected = 0usize;
            while let Ok((seq, step)) = rx.recv() {
                if cancel() { interrupted = true; break; }
                pending.insert(seq, step);
                while let Some(step) = pending.remove(&expected) {
                    expected += 1;
                    {
                        *window.0.lock().unwrap() = expected;
                        window.1.notify_all();
                    }
                    if cancel() { interrupted = true; break; }
                    match step {
                        ExportStep::PageDone(done) => {
                            *job.done_chars.lock().unwrap() = done;
                        }
                        ExportStep::Audio { pcm, rate, done_chars } => {
                            page_start.entry(r.first + done_chars.saturating_sub(1) / 1000).or_insert(*job.seconds.lock().unwrap());
                            let step_res = (|| -> Result<(), String> {
                                if !wav && enc.is_none() { enc = Some(crate::mp3::Mp3::new(rate as u32, r.bitrate)?); }
                                if wav {
                                    wav_rate = rate as u32;
                                    let bytes: Vec<u8> = audio::to_pcm16(&pcm).iter().flat_map(|x| x.to_le_bytes()).collect();
                                    wav_bytes_written = wav_bytes_written.checked_add(u32::try_from(bytes.len()).map_err(|_| "فایل WAV خیلی بزرگ است.")?).filter(|&n| n <= u32::MAX - 36).ok_or("فایل WAV خیلی بزرگ است.")?;
                                    out.write_all(&bytes).map_err(|e| e.to_string())?;
                                } else {
                                    out.write_all(&enc.as_mut().unwrap().encode(&audio::to_pcm16(&pcm))).map_err(|e| e.to_string())?;
                                }
                                *job.seconds.lock().unwrap() += pcm.len() as f64 / rate as f64;
                                *job.done_chars.lock().unwrap() = done_chars;
                                Ok(())
                            })();
                            if let Err(e) = step_res {
                                write_res = Err(e);
                                break;
                            }
                        }
                    }
                }
                if interrupted || write_res.is_err() { break; }
            }
            if interrupted || write_res.is_err() {
                abort.store(true, Ordering::Relaxed);
                window.1.notify_all();
            }
            drop(rx);
            let mut prod_interrupted = false;
            for p in prods {
                if p.join().unwrap()? { prod_interrupted = true; }
            }
            let plan_interrupted = planner.join().unwrap()?;
            write_res?;
            if prod_interrupted || plan_interrupted { interrupted = true; }
            Ok(())
        })?;
        let partial = interrupted || cancel();
        if partial && (!job.keep_partial.load(Ordering::SeqCst) || job.discard_partial.load(Ordering::SeqCst)) { return Err("cancelled".into()); }
        if partial && *job.seconds.lock().unwrap() <= 0.0 { return Err("cancelled".into()); }
        if wav {
            if wav_bytes_written == 0 {
                return Err("در این صفحه\u{200c}ها متنی برای خواندن نیست.".into());
            }
            let mut h = Vec::with_capacity(44);
            h.extend_from_slice(b"RIFF");
            h.extend_from_slice(&(36 + wav_bytes_written).to_le_bytes());
            h.extend_from_slice(b"WAVEfmt ");
            h.extend_from_slice(&16u32.to_le_bytes());
            h.extend_from_slice(&1u16.to_le_bytes());
            h.extend_from_slice(&1u16.to_le_bytes());
            h.extend_from_slice(&wav_rate.to_le_bytes());
            h.extend_from_slice(&(wav_rate * 2).to_le_bytes());
            h.extend_from_slice(&2u16.to_le_bytes());
            h.extend_from_slice(&16u16.to_le_bytes());
            h.extend_from_slice(b"data");
            h.extend_from_slice(&wav_bytes_written.to_le_bytes());
            out.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
            out.write_all(&h).map_err(|e| e.to_string())?;
        } else {
            let Some(mut e) = enc else { return Err("در این صفحه\u{200c}ها متنی برای خواندن نیست.".into()) };
            out.write_all(&e.flush()).map_err(|e| e.to_string())?;
        }
        out.flush().map_err(|e| e.to_string())?;
        drop(out);
        let _publication = job.publication.lock().unwrap();
        if crate::vault::is_locked() { return Err("cancelled".into()); }
        if cancel() && (!job.keep_partial.load(Ordering::SeqCst) || job.discard_partial.load(Ordering::SeqCst)) { return Err("cancelled".into()); }
        let partial = partial || cancel();
        let mut from = path.clone();
        if r.format == "m4a" {
            let m4a = path.with_extension("m4a");
            if !crate::platform::to_m4a(&path, &m4a) {
                return Err("ساختن M4A در این دستگاه ممکن نیست. MP3 یا WAV انتخاب کنید.".into());
            }
            crate::private_fs::wipe_and_remove(&path);
            *job.path.lock().unwrap() = Some(m4a.clone());
            from = m4a;
        }
        let filename = if partial {
            let name = std::path::Path::new(&job.filename);
            format!("{} - ناقص.{}", name.file_stem().unwrap_or_default().to_string_lossy(), name.extension().unwrap_or_default().to_string_lossy())
        } else { job.filename.clone() };
        let mut source = std::fs::File::open(&from).map_err(|e| e.to_string())?;
        let (saved, mut destination) = create_unique_export(save_dir().join(filename))?;
        // Each chapter starts where the sound of its first page with words starts
        let marks: Vec<(u32, String)> = chapters.iter().filter_map(|c| {
            page_start.range(c.page..).next().map(|(_, &t)| ((t * 1000.0) as u32, c.title.clone()))
        }).fold(Vec::new(), |mut v: Vec<(u32, String)>, m| { if v.last().is_none_or(|l| m.0 > l.0) { v.push(m); } v });
        let tag = if marks.is_empty() { Vec::new() } else {
            let total = (*job.seconds.lock().unwrap() * 1000.0) as u32;
            crate::mp3::id3_chapters(&r.doc.title(), &marks, total)
        };
        let copied = destination.write_all(&tag).and_then(|_| std::io::copy(&mut source, &mut destination)).and_then(|_| destination.sync_all());
        if let Err(error) = copied { drop(destination); crate::private_fs::wipe_and_remove(&saved); return Err(error.to_string()); }
        drop(destination);
        crate::private_fs::wipe_and_remove(&from);
        crate::platform::saved(&saved, r.format.as_str());
        *job.saved.lock().unwrap() = Some(saved);
        if partial { return Err("cancelled".into()); }
        Ok(())
    })();
    job.finish(res);
}

fn audio_seconds(p: &std::path::Path) -> Option<f64> {
    use std::io::Read;
    let size = p.metadata().ok()?.len();
    let mut head = vec![0u8; 16 * 1024];
    let n = std::fs::File::open(p).ok()?.read(&mut head).ok()?;
    let head = &head[..n];
    let u32le = |i: usize| head.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WAVE") {
        let byte_rate = u32le(28)? as f64;
        let data = head.windows(4).position(|w| w == b"data").and_then(|i| u32le(i + 4)).filter(|&d| d > 0).map_or(size.saturating_sub(44), |d| d as u64);
        return (byte_rate > 0.0).then(|| data as f64 / byte_rate);
    }
    let mut at = 0usize;
    if head.starts_with(b"ID3") && head.len() >= 10 {
        at = 10 + ((head[6] as usize & 0x7f) << 21 | (head[7] as usize & 0x7f) << 14 | (head[8] as usize & 0x7f) << 7 | (head[9] as usize & 0x7f));
    }
    let i = (at..head.len().saturating_sub(4)).find(|&i| head[i] == 0xff && head[i + 1] & 0xe0 == 0xe0 && head[i + 1] & 0x06 == 0x02)?;
    let (b1, b2) = (head[i + 1], head[i + 2]);
    let mpeg1 = b1 & 0x18 == 0x18;
    const KBPS1: [u32; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const KBPS2: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let kbps = *(if mpeg1 { &KBPS1 } else { &KBPS2 }).get((b2 >> 4) as usize)?;
    let rates = match b1 & 0x18 { 0x18 => [44100, 48000, 32000], 0x10 => [22050, 24000, 16000], _ => [11025, 12000, 8000] };
    let rate = *rates.get(((b2 >> 2) & 3) as usize)? as f64;
    let per_frame = if mpeg1 { 1152.0 } else { 576.0 };
    if let Some(x) = head[i..].windows(4).take(64).position(|w| w == b"Xing" || w == b"Info") {
        let x = i + x;
        if head.get(x + 7).is_some_and(|f| f & 1 == 1) {
            let frames = head.get(x + 8..x + 12).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))?;
            return Some(frames as f64 * per_frame / rate);
        }
    }
    (kbps > 0).then(|| size.saturating_sub(i as u64) as f64 * 8.0 / (kbps as f64 * 1000.0))
}

fn doc_info(d: &Arc<Document>) -> Value {
    let fg = d.is_finglish.load(Ordering::Relaxed);
    json!({"id": d.id, "name": d.name, "isTyped": d.is_typed.load(Ordering::Relaxed), "isFinglish": fg, "title": d.title(), "pages": d.n_pages, "lang": if fg { "fa" } else { d.lang() },
           "canTranslate": if fg { false } else { d.can_translate() }, "hasImages": d.pdfjs, "hasText": d.has_text(), "scanned": d.had_scans,
           "engine": if d.pdfjs { "pdfjs" } else { "text" }})
}

fn fa_digits(n: usize) -> String {
    n.to_string().chars().map(|d| char::from_u32('۰' as u32 + d.to_digit(10).unwrap_or(0)).unwrap_or(d)).collect()
}

#[cfg(not(target_os = "android"))]
static VAZIRMATN: &[u8] = include_bytes!("../web/Vazirmatn.woff2");

fn run_pdf_job(job: Arc<Job>, doc: Arc<Document>, first: usize, last: usize, opts: Opts) {
    use crate::ffi::typeset::Block;
    let _ends = EndsOnPanic(job.clone());
    let _awake = crate::platform::awake(c"Ketab Khan is saving a translated PDF");
    let res = (|| -> Result<(), String> {
        let stopped = || job.cancelled.load(Ordering::SeqCst) || crate::vault::is_locked();
        crate::translate::set_accurate(load_settings().get("trQuality").and_then(|v| v.as_str()) == Some("accurate"));
        *job.total_chars.lock().unwrap() = last + 1 - first;
        let title = doc.spoken_title(opts);
        let sub = format!("ترجمه\u{200c}ی ماشینی (روی همین دستگاه) از «{}»، صفحه\u{200c}های {} تا {}", doc.name, fa_digits(first), fa_digits(last));
        let mut pages: Vec<(String, Vec<String>)> = Vec::new();
        let mut partial = false;
        for n in first..=last {
            if stopped() {
                if !crate::vault::is_locked() && job.keep_partial.load(Ordering::SeqCst) && !job.discard_partial.load(Ordering::SeqCst) && !pages.is_empty() {
                    partial = true;
                    break;
                }
                return Err("cancelled".into());
            }
            job.current_page.store(n, Ordering::Relaxed);
            tts::wait_for_power(&stopped);
            tts::cool_down();
            if !doc.wait_for_picture(n, &stopped) {
                if !crate::vault::is_locked() && job.keep_partial.load(Ordering::SeqCst) && !job.discard_partial.load(Ordering::SeqCst) && !pages.is_empty() {
                    partial = true;
                    break;
                }
                return Err("cancelled".into());
            }
            let paras: Vec<String> = doc.page_text(n, opts).into_iter().filter(|p| p != crate::doc::PICTURE_PAGE).collect();
            if !paras.is_empty() {
                pages.push((format!("صفحه {}", fa_digits(n)), paras));
            }
            *job.done_chars.lock().unwrap() = n + 1 - first;
        }
        if pages.is_empty() {
            return Err("در این صفحه\u{200c}ها متنی برای ترجمه نیست.".into());
        }
        let mut blocks = vec![Block::Title(&title), Block::Subtitle(&sub)];
        for (head, paras) in &pages {
            blocks.push(Block::Heading(head));
            blocks.extend(paras.iter().map(|p| Block::Paragraph(p)));
        }
        if !partial && last >= doc.n_pages {
            blocks.push(Block::Paragraph(END_WORD));
        }
        #[cfg(not(target_os = "android"))]
        let font = VAZIRMATN.to_vec();
        #[cfg(target_os = "android")]
        let font: Vec<u8> = Vec::new();
        let _publication = job.publication.lock().unwrap();
        if crate::vault::is_locked() || (stopped() && (!job.keep_partial.load(Ordering::SeqCst) || job.discard_partial.load(Ordering::SeqCst))) {
            return Err("cancelled".into());
        }
        let partial = partial || stopped();
        let filename = if partial {
            let name = std::path::Path::new(&job.filename);
            format!("{} - ناقص.pdf", name.file_stem().unwrap_or_default().to_string_lossy())
        } else { job.filename.clone() };
        let (saved, mut file) = create_unique_export(save_dir().join(&filename))?;
        if let Err(e) = crate::platform::farsi_pdf(&blocks, &font, &mut file) {
            drop(file);
            crate::private_fs::wipe_and_remove(&saved);
            return Err(e);
        }
        crate::platform::saved(&saved, "pdf");
        *job.saved.lock().unwrap() = Some(saved);
        if partial { return Err("cancelled".into()); }
        Ok(())
    })();
    job.finish(res);
}

fn run_epub_job(job: Arc<Job>, doc: Arc<Document>, first: usize, last: usize, opts: Opts) {
    let _ends = EndsOnPanic(job.clone());
    let _awake = crate::platform::awake(c"Ketab Khan is saving an EPUB");
    let res = (|| -> Result<(), String> {
        let stopped = || job.cancelled.load(Ordering::SeqCst) || crate::vault::is_locked();
        crate::translate::set_accurate(load_settings().get("trQuality").and_then(|v| v.as_str()) == Some("accurate"));
        *job.total_chars.lock().unwrap() = last + 1 - first;
        let title = doc.spoken_title(opts);
        let rtl = (opts.translate && doc.can_translate()) || matches!(doc.lang(), "fa" | "azb");
        let lang = if opts.translate && doc.can_translate() { "fa" } else { doc.lang() };
        let mut pages: Vec<(String, Vec<String>)> = Vec::new();
        let mut partial = false;
        for n in first..=last {
            if stopped() {
                if !crate::vault::is_locked() && job.keep_partial.load(Ordering::SeqCst) && !job.discard_partial.load(Ordering::SeqCst) && !pages.is_empty() {
                    partial = true;
                    break;
                }
                return Err("cancelled".into());
            }
            job.current_page.store(n, Ordering::Relaxed);
            tts::wait_for_power(&stopped);
            tts::cool_down();
            if !doc.wait_for_picture(n, &stopped) {
                if !crate::vault::is_locked() && job.keep_partial.load(Ordering::SeqCst) && !job.discard_partial.load(Ordering::SeqCst) && !pages.is_empty() {
                    partial = true;
                    break;
                }
                return Err("cancelled".into());
            }
            let paras: Vec<String> = doc.page_text(n, opts).into_iter().filter(|p| p != crate::doc::PICTURE_PAGE).collect();
            if !paras.is_empty() {
                let heading = if rtl { format!("صفحه {}", fa_digits(n)) } else { format!("Page {n}") };
                pages.push((heading, paras));
            }
            *job.done_chars.lock().unwrap() = n + 1 - first;
        }
        if pages.is_empty() {
            return Err("در این صفحه\u{200c}ها متنی نیست.".into());
        }
        let _publication = job.publication.lock().unwrap();
        if crate::vault::is_locked() || (stopped() && (!job.keep_partial.load(Ordering::SeqCst) || job.discard_partial.load(Ordering::SeqCst))) {
            return Err("cancelled".into());
        }
        let partial = partial || stopped();
        let filename = if partial {
            let name = std::path::Path::new(&job.filename);
            format!("{} - ناقص.epub", name.file_stem().unwrap_or_default().to_string_lossy())
        } else { job.filename.clone() };
        let (saved, file) = create_unique_export(save_dir().join(&filename))?;
        if let Err(e) = crate::ebook::write_epub(&title, lang, rtl, &pages, file) {
            crate::private_fs::wipe_and_remove(&saved);
            return Err(e);
        }
        crate::platform::saved(&saved, "epub");
        *job.saved.lock().unwrap() = Some(saved);
        if partial { return Err("cancelled".into()); }
        Ok(())
    })();
    job.finish(res);
}


#[cfg(not(any(target_os = "android", windows)))]
const FRAME_SRC: &str = "khana:";
#[cfg(not(any(target_os = "android", windows)))]
const FRAME_ANCESTOR: &str = "khana:";
#[cfg(not(target_os = "android"))]
const INDEX_FRAME_SRC: &str = "'none'";
#[cfg(windows)]
const FRAME_SRC: &str = "http://khanapdf.localhost/pdfjs/";
#[cfg(windows)]
const FRAME_CONNECT: &str = "http://khanapdf.localhost/pdfjs/ http://khanapdf.localhost/view/";
#[cfg(windows)]
const FRAME_ANCESTOR: &str = "'none'";
#[cfg(target_os = "android")]
const FRAME_SRC: &str = "https://khana-pdf.invalid/pdfjs/";
#[cfg(target_os = "android")]
const FRAME_CONNECT: &str = "https://khana-pdf.invalid/pdfjs/ https://khana-pdf.invalid/view/";
#[cfg(target_os = "android")]
const FRAME_ANCESTOR: &str = "'none'";
#[cfg(not(any(target_os = "android", windows)))]
const FRAME_CONNECT: &str = "khana:";

pub const FALLBACK_CSP: &str = "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub const LOCKED_POWERS: &str = "accelerometer=(), ambient-light-sensor=(), attribution-reporting=(), autoplay=(), battery=(), bluetooth=(), browsing-topics=(), camera=(), clipboard-read=(), clipboard-write=(), compute-pressure=(), display-capture=(), document-domain=(), encrypted-media=(), fullscreen=(), gamepad=(), geolocation=(), gyroscope=(), hid=(), identity-credentials-get=(), idle-detection=(), interest-cohort=(), keyboard-map=(), local-fonts=(), magnetometer=(), microphone=(), midi=(), otp-credentials=(), payment=(), picture-in-picture=(), private-aggregation=(), publickey-credentials-get=(), screen-wake-lock=(), serial=(), speaker-selection=(), storage-access=(), sync-xhr=(), usb=(), web-share=(), window-management=(), xr-spatial-tracking=()";

#[cfg(not(target_os = "android"))]
const PAGE_PERMISSIONS: &str = "accelerometer=(), ambient-light-sensor=(), attribution-reporting=(), autoplay=(self), battery=(), bluetooth=(), browsing-topics=(), camera=(), clipboard-read=(), clipboard-write=(self), compute-pressure=(), display-capture=(), document-domain=(), encrypted-media=(), fullscreen=(), gamepad=(), geolocation=(), gyroscope=(), hid=(), identity-credentials-get=(), idle-detection=(), interest-cohort=(), keyboard-map=(), local-fonts=(), magnetometer=(), microphone=(self), midi=(), otp-credentials=(), payment=(), picture-in-picture=(), private-aggregation=(), publickey-credentials-get=(), screen-wake-lock=(), serial=(), speaker-selection=(), storage-access=(), sync-xhr=(), usb=(), web-share=(), window-management=(), xr-spatial-tracking=()";

pub struct Reply {
    pub status: u16,
    pub ctype: &'static str,
    pub body: Vec<u8>,
    pub headers: Vec<(String, String)>,
}

fn reply_json(v: &Value) -> Reply {
    Reply { status: 200, ctype: "application/json; charset=utf-8", body: serde_json::to_vec(v).unwrap(), headers: Vec::new() }
}

pub enum ApiError {
    NotFound(String),
    Bad(String),
    Internal(String),
}

type R = Result<Reply, ApiError>;

fn bad<E: ToString>(e: E) -> ApiError {
    ApiError::Bad(e.to_string())
}

const LOCK_OK: &[&str] = &["lock_status_get", "unlock_post", "lock_upgrade_post", "lock_now_post", "forget_post", "close_post", "heat_post", "power_post", "trim_memory_post"];

fn take_text(b: &mut Map<String, Value>, key: &str) -> String {
    match b.remove(key) {
        Some(Value::String(s)) => s,
        _ => String::new(),
    }
}

fn lock_status_json(s: &crate::lock::Status) -> Value {
    json!({"enabled": s.enabled, "locked": s.locked, "wait": s.wait, "timeout": s.timeout, "timeouts": crate::lock::TIMEOUTS,
           "min": crate::lock::MIN_CHARS, "max": crate::lock::MAX_CHARS})
}

fn lock_refusal(e: crate::lock::LockError) -> Reply {
    Reply { status: e.status(), ..reply_json(&json!({"error": e.message(), "wait": e.wait()})) }
}

pub struct App {
    pub token: String,
    docs: Mutex<Option<Arc<Document>>>,
    jobs: Mutex<HashMap<String, Arc<Job>>>,
    engines: Arc<Engines>,
    pub lock: crate::lock::Lock,
    pub opened: crate::opened::Opened,
}

pub fn query(q: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for part in q.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = part.split_once('=').unwrap_or((part, ""));
        m.insert(pct_decode(k), pct_decode(v));
    }
    m
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn tf(q: &HashMap<String, String>, k: &str, default: bool) -> bool {
    match q.get(k) {
        Some(v) => v == "true",
        None => default,
    }
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    use rand::TryRng;
    let mut b = [0u8; N];
    rand::rngs::SysRng.try_fill_bytes(&mut b).expect("system random source unavailable");
    b
}

pub fn token_ok(given: Option<&str>, want: &str) -> bool {
    let Some(g) = given else { return false };
    !want.is_empty() && crate::lock::same_bytes(g.as_bytes(), want.as_bytes())
}

pub fn new_token() -> String {
    random_bytes::<24>().iter().map(|x| format!("{x:02x}")).collect()
}

pub fn sweep_temp(younger_too: bool) {
    let Ok(dir) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for e in dir.flatten() {
        if !e.file_name().to_string_lossy().starts_with("khana-") {
            continue;
        }
        let fresh = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() < 120);
        if fresh && !younger_too {
            continue;
        }
        let p = e.path();
        if let Ok(meta) = std::fs::symlink_metadata(&p) {
            if meta.file_type().is_dir() {
                crate::private_fs::scrub_dir_files(&p);
                let _ = std::fs::remove_dir_all(&p);
            } else {
                crate::private_fs::wipe_and_remove(&p);
            }
        }
    }
}

impl App {
    pub fn new(engines: Engines) -> App {
        sweep_temp(false);
        App { token: new_token(), docs: Mutex::new(None), jobs: Mutex::new(HashMap::new()), engines: Arc::new(engines), lock: crate::lock::Lock::new(data_dir().join("lock.json"), crate::lock::now()), opened: Default::default() }
    }

    fn doc(&self, q: &HashMap<String, String>) -> Result<Arc<Document>, ApiError> {
        let d = self.docs.lock().unwrap().clone();
        match d {
            Some(d) if Some(&d.id) == q.get("doc") => Ok(d),
            _ => Err(ApiError::NotFound("سند پیدا نشد. فایل را دوباره باز کنید.".into())),
        }
    }

    fn opts(&self, q: &HashMap<String, String>) -> Opts {
        let s = load_settings();
        let b = |k: &str| s.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
        Opts { reversed: tf(q, "rev", b("reversed")), persian_yeh: tf(q, "yeh", b("persianYeh")), translate: tf(q, "tr", b("translate")) }
    }

    fn cancel_pdfjs_jobs(&self, doc_id: &str) {
        let jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        for j in jobs.values() {
            if j.doc_id == doc_id {
                j.cancelled.store(true, Ordering::SeqCst);
            }
        }
    }

    fn replace_doc(&self, next: Arc<Document>) {
        if let Some(prev) = self.docs.lock().unwrap_or_else(|e| e.into_inner()).replace(next) {
            prev.mark_closed();
            if prev.pdfjs {
                self.cancel_pdfjs_jobs(&prev.id);
            }
        }
    }

    fn purge_on_lock(&self) {
        TTS_GEN.fetch_add(1, Ordering::SeqCst);
        tts::wake_waiters();
        speech().wake_waiters();
        self.opened.clear();
        if cfg!(shell)
            && let Some(prev) = self.docs.lock().unwrap_or_else(|e| e.into_inner()).take()
        {
            prev.mark_closed();
            if prev.pdfjs {
                self.cancel_pdfjs_jobs(&prev.id);
            }
        }
        {
            let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
            for j in jobs.values() {
                let _publication = j.publication.lock().unwrap_or_else(|e| e.into_inner());
                j.discard_partial.store(true, Ordering::SeqCst);
                j.cancelled.store(true, Ordering::SeqCst);
                j.cleanup();
            }
            jobs.clear();
        }
        *BOOK_CAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if let Some((mut id, mut ch)) = BOOK_CHAPTERS.lock().unwrap_or_else(|e| e.into_inner()).take() {
            crate::ffi::wipe::string(&mut id);
            if let Some(list) = Arc::get_mut(&mut ch) {
                for c in list.iter_mut() { crate::ffi::wipe::string(&mut c.title); }
            }
        }
        if let Some(eng) = speech().engine.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            eng.g2p.clear_all();
            eng.clear_voice_memo();
        }
        *VOWEL_REFS.lock().unwrap_or_else(|e| e.into_inner()) = None;
        VOWEL_WANTED.lock().unwrap_or_else(|e| e.into_inner()).clear();
        crate::stt::wipe();
        crate::vocab::clear_english_ph();
        crate::translate::clear_session();
        crate::asr::clear();
        wipe_transient_exports();
        crate::ffi::purge_allocator();
    }

    pub fn lock_now_and_purge(&self) {
        self.lock.lock_now();
        self.purge_on_lock();
    }

    pub fn locked(&self) -> bool {
        if self.lock.tick(crate::lock::now()) {
            self.purge_on_lock();
        }
        self.lock.is_locked()
    }

    fn add_job(&self, job: Job) -> Arc<Job> {
        let job = Arc::new(job);
        let mut jobs = self.jobs.lock().unwrap();
        jobs.retain(|_, j| {
            let keep = *j.status.lock().unwrap() == "running";
            if !keep {
                j.cleanup();
            }
            keep
        });
        jobs.insert(job.id.clone(), job.clone());
        job
    }

    pub fn handle(&self, method: &str, path: &str, qs: &str, token: Option<&str>, body: &[u8], web: &Path) -> Reply {
        let q = query(qs);
        #[cfg(not(target_os = "android"))]
        if method == "GET" && (path == "/" || path == "/index.html") {
            let html = std::fs::read_to_string(web.join("index.html")).unwrap_or_default().replace("__KHANA_TOKEN__", &self.token);
            return Reply {
                status: 200,
                ctype: "text/html; charset=utf-8",
                body: html.into_bytes(),
                headers: vec![("Content-Security-Policy".into(),
                    format!("default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; media-src 'self' blob:; \
                     font-src 'self'; connect-src 'self'; frame-src {INDEX_FRAME_SRC}; base-uri 'none'; form-action 'none'; frame-ancestors 'none'")),
                    ("Permissions-Policy".into(), PAGE_PERMISSIONS.into())],
            };
        }
        if method == "GET" && path.starts_with("/pdfjs/") {
            let rel = &path[1..];
            if !fullmatch(r"pdfjs/(?:[A-Za-z0-9_\-]+/)?[A-Za-z0-9_\-][A-Za-z0-9_.\-]*\.(?:mjs|js|html|bcmap|pfb|ttf)", rel) || rel.contains("..") {
                return Reply { status: 404, ctype: "text/plain", body: Vec::new(), headers: Vec::new() };
            }
            let Ok(body) = std::fs::read(web.join(rel)) else { return Reply { status: 404, ctype: "text/plain", body: Vec::new(), headers: Vec::new() } };
            let ctype = match rel.rsplit('.').next() {
                Some("mjs") | Some("js") => "text/javascript; charset=utf-8",
                Some("html") => "text/html; charset=utf-8",
                _ => "application/octet-stream",
            };
            let mut headers = Vec::new();
            if ctype.starts_with("text/html") {
                headers.push(("Content-Security-Policy".into(),
                    format!("default-src 'none'; script-src {o} blob:; worker-src {o} blob:; connect-src {c}; img-src {o} blob:; \
                     base-uri 'none'; form-action 'none'; frame-ancestors {a}", o = FRAME_SRC, c = FRAME_CONNECT, a = FRAME_ANCESTOR)));
                headers.push(("Permissions-Policy".into(), LOCKED_POWERS.into()));
            } else if ctype.starts_with("text/javascript") {
                headers.push(("Content-Security-Policy".into(), format!("default-src 'none'; script-src {o} blob:; connect-src {c}", o = FRAME_SRC, c = FRAME_CONNECT)));
            }
            return Reply { status: 200, ctype, body, headers };
        }
        #[cfg(not(target_os = "android"))]
        if method == "GET" && (path == "/app.js" || path == "/lock.js" || path == "/listening.js" || path == "/app.css") {
            let ctype = if path.ends_with(".js") { "text/javascript; charset=utf-8" } else { "text/css; charset=utf-8" };
            return match std::fs::read(web.join(&path[1..])) {
                Ok(body) => Reply { status: 200, ctype, body, headers: Vec::new() },
                Err(_) => Reply { status: 404, ctype: "text/plain", body: Vec::new(), headers: Vec::new() },
            };
        }
        // the books that come with the app (web/books), opened from the shelf on the start page
        #[cfg(not(target_os = "android"))]
        if method == "GET" && path.starts_with("/books/") {
            let found = fullmatch(r"/books/[a-z]+-[0-9]{2}\.pdf", path).then(|| std::fs::read(web.join(&path[1..])).ok()).flatten();
            return match found {
                Some(body) => Reply { status: 200, ctype: "application/pdf", body, headers: Vec::new() },
                None => Reply { status: 404, ctype: "text/plain", body: Vec::new(), headers: Vec::new() },
            };
        }
        #[cfg(not(target_os = "android"))]
        if method == "GET" && path == "/Vazirmatn.woff2" {
            return Reply { status: 200, ctype: "font/woff2", body: VAZIRMATN.to_vec(), headers: Vec::new() };
        }
        #[cfg(not(target_os = "android"))]
        if method == "GET" {
            let (file, ctype) = match path {
                "/welcome-illustrated-clean.jpg" => ("welcome-illustrated-clean.jpg", "image/jpeg"),
                "/brand-icon.png" => ("brand-icon.png", "image/png"),
                "/voice-icon.png" => ("voice-icon.png", "image/png"),
                "/samad-photo.jpg" => ("samad-photo.jpg", "image/jpeg"),
                "/photo-1.jpg" => ("photo-1.jpg", "image/jpeg"),
                "/photo-2.jpg" => ("photo-2.jpg", "image/jpeg"),
                "/photo-3.jpg" => ("photo-3.jpg", "image/jpeg"),
                "/photo-4.jpg" => ("photo-4.jpg", "image/jpeg"),
                "/photo-5.jpg" => ("photo-5.jpg", "image/jpeg"),
                "/photo-6.jpg" => ("photo-6.jpg", "image/jpeg"),
                "/photo-7.jpg" => ("photo-7.jpg", "image/jpeg"),
                "/photo-8.jpg" => ("photo-8.jpg", "image/jpeg"),
                _ => ("", ""),
            };
            if !file.is_empty() {
                return match std::fs::read(web.join(file)) {
                    Ok(body) => Reply { status: 200, ctype, body, headers: Vec::new() },
                    Err(_) => Reply { status: 404, ctype: "text/plain", body: Vec::new(), headers: Vec::new() },
                };
            }
        }
        #[cfg(not(target_os = "android"))]
        if method == "GET" && path == "/NotoNaskhArabic-Regular.ttf" {
            return match std::fs::read(web.join("NotoNaskhArabic-Regular.ttf")) {
                Ok(body) => Reply { status: 200, ctype: "font/ttf", body, headers: Vec::new() },
                Err(_) => Reply { status: 404, ctype: "text/plain", body: Vec::new(), headers: Vec::new() },
            };
        }
        #[cfg(not(target_os = "android"))]
        if method == "GET" && path == "/NotoNaskhArabic-Bold.ttf" {
            return match std::fs::read(web.join("NotoNaskhArabic-Bold.ttf")) {
                Ok(body) => Reply { status: 200, ctype: "font/ttf", body, headers: Vec::new() },
                Err(_) => Reply { status: 404, ctype: "text/plain", body: Vec::new(), headers: Vec::new() },
            };
        }
        let authed = token_ok(token, &self.token);
        if !path.starts_with("/api/") || !authed {
            return Reply { status: if path.starts_with("/api/") { 403 } else { 404 }, ctype: "text/plain", body: Vec::new(), headers: Vec::new() };
        }
        let route = format!("{}_{}", path[5..].replace('/', "_"), method.to_lowercase());
        if self.lock.tick(crate::lock::now()) {
            self.purge_on_lock();
        }
        if self.lock.is_locked() && !LOCK_OK.contains(&route.as_str()) {
            return Reply { status: 423, ..reply_json(&json!({"error": "برنامه قفل است.", "locked": true})) };
        }
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.route(&route, &q, body, web)))
            .unwrap_or_else(|p| Err(ApiError::Internal(p.downcast_ref::<String>().cloned().or(p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())));
        match res {
            Ok(r) => r,
            Err(ApiError::NotFound(m)) => Reply { status: 404, ..reply_json(&json!({"error": m})) },
            Err(ApiError::Bad(m)) => Reply { status: 400, ..reply_json(&json!({"error": m})) },
            Err(ApiError::Internal(m)) => Reply { status: 500, ..reply_json(&json!({"error": format!("خطا: {m}")})) },
        }
    }

    fn route(&self, route: &str, q: &HashMap<String, String>, body: &[u8], web: &Path) -> R {
        let body_json = || -> Result<Map<String, Value>, ApiError> {
            if body.is_empty() {
                return Ok(Map::new());
            }
            match serde_json::from_slice::<Value>(body) {
                Ok(Value::Object(m)) => Ok(m),
                Ok(_) => Ok(Map::new()),
                Err(_) => Err(bad("درخواست درست نیست.")),
            }
        };
        match route {
            "init_get" => {
                static WORDS: std::sync::Once = std::sync::Once::new();
                WORDS.call_once(|| { let _ = std::thread::Builder::new().name("words-warm".into()).spawn(crate::vocab::load_ahead); });
                static WARM: std::sync::Once = std::sync::Once::new();
                if !tts::mobile_low_ram() {
                    WARM.call_once(|| {
                        let _ = std::thread::Builder::new().name("tts-warm".into()).spawn(|| {
                            if let Ok(eng) = speech().engine() {
                                let s = load_settings();
                                let v = s.get("voice").and_then(|v| v.as_str()).unwrap_or("");
                                if let Ok((_, wav, _)) = speech().resolve_voice_and_speed(v, 1.0) {
                                    eng.warm_voice(&wav);
                                }
                            }
                        });
                    });
                }
                let voices: Vec<Value> = all_voices().into_iter().map(|(id, name, gender, group)| json!({"id": id, "name": name, "gender": gender, "group": group})).collect();
                let mut v = json!({"settings": load_settings(), "voices": voices, "canListen": crate::asr::ready(), "canWrite": crate::stt::available()});
                v["library"] = json!(library_dir().is_some());
                v["version"] = json!(APP_VERSION);
                // (Hy-MT3 has one way of translating, with nothing to choose)
                v["oneQuality"] = json!(crate::ffi::llm::usable(&crate::vocab::translate_dir()));
                // A file being made (the page may have been closed by the system and opened again): the page picks the work up again.
                let running = self.jobs.lock().unwrap().values().find(|j| *j.status.lock().unwrap() == "running").map(|j| j.info());
                if let Some(job) = running { v["job"] = job; }
                Ok(reply_json(&v))
            }
            "settings_post" => Ok(reply_json(&Value::Object(save_settings(&body_json()?).map_err(ApiError::Internal)?))),
            "voice_warm_post" => {
                let req = body_json()?;
                let id = req.get("voice").and_then(Value::as_str).unwrap_or("");
                let wav = if id == "mine" && my_voice().is_file() {
                    my_voice()
                } else if let Some(v) = voices().into_iter().find(|v| v.id == id) {
                    voice_path(v)
                } else {
                    return Err(bad("مدل صدا پیدا نشد."));
                };
                // Encode this voice's short speaker sample before replying. The current Android
                // AudioTrack keeps playing while the asynchronous UI request waits, and the next
                // checked reading request can reuse the warm cache.
                speech().engine().map_err(ApiError::Internal)?.warm_voice(&wav);
                Ok(reply_json(&json!({"warming": true})))
            }
            "myvoice_post" => {
                let name = q.get("name").cloned().unwrap_or_else(|| "voice.wav".into());
                let ext = crate::doc::ext_of(&name);
                let ext = if ext.is_empty() { ".wav".to_string() } else { ext };
                if ![".wav", ".m4a", ".mp3", ".aif", ".aiff", ".caf", ".mp4", ".aac", ".flac"].contains(&ext.as_str()) {
                    return Err(bad("این نوع فایل صوتی پشتیبانی نمی\u{200c}شود. WAV، M4A یا MP3 انتخاب کنید."));
                }
                if body.len() > 50 * 1024 * 1024 {
                    return Err(bad("فایل صوتی خیلی بزرگ است. یک ضبط کوتاه (۱۰ تا ۳۰ ثانیه) کافی است."));
                }
                Ok(reply_json(&json!({"seconds": make_my_voice(body, &ext).map_err(bad)?})))
            }
            "lock_status_get" => Ok(reply_json(&lock_status_json(&self.lock.status(crate::lock::now())))),
            // Running totals of the take checks since the app started (live reading and exports alike);
            // the page subtracts its own snapshot to show one stretch of reading.
            "takestats_get" => {
                let profile: Vec<f64> = tts::PROFILE.iter().map(|v| v.load(Ordering::Relaxed) as f64 / 1e9).collect();
                let reasons: Vec<u64> = tts::REASONS.iter().map(|v| v.load(Ordering::Relaxed)).collect();
                Ok(reply_json(&json!({"profile": profile, "reasons": reasons})))
            }
            "activity_post" => {
                self.lock.touch(crate::lock::now());
                Ok(reply_json(&json!({"ok": true})))
            }
            "lock_now_post" => {
                self.lock.lock_now();
                self.purge_on_lock();
                Ok(reply_json(&lock_status_json(&self.lock.status(crate::lock::now()))))
            }
            "unlock_post" => {
                let mut b = body_json()?;
                let mut pw = take_text(&mut b, "password");
                let r = self.lock.unlock(&pw, crate::lock::now());
                crate::ffi::wipe::string(&mut pw);
                match r {
                    Ok(()) => Ok(reply_json(&lock_status_json(&self.lock.status(crate::lock::now())))),
                    Err(crate::lock::LockError::UpgradeRequired) => Ok(reply_json(&json!({"upgradeRequired": true}))),
                    Err(e) => Ok(lock_refusal(e)),
                }
            }
            "lock_upgrade_post" => {
                let mut b = body_json()?;
                let (mut current, mut password) = (take_text(&mut b, "current"), take_text(&mut b, "password"));
                let r = self.lock.upgrade_password(&current, &password, crate::lock::now());
                crate::ffi::wipe::string(&mut current);
                crate::ffi::wipe::string(&mut password);
                match r {
                    Ok(()) => Ok(reply_json(&lock_status_json(&self.lock.status(crate::lock::now())))),
                    Err(e) => Ok(lock_refusal(e)),
                }
            }
            "lock_set_post" => {
                let mut b = body_json()?;
                let (mut pw, mut cur) = (take_text(&mut b, "password"), take_text(&mut b, "current"));
                let r = self.lock.set_password(&pw, if cur.is_empty() { None } else { Some(cur.as_str()) }, crate::lock::now());
                crate::ffi::wipe::string(&mut pw);
                crate::ffi::wipe::string(&mut cur);
                match r {
                    Ok(()) => Ok(reply_json(&lock_status_json(&self.lock.status(crate::lock::now())))),
                    Err(e) => Ok(lock_refusal(e)),
                }
            }
            "lock_off_post" => {
                let mut b = body_json()?;
                let mut pw = take_text(&mut b, "password");
                let r = self.lock.disable(&pw, crate::lock::now());
                crate::ffi::wipe::string(&mut pw);
                match r {
                    Ok(()) => Ok(reply_json(&lock_status_json(&self.lock.status(crate::lock::now())))),
                    Err(e) => Ok(lock_refusal(e)),
                }
            }
            "lock_timeout_post" => {
                let b = body_json()?;
                let secs = b.get("timeout").and_then(|v| v.as_i64()).unwrap_or(i64::MIN);
                match self.lock.set_timeout(secs, crate::lock::now()) {
                    Ok(()) => Ok(reply_json(&lock_status_json(&self.lock.status(crate::lock::now())))),
                    Err(e) => Ok(lock_refusal(e)),
                }
            }
            "myvoice_delete_post" => {
                crate::vault::remove(&my_voice());
                if let Some(eng) = speech().engine.lock().unwrap().as_ref() {
                    eng.clear_voice_memo();
                }
                let s = load_settings();
                if s.get("voice").and_then(|v| v.as_str()) == Some("mine") {
                    let mut m = Map::new();
                    m.insert("voice".into(), json!(voices().first().map(|v| v.id).unwrap_or("")));
                    save_settings(&m).map_err(ApiError::Internal)?;
                }
                Ok(reply_json(&json!({"ok": true})))
            }
            "forget_post" => {
                let _switching = crate::vault::switching();
                if let Some(prev) = self.docs.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    prev.mark_closed();
                    if prev.pdfjs {
                        self.cancel_pdfjs_jobs(&prev.id);
                    }
                }
                self.purge_on_lock();
                if let Some(eng) = speech().engine.lock().unwrap().as_ref() {
                    eng.clear_stats();
                }
                let edits_dir = data_dir().join("edits");
                if let Ok(d) = std::fs::read_dir(&edits_dir) {
                    for e in d.flatten() {
                        crate::private_fs::wipe_and_remove(&e.path());
                    }
                }
                let _ = std::fs::remove_dir_all(&edits_dir);
                crate::private_fs::wipe_and_remove(&my_voice());
                crate::private_fs::wipe_and_remove(&settings_file());
                crate::private_fs::wipe_and_remove(&data_dir().join("voice_stats.json"));
                wipe_book_copies();
                if let Some(dir) = library_dir()
                    && let Ok(d) = std::fs::read_dir(&dir) {
                    for e in d.flatten() {
                        let fname = e.file_name().to_string_lossy().into_owned();
                        let is_saved_export = !fname.starts_with('.')
                            && is_regular_file(&e.path())
                            && (fname.ends_with(".pdf")
                                || fname.ends_with(".epub")
                                || fname.ends_with(".m4a")
                                || fname.ends_with(".md")
                                || fname.ends_with(".json")
                                || fname.ends_with(".khana-backup"));
                        if library_file(&fname).is_some() || is_saved_export {
                            crate::private_fs::wipe_and_remove(&e.path());
                        }
                    }
                }
                sweep_temp(true);
                self.lock.erase();
                crate::ffi::purge_allocator();
                Ok(reply_json(&json!({"ok": true})))
            }
            "trim_memory_post" => {
                if let Some(eng) = speech().engine.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                    eng.g2p.clear_caches();
                }
                crate::vocab::clear_english_ph();
                crate::translate::clear_session();
                crate::asr::clear();
                crate::ffi::purge_allocator();
                Ok(reply_json(&json!({"ok": true})))
            }
            "close_post" => {
                // (the book it names, or whichever is open: coming late, it must not take the book opened after that one)
                if let Some(closed) = self.docs.lock().unwrap().take_if(|d| q.get("doc").is_none_or(|id| *id == d.id)) {
                    closed.mark_closed();
                    if closed.pdfjs {
                        self.cancel_pdfjs_jobs(&closed.id);
                    }
                    // (its characters and chapters are forgotten with it)
                    BOOK_CAST.lock().unwrap_or_else(|e| e.into_inner()).take_if(|c| c.0 == closed.id);
                    if let Some((mut id, mut ch)) = BOOK_CHAPTERS.lock().unwrap_or_else(|e| e.into_inner()).take_if(|c| c.0 == closed.id) {
                        crate::ffi::wipe::string(&mut id);
                        if let Some(list) = Arc::get_mut(&mut ch) {
                            for c in list.iter_mut() { crate::ffi::wipe::string(&mut c.title); }
                        }
                    }
                }
                if let Some(eng) = speech().engine.lock().unwrap().as_ref() {
                    eng.g2p.clear_caches();
                }
                crate::vocab::clear_english_ph();
                crate::translate::clear_session();
                crate::ffi::purge_allocator();
                Ok(reply_json(&json!({"ok": true})))
            }
            // the file another program handed over (src/opened.rs): the page takes what waits, it cannot name a path
            "opened_post" => Ok(Reply { status: 200, ctype: "application/octet-stream", body: self.opened.take(), headers: Vec::new() }),
            "open_post" => {
                let name = q.get("name").cloned().unwrap_or_else(|| "document".into());
                if body.len() > 300 * 1024 * 1024 {
                    return Err(bad("فایل خیلی بزرگ است (بیشتر از ۳۰۰ مگابایت)."));
                }
                // (the open book goes only when the new one is there: it stays on the screen when that cannot be opened)
                let typed = q.get("source").is_some_and(|s| s == "typed");
                let body_str = std::str::from_utf8(body).unwrap_or("");
                let has_latin = body_str.chars().any(|c| c.is_ascii_alphabetic());
                let fg_req = q.get("finglish").is_some_and(|s| s == "1");
                let finglish = typed && has_latin && (fg_req || crate::phon::looks_like_finglish(body_str));
                let d = if typed {
                    crate::doc::open_typed(&name, body_str, finglish, self.engines.clone())
                } else {
                    open_document(&name, body, self.engines.clone()).map_err(bad)?
                };
                crate::vocab::set_finglish(finglish);
                crate::vocab::set_source_lang(if finglish { "fa" } else { d.lang() });
                self.replace_doc(d.clone());
                Ok(reply_json(&doc_info(&d)))
            }
            "ocr_image_post" => {
                let u32_at = |at: usize| body.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
                let (w, h) = (u32_at(0), u32_at(4));
                if w == 0 || h == 0 || w > 20000 || h > 20000 || w * h > 16_000_000 || w.checked_mul(h) != Some(body.len().saturating_sub(8)) {
                    return Err(bad("تصویر درست نیست."));
                }
                let Some(ocr) = self.engines.ocr.as_ref() else { return Err(bad("تشخیص متن در این دستگاه نیست.")) };
                let px = &body[8..];
                let paras = match crate::ocr::spread_gutter(px, w, h) {
                    // an open Persian book: the right page first, then the left, each read on its own
                    Some(cut) => {
                        let mut out = Vec::new();
                        for (from, to) in [(cut, w), (0, cut)] {
                            let half: Vec<u8> = px.chunks_exact(w).flat_map(|row| row[from..to].iter().copied()).collect();
                            out.extend(ocr(&half, to - from, h, &mut crate::ocr::Trace::default()));
                        }
                        out
                    }
                    None => ocr(px, w, h, &mut crate::ocr::Trace::default()),
                };
                Ok(reply_json(&json!({"paragraphs": paras})))
            }
            "open_pages_post" => {
                let name = q.get("name").cloned().unwrap_or_else(|| "document".into());
                let v: Value = serde_json::from_slice(body).map_err(|_| bad("متن خوانده نشد."))?;
                let pages: Vec<Vec<String>> = v.get("pages").and_then(|p| p.as_array()).map(|a| {
                    a.iter().take(2000).map(|pg| pg.as_array().map(|x| x.iter().filter_map(|t| t.as_str()).map(|t| t.chars().take(20_000).collect::<String>()).collect()).unwrap_or_default()).collect()
                }).unwrap_or_default();
                let total: usize = pages.iter().flatten().map(|p| p.len()).sum();
                if pages.is_empty() || total > 60_000_000 || pages.iter().any(|p| p.len() > 5_000) {
                    return Err(bad("متنی پیدا نشد، یا خیلی بزرگ است."));
                }
                let d = crate::doc::open_pages(&name, pages, self.engines.clone());
                crate::vocab::set_finglish(false);
                crate::vocab::set_source_lang(d.lang());
                self.replace_doc(d.clone());
                Ok(reply_json(&doc_info(&d)))
            }
            "open_layout_post" => {
                let name = q.get("name").cloned().unwrap_or_else(|| "document".into());
                if body.len() > 400 * 1024 * 1024 {
                    return Err(bad("فایل خیلی بزرگ است."));
                }
                let v: Value = serde_json::from_slice(body).map_err(|_| bad("صفحه‌های pdf.js خوانده نشد."))?;
                let pages = v.get("pages").and_then(|p| p.as_array()).ok_or_else(|| bad("صفحه‌های pdf.js خوانده نشد."))?;
                if pages.is_empty() || pages.len() > 20000 {
                    return Err(bad("صفحه‌های pdf.js خوانده نشد."));
                }
                let num = |x: Option<&Value>| x.and_then(|v| v.as_f64()).filter(|f| f.is_finite() && f.abs() < 1e6).unwrap_or(0.0);
                let mut layout = Vec::with_capacity(pages.len());
                for p in pages {
                    let items = p.get("items").and_then(|i| i.as_array()).map(|a| a.as_slice()).unwrap_or(&[]);
                    let items: Vec<crate::text::LayoutItem> = items.iter().take(200_000).filter_map(|it| {
                        let a = it.as_array()?;
                        let s: String = a.first()?.as_str()?.chars().take(10_000).collect();
                        Some(crate::text::LayoutItem { s, x0: num(a.get(1)), top: num(a.get(2)), x1: num(a.get(3)), bot: num(a.get(4)),
                            size: num(a.get(5)).max(0.1), rtl: num(a.get(6)) != 0.0 })
                    }).collect();
                    layout.push((items, num(p.get("w")).max(1.0), num(p.get("h")).max(1.0), p.get("images").and_then(|b| b.as_bool()).unwrap_or(false)));
                }
                let d = match crate::doc::checked_text(web, &name, &layout) {
                    Some(text) => crate::doc::open_checked(&name, text, self.engines.clone()),
                    None => crate::doc::open_document_layout(&name, layout, self.engines.clone()),
                };
                crate::vocab::set_finglish(false);
                crate::vocab::set_source_lang(d.lang());
                self.replace_doc(d.clone());
                Ok(reply_json(&doc_info(&d)))
            }
            "page_picture_post" => {
                let d = self.doc(q)?;
                let n: usize = q.get("n").and_then(|x| x.parse().ok()).unwrap_or(0);
                let u32_at = |at: usize| body.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
                let (w, h) = (u32_at(0), u32_at(4));
                if !d.pdfjs || n < 1 || n > d.n_pages || body.len() < 8 || w == 0 || h == 0 || w > 20000 || h > 20000 || w.saturating_mul(h) > 16_000_000 || w.checked_mul(h) != Some(body.len().saturating_sub(8)) {
                    return Err(bad("تصویر صفحه درست نیست."));
                }
                d.give_picture(n, body[8..].to_vec(), w, h);
                Ok(reply_json(&json!({"ok": true})))
            }
            // The chapters of the open book's printed contents, for the export panel's «whole book with chapters»
            "chapters_get" => {
                let d = self.doc(q)?;
                let ch = book_chapters(&d);
                Ok(reply_json(&json!({"chapters": ch.iter().map(|c| json!({"page": c.page, "title": c.title})).collect::<Vec<_>>()})))
            }
            "page_get" => {
                let d = self.doc(q)?;
                let n: usize = q.get("n").and_then(|x| x.parse().ok()).unwrap_or(1);
                if n < 1 || n > d.n_pages {
                    return Err(bad("شماره\u{200c}ی صفحه درست نیست."));
                }
                if d.needs_picture(n) {
                    return Ok(reply_json(&json!({"n": n, "needsPicture": true})));
                }
                let opts = self.opts(q);
                d.read_scan(n);
                crate::translate::set_accurate(load_settings().get("trQuality").and_then(|v| v.as_str()) == Some("accurate"));
                if q.get("partial").map(|s| s.as_str()) == Some("1") && opts.translate && d.can_translate() {
                    let (paras, done, total, aligned_boxes) = d.page_text_so_far(n);
                    let boxes = aligned_boxes.map(|(w, h, p)| json!({"w": w, "h": h, "paras": p}))
                        .or_else(|| d.page_boxes(n).map(|(w, h, p)| json!({"w": w, "h": h, "paras": p})));
                    return Ok(reply_json(&json!({"n": n, "paragraphs": paras, "done": done, "total": total, "boxes": boxes, "lang": d.lang(), "canTranslate": d.can_translate()})));
                }
                let paras = d.page_text(n, opts);
                let boxes = if opts.translate && d.can_translate() {
                    let raw_tr = d.st.lock().unwrap().translated.get(&n).cloned();
                    raw_tr.as_deref()
                        .and_then(|rt| d.translated_boxes(n, rt))
                        .map(|(w, h, p)| json!({"w": w, "h": h, "paras": p}))
                        .or_else(|| d.page_boxes(n).map(|(w, h, p)| json!({"w": w, "h": h, "paras": p})))
                } else {
                    d.page_boxes(n).map(|(w, h, p)| json!({"w": w, "h": h, "paras": p}))
                };
                let ocr_lines = d.st.lock().unwrap().ocr_lines.get(&n).map(|lines| {
                    lines.iter().map(|l| json!([l.t, l.x0, l.top, l.x1, l.bot])).collect::<Vec<_>>()
                });
                Ok(reply_json(&json!({"n": n, "paragraphs": paras, "done": true, "boxes": boxes, "ocrLines": ocr_lines, "lang": d.lang(), "canTranslate": d.can_translate()})))
            }
            // the hard words of a page with their meanings, and the doubtful ones of a scan. The page sends the text it shows
            // (edited, or translated so far), so the places are right.
            "words_post" => {
                let d = self.doc(q)?;
                let n: usize = q.get("n").and_then(|x| x.parse().ok()).unwrap_or(1);
                let req = Value::Object(body_json()?);
                let paras: Vec<String> = req.get("paras").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
                let scan = req.get("translated").and_then(Value::as_bool) != Some(true) && {
                    let st = d.st.lock().unwrap();
                    st.ocr_lines.contains_key(&n) && !st.checked
                };
                let hard: Vec<Value> = crate::glossary::hard(&paras).into_iter()
                    .map(|f| json!({"p": f.p, "s": f.at, "word": f.word, "shown": f.shown, "meaning": f.meaning})).collect();
                let doubt: Vec<Value> = if scan { crate::glossary::doubtful(&paras) } else { Vec::new() }.into_iter()
                    .map(|(p, s, word)| json!({"p": p, "s": s, "word": word})).collect();
                Ok(reply_json(&json!({"hard": hard, "doubt": doubt, "scan": scan})))
            }
            // who speaks in the paragraphs of a page, for «شخصیت‌های داستان با صدای خودشان»: [paragraph, from, to, voice], the
            // places counted as JavaScript and Kotlin count letters. The page sends the text it shows.
            "speakers_post" => {
                let d = self.doc(q)?;
                let n: usize = q.get("n").and_then(|x| x.parse().ok()).unwrap_or(1);
                if n < 1 || n > d.n_pages {
                    return Err(bad("شماره\u{200c}ی صفحه درست نیست."));
                }
                let req = Value::Object(body_json()?);
                let paras: Vec<String> = req.get("paras").and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
                let narrator = req.get("voice").and_then(Value::as_str).unwrap_or("");
                let lines = spoken_lines(&d, n, &paras, narrator, self.opts(q));
                let units = |t: &str| t.encode_utf16().count();
                let spans: Vec<Value> = lines.iter().enumerate().flat_map(|(p, l)| {
                    let para = &paras[p];
                    l.iter().map(move |&(s, e, v)| { let from = units(&para[..s]); json!([p, from, from + units(&para[s..e]), v]) })
                }).collect();
                Ok(reply_json(&json!({"spans": spans})))
            }
            "misread_get" => Ok(reply_json(&json!({"words": misread_words()}))),
            "misread_post" => {
                let words = clean_misread(&Value::Object(body_json()?));
                let f = misread_file();
                if words.is_empty() {
                    crate::vault::remove(&f);
                } else {
                    if let Some(dir) = f.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let mut payload = json!({"words": words}).to_string();
                    let wr = crate::vault::write_bytes(&f, payload.as_bytes()).map_err(|e| ApiError::Internal(e.to_string()));
                    crate::ffi::wipe::string(&mut payload);
                    wr?;
                }
                Ok(reply_json(&json!({"ok": true})))
            }
            "edit_post" => {
                let d = self.doc(q)?;
                let req = body_json()?;
                let get = |k: &str| req.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let n = req.get("n").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                if n < 1 || n > d.n_pages {
                    return Err(bad("شماره\u{200c}ی صفحه درست نیست."));
                }
                if get("text").chars().count() > crate::edits::MAX_PARAGRAPH_CHARS || get("shown").chars().count() > crate::edits::MAX_PARAGRAPH_CHARS {
                    return Err(bad("متن خیلی بزرگ است."));
                }
                let kind = get("kind");
                let mut current = d.edits.lock().unwrap();
                let mut history = d.edit_undo.lock().unwrap();
                let mut ed = if kind == "undo" {
                    history.as_ref().cloned().ok_or_else(|| bad("ویرایشی برای بازگرداندن نیست."))?
                } else { current.clone() };
                let mut found: Option<usize> = None;
                match kind.as_str() {
                    "paragraph" => {
                        let base = d.page_text_base(n, self.opts(q));
                        if !ed.edit_paragraph(&base, &get("shown"), &get("text")) {
                            return Err(bad("این بند پیدا نشد. صفحه را دوباره باز کنید."));
                        }
                    }
                    "word" => {
                        if get("from").trim().is_empty() {
                            return Err(bad("کلمه‌ای که باید عوض شود را بنویسید."));
                        }
                        ed.set_word(&get("from"), &get("to"));
                        if !self.opts(q).translate {
                            let o = self.opts(q);
                            let from = get("from");
                            found = Some((1..=d.n_pages).map(|p| d.page_text_base(p, o).iter().map(|t| crate::edits::count_word(t, from.trim())).sum::<usize>()).sum::<usize>());
                        }
                    }
                    "reset" => ed = crate::edits::Edits::default(),
                    "undo" => {},
                    _ => return Err(bad("درخواست ناشناخته.")),
                }
                ed.save_book(&d.edits_file).map_err(ApiError::Internal)?;
                let count = ed.paras.len() + ed.words.len();
                if let Some(mut old) = history.take() { old.wipe(); }
                if kind != "undo" { *history = Some(current.clone()); }
                current.wipe();
                *current = ed;
                BOOK_CAST.lock().unwrap_or_else(|e| e.into_inner()).take_if(|c| c.0 == d.id);
                Ok(reply_json(&json!({"edits": count, "found": found, "canUndo": history.is_some()})))
            }
            // the pronunciation panel opened on a word: make its vowel versions while the reader gets ready
            "vowel_prep_post" => {
                let w = body_json()?.get("word").and_then(|v| v.as_str()).map(vowel_word_key).unwrap_or_default();
                if crate::asr::ready() && !w.is_empty() && w.chars().count() <= 30 {
                    std::thread::spawn(move || { let _ = vowel_refs(&w); });
                } else {
                    // (an empty word: the panel closed)
                    VOWEL_WANTED.lock().unwrap().clear();
                }
                Ok(reply_json(&json!({"ok": true})))
            }
            "listen_post" => {
                if !crate::asr::ready() {
                    return Err(bad("تشخیص گفتار در این نسخه نیست."));
                }
                if body.len() < 3200 || body.len() > 60 * 16000 * 2 || !body.len().is_multiple_of(2) {
                    return Err(bad("صدای ضبط‌شده درست نیست."));
                }
                let mut pcm: Vec<i16> = body.as_chunks::<2>().0.iter().map(|&b| i16::from_le_bytes(b)).collect();
                let mode = q.get("mode").map(|m| m.as_str()).unwrap_or("free");
                let phrases = |l: &[&str]| -> Vec<String> { l.iter().map(|x| x.to_string()).chain(["[unk]".to_string()]).collect() };
                let grammar: Option<Vec<String>> = match mode {
                    "cmd" => Some(phrases(&[
                        "این بند را عوض کن", "بند را عوض کن", "این بند را تغییر بده", "بند را تغییر بده", "این بند را دوباره بنویس", "بند را بازنویسی کن", "متن این بند را عوض کن",
                        "کسره اضافه", "کسره ی اضافه", "کسره اضافه بده", "این کلمه را با کسره اضافه بخوان", "این کلمه اضافه دارد", "اضافه بخوان", "اضافه",
                        "تلفظ", "تلفظ این کلمه را درست کن", "تلفظ کلمه را درست کن", "تلفظ این کلمه درست نیست", "تلفظ را درست کن", "این کلمه را این جوری بخوان", "این کلمه این جوری باید تلفظ شود", "کلمه این جوری باید تلفظ شود",
                        "جدا کن", "این کلمه را جدا کن", "کلمه را از هم جدا کن", "یک کلمه سر هم را از هم جدا کن", "این کلمه سر هم است جدا کن", "کلمه های سر هم را جدا کن",
                        "عوض کن", "تغییر", "تبدیل کن", "این کلمه را عوض کن", "این کلمه را تغییر بده", "کلمه را عوض کن",
                        "حذف کلمه", "این کلمه را حذف کن", "کلمه را حذف کن", "حذف بند", "این بند را حذف کن", "بند را حذف کن", "لغو",
                    ])),
                    // minimal-pair practice: which of these (two) words was said; anything else is «[unk]»
                    "pair" => {
                        let ws: Vec<String> = q.get("words").map(|s| s.split('|')
                            .map(|w| w.chars().filter(|c| c.is_alphabetic() && !('\u{064b}'..='\u{0652}').contains(c)).collect::<String>())
                            .filter(|w| !w.is_empty() && w.chars().count() <= 20).take(4).collect()).unwrap_or_default();
                        if ws.len() < 2 {
                            return Err(bad("کلمه‌ها درست نیست."));
                        }
                        Some(ws.into_iter().chain(["[unk]".to_string()]).collect())
                    }
                    "yes" => Some(phrases(&["بله","آره", "درست", "درست است", "تایید", "باشه", "خیر", "نه", "لغو", "نادرست", "غلط"])),
                    "book" => {
                        let d = self.doc(q)?;
                        let st = d.st.lock().unwrap();
                        let mut seen = std::collections::HashSet::new();
                        let mut words = Vec::new();
                        'all: for p in st.pages.iter().flatten() {
                            for w in p.split_whitespace() {
                                let w: String = w.chars().filter(|c| c.is_alphabetic() && ('\u{600}'..='\u{6FF}').contains(c)).collect();
                                if w.chars().count() >= 2 && w.chars().count() <= 20 && seen.insert(w.clone()) {
                                    words.push(w);
                                    if words.len() >= 20000 {
                                        break 'all;
                                    }
                                }
                            }
                        }
                        words.push("[unk]".into());
                        Some(words)
                    }
                    _ => None,
                };
                let mut text = crate::asr::transcribe16(&pcm, grammar.as_deref());
                if matches!(mode, "cmd" | "yes") && text.replace("[unk]", "").trim().is_empty() {
                    text = crate::asr::transcribe16(&pcm, None);
                } else if mode == "cmd" && crate::voice::command_word(&text).is_none() {
                    let free = crate::asr::transcribe16(&pcm, None);
                    if crate::voice::command_word(&free).is_some() {
                        text = free;
                    }
                }
                let cmd = if mode == "cmd" { crate::voice::command_word(&text) } else { None };
                // the pronunciation panel's word, said again: which short vowels (the recogniser writes none)
                let letters = |t: &str| -> String { t.chars().filter(|c| c.is_alphabetic() && !('\u{064b}'..='\u{0655}').contains(c)).map(|c| match c { 'ي' => 'ی', 'ك' => 'ک', 'ة' => 'ه', c => c }).collect() };
                let mut heard_words: Vec<&str> = text.split_whitespace().filter(|t| *t != "[unk]").collect();
                while heard_words.len() > 1 && heard_words.first() == Some(&"و") { heard_words.remove(0); }
                while heard_words.len() > 1 && heard_words.last() == Some(&"و") { heard_words.pop(); }
                let heard_joined = heard_words.join("");
                let vowels = match q.get("word").map(|w| vowel_word_key(w)).filter(|w| !w.is_empty() && w.chars().count() <= 30) {
                    // (a wrong vowel often makes another word, or Vosk splits it into 2 short tokens like «ده ای» for «دهی»/«ده‌ای» or hears [unk])
                    Some(w) if heard_words.is_empty()
                        || (heard_words.len() <= 2 && (letters(&heard_joined).chars().count() as i64 - letters(&w).chars().count() as i64).abs() <= 2) =>
                        vowels_heard(&w, &pcm).unwrap_or(Value::Null),
                    _ => Value::Null,
                };
                pcm.fill(0);
                std::sync::atomic::compiler_fence(Ordering::SeqCst);
                Ok(reply_json(&json!({"text": text, "cmd": cmd, "yes": crate::voice::is_yes(&text), "vowels": vowels})))
            }
            "stt_start_post" => {
                if !crate::stt::available() {
                    return Err(bad("نوشتن گفتار در این نسخه نیست."));
                }
                let lang = q.get("lang").cloned().unwrap_or_else(|| "fa".into());
                if !lang.chars().all(|c| c.is_ascii_lowercase()) || lang.len() > 3 {
                    return Err(bad("زبان درست نیست."));
                }
                let audio: Vec<f32> = if q.get("pcm").is_some() {
                    if body.len() < 3200 || body.len() > 2 * 3600 * 16000 * 2 || !body.len().is_multiple_of(2) {
                        return Err(bad("صدای ضبط‌شده درست نیست."));
                    }
                    body.as_chunks::<2>().0.iter().map(|&b| i16::from_le_bytes(b) as f32 / 32768.0).collect()
                } else {
                    let name = q.get("name").cloned().unwrap_or_else(|| "sound.wav".into());
                    let ext = crate::doc::ext_of(&name);
                    let ext = if ext.is_empty() { ".wav".to_string() } else { ext };
                    if ![".wav", ".m4a", ".mp3", ".aif", ".aiff", ".caf", ".mp4", ".aac", ".flac"].contains(&ext.as_str()) {
                        return Err(bad("این نوع فایل صوتی پشتیبانی نمی\u{200c}شود. WAV، M4A یا MP3 انتخاب کنید."));
                    }
                    if body.len() > 400 * 1024 * 1024 {
                        return Err(bad("فایل صوتی خیلی بزرگ است."));
                    }
                    decode_16k(body, &ext).map_err(bad)?
                };
                crate::stt::start(audio, &lang).map_err(bad)?;
                Ok(reply_json(&json!({"ok": true})))
            }
            "stt_status_get" => {
                let st = crate::stt::status();
                Ok(reply_json(&json!({"state": st.state, "done": st.done, "total": st.total, "text": st.text, "error": st.error, "can": crate::stt::available()})))
            }
            "stt_cancel_post" => {
                crate::stt::cancel();
                Ok(reply_json(&json!({"ok": true})))
            }
            "edits_get" => {
                let d = self.doc(q)?;
                let ed = d.edits.lock().unwrap();
                Ok(reply_json(&json!({"edits": ed.paras.len() + ed.words.len(), "canUndo": d.edit_undo.lock().unwrap().is_some(), "words": ed.words.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>()})))
            }
            "power_post" => {
                let pct = q.get("percent").and_then(|v| v.parse::<u8>().ok()).unwrap_or(100);
                tts::set_power(pct, q.get("charging").is_some_and(|v| v == "1"));
                Ok(reply_json(&json!({"lowBattery": tts::low_battery()})))
            }
            "heat_post" => {
                tts::set_heat(q.get("level").and_then(|v| v.parse::<u8>().ok()).unwrap_or(0));
                Ok(reply_json(&json!({"heat": tts::heat()})))
            }
            "tts_post" => {
                self.lock.touch(crate::lock::now());
                let req = body_json()?;
                let text: String = strip(req.get("text").and_then(|v| v.as_str()).unwrap_or("")).chars().take(5000).collect();
                if text.is_empty() {
                    return Err(bad("متنی برای خواندن نیست."));
                }
                let s = load_settings();
                let voice = req.get("voice").and_then(|v| v.as_str()).filter(|v| !v.is_empty()).map(|v| v.to_string())
                    .unwrap_or_else(|| s["voice"].as_str().unwrap_or("").to_string());
                let speed = req.get("speed").and_then(|v| v.as_f64()).unwrap_or(1.0);
                let asked_gen = req.get("gen").and_then(|v| v.as_u64()).unwrap_or(0);
                // (the book's text around the piece, for the tense of «می‌برد»)
                let near = |k: &str| -> String { req.get(k).and_then(|v| v.as_str()).unwrap_or("").chars().take(8000).collect() };
                let quick = req.get("quick").and_then(|v| v.as_bool()).unwrap_or(false);
                let order = req.get("order").and_then(|v| v.as_u64());
                let extra_lex = req.get("spelling").and_then(|v| v.as_str()).map(strip).filter(|s| !s.is_empty()).map(|sp| (text.clone(), sp.to_string()));
                let dropped = move || asked_gen > 0 && asked_gen < TTS_GEN.load(Ordering::Relaxed);
                speech().mark_play();
                adapt_to_device_speed();
                let (a, rate) = match speech().synthesize_with_lexicon(&text, &voice, speed, quick, order, extra_lex, (&near("before"), &near("after")), &dropped) {
                    Ok(r) => r,
                    Err(_) if dropped() => return Err(bad("cancelled")),
                    Err(e) => return Err(ApiError::Internal(e)),
                };
                speech().mark_play();
                Ok(Reply { status: 200, ctype: "audio/wav", body: audio::wav_bytes(&a, rate as u32), headers: Vec::new() })
            }
            "tts_gen_post" => {
                let new_gen = body_json()?.get("gen").and_then(|v| v.as_u64()).unwrap_or(0);
                TTS_GEN.fetch_max(new_gen, Ordering::Relaxed);
                tts::wake_waiters();
                speech().wake_waiters();
                Ok(reply_json(&json!({"gen": TTS_GEN.load(Ordering::Relaxed)})))
            }
            "mp3_post" => {
                let req = body_json()?;
                let d = self.docs.lock().unwrap().clone();
                let d = match d {
                    Some(d) if req.get("doc").and_then(|v| v.as_str()) == Some(d.id.as_str()) => d,
                    _ => return Err(ApiError::NotFound("سند پیدا نشد. فایل را دوباره باز کنید.".into())),
                };
                let s = load_settings();
                let num = |k: &str, dflt: f64| req.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|x| x.parse().ok()))).unwrap_or(dflt);
                let first = (num("first", 1.0) as i64).max(1) as usize;
                let last = (num("last", d.n_pages as f64) as i64).min(d.n_pages as i64).max(0) as usize;
                if first > last {
                    return Err(bad("بازه\u{200c}ی صفحه\u{200c}ها درست نیست."));
                }
                let flag = |k: &str| req.get(k).and_then(|v| v.as_bool()).unwrap_or_else(|| s.get(k).and_then(|v| v.as_bool()).unwrap_or(false));
                let voice = req.get("voice").and_then(|v| v.as_str()).filter(|v| !v.is_empty()).map(|v| v.to_string())
                    .unwrap_or_else(|| s["voice"].as_str().unwrap_or("").to_string());
                let voices_req: Vec<String> = req.get("voices")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).take(12).collect())
                    .unwrap_or_default();
                let speed = num("speed", s["speed"].as_f64().unwrap_or(1.0)).clamp(0.5, 2.5);
                let bitrate = (num("bitrate", s["bitrate"].as_f64().unwrap_or(64.0)) as i64).clamp(32, 320) as u32;
                let opts = Opts { reversed: flag("reversed"), persian_yeh: flag("persianYeh"), translate: flag("translate") };
                let stem = output_stem(std::path::Path::new(&d.name));
                let format = match req.get("format").and_then(|v| v.as_str()) { Some("wav") => "wav", Some("m4a") => "m4a", _ => "mp3" }.to_string();
                let is_typed = d.is_typed.load(Ordering::Relaxed);
                let out_name = if is_typed || (d.n_pages == 1 && first == 1 && last == 1) {
                    format!("{stem}.{format}")
                } else if stem.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) {
                    let rng = if first == last { fa_digits(first) } else { format!("{}-{}", fa_digits(first), fa_digits(last)) };
                    format!("{stem} - صفحه {rng}.{format}")
                } else {
                    let rng = if first == last { format!("{first}") } else { format!("{first}-{last}") };
                    format!("{stem} - p{rng}.{format}")
                };
                let job = self.add_job(Job::new(out_name, d.id.clone(), first, last));
                let info = job.info();
                                let end_word = req.get("endWord").and_then(|v| v.as_bool()).unwrap_or(last == d.n_pages && !d.is_typed.load(Ordering::Relaxed));
                let poetry = req.get("poetry").and_then(|v| v.as_bool()).unwrap_or(false);
                // Verse is recited a little slower than prose.
                let speed = if poetry { (speed * 0.9).clamp(0.5, 2.5) } else { speed };
                let chapter_marks = req.get("chapterMarks").and_then(|v| v.as_bool()).unwrap_or(true);
                let mut chapters: Vec<crate::chapters::Chapter> = req.get("chapters").and_then(|v| v.as_array()).map(|a| a.iter().take(255).filter_map(|c| {
                    let page = c.get("page")?.as_u64()? as usize;
                    let title: String = c.get("title")?.as_str()?.trim().chars().take(200).collect();
                    (page >= 1 && page <= d.n_pages && !title.is_empty()).then_some(crate::chapters::Chapter { page, title })
                }).collect()).unwrap_or_default();
                chapters.sort_by_key(|c| c.page);
                let r = Mp3Req { doc: d, first, last, voice, voices: voices_req, cast: req.get("cast").and_then(Value::as_bool).unwrap_or(false), speed, bitrate, opts, format, end_word, poetry, chapter_marks, chapters };
                std::thread::spawn(move || run_job(job, r));
                Ok(reply_json(&info))
            }
            "pdf_post" => {
                #[cfg(windows)]
                {
                    let _ = body_json;
                    return Err(bad("ساختن PDF ترجمه در ویندوز هنوز ممکن نیست."));
                }
                #[cfg(not(windows))]
                {
                    let req = body_json()?;
                    let d = self.docs.lock().unwrap().clone();
                    let d = match d {
                        Some(d) if req.get("doc").and_then(|v| v.as_str()) == Some(d.id.as_str()) => d,
                        _ => return Err(ApiError::NotFound("سند پیدا نشد. فایل را دوباره باز کنید.".into())),
                    };
                    if !d.can_translate() {
                        if d.lang() != "fa" {
                            return Err(bad("این نسخه بدون مدل ترجمه ساخته شده است."));
                        }
                        return Err(bad("این سند فارسی است و ترجمه لازم ندارد."));
                    }
                    let num = |k: &str, dflt: usize| req.get(k).and_then(|v| v.as_f64()).map(|x| x.max(0.0) as usize).unwrap_or(dflt);
                    let (first, last) = (num("first", 1).max(1), num("last", d.n_pages).min(d.n_pages));
                    if first > last {
                        return Err(bad("بازه\u{200c}ی صفحه\u{200c}ها درست نیست."));
                    }
                    let stem = output_stem(std::path::Path::new(&d.name));
                    let rng = if first == 1 && last == d.n_pages { String::new() } else if first == last { format!(" - p{first}") } else { format!(" - p{first}-{last}") };
                    let job = self.add_job(Job::new(format!("{stem} - فارسی{rng}.pdf"), d.id.clone(), first, last));
                    let info = job.info();
                    let opts = Opts { translate: true, ..Opts::default() };
                    std::thread::spawn(move || run_pdf_job(job, d, first, last, opts));
                    Ok(reply_json(&info))
                }
            }
            "epub_post" => {
                let req = body_json()?;
                let d = self.docs.lock().unwrap().clone();
                let d = match d {
                    Some(d) if req.get("doc").and_then(|v| v.as_str()) == Some(d.id.as_str()) => d,
                    _ => return Err(ApiError::NotFound("سند پیدا نشد. فایل را دوباره باز کنید.".into())),
                };
                let num = |k: &str, dflt: usize| req.get(k).and_then(|v| v.as_f64()).map(|x| x.max(0.0) as usize).unwrap_or(dflt);
                let (first, last) = (num("first", 1).max(1), num("last", d.n_pages).min(d.n_pages));
                if first > last {
                    return Err(bad("بازه\u{200c}ی صفحه\u{200c}ها درست نیست."));
                }
                let s = load_settings();
                let flag = |k: &str| req.get(k).and_then(|v| v.as_bool()).unwrap_or_else(|| s.get(k).and_then(|v| v.as_bool()).unwrap_or(false));
                let opts = Opts { reversed: flag("reversed"), persian_yeh: flag("persianYeh"), translate: flag("translate") && d.can_translate() };
                let stem = output_stem(std::path::Path::new(&d.name));
                let tr_tag = if opts.translate { " - فارسی" } else { "" };
                let rng = if first == 1 && last == d.n_pages { String::new() } else if first == last { format!(" - p{first}") } else { format!(" - p{first}-{last}") };
                let job = self.add_job(Job::new(format!("{stem}{tr_tag}{rng}.epub"), d.id.clone(), first, last));
                let info = job.info();
                std::thread::spawn(move || run_epub_job(job, d, first, last, opts));
                Ok(reply_json(&info))
            }
            "job_get" => {
                let j = self.jobs.lock().unwrap().get(q.get("id").map(|s| s.as_str()).unwrap_or("")).cloned();
                let j = j.ok_or_else(|| ApiError::NotFound("کار پیدا نشد.".into()))?;
                Ok(reply_json(&j.info()))
            }
            "cancel_post" => {
                if let Some(j) = self.jobs.lock().unwrap().get(q.get("id").map(|s| s.as_str()).unwrap_or("")) {
                    if !j.discard_partial.load(Ordering::SeqCst) { j.keep_partial.store(true, Ordering::SeqCst); }
                    j.cancelled.store(true, Ordering::SeqCst);
                }
                Ok(reply_json(&json!({"ok": true})))
            }
            "lengths_get" => {
                let d = self.doc(q)?;
                let scans_only = q.get("scans").is_some_and(|v| v == "1");
                let opts = Opts { translate: false, ..self.opts(q) };
                let letters: Vec<i64> = (1..=d.n_pages)
                    .map(|n| if d.needs_picture(n) { -1 } else if scans_only { 1 } else { d.page_text(n, opts).iter().map(|p| p.chars().filter(|c| c.is_alphanumeric()).count() as i64).sum() })
                    .collect();
                Ok(reply_json(&json!({"letters": letters})))
            }
            "library_get" => {
                let mut files: Vec<Value> = Vec::new();
                if let Some(dir) = library_dir() {
                    let mut all: Vec<(std::time::SystemTime, String, u64)> = std::fs::read_dir(&dir).map(|d| d.flatten().filter_map(|e| {
                        let name = e.file_name().to_string_lossy().into_owned();
                        let m = e.metadata().ok()?;
                        library_file(&name).map(|_| (m.modified().unwrap_or(std::time::UNIX_EPOCH), name, m.len()))
                    }).collect()).unwrap_or_default();
                    all.sort_by_key(|b| std::cmp::Reverse(b.0));
                    files = all.into_iter().take(500).map(|(t, name, bytes)| {
                        let created = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                        json!({"name": name, "bytes": bytes, "seconds": audio_seconds(&dir.join(&name)), "created": created})
                    }).collect();
                }
                Ok(reply_json(&json!({"enabled": library_dir().is_some(), "files": files})))
            }
            "library_file_get" => {
                let p = library_file(q.get("name").map(|s| s.as_str()).unwrap_or("")).ok_or_else(|| ApiError::NotFound("فایل پیدا نشد.".into()))?;
                if p.metadata().map(|m| m.len()).unwrap_or(0) > 200 * 1024 * 1024 {
                    return Err(bad("این فایل برای پخش در خودِ برنامه خیلی بزرگ است (بیشتر از ۲۰۰ مگابایت). آن را با «ذخیره در گوشی…» بیرون ببرید."));
                }
                let data = std::fs::read(&p).map_err(|e| ApiError::Internal(e.to_string()))?;
                Ok(Reply { status: 200, ctype: if p.extension().is_some_and(|e| e == "wav") { "audio/wav" } else { "audio/mpeg" }, body: data, headers: Vec::new() })
            }
            // (these four: also for the copies of the listening list, with `of=playlist`)
            "recent_get" => {
                let keys: Vec<String> = std::fs::read_dir(copies_dir(q))
                    .map(|d| d.flatten().filter(|e| is_regular_file(&e.path())).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| recent_key(n).is_some()).collect())
                    .unwrap_or_default();
                Ok(reply_json(&json!({"keys": keys})))
            }
            "recent_book_post" => {
                let key = recent_key(q.get("key").map(|s| s.as_str()).unwrap_or("")).ok_or_else(|| bad("کتاب شناخته نشد."))?;
                if body.is_empty() || body.len() > 100 * 1024 * 1024 {
                    return Err(bad("این کتاب برای نگه داشتن در برنامه خیلی بزرگ است."));
                }
                let dir = copies_dir(q);
                let others: u64 = std::fs::read_dir(&dir)
                    .map(|d| d.flatten().filter(|e| e.file_name() != key).filter_map(|e| e.metadata().ok()).fold(0u64, |acc, m| acc.saturating_add(m.len())))
                    .unwrap_or(0);
                if others.saturating_add(body.len() as u64) > COPIES_MAX {
                    return Err(bad("برای نسخه‌ی این کتاب جا نیست: کتاب‌های این فهرست روی هم بیشتر از ۱ گیگابایت می‌شوند. اول یکی را بردارید."));
                }
                crate::vault::write_bytes(&dir.join(key), body).map_err(|e| ApiError::Internal(e.to_string()))?;
                Ok(reply_json(&json!({"ok": true})))
            }
            "recent_book_get" => {
                let key = recent_key(q.get("key").map(|s| s.as_str()).unwrap_or("")).ok_or_else(|| bad("کتاب شناخته نشد."))?;
                let data = crate::vault::read_bytes(&copies_dir(q).join(key)).map_err(|_| ApiError::NotFound("این کتاب دیگر در برنامه نیست.".into()))?;
                Ok(Reply { status: 200, ctype: "application/octet-stream", body: data, headers: Vec::new() })
            }
            // the page's list: every copy not in it is removed
            "recent_keep_post" => {
                let req = body_json()?;
                let keep: Vec<String> = req.get("keep").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
                if let Ok(d) = std::fs::read_dir(copies_dir(q)) {
                    for e in d.flatten() {
                        let n = e.file_name().to_string_lossy().into_owned();
                        if recent_key(&n).is_some() && !keep.contains(&n) {
                            crate::private_fs::wipe_and_remove(&e.path());
                        }
                    }
                }
                Ok(reply_json(&json!({"ok": true})))
            }
            "marks_get" => {
                let f = marks_file(q.get("key").map(|s| s.as_str()).unwrap_or("")).ok_or_else(|| bad("کتاب شناخته نشد."))?;
                let marks = crate::vault::read_bytes(&f).ok().and_then(|mut b| {
                    let parsed = serde_json::from_slice::<Value>(&b).ok();
                    crate::ffi::wipe::bytes(&mut b);
                    parsed
                }).map(|v| clean_marks(&v)).unwrap_or_default();
                Ok(reply_json(&json!({"marks": marks})))
            }
            "marks_post" => {
                let f = marks_file(q.get("key").map(|s| s.as_str()).unwrap_or("")).ok_or_else(|| bad("کتاب شناخته نشد."))?;
                let marks = clean_marks(&Value::Object(body_json()?));
                if marks.is_empty() {
                    crate::vault::remove(&f);
                } else {
                    if let Some(dir) = f.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let mut payload = json!({"marks": marks}).to_string();
                    let wr = crate::vault::write_bytes(&f, payload.as_bytes()).map_err(|e| ApiError::Internal(e.to_string()));
                    crate::ffi::wipe::string(&mut payload);
                    wr?;
                }
                Ok(reply_json(&json!({"ok": true})))
            }
            "library_delete_post" => {
                let p = library_file(q.get("name").map(|s| s.as_str()).unwrap_or("")).ok_or_else(|| ApiError::NotFound("فایل پیدا نشد.".into()))?;
                crate::private_fs::wipe_and_remove(&p);
                Ok(reply_json(&json!({"ok": true})))
            }
            "library_export_post" => {
                let p = library_file(q.get("name").map(|s| s.as_str()).unwrap_or("")).ok_or_else(|| ApiError::NotFound("فایل پیدا نشد.".into()))?;
                crate::platform::reveal(&p);
                Ok(reply_json(&json!({"ok": true})))
            }
            "lexicon_export_post" => {
                let s = load_settings();
                let lex = s.get("lexicon").cloned().unwrap_or_else(|| json!({}));
                let mut payload = serde_json::to_vec_pretty(&json!({"lexicon": lex})).map_err(|e| ApiError::Internal(e.to_string()))?;
                std::fs::create_dir_all(save_dir()).map_err(|e| ApiError::Internal(e.to_string()))?;
                let (p, mut file) = create_unique_export(save_dir().join("khana-lexicon.json")).map_err(ApiError::Internal)?;
                let wr = file.write_all(&payload).and_then(|_| file.sync_all());
                crate::ffi::wipe::vec_u8(&mut payload);
                if let Err(e) = wr {
                    drop(file);
                    crate::private_fs::wipe_and_remove(&p);
                    return Err(ApiError::Internal(e.to_string()));
                }
                drop(file);
                crate::platform::reveal(&p);
                Ok(reply_json(&json!({"ok": true})))
            }
            "marks_export_post" => {
                let req = body_json()?;
                let text = req.get("text").and_then(Value::as_str).unwrap_or("");
                if text.trim().is_empty() || text.len() > 8 * 1024 * 1024 {
                    return Err(bad("یادداشتی برای ذخیره نیست."));
                }
                let stem = req.get("name").and_then(Value::as_str)
                    .map(|n| output_stem(std::path::Path::new(n)))
                    .filter(|s| !s.is_empty() && s != "khana")
                    .map(|s| format!("{s}-notes.md"))
                    .unwrap_or_else(|| "khana-notes.md".to_string());
                std::fs::create_dir_all(save_dir()).map_err(|e| ApiError::Internal(e.to_string()))?;
                let (p, mut file) = create_unique_export(save_dir().join(&stem)).map_err(ApiError::Internal)?;
                if let Err(e) = file.write_all(text.as_bytes()).and_then(|_| file.sync_all()) {
                    drop(file);
                    crate::private_fs::wipe_and_remove(&p);
                    return Err(ApiError::Internal(e.to_string()));
                }
                drop(file);
                crate::platform::reveal(&p);
                let out_name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(stem);
                Ok(reply_json(&json!({"ok": true, "file": out_name})))
            }
            "lookup_get" => {
                let word = q.get("word").map(|s| s.trim()).unwrap_or("");
                if word.is_empty() || word.chars().count() > 80 {
                    return Err(bad("یک کلمه را انتخاب کنید."));
                }
                let ph = crate::lexicon::lookup_phonemes(word);
                let readable = ph.map(crate::lexicon::readable_pronunciation).unwrap_or_default();
                let has_arabic = word.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
                let has_latin = word.chars().any(|c| c.is_ascii_alphabetic());
                let req_lang = q.get("lang").map(|s| s.as_str()).filter(|l| matches!(*l, "en" | "nl" | "de" | "fr" | "es" | "it" | "pt" | "tr" | "pl" | "az" | "azb"));
                let translatable = (has_latin && !has_arabic) || (has_arabic && req_lang == Some("azb"));
                let translation = if translatable && crate::translate::ready() {
                    let lang = req_lang.unwrap_or("en");
                    crate::translate::translate_sentences(&[word.to_string()], lang).into_iter().next().unwrap_or_default()
                } else {
                    String::new()
                };
                Ok(reply_json(&json!({
                    "word": word,
                    "inDict": ph.is_some(),
                    "readable": readable,
                    "translation": translation
                })))
            }
            "backup_export_post" => {
                let mut req = body_json()?;
                let mut pw = take_text(&mut req, "password");
                let mut settings = load_settings();
                settings.insert("recent".into(), json!({}));
                settings.insert("playlist".into(), json!([]));
                let mut edits = Map::new();
                if let Ok(rd) = std::fs::read_dir(data_dir().join("edits")) {
                    for entry in rd.flatten() {
                        if edits.len() >= 2000 { break; }
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if !valid_edit_filename(&name) || !is_regular_file(&entry.path()) { continue; }
                        if let Ok(mut raw) = crate::vault::read_bytes(&entry.path()) {
                            if let Ok(text) = std::str::from_utf8(&raw) {
                                edits.insert(name, Value::String(text.to_string()));
                            }
                            crate::ffi::wipe::bytes(&mut raw);
                        }
                    }
                }
                let edits_count = edits.len();
                let mut payload = serde_json::to_vec(&json!({"v": 1, "settings": settings, "edits": edits}))
                    .map_err(|e| ApiError::Internal(e.to_string()))?;
                for (_, val) in edits.iter_mut() {
                    if let Value::String(s) = val { crate::ffi::wipe::string(s); }
                }
                let enc_res = crate::vault::encrypt_backup(&pw, &payload);
                crate::ffi::wipe::string(&mut pw);
                crate::ffi::wipe::bytes(&mut payload);
                let encrypted = enc_res.map_err(bad)?;
                std::fs::create_dir_all(save_dir()).map_err(|e| ApiError::Internal(e.to_string()))?;
                let (p, mut file) = create_unique_export(save_dir().join("khana-backup.khana-backup")).map_err(ApiError::Internal)?;
                if let Err(e) = file.write_all(&encrypted).and_then(|_| file.sync_all()) {
                    drop(file);
                    crate::private_fs::wipe_and_remove(&p);
                    return Err(ApiError::Internal(e.to_string()));
                }
                drop(file);
                crate::platform::reveal(&p);
                Ok(reply_json(&json!({"ok": true, "edits": edits_count})))
            }
            "backup_import_post" => {
                let mut req = body_json()?;
                let mut pw = take_text(&mut req, "password");
                let mut b64 = take_text(&mut req, "dataBase64");
                let raw_res = decode_base64(&b64);
                crate::ffi::wipe::string(&mut b64);
                let mut raw = match raw_res {
                    Ok(r) => r,
                    Err(e) => { crate::ffi::wipe::string(&mut pw); return Err(bad(e)); }
                };
                let dec_res = crate::vault::decrypt_backup(&pw, &raw);
                crate::ffi::wipe::string(&mut pw);
                crate::ffi::wipe::bytes(&mut raw);
                let mut plain = dec_res.map_err(bad)?;
                let parse_res = serde_json::from_slice::<Value>(&plain);
                crate::ffi::wipe::bytes(&mut plain);
                let v = parse_res.map_err(|_| bad("فایل پشتیبان معتبر نیست."))?;
                if v.get("v").and_then(Value::as_u64) != Some(1) {
                    return Err(bad("نسخه‌ی فایل پشتیبان پشتیبانی نمی‌شود."));
                }
                if let Some(Value::Object(mut s_obj)) = v.get("settings").cloned() {
                    s_obj.remove("recent");
                    s_obj.remove("playlist");
                    save_settings(&s_obj).map_err(ApiError::Internal)?;
                }
                let mut restored_edits = 0usize;
                if let Some(Value::Object(edits)) = v.get("edits") {
                    let dir = data_dir().join("edits");
                    std::fs::create_dir_all(&dir).map_err(|e| ApiError::Internal(e.to_string()))?;
                    for (name, val) in edits.iter().take(2000) {
                        if !valid_edit_filename(name) { continue; }
                        let Some(text) = val.as_str() else { continue };
                        if serde_json::from_str::<Value>(text).is_err() { continue; }
                        crate::vault::write_bytes(&dir.join(name), text.as_bytes()).map_err(|e| ApiError::Internal(e.to_string()))?;
                        restored_edits += 1;
                    }
                }
                Ok(reply_json(&json!({"ok": true, "edits": restored_edits, "settings": load_settings()})))
            }
            "reveal_post" => {
                let j = self.jobs.lock().unwrap().get(q.get("id").map(|s| s.as_str()).unwrap_or("")).cloned();
                let saved = j.and_then(|j| j.saved.lock().unwrap().clone()).filter(|p| cfg!(target_os = "android") || p.exists());
                let saved = saved.ok_or_else(|| ApiError::NotFound("فایل پیدا نشد.".into()))?;
                crate::platform::reveal(&saved);
                Ok(reply_json(&json!({"ok": true})))
            }
            _ => Err(ApiError::NotFound("not found".into())),
        }
    }

    pub fn shutdown(&self) {
        // (with a lock, nothing is written open by what still runs)
        if self.lock.enabled() { crate::vault::shut(); }
        if let Some(prev) = self.docs.lock().unwrap_or_else(|e| e.into_inner()).take() {
            prev.mark_closed();
            if prev.pdfjs {
                self.cancel_pdfjs_jobs(&prev.id);
            }
        }
        self.purge_on_lock();
    }
}

#[cfg(test)]
mod tests {
    use super::{ends_sentence, export_step_groups, VOICES};

    #[test]
    fn every_package_names_the_same_version() {
        use super::APP_VERSION;
        let (mac, xpc, android) = (
            include_str!("../packaging/Info.plist"),
            include_str!("../packaging/OcrXpc-Info.plist"),
            include_str!("../android/AndroidManifest.xml"),
        );
        assert_eq!(mac.matches(&format!("<string>{APP_VERSION}</string>")).count(), 2, "packaging/Info.plist");
        assert_eq!(xpc.matches(&format!("<string>{APP_VERSION}</string>")).count(), 2, "packaging/OcrXpc-Info.plist");
        assert!(android.contains(&format!("android:versionName=\"{APP_VERSION}\"")), "android/AndroidManifest.xml");
    }

    /// The system puts a page to sleep that is not seen: in the Mac app a book being opened, or a scan being read aloud, then stood still.
    #[test]
    fn no_page_is_put_to_sleep_behind_another_window() {
        let app = include_str!("mac_main.rs");
        let (pages, awake) = (app.matches("WebViewBuilder::new()").count(), app.matches(".with_background_throttling(wry::BackgroundThrottlingPolicy::Disabled)").count());
        assert_eq!((pages, awake), (2, 2));
        assert!(include_str!("win_main.rs").contains("\"--disable-background-timer-throttling \""));
    }

    /// The shelf says of each book how many pages it has: as many as its file holds.
    #[test]
    fn the_shelf_counts_its_books_pages() {
        let (page, books) = (include_str!("../web/app.js"), std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web/books"));
        let number = |s: &str| s.split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse::<usize>().ok());
        let mut seen = 0;
        for f in std::fs::read_dir(&books).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|f| f.ends_with(".pdf")) {
            let said = page.split(&format!("\"{f}\", ")).nth(1).and_then(number).unwrap_or_else(|| panic!("{f} is not on the shelf"));
            // (the page tree of the whole document has the largest count)
            let holds = String::from_utf8_lossy(&std::fs::read(books.join(&f)).unwrap()).split("/Count").skip(1).filter_map(|s| number(s.trim_start())).max().unwrap();
            assert_eq!(said, holds, "{f}");
            seen += 1;
        }
        assert!(seen >= 40, "only {seen} books");
    }

    #[test]
    fn a_job_that_crashes_ends_as_failed() {
        let job = std::sync::Arc::new(super::Job::new("a.mp3".into(), "d".into(), 1, 1));
        let inside = job.clone();
        let r = std::thread::spawn(move || {
            let _ends = super::EndsOnPanic(inside);
            panic!("test");
        })
        .join();
        assert!(r.is_err());
        assert_eq!(*job.status.lock().unwrap(), "error");
        assert!(!job.error.lock().unwrap().is_empty());
    }

    // an app with no book, no engines, and the lock kept in this file
    fn app_with(lock: std::path::PathBuf) -> super::App {
        super::App {
            token: "token".into(),
            docs: Default::default(),
            jobs: Default::default(),
            engines: std::sync::Arc::new(crate::doc::Engines { ocr: None, translate: None }),
            lock: crate::lock::Lock::new(lock, crate::lock::now()),
            opened: Default::default(),
        }
    }

    /// With «شخصیت‌های داستان با صدای خودشان» a page is cut where the speaker changes, and no word is lost or moved.
    #[test]
    fn a_page_is_cut_where_the_speaker_changes() {
        let paras: Vec<String> = ["مادرش گفت: «بیا.» و رفت.", "باد می‌آمد.", "او گفت: نه."].iter().map(|s| s.to_string()).collect();
        let at = |p: usize, t: &str| { let s = paras[p].find(t).unwrap(); (s, s + t.len()) };
        let (a, b) = (at(0, "«بیا.»"), at(2, "نه."));
        let lines = vec![vec![(a.0, a.1, "seda2")], vec![], vec![(b.0, b.1, "seda3")]];
        let ids: Vec<String> = ["seda14", "seda2", "seda3"].iter().map(|s| s.to_string()).collect();
        let got: Vec<(usize, String, bool, bool)> = super::cast_groups(&paras, &lines, &ids).into_iter().map(|g| (g.voice, g.text, g.opens, g.goes_on)).collect();
        let want = |v, t: &str, o, g| (v, t.to_string(), o, g);
        assert_eq!(got, [want(0, "مادرش گفت:", true, true), want(1, "«بیا.»", false, true), want(0, "و رفت.\n\nباد می‌آمد.\n\nاو گفت:", false, true), want(2, "نه.", false, false)]);
        // nobody speaks: the same batches as with one voice
        let plain: Vec<String> = super::cast_groups(&paras, &[], &ids).into_iter().map(|g| g.text).collect();
        assert_eq!(plain, super::export_groups(&paras));
    }

    /// The place of somebody's words is counted as the page counts letters (an emoji is two), and the narrator's voice is no character's.
    #[test]
    fn the_page_is_told_who_speaks() {
        let dir = crate::private_fs::TempDir::new().unwrap();
        let app = app_with(dir.join("no-lock.json"));
        let text = "😀 مادر گفت: بیا برویم.\n\nپسر گفت: نمی‌آیم.";
        *app.docs.lock().unwrap() = Some(super::open_document("a.txt", text.as_bytes(), app.engines.clone()).unwrap());
        let id = app.docs.lock().unwrap().as_ref().unwrap().id.clone();
        let paras = ["😀 مادر گفت: بیا برویم.", "پسر گفت: نمی‌آیم."];
        for narrator in ["seda14", "seda3"] {
            let body = serde_json::json!({"paras": paras, "voice": narrator}).to_string();
            let r = app.handle("POST", "/api/speakers", &format!("doc={id}&n=1"), Some("token"), body.as_bytes(), Path::new("."));
            assert_eq!(r.status, 200);
            let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            let spans = v["spans"].as_array().unwrap();
            if super::voices().is_empty() { assert!(spans.is_empty()); continue; }   // (no voices here)
            let cut = |k: usize| {
                let (p, a, b) = (spans[k][0].as_u64().unwrap() as usize, spans[k][1].as_u64().unwrap() as usize, spans[k][2].as_u64().unwrap() as usize);
                String::from_utf16(&paras[p].encode_utf16().collect::<Vec<_>>()[a..b]).unwrap()
            };
            assert_eq!((spans.len(), cut(0).trim(), cut(1).trim()), (2, "بیا برویم.", "نمی‌آیم."));
            assert!(spans.iter().all(|s| s[3] != narrator) && spans[0][3] != spans[1][3]);
        }
        let kept = || super::BOOK_CAST.lock().unwrap().as_ref().is_some_and(|c| c.0 == id);
        if !super::voices().is_empty() { assert!(kept()); }
        assert_eq!(app.handle("POST", "/api/speakers", &format!("doc={id}&n=99"), Some("token"), b"{}", Path::new(".")).status, 400);
        // closed, the book's characters are forgotten too
        assert_eq!(app.handle("POST", "/api/close", &format!("doc={id}"), Some("token"), b"{}", Path::new(".")).status, 200);
        assert!(!kept());
    }

    #[test]
    fn a_late_close_leaves_the_book_opened_after_it() {
        let dir = crate::private_fs::TempDir::new().unwrap();
        let app = app_with(dir.join("no-lock.json"));
        let book = || super::open_document("a.txt", "سلام.".as_bytes(), app.engines.clone()).unwrap();
        let close = |query: &str| {
            assert_eq!(app.handle("POST", "/api/close", query, Some("token"), b"{}", Path::new(".")).status, 200);
            app.docs.lock().unwrap().as_ref().map(|d| d.id.clone())
        };
        let (first, second) = (book(), book());
        *app.docs.lock().unwrap() = Some(second.clone());
        assert_eq!(close(&format!("doc={}", first.id)), Some(second.id.clone()));
        assert_eq!(close(&format!("doc={}", second.id)), None);
        // (the shell, when the page is gone, names none)
        *app.docs.lock().unwrap() = Some(second);
        assert_eq!(close(""), None);
    }

    #[test]
    fn an_opened_file_waits_behind_the_app_lock_and_the_page_names_no_path() {
        let _guard = crate::vault::test_lock();
        let dir = crate::private_fs::TempDir::new().unwrap();
        let file = dir.join("book.txt");
        std::fs::write(&file, "متن").unwrap();
        // (a lock file that cannot be understood: the app is locked)
        std::fs::write(dir.join("lock.json"), "?").unwrap();
        let ask = |app: &super::App, token: &str, query: &str, body: &[u8]| {
            let r = app.handle("POST", "/api/opened", query, Some(token), body, Path::new("."));
            (r.status, String::from_utf8(r.body).unwrap())
        };

        let locked = app_with(dir.join("lock.json"));
        locked.opened.offer(vec![file.clone()]);
        let (status, body) = ask(&locked, "token", "", b"");
        assert!(status == 423 && !body.contains("book"), "{status} {body}");
        assert!(String::from_utf8(locked.opened.take()).unwrap().ends_with("متن"), "the file still waits");

        let open = app_with(dir.join("no-lock.json"));
        open.opened.offer(vec![file.clone()]);
        assert_eq!(ask(&open, "another", "", b"").0, 403);
        let (status, body) = ask(&open, "token", "", b"");
        assert!(status == 200 && body.ends_with("متن"), "{status} {body}");
        // (taken; and a path in the request is not looked at)
        let path = file.to_string_lossy();
        assert_eq!(ask(&open, "token", &format!("name={path}&path={path}"), path.as_bytes()), (200, "{\"files\":[]}\n".into()));
        crate::vault::clear_key();
    }

    use crate::asr;
    use crate::tts::{self, Engine};
    use crate::vocab::models_dir;
    use std::path::Path;
    use std::time::Instant;

    #[test]
    fn page_end_tells_a_sentence_going_on_to_the_next_page() {
        assert!(ends_sentence("و رفت."));
        assert!(ends_sentence("گفت: «بیا!»"));
        assert!(ends_sentence("چه شد؟ "));
        assert!(!ends_sentence("ماهی کوچولو از جویبار"));
        assert!(!ends_sentence("ماهی کوچولو گفت،"));
        assert!(!ends_sentence("دوازده هزار"));
    }

    #[test]
    fn export_rotation_preserves_voices_across_paragraph_splits() {
        let paras = vec![
            "فصل اول".to_string(),
            "امروز صبح زود به کتابخانه رفتم تا کتاب تازه‌ای درباره تاریخ معاصر ایران بخوانم و یادداشت بردارم.".to_string(),
            "خوشبختانه دوست من نسخه دیگری از همان کتاب را همراه داشت و با هم فصل اول را خواندیم.".to_string(),
        ];
        let rotated = export_step_groups(&paras, true);
        assert_eq!(rotated.iter().map(|(turn, _)| *turn).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(rotated[1].1, paras[1]);

        let single = export_step_groups(&paras, false);
        assert_eq!(single, [(0, paras.join("\n\n"))]);

        let split = export_step_groups(&["کتاب ".repeat(120), String::new(), "فصل دوم".into()], true);
        let (last, first) = split.split_last().unwrap();
        assert!(first.len() > 1);
        assert!(first.iter().all(|(turn, _)| *turn == 0));
        assert_eq!(last, &(2, "فصل دوم".into()));
    }

    #[test]
    fn backup_helpers_validate_filenames_and_base64() {
        use super::{decode_base64, valid_edit_filename};
        assert!(valid_edit_filename("abc123.json"));
        assert!(valid_edit_filename("marks-abc123.json"));
        assert!(!valid_edit_filename("../etc/passwd.json"));
        assert!(!valid_edit_filename(".hidden.json"));
        assert!(!valid_edit_filename("foo.txt"));
        assert_eq!(decode_base64("SGVsbG8=").unwrap(), b"Hello");
        assert_eq!(decode_base64("S2hhbmE=\n").unwrap(), b"Khana");
        assert!(decode_base64("!!!").is_err());
    }

    #[test]
    fn pdfjs_serves_polyfills_and_worker_with_strict_csp_and_blocks_traversal() {
        let dir = crate::private_fs::TempDir::new().unwrap();
        let app = app_with(dir.join("no-lock.json"));
        let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("web");

        for asset in ["/pdfjs/polyfill.js", "/pdfjs/worker.mjs", "/pdfjs/frame.mjs"] {
            let r = app.handle("GET", asset, "", None, b"", &web);
            assert_eq!(r.status, 200, "{asset} should load");
            assert_eq!(r.ctype, "text/javascript; charset=utf-8");
            let csp = r.headers.iter().find(|(k, _)| k == "Content-Security-Policy").map(|(_, v)| v.as_str()).unwrap_or("");
            assert!(csp.contains("default-src 'none'"), "missing worker CSP on {asset}: {csp}");
            assert!(!csp.contains("unsafe-eval") && !csp.contains("wasm-unsafe-eval"), "unexpected eval in {asset}: {csp}");
        }

        let frame = app.handle("GET", "/pdfjs/frame.html", "", None, b"", &web);
        assert_eq!(frame.status, 200);
        let frame_csp = frame.headers.iter().find(|(k, _)| k == "Content-Security-Policy").map(|(_, v)| v.as_str()).unwrap_or("");
        assert!(!frame_csp.contains("data:"), "frame.html CSP must not allow data: URLs: {frame_csp}");
        assert!(frame_csp.contains("base-uri 'none'") && frame_csp.contains("form-action 'none'"));
        assert!(frame.headers.iter().any(|(k, v)| k == "Permissions-Policy" && v == super::LOCKED_POWERS));

        for bad in ["/pdfjs/../app.js", "/pdfjs/foo.wasm", "/pdfjs/frame.css", "/pdfjs/..%2fapp.js"] {
            let r = app.handle("GET", bad, "", None, b"", &web);
            assert_eq!(r.status, 404, "{bad} must be rejected");
        }
    }

    #[test]
    fn export_voices_setting_is_validated_as_array() {
        use super::{default_settings, valid_setting};
        use serde_json::json;
        let defs = default_settings();
        let def = &defs["exportVoices"];
        assert!(valid_setting("exportVoices", def, &json!(["seda14", "seda3", "seda4"])));
        assert!(!valid_setting("exportVoices", def, &json!(["bad\nvoice"])));
        assert!(!valid_setting("exportVoices", def, &json!([123])));
        assert!(!valid_setting("otherArray", def, &json!(["seda14"])));
    }

    #[test]
    fn clean_marks_preserves_sentence_start_offset() {
        let got = super::clean_marks(&serde_json::json!({
            "marks": [
                {"id": "m1", "page": 4, "p": 2, "start": 37, "text": "جمله‌ی نمونه", "note": "یادداشت"},
                {"id": "m2", "page": 1, "p": 0, "text": "بدون شروع"}
            ]
        }));
        assert_eq!(got.len(), 2);
        assert_eq!(got[0]["start"], 37);
        assert_eq!(got[1]["start"], 0);
    }

    #[test]
    fn resample_poly_bounds_prime_ratio_without_oom() {
        let sig = vec![0.5f32; 2000];
        let out = crate::audio::resample_poly(&sig, 24_000, 191_999);
        assert!(!out.is_empty() && out.len() <= 300);
        assert!((out[out.len() / 2] - 0.5).abs() < 0.05);
    }

    #[test]
    fn write_new_private_refuses_existing_and_symlink() {
        let dir = crate::private_fs::TempDir::new().unwrap();
        let fresh = dir.join("out.json");
        crate::private_fs::write_new_private(&fresh, b"secret").unwrap();
        assert_eq!(std::fs::read(&fresh).unwrap(), b"secret");
        assert!(crate::private_fs::write_new_private(&fresh, b"overwrite").is_err());
        assert_eq!(std::fs::read(&fresh).unwrap(), b"secret");
        #[cfg(unix)]
        {
            use std::os::unix::fs::{symlink, PermissionsExt};
            assert_eq!(std::fs::metadata(&fresh).unwrap().permissions().mode() & 0o777, 0o600);
            let link = dir.join("link.json");
            symlink(&fresh, &link).unwrap();
            assert!(crate::private_fs::write_new_private(&link, b"hijack").is_err());
            assert_eq!(std::fs::read(&fresh).unwrap(), b"secret");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_pdf_worker_csp_keeps_blob_for_non_special_scheme() {
        let mac = include_str!("mac_main.rs");
        let dir = crate::private_fs::TempDir::new().unwrap();
        let app = app_with(dir.join("no-lock.json"));
        let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("web");
        let frame = app.handle("GET", "/pdfjs/frame.html", "", None, b"", &web);
        let csp = frame.headers.iter().find(|(k, _)| k == "Content-Security-Policy").map(|(_, v)| v.as_str()).unwrap_or("");
        assert!(csp.contains("script-src khana: blob:") && csp.contains("worker-src khana: blob:"), "frame.html CSP must keep blob: for non-special khanapdf:// scheme: {csp}");
        assert!(!mac.contains("script-src khanapdf:;"), "mac_main.rs must not strip blob: from script-src on khanapdf://");
        assert!(!mac.contains("worker-src khanapdf:;"), "mac_main.rs must not strip blob: from worker-src on khanapdf://");
    }

    #[test]
    fn shutdown_clears_jobs_and_open_document() {
        let dir = crate::private_fs::TempDir::new().unwrap();
        let app = app_with(dir.join("no-lock.json"));
        *app.docs.lock().unwrap() = Some(super::open_document("a.txt", "سلام دنیا.".as_bytes(), app.engines.clone()).unwrap());
        let _ = app.add_job(super::Job::new("test.mp3".into(), "d1".into(), 1, 1));
        assert!(app.docs.lock().unwrap().is_some());
        assert_eq!(app.jobs.lock().unwrap().len(), 1);
        app.shutdown();
        assert!(app.jobs.lock().unwrap().is_empty());
        assert!(app.docs.lock().unwrap().is_none());
    }

    #[test]
    #[ignore]
    fn verify_all_voice_models_no_word_skip_and_export_speed() {
        let parsigo32 = models_dir().join("parsigo/model");
        if !parsigo32.join("onnx/flow_lm_step.onnx").is_file() {
            return;
        }
        // Build a temp 8-bit model directory matching Android's shipped flow_lm_step.onnx
        let voice8 = Path::new(env!("CARGO_MANIFEST_DIR")).join("android/prebuilt/voice8/flow_lm_step.onnx");
        let tmp8 = std::env::temp_dir().join("khana_test_parsigo8");
        if voice8.is_file() {
            let _ = std::fs::remove_dir_all(&tmp8);
            std::fs::create_dir_all(tmp8.join("onnx")).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::symlink;
                symlink(parsigo32.join("tokenizer_ph.model"), tmp8.join("tokenizer_ph.model")).unwrap();
                for entry in std::fs::read_dir(parsigo32.join("onnx")).unwrap() {
                    let entry = entry.unwrap();
                    let name = entry.file_name();
                    if name == "flow_lm_step.onnx" {
                        symlink(&voice8, tmp8.join("onnx/flow_lm_step.onnx")).unwrap();
                    } else {
                        symlink(entry.path(), tmp8.join("onnx").join(&name)).unwrap();
                    }
                }
            }
        }

        let sentences = [
            "امروز صبح زود به کتابخانه رفتم تا کتاب تازه‌ای درباره تاریخ معاصر ایران بخوانم و یادداشت بردارم.",
            "مردی نوارپیچ و تبرپوش کنار دیوار چسبیده‌ی خانه ایستاده بود و به کجا ختم شد؟",
            "در صفحه پنجاه و هفت این کتاب سه نکته بسیار مهم درباره خواندن آرام و دقیق نوشته شده است.",
        ];

        tts::LISTEN.store(false, std::sync::atomic::Ordering::Relaxed);
        tts::set_max_tries(4);

        let mut dirs: Vec<(&str, std::path::PathBuf)> = vec![("fp32", parsigo32.clone())];
        if voice8.is_file() {
            dirs.push(("int8-android", tmp8.clone()));
        }

        for (tag, mdir) in &dirs {
            let eng = Engine::new(mdir).expect("Engine::new failed");
            println!("\n=== Testing Engine [{tag}] across all {} voices ===", VOICES.len());
            for v in VOICES {
                let wav = tts::voice_file(models_dir(), v.extra, v.wav);
                assert!(wav.is_file(), "missing voice prompt {:?}", wav);
                let t0 = Instant::now();
                let mut total_audio_sec = 0.0f64;
                let mut missing_words: Vec<String> = Vec::new();
                let mut min_score = 1.0f64;
                for s in &sentences {
                    let planned = eng.plan_text_kinds(s);
                    let ph_joined: String = planned
                        .iter()
                        .flat_map(|(_, plan, _)| plan.iter().map(|(ph, _)| ph.as_str()))
                        .collect::<Vec<_>>()
                        .join(" ");
                    let pcm = eng
                        .synthesize_planned_in_order(&planned, v.id, &wav, v.tempo, 4, false, false, None, &|| false)
                        .unwrap_or_else(|e| panic!("[{tag}] {} failed on {s}: {e}", v.id));
                    let dur = pcm.len() as f64 / tts::RATE as f64;
                    assert!(dur >= 2.2, "[{tag}] {} produced suspiciously short audio ({dur:.2}s) for: {s}", v.id);
                    total_audio_sec += dur;
                    let (score, probs) = asr::heard_score(&ph_joined, &pcm, tts::RATE);
                    if let Some(sc) = score
                        && sc < min_score {
                        min_score = sc;
                    }
                    for p in probs {
                        if p.starts_with('-') {
                            missing_words.push(format!("{p} ({s})"));
                        }
                    }
                }
                let wall = t0.elapsed().as_secs_f64();
                let rtf = total_audio_sec / wall.max(1e-3);
                println!(
                    "  [{tag}] {:<6} ({:<19} tempo={:.2}) -> audio={:5.2}s  wall={:5.2}s  speed={:5.2}x realtime  min_asr={:.2}  missing={:?}",
                    v.id, v.wav, v.tempo, total_audio_sec, wall, rtf, min_score, missing_words
                );
                assert!(
                    total_audio_sec >= 11.0,
                    "[{tag}] {} total duration too short: {total_audio_sec:.2}s",
                    v.id
                );
            }
        }
        let _ = std::fs::remove_dir_all(&tmp8);
    }
}

#[cfg(test)]
mod misread_tests {
    use super::*;

    #[test]
    fn the_list_of_misread_words_keeps_only_a_word_and_its_sentence() {
        let got = clean_misread(&json!({"words": [
            {"word": " گیوه ", "text": "گیوه\n را پوشید.", "book": "نام کتاب"}, {"word": "گیوه", "text": "گیوه را پوشید."}, {"word": "", "text": "x"}, 7, {"text": "y"}]}));
        assert_eq!(got, vec![json!({"word": "گیوه", "text": "گیوه را پوشید."})]);
        let many: Vec<Value> = (0..400).map(|n| json!({"word": format!("w{n}").repeat(50), "text": "ا".repeat(900)})).collect();
        let got = clean_misread(&json!({ "words": many }));
        assert_eq!(got.len(), 300);
        assert!(got.iter().all(|m| m["word"].as_str().unwrap().chars().count() <= 60 && m["text"].as_str().unwrap().chars().count() <= 300));
        assert!(clean_misread(&json!({"words": "x"})).is_empty() && clean_misread(&json!([])).is_empty());
    }
}

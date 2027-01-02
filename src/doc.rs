
use crate::consts::*;
use crate::pyre::*;
use crate::text::*;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::{Arc, Mutex};

pub const TEXTUTIL_TYPES: &[&str] = &[".doc", ".rtf"];
/// The Mac's own tool needs a moment for a long book; on a damaged file it may never come back
const TEXTUTIL_TIME: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Opts {
    pub reversed: bool,
    pub persian_yeh: bool,
    pub translate: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { reversed: false, persian_yeh: true, translate: true }
    }
}

pub type OcrEngineFn = Box<dyn Fn(&[u8], usize, usize, &mut crate::ocr::Trace) -> Vec<String> + Send + Sync>;
pub type TranslateEngineFn = Box<dyn Fn(&[String], &str) -> Vec<String> + Send + Sync>;
pub type PageBoxEntry = (f64, f64, Vec<Vec<[f64; 5]>>);
pub type GivenImage = (Vec<u8>, usize, usize);

pub struct Engines {
    pub ocr: Option<OcrEngineFn>,
    pub translate: Option<TranslateEngineFn>,
}

pub struct State {
    pub pages: Vec<Vec<String>>,
    pub scanned: HashSet<usize>,
    pub ocr_lines: HashMap<usize, Vec<crate::ocr::Line>>,
    pub notes_after: HashMap<usize, bool>,
    pub translated: HashMap<usize, Vec<String>>,
    pub partial: HashMap<usize, Vec<String>>,
    pub title_fa: Option<String>,
    /// A scan whose text was checked by eye and comes with the app: none of its words is doubtful.
    pub checked: bool,
}

impl State {
    fn wipe(&mut self) {
        for p in self.pages.iter_mut() {
            crate::ffi::wipe::strings(p);
        }
        self.pages.clear();
        for line in self.ocr_lines.values_mut().flatten() {
            crate::ffi::wipe::string(&mut line.t);
        }
        self.ocr_lines.clear();
        for v in self.translated.values_mut().chain(self.partial.values_mut()) {
            crate::ffi::wipe::strings(v);
        }
        self.translated.clear();
        self.partial.clear();
        if let Some(t) = self.title_fa.as_mut() {
            crate::ffi::wipe::string(t);
        }
        self.title_fa = None;
    }
}

impl Drop for Document {
    fn drop(&mut self) {
        self.st.get_mut().unwrap_or_else(|e| e.into_inner()).wipe();
        for (px, _, _) in self.given.get_mut().unwrap_or_else(|e| e.into_inner()).values_mut() {
            crate::ffi::wipe::vec_u8(px);
        }
        self.given.get_mut().unwrap_or_else(|e| e.into_inner()).clear();
        for page in self.ocr_sample.get_mut().unwrap_or_else(|e| e.into_inner()).iter_mut() {
            crate::ffi::wipe::strings(page);
        }
        self.ocr_sample.get_mut().unwrap_or_else(|e| e.into_inner()).clear();
        for page in self.ocr_fallback.get_mut().unwrap_or_else(|e| e.into_inner()).values_mut() {
            crate::ffi::wipe::strings(page);
        }
        self.ocr_fallback.get_mut().unwrap_or_else(|e| e.into_inner()).clear();
        crate::ffi::wipe::string(&mut self.name);
        for (_, s) in self.font_fix.iter_mut() {
            crate::ffi::wipe::string(s);
        }
        self.words.wipe();
        self.edits.get_mut().unwrap_or_else(|e| e.into_inner()).wipe();
        if let Some(previous) = self.edit_undo.get_mut().unwrap_or_else(|e| e.into_inner()) { previous.wipe(); }
        crate::ffi::wipe::strings(&mut self.running);
    }
}

pub const PICTURE_PAGE: &str = "در این صفحه فقط تصویر هست.";

pub struct Document {
    pub id: String,
    pub name: String,
    pub is_typed: std::sync::atomic::AtomicBool,
    pub is_finglish: std::sync::atomic::AtomicBool,
    pub closed: std::sync::atomic::AtomicBool,
    pub n_pages: usize,
    pub had_scans: bool,
    /// More than half of the pages were to be read by OCR when the book was opened
    mostly_ocr: bool,
    /// Of such a book, the first pages OCR has read
    ocr_sample: Mutex<Vec<Vec<String>>>,
    pub pictures: HashSet<usize>,
    /// The book's language. None: a scan of which no page has been read yet
    lang: Mutex<Option<&'static str>>,
    /// Scanned pages read since opening: the first few may still correct the language (an English cover on a Persian book)
    lang_pages: std::sync::atomic::AtomicUsize,
    pub font_fix: Vec<(char, String)>,
    words: DocWords,
    note_marks: Vec<Vec<u32>>,
    pub st: Mutex<State>,
    ocr_lock: Mutex<()>,
    mt_lock: Mutex<()>,
    mt_prefetch: std::sync::atomic::AtomicBool,
    engines: Arc<Engines>,
    pub pdfjs: bool,
    /// A text, Word or web file: its lines are the writer's own. (In a PDF or a picture a line without a Persian letter is mostly a
    /// running header, a note in the margin or what OCR made of a picture.)
    own_lines: bool,
    given: Mutex<HashMap<usize, GivenImage>>,
    /// The page whose picture OCR is reading now (0: none). Its picture has been given, and is not asked for again.
    being_read: std::sync::atomic::AtomicUsize,
    picture_cv: std::sync::Condvar,
    ocr_fallback: Mutex<HashMap<usize, Vec<String>>>,
    /// Pages whose text layer has too few known Persian words (a font that maps letters wrongly, or just many names):
    /// read by OCR as a trial, with (wins, losses) so far. After three losses and no win the trials stop.
    probes: Mutex<(HashSet<usize>, u32, u32)>,
    pub edits: Mutex<crate::edits::Edits>,
    pub edit_undo: Mutex<Option<crate::edits::Edits>>,
    pub edits_file: std::path::PathBuf,
    para_boxes: Vec<PageBoxEntry>,
    /// The book's running headers and footers (digits left out), dropped from pages read by OCR too
    running: Vec<String>,
}

pub fn ext_of(name: &str) -> String {
    let base = name.rsplit('/').next().unwrap_or(name);
    match base.rfind('.') {
        Some(i) if i > 0 && i + 1 < base.len() => base[i..].to_lowercase(),
        _ => String::new(),
    }
}

/// The OCR of a page whose text layer read oddly (a trial page, `Document::probes`) is taken only when it has clearly
/// more real Persian words: some PDFs' fonts map letters wrongly («عنیان» for «عنوان»), so only the picture is right.
fn ocr_probe_better(native: &[String], ocr: &[String]) -> bool {
    let word_count = |p: &[String]| p.iter().map(|s| split_ws(s).len()).sum::<usize>();
    let (native_words, ocr_words) = (word_count(native), word_count(ocr));
    if ocr_words < 15 || ocr_words * 10 < native_words * 7 {
        return false;
    }
    match (known_ratio(native), known_ratio(ocr)) {
        (Some(a), Some(b)) => b > a + 0.08,
        _ => false,
    }
}

/// A broken text layer against the uncut OCR page: Persian words only are counted, since a phone's recognition leaves
/// out a page's English lines (a reading list), and OCR must be far more real Persian
fn whole_page_better(native: &[String], whole: &[String]) -> bool {
    let persian = |p: &[String]| p.iter().flat_map(|s| split_ws(s)).filter(|w| w.chars().any(|c| ('\u{0621}'..='\u{06cc}').contains(&c))).count();
    let (native_words, whole_words) = (persian(native), persian(whole));
    whole_words >= 15 && whole_words * 10 >= native_words * 7
        && matches!((known_ratio(native), known_ratio(whole)), (Some(a), Some(b)) if b > a + 0.15)
}

fn ocr_candidate_better(native: &[String], ocr: &[String]) -> bool {
    let word_count = |p: &[String]| p.iter().map(|s| split_ws(s).len()).sum::<usize>();
    let native_words = word_count(native);
    let ocr_words = word_count(ocr);
    // A text layer that is not Persian at all (a font whose letters map to the wrong ones: «آگبٛی ْ ک ٚ»): its broken
    // letters count as many words, so OCR's real words are not held to that count, only to being clearly better
    if let (Some(a), Some(b)) = (known_ratio(native), known_ratio(ocr))
        && a < UNREADABLE_BELOW && ocr_words >= 30 && b >= a + 0.3 {
        return true;
    }
    if ocr_words < 8 || ocr_words * 10 < native_words * 7 {
        return false;
    }
    // A picture page whose own text is a header or a caption: only a real page of text (a scanned document) is taken,
    // not the few words OCR finds on a poster or a drawing
    if native_words < 30 && ocr_words < native_words + 30 {
        return false;
    }
    let vocab_ok = match (known_ratio(native), known_ratio(ocr)) {
        (Some(a), Some(b)) => b + 0.12 >= a,
        _ => true,
    };
    if !vocab_ok {
        return false;
    }
    let layout_improved = ocr.len() > native.len() || ocr_words * 10 > native_words * 11;
    let vocab_improved = match (known_ratio(native), known_ratio(ocr)) {
        (Some(a), Some(b)) => b > a + 0.05,
        _ => false,
    };
    layout_improved || vocab_improved
}

impl Document {
    fn new(name: &str, mut pages: Vec<Vec<String>>, font_fix: Vec<(char, String)>, note_marks: Vec<Vec<u32>>, engines: Arc<Engines>, images: Option<Vec<bool>>) -> Arc<Document> {
        let ocr_ready = engines.ocr.is_some();
        let pdfjs = images.is_some();
        let mut scanned: HashSet<usize> = HashSet::new();
        let has_images = |n: usize| images.as_ref().and_then(|im| im.get(n).copied()).unwrap_or(false);
        if pdfjs {
            for (n, page) in pages.iter().enumerate() {
                if page.is_empty() && ocr_ready && has_images(n) {
                    scanned.insert(n + 1);
                }
            }
        }
        let had_scans = scanned.len() * 2 > pages.len();
        let pictures = scanned.clone();
        let mut initial_fallbacks: Vec<(usize, Vec<String>)> = Vec::new();
        let mut probes: HashSet<usize> = HashSet::new();
        if pdfjs && ocr_ready {
            let repaired: Vec<Vec<String>> = pages.iter().map(|page| page.iter().map(|p| repair_default(p)).collect()).collect();
            let known: Vec<(usize, f64)> = repaired.iter().enumerate().filter_map(|(n, page)| Some((n + 1, known_ratio(page)?))).collect();
            if !known.is_empty() {
                let mut vals: Vec<f64> = known.iter().map(|x| x.1).collect();
                vals.sort_by(f64::total_cmp);
                if vals[known.len() / 2] < 0.42 {
                    for &(pno, _) in &known {
                        if !pages[pno - 1].is_empty() {
                            initial_fallbacks.push((pno, pages[pno - 1].clone()));
                        }
                        scanned.insert(pno);
                    }
                } else {
                    for &(pno, ratio) in &known {
                        if ratio < UNREADABLE_BELOW {
                            if !pages[pno - 1].is_empty() {
                                initial_fallbacks.push((pno, pages[pno - 1].clone()));
                            }
                            scanned.insert(pno);
                        } else if ratio < PROBE_BELOW && !pages[pno - 1].is_empty() && !scanned.contains(&pno) {
                            // Well-made Persian books score 0.93 or more on every page
                            initial_fallbacks.push((pno, pages[pno - 1].clone()));
                            probes.insert(pno);
                            scanned.insert(pno);
                        }
                    }
                }
            }
            for (n, page) in pages.iter().enumerate() {
                if !scanned.contains(&(n + 1)) && loose_letters(&repaired[n]) {
                    initial_fallbacks.push((n + 1, page.clone()));
                    scanned.insert(n + 1);
                }
                if latin_gibberish(page) {
                    scanned.insert(n + 1);
                }
            }
        }
        let mostly_ocr = (scanned.len() - probes.len()) * 2 > pages.len();
        move_credits(&mut pages, &scanned);
        drop_imprint_pages(&mut pages);
        drop_addresses(&mut pages);
        crate::text::turn_book_quotes(&mut pages);
        let n_pages = pages.len();
        let words = DocWords::count(&pages);
        let edits_file = crate::edits::file_for(name, n_pages, &crate::edits::fingerprint(&pages));
        let doc = Arc::new(Document {
            id: new_id(),
            name: name.to_string(),
            is_typed: std::sync::atomic::AtomicBool::new(false),
            is_finglish: std::sync::atomic::AtomicBool::new(false),
            closed: std::sync::atomic::AtomicBool::new(false),
            n_pages,
            had_scans,
            mostly_ocr,
            ocr_sample: Mutex::new(Vec::new()),
            pictures,
            lang: Mutex::new(None),
            lang_pages: std::sync::atomic::AtomicUsize::new(0),
            font_fix,
            words,
            note_marks,
            st: Mutex::new(State { pages, scanned, ocr_lines: HashMap::new(), notes_after: HashMap::new(), translated: HashMap::new(), partial: HashMap::new(), title_fa: None, checked: false }),
            ocr_lock: Mutex::new(()),
            mt_lock: Mutex::new(()),
            mt_prefetch: std::sync::atomic::AtomicBool::new(false),
            engines,
            pdfjs,
            own_lines: false,
            given: Mutex::new(HashMap::new()),
            being_read: std::sync::atomic::AtomicUsize::new(0),
            picture_cv: std::sync::Condvar::new(),
            ocr_fallback: Mutex::new(initial_fallbacks.into_iter().collect()),
            probes: Mutex::new((probes, 0, 0)),
            edits: Mutex::new(crate::edits::Edits::load_book(&edits_file)),
            edit_undo: Mutex::new(None),
            edits_file,
            para_boxes: Vec::new(),
            running: Vec::new(),
        });
        let mut first: Vec<usize> = doc.st.lock().unwrap().scanned.iter().copied().collect();
        first.sort();
        for n in first.into_iter().take(3) {
            if doc.raw(n, true).iter().any(|p| !p.is_empty()) {
                break;
            }
        }
        doc.settle_language();
        doc
    }

    /// The language as the pages read so far show it. A scanned book opens with no text at all, and was taken for Persian
    /// for good: every paragraph of an English scan was then dropped as a foreign line.
    fn settle_language(&self) {
        // (most of the book is read by OCR: the few pages left, a garbled cover or lists of foreign books, do not show
        // its language, so only the pages OCR has read do)
        if self.mostly_ocr {
            let read = self.ocr_sample.lock().unwrap();
            if !read.is_empty() {
                *self.lang.lock().unwrap() = Some(detect_language(&read));
            }
            return;
        }
        let lang = {
            let st = self.st.lock().unwrap();
            let view: Vec<Vec<String>> = st
                .pages
                .iter()
                .enumerate()
                .map(|(n, p)| if st.scanned.contains(&(n + 1)) && !self.probes.lock().unwrap().0.contains(&(n + 1)) { Vec::new() } else { p.clone() })
                .collect();
            let letters = view.iter().flatten().flat_map(|p| p.chars()).filter(|c| c.is_alphabetic()).take(40).count();
            if letters < 40 && !st.scanned.is_empty() { None } else { Some(detect_language(&view)) }
        };
        if lang.is_some() {
            *self.lang.lock().unwrap() = lang;
        }
    }

    pub fn page_boxes(&self, n: usize) -> Option<&PageBoxEntry> {
        self.para_boxes.get(n.saturating_sub(1)).filter(|b| !b.2.is_empty())
    }

    /// Returns exact 1-to-1 paragraph boxes aligned with translated paragraphs (so if any source
    /// paragraph translated to empty and was skipped, subsequent paragraph indices never drift!).
    pub fn translated_boxes(&self, n: usize, raw_tr: &[String]) -> Option<PageBoxEntry> {
        let (w, h, all) = self.page_boxes(n)?;
        let mut aligned = Vec::with_capacity(raw_tr.len());
        for (i, p) in raw_tr.iter().enumerate() {
            if !repair_default(p).is_empty() {
                aligned.push(all.get(i).cloned().unwrap_or_default());
            }
        }
        Some((*w, *h, aligned))
    }

    pub fn raw(self: &Arc<Self>, n: usize, ahead: bool) -> Vec<String> {
        let is_scanned = self.st.lock().unwrap().scanned.contains(&n);
        if is_scanned {
            {
                let _g = self.ocr_lock.lock().unwrap_or_else(|e| e.into_inner());
                if self.st.lock().unwrap().scanned.contains(&n) {
                    let picture = if self.pdfjs && self.engines.ocr.is_some() {
                        let mut given = self.given.lock().unwrap();
                        let picture = given.remove(&n);
                        if picture.is_some() {
                            self.being_read.store(n, std::sync::atomic::Ordering::SeqCst);
                        }
                        picture
                    } else { None };
                    let native_fallback = self.ocr_fallback.lock().unwrap().get(&n).cloned();
                    let mut trace = crate::ocr::Trace::default();
                    let mut paras = match &self.engines.ocr {
                        Some(ocr) if self.pdfjs => match picture {
                            // (a page at which OCR fails is one without text: the others are still read)
                            Some((mut gray, w, h)) => {
                                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                    let cover = if n <= 2 { crate::ocr::ocr_cover_names(&gray, w, h, &mut trace) } else { None };
                                    cover.unwrap_or_else(|| ocr(&gray, w, h, &mut trace))
                                })).unwrap_or_default();
                                crate::ffi::wipe::vec_u8(&mut gray);
                                res
                            }
                            None => return Vec::new(),
                        },
                        _ => Vec::new(),
                    };
                    let probe = self.probes.lock().unwrap().0.remove(&n);
                    if let Some(native) = native_fallback {
                        let loose = loose_letters(&native.iter().map(|p| repair_default(p)).collect::<Vec<_>>());
                        let mut better = if loose { reads_past_loose_letters(&native, &paras) }
                            else if probe { ocr_probe_better(&native, &paras) } else { ocr_candidate_better(&native, &paras) };
                        // (broken letters, and the footnote cut left out half of the page: the uncut page is read)
                        if loose && !better && reads_past_loose_letters(&native, &trace.whole) {
                            paras = std::mem::take(&mut trace.whole);
                            trace.positions = std::mem::take(&mut trace.whole_positions);
                            better = true;
                        }
                        // A broken text layer, and the footnote cut took half of the page (body text under a box or a
                        // gap): the uncut page is read instead of the broken text
                        if probe && !better && !loose {
                            let uncut = !trace.whole.is_empty();
                            if whole_page_better(&native, if uncut { &trace.whole } else { &paras }) {
                                if uncut {
                                    paras = std::mem::take(&mut trace.whole);
                                    trace.positions = std::mem::take(&mut trace.whole_positions);
                                }
                                better = true;
                            }
                        }
                        if probe {
                            self.probe_result(better);
                        }
                        if !better {
                            paras = native;
                            trace.positions.clear();
                        }
                    }
                    if !trace.positions.is_empty() {
                        crate::text::drop_running_paragraphs(&mut paras, &self.running);
                    }
                    let words: usize = paras.iter().map(|p| split_ws(p).len()).sum();
                    if self.pictures.contains(&n) && !self.had_scans && words < 60
                        && (n <= 2 || n + 1 >= self.n_pages || known_ratio(&paras).unwrap_or(0.0) < 0.85)
                    {
                        paras = Vec::new();
                    }
                    if self.mostly_ocr && !paras.is_empty() {
                        let mut read = self.ocr_sample.lock().unwrap();
                        if read.len() < 5 {
                            read.push(paras.clone());
                        }
                    }
                    let mut st = self.st.lock().unwrap();
                    if !paras.is_empty() && !trace.positions.is_empty() {
                        st.ocr_lines.insert(n, trace.positions);
                    }
                    st.pages[n - 1] = paras;
                    st.scanned.remove(&n);
                    self.being_read.store(0, std::sync::atomic::Ordering::SeqCst);
                    drop(st);
                    if self.had_scans || self.mostly_ocr || self.lang.lock().unwrap().is_none() {
                        let read = self.lang_pages.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if read < 5 || self.lang.lock().unwrap().is_none() {
                            self.settle_language();
                        }
                    }
                }
            }
            if ahead && self.st.lock().unwrap().scanned.contains(&(n + 1)) {
                let d = self.clone();
                std::thread::spawn(move || {
                    d.raw(n + 1, false);
                });
            }
        }
        self.st.lock().unwrap().pages[n - 1].clone()
    }

    pub fn title(&self) -> String {
        let base = self.name.rsplit('/').next().unwrap_or(&self.name);
        let stem = if ext_of(base).is_empty() { base } else { base.rfind('.').map_or(base, |i| &base[..i]) };
        split_ws(&sub(r"[-_]+", " ", stem)).join(" ")
    }

    pub fn spoken_title(self: &Arc<Self>, opts: Opts) -> String {
        let t = self.title();
        if !(opts.translate && self.can_translate()) || (self.lang() != "azb" && findall(r"[A-Za-zÀ-ž]{2,}", &t).is_empty()) {
            return t;
        }
        if let Some(fa) = self.st.lock().unwrap().title_fa.clone() {
            return fa;
        }
        let out = {
            let _g = self.mt_lock.lock().unwrap_or_else(|e| e.into_inner());
            crate::translate::translate_title(&t, self.lang())
        };
        let fa = repair_default(&out);
        let fa = if fa.is_empty() { t } else { fa };
        self.st.lock().unwrap().title_fa = Some(fa.clone());
        fa
    }

    /// Not for a page being read at this moment: whoever asks for it waits for its text. (It was told to give the picture
    /// it had given already, and had no text for that page until the book was opened again.)
    pub fn needs_picture(&self, n: usize) -> bool {
        if !self.pdfjs || self.engines.ocr.is_none() {
            return false;
        }
        // (both held: between one look and the other the page may be taken up, or be read to its end)
        let st = self.st.lock().unwrap();
        let given = self.given.lock().unwrap();
        st.scanned.contains(&n) && !given.contains_key(&n) && self.being_read.load(std::sync::atomic::Ordering::SeqCst) != n
    }

    pub fn give_picture(&self, n: usize, mut gray: Vec<u8>, w: usize, h: usize) {
        {
            let st = self.st.lock().unwrap();
            // (a page read meanwhile: its picture would stay in the memory for nothing)
            if st.scanned.contains(&n) {
                if let Some((mut prev, _, _)) = self.given.lock().unwrap().insert(n, (gray, w, h)) {
                    crate::ffi::wipe::vec_u8(&mut prev);
                }
            } else {
                crate::ffi::wipe::vec_u8(&mut gray);
            }
        }
        self.picture_cv.notify_all();
    }

    pub fn wait_for_picture(&self, n: usize, cancel: &dyn Fn() -> bool) -> bool {
        if !self.pdfjs || self.engines.ocr.is_none() {
            return true;
        }
        loop {
            if cancel() {
                return false;
            }
            if !self.st.lock().unwrap().scanned.contains(&n) {
                return true;
            }
            let given = self.given.lock().unwrap();
            if given.contains_key(&n) {
                return true;
            }
            let _ = self.picture_cv.wait_timeout(given, std::time::Duration::from_millis(80)).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Counts a trial page's outcome; after three trials lost and none won, the other trial pages keep their own text
    fn probe_result(&self, won: bool) {
        let mut p = self.probes.lock().unwrap();
        if won { p.1 += 1 } else { p.2 += 1 }
        if p.1 == 0 && p.2 >= 3 {
            let left: Vec<usize> = p.0.drain().collect();
            drop(p);
            let mut st = self.st.lock().unwrap();
            let mut given = self.given.lock().unwrap();
            let mut fallback = self.ocr_fallback.lock().unwrap();
            for n in left {
                st.scanned.remove(&n);
                if let Some((mut px, _, _)) = given.remove(&n) {
                    crate::ffi::wipe::vec_u8(&mut px);
                }
                if let Some(mut fb) = fallback.remove(&n) {
                    crate::ffi::wipe::strings(&mut fb);
                }
            }
            self.picture_cv.notify_all();
        }
    }

    fn mark_hybrid_page_for_ocr(&self, n: usize, native: Vec<String>) {
        if !self.pdfjs || self.engines.ocr.is_none() || n == 0 || n > self.n_pages || native.is_empty() {
            return;
        }
        self.ocr_fallback.lock().unwrap().insert(n, native);
        self.st.lock().unwrap().scanned.insert(n);
    }

    /// Reads page `n` if it is a scanned one not yet read, so that `lang` and `can_translate` are known
    pub fn read_scan(self: &Arc<Self>, n: usize) {
        if self.st.lock().unwrap().scanned.contains(&n) {
            self.raw(n, false);
        }
    }

    pub fn lang(&self) -> &'static str {
        self.lang.lock().unwrap().unwrap_or("fa")
    }

    pub fn has_text(&self) -> bool {
        let st = self.st.lock().unwrap();
        !st.scanned.is_empty() || st.pages.iter().any(|pg| pg.iter().any(|p| !strip(p).is_empty()))
    }

    pub fn can_translate(&self) -> bool {
        self.lang() != "fa" && self.engines.translate.is_some()
    }

    pub fn mark_closed(&self) {
        self.closed.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    fn translation_aborted(&self) -> bool {
        self.closed.load(std::sync::atomic::Ordering::SeqCst) || crate::vault::is_locked()
    }

    fn translated_page(self: &Arc<Self>, n: usize) -> Vec<String> {
        self.translated_page_inner(n, false)
    }

    fn translated_page_inner(self: &Arc<Self>, n: usize, already_claimed: bool) -> Vec<String> {
        let done = self.translate_page_only(n, already_claimed);
        if self.translation_aborted() {
            return done;
        }
        let needed = {
            let st = self.st.lock().unwrap_or_else(|e| e.into_inner());
            n < self.n_pages && !st.translated.contains_key(&(n + 1)) && !st.partial.contains_key(&(n + 1))
        };
        if needed && !self.mt_prefetch.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let d = self.clone();
            std::thread::spawn(move || {
                if Arc::strong_count(&d) > 1 && !d.translation_aborted() {
                    d.translate_page_only(n + 1, false);
                }
                d.mt_prefetch.store(false, std::sync::atomic::Ordering::SeqCst);
            });
        }
        done
    }

    fn translate_page_only(self: &Arc<Self>, n: usize, already_claimed: bool) -> Vec<String> {
        if !already_claimed {
            loop {
                if self.translation_aborted() {
                    return Vec::new();
                }
                {
                    let mut st = self.st.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(r) = st.translated.get(&n) {
                        return r.clone();
                    }
                    if let std::collections::hash_map::Entry::Vacant(e) = st.partial.entry(n) {
                        e.insert(Vec::new());
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        struct Unmark<'a>(&'a Mutex<State>, usize, bool);
        impl Drop for Unmark<'_> {
            fn drop(&mut self) {
                if !self.2 { self.0.lock().unwrap_or_else(|e| e.into_inner()).partial.remove(&self.1); }
            }
        }
        let mut unmark = Unmark(&self.st, n, false);
        if self.translation_aborted() {
            return Vec::new();
        }
        let paras = self.clean_source_paras(n, Opts { reversed: false, persian_yeh: true, translate: false });
        if paras.is_empty() && self.pdfjs && self.st.lock().unwrap_or_else(|e| e.into_inner()).scanned.contains(&n) {
            return Vec::new();
        }
        let batch_cap = if cfg!(shell) { 450 } else { 1500 };
        let mut done: Vec<String> = Vec::with_capacity(paras.len());
        let mut had_failure = false;
        let lang = self.lang();
        let mut i = 0;
        while i < paras.len() {
            if self.translation_aborted() {
                return Vec::new();
            }
            let mut j = i + 1;
            if i > 0 {
                let mut size = len(&paras[i]);
                while j < paras.len() && size + len(&paras[j]) <= batch_cap {
                    size += len(&paras[j]);
                    j += 1;
                }
            }
            let slice = &paras[i..j];
            let out = {
                let _g = self.mt_lock.lock().unwrap_or_else(|e| e.into_inner());
                if self.translation_aborted() {
                    return Vec::new();
                }
                let Some(tr) = self.engines.translate.as_ref() else {
                    return paras;
                };
                tr(slice, lang)
            };
            // Detect silent fallback where LLM failed and returned raw untranslated Latin text.
            let batch_has_latin = lang != "azb" && slice.iter().any(|p| p.chars().filter(|c| c.is_ascii_alphabetic()).count() >= 12);
            if out.len() != slice.len() || (batch_has_latin && out == slice) {
                had_failure = true;
            }
            done.extend(out);
            self.st.lock().unwrap_or_else(|e| e.into_inner()).partial.insert(n, done.clone());
            i = j;
        }
        if self.translation_aborted() {
            return Vec::new();
        }
        if !had_failure {
            let mut st = self.st.lock().unwrap_or_else(|e| e.into_inner());
            st.partial.remove(&n);
            st.translated.insert(n, done.clone());
            unmark.2 = true;
        }
        done
    }

    pub fn page_text_so_far(self: &Arc<Self>, n: usize) -> (Vec<String>, bool, usize, Option<PageBoxEntry>) {
        if n == 0 || n > self.n_pages {
            return (Vec::new(), true, 0, None);
        }
        let (paras, done, total, should_spawn) = {
            let mut st = self.st.lock().unwrap_or_else(|e| e.into_inner());
            let total = st.pages.get(n - 1).map_or(0, |p| p.len());
            match (st.translated.get(&n), st.partial.get(&n)) {
                (Some(t), _) => (t.clone(), true, total.max(t.len()), false),
                (None, Some(p)) => (p.clone(), false, total, false),
                (None, None) => {
                    // Atomically claim the slot so concurrent polls do not spawn duplicate translation threads.
                    st.partial.insert(n, Vec::new());
                    (Vec::new(), false, total, true)
                }
            }
        };
        if should_spawn {
            let d = self.clone();
            std::thread::spawn(move || {
                d.translated_page_inner(n, true);
            });
        }
        let boxes = self.translated_boxes(n, &paras);
        (self.edits.lock().unwrap_or_else(|e| e.into_inner()).apply(paras.iter().map(|p| repair_default(p)).filter(|t| !t.is_empty()).collect()), done, total, boxes)
    }

    /// The paragraphs of every page, as far as they can be had without OCR or translation: to know the characters of a
    /// story before it is read. None when too little of the book is known.
    pub fn story(&self, opts: Opts) -> Option<Vec<Vec<String>>> {
        if opts.reversed || opts.translate && self.can_translate() || self.is_finglish.load(std::sync::atomic::Ordering::Relaxed) { return None; }
        let (pages, checked) = {
            let st = self.st.lock().unwrap();
            // (a page already read by OCR is left out like one that is not: the characters must not change as the reading goes on)
            let known = |n: usize| st.checked || !st.scanned.contains(&n) && !st.ocr_lines.contains_key(&n);
            let count = (1..=st.pages.len()).filter(|n| known(*n)).count();
            if count * 10 < st.pages.len() * 9 { return None; }
            (st.pages.iter().enumerate().map(|(i, p)| if known(i + 1) { p.clone() } else { Vec::new() }).collect::<Vec<_>>(), st.checked)
        };
        let pages: Vec<Vec<String>> = if checked {
            pages
        } else {
            pages.into_iter().map(|p| p.iter().map(|t| repair(t, false, opts.persian_yeh)).filter(|t| !t.is_empty()).collect()).collect()
        };
        let ed = self.edits.lock().unwrap();
        if ed.paras.is_empty() && ed.words.is_empty() {
            return Some(pages);
        }
        Some(pages.into_iter().map(|p| ed.apply(p)).collect())
    }

    /// A page's text if it is ready, and nothing if it has still to be read by OCR or translated
    pub fn text_at_hand(self: &Arc<Self>, n: usize, opts: Opts) -> Vec<String> {
        if n < 1 || n > self.n_pages { return Vec::new(); }
        {
            let st = self.st.lock().unwrap();
            if st.scanned.contains(&n) || opts.translate && !st.translated.contains_key(&n) && { drop(st); self.can_translate() } { return Vec::new(); }
        }
        self.page_text(n, opts)
    }

    pub fn page_text(self: &Arc<Self>, n: usize, opts: Opts) -> Vec<String> {
        let base = self.page_text_base(n, opts);
        if base.is_empty() && !self.had_scans && self.pictures.contains(&n) {
            return vec![PICTURE_PAGE.to_string()];
        }
        self.edits.lock().unwrap().apply(base)
    }

    pub fn page_text_base(self: &Arc<Self>, n: usize, opts: Opts) -> Vec<String> {
        if self.is_typed.load(std::sync::atomic::Ordering::Relaxed) {
            let raw = self.raw(n, false);
            if self.is_finglish.load(std::sync::atomic::Ordering::Relaxed) {
                return raw.into_iter().map(|p| strip(&p).to_string()).filter(|t| !t.is_empty()).collect();
            }
            return raw.into_iter().map(|p| repair(&p, opts.reversed, opts.persian_yeh)).filter(|t| !t.is_empty()).collect();
        }
        // (a scanned page is read first: it may be what shows the book's language)
        self.read_scan(n);
        if opts.translate && self.can_translate() {
            let raw = self.translated_page(n);
            return raw.iter().map(|p| repair_default(p)).filter(|t| !t.is_empty()).collect();
        }
        self.clean_source_paras(n, opts)
    }

    fn clean_source_paras(self: &Arc<Self>, n: usize, opts: Opts) -> Vec<String> {
        let raw = self.raw(n, true);
        // (a book set from a text checked by eye is read as it is: mending cut «اوراباد», a village, into «او را باد». The
        // checked scans keep the spelling of their print, which mending makes the same as in the other books)
        if !opts.reversed && { let st = self.st.lock().unwrap_or_else(|e| e.into_inner()); st.checked && st.ocr_lines.is_empty() } {
            return raw;
        }
        let joined = |p: &String| if opts.reversed { p.clone() } else { join_split_words(p, &self.words) };
        let mut paras: Vec<String> = raw.iter().map(|p| {
            let repaired = repair(&joined(p), opts.reversed, opts.persian_yeh);
            // Reversed PDFs must be put back in reading order before checking
            // whether OCR split a Persian compound across two text spans.
            if opts.reversed { join_split_words(&repaired, &self.words) } else { repaired }
        }).filter(|t| !t.is_empty()).collect();
        paras = paras.iter().map(|p| drop_glosses(p)).collect();
        if n <= 15 {
            paras = tidy_contents(&paras);
        }
        let marks: Vec<u32> = self.note_marks.iter().skip(n.saturating_sub(1)).take(2).flatten().copied().collect();
        paras = paras.iter().map(|p| drop_note_marks(p, &marks)).collect();
        if n <= 2 {
            paras = paras.iter().map(|p| drop_repeated_phrase(p)).collect();
        }
        paras.retain(|p| !crate::text::price_line(p));
        paras.retain(|p| !crate::text::archive_path(p));
        if self.lang() == "fa" {
            paras.retain(|p| rtl(p) || !search(CITATION_LINE, p));
            if !self.own_lines && self.lang.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                paras.retain(|p| !latin_only_paragraph(p));
            }
            paras.retain(|p| rtl(p) || !(split_ws(p).len() >= 25 || search(r"^\s*(?:Title|Abstract|Keywords|Key words)\s*:", p)));
        }
        let mut notes = self.st.lock().unwrap_or_else(|e| e.into_inner()).notes_after.clone();
        let me = self.clone();
        let mut prev = move |k: usize, after_notes: bool| {
            let r = me.raw(k, true);
            if !after_notes && !r.iter().any(|p| may_head_notes(p) && notes_heading(&repair_default(p))) {
                return None;
            }
            Some((r.iter().map(|p| repair_default(p)).collect(), note_hints(&r)))
        };
        let out = skip_notes_hinted(&mut notes, n, &paras, note_hints(&raw), &mut prev);
        {
            let mut st = self.st.lock().unwrap_or_else(|e| e.into_inner());
            st.notes_after.extend(notes);
        }
        out.into_iter().filter(|p| has_letters(p) && !garbled(p)).collect()
    }
}

fn new_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let b = crate::app::random_bytes::<16>();
    format!("{:032x}", u128::from_le_bytes(b) ^ t)
}


/// The parts of a Word, PowerPoint or OpenDocument file that are not its text: how it looks, what was deleted or moved away,
/// the code of a field, comments, and the reading help above a word
const NOT_TEXT: &[&str] = &[
    "pPr", "rPr", "tblPr", "tblPrEx", "tblGrid", "trPr", "tcPr", "sectPr", "sdtPr", "sdtEndPr", "del", "moveFrom", "delText", "instrText", "rt", "rubyPr",
    "tracked-changes", "annotation", "note-citation", "ruby-text", "title", "desc",
];

/// Of two ways to draw the same thing (a text box, for new programs and for old ones) the one to read
fn one_way<'a, 'i>(n: roxmltree::Node<'a, 'i>) -> Option<roxmltree::Node<'a, 'i>> {
    let says = |c: &roxmltree::Node| c.descendants().any(|t| t.is_element() && t.tag_name().name() == "t" && t.text().is_some());
    let way = |name: &str| n.children().find(|c| c.is_element() && c.tag_name().name() == name && says(c));
    way("Choice").or_else(|| way("Fallback"))
}

/// The paragraphs of a Word file, in order. A row of a table is one line; a text box comes after the paragraph it hangs on.
#[derive(Default)]
struct WordText {
    out: Vec<String>,
    line: String,
    boxes: Vec<String>,
    remaining: usize,
}

impl WordText {
    fn end(&mut self) {
        let t = strip(&self.line);
        if !t.is_empty() {
            self.out.push(t.to_string());
        }
        self.line.clear();
        self.out.append(&mut self.boxes);
    }

    /// The paragraphs of a cell or a text box
    fn inside(&mut self, n: roxmltree::Node) -> Result<Vec<String>, String> {
        let mut r = WordText { remaining: self.remaining, ..Default::default() };
        r.children(n)?;
        r.end();
        self.remaining = r.remaining;
        Ok(r.out)
    }

    fn children(&mut self, n: roxmltree::Node) -> Result<(), String> {
        n.children().filter(|c| c.is_element()).try_for_each(|c| self.read(c))
    }

    fn cells(&mut self, n: roxmltree::Node, cells: &mut Vec<Vec<String>>) -> Result<(), String> {
        for c in n.children().filter(|c| c.is_element()) {
            match c.tag_name().name() {
                "tc" => cells.push(self.inside(c)?),
                name if NOT_TEXT.contains(&name) => {}
                _ => self.cells(c, cells)?,
            }
        }
        Ok(())
    }

    fn read(&mut self, n: roxmltree::Node) -> Result<(), String> {
        match n.tag_name().name() {
            "t" if n.tag_name().namespace().is_some() => {
                let text = n.text().unwrap_or("");
                self.remaining = self.remaining.checked_sub(text.len()).ok_or_else(|| "متن فایل Word خیلی بزرگ است.".to_string())?;
                self.line.push_str(text);
            }
            "tab" | "ptab" | "br" | "cr" => self.line.push(' '),
            "noBreakHyphen" => self.line.push('-'),
            "p" => {
                self.end();
                self.children(n)?;
                self.end();
            }
            "tr" => {
                self.end();
                let mut cells = Vec::new();
                self.cells(n, &mut cells)?;
                cells.retain(|c| !c.is_empty());
                // (a page may be laid out in a table: long cells are read one after the other, not as a row)
                let laid_out = cells.len() == 1 || cells.iter().any(|c| c.len() > 1 && c.iter().map(|p| p.len()).sum::<usize>() > 1000);
                if laid_out {
                    self.out.extend(cells.into_iter().flatten());
                } else if !cells.is_empty() {
                    self.out.push(cells.iter().map(|c| c.join(" ")).collect::<Vec<_>>().join(" | "));
                }
            }
            "txbxContent" => {
                let t = self.inside(n)?;
                self.boxes.extend(t);
            }
            "AlternateContent" => {
                if let Some(c) = one_way(n) {
                    self.children(c)?;
                }
            }
            name if NOT_TEXT.contains(&name) => {}
            _ => self.children(n)?,
        }
        Ok(())
    }
}

/// Pages whose share of known Persian words is under this are read by OCR as a trial (see `Document::probes`)
const PROBE_BELOW: f64 = 0.85;
/// Pages whose share of known Persian words is under this are not readable text: OCR is taken when it reads them
const UNREADABLE_BELOW: f64 = 0.35;
const ZIP_PART_LIMIT: u64 = 32 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 64 * 1024 * 1024;
const MAX_PPTX_SLIDES: usize = 1_000;

fn zip_read(z: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>, name: &str) -> Option<String> {
    if name.split('/').any(|s| s == "..") {
        return None;
    }
    let f = z.by_name(name).ok()?;
    let mut s = String::new();
    f.take(ZIP_PART_LIMIT).read_to_string(&mut s).ok()?;
    Some(s)
}

pub fn docx_paragraphs(data: &[u8]) -> Result<Vec<String>, String> {
    let bad = || "این فایل Word باز نشد. شاید خراب باشد.".to_string();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|_| bad())?;
    if z.len() > crate::ebook::MAX_ZIP_ENTRIES {
        return Err("این فایل Word خیلی بزرگ یا غیرعادی است.".into());
    }
    let mut main = "word/document.xml".to_string();
    if let Some(rels) = zip_read(&mut z, "_rels/.rels")
        && let Ok(x) = roxmltree::Document::parse_with_options(&rels, crate::ebook::xml_options(false)) {
        for r in x.descendants().filter(|n| n.tag_name().name() == "Relationship") {
            if r.attribute("Type").unwrap_or("").ends_with("/officeDocument") {
                main = r.attribute("Target").unwrap_or("").trim_start_matches('/').to_string();
            }
        }
    }
    let xml = zip_read(&mut z, &main).ok_or_else(bad)?;
    let opt = crate::ebook::xml_options(false);
    let x = roxmltree::Document::parse_with_options(&xml, opt).map_err(|_| bad())?;
    if crate::ebook::too_deep(&x) {
        return Err(bad());
    }
    let body = x.descendants().find(|n| n.is_element() && n.tag_name().name() == "body").ok_or_else(bad)?;
    WordText { remaining: MAX_TEXT_BYTES, ..Default::default() }.inside(body)
}

/// The text of a slide: its paragraphs, each with the shape it stands in and whether it is an item of a list, and the rows of its tables
#[derive(Default)]
struct SlideText {
    paras: Vec<(String, Option<roxmltree::NodeId>, bool)>,
    rows: Vec<String>,
}

const DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

fn drawn(n: &roxmltree::Node, tag: &str) -> bool {
    n.is_element() && n.tag_name().name() == tag && n.tag_name().namespace() == Some(DRAWING)
}

impl SlideText {
    fn line(n: roxmltree::Node, out: &mut String) {
        for c in n.children().filter(|c| c.is_element()) {
            // (the slide's number and the day it is shown are not its text)
            let field = drawn(&c, "fld") && c.attribute("type").is_some_and(|t| t == "slidenum" || t.starts_with("datetime"));
            if drawn(&c, "t") {
                out.push_str(c.text().unwrap_or(""));
            } else if drawn(&c, "br") {
                out.push(' ');
            } else if !field && !NOT_TEXT.contains(&c.tag_name().name()) {
                Self::line(c, out);
            }
        }
    }

    fn cell(n: roxmltree::Node, out: &mut Vec<String>) {
        for c in n.children().filter(|c| c.is_element()) {
            if drawn(&c, "p") {
                let mut t = String::new();
                Self::line(c, &mut t);
                out.push(t);
            } else {
                Self::cell(c, out);
            }
        }
    }

    fn read(&mut self, n: roxmltree::Node) {
        for c in n.children().filter(|c| c.is_element()) {
            if drawn(&c, "p") {
                let mut t = String::new();
                Self::line(c, &mut t);
                let bullet = c.children().filter(|p| drawn(p, "pPr")).flat_map(|p| p.children()).any(|b| drawn(&b, "buChar") || drawn(&b, "buAutoNum"));
                if !strip(&t).is_empty() {
                    self.paras.push((strip(&t).to_string(), c.parent().map(|b| b.id()), bullet));
                }
            } else if drawn(&c, "tr") {
                let mut cells = Vec::new();
                for tc in c.children().filter(|tc| drawn(tc, "tc")) {
                    let mut paras = Vec::new();
                    Self::cell(tc, &mut paras);
                    cells.push(strip(&paras.join(" ")).to_string());
                }
                cells.retain(|c| !c.is_empty());
                if !cells.is_empty() {
                    self.rows.push(cells.join(" | "));
                }
            } else if c.tag_name().name() == "AlternateContent" {
                if let Some(way) = one_way(c) {
                    self.read(way);
                }
            } else {
                self.read(c);
            }
        }
    }
}

pub fn pptx_pages(data: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(data))
        .map_err(|_| "این فایل پاورپوینت باز نشد. فایل را در PowerPoint یا Keynote با فرمت pptx دوباره ذخیره کنید.".to_string())?;
    if z.len() > crate::ebook::MAX_ZIP_ENTRIES {
        return Err("این فایل پاورپوینت خیلی بزرگ یا غیرعادی است.".into());
    }
    let mut total = 0u64;
    let mut names: HashSet<String> = HashSet::new();
    for i in 0..z.len() {
        if let Ok(f) = z.by_index_raw(i) {
            let fname = f.name().map(|s| s.to_string()).unwrap_or_default();
            if fname.ends_with(".xml") {
                total = total.saturating_add(f.size());
            }
            names.insert(fname);
        }
    }
    if total > 80 * 1024 * 1024 {
        return Err("این فایل پاورپوینت باز نشد. شاید خراب باشد.".into());
    }
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
    let mut slides: Vec<String> = Vec::new();
    let mut referenced = HashSet::new();
    (|| -> Option<()> {
        let rels_xml = zip_read(&mut z, "ppt/_rels/presentation.xml.rels")?;
        let pres_xml = zip_read(&mut z, "ppt/presentation.xml")?;
        let rels = roxmltree::Document::parse_with_options(&rels_xml, crate::ebook::xml_options(false)).ok()?;
        let pres = roxmltree::Document::parse_with_options(&pres_xml, crate::ebook::xml_options(false)).ok()?;
        let map: HashMap<String, String> = rels
            .root_element()
            .children()
            .filter(|n| n.is_element())
            .map(|r| (r.attribute("Id").unwrap_or("").to_string(), r.attribute("Target").unwrap_or("").to_string()))
            .collect();
        for s in pres.descendants().filter(|n| n.is_element() && n.tag_name().name() == "sldId" && n.tag_name().namespace() == Some(P)) {
            let Some(target) = s.attribute((R, "id")).and_then(|id| map.get(id)) else { continue };
            if target.len() > 4096 { continue; }
            let path = if !target.starts_with("/ppt/") {
                format!("ppt/{}", target.trim_start_matches('/').replacen("ppt/", "", 1))
            } else {
                target[1..].to_string()
            };
            if names.contains(&path) && referenced.insert(path.clone()) {
                slides.push(path);
                if slides.len() > MAX_PPTX_SLIDES { break; }
            }
        }
        Some(())
    })();
    if slides.is_empty() {
        let mut s: Vec<(u64, String)> = names
            .iter()
            .filter_map(|n| fullmatch_groups(r"ppt/slides/slide(\d+)\.xml", n).and_then(|g| Some((g[1].as_ref()?.parse().ok()?, n.clone()))))
            .collect();
        s.sort();
        slides = s.into_iter().map(|x| x.1).collect();
    }
    if slides.len() > MAX_PPTX_SLIDES {
        return Err("این فایل پاورپوینت خیلی بزرگ است (بیش از ۱۰۰۰ اسلاید).".into());
    }
    let mut pages = Vec::new();
    let mut read_total = 0u64;
    for path in slides {
        let xml = zip_read(&mut z, &path).unwrap_or_default();
        read_total += xml.len() as u64;
        if read_total > 80 * 1024 * 1024 {
            return Err("این فایل پاورپوینت باز نشد. شاید خراب باشد.".into());
        }
        let Ok(root) = roxmltree::Document::parse_with_options(&xml, crate::ebook::xml_options(false)) else {
            return Err("این فایل پاورپوینت باز نشد. شاید خراب باشد.".into());
        };
        if crate::ebook::too_deep(&root) {
            return Err("این فایل پاورپوینت باز نشد. شاید خراب باشد.".into());
        }
        let mut slide = SlideText::default();
        slide.read(root.root());
        let SlideText { paras, rows } = slide;
        let mut body: Vec<String> = Vec::new();
        for group in paras.chunk_by(|a, b| a.1 == b.1) {
            let label = (2..=3).contains(&group.len())
                && group.iter().all(|(t, _, bullet)| !bullet && split_ws(t).len() <= 3 && !search(r"[.!?؟:؛]$", t))
                && group.iter().map(|(t, _, _)| split_ws(t).len()).sum::<usize>() <= 6;
            if label {
                body.push(group.iter().map(|(t, _, _)| t.as_str()).collect::<Vec<_>>().join(" "));
            } else {
                body.extend(group.iter().map(|(t, _, _)| t.clone()));
            }
        }
        body.extend(rows);
        pages.push(body);
    }
    // (a book of no pages: the window asked for page 1 and showed «wrong page number»)
    if pages.is_empty() {
        return Err("در این فایل پاورپوینت اسلایدی پیدا نشد.".into());
    }
    Ok(pages)
}

fn decode_html_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'&'
            && let Some(semi) = b[i + 1..b.len().min(i + 16)].iter().position(|&c| c == b';') {
            let ent = &s[i + 1..i + 1 + semi];
            let rep: Option<char> = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                }
                _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => named_sign(ent),
            };
            if let Some(ch) = rep {
                out.push(ch);
                i += semi + 2;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Elements of a web page that end the paragraph before them and begin their own
const HTML_BLOCKS: &[&str] = &[
    "p", "div", "li", "tr", "blockquote", "pre", "section", "article", "h1", "h2", "h3", "h4", "h5", "h6", "table", "caption", "ul", "ol", "dl", "dt", "dd", "body", "main", "header",
    "footer", "nav", "aside", "figure", "figcaption", "address", "center", "form", "fieldset", "legend", "details", "summary", "option", "br", "hr",
];
/// Elements of a web page whose text is not shown on it
const HTML_SILENT: &[&str] = &["script", "style", "title", "noscript", "svg", "rt", "rp", "template"];

/// Pure-Rust offline HTML text extractor: never invokes WebKit, textutil, or any network/file loader.
pub fn html_paragraphs(data: &[u8]) -> Result<Vec<String>, String> {
    if data.len() > MAX_TEXT_BYTES {
        return Err("این فایل HTML خیلی بزرگ است (بیشتر از ۶۴ مگابایت).".into());
    }
    let raw = decode_text(data);
    if !looks_like_text(&raw) {
        return Err("این فایل HTML معتبر نیست.".into());
    }
    let mut out = String::with_capacity(raw.len().min(4 * 1024 * 1024));
    let bytes = raw.as_bytes();
    let mut i = 0;
    let (mut as_set, mut cells) = (0usize, 0usize);
    // (where an element that is not shown ends; one that never ends is looked for only once)
    let mut endless: HashSet<String> = HashSet::new();
    while i < bytes.len() {
        // (a «<» before a space or a number is the sign itself)
        if bytes[i] == b'<' && bytes.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, b'/' | b'!' | b'?')) {
            if bytes[i..].starts_with(b"<!--") {
                i = raw[i + 4..].find("-->").map_or(bytes.len(), |n| i + 4 + n + 3);
                continue;
            }
            let start = i + 1;
            let mut j = start;
            let mut quote: u8 = 0;
            while j < bytes.len() {
                let c = bytes[j];
                if quote != 0 {
                    if c == quote {
                        quote = 0;
                    }
                } else if c == b'"' || c == b'\'' {
                    quote = c;
                } else if c == b'>' {
                    break;
                }
                j += 1;
            }
            let tag_raw = raw[start..j].trim_start();
            let closing = tag_raw.starts_with('/');
            let name_part = tag_raw.trim_start_matches('/');
            let name_end = name_part
                .find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
                .unwrap_or(name_part.len());
            let tag = name_part[..name_end].to_ascii_lowercase();
            i = if j < bytes.len() { j + 1 } else { bytes.len() };
            match tag.as_str() {
                "pre" if closing => as_set = as_set.saturating_sub(1),
                "pre" => as_set += 1,
                "table" | "tr" => cells = 0,
                "td" | "th" if !closing => {
                    if cells > 0 {
                        out.push_str(" | ");
                    }
                    cells += 1;
                }
                _ => {}
            }
            if HTML_BLOCKS.contains(&tag.as_str()) {
                out.push_str("\n\n");
            }
            if !closing && !tag_raw.ends_with('/') && HTML_SILENT.contains(&tag.as_str()) && !endless.contains(&tag) {
                let end = format!("</{tag}");
                let found = (i..bytes.len().saturating_sub(end.len() - 1)).find(|&k| bytes[k] == b'<' && bytes[k..k + end.len()].eq_ignore_ascii_case(end.as_bytes()));
                match found {
                    Some(k) => i = k,
                    // (as a browser does: a script without an end takes the rest of the page)
                    None if tag == "script" || tag == "style" => i = bytes.len(),
                    None => {
                        endless.insert(tag);
                    }
                }
            }
            continue;
        }
        let next_lt = bytes[i + 1..].iter().position(|&c| c == b'<').map_or(bytes.len(), |off| i + 1 + off);
        // (a line of the file is not a line of the page, but where the page says «as set here»)
        if as_set > 0 {
            out.push_str(&raw[i..next_lt]);
        } else {
            out.extend(raw[i..next_lt].chars().map(|c| if is_space(c) { ' ' } else { c }));
        }
        i = next_lt;
    }
    let decoded = decode_html_entities(&out);
    let paras = split_paragraphs(&decoded);
    if paras.is_empty() {
        return Err("در این فایل HTML متنی پیدا نشد.".into());
    }
    Ok(paras)
}

/// The text of a paragraph; paragraphs that stand inside it (a frame's caption, a footnote) come after it
fn odt_text(node: roxmltree::Node, text: &mut String, after: &mut Vec<String>, remaining: &mut usize) -> Result<(), String> {
    // (the check of the depth bounds this going down)
    for child in node.children() {
        let fragment = match child.tag_name().name() {
            _ if child.is_text() => child.text().unwrap_or(""),
            "p" | "h" => {
                odt_paragraph(child, after, remaining)?;
                continue;
            }
            "s" | "tab" | "line-break" => " ",
            name => {
                if child.is_element() && !NOT_TEXT.contains(&name) {
                    odt_text(child, text, after, remaining)?;
                }
                continue;
            }
        };
        *remaining = remaining.checked_sub(fragment.len()).ok_or_else(|| "این فایل ODT خیلی بزرگ است.".to_string())?;
        text.push_str(fragment);
    }
    Ok(())
}

fn odt_paragraph(node: roxmltree::Node, out: &mut Vec<String>, remaining: &mut usize) -> Result<(), String> {
    let (mut text, mut after) = (String::new(), Vec::new());
    odt_text(node, &mut text, &mut after, remaining)?;
    let line = split_ws(&text).join(" ");
    if !line.is_empty() && out.len() < crate::ebook::MAX_PARAGRAPHS {
        out.push(line);
    }
    out.append(&mut after);
    Ok(())
}

/// Pure-Rust offline ODT extractor: parses `content.xml` without invoking external tools.
pub fn odt_paragraphs(data: &[u8]) -> Result<Vec<String>, String> {
    let bad = || "این فایل ODT باز نشد. شاید خراب باشد.".to_string();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|_| bad())?;
    if z.len() > crate::ebook::MAX_ZIP_ENTRIES {
        return Err("این فایل ODT خیلی بزرگ یا غیرعادی است.".into());
    }
    let xml = zip_read(&mut z, "content.xml").ok_or_else(bad)?;
    let x = roxmltree::Document::parse_with_options(&xml, crate::ebook::xml_options(false)).map_err(|_| bad())?;
    if crate::ebook::too_deep(&x) {
        return Err(bad());
    }
    let mut out = Vec::new();
    let mut remaining = MAX_TEXT_BYTES;
    // (blank space between the paragraphs is no text)
    odt_text(x.root(), &mut String::new(), &mut out, &mut remaining)?;
    if out.is_empty() {
        return Err("در این فایل ODT متنی پیدا نشد.".into());
    }
    Ok(out)
}

#[cfg(test)]
mod odt_tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;

    #[test]
    fn ocr_replaces_a_text_layer_whose_font_maps_letters_wrongly() {
        // a page of «آگبٛی ْ ک ٚ»: its broken letters count as more words than OCR reads
        let native = vec!["اّل: آگبٛی ْ ک ٚ ٛیچ قٝایث کبِٓی ؾق کبق ٗیىث. ٛك قٝایحی ثبیؿ ثب قٝایث ٛبی ؾیگك کب َٓ ٌٞؾ. ق ٝایث ٛبیی ک ٚ گب ٙ ظحب یکؿیگك قا ٗو ٓ ٓی ک٘٘ؿ جب ویٔبی ظویوث ال ؾق ٕٝ آٜٗب پؿیؿاق ٌٞؾ. ٛبی ٓٞشٞؾ ث ٚ ؾُی َ گفٌث لٓبٕ".to_string()];
        let ocr = vec!["اول: آگاهیم که هیچ روایت کاملی در کار نیست. هر روایتی باید با روایت‌های دیگر کامل شود. روایت‌هایی که گاه حتا یکدیگر را نقض می‌کنند تا سیمای حقیقت از درون آنها پدیدار شود.".to_string()];
        assert!(known_ratio(&native).unwrap() < UNREADABLE_BELOW);
        assert!(ocr_candidate_better(&native, &ocr));
        // a readable page keeps its own text when OCR reads much less of it
        let short_ocr = vec!["اول: آگاهیم که هیچ روایت کاملی در کار نیست.".to_string()];
        assert!(!ocr_candidate_better(&ocr, &short_ocr));
    }

    #[test]
    fn a_powerpoint_without_slides_says_so() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("ppt/presentation.xml", SimpleFileOptions::default()).unwrap();
        zip.write_all(b"<p/>").unwrap();
        let data = zip.finish().unwrap().into_inner();
        assert!(pptx_pages(&data).is_err());
    }

    #[test]
    fn odt_preserves_inline_text_and_extracts_nested_paragraph_once() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("content.xml", SimpleFileOptions::default()).unwrap();
        zip.write_all(br#"<body><h>Title</h><p>Hello<span> world</span><tab/>again<frame><p>Caption</p></frame></p></body>"#)
            .unwrap();
        let data = zip.finish().unwrap().into_inner();
        assert_eq!(odt_paragraphs(&data).unwrap(), ["Title", "Hello world again", "Caption"]);
    }

    #[test]
    fn odt_checks_remaining_bytes_before_appending() {
        let xml = roxmltree::Document::parse("<p>hello</p>").unwrap();
        let mut text = String::new();
        let mut remaining = 4;
        assert!(odt_text(xml.root_element(), &mut text, &mut Vec::new(), &mut remaining).is_err());
        assert!(text.is_empty());
        assert_eq!(remaining, 4);
    }
}

pub fn textutil_paragraphs(data: &[u8], ext: &str) -> Result<Vec<String>, String> {
    // Strictly verify binary/RTF magic bytes and pass an explicit `-format` flag so macOS
    // `textutil` can never sniff disguised HTML/WebArchive content or invoke WebKit importers.
    let fmt = match ext {
        ".doc" => {
            const OLE2_MAGIC: &[u8] = &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
            if !data.starts_with(OLE2_MAGIC) {
                return Err("این فایل Word معتبر نیست (قالب باینری doc ندارد).".to_string());
            }
            "doc"
        }
        ".rtf" => {
            let trimmed = data.iter().position(|b| !b.is_ascii_whitespace()).map_or(&[][..], |i| &data[i..]);
            if !trimmed.starts_with(b"{\\rtf") {
                return Err("این فایل RTF معتبر نیست.".to_string());
            }
            "rtf"
        }
        _ => return Err("این نوع فایل پشتیبانی نمی‌شود.".to_string()),
    };
    let tmp = crate::private_fs::TempDir::new().map_err(|e| e.to_string())?;
    let src = tmp.join(format!("input{ext}"));
    let dst = tmp.join("output.txt");
    
    (|| {
        std::fs::write(&src, data).map_err(|e| e.to_string())?;
        let mut tool = std::process::Command::new("/usr/bin/textutil")
            .args(["-format", fmt, "-convert", "txt", "-encoding", "UTF-8", "-output"])
            .arg(&dst)
            .arg(&src)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|_| "برای خواندن این نوع فایل، ابزار textutil مک لازم است.".to_string())?;
        let since = std::time::Instant::now();
        let done = loop {
            match tool.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) if since.elapsed() < TEXTUTIL_TIME => std::thread::sleep(std::time::Duration::from_millis(5)),
                _ => {
                    let _ = tool.kill();
                    let _ = tool.wait();
                    break false;
                }
            }
        };
        if !done {
            return Err("این فایل Word باز نشد. شاید خراب باشد.".to_string());
        }
        let out_len = std::fs::metadata(&dst).map(|m| m.len()).unwrap_or(u64::MAX);
        if out_len > 64 * 1024 * 1024 {
            return Err("متن این فایل خیلی بزرگ است.".to_string());
        }
        let mut b = std::fs::read(&dst).map_err(|e| e.to_string())?;
        let paras = split_paragraphs(&String::from_utf8_lossy(&b));
        crate::ffi::wipe::vec_u8(&mut b);
        Ok(paras)
    })()
}

/// The shelf's books whose text comes beside them, checked by eye: the title, the number of pages, the text, and whether the
/// pages are scans. The verse books are no scans, but the lines of a stanza belong together and a printed page does not say so.
const CHECKED_TEXTS: &[(&str, usize, &str, bool)] = &[
    ("مجموعه مقاله\u{200c}ها (اسکن)", 306, "books/samad-34.json", true),
    ("شش مقاله درباره\u{200c}ی شناخت و تاریخ", 110, "books/samad-30.json", true),
    ("متل\u{200c}ها و چیستان\u{200c}ها", 57, "books/samad-43.json", false),
    ("پاره\u{200c}پاره", 107, "books/samad-44.json", false),
];

/// One page of a checked text.
pub struct CheckedPage {
    paras: Vec<String>,
    /// The lines of the print and their places on the page.
    lines: Vec<crate::ocr::Line>,
    /// The page ends with a heading, a date or a line of a list: the next page does not go on with it.
    closed: bool,
}

/// The checked text of a book that comes with the app, or None for any other document (another number of pages, or another text
/// on them): that one is read from its pages as always.
pub fn checked_text(web: &std::path::Path, name: &str, pages: &[(Vec<LayoutItem>, f64, f64, bool)]) -> Option<Vec<CheckedPage>> {
    let title = name.strip_suffix(".pdf")?;
    let (_, _, file, scan) = CHECKED_TEXTS.iter().find(|(t, n, f, _)| {
        let stem = f.rsplit('/').next().and_then(|s| s.strip_suffix(".json")).unwrap_or("");
        (*t == title || stem == title) && *n == pages.len()
    })?;
    // (samad-30 has a layer of Latin rubbish behind its pictures: only Persian letters are a text)
    let letters = |s: &str| s.chars().filter(|c| matches!(c, '\u{0621}'..='\u{06cc}' | '\u{fb50}'..='\u{fefc}')).count();
    let printed: Vec<usize> = pages.iter().map(|p| p.0.iter().map(|i| letters(&i.s)).sum()).collect();
    if *scan && printed.iter().any(|n| *n > 0) {
        return None;
    }
    let text = read_checked(&std::fs::read(web.join(file)).ok()?, pages.len())?;
    // (the same book: each page has as many letters as its text, but for a letter drawn as one sign with the next and the page number)
    let same = |p: &CheckedPage, on_page: usize| p.paras.iter().map(|t| letters(t)).sum::<usize>().abs_diff(on_page) <= 6 + on_page / 12;
    (*scan || text.iter().zip(&printed).all(|(p, n)| same(p, *n))).then_some(text)
}

/// {"pages": [{"text", "lines": [[where the line starts in the text, x0, top, x1, bottom], ...], "closed"}, ...]}: the starts
/// are counted in characters, the places in thousandths of the page.
fn read_checked(json: &[u8], n_pages: usize) -> Option<Vec<CheckedPage>> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let pages = v.get("pages")?.as_array().filter(|p| p.len() == n_pages)?;
    pages.iter().map(|p| {
        let text = p.get("text")?.as_str()?;
        let chars: Vec<char> = text.chars().collect();
        let lines: Vec<[usize; 5]> = match p.get("lines") {
            Some(l) => l.as_array()?.iter().map(|l| {
                let l = l.as_array().filter(|l| l.len() == 5)?;
                let mut at = [0; 5];
                for (to, x) in at.iter_mut().zip(l) {
                    *to = x.as_u64()? as usize;
                }
                Some(at)
            }).collect::<Option<_>>()?,
            None => Vec::new(),
        };
        let part = |v: usize| v.min(1000) as f64 / 1000.0;
        let lines = lines.iter().enumerate().map(|(i, l)| {
            let end = lines.get(i + 1).map_or(chars.len(), |next| next[0]);
            let t: String = chars.get(l[0]..end)?.iter().collect();
            Some(crate::ocr::Line { t: split_ws(&t).join(" "), x0: part(l[1]), top: part(l[2]), x1: part(l[3]), bot: part(l[4]) })
        }).collect::<Option<_>>()?;
        Some(CheckedPage {
            paras: text.lines().map(str::to_string).filter(|p| !p.is_empty()).collect(),
            lines,
            closed: p.get("closed").and_then(|c| c.as_bool()).unwrap_or(false),
        })
    }).collect()
}

/// A book opened with its checked text: nothing of it is read with OCR, and the line being read is still marked on the page.
pub fn open_checked(name: &str, pages: Vec<CheckedPage>, engines: Arc<Engines>) -> Arc<Document> {
    // (a sentence that runs over the page's end is put together, but only up to the next page that ends a part)
    let (mut paras, mut lines, mut part) = (Vec::new(), Vec::new(), Vec::new());
    let n_pages = pages.len();
    for (n, p) in pages.into_iter().enumerate() {
        part.push(p.paras);
        lines.push(p.lines);
        if p.closed || n + 1 == n_pages {
            paras.extend(crate::text::join_across_pages_guarded(std::mem::take(&mut part), Vec::new(), &[]).0);
        }
    }
    // (without pictures at first: no page of it is to be tried with OCR, the Azeri ones neither)
    let mut doc = Document::new(name, paras, Vec::new(), Vec::new(), engines, None);
    if let Some(d) = Arc::get_mut(&mut doc) {
        d.pdfjs = true;
    }
    let mut st = doc.st.lock().unwrap();
    st.checked = true;
    st.ocr_lines = lines.into_iter().enumerate().filter(|(_, l)| !l.is_empty()).map(|(n, l)| (n + 1, l)).collect();
    drop(st);
    doc
}

pub fn open_document_layout(name: &str, mut pages: Vec<(Vec<LayoutItem>, f64, f64, bool)>, engines: Arc<Engines>) -> Arc<Document> {
    let mut items: Vec<Vec<LayoutItem>> = pages.iter_mut().map(|p| std::mem::take(&mut p.0)).collect();
    for page in items.iter_mut() {
        crate::text::drop_overprints(page);
    }
    crate::oldfont::mend(&mut items);
    let unreadable = crate::oldfont::unreadable_pages(&items);
    crate::text::fill_lost_glyphs(&mut items);
    crate::text::mend_reversed_numbers(&mut items);
    for page in items.iter_mut() {
        crate::text::drop_vertical_text(page);
    }
    for (p, it) in pages.iter_mut().zip(items) {
        p.0 = it;
    }
    let dims: Vec<(f64, f64)> = pages.iter().map(|p| (p.1, p.2)).collect();
    let images: Vec<bool> = pages.iter().map(|p| p.3).collect();
    let mut lines: Vec<(Vec<LLine>, f64)> = pages.iter().map(|(items, _w, h, _)| (layout_lines(items, *h), *h)).collect();
    let running = drop_running_lines(&mut lines);
    let marks: Vec<Vec<u32>> = lines.iter_mut().map(|(l, h)| drop_footnote_lines(l, *h)).collect();
    let mut paras: Vec<Vec<String>> = Vec::with_capacity(lines.len());
    let mut boxes: Vec<Vec<Vec<[f64; 5]>>> = Vec::with_capacity(lines.len());
    let wide = crate::text::wide_leading(lines.iter().map(|(l, _)| l.as_slice()));
    for (l, _) in &lines {
        let (mut p, mut b) = paragraphs_with_boxes(l, wide);
        crate::text::drop_contact_lines(&mut p, &mut b);
        paras.push(p);
        boxes.push(b);
    }
    crate::text::turn_book_quotes(&mut paras);
    // (a scan whose only text is an archive's web address is a scan: read by OCR from the start)
    if engines.ocr.is_some() {
        for n in 0..paras.len() {
            if images.get(n).copied().unwrap_or(false) && crate::text::address_stamp(&paras[n]) {
                paras[n].clear();
                boxes[n].clear();
            }
        }
    }
    let hybrid_ocr_pages: Vec<bool> = (0..paras.len())
        .map(|n| {
            images.get(n).copied().unwrap_or(false)
                && engines.ocr.is_some()
                && crate::text::hybrid_page_needs_ocr(&pages[n].0, pages[n].2, &paras[n])
        })
        .collect();
    for (n, suspect) in hybrid_ocr_pages.iter().copied().enumerate() {
        if suspect {
            boxes[n].clear();
        }
    }
    if engines.ocr.is_some() {
        for n in (0..paras.len()).filter(|n| unreadable[*n]) {
            paras[n].clear();
            boxes[n].clear();
        }
    }
    let empty_body: Vec<bool> = paras.iter().map(|p| p.is_empty()).collect();
    let scan_images: Vec<bool> = images.iter().zip(&unreadable).map(|(im, u)| *im || *u).zip(empty_body).map(|(im, empty)| im && empty).collect();
    drop_imprint_pages(&mut paras);
    drop_back_matter(&mut paras);
    for (p, b) in paras.iter().zip(boxes.iter_mut()) {
        if p.is_empty() {
            b.clear();
        }
    }
    let (paras, fix) = fix_font_symbols(paras);
    // (after it: the letters are plain ones only then)
    let paras = mend_stray_marks(paras);
    let ocr_ready = engines.ocr.is_some();
    let skip_join: Vec<bool> = if ocr_ready {
        let mut known: Vec<(usize, f64)> = Vec::new();
        for (n, page) in paras.iter().enumerate() {
            let rep: Vec<String> = page.iter().map(|p| repair_default(p)).collect();
            if let Some(k) = known_ratio(&rep) {
                known.push((n, k));
            }
        }
        let all_low = if !known.is_empty() {
            let mut vals: Vec<f64> = known.iter().map(|x| x.1).collect();
            vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            vals[known.len() / 2] < 0.82
        } else {
            false
        };
        let mut skip = vec![false; paras.len()];
        for n in 0..paras.len() {
            if (paras[n].is_empty() && scan_images[n]) || latin_gibberish(&paras[n]) {
                skip[n] = true;
            }
        }
        for (n, k) in known {
            if all_low || k < 0.4 {
                skip[n] = true;
            }
        }
        skip
    } else {
        vec![false; paras.len()]
    };
    let (paras, boxes) = join_across_pages_guarded(paras, boxes, &skip_join);
    let native_fallbacks: Vec<(usize, Vec<String>)> = hybrid_ocr_pages
        .iter()
        .enumerate()
        .filter(|&(_n, suspect)| *suspect).map(|(n, _suspect)| (n + 1, paras[n].clone()))
        .collect();
    let para_boxes: Vec<PageBoxEntry> = dims.into_iter().zip(boxes).map(|((w, h), b)| (w, h, b)).collect();
    let mut doc = Document::new(name, paras, fix, marks, engines, Some(scan_images));
    if let Some(d) = Arc::get_mut(&mut doc) {
        d.para_boxes = para_boxes;
        d.running = running;
        // (most pages are a header over a picture: the headers do not show the book's language)
        if native_fallbacks.len() * 2 > d.n_pages {
            d.mostly_ocr = true;
            *d.lang.get_mut().unwrap() = None;
        }
    }
    for (n, native) in native_fallbacks {
        doc.mark_hybrid_page_for_ocr(n, native);
    }
    doc
}

pub fn open_document(name: &str, data: &[u8], engines: Arc<Engines>) -> Result<Arc<Document>, String> {
    let ext = ext_of(name);
    if ext == ".pdf" {
        return Err("PDF در پنجره با pdf.js باز می\u{200c}شود.".into());
    }
    let pages = match ext.as_str() {
        ".epub" => chunk_text_pages(crate::ebook::epub_paragraphs(data)?),
        ".fb2" => chunk_text_pages(crate::ebook::fb2_paragraphs(data)?),
        ".pptx" => pptx_pages(data)?,
        ".docx" => chunk_text_pages(docx_paragraphs(data)?),
        ".odt" => chunk_text_pages(odt_paragraphs(data)?),
        ".html" | ".htm" => chunk_text_pages(html_paragraphs(data)?),
        ".txt" | ".md" | ".text" | "" => {
            if data.len() > MAX_TEXT_BYTES {
                return Err("این فایل متنی خیلی بزرگ است (بیشتر از ۶۴ مگابایت).".into());
            }
            let text = decode_text(data);
            if !looks_like_text(&text) {
                return Err("این فایل متن ساده نیست. شاید پسوند نام آن اشتباه باشد.".into());
            }
            chunk_text_pages(split_paragraphs(&text))
        }
        e if TEXTUTIL_TYPES.contains(&e) => chunk_text_pages(textutil_paragraphs(data, e)?),
        _ => return Err("این نوع فایل پشتیبانی نمی\u{200c}شود. PDF، Word (doc/docx)، PowerPoint (pptx)، EPUB، FB2، RTF، ODT یا TXT باز کنید.".into()),
    };
    // (there are no pages to show in place of the text, as a PDF has)
    if !pages.iter().flatten().any(|p| p.chars().any(char::is_alphanumeric)) {
        return Err("در این فایل متنی پیدا نشد.".into());
    }
    let mut doc = Document::new(name, pages, Vec::new(), Vec::new(), engines, None);
    if let Some(d) = Arc::get_mut(&mut doc) {
        d.own_lines = true;
    }
    Ok(doc)
}

/// Opens user-typed text from "نوشتن متن" verbatim (preserving every line and Finglish text
/// without book-cleanup filters like drop_imprint_pages, drop_addresses, or latin_only_paragraph).
pub fn open_typed(name: &str, text: &str, finglish: bool, engines: Arc<Engines>) -> Arc<Document> {
    let paras: Vec<String> = text
        .lines()
        .map(|l| strip(l).to_string())
        .filter(|l| !l.is_empty())
        .collect();
    let pages = chunk_text_pages(paras);
    let n_pages = pages.len();
    let words = DocWords::count(&pages);
    let edits_file = crate::edits::file_for(name, n_pages, &crate::edits::fingerprint(&pages));
    let lang = if finglish { "fa" } else { detect_language(&pages) };
    let doc = Arc::new(Document {
        id: new_id(),
        name: name.to_string(),
        is_typed: std::sync::atomic::AtomicBool::new(true),
        is_finglish: std::sync::atomic::AtomicBool::new(finglish),
        closed: std::sync::atomic::AtomicBool::new(false),
        n_pages,
        had_scans: false, mostly_ocr: false, ocr_sample: Mutex::new(Vec::new()),
        pictures: HashSet::new(),
        lang: Mutex::new(None),
            lang_pages: std::sync::atomic::AtomicUsize::new(0),
        font_fix: Vec::new(),
        words,
        note_marks: Vec::new(),
        st: Mutex::new(State { pages, scanned: HashSet::new(), ocr_lines: HashMap::new(), notes_after: HashMap::new(), translated: HashMap::new(), partial: HashMap::new(), title_fa: None, checked: false }),
        ocr_lock: Mutex::new(()),
        mt_lock: Mutex::new(()),
        mt_prefetch: std::sync::atomic::AtomicBool::new(false),
        engines,
        pdfjs: false,
        own_lines: true,
        given: Mutex::new(HashMap::new()),
        being_read: std::sync::atomic::AtomicUsize::new(0),
        picture_cv: std::sync::Condvar::new(),
        ocr_fallback: Mutex::new(HashMap::new()),
        probes: Mutex::new((HashSet::new(), 0, 0)),
        edits: Mutex::new(crate::edits::Edits::load_book(&edits_file)),
        edit_undo: Mutex::new(None),
        edits_file,
        para_boxes: Vec::new(),
        running: Vec::new(),
    });
    *doc.lang.lock().unwrap() = Some(lang);
    doc
}

pub fn open_pages(name: &str, pages: Vec<Vec<String>>, engines: Arc<Engines>) -> Arc<Document> {
    Document::new(name, pages, Vec::new(), Vec::new(), engines, None)
}

#[cfg(test)]
mod picture_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn dummy_ocr(_: &[u8], _: usize, _: usize, _: &mut crate::ocr::Trace) -> Vec<String> {
        Vec::new()
    }

    #[test]
    fn wait_for_picture_wakes_when_picture_is_given() {
        let engines = Arc::new(Engines { ocr: Some(Box::new(dummy_ocr)), translate: None });
        let doc = open_pages("scan.pdf", vec![Vec::new()], engines);
        let mut doc = Arc::try_unwrap(doc).unwrap_or_else(|_| panic!("unique"));
        doc.pdfjs = true;
        doc.st.lock().unwrap().scanned.insert(1);
        let doc = Arc::new(doc);
        let d2 = doc.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(30));
            d2.give_picture(1, vec![255; 16], 4, 4);
        });
        assert!(doc.wait_for_picture(1, &|| false));
        t.join().unwrap();
    }

    /// A scan of two pages whose pictures «read» as given: the first byte picks the text
    fn scan(cover: &'static str, body: &'static str) -> Arc<Document> {
        let ocr = move |g: &[u8], _: usize, _: usize, _: &mut crate::ocr::Trace| vec![(if g[0] == 1 { cover } else { body }).to_string()];
        Document::new("scan.pdf", vec![Vec::new(), Vec::new(), Vec::new(), Vec::new()], Vec::new(), Vec::new(),
            Arc::new(Engines { ocr: Some(Box::new(ocr)), translate: None }), Some(vec![true; 4]))
    }

    /// `n` pages as pdf.js gives those of a scan: a picture and no text
    fn blank(n: usize) -> Vec<(Vec<LayoutItem>, f64, f64, bool)> {
        (0..n).map(|_| (Vec::new(), 400.0, 600.0, true)).collect()
    }

    #[test]
    fn the_shelf_s_scans_come_with_a_whole_checked_text() {
        let web = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web");
        for (title, n, _, _) in CHECKED_TEXTS.iter().filter(|t| t.3) {
            let name = format!("{title}.pdf");
            let text = checked_text(&web, &name, &blank(*n)).unwrap_or_else(|| panic!("{title} has no checked text"));
            assert_eq!(text.len(), *n);
            assert!(text.iter().filter(|p| p.paras.is_empty()).count() <= 12, "{title}: too many empty pages");
            for (k, p) in text.iter().enumerate() {
                assert!(p.paras.is_empty() || !p.lines.is_empty(), "{title} page {}: no places", k + 1);
                for t in &p.paras {
                    assert!(!t.contains(['⟪', '⟫', '⟦', '⟧', '\u{fffd}', '|']) && t.trim() == t, "{title} page {}: {t}", k + 1);
                }
                for l in &p.lines {
                    assert!(l.x0 < l.x1 && l.top < l.bot, "{title} page {}: the place of «{}»", k + 1, l.t);
                }
                // (the lines are counted in letters: a word mended in the text moves every line after it, or they begin inside a word)
                let (printed, read): (Vec<&str>, Vec<&str>) = (p.lines.iter().flat_map(|l| l.t.split(' ')).filter(|w| !w.is_empty()).collect(), p.paras.iter().flat_map(|t| t.split_whitespace()).collect());
                assert!(p.lines.is_empty() || printed == read, "{title} page {}: a line begins inside a word", k + 1);
            }
            // only the book itself: not another name, another length, or a file with a text of its own
            assert!(checked_text(&web, "اسکن.pdf", &blank(*n)).is_none());
            assert!(checked_text(&web, &name, &blank(n - 1)).is_none());
            let mut own = blank(*n);
            own[4].0.push(LayoutItem { s: "متن".into(), x0: 10.0, top: 10.0, x1: 50.0, bot: 20.0, size: 12.0, rtl: true });
            assert!(checked_text(&web, &name, &own).is_none());
            own[4].0[0].s = "&X.rc.a~oatc".into();
            assert!(checked_text(&web, &name, &own).is_some());
        }
    }

    #[test]
    fn the_verse_books_are_read_by_the_stanza() {
        let web = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web");
        for (title, n, file, _) in CHECKED_TEXTS.iter().filter(|t| !t.3) {
            let name = format!("{title}.pdf");
            let text = read_checked(&std::fs::read(web.join(file)).unwrap(), *n).unwrap();
            // the pages as pdf.js gives them: the same words, a piece for each line
            let pages = |cut: usize| -> Vec<(Vec<LayoutItem>, f64, f64, bool)> {
                text.iter().map(|p| {
                    let all = p.paras.join(" ");
                    let s: String = all.chars().take(all.chars().count() / cut).collect();
                    (vec![LayoutItem { s, x0: 40.0, top: 50.0, x1: 380.0, bot: 65.0, size: 13.0, rtl: true }], 420.0, 595.0, false)
                }).collect()
            };
            let d = open_checked(&name, checked_text(&web, &name, &pages(1)).expect("its own pages are not known"), Arc::new(Engines { ocr: None, translate: None }));
            assert!((1..=*n).all(|n| !d.page_text(n, Opts::default()).is_empty()));
            // another book of the same name and length, and one without a text, are read from their pages
            assert!(checked_text(&web, &name, &pages(2)).is_none());
            assert!(checked_text(&web, &name, &blank(*n)).is_none());
        }
        let d = open_checked("متل.pdf", read_checked(r#"{"pages": [{"text": "به اوراباد برسانیمش."}]}"#.as_bytes(), 1).unwrap(), Arc::new(Engines { ocr: None, translate: None }));
        assert_eq!(d.page_text(1, Opts::default()), ["به اوراباد برسانیمش."]);
    }

    #[test]
    fn a_checked_scan_is_never_read_with_ocr() {
        let json = r#"{"pages": [
            {"text": "سخن از شعر و شاعران آن", "lines": [[0, 100, 100, 900, 130], [13, 100, 140, 900, 170]]},
            {"text": "روزگار است.\nتیر", "lines": [[0, 100, 100, 900, 130], [12, 400, 140, 600, 170]], "closed": true},
            {"text": "عنوان تازه\nمتن بعدی این بخش است."}, {"text": ""}]}"#;
        assert!(read_checked(json.as_bytes(), 3).is_none());
        let pages = read_checked(json.as_bytes(), 4).unwrap();
        assert_eq!(pages[0].lines[1].t, "شاعران آن");
        let ocr = |_: &[u8], _: usize, _: usize, _: &mut crate::ocr::Trace| -> Vec<String> { panic!("read with OCR") };
        let d = open_checked("کتاب.pdf", pages, Arc::new(Engines { ocr: Some(Box::new(ocr)), translate: None }));
        assert!((1..=4).all(|n| !d.needs_picture(n)), "a checked page asks for its picture");
        let o = Opts::default();
        // the sentence goes on over the page's end, the date does not take the next heading with it
        assert_eq!(d.page_text(1, o), ["سخن از شعر و شاعران آن روزگار است."]);
        assert_eq!(d.page_text(2, o), ["تیر"]);
        assert_eq!(d.page_text(3, o), ["عنوان تازه", "متن بعدی این بخش است."]);
        assert!(d.page_text(4, o).is_empty());
        let st = d.st.lock().unwrap();
        assert!(st.checked && st.ocr_lines[&1].len() == 2 && !st.ocr_lines.contains_key(&4));
    }

    #[test]
    fn a_page_being_read_is_not_asked_for_its_picture_again() {
        static READING: AtomicBool = AtomicBool::new(false);
        let ocr = |_: &[u8], _: usize, _: usize, _: &mut crate::ocr::Trace| {
            READING.store(true, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(300));
            vec!["متن این صفحه".to_string()]
        };
        let d = Document::new("scan.pdf", vec![Vec::new(); 4], Vec::new(), Vec::new(),
            Arc::new(Engines { ocr: Some(Box::new(ocr)), translate: None }), Some(vec![true; 4]));
        assert!(d.needs_picture(3));
        d.give_picture(3, vec![2; 16], 4, 4);
        assert!(!d.needs_picture(3));
        let (o, d2) = (Opts::default(), d.clone());
        let ahead = std::thread::spawn(move || d2.page_text(3, o));
        while !READING.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        // (the voice reads it ahead; the reader turns to it, and to one whose picture nobody has given)
        assert!(!d.needs_picture(3), "a page being read asks for its picture");
        assert!(d.needs_picture(4));
        assert_eq!(d.page_text(3, o), ahead.join().unwrap());
        assert!(!d.page_text(3, o).is_empty());
        assert!(!d.needs_picture(3) && d.needs_picture(4));
        // a picture that comes once more is not kept
        d.give_picture(3, vec![2; 16], 4, 4);
        assert!(d.given.lock().unwrap().is_empty());
    }

    #[test]
    fn a_page_that_ocr_fails_at_does_not_take_the_others_with_it() {
        let ocr = |g: &[u8], _: usize, _: usize, _: &mut crate::ocr::Trace| {
            assert!(g[0] != 1, "(meant: this page fails)");
            vec!["متن این صفحه".to_string()]
        };
        let d = Document::new("scan.pdf", vec![Vec::new(); 5], Vec::new(), Vec::new(),
            Arc::new(Engines { ocr: Some(Box::new(ocr)), translate: None }), Some(vec![true; 5]));
        d.give_picture(3, vec![1; 16], 4, 4);
        d.give_picture(4, vec![2; 16], 4, 4);
        assert!(d.page_text(3, Opts::default()).is_empty() && !d.needs_picture(3));
        assert!(!d.page_text(4, Opts::default()).is_empty() && d.needs_picture(5));
    }

    #[test]
    fn an_english_line_of_a_persian_text_is_read_and_one_of_a_scan_is_not() {
        let persian = "این کتاب درباره‌ی تاریخ جنبش کارگری است و در آن از زندگی مردم و از کار و کوشش آنها گفته می‌شود.";
        let text = format!("{persian}\n\nKnowledge is power.\n\n{persian}");
        let engines = || Arc::new(Engines { ocr: None, translate: None });
        let d = open_document("کتاب.txt", text.as_bytes(), engines()).unwrap();
        assert_eq!(d.lang(), "fa");
        assert_eq!(d.page_text(1, Opts::default()), [persian, "Knowledge is power.", persian]);
        // (what recognition makes of a picture's edge is still left out)
        let d = open_pages("عکس.png", vec![vec![persian.into(), "Knowledge is power.".into(), persian.into()]], engines());
        assert_eq!(d.page_text(1, Opts::default()), [persian, persian]);
    }

    #[test]
    fn a_scan_gets_its_language_from_the_pages_read() {
        let o = Opts { translate: false, ..Opts::default() };
        let english = "The age-long oppression of colonial and weak nationalities by the imperialist powers has not only filled the working masses of the oppressed countries with animosity towards the oppressor nations, but has also aroused distrust in these nations in general, and even in their proletariat, for many years to come.";
        let persian = "این کتاب درباره‌ی تاریخ جنبش کارگری است و در آن از زندگی مردم و از کار و کوشش آنها در سال‌های گذشته سخن گفته می‌شود و خواننده با بسیاری از رویدادهای آن روزگار آشنا می‌شود. نویسنده در این کتاب کوشیده است تا همه‌ی آنچه را که دیده و شنیده بود بی‌کم و کاست برای خوانندگان امروز بنویسد و به یادگار بگذارد تا فراموش نشود.";
        let d = scan(english, english);
        d.give_picture(3, vec![2; 16], 4, 4);
        assert_eq!(d.page_text(3, o).join(" "), english);
        assert_eq!(d.lang(), "en");
        // a Persian book with an English cover
        let d = scan("THE HISTORY OF THE WORKING CLASS MOVEMENT, by the author of many other books", persian);
        for (n, k) in [(1, 1), (3, 2)] {
            d.give_picture(n, vec![k; 16], 4, 4);
            d.page_text(n, o);
        }
        assert_eq!(d.lang(), "fa");
        assert!(d.page_text(3, o).join(" ").contains("جنبش کارگری"));
    }

    #[test]
    fn wait_for_picture_stops_when_cancelled() {
        let engines = Arc::new(Engines { ocr: Some(Box::new(dummy_ocr)), translate: None });
        let doc = open_pages("scan.pdf", vec![Vec::new()], engines);
        let mut doc = Arc::try_unwrap(doc).unwrap_or_else(|_| panic!("unique"));
        doc.pdfjs = true;
        doc.st.lock().unwrap().scanned.insert(1);
        let doc = Arc::new(doc);
        let cancel = Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(30));
            c2.store(true, Ordering::SeqCst);
        });
        assert!(!doc.wait_for_picture(1, &|| cancel.load(Ordering::SeqCst)));
        t.join().unwrap();
    }
}





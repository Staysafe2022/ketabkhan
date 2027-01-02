
#![forbid(unsafe_code)]

use khana::doc::{open_document, Engines, Opts};
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("dump") => dump(&args[2], &args[3..]),
        Some("plans") => plans(&args[2], &args[3]),
        Some("say") => say(&args[2], &args[3], args.get(4).map(|s| s.as_str()).unwrap_or("donated_rahul.wav"), false),
        Some("say-quick") => say(&args[2], &args[3], args.get(4).map(|s| s.as_str()).unwrap_or("donated_rahul.wav"), true),
        Some("hear") => hear(&args[2]),
        // vowelprobe REFVOICES TESTVOICES WORD...: each voice says each vowel version of each word;
        // the test voices' takes are matched against the reference voices' (comma-separated wav names)
        Some("vowelprobe") => vowel_probe(&args[2], &args[3], &args[4..]),
        // vowelloo NREFS WORD...: every voice in turn is the reader, matched against NREFS of the others;
        // prints «word voice said heard margin» per take
        // vspell WORD...: a word's vowel versions and the marked spelling of each
        Some("vspell") => {
            let eng = khana::tts::Engine::new(&khana::vocab::models_dir().join("parsigo/model")).unwrap();
            eng.g2p.set_lexicon(&[]);
            let of = |s: &str| eng.g2p.spelling_phonemes(s).ok().map(|p| p.replace(' ', ""));
            for w in &args[2..] {
                let base = of(w).unwrap_or_default();
                let plan: String = eng.plan_text(w).into_iter().flat_map(|(_, p)| p.into_iter().map(|x| x.0)).collect::<Vec<_>>().join("");
                let vs: Vec<String> = khana::vowels::variants(&base).into_iter().map(|v| format!("{v}={}", khana::vowels::marked_spelling(w, &v, &of).unwrap_or("-".into()))).collect();
                println!("{w} base={base} plan={plan} {}", vs.join(" "));
            }
        }
        // vowellisten WORD WAV...: the pronunciation panel's microphone, as the app answers it
        Some("vowellisten") => {
            let app = khana::app::App::new(khana::engines::engines());
            let web = std::path::PathBuf::from(".").join("web");
            let tok = app.token.clone();
            app.handle("GET", "/api/init", "", Some(&tok), &[], &web);
            let word = &args[2];
            let enc = |t: &str| t.bytes().map(|b| format!("%{b:02X}")).collect::<String>();
            // (KHANA_PAIR=«a|b»: the minimal-pair check instead, words given in place of WORD)
            let q = match std::env::var("KHANA_PAIR") { Ok(p) => format!("mode=pair&words={}", enc(&p)), Err(_) => format!("mode=free&doc=x&word={}", enc(word)) };
            for f in &args[3..] {
                let (a, sr) = khana::audio::read_wav(std::path::Path::new(f)).unwrap();
                let a = if sr == 24000 { khana::audio::resample_poly(&a, 2, 3) } else { a };
                let body: Vec<u8> = khana::audio::to_pcm16(&a).iter().flat_map(|x| x.to_le_bytes()).collect();
                let t0 = std::time::Instant::now();
                let r = app.handle("POST", "/api/listen", &q, Some(&tok), &body, &web);
                println!("{f}: {} {} ({:.1} s)", r.status, String::from_utf8_lossy(&r.body), t0.elapsed().as_secs_f64());
            }
        }
        // pairtest FILE: each line «word1 word2» (vowel marks allowed); every voice says each word, the recogniser picks between the two
        Some("pairtest") => pair_test(&args[2]),
        // serve PORT: the app on http://127.0.0.1:PORT for testing in a browser (run with HOME set to a test folder)
        Some("serve") => serve(args[2].parse().unwrap()),
        Some("vowelloo") => vowel_loo(args[2].parse().unwrap(), &args[3..]),
        Some("api") => api_test(&args[2]),
        // export <layout.json|txt> <first> <last> <out> : the app's own MP3 export, voice KHANA_VOICE (default seda14)
        Some("export") => export_test(&args[2], &args[3], &args[4], &args[5]),
        Some("finish") => {
            let pages: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
            let out: Vec<Vec<String>> = pages.iter().map(|p| {
                let lines: Vec<khana::ocr::Line> = p["lines"].as_array().map(|ls| ls.iter().map(|l| khana::ocr::Line {
                    t: l["t"].as_str().unwrap().to_string(), x0: l["x0"].as_f64().unwrap(), x1: l["x1"].as_f64().unwrap(),
                    top: l["top"].as_f64().unwrap(), bot: l["bot"].as_f64().unwrap() }).collect()).unwrap_or_default();
                if lines.is_empty() { return Vec::new(); }
                let paras: Vec<String> = khana::ocr::ocr_paragraphs(&lines).into_iter()
                    .map(|q| if khana::text::rtl(&q) { khana::ocr::fix_ocr_farsi(&q) } else { q }).collect();
                if paras.iter().map(|q| khana::pyre::split_ws(q).len()).sum::<usize>() <= 2 { Vec::new() } else { paras }
            }).collect();
            println!("{}", serde_json::to_string(&out).unwrap());
        }
        Some("fix") => {
            let items: Vec<String> = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
            let out: Vec<String> = items.iter().map(|t| khana::ocr::fix_ocr_farsi(t)).collect();
            println!("{}", serde_json::to_string(&out).unwrap());
        }
        // ocrphone PAGE.gray...: each picture read as a phone reads it (the app's own line finder, no Apple Vision)
        Some("ocrphone") => {
            for f in &args[2..] {
                let b = std::fs::read(f).unwrap();
                let (w, h) = (u32::from_le_bytes(b[0..4].try_into().unwrap()) as usize, u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize);
                let mut tr = khana::ocr::Trace::default();
                let paras = khana::ocr::ocr_found_lines(&b[8..], w, h, &mut tr);
                let paras = if tr.whole.is_empty() { paras } else { tr.whole };
                println!("{}", serde_json::to_string(&paras).unwrap());
            }
        }
        // ocrlines PAGE.gray...: the lines read on each picture and their places (parts of the page's width and height)
        Some("ocrlines") => {
            for f in &args[2..] {
                let b = std::fs::read(f).unwrap();
                let (w, h) = (u32::from_le_bytes(b[0..4].try_into().unwrap()) as usize, u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize);
                let mut tr = khana::ocr::Trace::default();
                khana::ocr::ocr_found_lines(&b[8..], w, h, &mut tr);
                let lines = if tr.whole_positions.is_empty() { tr.positions } else { tr.whole_positions };
                let lines: Vec<serde_json::Value> = lines.iter().map(|l| serde_json::json!([l.t, l.x0, l.top, l.x1, l.bot])).collect();
                println!("{}", serde_json::to_string(&lines).unwrap());
            }
        }
        Some("pages") => {
            let data = std::fs::read(&args[2]).unwrap();
            let name = std::path::Path::new(&args[2]).file_name().unwrap().to_string_lossy().into_owned();
            let d = khana::doc::open_document(&name, &data, std::sync::Arc::new(khana::engines::engines())).unwrap();
            let (a, b): (usize, usize) = (args[3].parse().unwrap(), args[4].parse().unwrap());
            let out: Vec<Vec<String>> = (a..=b.min(d.n_pages)).map(|n| d.page_text(n, khana::doc::Opts { reversed: false, persian_yeh: true, translate: false })).collect();
            println!("{}", serde_json::to_string(&out).unwrap());
        }
        // layout PAGES.json FIRST LAST: the reading text a pdf.js layout (as web/pdfjs/frame.mjs sends it) becomes
        // lines JSON A B: each page's lines as built from the PDF's pieces, before any cleaning
        Some("lines") => {
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
            let num = |x: Option<&serde_json::Value>| x.and_then(|v| v.as_f64()).unwrap_or(0.0);
            let (a, b): (usize, usize) = (args[3].parse().unwrap(), args[4].parse().unwrap());
            for (n, p) in v["pages"].as_array().unwrap().iter().enumerate().skip(a - 1).take(b + 1 - a) {
                let items: Vec<khana::text::LayoutItem> = p["items"].as_array().unwrap().iter().filter_map(|it| {
                    let a = it.as_array()?;
                    Some(khana::text::LayoutItem { s: a[0].as_str()?.to_string(), x0: num(a.get(1)), top: num(a.get(2)), x1: num(a.get(3)), bot: num(a.get(4)),
                        size: num(a.get(5)), rtl: num(a.get(6)) > 0.0 })
                }).collect();
                println!("=== {}", n + 1);
                for l in khana::text::layout_lines(&items, num(p.get("h"))) {
                    println!("{}", l.text);
                }
            }
        }
        Some("layout") => {
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
            let num = |x: Option<&serde_json::Value>| x.and_then(|v| v.as_f64()).unwrap_or(0.0);
            let pages: Vec<(Vec<khana::text::LayoutItem>, f64, f64, bool)> = v["pages"].as_array().unwrap().iter().map(|p| {
                let items = p["items"].as_array().unwrap().iter().filter_map(|it| {
                    let a = it.as_array()?;
                    Some(khana::text::LayoutItem { s: a[0].as_str()?.to_string(), x0: num(a.get(1)), top: num(a.get(2)), x1: num(a.get(3)), bot: num(a.get(4)),
                        size: num(a.get(5)), rtl: num(a.get(6)) > 0.0 })
                }).collect();
                (items, num(p.get("w")), num(p.get("h")), p.get("images").and_then(|v| v.as_bool()).unwrap_or(false))
            }).collect();
            // KHANA_TITLE=«…»: the book's title, for one whose checked text comes with the app
            let name = format!("{}.pdf", std::env::var("KHANA_TITLE").unwrap_or("book".into()));
            let d = match khana::doc::checked_text(std::path::Path::new("web"), &name, &pages) {
                Some(text) => khana::doc::open_checked(&name, text, std::sync::Arc::new(khana::engines::engines())),
                None => khana::doc::open_document_layout(&name, pages, std::sync::Arc::new(khana::engines::engines())),
            };
            // KHANA_PICTURES=DIR: scanned pages drawn grey (DIR/N.gray), for text recognition as in the app
            if let Ok(dir) = std::env::var("KHANA_PICTURES") {
                for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let p = e.path();
                    let Some(n) = p.file_name().and_then(|f| f.to_str()).and_then(|f| f.strip_suffix(".gray")).and_then(|n| n.parse::<usize>().ok()) else { continue };
                    let b = std::fs::read(&p).unwrap();
                    let (w, h) = (u32::from_le_bytes(b[0..4].try_into().unwrap()) as usize, u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize);
                    eprintln!("picture {n} needed {}", d.needs_picture(n));
                    d.give_picture(n, b[8..].to_vec(), w, h);
                }
            }
            // KHANA_SCAN_INFO=1: the pages the app would read by OCR, and each page's share of known Persian words
            if std::env::var("KHANA_SCAN_INFO").is_ok() {
                let o = khana::doc::Opts { reversed: false, persian_yeh: true, translate: false };
                let ocr: Vec<usize> = (1..=d.n_pages).filter(|&n| d.needs_picture(n)).collect();
                println!("ocr pages {} of {}: {:?}", ocr.len(), d.n_pages, ocr);
                for n in 1..=d.n_pages {
                    if ocr.contains(&n) { continue; }
                    if let Some(k) = khana::text::known_ratio(&d.page_text(n, o)) { println!("known {n} {k:.2}"); }
                }
                return;
            }
            // KHANA_CHAPTERS=1: the chapters found from the book's printed contents, «page<TAB>title»
            if std::env::var("KHANA_CHAPTERS").is_ok() {
                let o = khana::doc::Opts { reversed: false, persian_yeh: true, translate: false };
                for c in khana::chapters::from_contents(d.n_pages, &|n| d.page_text(n, o)) { println!("{}\t{}", c.page, c.title); }
                return;
            }
            let (a, b): (usize, usize) = (args[3].parse().unwrap(), args[4].parse().unwrap());
            // KHANA_TR=1: translate a foreign-language book as the app does (KHANA_TRANSLATE_MODEL picks the model)
            let translate = std::env::var("KHANA_TR").is_ok();
            if translate { eprintln!("lang {}", d.lang()); }
            // KHANA_MT_ACCURATE=1: the settings' accurate translation (beam 3 on a phone too)
            khana::translate::set_accurate(std::env::var("KHANA_MT_ACCURATE").is_ok());
            for n in a..=b.min(d.n_pages) {
                println!("=== {n}");
                for p in d.page_text(n, khana::doc::Opts { reversed: false, persian_yeh: true, translate }) {
                    println!("¶ {p}");
                }
            }
        }
        // checked TITLE PAGES: a scan that comes with a checked text, printed as `layout` prints a book
        Some("checked") => {
            let n: usize = args[3].parse().unwrap();
            let empty: Vec<(Vec<khana::text::LayoutItem>, f64, f64, bool)> = (0..n).map(|_| (Vec::new(), 1.0, 1.0, true)).collect();
            let name = format!("{}.pdf", args[2]);
            let text = khana::doc::checked_text(std::path::Path::new("web"), &name, &empty).expect("no checked text of this name and length");
            let d = khana::doc::open_checked(&name, text, std::sync::Arc::new(khana::engines::engines()));
            for n in 1..=d.n_pages {
                println!("=== {n}");
                for p in d.page_text(n, khana::doc::Opts { reversed: false, persian_yeh: true, translate: false }) {
                    println!("¶ {p}");
                }
            }
        }
        // spell SPELLING... | WORD=SPELLING...: the phonemes a pronunciation fix makes from a spelling (diacritics or
        // Finglish), and for WORD=SPELLING the phonemes the word then gets when read, as «اصلاح تلفظ» saves it
        Some("spell") => {
            let models = khana::vocab::models_dir();
            let eng = khana::tts::Engine::new(&models.join("parsigo/model")).unwrap();
            for a in &args[2..] {
                match a.split_once('=') {
                    Some((w, s)) => {
                        eng.g2p.set_lexicon(&[(w.to_string(), s.to_string())]);
                        let read = eng.g2p.phonemise(&khana::text::repair_default(w), true).unwrap_or_default();
                        println!("{w}\t{s}\t{}\t{read}", eng.g2p.spelling_phonemes(s).unwrap_or_default());
                    }
                    None => println!("{a}\t{}", eng.g2p.spelling_phonemes(a).unwrap_or_default()),
                }
            }
        }
        // probe VOICE.wav OUT_PREFIX "text"...: speak each text (KHANA_LEX="word=phonemes|..." overrides) and print what Whisper heard
        Some("probe") => {
            let models = khana::vocab::models_dir();
            let eng = khana::tts::Engine::new(&models.join("parsigo/model")).unwrap();
            let lex: Vec<(String, String)> = std::env::var("KHANA_LEX").unwrap_or_default().split('|').filter_map(|e| e.split_once('=')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
            eng.g2p.set_lexicon(&lex);
            if std::env::var_os("KHANA_NO_LISTEN").is_some() { khana::tts::LISTEN.store(false, std::sync::atomic::Ordering::Relaxed); }
            let wav = models.join("parsigo/voices").join(&args[2]);
            for (i, text) in args[4..].iter().enumerate() {
                let clean = khana::tts::speech_clean(text);
                let plan: Vec<String> = eng.plan_text(&clean).into_iter().flat_map(|(_, p)| p.into_iter().map(|x| x.0)).collect();
                let vid = khana::app::VOICES.iter().find(|v| v.wav == args[2]).map_or("seda14", |v| v.id);
                let a = eng.synthesize_text(&clean, vid, &wav, 5, false, &|| false).unwrap();
                std::fs::write(format!("{}{i}.wav", args[3]), khana::audio::wav_bytes(&a, 24000)).unwrap();
                let pcm = khana::audio::resample_poly(&a, 2, 3);
                khana::stt::start(pcm, "fa").unwrap();
                let st = loop {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    let st = khana::stt::status();
                    if st.state == "done" || st.state == "error" { break st; }
                };
                println!("{text}\n   ph: {}\n   whisper: {}{}", plan.join(" | "), st.text, st.error);
            }
            let r: Vec<u64> = khana::tts::REASONS.iter().map(|x| x.load(std::sync::atomic::Ordering::Relaxed)).collect();
            println!("reasons {r:?}");
        }
        // ph "text"...: only the phonemes the reader would speak, no audio
        // phbook TEXT: a book as `layout` prints it («=== N», «¶ …»), each paragraph planned as the app reads it, with the
        // paragraphs around it; one JSON line a paragraph: page, the text, its phonemes, and the consonants off (miss)
        Some("phbook") => {
            let models = khana::vocab::models_dir();
            let eng = khana::tts::Engine::new(&models.join("parsigo/model")).unwrap();
            eng.g2p.set_lexicon(&[]);
            let mut paras: Vec<(usize, String)> = Vec::new();
            let mut page = 0;
            for l in std::fs::read_to_string(&args[2]).unwrap().lines() {
                if let Some(n) = l.strip_prefix("=== ") { page = n.trim().parse().unwrap_or(0); }
                else if let Some(t) = l.strip_prefix("¶ ") { paras.push((page, t.to_string())); }
            }
            for (k, (page, text)) in paras.iter().enumerate() {
                let before = if k > 0 { paras[k - 1].1.as_str() } else { "" };
                let after = paras.get(k + 1).map_or("", |p| p.1.as_str());
                let clean = khana::tts::speech_clean(text);
                let plan: Vec<String> = eng.plan_text_near(&clean, &format!("{before}\n"), &format!("\n{after}")).into_iter().flat_map(|(_, p, _)| p.into_iter().map(|x| x.0)).collect();
                let ph = plan.join(" | ");
                let miss = if text.chars().any(|c| c.is_ascii_digit() || ('۰'..='۹').contains(&c)) { -1 } else { khana::g2p::phoneme_misses(&khana::normfa::normalize(&clean), &plan.join(" ")) as i64 };
                println!("{}", serde_json::json!({"page": page, "text": text, "ph": ph, "miss": miss}));
            }
        }
        // cast TEXT: who says what in a book as `layout` prints it: «page.paragraph<TAB>who<TAB>words», and «-» for
        // what the narrator says
        Some("cast") => {
            let mut pages: Vec<Vec<String>> = Vec::new();
            for l in std::fs::read_to_string(&args[2]).unwrap().lines() {
                if l.starts_with("=== ") { pages.push(Vec::new()); }
                else if let (Some(t), Some(p)) = (l.strip_prefix("¶ "), pages.last_mut()) { p.push(t.to_string()); }
            }
            let cast = khana::speakers::Cast::of(&pages);
            // (and the voices 2, 3 and 4 as the characters get them when voice 1 reads)
            let mut voices: Vec<(String, usize)> = cast.voices(&[khana::speakers::Sex::Woman; 3]).into_iter().collect();
            voices.sort();
            eprintln!("{}", voices.iter().map(|(k, v)| format!("{k}={}", v + 2)).collect::<Vec<_>>().join(" "));
            for (n, paras) in pages.iter().enumerate() {
                let before: Vec<&str> = pages[n.saturating_sub(2)..n].iter().flatten().map(|p| p.as_str()).collect();
                let here: Vec<&str> = paras.iter().map(|p| p.as_str()).collect();
                let said = cast.page(n, &before, &here);
                for (k, p) in here.iter().enumerate() {
                    let mut at = 0;
                    for s in said.iter().filter(|s| s.para == k) {
                        if !p[at..s.start].trim().is_empty() { println!("{}.{k}\t-\t{}", n + 1, p[at..s.start].trim()); }
                        println!("{}.{k}\t{}\t{}", n + 1, s.who, p[s.start..s.end].trim());
                        at = s.end;
                    }
                    if !p[at..].trim().is_empty() { println!("{}.{k}\t-\t{}", n + 1, p[at..].trim()); }
                }
            }
        }
        // phpieces FILE: how each piece is said, cut and asked for as the app does it (a line each: {"text","before","after"})
        Some("phpieces") => {
            let models = khana::vocab::models_dir();
            let eng = khana::tts::Engine::new(&models.join("parsigo/model")).unwrap();
            eng.g2p.set_lexicon(&[]);
            let file = std::fs::read_to_string(&args[2]).unwrap();
            let lines: Vec<&str> = file.lines().collect();
            let said: Vec<std::sync::OnceLock<String>> = lines.iter().map(|_| std::sync::OnceLock::new()).collect();
            let next = std::sync::atomic::AtomicUsize::new(0);
            std::thread::scope(|s| {
                for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(2).max(1) {
                    s.spawn(|| while let Some((i, l)) = Some(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).and_then(|i| lines.get(i).map(|l| (i, l))) {
                        let v: serde_json::Value = serde_json::from_str(l).unwrap();
                        let t = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("");
                        let clean = khana::tts::speech_clean(&khana::tts::speech_skip_noise(t("text")));
                        let plan: Vec<String> = eng.plan_text_near(&clean, t("before"), t("after")).into_iter().flat_map(|(_, p, _)| p.into_iter().map(|x| x.0)).collect();
                        let _ = said[i].set(plan.join(" | "));
                    });
                }
            });
            for l in &said { println!("{}", l.get().map_or("", |l| l)); }
        }
        // phwords FILE: as phpieces, and every word with its sound («word=sound», one with no sound of its own «word=»), a line for each piece
        Some("phwords") => {
            let eng = khana::tts::Engine::new(&khana::vocab::models_dir().join("parsigo/model")).unwrap();
            eng.g2p.set_lexicon(&[]);
            for (piece, said) in std::fs::read_to_string(&args[2]).unwrap().lines().zip(std::fs::read_to_string(&args[3]).unwrap().lines()) {
                let v: serde_json::Value = serde_json::from_str(piece).unwrap();
                let clean = khana::tts::speech_clean(&khana::tts::speech_skip_noise(v["text"].as_str().unwrap_or("")));
                let ws: Vec<String> = clean.split_whitespace().filter(|w| !khana::lexicon::core(w).is_empty()).map(str::to_string).collect();
                let ph: Vec<String> = said.split_whitespace().filter(|p| *p != "|").map(str::to_string).collect();
                let at = khana::lexicon::align_words(&ws, &ph);
                println!("{}", ws.iter().enumerate().map(|(i, w)| format!("{w}={}", at.iter().find(|a| a.0 == i).map_or("", |a| ph[a.1].as_str()))).collect::<Vec<_>>().join(" "));
            }
        }
        // measure PIECES.v2 VOICE[@TEMPO][=SAMPLE.wav],… [WAVDIR]: every voice speaks every piece as the app speaks it (at the voice's own
        // tempo) and the small recognizer listens; a JSON line each: {"voice","id","text","ph","heard","secs"}. SAMPLE.wav: another
        // sample for that voice; WAVDIR keeps the sounds, for `whisper` to hear them too. One engine for all: two would
        // not fit side by side in a small computer's memory
        Some("measure") => measure(&args[2], &args[3], args.get(4).map(|s| s.as_str())),
        // tempo IN.wav SPEED OUT.wav: the same sound, said faster (a voice speaks at the pace of its sample)
        Some("tempo") => {
            let (a, sr) = khana::audio::read_wav(std::path::Path::new(&args[2])).unwrap();
            let a = khana::stretch::stretch(&a, args[3].parse().unwrap(), sr as usize);
            std::fs::write(&args[4], khana::audio::wav_bytes(&a, sr)).unwrap();
        }
        // whisper WAV...: what the dictation recognizer hears in each file («file<TAB>text»)
        Some("whisper") => for f in &args[2..] {
            let (a, sr) = khana::audio::read_wav(std::path::Path::new(f)).unwrap();
            khana::stt::start(if sr == 24000 { khana::audio::resample_poly(&a, 2, 3) } else { a }, "fa").unwrap();
            let st = loop {
                std::thread::sleep(std::time::Duration::from_millis(20));
                let st = khana::stt::status();
                if st.state == "done" || st.state == "error" { break st; }
            };
            println!("{f}\t{}{}", st.text.replace('\n', " "), st.error);
            // (the thread that wrote «done» may still be closing)
            std::thread::sleep(std::time::Duration::from_millis(30));
        },
        // listen PIECES.v2 VOICE PART OF [SPEED]: every sentence of the book is spoken and the recognizer listens (PART of OF:
        // several at once share a book): «paragraph.sentence<TAB>text<TAB>heard»
        Some("listen") => listen(&args[2], &args[3], args[4].parse().unwrap(), args[5].parse().unwrap(), args.get(6).and_then(|s| s.parse().ok()).unwrap_or(1.0)),
        Some("ph") => {
            let models = khana::vocab::models_dir();
            let eng = khana::tts::Engine::new(&models.join("parsigo/model")).unwrap();
            eng.g2p.set_lexicon(&[]);
            for text in &args[2..] {
                let clean = khana::tts::speech_clean(text);
                let plan: Vec<String> = eng.plan_text(&clean).into_iter().flat_map(|(_, p)| p.into_iter().map(|x| x.0)).collect();
                let miss = if text.chars().any(|c| c.is_ascii_digit() || ('۰'..='۹').contains(&c)) { 0 } else { khana::g2p::phoneme_misses(&khana::normfa::normalize(&clean), &plan.join(" ")) };
                println!("{text}\n   ph: {}\n   miss: {miss}", plan.join(" | "));
            }
        }
        // cost WORD...: how common each word is to the OCR mender (lower is more common; 99 unknown) and whether the word list has it
        // after WORD: the likeliest words after WORD in the speech model's word pairs; pair A B: the cost of B after A
        Some("after") => {
            let m = khana::vocab::word_pairs().expect("word pairs");
            for (w, c) in m.likeliest_after(&args[2], 15) {
                println!("{c:.2} {w}");
            }
        }
        Some("pair") => {
            let m = khana::vocab::word_pairs().expect("word pairs");
            for w in args[2..].windows(2) {
                println!("{} {} {:?} (alone {:?})", w[0], w[1], m.after(&w[0], &w[1]), m.alone(&w[1]));
            }
        }
        Some("cost") => {
            let c = khana::vocab::word_costs();
            eprintln!("{} words", c.len());
            for w in &args[2..] {
                println!("{w} cost={:?} listed={}", c.get(w.replace('\u{200c}', "").as_str()).map(|v| v.cost), khana::vocab::farsi_words().contains(&w.replace('\u{200c}', "")));
            }
        }
        Some("sp") => {
            for w in &args[2..] {
                println!("{w} {:?} vocab={}", khana::vocab::nllb_sp().unwrap().encode(w), khana::vocab::in_vocab(w));
            }
        }
        Some("vocab") => {
            let mut w: Vec<&String> = khana::vocab::farsi_words().iter().collect();
            w.sort();
            for x in w { println!("{x}"); }
        }
        Some("tr") => {
            let data = std::fs::read(&args[2]).unwrap();
            let name = std::path::Path::new(&args[2]).file_name().unwrap().to_string_lossy().into_owned();
            let d = khana::doc::open_document(&name, &data, std::sync::Arc::new(khana::engines::engines())).unwrap();
            let n: usize = args[3].parse().unwrap();
            let t0 = std::time::Instant::now();
            let out = d.page_text(n, khana::doc::Opts { reversed: false, persian_yeh: true, translate: true });
            eprintln!("lang {} in {:.1} s", d.lang(), t0.elapsed().as_secs_f64());
            println!("{}", serde_json::to_string(&out).unwrap());
        }
        _ => eprintln!("usage: khana-cli dump OUT_DIR files..."),
    }
}

fn dump(out_dir: &str, files: &[String]) {
    std::fs::create_dir_all(out_dir).unwrap();
    let engines = Arc::new(Engines { ocr: Some(Box::new(|_, _, _, _| vec!["<<OCR>>".to_string()])), translate: None });
    let jobs: usize = std::env::var("JOBS").ok().and_then(|s| s.parse().ok()).unwrap_or(6);
    let queue = std::sync::Mutex::new(files.to_vec());
    std::thread::scope(|s| {
        for _ in 0..jobs {
            s.spawn(|| loop {
                let Some(path) = queue.lock().unwrap().pop() else { break };
                let name = std::path::Path::new(&path).file_name().unwrap().to_string_lossy().into_owned();
                let data = std::fs::read(&path).unwrap_or_default();
                let res = match open_document(&name, &data, engines.clone()) {
                    Ok(doc) => {
                        let st = doc.st.lock().unwrap();
                        let mut scanned: Vec<usize> = st.scanned.iter().copied().collect();
                        scanned.sort();
                        let pages_raw = st.pages.clone();
                        drop(st);
                        let opts = Opts { reversed: false, persian_yeh: true, translate: false };
                        let text: Vec<Vec<String>> = (1..=doc.n_pages).map(|n| doc.page_text(n, opts)).collect();
                        let fix: serde_json::Map<String, serde_json::Value> =
                            doc.font_fix.iter().map(|(c, r)| (c.to_string(), serde_json::Value::String(r.clone()))).collect();
                        serde_json::json!({"name": name, "lang": doc.lang(), "scanned": scanned, "had_scans": doc.had_scans,
                                           "pages_raw": pages_raw, "font_fix": fix, "text": text})
                    }
                    Err(e) => serde_json::json!({"name": name, "error": e}),
                };
                std::fs::write(format!("{out_dir}/{name}.json"), serde_json::to_string(&res).unwrap()).unwrap();
                println!("{name}");
            });
        }
    });
}

fn plans(input: &str, output: &str) {
    use khana::planner::{plan_phrases, split_sentences, Chunker};
    let models = khana::vocab::models_dir().join("parsigo");
    let eng = khana::tts::Engine::new(&models.join("model")).unwrap();
    eng.g2p.set_lexicon(&[]);
    let items: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(input).unwrap()).unwrap();
    let ch = Chunker { tok: &eng.sp };
    let t0 = std::time::Instant::now();
    let mut out = Vec::new();
    for it in &items {
        let text = khana::tts::speech_clean(it["text"].as_str().unwrap());
        let mut sents = Vec::new();
        for para in khana::pyre::split(r"\n\s*\n", &text) {
            for sent in split_sentences(&para) {
                let (plan, err) = match plan_phrases(&sent, &eng.g2p, &eng.sp) {
                    Ok(p) => (p, serde_json::Value::Null),
                    Err(_) => {
                        let clean = khana::pyre::sub(r"[^\u0600-\u06FF\u200cA-Za-z0-9\s.,،؛:!?؟«»()\-]", " ", &sent);
                        let r = if khana::pyre::strip(&clean).is_empty() { Ok(Vec::new()) } else { plan_phrases(&clean, &eng.g2p, &eng.sp) };
                        match r {
                            Ok(p) => (p, "cleaned".into()),
                            Err(_) => (Vec::new(), "skipped".into()),
                        }
                    }
                };
                let chunks: Vec<Vec<String>> = plan.iter().map(|(p, _)| ch.chunk_phonemes(khana::pyre::strip(p))).collect();
                sents.push(serde_json::json!({"sent": sent, "err": err, "plan": plan, "chunks": chunks}));
            }
        }
        out.push(serde_json::json!({"doc": it["doc"], "page": it["page"], "text": it["text"], "sents": sents}));
    }
    eprintln!("{} paragraphs in {:.1} s", items.len(), t0.elapsed().as_secs_f64());
    std::fs::write(output, serde_json::to_string(&out).unwrap()).unwrap();
}

fn say(text: &str, out: &str, voice: &str, quick: bool) {
    let models = khana::vocab::models_dir();
    let eng = khana::tts::Engine::new(&models.join("parsigo/model")).unwrap();
    // KHANA_LEX=«word=phonemes|…»: pronunciation fixes, as the settings' list holds them
    let lex: Vec<(String, String)> = std::env::var("KHANA_LEX").unwrap_or_default().split('|').filter_map(|e| e.split_once('=')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
    eng.g2p.set_lexicon(&lex);
    let wav = if models.join("voices").join(voice).is_file() { models.join("voices").join(voice) } else if std::path::Path::new(voice).is_file() { std::path::PathBuf::from(voice) } else { models.join("parsigo/voices").join(voice) };
    let t0 = std::time::Instant::now();
    // KHANA_SPEED=1.25: the reading speed of the settings (with the natural tone, as the app reads)
    let speed: f64 = std::env::var("KHANA_SPEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let vid = khana::app::VOICES.iter().find(|v| v.wav == voice).map_or(voice, |v| v.id);
    let a = eng.synthesize_text_with_speed(&khana::tts::speech_clean(text), vid, &wav, speed, 5, quick, false, None, &|| false).unwrap();
    let secs = a.len() as f64 / 24000.0;
    eprintln!("{secs:.1} s of speech in {:.1} s ({:.2}x real time)", t0.elapsed().as_secs_f64(), secs / t0.elapsed().as_secs_f64());
    std::fs::write(out, khana::audio::wav_bytes(&a, 24000)).unwrap();
    let pcm = khana::audio::resample_poly(&a, 2, 3);
    eprintln!("heard: {}", khana::asr::transcribe16(&khana::audio::to_pcm16(&pcm), None));
}

fn listen(pieces: &str, voice: &str, part: usize, of: usize, speed: f64) {
    let models = khana::vocab::models_dir();
    let eng = khana::tts::Engine::new(&models.join("parsigo/model")).unwrap();
    eng.g2p.set_lexicon(&[]);
    let v = khana::app::VOICES.iter().find(|v| v.wav == voice).expect("a voice of the app");
    let wav = [models.join("voices"), std::path::PathBuf::from("voices")].into_iter().map(|d| d.join(voice)).find(|p| p.is_file()).expect("the voice's file");
    let mut n = 0;
    for (i, line) in std::fs::read_to_string(pieces).unwrap().lines().enumerate() {
        let p: serde_json::Value = serde_json::from_str(line).unwrap();
        let of_piece = |k: &str| p[k].as_str().unwrap_or("").to_string();
        let clean = khana::tts::speech_clean(&khana::tts::speech_skip_noise(&of_piece("text")));
        let sents = khana::planner::split_sentences(&clean);
        for (k, sent) in sents.iter().enumerate() {
            n += 1;
            if n % of != part || sent.split_whitespace().count() < 2 { continue; }
            let near = (format!("{} {}", of_piece("before"), sents[..k].join(" ")), format!(" {} {}", sents[k + 1..].join(" "), of_piece("after")));
            let Ok(a) = eng.synthesize_planned_in_order(&eng.plan_text_near(sent, &near.0, &near.1), v.id, &wav, speed, 2, false, false, None, &|| false) else { continue };
            let pcm = khana::audio::resample_poly(&a, 2, 3);
            println!("{}.{}\t{sent}\t{}", i + 1, k + 1, khana::asr::transcribe16(&khana::audio::to_pcm16(&pcm), None));
        }
    }
}

fn measure(pieces: &str, voices: &str, keep: Option<&str>) {
    let models = khana::vocab::models_dir();
    let eng = khana::tts::Engine::new(&models.join("parsigo/model")).unwrap();
    eng.g2p.set_lexicon(&[]);
    // KHANA_RAW=1: as the speech model says it, at its own pace and without the sentence's melody (to make a voice sample)
    let raw = std::env::var_os("KHANA_RAW").is_some();
    // (a name after the voice's own keeps what is learned of it apart: «seda2=a.wav» and «seda2=b.wav» are two voices here)
    let voices: Vec<(&str, &khana::app::VoiceInfo, std::path::PathBuf, f64)> = voices.split(',').map(|a| {
        let (id, file) = a.split_once('=').map_or((a, None), |(v, f)| (v, Some(std::path::PathBuf::from(f))));
        let (id, tempo) = id.split_once('@').map_or((id, None), |(v, t)| (v, Some(t.parse::<f64>().unwrap())));
        let v = khana::app::VOICES.iter().find(|v| v.id == id).expect("a voice of the app");
        let own = || [std::path::PathBuf::from("voices"), models.join("parsigo/voices")].into_iter().map(|d| d.join(v.wav)).find(|p| p.is_file()).expect("the voice's file");
        (a, v, file.unwrap_or_else(own), if raw { 1.0 } else { tempo.unwrap_or(v.tempo) })
    }).collect();
    let text = std::fs::read_to_string(pieces).unwrap();
    let jobs: Vec<serde_json::Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| loop {
                let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(p) = jobs.get(n / voices.len()) else { break };
                let (name, v, wav, tempo) = &voices[n % voices.len()];
                let t = |k: &str| p[k].as_str().unwrap_or("").to_string();
                let mut plan = eng.plan_text_near(&khana::tts::speech_clean(&khana::tts::speech_skip_noise(&t("text"))), &t("before"), &t("after"));
                // («say»: these sounds in place of the planned ones, to compare ways of writing a word)
                if let (Some(say), Some(first)) = (p["say"].as_str(), plan.first_mut()) { first.1 = vec![(say.to_string(), 0.0)]; plan.truncate(1); }
                let ph: Vec<&str> = plan.iter().flat_map(|(_, p, _)| p.iter().map(|x| x.0.as_str())).collect();
                let Ok(a) = eng.synthesize_planned_in_order(&plan, name, wav, *tempo, 1, false, raw, None, &|| false) else { continue };
                let pcm = khana::audio::resample_poly(&a, 2, 3);
                if let Some(dir) = keep { std::fs::write(format!("{dir}/{}-{}.wav", wav.file_stem().unwrap().to_string_lossy(), t("id")), khana::audio::wav_bytes(&a, 24000)).unwrap(); }
                let heard = khana::asr::transcribe16(&khana::audio::to_pcm16(&pcm), None);
                println!("{}", serde_json::json!({"voice": v.id, "sample": wav.file_stem().unwrap().to_string_lossy(), "id": t("id"), "text": t("text"), "ph": ph.join(" | "), "heard": heard, "secs": a.len() as f64 / 24000.0}));
            });
        }
    });
    let r = |x: &std::sync::atomic::AtomicU64| x.load(std::sync::atomic::Ordering::Relaxed);
    eprintln!("seconds of work: speaking {} sounding {} checking {} listening {}; {} takes for {} pieces; reasons {:?}", r(&khana::tts::PROFILE[0]) / 1_000_000_000, r(&khana::tts::PROFILE[1]) / 1_000_000_000,
        r(&khana::tts::PROFILE[2]) / 1_000_000_000, r(&khana::tts::PROFILE[3]) / 1_000_000_000, r(&khana::tts::PROFILE[5]), r(&khana::tts::PROFILE[4]), khana::tts::REASONS.iter().map(r).collect::<Vec<_>>());
}

fn hear(path: &str) {
    let (a, sr) = khana::audio::read_wav(std::path::Path::new(path)).unwrap();
    let pcm = if sr == 24000 { khana::audio::resample_poly(&a, 2, 3) } else { a };
    println!("{}", khana::asr::transcribe16(&khana::audio::to_pcm16(&pcm), None));
    // KHANA_WHISPER=1: also what the dictation recognizer hears
    if std::env::var_os("KHANA_WHISPER").is_some() {
        khana::stt::start(pcm, "fa").unwrap();
        let st = loop {
            std::thread::sleep(std::time::Duration::from_millis(200));
            let st = khana::stt::status();
            if st.state == "done" || st.state == "error" { break st; }
        };
        println!("{}{}", st.text, st.error);
    }
}

fn export_test(path: &str, first: &str, last: &str, out: &str) {
    let app = khana::app::App::new(khana::engines::engines());
    let web = std::path::PathBuf::from(".").join("web");
    let tok = app.token.clone();
    app.handle("GET", "/api/init", "", Some(&tok), &[], &web);
    let name = std::path::Path::new(path).file_name().unwrap().to_string_lossy().into_owned();
    // A PDF reaches the core as pdf.js page items (see the «layout» files); a .json path is such a file
    let r = if path.ends_with(".json") {
        let stem = name.trim_end_matches(".json");
        app.handle("POST", "/api/open_layout", &format!("name={stem}.pdf"), Some(&tok), &std::fs::read(path).unwrap(), &web)
    } else {
        app.handle("POST", "/api/open", &format!("name={name}"), Some(&tok), &std::fs::read(path).unwrap(), &web)
    };
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    eprintln!("open {} {}", r.status, v.to_string().chars().take(300).collect::<String>());
    let id = v["id"].as_str().unwrap_or("").to_string();
    // KHANA_PICTURES=DIR: scanned pages drawn grey (DIR/N.gray: width, height as u32 LE, then the pixels), given to the
    // core for text recognition as the app's pdf.js gives them
    if let Ok(dir) = std::env::var("KHANA_PICTURES") {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            let Some(n) = p.file_name().and_then(|f| f.to_str()).and_then(|f| f.strip_suffix(".gray")).and_then(|n| n.parse::<usize>().ok()) else { continue };
            let r = app.handle("POST", "/api/page_picture", &format!("doc={id}&n={n}"), Some(&tok), &std::fs::read(&p).unwrap(), &web);
            eprintln!("picture {n} {}", r.status);
        }
    }
    // KHANA_VOICE picks another voice, to compare voices on the same text; KHANA_VOICES=a,b reads in turns
    // (the export's multi-voice choice); KHANA_CAST=1 gives the characters of a story their own voices; KHANA_FORMAT=wav writes a WAV file
    let voice = std::env::var("KHANA_VOICE").unwrap_or_else(|_| "seda14".into());
    let voices: Vec<String> = std::env::var("KHANA_VOICES").map(|v| v.split(',').map(str::to_string).collect()).unwrap_or_default();
    let format = std::env::var("KHANA_FORMAT").unwrap_or_else(|_| "mp3".into());
    let body = serde_json::json!({"doc": id, "first": first.parse::<f64>().unwrap(), "last": last.parse::<f64>().unwrap(),
        "voice": voices.first().cloned().unwrap_or(voice), "voices": voices, "cast": std::env::var("KHANA_CAST").is_ok(), "speed": 1.0, "format": format}).to_string();
    let r = app.handle("POST", "/api/mp3", "", Some(&tok), body.as_bytes(), &web);
    let j: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    let jid = j["id"].as_str().unwrap_or("").to_string();
    eprintln!("job {} {j}", r.status);
    if jid.is_empty() { std::process::exit(1); }
    let t0 = std::time::Instant::now();
    loop {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let r = app.handle("GET", "/api/job", &format!("id={jid}"), Some(&tok), &[], &web);
        let i: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        let st = i["status"].as_str().unwrap_or("").to_string();
        eprintln!("{:>5.0}s {st} {:.0}% audio {}s", t0.elapsed().as_secs_f64(), i["progress"].as_f64().unwrap_or(0.0) * 100.0, i["seconds"]);
        if st == "done" {
            eprintln!("final {i}");
            // The app moves the finished file into its save folder
            let saved = khana::app::save_dir().join(i["saved"].as_str().unwrap_or(""));
            std::fs::rename(&saved, out).or_else(|_| std::fs::copy(&saved, out).map(|_| ())).unwrap();
            println!("wrote {out} ({}s of audio) in {:.1}s", i["seconds"], t0.elapsed().as_secs_f64());
            return;
        }
        if st == "error" || st == "cancelled" { eprintln!("{i}"); std::process::exit(1); }
    }
}

fn api_test(path: &str) {
    let app = khana::app::App::new(khana::engines::engines());
    let web = std::path::PathBuf::from(".").join("web");
    let tok = app.token.clone();
    let r = app.handle("GET", "/api/init", "", Some(&tok), &[], &web);
    println!("init {} {}", r.status, String::from_utf8_lossy(&r.body).chars().take(300).collect::<String>());
    let name = std::path::Path::new(path).file_name().unwrap().to_string_lossy().into_owned();
    let data = std::fs::read(path).unwrap();
    let r = app.handle("POST", "/api/open", &format!("name={name}"), Some(&tok), &data, &web);
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    println!("open {} {v}", r.status);
    let id = v["id"].as_str().unwrap_or("");
    let r = app.handle("GET", "/api/page", &format!("doc={id}&n=1&rev=false&yeh=true&tr=false"), Some(&tok), &[], &web);
    let p: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    println!("page {} {}", r.status, p.to_string().chars().take(300).collect::<String>());
    let r = app.handle("GET", "/api/render", &format!("doc={id}&n=1&w=800"), Some(&tok), &[], &web);
    println!("render {} {} bytes {}", r.status, r.body.len(), r.ctype);
    let text = p["paragraphs"][0].as_str().unwrap_or("سلام");
    let body = serde_json::json!({"text": text.chars().take(120).collect::<String>(), "voice": "seda14", "speed": 1.0}).to_string();
    let t0 = std::time::Instant::now();
    let r = app.handle("POST", "/api/tts", "", Some(&tok), body.as_bytes(), &web);
    println!("tts {} {} bytes in {:.1} s", r.status, r.body.len(), t0.elapsed().as_secs_f64());
    let r = app.handle("GET", "/api/init", "", Some("wrong"), &[], &web);
    println!("bad token -> {}", r.status);
}


fn vowel_probe(refs: &str, tests: &str, words: &[String]) {
    let models = khana::vocab::models_dir();
    let eng = khana::tts::Engine::new(&models.join("parsigo/model")).unwrap();
    let wav = |v: &str| models.join("parsigo/voices").join(v);
    let say = |word: &str, ph: &str, voice: &str| -> Vec<f32> {
        eng.g2p.set_lexicon(&[(word.to_string(), ph.to_string())]);
        let a = eng.synthesize_text(word, voice, &wav(voice), 2, true, &|| false).unwrap();
        khana::audio::resample_poly(&a, 2, 3)
    };
    let (mut right, mut all) = (0, 0);
    for w in words {
        let ph: String = eng.plan_text(w).into_iter().flat_map(|(_, p)| p.into_iter().map(|x| x.0)).collect::<Vec<_>>().join("");
        let vs = khana::vowels::variants(&ph);
        let r: Vec<Vec<Vec<f32>>> = refs.split(',').map(|rv| vs.iter().map(|v| say(w, v, rv)).collect()).collect();
        for tv in tests.split(',') {
            let mut line = format!("{w} {tv}:");
            for (k, v) in vs.iter().enumerate() {
                let a = say(w, v, tv);
                let (best, d) = khana::vowels::nearest(&a, &r);
                all += 1;
                if best == k { right += 1; }
                let mut s = d.clone(); s.sort_by(|a, b| a.partial_cmp(b).unwrap());
                line += &format!(" {v}->{}{}({:.2})", vs[best], if best == k { "" } else { "✗" }, s.get(1).unwrap_or(&0.0) - s[0]);
            }
            println!("{line}");
        }
    }
    println!("right {right} of {all}");
}

fn vowel_loo(nrefs: usize, words: &[String]) {
    let models = khana::vocab::models_dir();
    let eng = khana::tts::Engine::new(&models.join("parsigo/model")).unwrap();
    let mut voices: Vec<String> = std::fs::read_dir(models.join("parsigo/voices")).unwrap().flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".wav")).collect();
    voices.sort();
    for w in words {
        let ph: String = eng.plan_text(w).into_iter().flat_map(|(_, p)| p.into_iter().map(|x| x.0)).collect::<Vec<_>>().join("");
        let vs = khana::vowels::variants(&ph);
        // (takes are kept in KHANA_VOWEL_CACHE, so other settings can be tried without making them again)
        let cache = std::env::var("KHANA_VOWEL_CACHE").ok().map(std::path::PathBuf::from);
        let takes: Vec<Vec<Vec<f32>>> = voices.iter().map(|v| vs.iter().map(|p| {
            let file = cache.as_ref().map(|c| c.join(format!("{w}_{p}_{v}")));
            if let Some(f) = file.as_ref().filter(|f| f.is_file()) {
                return khana::audio::read_wav(f).unwrap().0;
            }
            eng.g2p.set_lexicon(&[(w.to_string(), p.to_string())]);
            let a = match eng.synthesize_text(w, v, &models.join("parsigo/voices").join(v), 2, true, &|| false) {
                Ok(a) => khana::audio::resample_poly(&a, 2, 3),
                Err(e) => { eprintln!("{w} {p} {v}: {e}"); vec![0.0; 1600] }
            };
            if let Some(f) = file { std::fs::write(f, khana::audio::wav_bytes(&a, 16000)).unwrap(); }
            a
        }).collect()).collect();
        for nrefs in std::env::var("KHANA_VOWEL_REFS").ok().map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or(vec![nrefs]) {
        for (t, tv) in voices.iter().enumerate() {
            // robert (voice 10) always among the references, then the others in order
            let mut refs: Vec<usize> = (0..voices.len()).filter(|&i| i != t).collect();
            refs.sort_by_key(|&i| if voices[i] == "donated_robert.wav" { 0 } else { 1 });
            let r: Vec<Vec<Vec<f32>>> = refs.iter().take(nrefs).map(|&i| takes[i].clone()).collect();
            for (k, said) in vs.iter().enumerate() {
                let (best, d) = khana::vowels::nearest(&takes[t][k], &r);
                let mut s = d.clone(); s.sort_by(|a, b| a.partial_cmp(b).unwrap());
                println!("{w}\t{tv}\t{said}\t{}\t{:.3}\t{nrefs}", vs[best], (s[1] - s[0]) / s[0].max(1e-3));
            }
        }
        }
    }
}

fn pair_test(file: &str) {
    let models = khana::vocab::models_dir();
    let eng = khana::tts::Engine::new(&models.join("parsigo/model")).unwrap();
    let mut voices: Vec<String> = std::fs::read_dir(models.join("parsigo/voices")).unwrap().flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".wav")).collect();
    voices.sort();
    let bare = |w: &str| -> String { w.chars().filter(|c| !('\u{064b}'..='\u{0652}').contains(c)).collect() };
    for line in std::fs::read_to_string(file).unwrap().lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        // (a word may carry how it is said: «سیر=sir»)
        let pair: Vec<(&str, Option<&str>)> = line.split_whitespace().map(|t| match t.split_once('=') { Some((w, sp)) => (w, Some(sp)), None => (t, None) }).collect();
        let grammar: Vec<String> = pair.iter().map(|(w, _)| bare(w)).chain(["[unk]".to_string()]).collect();
        for &(w, sp) in &pair {
            eng.g2p.set_lexicon(&sp.map(|sp| vec![(w.to_string(), sp.to_string())]).unwrap_or_default());
            if std::env::var("PAIR_PLAN_ONLY").is_ok() {
                let plan: String = eng.plan_text(w).into_iter().flat_map(|(_, p)| p.into_iter().map(|x| x.0)).collect::<Vec<_>>().join("");
                println!("{w}\t{plan}");
                continue;
            }
            let plan: String = eng.plan_text(w).into_iter().flat_map(|(_, p)| p.into_iter().map(|x| x.0)).collect::<Vec<_>>().join("");
            let (mut ok, mut heard) = (0, Vec::new());
            for v in &voices {
                let a = eng.synthesize_text(w, v, &models.join("parsigo/voices").join(v), 2, true, &|| false).unwrap_or_default();
                let a = khana::audio::resample_poly(&a, 2, 3);
                let pcm = khana::audio::to_pcm16(&a);
                let t = khana::asr::transcribe16(&pcm, Some(&grammar));
                let t = t.replace("[unk]", " ").split_whitespace().collect::<Vec<_>>().join(" ");
                if t == bare(w) { ok += 1 } else { heard.push(format!("{}:{}", &v[..v.len().min(12)], if t.is_empty() { "-".into() } else { t })) }
            }
            let free = {
                let v = voices.iter().find(|v| v.contains("robert")).unwrap_or(&voices[0]);
                let a = eng.synthesize_text(w, v, &models.join("parsigo/voices").join(v), 2, true, &|| false).unwrap_or_default();
                khana::asr::transcribe16(&khana::audio::to_pcm16(&khana::audio::resample_poly(&a, 2, 3)), None)
            };
            println!("{w}\t{plan}\t{ok}/{}\tfree={free}\t{}", voices.len(), heard.join(" "));
        }
    }
}

fn serve(port: u16) {
    use std::io::{BufRead, BufReader, Read, Write};
    let app = std::sync::Arc::new(khana::app::App::new(khana::engines::engines()));
    let web = std::path::PathBuf::from(".").join("web");
    // (the Mac app's own way to pdf.js, a web view of its own that asks for its jobs: src/mac_main.rs)
    let bridge = std::sync::Arc::new(khana::pdfview::Bridge::default());
    let l = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
    eprintln!("serving on http://127.0.0.1:{port}/");
    for c in l.incoming().flatten() {
        let (app, web, bridge) = (app.clone(), web.clone(), bridge.clone());
        std::thread::spawn(move || {
            let mut r = BufReader::new(c.try_clone().unwrap());
            let mut line = String::new();
            if r.read_line(&mut line).is_err() { return; }
            let mut parts = line.split_whitespace();
            let (method, target) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("/").to_string());
            let (mut len, mut token) = (0usize, None::<String>);
            loop {
                let mut h = String::new();
                if r.read_line(&mut h).is_err() || h.trim().is_empty() { break; }
                if let Some((k, v)) = h.split_once(':') {
                    let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_string());
                    if k == "content-length" { len = v.parse().unwrap_or(0); }
                    if k == "x-khana-token" { token = Some(v); }
                }
            }
            let mut body = vec![0u8; len];
            if r.read_exact(&mut body).is_err() { return; }
            let (path, qs) = target.split_once('?').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((target.clone(), String::new()));
            let path = if path == "/" { "/index.html".to_string() } else { path };
            // (/__test/NAME: a file from KHANA_TEST_DIR, for the page to open as if chosen)
            let rep = match path.strip_prefix("/__test/").filter(|n| !n.contains('/') && !n.contains("..")) {
                Some(n) => match std::env::var("KHANA_TEST_DIR").ok().and_then(|d| std::fs::read(std::path::Path::new(&d).join(n)).ok()) {
                    Some(b) => khana::app::Reply { status: 200, ctype: "application/octet-stream", body: b, headers: Vec::new() },
                    None => khana::app::Reply { status: 404, ctype: "text/plain", body: Vec::new(), headers: Vec::new() },
                },
                None if path.starts_with("/view/") || path == "/api/pdfview" && khana::app::token_ok(token.as_deref(), &app.token) && !app.locked() => {
                    let q = khana::app::query(&qs);
                    let (status, ctype, headers, body) = if path == "/api/pdfview" { bridge.call(&q, &body) } else { bridge.view(&method, &path, &q, &body) };
                    khana::app::Reply { status, ctype, body, headers }
                }
                None => app.handle(&method, &path, &qs, token.as_deref(), &body, &web),
            };
            if method == "POST" && rep.status == 200 && matches!(path.as_str(), "/api/close" | "/api/forget") { bridge.reset(); }
            let mut c = c;
            let mut head = format!("HTTP/1.1 {} X\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n", rep.status, rep.ctype, rep.body.len());
            for (k, v) in &rep.headers { head += &format!("{k}: {v}\r\n"); }
            head += "\r\n";
            let _ = c.write_all(head.as_bytes());
            let _ = c.write_all(&rep.body);
        });
    }
}

//! What the app does with a file: it opens it, reads its first pages and prepares them for the voice.

use khana::doc::{open_document, open_document_layout, open_typed, Document, Engines, Opts};
use khana::text::LayoutItem;
use std::path::Path;
use std::sync::Arc;

fn speak(p: &str) {
    let t = khana::tts::speech_clean(&khana::tts::speech_poetry(&khana::tts::speech_skip_noise(p)));
    for s in khana::planner::split_sentences(&t) {
        let _ = khana::normfa::normalize(&s);
        let _ = khana::normfa::normalize_for_model(&s);
    }
}

fn read(d: &Arc<Document>) {
    let o = Opts { translate: false, ..Opts::default() };
    let _ = (d.title(), d.spoken_title(o), d.lang(), d.has_text());
    let last = (d.n_pages > 4).then_some(d.n_pages);
    for n in (1..=d.n_pages.min(4)).chain(last) {
        for p in d.page_text(n, o).iter().take(30) {
            speak(p);
        }
        d.page_text(n, Opts { reversed: true, ..o });
        d.page_boxes(n);
    }
    if d.n_pages <= 40 {
        khana::chapters::from_contents(d.n_pages, &|n| d.page_text_base(n, o));
    }
}

type LayoutPages = Vec<(Vec<LayoutItem>, f64, f64, bool)>;

fn layout_of(data: &[u8]) -> Option<LayoutPages> {
    // (as the app takes it from the page: src/app.rs, open_layout_post)
    let v: serde_json::Value = serde_json::from_slice(data).ok()?;
    let num = |x: Option<&serde_json::Value>| x.and_then(|v| v.as_f64()).filter(|f| f.is_finite() && f.abs() < 1e6).unwrap_or(0.0);
    let pages = v.get("pages")?.as_array()?;
    if pages.is_empty() || pages.len() > 20_000 {
        return None;
    }
    Some(pages.iter().map(|p| {
        let items = p.get("items").and_then(|i| i.as_array()).map(|a| a.as_slice()).unwrap_or(&[]);
        let items = items.iter().take(200_000).filter_map(|it| {
            let a = it.as_array()?;
            let s: String = a.first()?.as_str()?.chars().take(10_000).collect();
            Some(LayoutItem { s, x0: num(a.get(1)), top: num(a.get(2)), x1: num(a.get(3)), bot: num(a.get(4)), size: num(a.get(5)).max(0.1), rtl: num(a.get(6)) != 0.0 })
        }).collect();
        (items, num(p.get("w")).max(1.0), num(p.get("h")).max(1.0), p.get("images").and_then(|b| b.as_bool()).unwrap_or(false))
    }).collect())
}

/// One file through the engine, as the app would take it
pub fn run(name: &str, data: &[u8], engines: &[Arc<Engines>; 2], tmp: &Path) {
    // (with text recognition and without: which one hangs on the file, so a case stays the same case)
    let engines = &engines[data.len() % 2];
    match name.rsplit('.').next().unwrap_or("") {
        "json" if name.starts_with("layout") => {
            let Some(pages) = layout_of(data) else { return };
            let d = open_document_layout("book.pdf", pages, engines.clone());
            for n in 1..=d.n_pages.min(8) {
                if d.needs_picture(n) {
                    d.give_picture(n, vec![255; 64 * 64], 64, 64);
                }
            }
            read(&d);
        }
        "json" => {
            let p = tmp.join("edits.json");
            if std::fs::write(&p, data).is_ok() {
                let mut e = khana::edits::Edits::load(&p);
                let page = vec![super::FIRST.to_string(), super::SECOND.to_string()];
                e.apply(page.clone());
                e.edit_paragraph(&page, super::FIRST, super::THIRD);
                e.set_word("کتاب", "دفتر");
            }
        }
        "wav" => {
            let p = tmp.join("sound.wav");
            if std::fs::write(&p, data).is_ok()
                && let Ok((a, rate)) = khana::audio::read_wav(&p) {
                let rate = rate as usize;
                khana::audio::voice_quality(&a, rate);
                khana::audio::is_digital_noise(&a, rate);
                khana::audio::normalize_loudness(a, rate, 0.1);
            }
        }
        "typed" => {
            let t = String::from_utf8_lossy(data);
            read(&open_typed("نوشته", &t, khana::phon::looks_like_finglish(&t), engines.clone()));
            for w in t.split_whitespace().take(40) {
                khana::phon::finglish_word_to_phonemes(w);
                khana::phon::pronounce_word(w);
                khana::phon::apply_user_marks(w, "ketAb");
                khana::lexicon::readable_pronunciation(w);
                khana::lexicon::lookup_phonemes(w);
            }
        }
        _ => {
            if let Ok(d) = open_document(name, data, engines.clone()) {
                read(&d);
            }
        }
    }
}

/// Without text recognition, and with one that always reads the same two lines
pub fn engines() -> [Arc<Engines>; 2] {
    let ocr = |_: &[u8], _: usize, _: usize, _: &mut khana::ocr::Trace| vec![super::FIRST.to_string(), super::SECOND.to_string()];
    [Arc::new(Engines { ocr: None, translate: None }), Arc::new(Engines { ocr: Some(Box::new(ocr)), translate: None })]
}

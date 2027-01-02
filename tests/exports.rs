//! End-to-end verification of every export format and app tool (MP3, WAV, M4A, EPUB,
//! translated PDF, pronunciation lexicon export, notes Markdown export, and encrypted
//! backup roundtrip) inside an isolated temporary HOME directory.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn post_json(app: &khana::app::App, tok: &str, web: &Path, path: &str, qs: &str, body: &Value) -> (u16, Value) {
    let raw = serde_json::to_vec(body).unwrap();
    let r = app.handle("POST", path, qs, Some(tok), &raw, web);
    let v = serde_json::from_slice(&r.body).unwrap_or_else(|_| json!({"raw": String::from_utf8_lossy(&r.body)}));
    (r.status, v)
}

fn wait_job(app: &khana::app::App, tok: &str, web: &Path, id: &str, timeout: Duration) -> Value {
    let t0 = Instant::now();
    loop {
        let r = app.handle("GET", "/api/job", &format!("id={id}"), Some(tok), &[], web);
        assert_eq!(r.status, 200, "job poll failed: {}", String::from_utf8_lossy(&r.body));
        let v: Value = serde_json::from_slice(&r.body).unwrap();
        let st = v["status"].as_str().unwrap_or("");
        if matches!(st, "done" | "error" | "cancelled") {
            return v;
        }
        assert!(t0.elapsed() < timeout, "job {id} timed out in state {v}");
        std::thread::sleep(Duration::from_millis(120));
    }
}

fn encode_base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { T[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[(n & 63) as usize] as char } else { '=' });
    }
    out
}

#[test]
fn all_export_paths_and_tools_work_end_to_end() {
    let home = std::env::temp_dir().join(format!("khana-exports-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("Downloads")).unwrap();
    let models = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("models");
    let web = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("web");
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("USERPROFILE", &home);
        std::env::set_var("LOCALAPPDATA", &home);
        std::env::set_var("KHANA_DATA_DIR", home.join("data"));
        std::env::set_var("KHANA_LIBRARY_DIR", home.join("Downloads"));
        std::env::set_var("KHANA_NO_REVEAL", "1");
        if models.is_dir() {
            std::env::set_var("KHANA_MODELS", &models);
        }
    }
    assert!(khana::app::data_dir().starts_with(&home));
    assert!(khana::app::save_dir().starts_with(&home));

    let app = khana::app::App::new(khana::engines::engines());
    let tok = app.token.clone();

    // 1. /api/init: check version and installed voice roster (including 5th voice seda5 when models exist)
    let r = app.handle("GET", "/api/init", "", Some(&tok), &[], &web);
    assert_eq!(r.status, 200);
    let init: Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(init["version"].as_str(), Some(khana::app::APP_VERSION));
    let voices: Vec<&str> = init["voices"].as_array().unwrap().iter().filter_map(|v| v["id"].as_str()).collect();
    let has_tts = !voices.is_empty() && khana::vocab::models_dir().join("parsigo/model/onnx/flow_lm_step.onnx").is_file();
    if has_tts {
        assert!(voices.contains(&"seda14") && voices.contains(&"seda5"), "expected seda14 and seda5 in {voices:?}");
    }

    // 2. Open a Persian dialogue text
    let sample = "«سلام!» ماهی سیاه کوچولو گفت.\n\n«به کجا می‌روی؟» مادرش پرسید.\n\nاو گفت: «می‌خواهم دنیا را ببینم.»";
    let r = app.handle("POST", "/api/open", "name=export-test.txt", Some(&tok), sample.as_bytes(), &web);
    let opened: Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(r.status, 200, "open failed: {opened}");
    let doc_id = opened["id"].as_str().unwrap().to_string();

    // 3. EPUB export
    let (st, epub_job) = post_json(&app, &tok, &web, "/api/epub", "", &json!({
        "doc": doc_id, "first": 1, "last": 1
    }));
    assert_eq!(st, 200, "epub start failed: {epub_job}");
    let epub_res = wait_job(&app, &tok, &web, epub_job["id"].as_str().unwrap(), Duration::from_secs(30));
    assert_eq!(epub_res["status"].as_str(), Some("done"), "epub job failed: {epub_res}");
    let epub_path = khana::app::save_dir().join(epub_res["saved"].as_str().unwrap());
    let epub_bytes = std::fs::read(&epub_path).unwrap();
    assert!(epub_bytes.starts_with(b"PK\x03\x04"), "invalid EPUB ZIP header");
    assert!(epub_bytes.windows(20).any(|w| w == b"application/epub+zip"), "EPUB missing mimetype");
    eprintln!("EXPORT_OK epub={} bytes", epub_bytes.len());

    // 4. Audio exports (when TTS model is installed)
    if has_tts {
        // 4a. MP3 with 5th voice (seda5) + cast + 96 kbps
        #[cfg(not(windows))]
        {
            let (st, job) = post_json(&app, &tok, &web, "/api/mp3", "", &json!({
                "doc": doc_id, "first": 1, "last": 1,
                "voice": "seda5", "speed": 1.25, "bitrate": 96,
                "format": "mp3", "cast": true
            }));
            assert_eq!(st, 200, "mp3 start failed: {job}");
            let res = wait_job(&app, &tok, &web, job["id"].as_str().unwrap(), Duration::from_secs(120));
            assert_eq!(res["status"].as_str(), Some("done"), "mp3 job failed: {res}");
            assert!(res["seconds"].as_f64().unwrap_or(0.0) > 0.5, "mp3 duration too short: {res}");
            let p = khana::app::save_dir().join(res["saved"].as_str().unwrap());
            let b = std::fs::read(&p).unwrap();
            assert!(b.len() > 2048, "mp3 too small: {} bytes", b.len());
            assert!(b.starts_with(b"ID3") || (b[0] == 0xFF && (b[1] & 0xE0) == 0xE0), "invalid MP3 header");
            eprintln!("EXPORT_OK mp3={} bytes ({:.1}s, voice=seda5, cast=true)", b.len(), res["seconds"].as_f64().unwrap_or(0.0));
        }

        // 4b. WAV with multi-voice rotation (seda14 + seda5) + 2.25x speed
        {
            let (st, job) = post_json(&app, &tok, &web, "/api/mp3", "", &json!({
                "doc": doc_id, "first": 1, "last": 1,
                "voice": "seda14", "voices": ["seda14", "seda5"],
                "speed": 2.25, "format": "wav", "cast": false
            }));
            assert_eq!(st, 200, "wav start failed: {job}");
            let res = wait_job(&app, &tok, &web, job["id"].as_str().unwrap(), Duration::from_secs(120));
            assert_eq!(res["status"].as_str(), Some("done"), "wav job failed: {res}");
            let p = khana::app::save_dir().join(res["saved"].as_str().unwrap());
            let b = std::fs::read(&p).unwrap();
            assert!(b.len() > 4096 && b.starts_with(b"RIFF") && &b[8..12] == b"WAVE", "invalid WAV output");
            eprintln!("EXPORT_OK wav={} bytes (multi-voice seda14+seda5, speed=2.25)", b.len());
        }

        // 4c. M4A on macOS
        #[cfg(target_os = "macos")]
        {
            let (st, job) = post_json(&app, &tok, &web, "/api/mp3", "", &json!({
                "doc": doc_id, "first": 1, "last": 1,
                "voice": "seda5", "speed": 1.0, "format": "m4a"
            }));
            assert_eq!(st, 200, "m4a start failed: {job}");
            let res = wait_job(&app, &tok, &web, job["id"].as_str().unwrap(), Duration::from_secs(120));
            assert_eq!(res["status"].as_str(), Some("done"), "m4a job failed: {res}");
            let p = khana::app::save_dir().join(res["saved"].as_str().unwrap());
            let b = std::fs::read(&p).unwrap();
            assert!(b.len() > 2048 && b.get(4..8) == Some(b"ftyp"), "invalid M4A header");
            eprintln!("EXPORT_OK m4a={} bytes (voice=seda5)", b.len());
        }
    }

    // 5. Lexicon save + key normalization + lookup + export
    let (st, saved_s) = post_json(&app, &tok, &web, "/api/settings", "", &json!({
        "lexicon": { "دهی": "دِهی", "كتاب": "ketab" }
    }));
    assert_eq!(st, 200);
    // Arabic ك/ي key must be normalized to Persian ک/ی so duplicates never hide saved fixes.
    assert_eq!(saved_s["lexicon"]["کتاب"].as_str(), Some("ketab"));
    let r_lu = app.handle("GET", "/api/lookup", "word=%DA%A9%D9%90%D8%AA%D8%A7%D8%A8", Some(&tok), &[], &web);
    assert_eq!(r_lu.status, 200);
    let lu_v: Value = serde_json::from_slice(&r_lu.body).unwrap();
    assert!(lu_v["inDict"].as_bool().unwrap_or(false), "lookup should match word with harekat: {lu_v}");
    let (st, _) = post_json(&app, &tok, &web, "/api/lexicon_export", "", &json!({}));
    assert_eq!(st, 200);
    let lex_file = khana::app::save_dir().join("khana-lexicon.json");
    let lex_json: Value = serde_json::from_slice(&std::fs::read(&lex_file).unwrap()).unwrap();
    assert_eq!(lex_json["lexicon"]["دهی"].as_str(), Some("دِهی"));

    // 6. Bookmarks / Notes Markdown export
    let (st, mr) = post_json(&app, &tok, &web, "/api/marks_export", "", &json!({
        "name": "آزمون-صادرات.txt",
        "text": "# یادداشت‌ها\n\n- صفحه ۱: ماهی سیاه کوچولو\n"
    }));
    assert_eq!(st, 200, "marks_export failed: {mr}");
    let md_path = khana::app::save_dir().join(mr["file"].as_str().unwrap());
    let md_text = std::fs::read_to_string(&md_path).unwrap();
    assert!(md_text.contains("ماهی سیاه کوچولو"));

    // 7. Encrypted backup export + wrong password rejection + valid restore
    let pw = "Export-Test-Pass-2027!";
    let (st, br) = post_json(&app, &tok, &web, "/api/backup_export", "", &json!({ "password": pw }));
    assert_eq!(st, 200, "backup_export failed: {br}");
    let bak_path = khana::app::save_dir().join("khana-backup.khana-backup");
    let bak_bytes = std::fs::read(&bak_path).unwrap();
    assert!(bak_bytes.len() > 64);
    assert!(!bak_bytes.windows("دِهی".len()).any(|w| w == "دِهی".as_bytes()), "backup must not store plaintext");

    let b64 = encode_base64(&bak_bytes);
    let (st_bad, _) = post_json(&app, &tok, &web, "/api/backup_import", "", &json!({
        "password": "Wrong-Password-999!",
        "dataBase64": b64
    }));
    assert_ne!(st_bad, 200, "wrong backup password must fail");

    // Clear lexicon, then restore from encrypted backup
    let (st, _) = post_json(&app, &tok, &web, "/api/settings", "", &json!({ "lexicon": {} }));
    assert_eq!(st, 200);
    let (st_ok, restored) = post_json(&app, &tok, &web, "/api/backup_import", "", &json!({
        "password": pw,
        "dataBase64": b64
    }));
    assert_eq!(st_ok, 200, "backup_import failed: {restored}");
    assert_eq!(restored["settings"]["lexicon"]["دهی"].as_str(), Some("دِهی"));

    // 8. Streaming translation (/api/page?tr=true&partial=1) & Translated PDF export
    #[cfg(not(windows))]
    if khana::translate::ready() {
        let en_text = "The little black fish swam down the bright river toward the wide sea.";
        let r = app.handle("POST", "/api/open", "name=sample-en.txt", Some(&tok), en_text.as_bytes(), &web);
        let en_doc: Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!(r.status, 200, "open english typed failed: {en_doc}");
        let en_id = en_doc["id"].as_str().unwrap().to_string();

        // Verify streaming translation completes without deadlocking!
        let t0 = Instant::now();
        let mut stream_done = false;
        let mut translated_para = String::new();
        while t0.elapsed() < Duration::from_secs(60) {
            let rp = app.handle("GET", "/api/page", &format!("doc={en_id}&n=1&rev=false&yeh=true&tr=true&partial=1"), Some(&tok), &[], &web);
            assert_eq!(rp.status, 200);
            let pv: Value = serde_json::from_slice(&rp.body).unwrap();
            if pv["done"].as_bool() == Some(true) {
                stream_done = true;
                translated_para = pv["paragraphs"][0].as_str().unwrap_or("").to_string();
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        assert!(stream_done, "streaming translation timed out / deadlocked!");
        assert!(translated_para.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)), "expected Persian translation, got: {translated_para}");
        eprintln!("STREAM_TRANSLATE_OK: {translated_para}");

        let (st, pdf_job) = post_json(&app, &tok, &web, "/api/pdf", "", &json!({
            "doc": en_id, "first": 1, "last": 1
        }));
        assert_eq!(st, 200, "pdf start failed: {pdf_job}");
        let pdf_res = wait_job(&app, &tok, &web, pdf_job["id"].as_str().unwrap(), Duration::from_secs(120));
        assert_eq!(pdf_res["status"].as_str(), Some("done"), "pdf job failed: {pdf_res}");
        let pdf_path = khana::app::save_dir().join(pdf_res["saved"].as_str().unwrap());
        let pdf_bytes = std::fs::read(&pdf_path).unwrap();
        assert!(pdf_bytes.len() > 1024 && pdf_bytes.starts_with(b"%PDF-"), "invalid PDF header");
        eprintln!("EXPORT_OK translated_pdf={} bytes", pdf_bytes.len());
    }

    app.shutdown();
    let _ = std::fs::remove_dir_all(&home);
}

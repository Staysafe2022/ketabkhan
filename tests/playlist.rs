//! «فهرست شنیدن», the books read one after another: the list and the copies of the reader's own files stay on the device as the recent
//! books do. Encrypted under the lock, gone when the lock is switched or everything is forgotten, and neither list in the other's way.
use khana::{app::App, doc::Engines, lock::now, vault};
use serde_json::{json, Value};
use std::path::Path;

const PW: &str = "test-only-123";

#[test]
fn the_listening_list_is_kept_as_the_recent_books_are() {
    let home = std::env::temp_dir().join(format!("playlist-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    // (in this folder, not in the reader's own)
    unsafe { for k in ["HOME", "LOCALAPPDATA", "USERPROFILE", "KHANA_LIBRARY_DIR"] { std::env::set_var(k, &home); } }
    let data = khana::app::data_dir();
    assert!(data.starts_with(&home), "the test would touch the reader's own data: {data:?}");

    let app = App::new(Engines { ocr: None, translate: None });
    let ask = |method: &str, path: &str, query: &str, body: &[u8]| {
        let r = app.handle(method, path, query, Some(&app.token), body, Path::new("."));
        (r.status, r.body)
    };
    let list = || serde_json::from_slice::<Value>(&ask("GET", "/api/init", "", b"").1).unwrap()["settings"]["playlist"].clone();
    let save = |v: Value| assert_eq!(ask("POST", "/api/settings", "", json!({ "playlist": v }).to_string().as_bytes()).0, 200);
    let keys = |of: &str| serde_json::from_slice::<Value>(&ask("GET", "/api/recent", of, b"").1).unwrap()["keys"].clone();

    // the order is the reader's; nothing in it at first
    assert_eq!(list(), json!([]));
    let mine = json!([{"k": "samad-14.pdf"}, {"k": "b1abc", "n": "کتاب من.pdf", "p": 12, "h": true}, {"k": "friend-01.pdf"}]);
    save(mine.clone());
    assert_eq!(list(), mine);
    // what is no list of books is not taken, and the list stays
    for bad in [json!({}), json!("x"), json!([1]), json!([{"n": "x"}]), json!([{"k": "../b.pdf"}]), json!([{"k": "B1"}]), json!([{"k": "b1", "n": "a\nb"}]),
        json!([{"k": "b1", "n": "x".repeat(201)}]), json!([{"k": "b1", "more": "x".repeat(2000)}]), json!((0..101).map(|n| json!({"k": format!("b{n}")})).collect::<Vec<_>>())] {
        save(bad.clone());
        assert_eq!(list(), mine, "{bad}");
    }
    save(json!((0..100).map(|n| json!({"k": format!("b{n}"), "n": "نام بلند کتاب ".repeat(14)})).collect::<Vec<_>>()));
    assert_eq!(list().as_array().unwrap().len(), 100, "a long list with long names");
    save(mine.clone());

    // the copies: each list has its own, and clears away only its own
    let book = "متن کتاب من".as_bytes();
    assert_eq!(ask("POST", "/api/recent_book", "of=playlist&key=b1abc", book).0, 200);
    assert_eq!(ask("POST", "/api/recent_book", "key=b2", b"another").0, 200);
    assert_eq!((keys("of=playlist"), keys("")), (json!(["b1abc"]), json!(["b2"])));
    assert_eq!(ask("GET", "/api/recent_book", "of=playlist&key=b1abc", b""), (200, book.to_vec()));
    assert_eq!(ask("GET", "/api/recent_book", "key=b1abc", b"").0, 404);
    assert_eq!(ask("POST", "/api/recent_keep", "", br#"{"keep":[]}"#).0, 200);
    assert_eq!((keys("of=playlist"), keys("")), (json!(["b1abc"]), json!([])));
    assert_eq!(ask("POST", "/api/recent_book", "of=playlist&key=b3", b"a third").0, 200);
    assert_eq!(ask("POST", "/api/recent_keep", "of=playlist", br#"{"keep":["b1abc"]}"#).0, 200);
    assert_eq!(keys("of=playlist"), json!(["b1abc"]));
    assert_ne!(ask("POST", "/api/recent_book", "of=playlist&key=../b1", b"x").0, 200);

    // the lock: a copy written before it is not carried over, one written under it cannot be read on the disk; the list stays
    let file = data.join("playlist").join("b1abc");
    assert!(file.is_file());
    app.lock.set_password(PW, None, now()).unwrap();
    assert!(!file.exists(), "a readable copy is left under the lock");
    assert_eq!(list(), mine);
    assert_eq!(ask("POST", "/api/recent_book", "of=playlist&key=b1abc", book).0, 200);
    assert!(vault::is_encrypted(&std::fs::read(&file).unwrap()) && vault::is_encrypted(&std::fs::read(data.join("settings.json")).unwrap()));
    assert_eq!(ask("GET", "/api/recent_book", "of=playlist&key=b1abc", b""), (200, book.to_vec()));
    app.lock.lock_now();
    for (method, path) in [("GET", "/api/recent"), ("GET", "/api/recent_book"), ("POST", "/api/recent_book"), ("POST", "/api/recent_keep")] {
        assert_eq!(ask(method, path, "of=playlist&key=b1abc", b"{}").0, 423, "{method} {path}");
    }
    app.lock.unlock(PW, now()).unwrap();
    app.lock.disable(PW, now()).unwrap();
    assert!(!file.exists(), "a copy nobody can read is left");
    assert_eq!(list(), mine);

    // a backup brings no list: the books it names are not in it
    let backup = vault::encrypt_backup(PW, json!({"v": 1, "settings": {"playlist": [{"k": "b9"}], "speed": 1.5}, "edits": {}}).to_string().as_bytes()).unwrap();
    let body = json!({"password": PW, "dataBase64": base64(&backup)}).to_string();
    let (status, answer) = ask("POST", "/api/backup_import", "", body.as_bytes());
    let answer: Value = serde_json::from_slice(&answer).unwrap();
    assert_eq!((status, &answer["settings"]["speed"], &answer["settings"]["playlist"]), (200, &json!(1.5), &mine));

    // «پاک کردن همه»
    assert_eq!(ask("POST", "/api/recent_book", "of=playlist&key=b1abc", book).0, 200);
    assert_eq!(ask("POST", "/api/forget", "", b"{}").0, 200);
    assert!(!data.join("playlist").exists() && list() == json!([]));
    let _ = std::fs::remove_dir_all(&home);
}

fn base64(b: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3).flat_map(|c| {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        (0..4).map(move |k| if k > c.len() { '=' } else { LETTERS[(n >> (18 - 6 * k)) as usize & 63] as char })
    }).collect()
}


use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

const MAX_ANSWER: usize = 256 * 1024 * 1024;
const POLL: Duration = Duration::from_secs(20);
const PATIENCE: Duration = Duration::from_secs(600);

struct Answer {
    kind: &'static str,
    again: bool,
    body: Vec<u8>,
}

#[derive(Default)]
struct Inner {
    /// The work no page has taken yet, each with the number of whoever waits for it
    jobs: VecDeque<(u64, String)>,
    bytes: Option<Vec<u8>>,
    waiters: HashMap<u64, Sender<Answer>>,
    next_id: u64,
    session: String,
    /// The page that asked for a password last: only it can use the answer
    asked: String,
    /// The page from before the last `reset`, on its way out: it is given no more work.
    gone: String,
}

impl Inner {
    /// A page has gone. What it had taken and not answered it never will: who waits for that is told to ask again. (Loaded
    /// anew twice in a row, the page in between took the book just before it went, and the reader waited ten minutes.)
    fn page_went(&mut self) {
        self.gone = std::mem::take(&mut self.session);
        let waiting = &self.jobs;
        for (_, tx) in self.waiters.extract_if(|id, _| !waiting.iter().any(|j| j.0 == *id)) {
            let _ = tx.send(Answer { kind: "again", again: false, body: Vec::new() });
        }
    }
}

#[derive(Default)]
pub struct Bridge {
    inner: Mutex<Inner>,
    wake: Condvar,
}

pub type Out = (u16, &'static str, Vec<(String, String)>, Vec<u8>);

fn plain(status: u16, text: &str) -> Out {
    (status, "text/plain; charset=utf-8", Vec::new(), text.as_bytes().to_vec())
}

fn number(q: &HashMap<String, String>, key: &str, min: u64, max: u64) -> Option<u64> {
    q.get(key)?.parse::<u64>().ok().filter(|v| (min..=max).contains(v))
}

impl Bridge {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn call(&self, q: &HashMap<String, String>, body: &[u8]) -> Out {
        let op = q.get("op").map(String::as_str).unwrap_or("");
        let (tx, rx) = channel();
        let id;
        {
            // (the page's number for the PDF it asks about, and for the open one that stays while another is being opened)
            let (pdf, keep) = (number(q, "pdf", 1, u32::MAX as u64), number(q, "keep", 1, u32::MAX as u64));
            let mut g = self.lock();
            let job = match op {
                "open" => {
                    if body.len() > 300 * 1024 * 1024 {
                        return plain(413, "too large");
                    }
                    if let Some(mut old) = g.bytes.replace(body.to_vec()) {
                        crate::ffi::wipe::vec_u8(&mut old);
                    }
                    g.next_id += 1;
                    serde_json::json!({"op": "open", "id": g.next_id, "pdf": pdf, "keep": keep})
                }
                "outline" | "close" => {
                    g.next_id += 1;
                    serde_json::json!({"op": op, "id": g.next_id, "pdf": pdf})
                }
                "text" | "render" | "gray" => {
                    let Some(n) = number(q, "n", 1, 1_000_000) else { return plain(400, "bad page") };
                    g.next_id += 1;
                    match op {
                        "text" => serde_json::json!({"op": "text", "id": g.next_id, "pdf": pdf, "n": n}),
                        "render" => {
                            let Some(w) = number(q, "width", 1, 20_000) else { return plain(400, "bad width") };
                            serde_json::json!({"op": "render", "id": g.next_id, "pdf": pdf, "n": n, "width": w})
                        }
                        _ => {
                            let Some(dpi) = number(q, "dpi", 36, 600) else { return plain(400, "bad dpi") };
                            serde_json::json!({"op": "gray", "id": g.next_id, "pdf": pdf, "n": n, "dpi": dpi})
                        }
                    }
                }
                "password" => {
                    let Some(open_id) = number(q, "id", 1, u64::MAX) else { return plain(400, "bad id") };
                    if open_id > g.next_id {
                        return plain(400, "bad id");
                    }
                    if g.asked != g.session {
                        return (200, "text/plain; charset=utf-8", vec![("X-Khana-Pdf".to_string(), "again".to_string())], Vec::new());
                    }
                    g.waiters.insert(open_id, tx.clone());
                    let job = if q.get("cancel").is_some_and(|v| v == "1") {
                        serde_json::json!({"op": "password", "cancel": true})
                    } else {
                        serde_json::json!({"op": "password", "value": String::from_utf8_lossy(body)})
                    };
                    g.jobs.push_back((open_id, job.to_string()));
                    self.wake.notify_all();
                    drop(g);
                    return self.wait(open_id, rx);
                }
                _ => return plain(400, "unknown request"),
            };
            id = g.next_id;
            g.waiters.insert(id, tx);
            g.jobs.push_back((id, job.to_string()));
            self.wake.notify_all();
        }
        self.wait(id, rx)
    }

    fn wait(&self, id: u64, rx: std::sync::mpsc::Receiver<Answer>) -> Out {
        match rx.recv_timeout(PATIENCE) {
            Ok(a) => {
                let mut headers = vec![("X-Khana-Pdf".to_string(), a.kind.to_string()), ("X-Khana-Pdf-Id".to_string(), id.to_string())];
                if a.again {
                    headers.push(("X-Khana-Pdf-Again".to_string(), "1".to_string()));
                }
                let ctype = match a.kind {
                    "json" => "application/json; charset=utf-8",
                    "png" => "image/png",
                    "jpeg" => "image/jpeg",
                    "gray" => "application/octet-stream",
                    _ => "text/plain; charset=utf-8",
                };
                (200, ctype, headers, a.body)
            }
            Err(_) => {
                self.lock().waiters.remove(&id);
                (200, "text/plain; charset=utf-8", vec![("X-Khana-Pdf".to_string(), "error".to_string())], b"no answer".to_vec())
            }
        }
    }

    pub fn view(&self, method: &str, path: &str, q: &HashMap<String, String>, body: &[u8]) -> Out {
        match (method, path) {
            ("GET", "/view/next") => {
                let s = q.get("s").cloned().unwrap_or_default();
                if s.is_empty() || s.len() > 64 {
                    return plain(400, "");
                }
                let until = Instant::now() + POLL;
                let mut g = self.lock();
                if g.session != s && g.gone != s {
                    if !g.session.is_empty() {
                        g.page_went();
                    }
                    g.session = s.clone();
                    self.wake.notify_all();
                }
                loop {
                    if g.session != s {
                        // (the page on its way out waits here until the new one has come; it would never answer)
                        if g.gone != s || !g.session.is_empty() {
                            return (200, "application/json", Vec::new(), b"{}".to_vec());
                        }
                    } else if let Some((_, job)) = g.jobs.pop_front() {
                        return (200, "application/json", Vec::new(), job.into_bytes());
                    }
                    let left = until.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return (200, "application/json", Vec::new(), b"{}".to_vec());
                    }
                    g = self.wake.wait_timeout(g, left).unwrap_or_else(|e| e.into_inner()).0;
                }
            }
            ("GET", "/view/bytes") => {
                let mut g = self.lock();
                match if q.get("s").is_some_and(|s| *s == g.session) { g.bytes.take() } else { None } {
                    Some(b) => (200, "application/octet-stream", Vec::new(), b),
                    None => plain(404, ""),
                }
            }
            ("POST", "/view/reply") => {
                let kind = match q.get("kind").map(String::as_str) {
                    Some("json") => "json",
                    Some("png") => "png",
                    Some("jpeg") => "jpeg",
                    Some("gray") => "gray",
                    Some("password") => "password",
                    Some("error") => "error",
                    _ => return plain(400, ""),
                };
                let Some(id) = number(q, "id", 1, u64::MAX) else { return plain(400, "") };
                if body.len() > MAX_ANSWER {
                    return plain(413, "");
                }
                let mut g = self.lock();
                if kind == "password" {
                    g.asked = g.session.clone();
                }
                if let Some(tx) = g.waiters.remove(&id) {
                    let body = if kind == "error" { body[..body.len().min(400)].to_vec() } else { body.to_vec() };
                    let _ = tx.send(Answer { kind, again: q.get("again").is_some_and(|v| v == "1"), body });
                }
                plain(200, "")
            }
            _ => plain(404, ""),
        }
    }

    /// «بستن»: nothing of the book stays here, and whoever waits for an answer is told. The page is then loaded anew
    /// (`renew`); until it has come, a book opened at once waits for it, and is not given to the page from before.
    pub fn reset(&self) {
        let mut g = self.lock();
        if !g.session.is_empty() {
            g.gone = std::mem::take(&mut g.session);
        }
        for (_, tx) in g.waiters.drain() {
            let _ = tx.send(Answer { kind: "error", again: false, body: b"pdf.js stopped".to_vec() });
        }
        for (_, mut j) in g.jobs.drain(..) {
            crate::ffi::wipe::string(&mut j);
        }
        if let Some(mut b) = g.bytes.take() {
            crate::ffi::wipe::vec_u8(&mut b);
        }
    }

    /// Just before the page is loaded anew. One that has come since the `reset` goes too.
    pub fn renew(&self) {
        let mut g = self.lock();
        if !g.session.is_empty() {
            g.page_went();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn q(text: &str) -> HashMap<String, String> {
        crate::app::query(text)
    }
    fn asks(b: &Arc<Bridge>, session: &str) -> std::thread::JoinHandle<Out> {
        let (b, q) = (b.clone(), q(&format!("s={session}")));
        std::thread::spawn(move || b.view("GET", "/view/next", &q, b""))
    }
    fn opens(b: &Arc<Bridge>, book: &'static [u8]) -> std::thread::JoinHandle<Out> {
        let b = b.clone();
        std::thread::spawn(move || b.call(&q("op=open&pdf=7&keep=6"), book))
    }
    fn until(b: &Bridge, what: impl Fn(&Inner) -> bool) {
        for _ in 0..500 {
            if what(&b.lock()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("it does not come to that");
    }

    #[test]
    fn a_book_opened_right_after_closing_waits_for_the_new_page() {
        let b = Arc::new(Bridge::default());
        let old = asks(&b, "old");
        until(&b, |g| g.session == "old");
        b.reset();
        let reader = opens(&b, b"%PDF- the second");
        until(&b, |g| g.jobs.len() == 1);
        b.renew();
        assert_eq!(b.lock().jobs.len(), 1, "the book opened between closing and the new page is forgotten");
        assert_eq!(b.view("GET", "/view/bytes", &q("s=old"), b"").0, 404);
        let new = asks(&b, "new").join().unwrap();
        assert_eq!(String::from_utf8(new.3).unwrap(), r#"{"id":1,"keep":6,"op":"open","pdf":7}"#);
        assert_eq!(old.join().unwrap().3, b"{}", "the page on its way out got the book");
        assert_eq!(b.view("GET", "/view/bytes", &q("s=new"), b"").3, b"%PDF- the second");
        assert_eq!(b.view("POST", "/view/reply", &q("id=1&kind=json"), br#"{"pages":3}"#).0, 200);
        assert_eq!(reader.join().unwrap().3, br#"{"pages":3}"#);
    }

    #[test]
    fn nobody_waits_for_a_page_that_is_gone() {
        let b = Arc::new(Bridge::default());
        let reader = opens(&b, b"%PDF-");
        assert!(!asks(&b, "one").join().unwrap().3.is_empty());
        b.renew(); // (loaded anew while it works)
        assert_eq!(reader.join().unwrap().2[0].1, "again");
        let outline = { let b = b.clone(); std::thread::spawn(move || b.call(&q("op=outline&pdf=7"), b"")) };
        assert_eq!(asks(&b, "two").join().unwrap().3, br#"{"id":2,"op":"outline","pdf":7}"#);
        b.reset();
        let told = outline.join().unwrap();
        assert_eq!((told.2[0].1.as_str(), told.3.as_slice()), ("error", &b"pdf.js stopped"[..]));
    }

    #[test]
    fn a_book_taken_by_a_page_that_goes_is_asked_for_again() {
        let b = Arc::new(Bridge::default());
        let next = |s: &str| String::from_utf8(asks(&b, s).join().unwrap().3).unwrap();
        // two closings: the page of the first comes after the second «reset», takes the book, and goes; the last one comes
        b.reset();
        b.reset();
        let reader = opens(&b, b"%PDF- a book");
        assert_eq!(next("between"), r#"{"id":1,"keep":6,"op":"open","pdf":7}"#);
        let last = asks(&b, "last");
        assert_eq!(reader.join().unwrap().2[0].1, "again", "the reader waits for a page that is gone");
        assert_eq!(next("between"), "{}", "the page that is gone is given work");
        let reader = opens(&b, b"%PDF- a book");
        assert_eq!(String::from_utf8(last.join().unwrap().3).unwrap(), r#"{"id":2,"keep":6,"op":"open","pdf":7}"#);
        assert_eq!(b.view("GET", "/view/bytes", &q("s=last"), b"").3, b"%PDF- a book");
        // it asks for the password, and goes before that is written: the new one knows nothing of the book
        assert_eq!(b.view("POST", "/view/reply", &q("id=2&kind=password"), b"").0, 200);
        assert_eq!(reader.join().unwrap().2[0].1, "password");
        b.renew();
        assert_eq!(b.call(&q("op=password&id=2"), b"1234").2[0].1, "again");
        // of the work of a page that goes, what it had not taken yet stays for the new one
        let ask = |text: &'static str| { let b = b.clone(); std::thread::spawn(move || b.call(&q(text), b"")) };
        let outline = ask("op=outline&pdf=7");
        assert_eq!(next("busy"), r#"{"id":3,"op":"outline","pdf":7}"#);
        let page = ask("op=text&pdf=7&n=2");
        until(&b, |g| g.jobs.len() == 1);
        b.renew();
        assert_eq!(outline.join().unwrap().2[0].1, "again");
        assert_eq!(next("newest"), r#"{"id":4,"n":2,"op":"text","pdf":7}"#);
        b.reset();
        assert_eq!(page.join().unwrap().2[0].1, "error");
    }
}


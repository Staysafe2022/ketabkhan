
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Edits {
    pub paras: Vec<(String, Vec<String>)>,
    pub words: Vec<(String, String)>,
}

impl Drop for Edits {
    fn drop(&mut self) {
        self.wipe();
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '\u{200c}' || ('\u{064b}'..='\u{0655}').contains(&c) || c == '\u{0670}'
}

pub fn replace_word(text: &str, from: &str, to: &str) -> String {
    if from.is_empty() {
        return text.to_string();
    }
    let mut out = String::new();
    let mut last = 0;
    for (i, m) in text.match_indices(from) {
        let before = text[..i].chars().next_back();
        let after = text[i + m.len()..].chars().next();
        if i < last || before.is_some_and(is_word_char) || after.is_some_and(is_word_char) {
            continue;
        }
        out.push_str(&text[last..i]);
        out.push_str(to);
        last = i + m.len();
    }
    out.push_str(&text[last..]);
    if to.is_empty() {
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        out
    }
}

pub fn count_word(text: &str, word: &str) -> usize {
    if word.is_empty() {
        return 0;
    }
    text.match_indices(word)
        .filter(|(i, m)| {
            !text[..*i].chars().next_back().is_some_and(is_word_char) && !text[i + m.len()..].chars().next().is_some_and(is_word_char)
        })
        .count()
}

pub fn fingerprint(pages: &[Vec<String>]) -> String {
    pages.iter().flatten().filter(|p| !p.trim().is_empty()).flat_map(|p| p.chars()).take(1000).collect()
}

pub fn key_of(name: &str, n_pages: usize, fingerprint: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in name.bytes().chain(n_pages.to_string().bytes()).chain(fingerprint.bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

pub fn file_for(name: &str, n_pages: usize, fingerprint: &str) -> PathBuf {
    file_in(&crate::app::data_dir().join("edits"), name, n_pages, fingerprint)
}

/// The book's own file; or, if there is none, the one of an earlier version of the app that divided the same book into a few pages
/// more or fewer (a correction is only used where the paragraph is still the same)
fn file_in(dir: &Path, name: &str, n_pages: usize, fingerprint: &str) -> PathBuf {
    let at = |n: usize| dir.join(format!("{}.json", key_of(name, n, fingerprint)));
    let own = at(n_pages);
    if own.exists() {
        return own;
    }
    let near = (1..=(n_pages / 20).max(3)).flat_map(|d| [n_pages + d, n_pages.saturating_sub(d)]);
    near.map(at).find(|p| p.exists()).unwrap_or(own)
}

pub const MAX_PARAGRAPH_CHARS: usize = 100_000;
pub const MAX_WORD_CHARS: usize = 200;
pub const MAX_EDITS: usize = 5_000;
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;

pub fn global_words_file() -> PathBuf {
    crate::app::data_dir().join("edits").join("all-books-words.json")
}

impl Edits {
    pub fn wipe(&mut self) {
        for (source, replacement) in &mut self.paras {
            crate::ffi::wipe::string(source);
            crate::ffi::wipe::strings(replacement);
        }
        for (from, to) in &mut self.words {
            crate::ffi::wipe::string(from);
            crate::ffi::wipe::string(to);
        }
        self.paras.clear();
        self.words.clear();
    }
    pub fn load_book(path: &Path) -> Edits {
        let mut e = Edits::load(path);
        let g = Edits::load(&global_words_file());
        for (a, b) in &g.words {
            e.words.retain(|(x, _)| x != a);
            e.words.push((a.clone(), b.clone()));
        }
        e
    }

    pub fn save_book(&self, path: &Path) -> Result<(), String> {
        // `Edits::drop` wipes both temporary copies before freeing.
        Edits { paras: self.paras.clone(), words: Vec::new() }.save(path)?;
        Edits { paras: Vec::new(), words: self.words.clone() }.save(&global_words_file())
    }

    pub fn is_empty(&self) -> bool {
        self.paras.is_empty() && self.words.is_empty()
    }

    pub fn load(path: &Path) -> Edits {
        if std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_FILE_BYTES) {
            return Edits::default();
        }
        let v: Value = match crate::vault::read_bytes(path).ok().and_then(|mut b| {
            let parsed = serde_json::from_slice(&b).ok();
            crate::ffi::wipe::bytes(&mut b);
            parsed
        }) {
            Some(v) => v,
            None => return Edits::default(),
        };
        let strs = |x: &Value| x.as_str().unwrap_or("").to_string();
        let paras = v["paras"].as_array().map(|a| {
            a.iter().map(|e| (strs(&e[0]), e[1].as_array().map(|l| l.iter().map(strs).collect()).unwrap_or_default())).collect()
        });
        let words = v["words"].as_array().map(|a| a.iter().map(|e| (strs(&e[0]), strs(&e[1]))).collect());
        Edits { paras: paras.unwrap_or_default(), words: words.unwrap_or_default() }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if self.is_empty() {
            crate::vault::remove(path);
            return Ok(());
        }
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let v = json!({"paras": self.paras.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(),
                       "words": self.words.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>()});
        let mut bytes = serde_json::to_vec_pretty(&v).unwrap();
        let res = crate::vault::write_bytes(path, &bytes).map_err(|e| e.to_string());
        crate::ffi::wipe::bytes(&mut bytes);
        res
    }

    pub fn words_applied(&self, p: &str) -> String {
        let mut t = p.to_string();
        for (a, b) in &self.words {
            t = replace_word(&t, a, b);
        }
        t
    }

    pub fn apply(&self, paras: Vec<String>) -> Vec<String> {
        if self.is_empty() {
            return paras;
        }
        let mut out = Vec::new();
        for p in paras {
            if let Some((_, to)) = self.paras.iter().find(|(a, _)| *a == p) {
                out.extend(to.iter().cloned());
            } else {
                let t = self.words_applied(&p);
                if !t.trim().is_empty() {
                    out.push(t);
                }
            }
        }
        out
    }

    pub fn edit_paragraph(&mut self, base: &[String], shown: &str, new: &str) -> bool {
        if new.chars().count() > MAX_PARAGRAPH_CHARS || self.paras.len() >= MAX_EDITS {
            return false;
        }
        let lines: Vec<String> = new.split('\n').map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect();
        if let Some(e) = self.paras.iter_mut().find(|(_, to)| to.iter().any(|l| l == shown)) {
            let at = e.1.iter().position(|l| l == shown).unwrap();
            e.1.splice(at..=at, lines);
            return true;
        }
        match base.iter().find(|b| self.words_applied(b) == shown) {
            Some(b) => {
                let b = b.clone();
                self.paras.retain(|(a, _)| *a != b);
                self.paras.push((b, lines));
                true
            }
            None => false,
        }
    }

    pub fn set_word(&mut self, from: &str, to: &str) {
        let from = from.trim();
        if from.is_empty() || from.chars().count() > MAX_WORD_CHARS || to.chars().count() > MAX_WORD_CHARS || self.words.len() >= MAX_EDITS {
            return;
        }
        self.words.retain(|(a, _)| a != from);
        self.words.push((from.to_string(), to.trim().to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrections_are_found_when_the_book_has_a_few_pages_more() {
        let dir = std::env::temp_dir().join(format!("khana-edits-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let kept = file_in(&dir, "کتاب.docx", 100, "آغاز کتاب");
        std::fs::write(&kept, "{}").unwrap();
        for (n, found) in [(100, true), (102, true), (96, true), (105, true), (106, false), (90, false)] {
            assert_eq!(file_in(&dir, "کتاب.docx", n, "آغاز کتاب") == kept, found, "{n} pages");
        }
        assert_ne!(file_in(&dir, "کتاب.docx", 100, "آغاز دیگری"), kept);
        assert_ne!(file_in(&dir, "دیگر.docx", 100, "آغاز کتاب"), kept);
        // once the book has a file of its own, that one is used
        std::fs::write(dir.join(format!("{}.json", key_of("کتاب.docx", 102, "آغاز کتاب"))), "{}").unwrap();
        assert_ne!(file_in(&dir, "کتاب.docx", 102, "آغاز کتاب"), kept);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

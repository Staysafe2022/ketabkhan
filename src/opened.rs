//! A file another program hands to the app: Finder's «Open With», the Dock icon and `open -a` on the Mac, the first argument on
//! Windows. Only its path waits here. The page asks for the file itself (`POST /api/opened`) and gets it once; it cannot name a path
//! of its own, and the app lock refuses the request until the reader has unlocked. (The Android shell keeps its own: Opened.kt.)

use serde_json::{json, Value};
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// As the page's own limit for a document (web/app.js, MAX_UPLOAD_BYTES); several pictures share it
const MAX_BYTES: u64 = 300 * 1024 * 1024;
/// As the page's limit for pictures opened together
const MAX_PICTURES: usize = 50;
const PICTURES: &[&str] = &[".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".heic", ".tif", ".tiff"];

#[derive(Default)]
pub struct Opened(Mutex<Option<Waiting>>);

#[derive(Debug, PartialEq)]
enum Waiting {
    Files(Vec<PathBuf>),
    /// a web address, or another thing that is not a file of this computer
    NotAFile,
}

impl Opened {
    /// The files the system gave; the last ones given are the ones that wait. Several pictures are the pages of one document; of
    /// other files the first is taken, as when they are dropped on the window.
    pub fn offer(&self, mut files: Vec<PathBuf>) {
        // (one picture too many is kept, so that the page says its limit itself)
        let most = if files.iter().all(|f| PICTURES.contains(&crate::doc::ext_of(&name_of(f)).as_str())) { MAX_PICTURES + 1 } else { 1 };
        files.truncate(most);
        *self.0.lock().unwrap() = Some(if files.is_empty() { Waiting::NotAFile } else { Waiting::Files(files) });
    }

    /// Windows gives the file of «Open with», or one dropped on the program's icon, as the first argument.
    pub fn offer_argument(&self, argument: Option<OsString>) {
        let Some(argument) = argument else { return };
        let text = argument.to_string_lossy();
        // (nothing, or an option: the program is just opened)
        if text.is_empty() || text.starts_with('-') {
            return;
        }
        let address = is_address(&text);
        self.offer(if address { Vec::new() } else { vec![PathBuf::from(argument)] });
    }

    pub fn clear(&self) {
        *self.0.lock().unwrap() = None;
    }

    /// For the page: one line of JSON, then the bytes of the files one after another. The line has their names and sizes, or the
    /// reason there is no file («nofile», «read», «size»), which the page says in words. An empty list: nothing waits.
    pub fn take(&self) -> Vec<u8> {
        let waiting = self.0.lock().unwrap().take();
        let read = match &waiting {
            None => Ok(reply(&json!({"files": []}))),
            Some(Waiting::NotAFile) => Err("nofile"),
            Some(Waiting::Files(files)) => read_all(files),
        };
        read.unwrap_or_else(|problem| reply(&json!({"problem": problem})))
    }
}

fn reply(line: &Value) -> Vec<u8> {
    let mut out = line.to_string().into_bytes();
    out.push(b'\n');
    out
}

/// A web address or `file://`: a scheme of two letters or more before the first colon (one letter is a drive: `C:\`)
fn is_address(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1 && scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    })
}

fn name_of(file: &Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn read_all(files: &[PathBuf]) -> Result<Vec<u8>, &'static str> {
    let mut sizes = Vec::new();
    for file in files {
        // (a folder, a device or a pipe is not opened)
        let about = std::fs::metadata(file).ok().filter(|m| m.is_file()).ok_or("read")?;
        sizes.push(about.len());
        let total = sizes.iter().try_fold(0u64, |acc, &sz| acc.checked_add(sz)).ok_or("size")?;
        if total > MAX_BYTES {
            return Err("size");
        }
    }
    let list: Vec<Value> = files.iter().zip(&sizes).map(|(file, size)| json!({"name": name_of(file), "size": size})).collect();
    let mut out = reply(&json!({"files": list}));
    out.reserve_exact(sizes.iter().sum::<u64>() as usize);
    for (file, size) in files.iter().zip(sizes) {
        // (exactly what the line says: a file that changes meanwhile is not passed on in part)
        let got = std::fs::File::open(file).and_then(|f| f.take(size).read_to_end(&mut out)).map_err(|_| "read")?;
        if got as u64 != size {
            return Err("read");
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reply as the page reads it: the line, then the bytes after it
    fn parts(reply: &[u8]) -> (Value, &[u8]) {
        let end = reply.iter().position(|b| *b == b'\n').unwrap();
        (serde_json::from_slice(&reply[..end]).unwrap(), &reply[end + 1..])
    }

    fn argument(text: &str) -> Option<Waiting> {
        let opened = Opened::default();
        opened.offer_argument(Some(text.into()));
        opened.0.into_inner().unwrap()
    }

    #[test]
    fn the_first_argument_on_windows_is_a_file() {
        for path in [r"C:\Users\x\کتاب من.pdf", r"d:\books\a.epub", r"\\server\share\a.docx", "book.txt", r"..\a b.fb2"] {
            assert_eq!(argument(path), Some(Waiting::Files(vec![path.into()])), "{path}");
        }
        // (no argument, an empty one, an option: the program is opened without a file)
        for nothing in ["", "-", "--version", "-psn_0_1234"] {
            assert_eq!(argument(nothing), None, "{nothing}");
        }
        let opened = Opened::default();
        opened.offer_argument(None);
        assert_eq!(opened.0.into_inner().unwrap(), None);
    }

    #[test]
    fn addresses_are_not_files() {
        for address in ["https://example.com/a.pdf", "http:a.pdf", "HTTP://EXAMPLE.COM", "file:///C:/a.pdf", "khana://reader/", "ms-word:ofe|u|x.docx", "javascript:1"] {
            assert_eq!(argument(address), Some(Waiting::NotAFile), "{address}");
        }
        let opened = Opened::default();
        opened.offer_argument(Some("https://example.com/a.pdf".into()));
        assert_eq!(parts(&opened.take()).0, json!({"problem": "nofile"}));
    }

    #[test]
    fn a_file_is_given_once_with_its_name() {
        let dir = crate::private_fs::TempDir::new().unwrap();
        let file = dir.join("ماهی سیاه «کوچولو».txt");
        std::fs::write(&file, "سلام\nدنیا").unwrap();
        let opened = Opened::default();
        opened.offer_argument(Some(file.clone().into_os_string()));
        let reply = opened.take();
        let (line, bytes) = parts(&reply);
        assert_eq!(line, json!({"files": [{"name": "ماهی سیاه «کوچولو».txt", "size": "سلام\nدنیا".len()}]}));
        assert_eq!(bytes, "سلام\nدنیا".as_bytes());
        // (never the folder it is in)
        assert!(!String::from_utf8_lossy(&reply).contains(&*dir.join("").to_string_lossy()));
        assert_eq!(parts(&opened.take()).0, json!({"files": []}));

        opened.offer(vec![file]);
        opened.clear();
        assert_eq!(parts(&opened.take()).0, json!({"files": []}));
    }

    #[test]
    fn pictures_come_together_and_other_files_one_at_a_time() {
        let dir = crate::private_fs::TempDir::new().unwrap();
        let make = |name: &str, bytes: &[u8]| {
            let file = dir.join(name);
            std::fs::write(&file, bytes).unwrap();
            file
        };
        let (one, two, book) = (make("1.png", b"one"), make("2.JPG", b"two2"), make("b.pdf", b"%PDF-"));
        let opened = Opened::default();
        opened.offer(vec![one.clone(), two.clone()]);
        let reply = opened.take();
        assert_eq!(parts(&reply), (json!({"files": [{"name": "1.png", "size": 3}, {"name": "2.JPG", "size": 4}]}), &b"onetwo2"[..]));
        opened.offer(vec![book, one, two]);
        let reply = opened.take();
        assert_eq!(parts(&reply), (json!({"files": [{"name": "b.pdf", "size": 5}]}), &b"%PDF-"[..]));
    }

    #[test]
    fn what_cannot_be_opened_says_why() {
        let dir = crate::private_fs::TempDir::new().unwrap();
        let opened = Opened::default();
        // (a file of 300 MB and one byte; it takes no room on the disk)
        let large = dir.join("large.pdf");
        std::fs::File::create(&large).unwrap().set_len(MAX_BYTES + 1).unwrap();
        for (file, problem) in [(large, "size"), (dir.join("gone.pdf"), "read"), (dir.join(""), "read")] {
            opened.offer(vec![file]);
            let reply = opened.take();
            assert_eq!(parts(&reply), (json!({"problem": problem}), &b""[..]));
        }
    }
}

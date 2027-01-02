//! Files damaged at random (the same way for the same start), and large and hostile ones

/// Numbers that look random and are the same for the same start
pub struct Rng(u64);

impl Rng {
    pub fn new(start: u64) -> Rng {
        let mut r = Rng(start | 1);
        r.next();
        r
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }
    /// Mostly small, now and then large
    fn size(&mut self, most: usize) -> usize {
        let top = [4, 40, 400, 4000, most][self.below(5)].min(most);
        1 + self.below(top)
    }
}

const PIECES: &[&str] = &[
    " ", "\u{200c}", "ـ", ".", "،", "؛", ":", "؟", "!", "(", ")", "«", "»", "[", "]", "-", "–", "_", "/", "\\", "*", "\"", "'", "&", "<", ">", "%", "$", "0", "9", "۰", "۹", "٥", "٬", "٫",
    "ا", "آ", "ء", "ئ", "ي", "ك", "ی", "و", "ه", "ۀ", "ة", "س", "\u{64e}", "\u{650}", "\u{651}", "\u{652}", "\u{64b}", "\u{670}", "\u{654}", "a", "Z", "é", "ß", "İ", "я", "中",
    "\t", "\n", "\n\n", "\r", "\u{b}", "\u{0}", "\u{1f}", "\u{85}", "\u{a0}", "\u{ad}", "\u{200b}", "\u{200d}", "\u{200e}", "\u{200f}", "\u{202b}", "\u{202e}", "\u{2028}", "\u{2029}", "\u{feff}", "\u{fffd}",
    "ﷺ", "ﻻ", "ﮐ", "\u{e000}", "\u{f0b7}", "\u{10ffff}", "😀", "👨\u{200d}👩\u{200d}👧", "\u{340}", "\u{1d15e}",
    "ا ", "( ", ") ", "« ", "۱.", "۱/", "۱ - ", "1390/11/22 ", "12:34:56:", "a-", "a.", "«»", "()", "[1]", "(ص. ۱۲)", "می\u{200c}", "\u{200c}ها", " و ", " که ", "نه ", "ها ", "بع بع ", "هه", "آآآ", "ـا",
    "۱۲٬۳۴۵٬۶۷۸", "99999999999999999999", "-1", "1e999", "http://", "www.a.", "a@b.", "the 20th ", "ق.م", "ه.ش. ", "ر.ک. ", "صص ۱", "ج ۲", "فهرست", "فصل اول ....... ۱۲\n", "پاورقی ", "\u{1}",
    "کتاب ", "ملک ", "گل ", "کرم ", "نه نفر ", "ketab ", "salam khoobi ", "Hermann Hesse ", "و...", "...", "…", "* * *",
];

/// A text that is hard to read: one piece many times, or many pieces in a row
fn nasty(r: &mut Rng, most: usize) -> String {
    let n = r.size(most);
    match r.below(3) {
        0 => r.one(PIECES).repeat(n),
        1 => {
            let (a, b) = (*r.one(PIECES), *r.one(PIECES));
            (0..n / 2 + 1).map(|_| format!("{a}{b}")).collect()
        }
        _ => (0..n.min(600)).map(|_| *r.one(PIECES)).collect(),
    }
}

fn damage_bytes(r: &mut Rng, b: &mut Vec<u8>) {
    for _ in 0..1 + r.below(6) {
        if b.is_empty() {
            return;
        }
        let at = r.below(b.len());
        let to = (at + r.size(2000)).min(b.len());
        match r.below(8) {
            0 => b[at] ^= 1 << r.below(8),
            1 => b[at] = *r.one(&[0, 0xff, 0x7f, 0x80, b'<', b'>', b'&', b'"', b'\'', b'/', b';', b'#', b'[', b']', b'!', b'-', b'%', b'{', b'}', b',']),
            2 => drop(b.drain(at..to)),
            3 => {
                let piece = b[at..to].to_vec();
                b.splice(at..at, piece);
            }
            4 => b.truncate(at),
            5 => {
                let t = nasty(r, 400);
                b.splice(at..at, t.into_bytes());
            }
            6 => {
                let v = r.next().to_le_bytes();
                for (k, x) in v.iter().take(1 << r.below(4)).enumerate() {
                    if let Some(y) = b.get_mut(at + k) { *y = *x; }
                }
            }
            _ => b[at..to].reverse(),
        }
    }
}

/// XML, HTML and JSON: their tags and texts are changed, so the file still opens far enough to be read
fn damage_markup(r: &mut Rng, b: &mut Vec<u8>) {
    let mut s = String::from_utf8_lossy(b).into_owned();
    for _ in 0..1 + r.below(4) {
        let tags: Vec<(usize, usize)> = {
            let mut v = Vec::new();
            let mut from = 0;
            while let Some(a) = s[from..].find('<').map(|i| from + i) {
                let Some(z) = s[a..].find('>').map(|i| a + i + 1) else { break };
                v.push((a, z));
                from = z;
            }
            v
        };
        if tags.is_empty() {
            break;
        }
        let (a, z) = *r.one(&tags);
        match r.below(11) {
            0 => drop(s.drain(a..z)),
            1 => s.insert_str(z, &nasty(r, 3000)),
            2 => {
                let t = s[a..z].repeat(r.size(300));
                s.insert_str(a, &t);
            }
            // (a tag with its closing one, round what follows)
            3 => {
                let name: String = s[a + 1..z].chars().take_while(|c| !c.is_whitespace() && !"/>".contains(*c)).collect();
                let n = r.size(300);
                let end = r.one(&tags).1.max(z);
                s.insert_str(end, &format!("</{name}>").repeat(n));
                s.insert_str(a, &format!("<{name}>").repeat(n));
            }
            4 => {
                let (c, d) = *r.one(&tags);
                let (from, to) = (a.min(c), z.max(d));
                let piece = s[from..to].repeat(1 + r.below(20));
                s.insert_str(to, &piece);
            }
            5 => s.insert_str(z, r.one(&["&#x110000;", "&#0;", "&#xD800;", "&amp", "&unknown;", "&#99999999999;", "&;", "&#x;", "&#-5;", "&#+5;", "<![CDATA[ا]]>", "<![CDATA[", "<!--", "<!-->", "-->", "<?x", "<?x ?>", "<!DOCTYPE a [<!ENTITY b \"b\">]>", "<!doctype", "<br>", "<img src=\"a>", "</", "<", "<>", "< p>"])),
            6 => {
                let text = s[z..].find('<').map_or(s.len(), |i| z + i);
                s.replace_range(z..text, &nasty(r, 3000));
            }
            7 => {
                let name = r.one(&["w:t", "w:p", "w:br", "w:tab", "w:tbl", "w:tr", "w:tc", "w:sdt", "w:body", "a:p", "a:t", "a:tr", "a:tc", "a:br", "text:p", "text:h", "text:s", "text:span", "text:tab", "p", "li", "blockquote", "td", "br", "rt", "script", "style", "head", "svg", "body", "section", "v"]);
                s.replace_range(a..z, &format!("<{name}>"));
            }
            8 => {
                if let Some(q) = s[a..z].find('"').map(|i| a + i + 1) {
                    let v = nasty(r, 200).replace(['"', '<'], "");
                    s.insert_str(q, &v);
                }
            }
            9 => s.truncate(a),
            _ => {
                let text = s[z..].find('<').map_or(s.len(), |i| z + i);
                let words: Vec<String> = s[z..text].split(' ').map(str::to_string).collect();
                let glue = *r.one(PIECES);
                s.replace_range(z..text, &words.join(glue));
            }
        }
        if s.len() > 3_000_000 {
            break;
        }
    }
    *b = s.into_bytes();
}

fn damage_json(r: &mut Rng, b: &mut Vec<u8>) {
    let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(b) else { return damage_bytes(r, b) };
    fn walk(v: &mut serde_json::Value, r: &mut Rng, odds: usize) {
        use serde_json::Value;
        if r.below(odds) == 0 {
            *v = match r.below(9) {
                0 => Value::Null,
                1 => Value::from(*r.one(&[0.0, -0.0, 1.0, -1.0, 1e-9, 999_999.0, -999_999.0, 1e300, 0.1, 12.0, 595.0, 842.0])),
                2 => Value::from(r.below(1200) as f64 - 200.0),
                3 => Value::from(nasty(r, 300)),
                4 => Value::from(""),
                5 => Value::from(r.next()),
                6 => Value::Array(vec![v.clone(); r.below(30)]),
                7 => Value::Bool(r.below(2) == 0),
                _ => Value::Array(Vec::new()),
            };
            return;
        }
        match v {
            Value::Array(a) => {
                match r.below(40) {
                    0 if !a.is_empty() => { let i = r.below(a.len()); let x = a[i].clone(); let n = r.size(60); a.splice(i..i, std::iter::repeat_n(x, n)); }
                    1 => a.reverse(),
                    2 if a.len() > 1 => { let i = r.below(a.len()); a.truncate(i); }
                    3 if a.len() > 1 => { let (i, j) = (r.below(a.len()), r.below(a.len())); a.swap(i, j); }
                    _ => {}
                }
                for x in a.iter_mut() { walk(x, r, odds); }
            }
            Value::Object(o) => for (_, x) in o.iter_mut() { walk(x, r, odds); },
            _ => {}
        }
    }
    let odds = [8, 40, 200, 1000][r.below(4)];
    walk(&mut v, r, odds);
    *b = serde_json::to_vec(&v).unwrap();
}

/// The file changed at random; `name` says of which kind it is
pub fn damage(r: &mut Rng, name: &str, seed: &[u8]) -> Vec<u8> {
    let mut b = seed.to_vec();
    match name.rsplit('.').next().unwrap_or("") {
        "docx" | "pptx" | "odt" | "epub" if r.below(4) != 0 => {
            let mut parts = super::unzipped(&b);
            for _ in 0..1 + r.below(3) {
                if parts.is_empty() {
                    break;
                }
                let i = r.below(parts.len());
                match r.below(12) {
                    0 => drop(parts.remove(i)),
                    1 => parts[i].0 = nasty(r, 60),
                    2 => damage_bytes(r, &mut parts[i].1),
                    3 => {
                        let j = r.below(parts.len());
                        parts[i].1 = parts[j].1.clone();
                    }
                    // the main text most of the time: it is the largest part
                    _ => {
                        let k = (0..parts.len()).max_by_key(|k| parts[*k].1.len()).unwrap_or(i);
                        let k = if r.below(3) == 0 { i } else { k };
                        damage_markup(r, &mut parts[k].1);
                    }
                }
            }
            super::zipped(&parts)
        }
        "html" | "fb2" if r.below(4) != 0 => {
            damage_markup(r, &mut b);
            b
        }
        "json" if r.below(8) != 0 => {
            damage_json(r, &mut b);
            b
        }
        "txt" | "typed" if r.below(4) != 0 => {
            let mut s = String::from_utf8_lossy(&b).into_owned();
            for _ in 0..1 + r.below(5) {
                let at = s.char_indices().map(|c| c.0).nth(r.below(s.chars().count().max(1))).unwrap_or(0);
                s.insert_str(at, &nasty(r, 6000));
            }
            s.into_bytes()
        }
        _ => {
            damage_bytes(r, &mut b);
            b
        }
    }
}

/// Large files, and small ones made to be hard to read
pub fn large() -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = Vec::new();
    let mut add = |n: &str, d: Vec<u8>| v.push((n.to_string(), d));
    let nest = |open: &str, close: &str, n: usize, inner: &str| format!("{}{inner}{}", open.repeat(n), close.repeat(n));
    let book = format!("{}\n{}\n{}\n\n", super::FIRST, super::SECOND, super::THIRD);
    // an honest long book: three megabytes of text
    add("long-book.txt", book.repeat(9000).into_bytes());
    let paras: String = (0..20_000).map(|_| format!("<w:p><w:r><w:t>{}</w:t></w:r></w:p>", super::FIRST)).collect();
    add("long-book.docx", super::docx_of(&paras));
    let paras: String = (0..3_000).map(|_| format!("<p>{} <i>{}</i></p>", super::FIRST, super::SECOND)).collect();
    let whole = super::chapter(&paras);
    add("long-book.epub", super::epub_of(&(0..8).map(|n| (["a", "b", "c", "d", "e", "f", "g", "h"][n], whole.as_str())).collect::<Vec<_>>()));
    // blocks inside blocks, with many small pieces of text in the innermost
    let small = "<i>ا</i>".repeat(150_000);
    add("nested-quotes.epub", super::epub_of(&[("a.xhtml", &super::chapter(&nest("<blockquote>", "</blockquote>", 240, &small)))]));
    add("nested-quotes.fb2", format!("<FictionBook><body>{}</body></FictionBook>", nest("<blockquote>", "</blockquote>", 240, &small)).into_bytes());
    let cell = "<w:p><w:r><w:t>ا</w:t></w:r></w:p>".repeat(60_000);
    add("nested-tables.docx", super::docx_of(&nest("<w:tbl><w:tr><w:tc>", "</w:tc></w:tr></w:tbl>", 80, &cell)));
    let cell = "<a:p><a:r><a:t>ا</a:t></a:r></a:p>".repeat(60_000);
    add("nested-tables.pptx", super::pptx_of(&[&nest("<a:tbl><a:tr><a:tc>", "</a:tc></a:tr></a:tbl>", 78, &cell)]));
    add("nested-spans.odt", super::odt_of(&nest("<text:p><text:span>", "</text:span></text:p>", 120, &"<text:span>ا</text:span>".repeat(100_000))));
    add("deeper-than-allowed.docx", super::docx_of(&nest("<w:p>", "</w:p>", 5000, "ا")));
    // a small file that unpacks into a very large one
    add("bomb.docx", super::docx_of(&format!("<w:p><w:r><w:t>{}</w:t></w:r></w:p>", " ".repeat(40 << 20))));
    add("bomb.epub", super::epub_of(&[("a.xhtml", &super::chapter(&format!("<p>{}</p>", "ا ".repeat(8 << 20))))]));
    add("many-parts.epub", super::zipped(&(0..6000).map(|n| (format!("{n}"), Vec::new())).collect::<Vec<_>>()));
    // marks without an end
    add("open-tags.html", "<p".repeat(1_000_000).into_bytes());
    add("open-quotes.html", "<a b=\"".repeat(500_000).into_bytes());
    add("ampersands.html", format!("<p>{}</p>", "&".repeat(3_000_000)).into_bytes());
    add("comments.html", "<!--".repeat(700_000).into_bytes());
    add("open-bodies.fb2", "<body>ا".repeat(300_000).into_bytes());
    // one mark or letter over and over, in one line and with spaces
    for (k, p) in PIECES.iter().enumerate() {
        add(&format!("repeated-{k}.txt"), p.repeat(200_000 / p.chars().count().max(1)).into_bytes());
    }
    // a page of a map or a table with very many pieces of text, and a book of very many pages
    let page = |items: Vec<serde_json::Value>| serde_json::json!({"w": 595.0, "h": 842.0, "images": false, "items": items});
    let piece = |s: &str, x: f64, y: f64| serde_json::json!([s, x, y, x + 8.0, y + 6.0, 6.0, 1]);
    let grid = |n: usize| (0..n).map(|i| piece(["گل", "۱۲", "نان", "ا"][i % 4], (i % 60) as f64 * 9.0, (i / 60 % 130) as f64 * 6.0)).collect::<Vec<_>>();
    let json = |pages: Vec<serde_json::Value>| serde_json::to_vec(&serde_json::json!({ "pages": pages })).unwrap();
    add("layout-crowded.json", json(vec![page(grid(20_000))]));
    add("layout-one-line.json", json(vec![page((0..20_000).map(|i| piece("گل", i as f64 * 0.02, 100.0)).collect())]));
    add("layout-one-place.json", json(vec![page((0..20_000).map(|_| piece("گل", 100.0, 100.0)).collect())]));
    add("layout-many-pages.json", json((0..6000).map(|n| page(vec![piece("کتاب نمونه", 250.0, 30.0), piece(super::FIRST, 80.0, 100.0), piece(&n.to_string(), 290.0, 790.0)])).collect()));
    v
}

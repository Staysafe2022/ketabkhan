//! Small valid files of every kind the app opens, made here from a few sentences of our own. The tests of good and damaged files
//! (tests/files.rs) and the fuzzer (examples/fuzz_parsers.rs) start from them.
#![allow(dead_code)]

pub mod app;
pub mod damage;

use khana::text::LayoutItem;
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;

pub const FIRST: &str = "باران آرام روی پشت‌بام می‌بارید و کودکان از پنجره به کوچه نگاه می‌کردند.";
pub const SECOND: &str = "پیرمرد کتاب کهنه را بست و گفت: «فردا بقیه‌ی داستان را می‌خوانیم.»";
pub const THIRD: &str = "صبح روز بعد، آفتاب بر کوه‌های دور می‌تابید و رودخانه پرآب شده بود.";

/// The parts of a zip file, put together
pub fn zipped(parts: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        // (a name given twice is refused by the writer: such a part is left out)
        if z.start_file(name.as_str(), SimpleFileOptions::default()).is_ok() {
            z.write_all(data).unwrap();
        }
    }
    z.finish().unwrap().into_inner()
}

pub fn unzipped(data: &[u8]) -> Vec<(String, Vec<u8>)> {
    let Ok(mut z) = zip::ZipArchive::new(Cursor::new(data)) else { return Vec::new() };
    (0..z.len())
        .filter_map(|i| {
            let f = z.by_index(i).ok()?;
            let name = f.name().ok()?.to_string();
            let mut b = Vec::new();
            f.take(8 * 1024 * 1024).read_to_end(&mut b).ok()?;
            Some((name, b))
        })
        .collect()
}

fn part(name: &str, text: String) -> (String, Vec<u8>) {
    (name.to_string(), text.into_bytes())
}

/// A Word file around the given body
pub fn docx_of(body: &str) -> Vec<u8> {
    zipped(&[
        part("[Content_Types].xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#.into()),
        part("_rels/.rels", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.into()),
        part("word/document.xml", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:v="urn:schemas-microsoft-com:vml"><w:body>{body}<w:sectPr/></w:body></w:document>"#)),
    ])
}

pub fn docx() -> Vec<u8> {
    docx_of(&format!(
        "<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/></w:rPr><w:t>{FIRST}</w:t></w:r></w:p>\
         <w:p><w:r><w:t xml:space=\"preserve\">{SECOND} </w:t></w:r><w:r><w:t>{THIRD}</w:t></w:r></w:p>\
         <w:tbl><w:tr><w:tc><w:p><w:r><w:t>نام</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>سال</w:t></w:r></w:p></w:tc></w:tr>\
         <w:tr><w:tc><w:p><w:r><w:t>گلنار</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>۱۳۴۵</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"
    ))
}

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

/// A PowerPoint file with one slide around each of the given text bodies
pub fn pptx_of(slides: &[&str]) -> Vec<u8> {
    let ids: String = (1..=slides.len()).map(|n| format!(r#"<p:sldId id="{}" r:id="rId{n}"/>"#, 255 + n)).collect();
    let rels: String = (1..=slides.len()).map(|n| format!(r#"<Relationship Id="rId{n}" Type="{R}/slide" Target="slides/slide{n}.xml"/>"#)).collect();
    let mut parts = vec![
        part("ppt/presentation.xml", format!(r#"<p:presentation xmlns:p="{P}" xmlns:r="{R}"><p:sldIdLst>{ids}</p:sldIdLst></p:presentation>"#)),
        part("ppt/_rels/presentation.xml.rels", format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#)),
    ];
    for (n, s) in slides.iter().enumerate() {
        parts.push(part(&format!("ppt/slides/slide{}.xml", n + 1),
            format!(r#"<p:sld xmlns:p="{P}" xmlns:a="{A}" xmlns:r="{R}"><p:cSld><p:spTree><p:sp><p:txBody>{s}</p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#)));
    }
    zipped(&parts)
}

pub fn pptx() -> Vec<u8> {
    pptx_of(&[
        &format!("<a:p><a:r><a:t>{FIRST}</a:t></a:r></a:p><a:p><a:pPr><a:buChar char=\"•\"/></a:pPr><a:r><a:t>{SECOND}</a:t></a:r></a:p>"),
        &format!("<a:p><a:r><a:t>{THIRD}</a:t></a:r></a:p><a:tbl><a:tr><a:tc><a:txBody><a:p><a:r><a:t>نام</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:p><a:r><a:t>سال</a:t></a:r></a:p></a:txBody></a:tc></a:tr></a:tbl>"),
    ])
}

/// An OpenDocument text around the given body
pub fn odt_of(body: &str) -> Vec<u8> {
    zipped(&[
        part("mimetype", "application/vnd.oasis.opendocument.text".into()),
        part("content.xml", format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"><office:body><office:text>{body}</office:text></office:body></office:document-content>"#)),
    ])
}

pub fn odt() -> Vec<u8> {
    odt_of(&format!("<text:h>عنوان</text:h><text:p>{FIRST}<text:line-break/>{SECOND}</text:p><text:p>{THIRD}<text:s text:c=\"3\"/><text:span>پایان</text:span></text:p>"))
}

/// An EPUB whose chapters are the given files, as other programs make them
pub fn epub_of(chapters: &[(&str, &str)]) -> Vec<u8> {
    let items: String = chapters.iter().enumerate().map(|(n, c)| format!(r#"<item id="c{n}" href="{}" media-type="application/xhtml+xml"/>"#, c.0.replace(' ', "%20"))).collect();
    let spine: String = (0..chapters.len()).map(|n| format!(r#"<itemref idref="c{n}"/>"#)).collect();
    let mut parts = vec![
        part("mimetype", "application/epub+zip".into()),
        part("META-INF/container.xml", r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.into()),
        part("OEBPS/content.opf", format!(r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><manifest>{items}</manifest><spine>{spine}</spine></package>"#)),
    ];
    parts.extend(chapters.iter().map(|(name, text)| part(&format!("OEBPS/{name}"), text.to_string())));
    zipped(&parts)
}

pub fn chapter(body: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.1//EN\" \"http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd\">\n<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>فصل</title><style>p {{ margin: 0 }}</style></head><body>{body}</body></html>")
}

pub fn epub() -> Vec<u8> {
    epub_of(&[
        ("text/one.xhtml", &chapter(&format!("<h1>فصل یکم</h1><p>{FIRST}</p><p>{SECOND}&nbsp;&laquo;پایان&raquo;</p>"))),
        ("text/chapter two.xhtml", &chapter(&format!("<blockquote><p>{THIRD}<br/>خط دوم</p></blockquote><ul><li>یک</li><li>دو</li></ul>"))),
    ])
}

pub fn fb2() -> Vec<u8> {
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><FictionBook xmlns=\"http://www.gribuser.ru/xml/fictionbook/2.0\"><description><title-info><book-title>کتاب</book-title></title-info></description><body><title><p>فصل یکم</p></title><section><p>{FIRST}</p><p>{SECOND}</p><poem><stanza><v>{THIRD}</v></stanza></poem></section></body><binary id=\"cover\">AAAA</binary></FictionBook>").into_bytes()
}

pub fn html() -> Vec<u8> {
    format!("<!DOCTYPE html>\n<html lang=\"fa\" dir=\"rtl\"><head><meta charset=\"utf-8\"><title>کتاب</title><script>var a = '<p>نه</p>';</script></head>\n<body><!-- یادداشت --><h1>فصل یکم</h1><p class=\"a>b\">{FIRST}</p><p>{SECOND}<br>خط دوم &amp; &#1605;&zwnj;&#x6cc;</p><div>{THIRD}</div></body></html>").into_bytes()
}

pub fn txt() -> Vec<u8> {
    format!("فصل یکم\n\n{FIRST}\n{SECOND}\n\n{THIRD}\nبیت نخست\tبیت دوم\n۱۳۴۵/۶/۷ و ۱۲٬۵۰۰ تومان (ص. ۱۲) [3]\n").into_bytes()
}

pub fn txt_utf16() -> Vec<u8> {
    let mut b = vec![0xff, 0xfe];
    b.extend(String::from_utf8(txt()).unwrap().encode_utf16().flat_map(u16::to_le_bytes));
    b
}

pub fn rtf() -> Vec<u8> {
    let body: String = FIRST.encode_utf16().map(|u| format!("\\u{}?", u as i16)).collect();
    format!("{{\\rtf1\\ansi\\deff0 {{\\fonttbl {{\\f0 Arial;}}}}\\f0 {body}\\par}}").into_bytes()
}

/// A sound file: the header written by hand, so a test can also write a wrong one
pub fn wav_of(format: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
    let frame = u32::from(channels) * u32::from(bits) / 8;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&format.to_le_bytes());
    b.extend_from_slice(&channels.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&rate.wrapping_mul(frame).to_le_bytes());
    b.extend_from_slice(&(frame as u16).to_le_bytes());
    b.extend_from_slice(&bits.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(data.len() as u32).to_le_bytes());
    b.extend_from_slice(data);
    b
}

pub fn wav() -> Vec<u8> {
    let tone: Vec<u8> = (0..2400).flat_map(|i| (((i as f32 * 0.05).sin() * 9000.0) as i16).to_le_bytes()).collect();
    wav_of(1, 1, 24000, 16, &tone)
}

/// The words of a PDF's page as pdf.js gives them: a header, lines from right to left, a footnote and the page's number
pub fn layout() -> Vec<(Vec<LayoutItem>, f64, f64, bool)> {
    let line = |s: &str, x0: f64, top: f64, x1: f64, size: f64| LayoutItem { s: s.to_string(), x0, top, x1, bot: top + size, size, rtl: true };
    (1..=6)
        .map(|n| {
            let mut items = vec![line("کتاب نمونه", 250.0, 30.0, 340.0, 9.0)];
            for (k, s) in [FIRST, SECOND, THIRD, FIRST, SECOND, THIRD].iter().enumerate() {
                let top = 90.0 + 22.0 * k as f64;
                let half = s.char_indices().filter(|c| c.1 == ' ').nth(4).map_or(0, |c| c.0);
                items.push(line(&s[..half], 300.0, top, 520.0, 12.0));
                items.push(line(&s[half..], 80.0, top, 298.0, 12.0));
            }
            items.push(line("۱) یادداشت پایین صفحه", 300.0, 700.0, 520.0, 8.0));
            items.push(line(&n.to_string(), 290.0, 790.0, 300.0, 9.0));
            (items, 595.0, 842.0, n == 4)
        })
        .collect()
}

/// The layout as the page sends it to the engine
pub fn layout_json() -> Vec<u8> {
    let pages: Vec<serde_json::Value> = layout()
        .iter()
        .map(|(items, w, h, images)| {
            let items: Vec<serde_json::Value> = items.iter().map(|i| serde_json::json!([i.s, i.x0, i.top, i.x1, i.bot, i.size, u8::from(i.rtl)])).collect();
            serde_json::json!({"w": w, "h": h, "images": images, "items": items})
        })
        .collect();
    serde_json::to_vec(&serde_json::json!({ "pages": pages })).unwrap()
}

/// A reader's corrections of one book, as the app keeps them
pub fn edits() -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({"paras": [[FIRST, [SECOND, THIRD]]], "words": [["کتاب", "دفتر"], ["کهنه", ""]]})).unwrap()
}

/// Every kind: its file name and the file
pub fn all() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("sample.docx", docx()),
        ("sample.pptx", pptx()),
        ("sample.odt", odt()),
        ("sample.epub", epub()),
        ("sample.fb2", fb2()),
        ("sample.html", html()),
        ("sample.txt", txt()),
        ("utf16.txt", txt_utf16()),
        ("sample.wav", wav()),
        ("layout.json", layout_json()),
        ("edits.json", edits()),
        ("words.typed", "سلام، کتاب خوب است. ketab khoob ast. نه نفر آمدند.\nکرمِ ابریشم".into()),
    ]
}

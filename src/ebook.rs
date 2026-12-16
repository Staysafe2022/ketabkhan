
use crate::pyre::*;
use std::io::Read;

const PART_LIMIT: u64 = 32 * 1024 * 1024;
const TOTAL_LIMIT: u64 = 96 * 1024 * 1024;
pub const MAX_PARAGRAPHS: usize = 2_000_000;
const MAX_XML_NODES: u32 = 1_000_000;
pub const MAX_ZIP_ENTRIES: usize = 5_000;
const MAX_FB2_BYTES: usize = 64 * 1024 * 1024;

pub fn xml_options<'a>(allow_dtd: bool) -> roxmltree::ParsingOptions<'a> {
    roxmltree::ParsingOptions { allow_dtd, nodes_limit: MAX_XML_NODES, ..Default::default() }
}

const MAX_XML_DEPTH: usize = 256;

pub fn too_deep(doc: &roxmltree::Document) -> bool {
    doc.descendants().any(|n| n.is_element() && n.ancestors().take(MAX_XML_DEPTH + 1).count() > MAX_XML_DEPTH)
}

fn part(z: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>, name: &str) -> Option<String> {
    let f = z.by_name(name).ok()?;
    let mut s = String::new();
    f.take(PART_LIMIT).read_to_string(&mut s).ok()?;
    Some(s)
}

fn xml_safe(html: &str) -> String {
    let named = [("&nbsp;", "&#160;"), ("&zwnj;", "&#8204;"), ("&zwj;", "&#8205;"), ("&lrm;", "&#8206;"), ("&rlm;", "&#8207;"),
                 ("&laquo;", "&#171;"), ("&raquo;", "&#187;"), ("&ndash;", "&#8211;"), ("&mdash;", "&#8212;"), ("&hellip;", "&#8230;"),
                 ("&lsquo;", "&#8216;"), ("&rsquo;", "&#8217;"), ("&ldquo;", "&#8220;"), ("&rdquo;", "&#8221;"), ("&shy;", "")];
    let mut s = html.to_string();
    for (a, b) in named {
        s = s.replace(a, b);
    }
    sub(r"&(?!#\d+;|#x[0-9A-Fa-f]+;|amp;|lt;|gt;|quot;|apos;)[A-Za-z][A-Za-z0-9]*;", "", &s)
}

const BLOCKS: &[&str] = &["p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "td", "th", "dd", "dt", "pre", "title", "subtitle", "v", "text-author"];

fn strip_doctype(xml: &str) -> String {
    // Strip <!DOCTYPE ...> (including internal [...] subsets) so allow_dtd: false cleanly parses
    // legitimate EPUB XHTML without ever executing XML entity expansion (Billion Laughs / XXE).
    let b = xml.as_bytes();
    let mut out = String::with_capacity(xml.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'<' && i + 9 <= b.len() && b[i..i + 9].eq_ignore_ascii_case(b"<!doctype") {
            i += 9;
            let mut bracket_depth = 0usize;
            let mut quote: u8 = 0;
            while i < b.len() {
                let c = b[i];
                i += 1;
                if quote != 0 {
                    if c == quote { quote = 0; }
                } else if c == b'"' || c == b'\'' {
                    quote = c;
                } else if c == b'[' {
                    bracket_depth += 1;
                } else if c == b']' && bracket_depth > 0 {
                    bracket_depth -= 1;
                } else if c == b'>' && bracket_depth == 0 {
                    break;
                }
            }
            continue;
        }
        let ch = xml[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn blocks(xml: &str) -> Vec<String> {
    let opt = xml_options(false);
    let safe = xml_safe(&strip_doctype(xml));
    let Ok(doc) = roxmltree::Document::parse_with_options(&safe, opt) else { return Vec::new() };
    if too_deep(&doc) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for n in doc.descendants().filter(|n| n.is_element() && BLOCKS.contains(&n.tag_name().name())) {
        let mut t = String::new();
        for d in n.descendants() {
            if d.is_element() && ["br"].contains(&d.tag_name().name()) {
                t.push(' ');
            } else if d.is_text() && !d.ancestors().any(|a| a.is_element() && ["script", "style", "rt"].contains(&a.tag_name().name())) {
                let inner = d.ancestors().take_while(|a| *a != n).any(|a| a.is_element() && BLOCKS.contains(&a.tag_name().name()));
                if !inner {
                    t.push_str(d.text().unwrap_or(""));
                }
            }
        }
        let t = split_ws(&t).join(" ");
        if !t.is_empty() {
            out.push(t);
            if out.len() >= MAX_PARAGRAPHS {
                break;
            }
        }
    }
    out
}

pub fn epub_paragraphs(data: &[u8]) -> Result<Vec<String>, String> {
    let bad = || "این کتاب EPUB باز نشد. شاید خراب باشد.".to_string();
    let too_big = || "این کتاب EPUB خیلی بزرگ است.".to_string();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|_| bad())?;
    if z.len() > MAX_ZIP_ENTRIES {
        return Err(too_big());
    }
    let container = part(&mut z, "META-INF/container.xml").ok_or_else(bad)?;
    let c = roxmltree::Document::parse_with_options(&container, xml_options(false)).map_err(|_| bad())?;
    let opf_path = c.descendants().find(|n| n.tag_name().name() == "rootfile").and_then(|n| n.attribute("full-path")).ok_or_else(bad)?.to_string();
    let base = opf_path.rsplit_once('/').map(|(d, _)| format!("{d}/")).unwrap_or_default();
    let opf = part(&mut z, &opf_path).ok_or_else(bad)?;
    let o = roxmltree::Document::parse_with_options(&opf, xml_options(false)).map_err(|_| bad())?;
    let items: Vec<(String, String)> = o
        .descendants()
        .filter(|n| n.tag_name().name() == "item")
        .filter_map(|n| Some((n.attribute("id")?.to_string(), n.attribute("href")?.to_string())))
        .collect();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let by_id: std::collections::HashMap<&str, &str> = items.iter().rev().map(|i| (i.0.as_str(), i.1.as_str())).collect();
    let mut used: u64 = 0;
    let mut out = Vec::new();
    for r in o.descendants().filter(|n| n.tag_name().name() == "itemref") {
        let Some(href) = r.attribute("idref").and_then(|id| by_id.get(id)) else { continue };
        if href.len().saturating_add(base.len()) > 4096 { return Err(too_big()); }
        let mut path: Vec<&str> = Vec::new();
        let full = format!("{base}{}", href.split('#').next().unwrap_or(""));
        for seg in full.split('/') {
            match seg {
                ".." => {
                    path.pop();
                }
                "" | "." => {}
                s => path.push(s),
            }
        }
        let name = percent_decode(&path.join("/"));
        if !seen.insert(name.clone()) {
            continue;
        }
        if let Some(x) = part(&mut z, &name) {
            used += x.len() as u64;
            out.extend(blocks(&x));
            if used > TOTAL_LIMIT || out.len() >= MAX_PARAGRAPHS {
                return Err(too_big());
            }
        }
    }
    if out.is_empty() {
        return Err("در این کتاب EPUB متنی پیدا نشد.".into());
    }
    Ok(out)
}

pub fn fb2_paragraphs(data: &[u8]) -> Result<Vec<String>, String> {
    if data.len() > MAX_FB2_BYTES {
        return Err("این کتاب FB2 خیلی بزرگ است.".into());
    }
    let text = String::from_utf8_lossy(data);
    let body: String = findall(r"(?s)<body[^>]*>.*?</body>", &text).join("\n");
    let out = blocks(&format!("<fb>{body}</fb>"));
    if out.is_empty() {
        return Err("در این کتاب FB2 متنی پیدا نشد.".into());
    }
    if out.len() >= MAX_PARAGRAPHS {
        return Err("این کتاب FB2 خیلی بزرگ است.".into());
    }
    Ok(out)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() {
            if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Write an accessible, reflowable EPUB 3 file (RTL when `rtl` is true) from page headings and paragraphs.
pub fn write_epub(title: &str, lang: &str, rtl: bool, pages: &[(String, Vec<String>)], out_path: &std::path::Path) -> Result<(), String> {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    let file = std::fs::File::create(out_path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(file);
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    z.start_file("mimetype", stored).map_err(|e| e.to_string())?;
    z.write_all(b"application/epub+zip").map_err(|e| e.to_string())?;

    z.start_file("META-INF/container.xml", deflated).map_err(|e| e.to_string())?;
    z.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"#,
    ).map_err(|e| e.to_string())?;

    z.start_file("OEBPS/style.css", deflated).map_err(|e| e.to_string())?;
    z.write_all(
        br#"body { margin: 1.2em; line-height: 1.9; font-size: 1em; }
h1, h2 { line-height: 1.5; margin: 1em 0 0.6em; }
p { margin: 0 0 0.85em; text-align: justify; }
"#,
    ).map_err(|e| e.to_string())?;

    let dir = if rtl { "rtl" } else { "ltr" };
    let esc_title = xml_escape(title);
    let esc_lang = xml_escape(if lang.is_empty() { "fa" } else { lang });

    let mut manifest_items = String::from(
        "    <item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n    <item id=\"css\" href=\"style.css\" media-type=\"text/css\"/>\n",
    );
    let mut spine_items = String::new();
    let mut nav_items = String::new();

    for (idx, (heading, paras)) in pages.iter().enumerate() {
        let num = idx + 1;
        let fname = format!("p{num:04}.xhtml");
        let id = format!("p{num:04}");
        let esc_head = xml_escape(heading);
        manifest_items.push_str(&format!("    <item id=\"{id}\" href=\"{fname}\" media-type=\"application/xhtml+xml\"/>\n"));
        spine_items.push_str(&format!("    <itemref idref=\"{id}\"/>\n"));
        nav_items.push_str(&format!("      <li><a href=\"{fname}\">{esc_head}</a></li>\n"));

        let mut xhtml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"{esc_lang}\" lang=\"{esc_lang}\" dir=\"{dir}\">\n<head>\n  <meta charset=\"UTF-8\"/>\n  <title>{esc_head} - {esc_title}</title>\n  <link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/>\n</head>\n<body>\n  <section aria-label=\"{esc_head}\">\n    <h2>{esc_head}</h2>\n"
        );
        for p in paras {
            xhtml.push_str("    <p>");
            xhtml.push_str(&xml_escape(p));
            xhtml.push_str("</p>\n");
        }
        xhtml.push_str("  </section>\n</body>\n</html>\n");
        z.start_file(format!("OEBPS/{fname}"), deflated).map_err(|e| e.to_string())?;
        z.write_all(xhtml.as_bytes()).map_err(|e| e.to_string())?;
    }

    let nav_title = if rtl { "فهرست" } else { "Contents" };
    let nav_xhtml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"{esc_lang}\" lang=\"{esc_lang}\" dir=\"{dir}\">\n<head>\n  <meta charset=\"UTF-8\"/>\n  <title>{nav_title}</title>\n  <link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/>\n</head>\n<body>\n  <nav epub:type=\"toc\" id=\"toc\">\n    <h1>{esc_title}</h1>\n    <ol>\n{nav_items}    </ol>\n  </nav>\n</body>\n</html>\n"
    );
    z.start_file("OEBPS/nav.xhtml", deflated).map_err(|e| e.to_string())?;
    z.write_all(nav_xhtml.as_bytes()).map_err(|e| e.to_string())?;

    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"bookid\">\n  <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n    <dc:identifier id=\"bookid\">urn:khana:export</dc:identifier>\n    <dc:title>{esc_title}</dc:title>\n    <dc:language>{esc_lang}</dc:language>\n    <meta property=\"dcterms:modified\">2026-01-01T00:00:00Z</meta>\n  </metadata>\n  <manifest>\n{manifest_items}  </manifest>\n  <spine page-progression-direction=\"{dir}\">\n{spine_items}  </spine>\n</package>\n"
    );
    z.start_file("OEBPS/content.opf", deflated).map_err(|e| e.to_string())?;
    z.write_all(opf.as_bytes()).map_err(|e| e.to_string())?;
    z.finish().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epub_write_and_read_roundtrip() {
        let dir = std::env::temp_dir().join(format!("khana-epub-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test.epub");
        let pages = vec![
            ("صفحه ۱".to_string(), vec!["ماهی سیاه کوچولو و <مادرش>".to_string(), "خط دوم کتاب.".to_string()]),
            ("صفحه ۲".to_string(), vec!["ادامهٔ داستان".to_string()]),
        ];
        write_epub("کتاب آزمایشی", "fa", true, &pages, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes.as_slice())).unwrap();
        let first = z.by_index(0).unwrap();
        assert_eq!(first.name().unwrap().as_ref(), "mimetype");
        assert_eq!(first.compression(), zip::CompressionMethod::Stored);
        drop(first);
        let opf = part(&mut z, "OEBPS/content.opf").unwrap();
        let doc = roxmltree::Document::parse_with_options(&opf, xml_options(false)).unwrap();
        assert!(opf.contains("page-progression-direction=\"rtl\""));
        assert_eq!(doc.descendants().find(|n| n.has_tag_name("title")).and_then(|n| n.text()), Some("کتاب آزمایشی"));
        let paras = epub_paragraphs(&bytes).unwrap();
        assert!(paras.iter().any(|p| p.contains("ماهی سیاه کوچولو و <مادرش>")));
        assert!(paras.iter().any(|p| p.contains("ادامهٔ داستان")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}




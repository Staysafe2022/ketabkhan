//! Files of every kind the app opens. Good ones must give their text: whole, once, in order, and with no words run together.
//! Damaged ones may be refused or give what is left of their text, but they must end in good time and without a panic.

mod samples;

use khana::doc::{open_document, Engines, Opts};
use samples::damage::{damage, large, Rng};
use samples::{chapter, docx_of, epub_of, odt_of, pptx_of, FIRST, SECOND, THIRD};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

fn text(name: &str, data: &[u8]) -> Result<Vec<String>, String> {
    let d = open_document(name, data, Arc::new(Engines { ocr: None, translate: None }))?;
    let o = Opts { translate: false, ..Opts::default() };
    Ok((1..=d.n_pages).flat_map(|n| d.page_text(n, o)).collect())
}

/// Every case is tried, and all that went wrong is told at once
fn check(cases: Vec<(&str, &str, Vec<u8>, Vec<String>)>) {
    let mut wrong = Vec::new();
    for (what, name, data, want) in cases {
        match text(name, &data) {
            Ok(got) if got == want => {}
            got => wrong.push(format!("{what} ({name})\n     want {want:?}\n      got {got:?}")),
        }
    }
    assert!(wrong.is_empty(), "\n{}\n", wrong.join("\n"));
}

fn lines(l: &[&str]) -> Vec<String> {
    l.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_plain_samples_are_read_whole() {
    check(vec![
        ("paragraphs and a table", "a.docx", samples::docx(), lines(&[FIRST, &format!("{SECOND} {THIRD}"), "نام | سال", "گلنار | ۱۳۴۵"])),
        ("two slides", "a.pptx", samples::pptx(), lines(&[FIRST, SECOND, THIRD, "نام | سال"])),
        ("heading, line break, spaces", "a.odt", samples::odt(), lines(&["عنوان", &format!("{FIRST} {SECOND}"), &format!("{THIRD} پایان")])),
        ("two chapters", "a.epub", samples::epub(), lines(&["فصل یکم", FIRST, &format!("{SECOND} «پایان»"), &format!("{THIRD} خط دوم"), "یک", "دو"])),
        ("section and verse", "a.fb2", samples::fb2(), lines(&["فصل یکم", FIRST, SECOND, THIRD])),
        ("comment, script, entities", "a.html", samples::html(), lines(&["فصل یکم", FIRST, SECOND, "خط دوم & می", THIRD])),
    ]);
}

#[test]
fn word_files() {
    let p = |s: &str| format!("<w:p><w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r></w:p>");
    let cell = |s: &str| format!("<w:tc><w:tcPr/>{s}</w:tc>");
    let table = |rows: &[&str]| format!("<w:tbl><w:tblPr/>{}</w:tbl>", rows.iter().map(|r| format!("<w:tr>{r}</w:tr>")).collect::<String>());
    let shape = |s: &str| format!("<mc:AlternateContent><mc:Choice Requires=\"wps\"><wps:txbx><w:txbxContent>{s}</w:txbxContent></wps:txbx></mc:Choice><mc:Fallback><v:textbox><w:txbxContent>{s}</w:txbxContent></v:textbox></mc:Fallback></mc:AlternateContent>");
    let w = |body: &str| docx_of(body);
    check(vec![
        ("a line break or a tab parts two words", "a.docx", w("<w:p><w:r><w:t>خانه‌ی</w:t><w:br/><w:t>بزرگ</w:t></w:r><w:r><w:tab/><w:t>ما</w:t><w:cr/><w:t>اینجاست.</w:t></w:r></w:p>"), lines(&["خانه‌ی بزرگ ما اینجاست."])),
        ("tab stops are no text", "a.docx", w(&format!("<w:p><w:pPr><w:tabs><w:tab w:val=\"left\" w:pos=\"720\"/></w:tabs></w:pPr><w:r><w:t>{FIRST}</w:t></w:r></w:p>")), lines(&[FIRST])),
        ("a word in two pieces stays one", "a.docx", w("<w:p><w:r><w:t>کتاب</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>خانه‌ی شهر بزرگ است.</w:t></w:r></w:p>"), lines(&["کتابخانه‌ی شهر بزرگ است."])),
        ("two paragraphs in one cell", "a.docx", w(&table(&[&format!("{}{}", cell(&format!("{}{}", p("نام"), p("کتاب"))), cell(&p("سال")))])), lines(&["نام کتاب | سال"])),
        ("a table in a table is read once", "a.docx", w(&table(&[&format!("{}{}", cell(&p("میوه")), cell(&format!("{}{}", table(&[&format!("{}{}", cell(&p("سیب")), cell(&p("انار")))]), p(""))))])), lines(&["میوه | سیب | انار"])),
        ("a page laid out in one cell", "a.docx", w(&table(&[&cell(&format!("{}{}", p(FIRST), p(SECOND)))])), lines(&[FIRST, SECOND])),
        ("a content control", "a.docx", w(&format!("<w:sdt><w:sdtPr/><w:sdtContent>{}</w:sdtContent></w:sdt>{}", p(FIRST), p(SECOND))), lines(&[FIRST, SECOND])),
        ("a text box is read once, after its paragraph", "a.docx", w(&format!("<w:p><w:r><w:t>{FIRST}</w:t></w:r><w:r>{}</w:r></w:p>{}", shape(&format!("{}{}", p(SECOND), p("پایان کادر."))), p(THIRD))), lines(&[FIRST, SECOND, "پایان کادر.", THIRD])),
        ("tracked changes: what was put in, not what was taken out or moved away", "a.docx", w("<w:p><w:r><w:t xml:space=\"preserve\">باران </w:t></w:r><w:ins><w:r><w:t xml:space=\"preserve\">تند </w:t></w:r></w:ins><w:del><w:r><w:delText>آرام </w:delText></w:r></w:del><w:moveFrom><w:r><w:t>دیروز </w:t></w:r></w:moveFrom><w:r><w:t>می‌بارید.</w:t></w:r></w:p>"), lines(&["باران تند می‌بارید."])),
        ("a field's code is no text", "a.docx", w("<w:p><w:r><w:fldChar/><w:instrText> TOC \\o </w:instrText></w:r><w:r><w:t>فهرست داستان‌ها</w:t></w:r></w:p>"), lines(&["فهرست داستان‌ها"])),
    ]);
}

#[test]
fn powerpoint_files() {
    check(vec![
        ("a line break parts two words", "a.pptx", pptx_of(&["<a:p><a:r><a:t>خانه‌ی</a:t></a:r><a:br/><a:r><a:t>بزرگ ما اینجاست.</a:t></a:r></a:p>"]), lines(&["خانه‌ی بزرگ ما اینجاست."])),
        ("the slide's number and date are not its text", "a.pptx", pptx_of(&[&format!("<a:p><a:r><a:t>{FIRST}</a:t></a:r></a:p><a:p><a:fld type=\"slidenum\"><a:t>۷</a:t></a:fld></a:p><a:p><a:fld type=\"datetime1\"><a:t>۱۴۰۵/۱۰/۳</a:t></a:fld></a:p>")]), lines(&[FIRST])),
        ("two ways to draw one shape are one text", "a.pptx", pptx_of(&[&format!("<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice Requires=\"p14\"><a:p><a:r><a:t>{FIRST}</a:t></a:r></a:p></mc:Choice><mc:Fallback><a:p><a:r><a:t>{FIRST}</a:t></a:r></a:p></mc:Fallback></mc:AlternateContent>")]), lines(&[FIRST])),
    ]);
}

#[test]
fn open_document_files() {
    let deleted = format!("<text:tracked-changes><text:changed-region><text:deletion><text:p>{SECOND}</text:p></text:deletion></text:changed-region></text:tracked-changes>");
    check(vec![
        ("deleted text is not read", "a.odt", odt_of(&format!("{deleted}<text:p>{FIRST}</text:p>")), lines(&[FIRST])),
        ("a comment is not read", "a.odt", odt_of("<text:p>باران آرام<office:annotation><text:p>این را عوض کن</text:p></office:annotation> می‌بارید.</text:p>"), lines(&["باران آرام می‌بارید."])),
        ("a footnote's number is not glued to the word", "a.odt", odt_of(&format!("<text:p>باران آرام<text:note><text:note-citation>1</text:note-citation><text:note-body><text:p>{SECOND}</text:p></text:note-body></text:note> می‌بارید.</text:p>")), lines(&["باران آرام می‌بارید.", SECOND])),
    ]);
}

#[test]
fn epub_files() {
    let ch = |body: &str| chapter(body);
    let one = |body: &str| epub_of(&[("a.xhtml", &ch(body))]);
    let utf16: Vec<u8> = [0xff, 0xfe].into_iter().chain(ch(&format!("<p>{SECOND}</p>")).replace("utf-8", "utf-16").encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let with = |file: &str, data: Vec<u8>| {
        let mut parts = samples::unzipped(&epub_of(&[("a.xhtml", &ch(&format!("<p>{FIRST}</p>"))), ("b.xhtml", ""), ("c.xhtml", &ch(&format!("<p>{THIRD}</p>")))]));
        parts.iter_mut().find(|p| p.0.ends_with(file)).unwrap().1 = data;
        samples::zipped(&parts)
    };
    let without: Vec<_> = samples::unzipped(&with("b.xhtml", Vec::new())).into_iter().filter(|p| !p.0.ends_with("b.xhtml")).collect();
    check(vec![
        ("paragraphs made with div", "a.epub", one(&format!("<div class=\"t\"><div>{FIRST}</div><div><span>{SECOND}</span></div></div>")), lines(&[FIRST, SECOND])),
        ("text around the blocks stays, in order", "a.epub", one(&format!("{FIRST}<p>{SECOND}</p>{THIRD}")), lines(&[FIRST, SECOND, THIRD])),
        ("a list in a list, in order", "a.epub", one("<ul><li>میوه‌ها<ul><li>سیب</li><li>انار</li></ul>و دیگر هیچ</li></ul>"), lines(&["میوه‌ها", "سیب", "انار", "و دیگر هیچ"])),
        ("a quotation around paragraphs", "a.epub", one(&format!("<blockquote><p>{FIRST}</p><p>{SECOND}</p></blockquote>")), lines(&[FIRST, SECOND])),
        ("a word in two pieces stays one", "a.epub", one("<p><b>کتاب</b>خانه‌ی شهر بزرگ است.</p>"), lines(&["کتابخانه‌ی شهر بزرگ است."])),
        ("reading help above a word is not read", "a.epub", one("<p>باران <ruby>آرام<rt>آهسته</rt></ruby> می‌بارید.</p>"), lines(&["باران آرام می‌بارید."])),
        ("tags left open, a bare «&»", "a.epub", epub_of(&[("a.xhtml", &ch(&format!("<p>{FIRST}</p>"))), ("b.xhtml", "<html><head><title>ب</title></head><body><p>باران <img src=a>آرام می‌بارید.<br>هوا سرد است.<p>نان & پنیر</body></html>")]), lines(&[FIRST, "باران آرام می‌بارید.", "هوا سرد است.", "نان & پنیر"])),
        ("a chapter in UTF-16", "a.epub", with("b.xhtml", utf16), lines(&[FIRST, SECOND, THIRD])),
        ("a chapter with one wrong byte", "a.epub", with("b.xhtml", [ch(&format!("<p>{SECOND}</p>")).as_bytes(), b"<!-- \xff -->"].concat()), lines(&[FIRST, SECOND, THIRD])),
        ("a chapter that is not in the file is told, not left out", "a.epub", samples::zipped(&without), lines(&[FIRST, "[این بخش از کتاب خراب است و خوانده نشد.]", THIRD])),
    ]);
}

#[test]
fn html_files() {
    let page = |s: &str| format!("<html><head><title>کتاب</title></head><body>{s}</body></html>").into_bytes();
    check(vec![
        ("a head that is never closed", "a.html", format!("<html><head><meta charset=utf-8><title>کتاب</title><body><p>{FIRST}</p></body></html>").into_bytes(), lines(&[FIRST])),
        ("cells are not run together", "a.html", page("<table><tr><th>نام</th><th>سال</th></tr><tr><td>گلنار</td><td>۱۳۴۵</td></tr></table>"), lines(&["نام | سال", "گلنار | ۱۳۴۵"])),
        ("the end of a line in the file does not end a sentence", "a.html", page(&format!("<p>{}</p>", FIRST.replace(" و ", "\n   و\r\n"))), lines(&[FIRST])),
        ("lines set as they are", "a.html", page("<pre>بیت نخست\nبیت دوم</pre>"), lines(&["بیت نخست", "بیت دوم"])),
        ("«less than» is no tag", "a.html", page("<p>عدد ۵ < ۷ است و ۹ > ۸ هم هست.</p>"), lines(&["عدد ۵ < ۷ است و ۹ > ۸ هم هست."])),
        ("a list of words and their meanings", "a.html", page("<dl><dt>باران</dt><dd>آبی که از ابر می‌بارد</dd></dl>"), lines(&["باران", "آبی که از ابر می‌بارد"])),
        ("an old page in windows-1256", "a.html", cp1256("<html><head><meta http-equiv=\"Content-Type\" content=\"text/html; charset=windows-1256\"></head><body><p>پيرمرد کتاب کهنه را بست و گفت: برويم.</p></body></html>"), lines(&["پیرمرد کتاب کهنه را بست و گفت: برویم."])),
    ]);
}

/// Text as old Windows programs in Iran saved it
fn cp1256(s: &str) -> Vec<u8> {
    const LETTERS: &[(char, u8)] = &[
        ('پ', 0x81), ('چ', 0x8d), ('ژ', 0x8e), ('گ', 0x90), ('ک', 0x98), ('\u{200c}', 0x9d), ('،', 0xa1), ('»', 0xbb), ('«', 0xab), ('؟', 0xbf), ('ء', 0xc1), ('آ', 0xc2), ('أ', 0xc3),
        ('ا', 0xc7), ('ب', 0xc8), ('ة', 0xc9), ('ت', 0xca), ('ث', 0xcb), ('ج', 0xcc), ('ح', 0xcd), ('خ', 0xce), ('د', 0xcf), ('ذ', 0xd0), ('ر', 0xd1), ('ز', 0xd2), ('س', 0xd3), ('ش', 0xd4),
        ('ص', 0xd5), ('ض', 0xd6), ('ط', 0xd8), ('ظ', 0xd9), ('ع', 0xda), ('غ', 0xdb), ('ف', 0xdd), ('ق', 0xde), ('ك', 0xdf), ('ل', 0xe1), ('م', 0xe3), ('ن', 0xe4), ('ه', 0xe5), ('و', 0xe6), ('ي', 0xed),
    ];
    s.chars().map(|c| if c.is_ascii() { c as u8 } else { LETTERS.iter().find(|l| l.0 == c).unwrap_or_else(|| panic!("{c} is not in the table")).1 }).collect()
}

#[test]
fn text_files() {
    let book = format!("{FIRST}\n{SECOND}\r\n\r\n{THIRD}");
    let want = lines(&[FIRST, SECOND, THIRD]);
    let units = |le: bool| -> Vec<u8> { std::iter::once(0xfeff).chain(book.encode_utf16()).flat_map(|u| if le { u.to_le_bytes() } else { u.to_be_bytes() }).collect() };
    check(vec![
        ("UTF-8", "a.txt", book.clone().into_bytes(), want.clone()),
        ("UTF-8 with its mark", "a.txt", [b"\xef\xbb\xbf", book.as_bytes()].concat(), want.clone()),
        ("UTF-16", "a.txt", units(true), want.clone()),
        ("UTF-16, the other way round", "a.txt", units(false), want.clone()),
        ("lines ended as on old Macs", "a.txt", format!("{FIRST}\r{SECOND}\r\r{THIRD}").into_bytes(), want.clone()),
        ("windows-1256", "a.txt", cp1256("پيرمرد کتاب کهنه را بست و گفت: «برويم، ديگر دير است.»\nچرا نمي\u{200c}آيد؟"), lines(&["پیرمرد کتاب کهنه را بست و گفت: «برویم، دیگر دیر است.»", "چرا نمی‌آید؟"])),
        ("UTF-8 with a few wrong bytes keeps the rest", "a.txt", [FIRST.as_bytes(), b"\n\xff\xfe\n", SECOND.as_bytes()].concat(), lines(&[FIRST, SECOND])),
    ]);
}

#[test]
fn sound_files() {
    use khana::audio::read_wav;
    let dir = std::env::temp_dir().join(format!("khana-sounds-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let read = |data: Vec<u8>| {
        let p = dir.join("a.wav");
        std::fs::write(&p, data).unwrap();
        read_wav(&p)
    };
    let half = [(0.5f32 * 32768.0) as i16; 480];
    let int16: Vec<u8> = half.iter().flat_map(|s| s.to_le_bytes()).collect();
    let good = [
        ("16 bits", samples::wav_of(1, 1, 24000, 16, &int16)),
        ("8 bits", samples::wav_of(1, 1, 24000, 8, &[192; 480])),
        ("24 bits", samples::wav_of(1, 1, 24000, 24, &[0, 0, 0x40].repeat(480))),
        ("32 bits", samples::wav_of(1, 1, 24000, 32, &(1i32 << 30).to_le_bytes().repeat(480))),
        ("32 bits, floating", samples::wav_of(3, 1, 24000, 32, &0.5f32.to_le_bytes().repeat(480))),
        ("two channels", samples::wav_of(1, 2, 24000, 16, &[int16.clone(), int16.clone()].concat())),
    ];
    for (what, data) in good {
        let (a, rate) = read(data).unwrap();
        assert_eq!((a.len(), rate), (480, 24000), "{what}");
        assert!(a.iter().all(|s| (s - 0.5).abs() < 0.001), "{what}: {}", a[0]);
    }
    // a header that promises four gigabytes, and a recording cut short: what is there is read, and nothing is made up
    for promised in [u32::MAX, u32::MAX - 1, 962] {
        let mut long = samples::wav_of(1, 1, 24000, 16, &int16);
        long[40..44].copy_from_slice(&promised.to_le_bytes());
        assert_eq!(read(long).map(|r| r.0.len()), Ok(480), "{promised} bytes promised");
    }
    let whole = samples::wav_of(1, 2, 24000, 16, &int16);
    assert_eq!(read(whole[..whole.len() - 5].to_vec()).map(|r| r.0.len()), Ok(238));
    // headers that cannot be: an error, not a crash
    for (channels, rate, bits) in [(1, 24000, 0), (0, 24000, 16), (1, 0, 16), (1, 24000, 65535), (65535, 24000, 16)] {
        let _ = read(samples::wav_of(1, channels, rate, bits, &int16));
        assert!(rate > 0 || read(samples::wav_of(1, channels, rate, bits, &int16)).is_err(), "a sound of no samples a second");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

// ------------------------------------------------------------------------------------------------------------- damaged files

/// (what was done to it, its file name, the file)
type Case = (String, String, Vec<u8>);

type ActiveSlots = Arc<Vec<Mutex<Option<(String, Instant)>>>>;
type ZipParts = Vec<(String, Vec<u8>)>;

/// Every case goes through the engine as in the app, on threads with the small stack of an Android app. None may panic, and each must
/// end within the limit: far more than any needs, so that a slow machine is not taken for a file without an end.
fn all_end_without_a_panic(cases: Vec<Case>, limit: Duration) {
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(2, 6);
    let total = cases.len();
    let left = Arc::new(Mutex::new(cases.into_iter()));
    let now: ActiveSlots = Arc::new((0..threads).map(|_| Mutex::new(None)).collect());
    let (tell, told) = mpsc::channel::<Option<String>>();
    for t in 0..threads {
        let (left, now, tell) = (left.clone(), now.clone(), tell.clone());
        let work = move || {
            let engines = samples::app::engines();
            let tmp = std::env::temp_dir().join(format!("khana-damaged-{}-{:?}", std::process::id(), std::thread::current().id()));
            std::fs::create_dir_all(&tmp).unwrap();
            loop {
                let Some((what, name, data)) = left.lock().unwrap().next() else { break };
                *now[t].lock().unwrap() = Some((format!("{name}, {what}, {} bytes", data.len()), Instant::now()));
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| samples::app::run(&name, &data, &engines, &tmp)));
                *now[t].lock().unwrap() = None;
                let said = |e: Box<dyn std::any::Any + Send>| e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                let _ = tell.send(r.err().map(|e| format!("a panic: {name}, {what}: {}", said(e))));
            }
            let _ = std::fs::remove_dir_all(&tmp);
        };
        std::thread::Builder::new().stack_size(1 << 20).spawn(work).unwrap();
    }
    drop(tell);
    let mut panics = Vec::new();
    let mut ended = 0;
    while ended < total {
        match told.recv_timeout(Duration::from_millis(200)) {
            Ok(panic) => {
                ended += 1;
                panics.extend(panic);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                for at_work in now.iter() {
                    if let Some((what, since)) = at_work.lock().unwrap().as_ref() {
                        assert!(since.elapsed() < limit, "does not end: {what}");
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("the threads stopped after {ended} of {total} files"),
        }
    }
    assert!(panics.is_empty(), "{} of {total}:\n{}", panics.len(), panics.join("\n"));
}

const SMALL: Duration = Duration::from_secs(30);
const LARGE: Duration = Duration::from_secs(120);

fn case(what: String, name: &str, data: Vec<u8>) -> Case {
    (what, name.to_string(), data)
}

#[test]
fn files_cut_short() {
    let mut cases = Vec::new();
    for (name, data) in samples::all() {
        cases.extend((0..60).map(|k| case(format!("cut after {k} of 60 parts"), name, data[..data.len() * k / 60].to_vec())));
        cases.extend([1, 2, 3, 5, 22].map(|k| case(format!("without its last {k} bytes"), name, data[..data.len().saturating_sub(k)].to_vec())));
    }
    all_end_without_a_panic(cases, SMALL);
}

#[test]
fn zip_files_with_a_part_that_is_missing_or_wrong() {
    let mut cases = Vec::new();
    for (name, data) in samples::all().into_iter().filter(|(n, _)| ["docx", "pptx", "odt", "epub"].iter().any(|e| n.ends_with(e))) {
        let parts = samples::unzipped(&data);
        assert!(parts.len() > 1, "{name}");
        for i in 0..parts.len() {
            let mut with = |what: &str, change: &dyn Fn(&mut ZipParts)| {
                let mut p = parts.clone();
                change(&mut p);
                cases.push(case(format!("{} {what}", parts[i].0), name, samples::zipped(&p)));
            };
            with("missing", &|p| drop(p.remove(i)));
            with("empty", &|p| p[i].1.clear());
            with("cut in half", &|p| { let n = p[i].1.len() / 2; p[i].1.truncate(n); });
            with("nothing but zeros", &|p| p[i].1.fill(0));
            with("not XML", &|p| p[i].1 = b"\x89PNG\r\n\x1a\n".repeat(50));
            with("another part's content", &|p| p[i].1 = p[(i + 1) % p.len()].1.clone());
            with("under another name", &|p| p[i].0 = "../../x".into());
        }
    }
    all_end_without_a_panic(cases, SMALL);
}

/// The first changes of the fuzzer, the same ones each time; examples/fuzz_parsers.rs goes on for as long as it is given
#[test]
fn files_damaged_at_random() {
    let mut cases = Vec::new();
    for (k, (name, data)) in samples::all().into_iter().enumerate() {
        for n in 0..150u64 {
            let start = ((k as u64 + 1) << 32 ^ n).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            cases.push(case(format!("changed at random, start {start:#x}"), name, damage(&mut Rng::new(start), name, &data)));
        }
    }
    all_end_without_a_panic(cases, SMALL);
}

/// Old Word and RTF files go through a tool of the Mac
#[cfg(target_os = "macos")]
#[test]
fn damaged_rtf_files() {
    assert_eq!(text("a.rtf", &samples::rtf()), Ok(lines(&[FIRST])));
    let since = Instant::now();
    for n in 0..60 {
        let _ = text("a.rtf", &damage(&mut Rng::new(n * 7919), "a.rtf", &samples::rtf()));
    }
    assert!(since.elapsed() < LARGE, "{:?}", since.elapsed());
}

#[test]
fn large_and_hostile_files() {
    all_end_without_a_panic(large().into_iter().map(|(name, data)| case("large".into(), &name, data)).collect(), LARGE);
}

/// A reader is told in Persian why a file does not open, and no empty book is shown in its place
#[test]
fn files_without_a_text_say_so() {
    let persian = |s: &str| s.chars().filter(|c| ('\u{600}'..='\u{6ff}').contains(c)).count() > 10;
    let mut wrong = Vec::new();
    for name in ["a.docx", "a.pptx", "a.odt", "a.epub", "a.fb2", "a.html", "a.txt", "a.rtf", "a.doc", "a.xyz", "a"] {
        for (what, data) in [("empty", Vec::new()), ("zeros", vec![0; 500]), ("spaces", vec![b' '; 500]), ("a picture", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec()), ("an empty zip", samples::zipped(&[]))] {
            match text(name, &data) {
                Err(e) if persian(&e) => {}
                got => wrong.push(format!("{name}, {what}: {got:?}")),
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}\n", wrong.join("\n"));
}

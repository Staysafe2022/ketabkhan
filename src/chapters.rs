//! Chapters of a book, for an audiobook file the player can jump through: read from the book's printed table of contents
//! («فهرست» page: «نویسنده/ عنوان/ ۴۳۵ - …» or «عنوان ...... ۱۲»), placed on the PDF's own pages by finding
//! each chapter's words at the top of the page its printed number points to (printed numbers often start far from 1).

use crate::pyre::rx;

#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    pub page: usize,
    pub title: String,
}

/// The title of the part before the first chapter (title page, contents, foreword).
pub const FRONT: &str = "آغاز کتاب";

fn digit(c: char) -> Option<u32> {
    match c {
        '0'..='9' => c.to_digit(10),
        '۰'..='۹' => Some(c as u32 - '۰' as u32),
        '٠'..='٩' => Some(c as u32 - '٠' as u32),
        _ => None,
    }
}

fn number(s: &str) -> Option<usize> {
    s.chars().try_fold(0usize, |n, c| digit(c).map(|d| n * 10 + d as usize))
}

/// The letters of a text as words, without vowel marks or ZWNJ, Arabic letter forms made Persian.
fn words(s: &str) -> Vec<String> {
    let mut t = String::with_capacity(s.len());
    for c in s.chars() {
        let c = match c { 'ي' | 'ى' => 'ی', 'ك' => 'ک', 'ۀ' | 'ة' => 'ه', 'أ' | 'إ' | 'آ' => 'ا', _ => c };
        if ('\u{064b}'..='\u{0652}').contains(&c) || c == '\u{200c}' { continue; }
        t.extend(c.to_lowercase());
    }
    t.split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() >= 2).map(str::to_string).collect()
}

fn is_contents_heading(p: &str) -> bool {
    let w = words(p);
    !w.is_empty() && w.len() <= 3 && matches!(w[0].as_str(), "فهرست" | "مندرجات" | "contents" | "inhalt" | "inhoud" | "sommaire" | "indice")
        || w.len() == 3 && w[0] == "table" && w[2] == "contents"
}

/// The entries of contents text: each ends in its page number, which is followed by the end of the line or by the
/// next entry's dash; a number inside a title («سفر 12 روزه به شمال») is followed by more words, so it is not one.
pub fn parse_entries(text: &str) -> Vec<(String, usize)> {
    let re = rx(r"(?m)(?:^|[\s/.…_·:])([0-9۰-۹٠-٩]{1,4})[ \t]*(?=$|[-–—])");
    let mut out = Vec::new();
    for line in text.lines() {
        let mut from = 0;
        for c in re.captures_iter(line).filter_map(|c| c.ok()) {
            let m = c.get(1).unwrap();
            if let Some(n) = number(m.as_str()) {
                let title = clean_title(&line[from..m.start()]);
                if !words(&title).is_empty() { out.push((title, n)); }
            }
            from = m.end();
        }
    }
    growing(out)
}

fn clean_title(s: &str) -> String {
    let mut t = s.trim().to_string();
    // A section heading before the first entry of its section: «بخش سوم: گفت‌وگو - رضا نوری …»
    if let Some(colon) = t.find(':')
        && let Some(dash) = t[colon..].find('-') { t = t[colon + dash..].to_string(); }
    let t = t.trim_matches(|c: char| c.is_whitespace() || "-–—/.…_·:".contains(c));
    let parts: Vec<&str> = t.split('/').map(str::trim).filter(|p| !p.is_empty()).collect();
    let t = parts.join(" - ");
    let t = rx(r"\s+").replace_all(&t, " ").into_owned();
    if t.chars().count() <= 120 { return t; }
    let cut: String = t.chars().take(120).collect();
    format!("{}…", cut.rfind(' ').map(|i| &cut[..i]).unwrap_or(&cut))
}

/// How well a page opens with an entry: the share of the entry's first words found in the page's first lines.
fn score(title: &str, page: &[String]) -> f64 {
    let want: Vec<String> = words(title).into_iter().take(8).collect();
    if want.is_empty() { return 0.0; }
    let mut top = String::new();
    for p in page {
        if top.chars().count() > 500 { break; }
        top.push_str(p);
        top.push(' ');
    }
    let have = words(&top);
    want.iter().filter(|w| have.contains(w)).count() as f64 / want.len() as f64
}

/// The chapters of a book of `n_pages` pages, `page(n)` giving page n's paragraphs; empty when no contents page is found.
pub fn from_contents(n_pages: usize, read_page: &dyn Fn(usize) -> Vec<String>) -> Vec<Chapter> {
    // (the same page is looked at for one entry after another)
    let kept = std::cell::RefCell::new(std::collections::HashMap::new());
    let page: &dyn Fn(usize) -> Vec<String> = &|n| kept.borrow_mut().entry(n).or_insert_with(|| read_page(n)).clone();
    let looks: Vec<usize> = (1..=n_pages.min(20)).chain(n_pages.saturating_sub(19).max(21)..=n_pages).collect();
    for &start in &looks {
        let first = page(start);
        if !first.iter().any(|p| is_contents_heading(p)) { continue; }
        let mut entries = parse_entries(&first.join("\n"));
        let mut end = start;
        while end < n_pages && end < start + 8 {
            let more = parse_entries(&page(end + 1).join("\n"));
            if more.len() < 2 { break; }
            entries.extend(more);
            end += 1;
        }
        let entries = growing(entries);
        if entries.len() < 2 { continue; }
        if let Some(ch) = place(&entries, end, n_pages, page) { return ch; }
    }
    Vec::new()
}

/// Page numbers only grow; a smaller number is a number of another kind
fn growing(entries: Vec<(String, usize)>) -> Vec<(String, usize)> {
    let mut kept: Vec<(String, usize)> = Vec::new();
    for (t, n) in entries {
        if kept.last().is_none_or(|l| n >= l.1) { kept.push((t, n)); }
    }
    kept
}

/// Finds the offset between printed and PDF page numbers from the first entries, then each chapter's page.
fn place(entries: &[(String, usize)], toc_end: usize, n_pages: usize, page: &dyn Fn(usize) -> Vec<String>) -> Option<Vec<Chapter>> {
    let at = |q: i64| -> Option<Vec<String>> { (q >= 1 && q as usize <= n_pages).then(|| page(q as usize)) };
    let mut offset = None;
    // The first chapter usually begins soon after the contents
    'find: for (i, (title, printed)) in entries.iter().take(3).enumerate() {
        for q in toc_end + 1..=(toc_end + 80).min(n_pages) {
            if score(title, &page(q)) < 0.6 { continue; }
            let off = q as i64 - *printed as i64;
            // Another entry must agree, within a page
            let agree = entries.iter().skip(i + 1).take(3).any(|(t2, p2)| {
                (-1..=1).any(|d| at(*p2 as i64 + off + d).is_some_and(|pg| score(t2, &pg) >= 0.5))
            });
            if agree { offset = Some(off); break 'find; }
        }
    }
    let off = offset?;
    let mut out: Vec<Chapter> = Vec::new();
    for (title, printed) in entries {
        let q = *printed as i64 + off;
        if q < 1 || q as usize > n_pages { continue; }
        // A chapter may begin a page early or late of its printed number (a picture page, a misprint)
        // (the neighbours are read only when the printed page does not open with the chapter's words)
        let here = at(q).map_or(0.0, |pg| score(title, &pg));
        let best = if here >= 0.5 { (q, here) } else {
            [1i64, -1].iter()
                .filter_map(|d| at(q + d).map(|pg| (q + d, score(title, &pg))))
                .fold((q, here), |b, (p, s)| if s > b.1 + 0.2 { (p, s) } else { b })
        };
        let p = best.0 as usize;
        if out.last().is_some_and(|l| p <= l.page) { continue; }
        out.push(Chapter { page: p, title: title.clone() });
    }
    if out.len() < 2 { return None; }
    if out[0].page > 1 { out.insert(0, Chapter { page: 1, title: FRONT.into() }); }
    Some(out)
}

/// The chapters that fall in pages first..=last, the first one moved to `first` so the file starts in a chapter.
pub fn in_range(chapters: &[Chapter], first: usize, last: usize) -> Vec<Chapter> {
    let mut out: Vec<Chapter> = Vec::new();
    if let Some(before) = chapters.iter().rev().find(|c| c.page <= first) {
        out.push(Chapter { page: first, title: before.title.clone() });
    }
    out.extend(chapters.iter().filter(|c| c.page > first && c.page <= last).cloned());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contents_entries() {
        let t = "بخش دوم: یادداشت، خاطره،.\n- مریم کاظمی/ باغ و خاطره‌های کودکی/ 435 - حسن نیک‌نام/ سفر 12 روزه به شمال/ 529\nبخش سوم: گفت‌وگو - رضا نوری در گفت‌وگو با سارا امیری/ 597\nپیشگفتار ...... ۹\nسخنرانی در 15 آبان 1390 در کتابخانه/ 789";
        let e = parse_entries(t);
        assert_eq!(e, vec![
            ("مریم کاظمی - باغ و خاطره‌های کودکی".to_string(), 435),
            ("حسن نیک‌نام - سفر 12 روزه به شمال".to_string(), 529),
            ("رضا نوری در گفت‌وگو با سارا امیری".to_string(), 597),
            ("سخنرانی در 15 آبان 1390 در کتابخانه".to_string(), 789),
        ]);
    }

    #[test]
    fn chapters_placed_by_offset() {
        let pages: Vec<Vec<String>> = (1..=40).map(|n| match n {
            3 => vec!["فهرست".into(), "- مریم کاظمی/ باغ و خاطره/ 101 - حسن نیک‌نام/ نامه‌ای به دوست/ 111 - امید بهمنی/ گپی خودمانی/ 121".into()],
            11 => vec!["مریم کاظمی".into(), "باغ و خاطره".into(), "متن".into()],
            21 => vec!["حسن نیک‌نام".into(), "نامه‌ای به دوست".into()],
            32 => vec!["امید بهمنی".into(), "گپی خودمانی".into()],
            _ => vec![format!("متن صفحه {n}")],
        }).collect();
        let ch = from_contents(40, &|n| pages[n - 1].clone());
        let got: Vec<usize> = ch.iter().map(|c| c.page).collect();
        assert_eq!(got, vec![1, 11, 21, 32]);
        assert_eq!(ch[0].title, FRONT);
        assert_eq!(in_range(&ch, 15, 40).iter().map(|c| c.page).collect::<Vec<_>>(), vec![15, 21, 32]);
    }
}


use crate::consts::*;
use crate::difflib::{Op, SequenceMatcher};
use crate::onnx;
use crate::phon::pronounce_word;
use crate::pyre::*;
use crate::text::rtl;
use crate::vocab::{farsi_words, models_dir, nllb_sp};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Debug)]
pub struct Line {
    pub t: String,
    pub x0: f64,
    pub x1: f64,
    pub top: f64,
    pub bot: f64,
}

/// The lines Apple's recognizer finds; None when it did not work at all (not: a page without lines)
#[cfg(target_os = "macos")]
pub fn vision_lines(gray: &[u8], w: usize, h: usize) -> Option<Vec<Line>> {
    let s = crate::ffi::vision::recognize(gray, w, h)?;
    let mut out = Vec::new();
    for l in s.lines() {
        let f: Vec<&str> = l.splitn(5, '\t').collect();
        if f.len() < 5 {
            continue;
        }
        let n = |i: usize| f[i].parse::<f64>().unwrap_or(0.0);
        let (x, y, bw, bh) = (n(0), n(1), n(2), n(3));
        let text = strip(f[4]).to_string();
        if !text.is_empty() && !fullmatch(r"[\d۰-۹٠-٩\s\-–.]+", &text) {
            out.push(Line { t: text, x0: x, x1: x + bw, top: 1.0 - y - bh, bot: 1.0 - y });
        }
    }
    Some(out)
}


pub fn find_lines(gray: &[u8], w: usize, h: usize) -> Vec<Line> {
    if w < 16 || h < 16 || gray.len() != w * h {
        return Vec::new();
    }
    let thr = otsu(gray);
    if thr == 0 {
        return Vec::new();
    }
    let (sw, sh) = (w / 2, h / 2);
    let mut ink = vec![false; sw * sh];
    for y in 0..sh {
        for x in 0..sw {
            let at = |dy: usize, dx: usize| gray[(2 * y + dy) * w + 2 * x + dx] < thr;
            ink[y * sw + x] = at(0, 0) || at(0, 1) || at(1, 0) || at(1, 1);
        }
    }
    let page = Ink { ink: &ink, w: sw };
    let total = ink.iter().filter(|v| **v).count();
    if total * 3 > sw * sh {
        return Vec::new();
    }
    let lh = {
        let mut hs: Vec<f64> = runs(&page.rows(0, sw, 0, sh), |c| c > 0).into_iter().map(|(a, b)| (b - a) as f64).filter(|v| *v >= 3.0).collect();
        if hs.is_empty() {
            return Vec::new();
        }
        hs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        hs[hs.len() * 3 / 5].max(4.0)
    };
    let gutter = (sw as f64 * 0.012).max(0.65 * lh).ceil() as usize;
    let mut boxes = Vec::new();
    page.cut(Rect { x0: 0, x1: sw, y0: 0, y1: sh }, gutter, &mut boxes, 0);
    let boxes = mend_lines(&page, boxes, lh);
    let (fw, fh) = (sw as f64, sh as f64);
    boxes
        .into_iter()
        .filter(|b| (b.y1 - b.y0) as f64 >= 0.35 * lh && (b.x1 - b.x0) as f64 >= 0.5 * lh && page.count(*b) >= 12)
        .map(|b| Line { t: String::new(), x0: b.x0 as f64 / fw, x1: b.x1 as f64 / fw, top: b.y0 as f64 / fh, bot: b.y1 as f64 / fh })
        .collect()
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
}

struct Ink<'a> {
    ink: &'a [bool],
    w: usize,
}

impl Ink<'_> {
    fn rows(&self, x0: usize, x1: usize, y0: usize, y1: usize) -> Vec<usize> {
        (y0..y1).map(|y| self.ink[y * self.w + x0..y * self.w + x1].iter().filter(|v| **v).count()).collect()
    }

    fn cols(&self, x0: usize, x1: usize, y0: usize, y1: usize) -> Vec<usize> {
        let mut c = vec![0usize; x1 - x0];
        for y in y0..y1 {
            for (i, v) in self.ink[y * self.w + x0..y * self.w + x1].iter().enumerate() {
                c[i] += *v as usize;
            }
        }
        c
    }

    fn count(&self, r: Rect) -> usize {
        self.rows(r.x0, r.x1, r.y0, r.y1).iter().sum()
    }

    fn trim(&self, r: Rect) -> Option<Rect> {
        let rows = self.rows(r.x0, r.x1, r.y0, r.y1);
        let y0 = r.y0 + rows.iter().position(|c| *c > 0)?;
        let y1 = r.y0 + rows.iter().rposition(|c| *c > 0)? + 1;
        let cols = self.cols(r.x0, r.x1, y0, y1);
        let x0 = r.x0 + cols.iter().position(|c| *c > 0)?;
        let x1 = r.x0 + cols.iter().rposition(|c| *c > 0)? + 1;
        Some(Rect { x0, x1, y0, y1 })
    }

    fn cut(&self, r: Rect, gutter: usize, out: &mut Vec<Rect>, depth: usize) {
        let Some(r) = self.trim(r) else { return };
        if depth > 40 {
            out.push(r);
            return;
        }
        let cols = self.cols(r.x0, r.x1, r.y0, r.y1);
        let gaps: Vec<(usize, usize)> = runs(&cols, |c| c == 0).into_iter().filter(|(a, b)| b - a >= gutter).collect();
        if !gaps.is_empty() {
            let mut x = r.x0;
            for (a, b) in gaps {
                self.cut(Rect { x0: x, x1: r.x0 + a, ..r }, gutter, out, depth + 1);
                x = r.x0 + b;
            }
            self.cut(Rect { x0: x, ..r }, gutter, out, depth + 1);
            return;
        }
        let rows = self.rows(r.x0, r.x1, r.y0, r.y1);
        let strips = runs(&rows, |c| c > 0);
        if strips.len() > 1 {
            for (a, b) in strips {
                self.cut(Rect { y0: r.y0 + a, y1: r.y0 + b, ..r }, gutter, out, depth + 1);
            }
            return;
        }
        // Tolerate light background-picture speckle inside column gaps on wide single-line strips.
        let h = r.y1 - r.y0;
        if r.x1 - r.x0 > 4 * h && h >= 8 {
            let tol = (h / 10).max(1);
            let soft_gaps: Vec<(usize, usize)> = runs(&cols, |c| c <= tol).into_iter().filter(|(a, b)| b - a >= gutter).collect();
            if !soft_gaps.is_empty() {
                let mut x = r.x0;
                for (a, b) in soft_gaps {
                    self.cut(Rect { x0: x, x1: r.x0 + a, ..r }, gutter, out, depth + 1);
                    x = r.x0 + b;
                }
                self.cut(Rect { x0: x, ..r }, gutter, out, depth + 1);
                return;
            }
        }
        out.push(r);
    }
}

fn runs(v: &[usize], pred: impl Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in v.iter().enumerate() {
        match (pred(*c), start) {
            (true, None) => start = Some(i),
            (false, Some(a)) => {
                out.push((a, i));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(a) = start {
        out.push((a, v.len()));
    }
    out
}

fn mend_lines(page: &Ink, mut boxes: Vec<Rect>, lh: f64) -> Vec<Rect> {
    let overlap = |a: &Rect, b: &Rect| (a.x1.min(b.x1) as isize - a.x0.max(b.x0) as isize).max(0) as f64;
    let vgap = |a: &Rect, b: &Rect| if a.y1 <= b.y0 { (b.y0 - a.y1) as f64 } else if b.y1 <= a.y0 { (a.y0 - b.y1) as f64 } else { 0.0 };
    loop {
        let mut best: Option<(usize, usize, f64)> = None;
        for (i, t) in boxes.iter().enumerate() {
            if (t.y1 - t.y0) as f64 >= 0.5 * lh {
                continue;
            }
            for (j, l) in boxes.iter().enumerate() {
                if i == j || (l.y1 - l.y0) as f64 <= (t.y1 - t.y0) as f64 {
                    continue;
                }
                let d = vgap(t, l);
                if d <= 0.6 * lh && overlap(t, l) >= 0.5 * (t.x1 - t.x0) as f64 && best.is_none_or(|b| d < b.2) {
                    best = Some((i, j, d));
                }
            }
        }
        let Some((i, j, _)) = best else { break };
        let (t, l) = (boxes[i], boxes[j]);
        boxes[j] = Rect { x0: t.x0.min(l.x0), x1: t.x1.max(l.x1), y0: t.y0.min(l.y0), y1: t.y1.max(l.y1) };
        boxes.remove(i);
    }
    let mut out = Vec::with_capacity(boxes.len());
    for b in boxes {
        let hgt = (b.y1 - b.y0) as f64;
        let k = (hgt / lh).round() as usize;
        if hgt < 1.7 * lh || k < 2 {
            out.push(b);
            continue;
        }
        let rows = page.rows(b.x0, b.x1, b.y0, b.y1);
        let step = hgt / k as f64;
        let mut cuts = vec![0usize];
        for i in 1..k {
            let mid = (i as f64 * step) as usize;
            let win = (0.3 * step) as usize;
            let (lo, hi) = (mid.saturating_sub(win).max(cuts[cuts.len() - 1] + 1), (mid + win).min(rows.len() - 1));
            if lo >= hi {
                continue;
            }
            let at = (lo..=hi).min_by_key(|y| rows[*y]).unwrap_or(mid);
            cuts.push(at);
        }
        cuts.push(rows.len());
        for p in cuts.windows(2) {
            if let Some(r) = page.trim(Rect { y0: b.y0 + p[0], y1: b.y0 + p[1], ..b }) {
                out.push(r);
            }
        }
    }
    out
}

fn otsu(gray: &[u8]) -> u8 {
    let mut hist = [0u64; 256];
    for v in gray {
        hist[*v as usize] += 1;
    }
    let n = gray.len() as f64;
    let sum: f64 = hist.iter().enumerate().map(|(i, c)| i as f64 * *c as f64).sum();
    let (mut wb, mut sb, mut best, mut thr) = (0f64, 0f64, 0f64, 0u8);
    for (t, &h) in hist.iter().enumerate() {
        wb += h as f64;
        if wb == 0.0 {
            continue;
        }
        let wf = n - wb;
        if wf == 0.0 {
            break;
        }
        sb += t as f64 * hist[t] as f64;
        let (mb, mf) = (sb / wb, (sum - sb) / wf);
        let between = wb * wf * (mb - mf) * (mb - mf);
        if between > best {
            best = between;
            thr = (t + 1).min(255) as u8;
        }
    }
    thr
}


struct Rec {
    sess: ort::Session,
    chars: Vec<String>,
}

fn rec() -> Option<&'static Rec> {
    static R: OnceLock<Option<Rec>> = OnceLock::new();
    R.get_or_init(|| {
        let dir = models_dir().join("ocr/arabic_PP-OCRv5_mobile_rec");
        let yml = std::fs::read_to_string(dir.join("inference.yml")).ok()?;
        let mut chars = vec!["<blank>".to_string()];
        chars.extend(character_dict(&yml));
        chars.push(" ".into());
        let sess = onnx::session(&dir.join("inference.onnx"), Some(2)).ok()?;
        Some(Rec { sess, chars })
    })
    .as_ref()
}

/// ParisaOCR's line recogniser (Apache 2.0), made for printed Persian. It reads a whole grey line at 64 pixels high.
struct Parisa {
    sess: ort::Session,
    chars: Vec<String>,
}

fn parisa() -> Option<&'static Parisa> {
    static P: OnceLock<Option<Parisa>> = OnceLock::new();
    P.get_or_init(|| {
        let sess = onnx::session(&models_dir().join("ocr/parisaocr-fa/parisaocr-fa-0.2.onnx"), Some(2)).ok()?;
        let alphabet = sess.metadata().ok()?.custom("alphabet").ok()??;
        let chars: Vec<String> = serde_json::from_str(&alphabet).ok()?;
        Some(Parisa { sess, chars })
    })
    .as_ref()
}

/// Shrinks or grows one side of a picture, averaging over the pixels a new pixel covers (so dots do not vanish).
fn resample(img: &[f32], h: usize, w: usize, on: usize, across: bool) -> Vec<f32> {
    let n = if across { w } else { h };
    let scale = n as f64 / on as f64;
    let support = scale.max(1.0);
    let (oh, ow) = if across { (h, on) } else { (on, w) };
    let mut out = vec![0f32; oh * ow];
    for i in 0..on {
        let center = (i as f64 + 0.5) * scale;
        let (a, b) = ((center - support).floor().max(0.0) as usize, ((center + support).ceil() as usize).min(n));
        let weights: Vec<f64> = (a..b).map(|k| (1.0 - ((k as f64 + 0.5 - center) / support).abs()).max(0.0)).collect();
        let total: f64 = weights.iter().sum::<f64>().max(1e-9);
        for j in 0..if across { h } else { w } {
            let v: f64 = (a..b).zip(&weights).map(|(k, q)| q * img[if across { j * w + k } else { k * w + j }] as f64).sum();
            out[if across { j * ow + i } else { i * ow + j }] = (v / total) as f32;
        }
    }
    out
}

fn read_line_parisa(p: &Parisa, gray: &[u8], h: usize, w: usize) -> String {
    if h < 8 || w < 8 {
        return String::new();
    }
    let nw = ((w as f64 * 64.0 / h as f64).round() as usize).clamp(8, 2400);
    let ink: Vec<f32> = gray.iter().map(|v| 1.0 - *v as f32 / 255.0).collect();
    let x = resample(&resample(&ink, h, w, nw, true), h, nw, 64, false);
    let Ok(images) = ort::Tensor::from_array(([1usize, 1, 64, nw], x)) else { return String::new() };
    let Ok(widths) = ort::Tensor::from_array(([1usize], vec![nw as i64])) else { return String::new() };
    let inputs = vec![
        ("images", ort::SessionInputValue::from(images.into_dyn())),
        ("widths", ort::SessionInputValue::from(widths.into_dyn())),
    ];
    let Ok(out) = p.sess.run(inputs) else { return String::new() };
    let Ok((shape, logits)) = out[0].try_extract_raw_tensor::<f32>() else { return String::new() };
    let (t, c) = (shape[1] as usize, shape[2] as usize);
    let (mut shown, mut sum, mut count, mut last) = (String::new(), 0f64, 0usize, 0usize);
    for k in 0..t {
        let row = &logits[k * c..(k + 1) * c];
        let mut best = 0;
        for (i, v) in row.iter().enumerate() {
            if *v > row[best] {
                best = i;
            }
        }
        if best != 0 {
            sum += 1.0 / row.iter().map(|v| ((*v - row[best]) as f64).exp()).sum::<f64>();
            count += 1;
            if best != last {
                // (the model writes the half space as «¦»)
                match p.chars.get(best - 1).map(String::as_str) {
                    Some("¦") => shown.push('\u{200c}'),
                    Some(ch) => shown.push_str(ch),
                    None => {}
                }
            }
        }
        last = best;
    }
    if count == 0 || sum / (count as f64) < 0.6 {
        return String::new();
    }
    // a line with no Persian in it: the other recogniser reads «ü», «ß» and «é», which ParisaOCR takes for «ii», «B», «e»
    if mostly_latin(&shown) {
        let other = read_line(gray, h, w, PHONE_STRETCH, PHONE_INK);
        if !other.is_empty() {
            return other;
        }
    }
    reading_order(&shown)
}

fn mostly_latin(line: &str) -> bool {
    let latin = line.chars().filter(|c| c.is_alphabetic() && (*c as u32) < 0x250).count();
    let arabic = line.chars().filter(|c| c.is_alphabetic() && ('\u{600}'..='\u{6ff}').contains(c)).count();
    latin > arabic
}

/// A line as the recogniser sees it, left to right, turned into reading order.
fn reading_order(shown: &str) -> String {
    // an English or German line is in reading order already (turning it gave its words back to front)
    if mostly_latin(shown) {
        return strip(shown).to_string();
    }
    let text: String = shown.chars().rev().collect();
    // numbers and Latin words were turned with the rest: turn them back, several Latin words together
    // (a Latin phrase ends on a letter or digit, so the full stop after it stays where the Persian sentence has it)
    let runs = format!(r"[A-Za-z0-9]*[A-Za-z](?:[A-Za-z0-9.,:'/%+@_ \-]*[A-Za-z0-9])?|{LTR_RUN_RE}");
    let text = sub_fn(&runs, &text, |c| c[0].chars().rev().collect());
    strip(&translate_map(&text, MIRROR)).to_string()
}

/// The text-line finder that comes with ParisaOCR (PP-OCRv6 small, Apache 2.0). It finds lines the ink-counting finder
/// loses, for instance on a scan with a dark stripe down one edge.
fn line_finder() -> Option<&'static ort::Session> {
    static D: OnceLock<Option<ort::Session>> = OnceLock::new();
    D.get_or_init(|| {
        onnx::session(&models_dir().join("ocr/parisaocr-fa/ppocrv6-det-small.onnx"), Some(2)).ok()
    })
    .as_ref()
}

fn detected_lines(gray: &[u8], w: usize, h: usize) -> Option<Vec<Line>> {
    let sess = line_finder()?;
    // (a long screenshot would be squeezed until its letters are lost: the ink-counting finder reads those)
    if w < 16 || h < 16 || gray.len() != w * h || h > 3 * w {
        return None;
    }
    // the page shrunk to about 800 x 1100: it reads as well as larger sizes, which took a phone 200 MB more
    let scale = (900_000.0 / (w * h) as f64).sqrt();
    let side = |n: usize| ((n as f64 * scale / 32.0).round() as usize).clamp(1, 80) * 32;
    let (dw, dh) = (side(w), side(h));
    let page: Vec<f32> = gray.iter().map(|v| *v as f32 / 127.5 - 1.0).collect();
    let small = resample(&resample(&page, h, w, dw, true), h, dw, dh, false);
    let mut x = Vec::with_capacity(3 * dw * dh);
    for _ in 0..3 {
        x.extend_from_slice(&small);
    }
    let images = ort::Tensor::from_array(([1usize, 3, dh, dw], x)).ok()?;
    let name = sess.inputs[0].name.clone();
    let out = sess.run(vec![(name, ort::SessionInputValue::from(images.into_dyn()))]).ok()?;
    let (_, prob) = out[0].try_extract_raw_tensor::<f32>().ok()?;
    if prob.len() != dw * dh {
        return None;
    }
    // text where the model is at least 0.3 sure, grown by one pixel; each patch of it is one line
    let mut ink = vec![false; dw * dh];
    for y in 0..dh {
        for x in 0..dw {
            if prob[y * dw + x] > 0.3 {
                for (ax, ay) in [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)] {
                    if ax < dw && ay < dh {
                        ink[ay * dw + ax] = true;
                    }
                }
            }
        }
    }
    let mut boxes: Vec<(f64, f64, f64, f64)> = Vec::new();
    let mut stack = Vec::new();
    for start in 0..dw * dh {
        if !ink[start] {
            continue;
        }
        ink[start] = false;
        stack.push(start);
        let (mut x0, mut x1, mut y0, mut y1, mut sum, mut count) = (dw, 0, dh, 0, 0f64, 0usize);
        while let Some(p) = stack.pop() {
            let (px, py) = (p % dw, p / dw);
            (x0, x1, y0, y1) = (x0.min(px), x1.max(px + 1), y0.min(py), y1.max(py + 1));
            sum += prob[p] as f64;
            count += 1;
            for ny in py.saturating_sub(1)..(py + 2).min(dh) {
                for nx in px.saturating_sub(1)..(px + 2).min(dw) {
                    if ink[ny * dw + nx] {
                        ink[ny * dw + nx] = false;
                        stack.push(ny * dw + nx);
                    }
                }
            }
        }
        let (bw, bh) = ((x1 - x0) as f64, (y1 - y0) as f64);
        if sum / (count as f64) < 0.5 || bw < 4.0 || bh < 4.0 {
            continue;
        }
        // (the model marks the middle of a line: give it back its edges)
        let grow = bw * bh * 1.6 / (2.0 * (bw + bh));
        boxes.push(((x0 as f64 - grow).max(0.0), (y0 as f64 - grow).max(0.0), (x1 as f64 + grow).min(dw as f64), (y1 as f64 + grow).min(dh as f64)));
    }
    // pieces of one printed line (a wide gap inside it) are read as one; columns stay apart
    loop {
        let mut pair = None;
        'find: for i in 0..boxes.len() {
            for j in i + 1..boxes.len() {
                let (a, b) = (boxes[i], boxes[j]);
                let low = (a.3 - a.1).min(b.3 - b.1);
                if a.3.min(b.3) - a.1.max(b.1) > 0.6 * low && a.0.max(b.0) - a.2.min(b.2) < 1.2 * low {
                    pair = Some((i, j));
                    break 'find;
                }
            }
        }
        let Some((i, j)) = pair else { break };
        let b = boxes.remove(j);
        let a = boxes[i];
        boxes[i] = (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3));
    }
    boxes.sort_by(|a, b| a.1.total_cmp(&b.1));
    Some(boxes.into_iter().map(|b| Line { t: String::new(), x0: b.0 / dw as f64, x1: b.2 / dw as f64, top: b.1 / dh as f64, bot: b.3 / dh as f64 }).collect())
}

pub fn character_dict(yml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in yml.lines() {
        if line.trim_end() == "  character_dict:" {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        let Some(item) = line.strip_prefix("  - ") else { break };
        let v = if item.len() >= 2 && item.starts_with('\'') && item.ends_with('\'') {
            item[1..item.len() - 1].replace("''", "'")
        } else if item.len() >= 2 && item.starts_with('"') && item.ends_with('"') {
            item[1..item.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\")
        } else {
            item.to_string()
        };
        out.push(v);
    }
    out
}

fn zoom_bilinear(img: &[f32], h: usize, w: usize, oh: usize, ow: usize) -> Vec<f32> {
    let fy = if oh > 1 { (h as f64 - 1.0) / (oh as f64 - 1.0) } else { 0.0 };
    let fx = if ow > 1 { (w as f64 - 1.0) / (ow as f64 - 1.0) } else { 0.0 };
    let mut out = vec![0f32; oh * ow];
    for oy in 0..oh {
        let y = oy as f64 * fy;
        if y > (h - 1) as f64 {
            continue;
        }
        let y0 = (y.floor() as usize).min(h - 1);
        let y1 = (y0 + 1).min(h - 1);
        let wy = y - y0 as f64;
        for ox in 0..ow {
            let x = ox as f64 * fx;
            if x > (w - 1) as f64 {
                continue;
            }
            let x0 = (x.floor() as usize).min(w - 1);
            let x1 = (x0 + 1).min(w - 1);
            let wx = x - x0 as f64;
            let v = (1.0 - wy) * ((1.0 - wx) * img[y0 * w + x0] as f64 + wx * img[y0 * w + x1] as f64)
                + wy * ((1.0 - wx) * img[y1 * w + x0] as f64 + wx * img[y1 * w + x1] as f64);
            out[oy * ow + ox] = v as f32;
        }
    }
    out
}

// The phone's own line finder (no Apple Vision): the recognizer reads more words right from a line drawn a little wider,
// trimmed less closely above and below, so dots stay (measured on 23 pages of well-made books: 89.8% to 91.8% of words)
const PHONE_STRETCH: f64 = 1.3;
const PHONE_INK: f64 = 0.02;

fn read_line(gray: &[u8], h: usize, w: usize, stretch: f64, faint: f64) -> String {
    let Some(r) = rec() else { return String::new() };
    if h == 0 || w == 0 {
        return String::new();
    }
    let ink: Vec<f64> = (0..h).map(|y| gray[y * w..(y + 1) * w].iter().map(|v| 255.0 - *v as f64).sum()).collect();
    let n = ink.len();
    let smooth: Vec<f64> = (0..n)
        .map(|i| {
            let mut s = 0.0;
            for k in 0..9isize {
                let j = i as isize + 4 - k;
                if j >= 0 && (j as usize) < n {
                    s += ink[j as usize] * (1.0 / 9.0);
                }
            }
            s
        })
        .collect();
    let argmax = |v: &[f64]| v.iter().enumerate().fold((0, f64::NEG_INFINITY), |b, (i, x)| if *x > b.1 { (i, *x) } else { b }).0;
    let q = n / 4;
    let peak = if n > 8 { q + argmax(&smooth[q..n - q]) } else { argmax(&smooth) };
    let thr = ink.iter().cloned().fold(f64::NEG_INFINITY, f64::max) * faint;
    let (mut top, mut bot) = (peak, peak);
    while top > 0 && ink[top - 1] > thr {
        top -= 1;
    }
    while bot + 1 < n && ink[bot + 1] > thr {
        bot += 1;
    }
    let pad = ((bot - top) / 6).max(4);
    let a = top.saturating_sub(pad);
    let b = (bot + pad + 1).min(n);
    let crop: Vec<f32> = gray[a * w..b * w].iter().map(|v| *v as f32).collect();
    let h2 = b - a;
    if h2 < 8 || w < 8 {
        return String::new();
    }
    let nw = ((w as f64 * 48.0 / h2 as f64 * stretch).round_ties_even() as usize).clamp(16, 2400);
    let oh = (h2 as f64 * (48.0 / h2 as f64)).round_ties_even() as usize;
    let ow = (w as f64 * (nw as f64 / w as f64)).round_ties_even() as usize;
    let im = zoom_bilinear(&crop, h2, w, oh, ow);
    #[cfg(debug_assertions)]
    if std::env::var("KHANA_OCRDEBUG").is_ok() {
        let gs: u64 = gray.iter().map(|v| *v as u64).sum();
        eprintln!("line h={h} w={w} graysum={gs} peak={peak} top={top} bot={bot} a={a} b={b} nw={nw} oh={oh} ow={ow} imsum={}", im.iter().map(|v| *v as f64).sum::<f64>());
    }
    let (oh2, ow2) = (oh.min(48), ow.min(nw));
    let mut x = vec![0f32; 3 * oh2 * ow2];
    for c in 0..3 {
        for y in 0..oh2 {
            for xx in 0..ow2 {
                x[(c * oh2 + y) * ow2 + xx] = (im[y * ow + xx] / 255.0 - 0.5) / 0.5;
            }
        }
    }
    let name = r.sess.inputs[0].name.clone();
    let Ok(tensor) = ort::Tensor::from_array(([1usize, 3, oh2, ow2], x)) else { return String::new() };
    let Ok(out) = r.sess.run(vec![(name, ort::SessionInputValue::from(tensor.into_dyn()))]) else {
        return String::new();
    };
    let Ok((shape, prob)) = out[0].try_extract_raw_tensor::<f32>() else { return String::new() };
    if shape.len() < 3 {
        return String::new();
    }
    let (t, c) = (shape[1].max(0) as usize, shape[2].max(0) as usize);
    if t == 0 || c == 0 || t.checked_mul(c).is_none_or(|n| n > prob.len()) {
        return String::new();
    }
    let mut ids = Vec::with_capacity(t);
    let mut maxes = Vec::with_capacity(t);
    for k in 0..t {
        let row = &prob[k * c..(k + 1) * c];
        let mut best = 0;
        for (i, v) in row.iter().enumerate() {
            if *v > row[best] {
                best = i;
            }
        }
        ids.push(best);
        maxes.push(row[best] as f64);
    }
    let keep: Vec<usize> = ids.iter().enumerate().filter(|(k, i)| **i != 0 && (*k == 0 || **i != ids[k - 1])).map(|(_, i)| *i).collect();
    let conf: Vec<f64> = ids.iter().zip(&maxes).filter(|(i, _)| **i != 0).map(|(_, m)| *m).collect();
    let mean = if conf.is_empty() { f64::NAN } else { (conf.iter().map(|v| *v as f32).sum::<f32>() / conf.len() as f32) as f64 };
    if keep.is_empty() || mean < 0.6 || mean.is_nan() {
        return String::new();
    }
    let text: String = keep.iter().filter(|i| **i < r.chars.len()).map(|i| r.chars[*i].as_str()).collect();
    reading_order(&text)
}


fn fa_digits(s: &str) -> String {
    translate_chars(s, "٠١٢٣٤٥٦٧٨٩", "۰۱۲۳۴۵۶۷۸۹")
}

fn skel(ws: &[String]) -> String {
    translate_chars(&sub(r"[^\w]", "", &ws.concat()), "پچژگیب", "بجزکبب")
}

fn core_w(w: &str) -> String {
    sub(r"[^\w‌]", "", w)
}

fn sp_len(x: &str) -> usize {
    nllb_sp().map(|s| s.encode(x).len()).unwrap_or(0)
}

pub fn merge_ocr(apple: &str, farsi: &str) -> String {
    let norm = |t: &str| fa_digits(&translate_map(&nfkc(t), YEH_KAF).replace('ة', "ه"));
    let a: Vec<String> = split_ws(&norm(apple)).iter().map(|s| s.to_string()).collect();
    let b: Vec<String> = split_ws(&norm(farsi)).iter().map(|s| s.to_string()).collect();
    if b.is_empty() {
        return apple.to_string();
    }
    if crate::difflib::ratio_str(&skel(&a), &skel(&b), false) < 0.75 {
        return apple.to_string();
    }
    let vocab = farsi_words();
    let costs = crate::vocab::word_costs();
    let have_sp = nllb_sp().is_some();
    let word_penalty = |w: &str| -> f64 {
        let c = core_w(w);
        if c.is_empty() {
            return 0.0;
        }
        let k = c.replace('\u{200c}', "");
        let direct = costs.get(k.as_str()).map(|wc| wc.cost);
        let effective = match direct {
            Some(c) if c < 14.0 => Some(c),
            _ => {
                let sw = best_swap(&k);
                costs.get(sw.as_str()).map(|wc| wc.cost + 0.5).or(direct)
            }
        };
        match effective {
            Some(wc) if wc <= 14.0 => (wc as f64 - 4.0).max(0.0) * 0.15,
            Some(wc) => 2.0 + (wc as f64 - 14.0) * 0.5,
            None => {
                let sp = if have_sp { sp_len(&c) as f64 } else { (k.chars().count() as f64 / 2.2).max(1.0) };
                3.0 + sp
            }
        }
    };
    let cost = |ws: &[String]| -> f64 { ws.iter().map(|w| word_penalty(w)).sum() };
    let with_punct = |new: &str, old: &str| -> String {
        let c = core_w(new);
        if c.is_empty() {
            return old.to_string();
        }
        let tail = findall(r"[^\w‌]+$", old).into_iter().next().unwrap_or_default();
        format!("{c}{tail}")
    };
    let mut out: Vec<String> = Vec::new();
    for (op, i1, i2, j1, j2) in SequenceMatcher::new(&a, &b, false).get_opcodes() {
        match op {
            Op::Equal => out.extend(a[i1..i2].iter().cloned()),
            Op::Replace
                if i2 - i1 == j2 - j1
                    && (0..i2 - i1).all(|k| crate::difflib::ratio_str(&skel(&a[i1 + k..i1 + k + 1]), &skel(&b[j1 + k..j1 + k + 1]), true) >= 0.6) =>
            {
                for k in 0..i2 - i1 {
                    let (x, y) = (&a[i1 + k], &b[j1 + k]);
                    let real = vocab.contains(&core_w(y).replace('\u{200c}', ""));
                    out.push(if real && word_penalty(y) <= word_penalty(x) { with_punct(y, x) } else { x.clone() });
                }
            }
            Op::Replace => {
                let sa = skel(&a[i1..i2]);
                let sb = skel(&b[j1..j2]);
                let (la, lb) = (sa.chars().count(), sb.chars().count());
                let unk_b = b[j1..j2].iter().filter(|w| {
                    let c = core_w(w).replace('\u{200c}', "");
                    !c.is_empty() && !vocab.contains(&c)
                }).count();
                let unk_chars = |ws: &[String]| -> usize {
                    ws.iter().map(|w| {
                        let c = core_w(w).replace('\u{200c}', "");
                        if c.is_empty() || vocab.contains(&c) { 0 } else { c.chars().count() }
                    }).sum()
                };
                // Only replace a multi-word span when both sides cover the same characters (different spacing/dots),
                // and never let PP-OCRv5 glue separate Vision words into unknown gibberish.
                let same_span = la > 0
                    && lb > 0
                    && la.min(lb) * 5 >= la.max(lb) * 4
                    && crate::difflib::ratio_str(&sa, &sb, true) >= 0.78;
                let safe_merge = (j2 - j1 >= i2 - i1 || unk_b == 0) && unk_chars(&b[j1..j2]) <= unk_chars(&a[i1..i2]);
                if same_span && safe_merge && cost(&b[j1..j2]) + 0.5 < cost(&a[i1..i2]) {
                    out.extend(b[j1..j2].iter().cloned())
                } else {
                    out.extend(a[i1..i2].iter().cloned())
                }
            }
            Op::Delete => out.extend(a[i1..i2].iter().cloned()),
            Op::Insert => {}
        }
    }
    out.join(" ")
}


/// A photo of an open book: the column to cut it at, when the picture is wide and a text-free gutter runs down its middle.
/// Letters are counted by their sharp edges, so the soft shadow of a book's fold does not count as ink.
pub fn spread_gutter(gray: &[u8], w: usize, h: usize) -> Option<usize> {
    if h < 200 || w * 100 < h * 120 || gray.len() < w * h {
        return None;
    }
    let (top, bottom) = (h / 20, h - h / 20);
    let edges: Vec<usize> = (0..w).map(|x| if x == 0 { 0 } else {
        (top..bottom).filter(|&y| gray[y * w + x].abs_diff(gray[y * w + x - 1]) > 40).count()
    }).collect();
    let quiet = (bottom - top) / 200;
    let (mut best, mut run) = ((0, 0), 0);
    for (x, &e) in edges.iter().enumerate().take(w * 3 / 5).skip(w * 2 / 5) {
        run = if e <= quiet { run + 1 } else { 0 };
        if run > best.0 {
            best = (run, x + 1 - run);
        }
    }
    let inked = |r: std::ops::Range<usize>| r.clone().filter(|&x| edges[x] > quiet).count() * 5 > r.len();
    let cut = best.1 + best.0 / 2;
    (best.0 * 50 >= w && inked(w / 10..cut) && inked(cut..w - w / 10)).then_some(cut)
}

pub fn ocr_columns(lines: &[Line]) -> Vec<Vec<Line>> {
    if lines.len() < 10 {
        return vec![lines.to_vec()];
    }
    let is_rtl = lines.iter().filter(|l| rtl(&l.t)).count() * 2 >= lines.len();
    let n = ((0.651f64 - 0.35) / 0.01).ceil() as usize;
    for k in 0..n {
        let g = 0.35 + k as f64 * 0.01;
        let left: Vec<Line> = lines.iter().filter(|l| l.x1 <= g).cloned().collect();
        let right: Vec<Line> = lines.iter().filter(|l| l.x0 >= g).cloned().collect();
        if left.len() + right.len() == lines.len() && left.len() >= 5 && right.len() >= 5 {
            let cols = if is_rtl { [right, left] } else { [left, right] };
            let mut out = Vec::new();
            for mut col in cols {
                col.sort_by(|a, b| a.top.partial_cmp(&b.top).unwrap_or(std::cmp::Ordering::Equal));
                let width = col.iter().map(|l| l.x1).fold(f64::NEG_INFINITY, f64::max) - col.iter().map(|l| l.x0).fold(f64::INFINITY, f64::min);
                while !col.is_empty() && col[0].top < 0.1 && (search(r"[\d۰-۹٠-٩]", &col[0].t) || col[0].x1 - col[0].x0 < 0.6 * width) {
                    col.remove(0);
                }
                out.push(col);
            }
            return out;
        }
    }
    vec![lines.to_vec()]
}

#[allow(clippy::ptr_arg)]
fn median(v: &mut Vec<f64>) -> f64 {
    crate::audio::median(v)
}

/// Whether a block at the foot of a scanned column begins as a note does: with a star or dagger before a word, or with
/// a number while printed smaller than the text above (a numbered point of the text is in the text's own print)
fn starts_like_note(block: &[Line], above: &[Line]) -> bool {
    let first = block[0].t.trim_start();
    let height = |v: &[Line]| median(&mut v.iter().map(|l| l.bot - l.top).collect());
    is_match_start(r"(?:[*∗✱⁎†‡]{1,2})(?![*∗✱⁎])\s*[-–—ـ]?\s*[«(\[]?\p{L}", first)
        || is_match_start(r"[\(\[]?[\d۰-۹٠-٩]{1,3}\s*[\)\]\.\-–—]", first) && height(block) < 0.85 * height(above)
}

pub fn drop_footnotes(col: &[Line]) -> Vec<Line> {
    let mut col = col.to_vec();
    col.sort_by(|a, b| a.top.partial_cmp(&b.top).unwrap_or(std::cmp::Ordering::Equal));
    if col.len() < 6 {
        return col;
    }
    let gaps: Vec<f64> = col.windows(2).map(|p| p[1].top - p[0].top).collect();
    let usual = median(&mut gaps.clone());
    let width = median(&mut col.iter().map(|l| l.x1 - l.x0).collect());
    for i in (1..col.len()).rev() {
        let rest = col.len() - i;
        if rest > 22 || col[i].top < 0.45 {
            break;
        }
        // (a wide gap alone is no sign of notes: a scene break, «✵✵✵», holds no word and leaves one too, and the story
        // went unread from there on; the block below the gap must also begin as a note does)
        if gaps[i - 1] > 2.0 * usual && col[i].x1 - col[i].x0 >= 0.6 * width && i >= 5
            && starts_like_note(&col[i..], &col[..i])
            && !col[i..].iter().any(|l| search(r"[\[\]]\s*[\d۰-۹٠-٩]{1,3}\s*[\[\]]", &l.t))
        {
            col.truncate(i);
            return col;
        }
    }
    col
}

pub fn ocr_paragraphs(lines: &[Line]) -> Vec<String> {
    paragraphs_of(lines, drop_footnotes)
}

fn paragraphs_of(lines: &[Line], cut: fn(&[Line]) -> Vec<Line>) -> Vec<String> {
    if lines.is_empty() {
        return Vec::new();
    }
    let cols = ocr_columns(lines);
    if cols.len() > 1 {
        // A sentence that runs on from one column (or the right page of a two-page scan) into the next is one paragraph
        let mut out: Vec<String> = Vec::new();
        for c in &cols {
            let mut paras = ocr_paragraphs_one(cut(c));
            if let (Some(last), Some(first)) = (out.last_mut(), paras.first()) {
                let runs_on = split_ws(last).len() >= 8
                    && !search(r#"[.!?؟:؛…»"')\]]\s*$"#, last)
                    && is_match_start(r"[ء-ی]", first);
                if runs_on {
                    last.push(' ');
                    last.push_str(&paras.remove(0));
                }
            }
            out.extend(paras);
        }
        return out;
    }
    ocr_paragraphs_one(cut(lines))
}

fn ocr_paragraphs_one(mut lines: Vec<Line>) -> Vec<String> {
    if lines.is_empty() {
        return Vec::new();
    }
    lines.sort_by(|a, b| a.top.partial_cmp(&b.top).unwrap_or(std::cmp::Ordering::Equal));
    let is_rtl = lines.iter().filter(|l| rtl(&l.t)).count() * 2 >= lines.len();
    let left = lines.iter().map(|l| l.x0).fold(f64::INFINITY, f64::min);
    let right = lines.iter().map(|l| l.x1).fold(f64::NEG_INFINITY, f64::max);
    let width = (right - left).max(1e-6);
    let mut hs: Vec<f64> = lines.iter().map(|l| l.bot - l.top).collect();
    hs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let height = hs[lines.len() / 2];
    // (the rows first, then each row in reading order: «on one row if close» inside one sort is no total order, and the
    // sort stopped with an error on some scanned pages)
    let (mut row, mut row_top) = (0, lines[0].top);
    let mut rows: Vec<(usize, Line)> = lines
        .into_iter()
        .map(|l| {
            if l.top - row_top > 0.5 * height {
                (row, row_top) = (row + 1, l.top);
            }
            (row, l)
        })
        .collect();
    rows.sort_by(|(i, a), (j, b)| i.cmp(j).then_with(|| if is_rtl { b.x1.total_cmp(&a.x1) } else { a.x0.total_cmp(&b.x0) }));
    let lines: Vec<Line> = rows.into_iter().map(|(_, l)| l).collect();
    let mut gaps: Vec<f64> = lines.windows(2).map(|p| p[1].top - p[0].bot).collect();
    gaps.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if gaps.is_empty() {
        gaps.push(0.0);
    }
    let usual_gap = gaps[gaps.len() / 2];
    let mut paras = Vec::new();
    let mut cur = String::new();
    for i in 0..lines.len() {
        let l = &lines[i];
        if !cur.is_empty() {
            let prev = &lines[i - 1];
            let gap = l.top - prev.bot;
            let x_overlap = prev.x1.min(l.x1) - prev.x0.max(l.x0);
            let same_col = x_overlap > 0.15 * (prev.x1 - prev.x0).min(l.x1 - l.x0).max(1e-6);
            let short = (if is_rtl { prev.x0 - left } else { right - prev.x1 }) > 0.15 * width;
            let start_shift = if is_rtl { (prev.x1 - l.x1).abs() } else { (prev.x0 - l.x0).abs() };
            let end_shift = if is_rtl { (prev.x0 - l.x0).abs() } else { (prev.x1 - l.x1).abs() };
            let centered_pair = start_shift > 0.04 && end_shift > 0.04 && (prev.x1 - prev.x0) < 0.65;
            if !same_col || gap > f64::max(0.8 * height, usual_gap + 0.5 * height) || short || centered_pair {
                paras.push(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() && search(r"[A-Za-z]-$", &cur) && is_match_start(r"[a-z]", &l.t) {
            cur.pop();
            cur.push_str(&l.t);
        } else {
            cur = strip(&format!("{cur} {}", l.t)).to_string();
        }
    }
    if !cur.is_empty() {
        paras.push(cur);
    }
    paras
}

#[derive(Default, Debug, serde::Serialize)]
pub struct Trace {
    pub apple: Vec<String>,
    pub fa: Vec<String>,
    pub merged: Vec<String>,
    pub lines: Vec<String>,
    #[serde(skip)]
    pub positions: Vec<Line>,
    /// The page with nothing cut off as footnotes, when the footnote cuts removed something
    #[serde(skip)]
    pub whole: Vec<String>,
    #[serde(skip)]
    pub whole_positions: Vec<Line>,
}

#[cfg(not(target_os = "macos"))]
pub fn ocr_gray_traced(gray: &[u8], w: usize, h: usize, tr: &mut Trace) -> Vec<String> {
    ocr_found_lines(gray, w, h, tr)
}

pub fn ocr_found_lines(gray: &[u8], w: usize, h: usize, tr: &mut Trace) -> Vec<String> {
    let mut lines = Vec::new();
    let found = parisa().and_then(|_| detected_lines(gray, w, h)).filter(|v| !v.is_empty());
    let boxed = found.is_some();
    for mut l in found.unwrap_or_else(|| find_lines(gray, w, h)) {
        let read = match parisa().filter(|_| boxed) {
            Some(p) => {
                let y0 = ((l.top.clamp(0.0, 1.0) * h as f64) as usize).min(h);
                let y1 = (((l.bot.clamp(0.0, 1.0) * h as f64).ceil()) as usize).min(h);
                let x0 = ((l.x0.clamp(0.0, 1.0) * w as f64) as usize).min(w);
                let x1 = (((l.x1.clamp(0.0, 1.0) * w as f64).ceil()) as usize).min(w);
                if y1 <= y0 || x1 <= x0 || w.checked_mul(h).is_none_or(|n| n > gray.len()) {
                    String::new()
                } else {
                    let crop: Vec<u8> = (y0..y1).flat_map(|y| gray[y * w + x0..y * w + x1].iter().copied()).collect();
                    read_line_parisa(p, &crop, y1 - y0, x1 - x0)
                }
            }
            None => read_box_with_margin(gray, w, h, &l, true, PHONE_STRETCH, PHONE_INK),
        };
        tr.fa.push(read.clone());
        if !read.is_empty() && !fullmatch(r"[\d۰-۹٠-٩\s\-–.]+", &read) {
            l.t = read;
            lines.push(l);
        }
    }
    finish_page(lines, tr)
}

// A cover can list several contributors on each printed line. Separating a
// repeated run of printed slashes before recognition keeps neighboring names
// from being decoded as one word, even if the recognizer skips the slash.
pub fn ocr_cover_names(gray: &[u8], w: usize, h: usize, trace: &mut Trace) -> Option<Vec<String>> {
    let lines = find_lines(gray, w, h);
    if lines.is_empty() {
        return None;
    }
    // Include the lighter edges of the thin, antialiased separators.
    let threshold = otsu(gray).saturating_add(19);
    let marks: Vec<_> = lines.iter().map(|line| slash_columns(gray, w, h, line, threshold)).collect();
    if marks.iter().filter(|row| row.len() >= 3).count() < 3 {
        return None;
    }

    let mut rtl_rows = 0;
    let recognized: Vec<_> = lines.into_iter().zip(marks).filter_map(|(mut line, marks)| {
        if !marks.is_empty()
            && let Some(text) = read_slash_line(gray, w, h, &line, &marks) {
            rtl_rows += usize::from(marks.len() >= 3);
            line.t = text;
            return Some(line);
        }
        let text = read_box(gray, w, h, &line);
        if text.is_empty() || fullmatch(r"[\d۰-۹٠-٩\s\-–.]+", &text) {
            return None;
        }
        line.t = text;
        Some(line)
    }).collect();
    if rtl_rows < 3 {
        return None;
    }
    Some(finish_page(recognized, trace))
}

fn slash_columns(gray: &[u8], w: usize, h: usize, line: &Line, threshold: u8) -> Vec<(usize, usize)> {
    let x0 = ((line.x0.clamp(0.0, 1.0) * w as f64).round() as usize).min(w);
    let x1 = ((line.x1.clamp(0.0, 1.0) * w as f64).round() as usize).min(w);
    let y0 = ((line.top.clamp(0.0, 1.0) * h as f64).round() as usize).min(h);
    let y1 = ((line.bot.clamp(0.0, 1.0) * h as f64).round() as usize).min(h);
    if x1 <= x0 || y1 <= y0 || w.checked_mul(h).is_none_or(|n| n > gray.len()) {
        return Vec::new();
    }
    let height = (y1 - y0) as f64;
    let mut cols = vec![0; x1 - x0];
    for y in y0..y1 {
        for (n, &value) in cols.iter_mut().zip(&gray[y * w + x0..y * w + x1]) {
            *n += usize::from(value < threshold);
        }
    }
    runs(&cols, |n| n != 0).into_iter().filter_map(|(left, right)| {
        let width = (right - left) as f64;
        if !(0.12 * height..=0.46 * height).contains(&width) {
            return None;
        }
        let mut y_start = y1;
        let mut y_end = y0;
        let (mut n, mut sx, mut sy, mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for y in y0..y1 {
            for x in x0 + left..x0 + right {
                if gray[y * w + x] < threshold {
                    y_start = y_start.min(y);
                    y_end = y_end.max(y);
                    let (x, y) = ((x - x0 - left) as f64, (y - y0) as f64);
                    n += 1.0;
                    sx += x;
                    sy += y;
                    xx += x * x;
                    yy += y * y;
                    xy += x * y;
                }
            }
        }
        let vx = n * xx - sx * sx;
        let vy = n * yy - sy * sy;
        let cov = n * xy - sx * sy;
        let tall = ((y_end + 1 - y_start) as f64) >= height * 0.28;
        let diagonal = vy > 0.0 && (-0.85..=-0.16).contains(&(cov / vy)) && cov * cov >= 0.81 * vx * vy;
        (tall && diagonal).then_some((x0 + left, x0 + right))
    }).collect()
}

fn read_slash_line(gray: &[u8], w: usize, h: usize, line: &Line, marks: &[(usize, usize)]) -> Option<String> {
    let x0 = (line.x0 * w as f64).round() as usize;
    let x1 = (line.x1 * w as f64).round() as usize;
    let mut parts = Vec::new();
    let mut right = x1;
    for &(mark_left, mark_right) in marks.iter().rev().chain(std::iter::once(&(x0, x0))) {
        if right.saturating_sub(mark_right) >= 8 {
            let segment = Line { x0: mark_right as f64 / w as f64, x1: right as f64 / w as f64, ..line.clone() };
            // Padding horizontally would put the nearby slash back in the crop.
            let text = read_box_with_margin(gray, w, h, &segment, false, 1.0, 0.06);
            if !rtl(&text) {
                return None;
            }
            parts.push(text);
        }
        right = mark_left;
    }
    if parts.is_empty() {
        return None;
    }
    let mut text = parts.join(" / ");
    // Slashes at the edge separate names that wrap between scanned lines.
    if marks.last().is_some_and(|&(_, end)| x1 - end < 8) {
        text.insert_str(0, "/ ");
    }
    if marks.first().is_some_and(|&(start, _)| start - x0 < 8) {
        text.push_str(" /");
    }
    Some(text)
}

fn read_box(gray: &[u8], w: usize, h: usize, l: &Line) -> String {
    read_box_with_margin(gray, w, h, l, true, 1.0, 0.06)
}

fn read_box_with_margin(gray: &[u8], w: usize, h: usize, l: &Line, include_neighbors: bool, stretch: f64, faint: f64) -> String {
    let (y0, y1) = ((l.top * h as f64) as isize, (l.bot * h as f64) as isize);
    let (x0, x1) = ((l.x0 * w as f64).round() as isize, (l.x1 * w as f64).round() as isize);
    let newer = parisa();
    let pad = match newer {
        Some(_) => ((y1 - y0).max(0) as f64 * 0.15).round() as isize,
        None => (y1 - y0).max(0).div_euclid(4),
    };
    let margin = if include_neighbors { pad } else { 0 };
    let ys = (y0 - margin).max(0) as usize;
    let ye = ((y1 + margin).max(0) as usize).min(h);
    let xs = (x0 - margin).max(0) as usize;
    let xe = ((x1 + margin).max(0) as usize).min(w);
    if ye <= ys || xe <= xs || w.checked_mul(h).is_none_or(|n| n > gray.len()) {
        return String::new();
    }
    let blank = if include_neighbors { 0 } else { pad.max(0) as usize };
    let Some(cw) = (xe - xs).checked_add(blank.saturating_mul(2)) else {
        return String::new();
    };
    let Some(crop_len) = (ye - ys).checked_mul(cw) else {
        return String::new();
    };
    let mut crop = vec![255; crop_len];
    for (row, y) in crop.chunks_exact_mut(cw).zip(ys..ye) {
        row[blank..blank + xe - xs].copy_from_slice(&gray[y * w + xs..y * w + xe]);
    }
    match newer {
        Some(p) => read_line_parisa(p, &crop, ye - ys, cw),
        None => read_line(&crop, ye - ys, cw, stretch, faint),
    }
}

#[cfg(target_os = "macos")]
pub fn ocr_gray_traced(gray: &[u8], w: usize, h: usize, tr: &mut Trace) -> Vec<String> {
    // (Apple's recognizer can fail, for one at the first scan after an update of the app, and then for as long as the app runs: the
    // page is read as on a phone, not shown as one without text)
    let Some(mut lines) = vision_lines(gray, w, h) else { return ocr_found_lines(gray, w, h, tr) };
    for l in lines.iter_mut() {
        if rtl(&l.t) {
            let read = read_box(gray, w, h, l);
            tr.fa.push(read.clone());
            tr.apple.push(l.t.clone());
            // (ParisaOCR alone reads more words right than Apple Vision does, or the two merged; the merge was made for
            // the other recogniser, used when ParisaOCR's files are not there)
            l.t = if parisa().is_some() && !read.is_empty() { read } else { merge_ocr(&l.t, &read) };
            tr.merged.push(l.t.clone());
        }
    }
    finish_page(lines, tr)
}

pub fn drop_note_block(mut lines: Vec<Line>) -> Vec<Line> {
    if ocr_columns(&lines).len() > 1 {
        return lines;
    }
    lines.sort_by(|a, b| a.top.partial_cmp(&b.top).unwrap_or(std::cmp::Ordering::Equal));
    let gaps: Vec<f64> = lines.windows(2).map(|p| p[1].top - p[0].top).collect();
    for i in 5..lines.len() {
        if lines[i].top < 0.3 {
            continue;
        }
        let above = median(&mut gaps[..i - 1].to_vec());
        let closer = i + 1 == lines.len() || (gaps[i].min(*gaps.get(i + 1).unwrap_or(&gaps[i])) < 0.85 * above && median(&mut gaps[i..].to_vec()) < 0.85 * above);
        // (a note starts with its mark: a date or a page number further down, under a signature, makes no note of it)
        let numbered = is_match_start(r"\s*[-–—(\[]?\s*[\d۰-۹٠-٩*∗✱]", &lines[i].t);
        let height = |v: &[Line]| median(&mut v.iter().map(|l| l.bot - l.top).collect());
        let width = |v: &[Line]| v.iter().map(|l| l.x1).fold(f64::MIN, f64::max) - v.iter().map(|l| l.x0).fold(f64::MAX, f64::min);
        let small = i + 1 < lines.len() && height(&lines[i..]) < 0.9 * height(&lines[..i]) && width(&lines[i..]) >= 0.9 * width(&lines[..i]);
        if closer && gaps[i - 1] > 1.25 * above && (numbered || small) {
            lines.truncate(i);
            break;
        }
    }
    lines
}

pub fn finish_page(lines: Vec<Line>, tr: &mut Trace) -> Vec<String> {
    let clean = |mut lines: Vec<Line>| -> Vec<Line> {
        if lines.iter().filter(|l| rtl(&l.t)).count() * 2 >= lines.len() {
            lines.retain(|l| rtl(&l.t));
        }
        lines.retain(|l| split_ws(&l.t).iter().map(|w| len(w)).max().unwrap_or(0) > 1);
        lines
    };
    let fixed = |paras: Vec<String>| -> Vec<String> { paras.into_iter().map(|p| if rtl(&p) { fix_ocr_farsi(&p) } else { p }).collect() };
    // (a page number at the foot is never read, and it must not make the line over it look like a note in small print)
    let mut lines = lines;
    lines.retain(|l| !(l.top > 0.85 && fullmatch(r"[\d۰-۹٠-٩\s\-–—.]{1,8}", &l.t)));
    let all = clean(lines.clone());
    let lines = clean(drop_note_block(lines));
    tr.lines = lines.iter().map(|l| l.t.clone()).collect();
    tr.positions = lines.clone();
    let paras = fixed(ocr_paragraphs(&lines));
    let whole = fixed(paragraphs_of(&all, |col| col.to_vec()));
    if whole != paras {
        tr.whole = whole;
        tr.whole_positions = all;
    }
    if paras.iter().map(|p| split_ws(p).len()).sum::<usize>() <= 2 {
        return Vec::new();
    }
    paras
}


fn lk<'a>(m: &'a [(&str, &str)], k: &str) -> Option<&'a str> {
    m.iter().find(|(a, _)| *a == k).map(|(_, v)| *v)
}

fn in_v(w: &str) -> bool {
    farsi_words().contains(&w.replace('\u{200c}', ""))
}

/// A correct word that the spoken word list lacks or hardly has («خواهد», «کفتر», «پشمها»): it looked like a misreading of a common
/// one («خواهر», «چشمها»). Its plural counts too
/// Names and words of Samad Behrangi's tales that the mender took for misread ones
/// («اولدوز» is not «اول دوز», «آدی و بودی» are two sisters, «ننه» is not «تنه»)
const OCR_KEEP: &[&str] = &[
    "اولدوز", "دومرول", "صاحبعلی", "ماهیخوار", "احمدحسین", "ایواز", "آقاکلاغه", "ننه‌کلاغه", "آدی", "بودی", "ننه", "دده", "کرت", "کز", "کاه", "گاوش",
    "کوراوغلو", "بازنویس", "بازنویسی", "یاشار", "قوچعلی", "کچل", "پولاد", "بهرنگی", "بهرنگ", "عزراییل", "زامان",
];

/// A word of the list above, alone or with an ending («اولدوز|ی», «ننه|ات», «یاشار|ها»)
fn kept_word(w: &str) -> bool {
    let w = w.trim_end_matches(['!', '؟', '.', '،']);
    OCR_KEEP.contains(&w) || ["ی", "ها", "های", "\u{200c}ها", "\u{200c}های", "ش", "اش", "\u{200c}اش", "ات", "\u{200c}ات", "م", "را"].iter()
        .any(|e| w.strip_suffix(e).is_some_and(|h| OCR_KEEP.contains(&h.trim_end_matches('\u{200c}'))))
}

fn unlisted_word(w: &str) -> bool {
    if kept_word(w) {
        return true;
    }
    let known = |x: &str| crate::lexicon::is_dictionary_word(x);
    let plural = |s: &&str| w.strip_suffix(*s).map(|h| h.trim_end_matches('\u{200c}')).is_some_and(|h| {
        // (but «ویزه‌ها» is «ویژه‌ها», and «ویزهای» is «ویژه‌ای»)
        !(w.ends_with("های") && word_cost(&best_swap(&format!("{h}ه"))) <= 12.0)
            && len(h) >= 3 && (known(h) || in_v(h)) && word_cost(&best_swap(h)) + 2.0 >= word_cost(h).min(18.0)
    });
    (!in_v(w) || word_cost(w) >= 15.0) && (known(w) || ["ها", "های", "هایی", "هایش", "هاش", "هایم", "هایت"].iter().any(plural))
}

fn word_cost(w: &str) -> f32 {
    crate::vocab::word_costs().get(w.replace('\u{200c}', "").as_str()).map_or(99.0, |v| v.cost)
}

fn pieces(x: &str) -> usize {
    if nllb_sp().is_some() { sp_len(x) } else { 9 }
}

fn rank(c: &str, core: &str) -> (bool, f64, bool) {
    let score = if let Some(sp) = nllb_sp() {
        let wc = word_cost(c) as f64;
        let tie = if wc < 99.0 { wc * 0.01 } else { 0.4 };
        sp.encode(c).len() as f64 - if in_v(c) { 0.5 } else { 0.0 } + tie
    } else {
        let wc = word_cost(c) as f64;
        if wc < 99.0 { wc } else if in_v(c) { 18.0 } else { 30.0 }
    };
    (!OCR_PREFER.contains(&c), score, c != core)
}

fn rank_lt(a: &(bool, f64, bool), b: &(bool, f64, bool)) -> bool {
    a.partial_cmp(b) == Some(std::cmp::Ordering::Less)
}

fn min_rank(items: &[String], core: &str) -> Option<String> {
    let mut best: Option<(&String, (bool, f64, bool))> = None;
    for it in items {
        let r = rank(it, core);
        if best.as_ref().is_none_or(|(_, br)| rank_lt(&r, br)) {
            best = Some((it, r));
        }
    }
    best.map(|b| b.0.clone())
}

fn product(options: &[Vec<char>]) -> Vec<String> {
    let mut out = vec![String::new()];
    for o in options {
        let mut next = Vec::with_capacity(out.len() * o.len());
        for p in &out {
            for c in o {
                let mut s = p.clone();
                s.push(*c);
                next.push(s);
            }
        }
        out = next;
    }
    out
}

fn swap_options(x: &str) -> Vec<Vec<char>> {
    x.chars().map(|c| lk(OCR_SWAP, &c.to_string()).map(|s| s.chars().collect()).unwrap_or_else(|| vec![c])).collect()
}

fn best_swap(x: &str) -> String {
    let options = swap_options(x);
    if options.iter().map(|o| o.len()).product::<usize>() > 32 {
        return x.to_string();
    }
    min_rank(&product(&options), x).unwrap_or_else(|| x.to_string())
}

fn word_core(w: &str) -> String {
    sub(r"^[^\w]+|[^\w‌]+$", "", w)
}

fn replace_all(s: &str, old: &str, new: &str) -> String {
    if old.is_empty() {
        let mut out = String::from(new);
        for c in s.chars() {
            out.push(c);
            out.push_str(new);
        }
        return out;
    }
    s.replace(old, new)
}

fn char_slice(s: &str, a: usize, b: usize) -> String {
    s.chars().skip(a).take(b.saturating_sub(a)).collect()
}

const OCR_LOOKALIKES: &[(char, &[char])] = &[
    ('ک', &['گ']),
    ('پ', &['ب', 'چ']),
    ('ب', &['پ']),
    ('ج', &['چ']),
    ('ر', &['ژ']),
    ('ز', &['ژ']),
    ('چ', &['ج']),
];
const OCR_LOOKALIKES_LONG: &[(char, &[char])] = &[
    ('ب', &['ی']),
    ('ح', &['چ', 'ج']),
    ('ث', &['ش']),
    ('د', &['ر', 'ذ']),
    ('ن', &['ت']),
    ('ت', &['ن']),
    ('م', &['ه']),
    ('ع', &['ه']),
    ('غ', &['ش']),
    ('ر', &['ز']),
    ('ز', &['ر']),
];
const OCR_TAILS: &[&str] = &["شناسی", "شناسانه", "شناسان", "شناس", "نگاری", "نگار", "نگاران", "نگارانی", "پرداز", "پردازی", "محور", "محوری", "محورانه", "سازی", "بندی", "گرایی", "پذیری", "طلبی", "نویس", "نویسان", "نویسی", "گذاری", "زدایی", "کشی", "شکنان", "انکار", "انکارهای", "مقالات"];
const OCR_GLUED_TAILS: &[&str] = &["اش", "شان", "مان", "تر", "تری", "ام", "اند", "ایم", "شدن", "شده", "شدگی", "کردن", "دادن", "زدن", "نمودن", "کننده", "یافته", "آوردن", "داشتن", "ورزی"];
const OCR_STEMS: &[&str] = &["رفت", "گرفت", "ساخت", "داشت", "کرد", "بود", "آمد", "داد", "دید", "گفت", "نوشت", "یافت", "برد", "خورد", "شناخت"];
const OCR_NOT_BE: &[&str] = &["بهرام", "بهشتی", "بهشت", "بهروز", "بهمن", "بهزاد", "بهنام", "بهرنگ", "بهار", "بهاری", "بهره", "بهتر", "بهترین", "بهانه", "بهداشت", "بهبود", "بهایی", "بهای", "بهینه", "بهنود", "بهزیستی", "بهرنگی"];

/// A word whose last «ه» is said, not silent: «خواه|ی», «شاه|ی», «کوه|ی», «توجه|ی» join their «ی» with no half space,
/// as «خانه‌ی» and «کره‌ی» do not
fn sounded_heh(head: &str) -> bool {
    head.ends_with("اه")
        || ["کوه", "گروه", "انبوه", "شکوه", "ستوه", "اندوه", "پژوه", "وجه", "توجه", "متوجه", "شبه", "مشابه", "فقیه", "تنبیه", "تشبیه", "فربه", "موجه", "تنبه"]
            .iter().any(|x| head == *x || head.ends_with(x) && head.chars().count() > x.chars().count() + 1 && ["پژوه", "توجه", "گروه"].contains(x))
}

fn mend_word(w: &str) -> String {
    let c = crate::vocab::word_costs();
    let cost = |x: &str| c.get(x).map(|v| v.cost).unwrap_or(99.0);
    let n = w.chars().count();
    if n < 3 || ["های", "هایی", "ها", "هایش", "هایشان"].contains(&w) {
        return w.to_string();
    }
    let whole = cost(w);
    let known = w.starts_with("خواه")
        || w.starts_with("نخواه")
        || (whole >= 99.0 && (in_v(w) || nllb_sp().is_some() && sp_len(w) <= 1));
    if whole >= 15.0 && !known && !unlisted_word(w) {
        let chars: Vec<char> = w.chars().collect();
        let mut best: Option<(f32, String)> = None;
        let tables: &[&[(char, &[char])]] = if n >= 4 { &[OCR_LOOKALIKES, OCR_LOOKALIKES_LONG] } else { &[OCR_LOOKALIKES] };
        for i in 0..n {
            for table in tables {
                for (a, to) in *table {
                    if chars[i] != *a {
                        continue;
                    }
                    for b in to.iter() {
                        let mut d = chars.clone();
                        d[i] = *b;
                        let t: String = d.iter().collect();
                        let k = cost(&t);
                        if k <= 13.0 && whole - k >= 4.0 && best.as_ref().is_none_or(|x| k < x.0) {
                            best = Some((k, t));
                        }
                    }
                }
            }
        }
        if let Some((_, t)) = best {
            return t;
        }
    }
    let common = |x: &str, most: f32| x.chars().count() >= 3 && cost(x) <= most;
    if whole >= 15.0 && !known {
        for head in ["م", "فی"] {
            if let Some(rest) = w.strip_prefix(head)
                && search(r"(?:د|ند|م|یم)$", rest) && cost(&format!("می{rest}")).min(cost(rest)) <= 13.0 && rest.chars().count() >= 2 {
                return format!("می\u{200c}{rest}");
            }
        }
    }
    if let Some(head) = w.strip_suffix('ی').filter(|h| !sounded_heh(h))
        && head.ends_with('ه') && head.chars().count() >= 4 && whole >= 15.0 {
        return format!("{}\u{200c}ی", mend_word(head));
    }
    if whole >= 15.0 && !known {
        for tail in OCR_GLUED_TAILS {
            if let Some(head) = w.strip_suffix(tail)
                && common(head, 13.5) {
                return format!("{head}\u{200c}{tail}");
            }
        }
    }
    if whole >= 11.5 && !known {
        let chars: Vec<char> = w.chars().collect();
        for i in (3..n.saturating_sub(2)).rev() {
            if chars[i - 1] == 'ه' {
                let (h, r): (String, String) = (chars[..i].iter().collect(), chars[i..].iter().collect());
                if common(&h, 13.0) && common(&r, 13.0) {
                    return format!("{h}\u{200c}{r}");
                }
            }
        }
    }
    if let Some(head) = w.strip_suffix("ترین")
        && common(head, 13.0) {
        return format!("{head}\u{200c}ترین");
    }
    if let Some(rest) = w.strip_prefix('و')
        && whole >= 15.0 && !known && common(rest, 13.0) {
        return format!("و {rest}");
    }
    for tail in ["هایشان", "هایش", "هایی", "های", "ها"] {
        if let Some(head) = w.strip_suffix(tail) {
            if tail == "های" && cost(&format!("{head}ه")) < cost(head).min(13.0) {
                return format!("{head}ه\u{200c}ای");
            }
            if common(head, 13.0) && !OCR_STEMS.contains(&head) {
                return format!("{head}\u{200c}{tail}");
            }
        }
    }
    if let Some(head) = w.strip_suffix('ی').filter(|h| !sounded_heh(h))
        && head.ends_with('ه') && common(head, 13.0) && whole >= 11.0 {
        return format!("{head}\u{200c}ی");
    }
    if whole >= 11.5 {
        for tail in OCR_TAILS {
            if let Some(head) = w.strip_suffix(tail)
                && common(head, 13.0) {
                return format!("{head}\u{200c}{tail}");
            }
        }
    }
    if let Some(head) = w.strip_suffix("هشده")
        && common(&format!("{head}ه"), 13.0) {
        return format!("{head}ه\u{200c}شده");
    }
    if let Some(rest) = w.strip_prefix("به")
        && !OCR_NOT_BE.contains(&w) && whole >= 11.4 && common(rest, 13.0) {
        return format!("به\u{200c}{rest}");
    }
    if let Some(rest) = w.strip_prefix("بی")
        && whole >= 13.5 && common(rest, 12.0) {
        return format!("بی\u{200c}{rest}");
    }
    w.to_string()
}

/// A scan's lost dots and strokes: پ read as ب, گ as ک, چ as ج, ژ as ز («نکاه», «بنج»), and an end heh read as د
/// («رشتدهای»). Only for a word nobody writes, where one everybody writes is that slip away. Measured on a scan of
/// 54,000 words whose typed text is known
fn mend_lost_dots(word: &str) -> Option<String> {
    let costs = crate::vocab::word_costs();
    // («بیر» is Azeri for one, «بلاس» and «گسترد» are words)
    const REAL: &[&str] = &["بیر", "بلاس", "بورت", "گسترد", "نمرد", "بزد", "دده", "روبد", "جابد", "بزک", "کرت", "جز", "بز"];
    let n = word.chars().count();
    if costs.is_empty() || !(3..=12).contains(&n) || word.contains('\u{200c}') || REAL.contains(&word) || kept_word(word) || !word.chars().all(|c| ('ء'..='ی').contains(&c)) {
        return None;
    }
    let cost = |w: &str| costs.get(w).map_or(25.0, |c| c.cost);
    let own = cost(word);
    if own < 14.0 {
        return None;
    }
    for tail in ["های", "هایی", "ها", "ای"] {
        if let Some(stem) = word.strip_suffix(tail).and_then(|s| s.strip_suffix('د')).filter(|s| s.chars().count() >= 2) {
            let whole = format!("{stem}ه");
            if cost(&whole) <= 11.5 && own >= 15.0 {
                return Some(format!("{whole}\u{200c}{tail}"));
            }
        }
    }
    let chars: Vec<char> = word.chars().collect();
    let at: Vec<(usize, char)> = chars.iter().enumerate().filter_map(|(i, c)| Some((i, match c { 'ب' => 'پ', 'ک' => 'گ', 'ج' => 'چ', 'ز' => 'ژ', _ => return None }))).take(6).collect();
    let mut tries: Vec<String> = (1u32..1 << at.len()).filter(|m| m.count_ones() <= 2).map(|m| {
        let mut x = chars.clone();
        for (b, (i, c)) in at.iter().enumerate() {
            if m & (1 << b) != 0 { x[*i] = *c; }
        }
        x.into_iter().collect()
    }).collect();
    // (not a verb's ending: «فتند» is what is left of «گرفتند», «پاید» of «می‌پاید»)
    if own >= 15.0 && n >= 4 && word.ends_with('د') && !word.ends_with("ند") && !word.ends_with("ید") {
        tries.push(format!("{}ه", word.strip_suffix('د')?));
    }
    let best = tries.into_iter().map(|x| (cost(&x), x)).min_by(|a, b| a.0.total_cmp(&b.0))?;
    (best.0 <= 13.0 && best.0 <= own - 4.0).then_some(best.1)
}

/// A word the word lists do not have at all
fn unknown_word(w: &str) -> bool {
    let k = w.replace('\u{200c}', "");
    !kept_word(w) && !crate::vocab::word_costs().contains_key(k.as_str()) && !in_v(&k) && !crate::lexicon::is_dictionary_word(w)
}

/// A word of a scanned page that no word list has, with or without its ending: it may have been read wrong
pub fn strange_word(w: &str) -> bool {
    let bare = |e: &&str| w.strip_suffix(*e).map(|h| h.trim_end_matches('\u{200c}')).is_some_and(|h| len(h) >= 2 && !unknown_word(h));
    !crate::vocab::word_costs().is_empty() && unknown_word(w)
        && !["ها", "های", "هایی", "هایش", "هایم", "هایت", "هایشان", "ی", "ای", "ش", "اش", "م", "ام", "ت", "ات", "شان", "مان", "تان", "ند", "ید", "یم"].iter().any(bare)
        && !w.split('\u{200c}').all(|h| len(h) >= 2 && !unknown_word(h))
}

/// «براکندهو», «درسهانه»: a short word glued to the next or the one before, with what is left a word (or one with lost dots)
fn glued_short_word(w: &str) -> Option<String> {
    if crate::vocab::word_costs().is_empty() || w.chars().count() < 5 || !unknown_word(w) {
        return None;
    }
    let good = |x: &str| if word_cost(x) <= 13.5 { Some(x.to_string()) } else { mend_lost_dots(x) };
    // (not after «ش»: «دخترشو», «دورشو» are spoken Persian for «دخترش را», «دور شو»)
    if let Some(r) = w.strip_suffix('و').filter(|r| r.chars().count() >= 3 && !r.ends_with('ش')).and_then(good) {
        return Some(format!("{r} و"));
    }
    if let Some(r) = w.strip_suffix("نه").filter(|r| r.chars().count() >= 4 && r.ends_with("ها")).and_then(good) {
        return Some(format!("{r} نه"));
    }
    // a «و» before a word: only a longer rest, since «وزال», «ویار» begin with it
    let rest = w.strip_prefix('و').filter(|r| r.chars().count() >= 4)?;
    // (a long rest may be a rarer word: «ودبیرستانها»)
    if rest.chars().count() >= 8 && word_cost(rest) <= 15.5 {
        return Some(format!("و {rest}"));
    }
    good(rest).map(|r| format!("و {r}"))
}

/// «حتنی»: a short word with a tooth too many (ن ی ت ب), and without it one of the commonest words
/// (a longer one has more ways to be right: «زمتان» is «زمستان», not «زمان»)
fn one_letter_too_many(w: &str) -> Option<String> {
    let chars: Vec<char> = w.chars().collect();
    if crate::vocab::word_costs().is_empty() || chars.len() != 4 || !unknown_word(w) {
        return None;
    }
    (1..chars.len() - 1).filter(|&i| "نیتب".contains(chars[i])).map(|i| chars.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, c)| *c).collect::<String>())
        .map(|x| (word_cost(&x), x)).filter(|(c, _)| *c <= 7.5).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, x)| x)
}

/// «فکره‌ای نو»: the half space of «فکرهای» put before the h, as if it were «خانه‌ای»; «فکره» is no word, «فکر» is
fn plural_read_as_indefinite(w: &str) -> Option<String> {
    let stem = w.strip_suffix("ه\u{200c}ای")?;
    let with_h = format!("{stem}ه");
    let rare = unknown_word(&with_h) || word_cost(&with_h) >= 16.0 && word_cost(&with_h) - word_cost(stem) >= 6.0;
    (stem.chars().count() >= 2 && rare && word_cost(stem) <= 10.0).then(|| format!("{stem}های"))
}

/// Letters a scan mistakes for each other, and what changing one costs: the commoner the slip, the cheaper
const OCR_CONTEXT_SWAPS: &[(char, &[char], f32)] = &[
    ('ب', &['پ', 'ی', 'ن', 'ت'], 0.0),
    ('پ', &['ب'], 0.0),
    ('ی', &['ب', 'پ', 'ن', 'ت'], 1.0),
    ('ن', &['ت', 'ب', 'ی'], 1.0),
    ('ت', &['ن', 'ب'], 1.0),
    ('ک', &['گ'], 0.0),
    ('گ', &['ک'], 1.0),
    ('ج', &['چ', 'ح', 'خ'], 0.0),
    ('ح', &['ج', 'چ', 'خ'], 0.5),
    ('خ', &['ح', 'ج'], 1.0),
    ('چ', &['ج'], 1.0),
    ('ر', &['ز', 'د'], 1.0),
    ('ز', &['ر', 'ژ'], 1.0),
    ('د', &['ر', 'ذ'], 1.0),
    ('ذ', &['د', 'ز'], 1.0),
    ('ف', &['ق'], 0.5),
    ('ق', &['ف'], 1.0),
    ('س', &['ش'], 1.0),
    ('ش', &['س'], 1.0),
    ('ع', &['غ'], 1.0),
    ('غ', &['ع'], 1.0),
];

/// Whole words a scan makes of others, beyond one letter: «بد» and «کد» for «به» and «که», «نشت» for «نشست»
const OCR_CONTEXT_WORDS: &[(&str, &[&str])] = &[
    ("بد", &["به"]), ("کد", &["که"]), ("کم", &["که"]), ("ابن", &["این"]), ("بک", &["یک"]), ("نا", &["تا"]), ("ان", &["آن", "از", "این"]),
    ("نشت", &["نشست"]), ("نشته", &["نشسته"]), ("نشتند", &["نشستند"]), ("نیت", &["نیست"]), ("مزد", &["میزد"]), ("کی", &["کسی"]),
    ("مجلی", &["مجلس"]), ("نکا", &["نگاه"]), ("لکاه", &["نگاه"]), ("بادشا", &["پادشاه"]), ("حکونه", &["چگونه"]), ("کنشت", &["گذشت"]),
    ("جد", &["چه"]), ("بساز", &["پس از"]), ("یا", &["پا", "با", "بیا"]), ("با", &["پا", "یا"]), ("بر", &["پر", "به", "پسر"]),
    ("بس", &["پس"]), ("بی", &["پی"]), ("یس", &["پس"]), ("باد", &["یاد"]), ("بیش", &["پیش"]), ("کل", &["گل"]),
];

/// Misreadings found by setting four scanned books beside their typed text: each is common in the scans and as good
/// as never right in the typed books (a word that is right elsewhere, as «جهل», «انکار», «کاوش», «باهاش», is not here)
const OCR_SCANNED_WORDS: &[(&str, &str)] = &[
    ("کجل", "کچل"),
    ("نشت", "نشست"),
    ("نشتند", "نشستند"),
    ("مینشت", "می\u{200c}نشست"),
    ("کاو", "گاو"),
    ("بای", "پای"),
    ("باشاها", "پاشاها"),
    ("باشا", "پاشا"),
    ("جی", "چی"),
    ("فیرآت", "قیرآت"),
    ("لکاه", "نگاه"),
    ("نکا", "نگاه"),
    ("نکو", "نگو"),
    ("برهاش", "پرهاش"),
    ("برهای", "پرهای"),
    ("دربی", "در پی"),
    ("حکونه", "چگونه"),
    ("هامیا", "هامپا"),
    ("بادشا", "پادشاه"),
    ("بجدهای", "بچه\u{200c}های"),
    ("بجد", "بچه"),
    ("بجداش", "بچه\u{200c}اش"),
    ("بجمهای", "بچه\u{200c}های"),
    ("بجمعای", "بچه\u{200c}های"),
    ("نمیدائم", "نمی\u{200c}دانم"),
    ("کردوها", "گردوها"),
    ("ار", "از"),
    ("یس", "پس"),
    ("یش", "پیش"),
    ("بج", "پچ"),
    ("کنشته", "گذشته"),
    ("کنشت", "گذشت"),
    ("گرت", "کرت"),
    ("ابنها", "اینها"),
    ("انها", "آنها"),
    ("ویرون", "و بیرون"),
    ("کرکها", "گرگ\u{200c}ها"),
    ("مکس", "مگس"),
    ("بعزن", "به زن"),
    ("بعزنش", "به زنش"),
    ("بک", "یک"),
    ("دیسکر", "دیگر"),
    ("بمهم", "به هم"),
    ("عل", "عسل"),
    ("باشو", "پاشو"),
    ("خوشکل", "خوشگل"),
    ("شنیدام", "شنیده\u{200c}ام"),
    ("اسپها", "اسب\u{200c}ها"),
    ("وجیاول", "و چپاول"),
    ("استانبولجی", "استانبول\u{200c}چی"),
    ("بهوسیله", "به وسیله"),
    ("بوسیله", "به\u{200c}وسیله"),
    ("بوسیده", "پوسیده"),
    ("بدروی", "به روی"),
    ("آندبایجان", "آذربایجان"),
    ("اذربایجان", "آذربایجان"),
    ("بکردند", "بگردند"),
    ("بکردیم", "بگردیم"),
    ("بوروس", "پوروس"),
    ("سیور", "سپور"),
    ("جیلان", "چیلان"),
    ("کیب", "کیپ"),
    ("بکهو", "یکهو"),
    ("قسهی", "قصه\u{200c}ی"),
    ("کندماش", "گنده\u{200c}اش"),
    ("شکنه", "شکسته"),
    ("بشمها", "پشم\u{200c}ها"),
    ("چشش", "چشمش"),
    ("یشتر", "بیشتر"),
    ("صندوفخانه", "صندوقخانه"),
    ("جال", "چال"),
    ("بسیارر", "بسپارد"),
    ("وکل", "و گل"),
    ("صاحیعلی", "صاحبعلی"),
    ("بوستهام", "پوسته\u{200c}ام"),
    ("میرالی", "می\u{200c}دانی"),
    ("بیک", "بیگ"),
    ("آندی", "آذری"),
    ("تعین", "تعیین"),
    ("کرمی", "گرمی"),
    ("آذر پای جان", "آذربایجان"),
    ("آذر پایجان", "آذربایجان"),
    ("آذر با بجانی", "آذربایجانی"),
    ("آذر بایجان", "آذربایجان"),
    ("احمد حین", "احمدحسین"),
    ("کجل حمزه", "کچل حمزه"),
    ("هی کرد", "می\u{200c}کرد"),
    ("هی کردند", "می\u{200c}کردند"),
    ("هی کردم", "می\u{200c}کردم"),
    ("هی شد", "می\u{200c}شد"),
    ("هی رفت", "می\u{200c}رفت"),
    ("هی ماند", "می\u{200c}ماند"),
    ("هی دانست", "می\u{200c}دانست"),
    ("هی ترسم", "می\u{200c}ترسم"),
    ("هی توان", "می\u{200c}توان"),
    ("هی رسد", "می\u{200c}رسد"),
    ("هی گفت", "می\u{200c}گفت"),
    ("سر کنشت", "سرگذشت"),
    ("با بین", "پایین"),
    ("یا بین", "پایین"),
    ("روز کار", "روزگار"),
    ("روز کاری", "روزگاری"),
    ("بای کاو", "پای گاو"),
    ("بر زدن", "پرزدن"),
    ("عزرا بیل", "عزراییل"),
    ("نه کلاغه", "ننه کلاغه"),
    ("راست میکوبی", "راست می\u{200c}گویی"),
    ("راست می‌کوبی", "راست می\u{200c}گویی"),
    ("فوج علی", "قوچ\u{200c}علی"),
    ("و فنی", "وقتی"),
    // (the title page of «شش مقاله درباره‌ی شناخت و تاریخ»: the pen name «بهرنگ» in a hand-drawn letter, and «شش»)
    ("یهونکک", "بهرنگ"),
    ("بهونکک", "بهرنگ"),
    ("شت مقاله", "شش مقاله"),
];

/// The words above, one or two at a time, by whole words only; punctuation may hang on either side
fn mend_scanned_words(t: &str) -> String {
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    let map = MAP.get_or_init(|| OCR_SCANNED_WORDS.iter().copied().collect());
    const MARKS: &[char] = &['«', '»', '(', ')', '،', '.', '؛', ':', '!', '؟', '"'];
    let toks: Vec<&str> = t.split(' ').collect();
    let mut out: Vec<String> = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        let a = toks[i].trim_start_matches(MARKS);
        let lead = &toks[i][..toks[i].len() - a.len()];
        // three words, then two («آذر پای جان», «آموز کار»): only the last may carry punctuation
        let mut done = false;
        for n in [3usize, 2] {
            let Some(last) = toks.get(i + n - 1) else { continue };
            let inner = &toks[i + 1..i + n - 1];
            if a.trim_end_matches(MARKS).len() != a.len() || inner.iter().any(|w| w.trim_matches(MARKS).len() != w.len()) {
                continue;
            }
            let last_core = last.trim_end_matches(MARKS);
            let key = std::iter::once(a).chain(inner.iter().copied()).chain(std::iter::once(last_core)).collect::<Vec<_>>().join(" ");
            if let Some(to) = map.get(key.as_str()) {
                out.push(format!("{lead}{to}{}", &last[last_core.len()..]));
                i += n;
                done = true;
                break;
            }
        }
        if done {
            continue;
        }
        let core = a.trim_end_matches(MARKS);
        match map.get(core) {
            Some(to) => out.push(format!("{lead}{to}{}", &a[core.len()..])),
            None => out.push(toks[i].to_string()),
        }
        i += 1;
    }
    let t = out.join(" ");
    // «ابن» is «این», but not in «ابن سینا»; «بساز» is «پس از» before a time
    let t = sub(r"(?<![\p{L}\x{200c}])ابن(?= (?!سینا|خلدون|بطوطه|مقفع|عربی|ملجم|زیاد|سعد|الوقت|بابویه|یمین|اثیر|رشد|هیثم)\p{L})", "این", &t);
    let t = sub(r"(?<![\p{L}\x{200c}])بساز(?= (?:چند|آن|این|مدتی|یک|مرگ|سال|ماه))", "پس از", &t);
    // «آموز کار» is «آموزگار», but not after «دانش»: «دانش‌آموز کار می‌کند»
    sub(r"(?<![\p{L}\x{200c}])(?<!دانش[ \x{200c}])آموز کار(ی|ان)?(?![\p{L}\x{200c}])", "آموزگار\\1", &t)
}

/// Words of the tales that lose to a commoner lookalike in a model of news («اسب» to «است», «گربه» to «گریه»)
const OCR_CONTEXT_KEEP: &[&str] = &[
    "اسب", "اسبش", "بز", "بزها", "چیت", "آی", "کی", "گربه", "گنج", "مشت", "فرار", "باز", "جان", "آب", "آبش", "آبها", "آب‌ها", "دهن", "اس", "بام",
    "پاشد", "پاشدند", "پاشیم", "برید", "برود", "ته", "نه", "بر", "به", "در", "که", "آن", "قاز", "قازها", "قازهای", "خزید", "گاری", "مورتوز", "بو",
    "ناز", "یا", "نا", "سگه", "وای", "بعلی", "قیامیان", "بعض", "خل", "چه‌ان", "درکن", "تور", "دوید", "پاشید", "شگفت", "چایی", "چائی", "دوزی",
    "بپر", "برکه", "داد", "چی", "پر", "یه", "بی",
];

/// The second reading of a scan: a real word in the wrong place («بیش برد», «ابن امر», «کجل یکی از», «بد قدردانی»),
/// put right by the words on its two sides, as the speech model's word pairs know them. Each word may become one of its
/// lookalikes when that fits its neighbours by more than the change costs
fn mend_in_context(t: &str) -> String {
    let Some(pairs) = crate::vocab::word_pairs() else { return t.to_string() };
    let base: f32 = std::env::var("KHANA_CTX_PENALTY").ok().and_then(|v| v.parse().ok()).unwrap_or(4.0);
    // (the model is of news and talk: «است» is so common there that it would push out «اسب»; a word's own commonness
    // counts only in part)
    let beta: f32 = std::env::var("KHANA_CTX_BETA").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5);
    let unknown_cost = 22.0f32;
    let mut out = String::with_capacity(t.len());
    for sentence in t.split_inclusive(['.', '!', '؟', '?', '؛', ':', '«', '»', '(', ')', '،', '\n']) {
        let toks: Vec<&str> = sentence.split(' ').collect();
        let core = |w: &str| -> String { w.trim_matches(|c: char| !(c.is_alphabetic() || c == '\u{200c}')).to_string() };
        let mut fixed: Vec<String> = toks.iter().map(|w| core(w)).collect();
        for i in 0..toks.len() {
            let w = fixed[i].clone();
            // (a word the model lacks, as «خواهد», is left: the steps before have already put right what is no word)
            if w.chars().count() < 2 || kept_word(&w) || OCR_CONTEXT_KEEP.contains(&w.as_str()) || pairs.alone(&w).is_none() || !w.chars().all(|c| ('ء'..='ی').contains(&c) || c == 'آ' || c == '\u{200c}') {
                continue;
            }
            let prev = (i > 0).then(|| fixed[i - 1].clone()).filter(|p| !p.is_empty());
            let next = toks.get(i + 1).map(|n| core(n)).filter(|n| !n.is_empty());
            let fit = |c: &str| -> f32 {
                let here = match &prev { Some(p) => pairs.after(p, c), None => pairs.alone(c) };
                let Some(here) = here else { return unknown_cost * 2.0 };
                here + next.as_ref().and_then(|n| pairs.after(c, n)).unwrap_or(unknown_cost) - beta * pairs.alone(c).unwrap_or(0.0)
            };
            let own = fit(&w);
            let mut best: Option<(f32, String)> = None;
            let mut consider = |c: String, extra: f32| {
                if c == w || pairs.alone(&c).is_none() {
                    return;
                }
                let k = fit(&c) + base + extra;
                if k < own && best.as_ref().is_none_or(|b| k < b.0) {
                    best = Some((k, c));
                }
            };
            let chars: Vec<char> = w.chars().collect();
            for (j, ch) in chars.iter().enumerate() {
                for (a, to, extra) in OCR_CONTEXT_SWAPS {
                    if a == ch {
                        for b in to.iter() {
                            // (not «نکند» and «بکند»: a verb's «ن» and «ب» say opposite things, and its neighbours fit
                            // both; nor «کشیدی» and «کشیدن» at the end)
                            if (j == 0 && matches!((a, b), ('ن', 'ب') | ('ب', 'ن') | ('ن', 'ی') | ('ی', 'ن')) && chars.len() >= 3)
                                || (j + 1 == chars.len() && matches!((a, b), ('ی', 'ن') | ('ن', 'ی')))
                                // (nor a verb's person: «کرده‌اند» and «کرده‌اید», «می‌کنید» and «می‌کنند»)
                                || (j + 2 == chars.len() && chars[j + 1] == 'د' && matches!((a, b), ('ی', 'ن') | ('ن', 'ی') | ('ت', 'ن') | ('ن', 'ت')))
                            {
                                continue;
                            }
                            let mut x = chars.clone();
                            x[j] = *b;
                            consider(x.into_iter().collect(), *extra);
                        }
                    }
                }
            }
            if let Some((_, to)) = OCR_CONTEXT_WORDS.iter().find(|(a, _)| *a == w) {
                for c in to.iter() {
                    consider(c.to_string(), 0.5);
                }
            }
            if let Some((_, c)) = best {
                fixed[i] = c;
            }
        }
        let mut words = Vec::with_capacity(toks.len());
        for (k, tok) in toks.iter().enumerate() {
            let c = core(tok);
            words.push(if c.is_empty() || c == fixed[k] { tok.to_string() } else { tok.replacen(&c, &fixed[k], 1) });
        }
        out.push_str(&words.join(" "));
    }
    out
}

/// «ستار کان», «سر کرم», «جادو کری», «تحسین کنند کان»: a word broken in two, often with its «گ» read as «ک»,
/// joined again when the whole is a common word and far likelier than the two halves
fn join_split_words(t: &str) -> String {
    if crate::vocab::word_costs().is_empty() {
        return t.to_string();
    }
    const NOT_HALF: &[&str] = &["و", "به", "در", "از", "با", "را", "که", "تا", "این", "آن", "می", "نمی", "هر", "یک", "بی", "نه", "هم", "چه", "یا", "او", "من", "تو", "ما", "شما", "اگر", "پس", "بر"];
    let words: Vec<&str> = t.split(' ').collect();
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    let mut i = 0;
    let letter = |c: char| ('ء'..='ی').contains(&c) || c == 'آ';
    let plain = |w: &str| w.chars().count() >= 2 && w.chars().all(letter);
    const MARKS: &[char] = &['«', '»', '(', ')', '،', '.', '؛', ':', '!', '؟', '"'];
    while i < words.len() {
        let a = words[i].trim_start_matches(MARKS);
        let b = words.get(i + 1).map(|b| b.trim_end_matches(MARKS)).unwrap_or("");
        if i + 1 < words.len() && plain(a) && plain(b)
            && let Some(j) = join_halves(a, b, NOT_HALF) {
            let (lead, tail) = (&words[i][..words[i].len() - a.len()], &words[i + 1][b.len()..]);
            out.push(format!("{lead}{j}{tail}"));
            i += 2;
            continue;
        }
        out.push(words[i].to_string());
        i += 1;
    }
    out.join(" ")
}

fn join_halves(a: &str, b: &str, not_half: &[&str]) -> Option<String> {
    {
        if not_half.contains(&a) || not_half.contains(&b) || kept_word(a) || kept_word(b) {
            return None;
        }
        let apart = word_cost(a) + word_cost(b);
        let mut tries = vec![format!("{a}{b}")];
        if let Some(r) = b.strip_prefix('ک') {
            tries.push(format!("{a}گ{r}"));
        }
        let best = tries.into_iter().map(|x| (word_cost(&x), x)).min_by(|x, y| x.0.total_cmp(&y.0)).unwrap();
        (best.0 <= 12.5 && best.0 + 7.0 <= apart && word_cost(b).min(word_cost(a)) >= 9.0).then_some(best.1)
    }
}

fn mend_ocr_page(text: &str) -> String {
    let mut t = sub(r#"(?<=[ء-یَ-ْ!؟])['"’”°*]+(?=[\s،.؛:)»]|$)|(?<![^\s(«])['"’”°*]+\s*(?=[ء-ی])"#, "", text);
    t = sub(r"\]([^\[\]]{1,60})\[", "[\\1]", &t);
    t = sub(r"(?<=[۰-۹])\((?=[\s،.؛]|$)", ")", &t);
    for (a, b) in OCR_MENDED {
        t = sub(&format!(r"(?<![\p{{L}}]){a}"), b, &t);
    }
    t = sub(r"(?<=\p{L}) مود(?=[\s.،؛:)]|$)", " نمود", &t);
    t = sub(r"(?<![\p{L}\x{200c}])فی (?=\p{L}+(?:د|ند|یم|م|ان)(?![\p{L}]))", "می\u{200c}", &t);
    // («هی داد زد», «هی شد», «هی دارم»: he kept on doing it; only verbs that cannot stand without «می» there)
    t = sub(
        r"(?<![\p{L}\x{200c}])[هح]ی (?=(?:کنم|کنی|کند|کنیم|کنند|آیم|آیی|آید|آیند|شوم|شوی|شود|شوند|خواه|گوید|گویم|گویی|گویند|بیند|بینم|بینی|بینند|داند|دانم|دانی|دانند|تواند|توانم|توانی|توانند)(?![\p{L}]))",
        "می\u{200c}",
        &t,
    );
    // «دی کند»: the same می, read with a د; the month دی is not followed by these
    t = sub(
        r"(?<![\p{L}\x{200c}])دی (?=(?:کنم|کنی|کند|کنیم|کنند|نماید|نمایند|آید|آیند|شود|شوند|گوید|گویند|توانم|تواند|توانند)(?![\p{L}]))",
        "می\u{200c}",
        &t,
    );
    // از read as «اذ» (only Arabic has that word: «و اذ قال»), بچه as «بجه», چیز as «جیز»
    t = sub(r"(?<![\p{L}\x{200c}])(?<!و )اذ(?= (?!قال|قلنا|ال|هم )\p{L})", "از", &t);
    t = sub(r"(?<![\p{L}\x{200c}])بجه(?=(?:\x{200c}?(?:ها|های|هایی|ای|ی|اش))?(?![\p{L}\x{200c}]))", "بچه", &t);
    t = sub(r"(?<![\p{L}\x{200c}])جیز(?=(?:ی|هایی|های|ها)?(?![\p{L}\x{200c}]))", "چیز", &t);
    // «ومی خورند», «ونمی دانند», «بی دربی»
    t = sub(r"(?<![\p{L}\x{200c}])و(ن?می)[ \x{200c}](?=\p{L}{2,})", "و \\1\u{200c}", &t);
    t = sub(r"(?<![\p{L}\x{200c}])بی دربی(?![\p{L}\x{200c}])", "پی‌درپی", &t);
    t = sub(r"(?<=به )کریه(?= (?:افتاد|می|انداخت|درآمد))|(?<![\p{L}\x{200c}])کریه(?= (?:می|نمی|کرد|کن|نکن|کنان))", "گریه", &t);
    t = sub(r"(?<![\p{L}\x{200c}])تروب(?=(?:های|ها|ی)?(?![\p{L}]))", "تروپ", &t);
    t = sub(r"(?<![\p{L}\x{200c}])إ(ز|ست)(?![\p{L}\x{200c}])", "ا\\1", &t);
    // the scanned «سیر حکمت در اروپا» and «کندوکاو»: words read wrong on every page
    t = sub(r"(?:کیرنیک|کبر ?نیک|کپر ?نیک|کیر ?نیک)(?![\p{L}\x{200c}])", "کپرنیک", &t);
    t = sub(r"(?<![\p{L}\x{200c}])وازکپرنیک", "و از کپرنیک", &t);
    t = sub(r"(?<![\p{L}\x{200c}])کرؤ ?ماه(?![\p{L}\x{200c}])", "کره\u{200c}ی ماه", &t);
    t = sub(r"(?<![\p{L}\x{200c}])(ن?می)\x{200c}?(کرد|بود|شد|زد|داد|خورد|برد|آورد|دید|گفت|رفت|داشت|گذاشت|خواست|نوشت|گرفت|ساخت) ند(و?)(?=\p{L}|(?![\p{L}\x{200c}]))", "\\1\u{200c}\\2ند \\3", &t);
    t = sub(r"(?<![\p{L}\x{200c}])(\p{L}{2,}ها)را(?=\p{L}{2})", "\\1 را ", &t);
    t = sub(r"(?<![\p{L}\x{200c}])(\p{L}{2,}ها)را(?![\p{L}\x{200c}])", "\\1 را", &t);
    t = sub(r"(?<![\p{L}\x{200c}])کنند ?[کگ]ان(?![\p{L}\x{200c}])", "کنندگان", &t);
    t = sub(r"(?<![\p{L}\x{200c}])جادو ?[کگ]ر(ی|ان)?(?![\p{L}\x{200c}])", "جادوگر\\1", &t);
    t = sub(r"(?<![\p{L}\x{200c}])باتقامات(?![\p{L}\x{200c}])", "با مقامات", &t);
    t = sub(r"(?<![\p{L}\x{200c}])مته\x{200c}?مین(?![\p{L}\x{200c}])", "متهمین", &t);
    t = sub(r"(?<![\p{L}\x{200c}])حبعون(?![\p{L}\x{200c}])", "جبعون", &t);
    t = sub(r"(?<![\p{L}\x{200c}])و ?نوای ماه بروانی ایلون(?![\p{L}\x{200c}])", "و تو ای ماه، بر وادی ایلون", &t);
    t = sub(r"(?<![\p{L}\x{200c}])برارو[یپ]ا", "بر اروپا", &t);
    t = sub(r"(?<![\p{L}\x{200c}])ارویا", "اروپا", &t);
    t = sub(r"(?<![\p{L}\x{200c}])اروپا(?=نشان|را|در|که)", "اروپا ", &t);
    t = sub(r"(?<![\p{L}\x{200c}])(سیر حکمت در) رویا(?![\p{L}\x{200c}])", "\\1 اروپا", &t);
    t = sub(r"(?<![\p{L}\x{200c}])و زال (?=و سروه|هم )", "وزال ", &t);
    t = sub(r"(?<![\p{L}\x{200c}])درو ?از ?کون(?![\p{L}\x{200c}])", "در واژگون", &t);
    t = sub(r"(?<![\p{L}\x{200c}])تلم(?![\p{L}\x{200c}])", "قلم", &t);
    t = sub(r"(?<![\p{L}\x{200c}])عر (?=کس|کسی|کدام|چه|یک|روز|جا|سال|دو|سه)", "هر ", &t);
    t = sub(r"(?<![\p{L}\x{200c}])یش یای(?![\p{L}\x{200c}])", "پیش پای", &t);
    t = sub(r"(?<![\p{L}\x{200c}])ی(شت|ای|نج|نجم|نجاه)(?![\p{L}\x{200c}])", "پ\\1", &t);
    t = sub(r"(?<![\p{L}\x{200c}])باب ژول(?![\p{L}\x{200c}])", "پاپ ژول", &t);
    t = sub(r"(?<![\p{L}\x{200c}])جه(?=سود|کسی|کار|چیز|طور|قدر)", "چه ", &t);
    t = sub(r"(?<![\p{L}\x{200c}])از ?[یب]ر ?سش", "از پرسش", &t);
    t = sub(r"(?<![\p{L}\x{200c}])[یب]ر ?سش(ها|های|هایی|ی)?(?![\p{L}\x{200c}])", "پرسش\\1", &t);
    t = sub(r"(?<![\p{L}\x{200c}])بمشقدم", "پیشقدم", &t);
    t = sub(r"(?<![\p{L}\x{200c}])می\x{200c}?سونان", "می\u{200c}سوزان", &t);
    t = sub(r"(?<![\p{L}\x{200c}])از ?مد ?گزیت(?![\p{L}\x{200c}])", "از مرکزیت", &t);
    t = sub(r"(?<![\p{L}\x{200c}])البته(?=در|که|این|آن)", "البته ", &t);
    t = sub(r"(?<![\p{L}\x{200c}])درا ینجا(?![\p{L}\x{200c}])", "در اینجا", &t);
    t = sub(r"(?<![\p{L}\x{200c}])ا ینجا(?![\p{L}\x{200c}])", "اینجا", &t);
    t = sub(r"(?<![\p{L}\x{200c}])طالع بدو(?![\p{L}\x{200c}])", "طالع بد و", &t);
    t = sub(r"(?<![\p{L}\x{200c}])آسما ?[فن]خراش", "آسمان\u{200c}خراش", &t);
    t = sub(r"(?<![\p{L}\x{200c}])کوسمو ?[کگ]ونی|کوسمو کنی(?![\p{L}\x{200c}])", "کوسموگونی", &t);
    t = sub(r"(?<![\p{L}\x{200c}])نازیست ?شناسی(?![\p{L}\x{200c}])", "تا زیست\u{200c}شناسی", &t);
    t = sub(r"(?<![\p{L}\x{200c}])(?<=طبیعت )کود(?![\p{L}\x{200c}])", "کور", &t);
    t = sub(r"(?<![\p{L}\x{200c}])(?<=منبع )نود(?![\p{L}\x{200c}])", "نور", &t);
    t = sub(r"(?<=\p{L}ها)د ?[کگ]ر ?[کگ]ون", " دگرگون", &t);
    t = sub(r"(?<![\p{L}\x{200c}])د ?[کگ]ر ?[کگ]ون(?![\p{L}\x{200c}])", "دگرگون", &t);
    t = sub(r"(?<![\p{L}\x{200c}])اعت ?با ?را ین(?![\p{L}\x{200c}])", "اعتبار این", &t);
    // «نگرفتهام», «کردهام»: a participle and «ام» (but «انگشتهام» is «انگشت‌هام»)
    t = sub_fn(r"(?<![\p{L}\x{200c}])(\p{L}{2,}(?:ته|ده))ام(?![\p{L}\x{200c}])", &t, |m| {
        if word_cost(&m[1]) <= 15.8 { format!("{}\u{200c}ام", &m[1]) } else { m[0].to_string() }
    });
    t = sub(r"(?<![\p{L}\x{200c}])حطود ?می[ \x{200c}]?", "چطور می\u{200c}", &t);
    t = sub(r"(?<![\p{L}\x{200c}])داش ?سرای ?عالی|دانشسرایعالی", "دانشسرای عالی", &t);
    t = sub(r"(?<![\p{L}\x{200c}])ذییس(?![\p{L}\x{200c}])", "رئیس", &t);
    t = sub(r"(?<![\p{L}\x{200c}])(ن?)خواهبد", "\\1خواهند", &t);
    t = sub(r"(?<=\p{L}{2}(?:ند|ید))که(?![\p{L}\x{200c}])", " که", &t);
    t = sub(r"(?<![\p{L}\x{200c}])بعداز(?![\p{L}\x{200c}])", "بعد از", &t);
    t = sub(r"(?<![\p{L}\x{200c}])إستجان|استجان(?![\p{L}\x{200c}])", "امتحان", &t);
    t = sub(r"(?<![\p{L}\x{200c}])سحیح", "صحیح", &t);
    t = sub(r"(?<![\p{L}\x{200c}])مر کناری(?![\p{L}\x{200c}])", "مرگباری", &t);
    t = sub(r"(?<![\p{L}\x{200c}])(?<=بدن )سر کرم", "سرگرم", &t);
    t = sub(r"(?<![\p{L}\x{200c}])دانش\. ?آموز", "دانش\u{200c}آموز", &t);
    t = sub(r"(?<![\p{L}\x{200c}])بر ?ه\x{200c}?ی ?انگیز", "برمی\u{200c}انگیز", &t);
    t = sub(r"(?<![\p{L}\x{200c}])[سم]ر ?[کگ]رمی", "سرگرمی", &t);
    t = sub(r"(?<![\p{L}\x{200c}])بیکار ?[کگ]ی(?=ها|های|(?![\p{L}\x{200c}]))", "بیکارگی\u{200c}", &t);
    t = sub(r"(?<![\p{L}\x{200c}])دیبلم", "دیپلم", &t);
    t = sub(r"(?<![\p{L}\x{200c}])دیپلمه?مای(?![\p{L}\x{200c}])", "دیپلمه\u{200c}های", &t);
    t = sub(r"(?<![\p{L}\x{200c}])جزمال ?اندوز", "جز مال\u{200c}اندوز", &t);
    t = sub(r"(?<![\p{L}\x{200c}])یول ?یرست", "پول\u{200c}پرست", &t);
    t = sub(r"(?<![\p{L}\x{200c}])و ?طر ?ژ ?[کگ]ار(?![\p{L}\x{200c}])", "و طرز کار", &t);
    t = sub(r"(?<![\p{L}\x{200c}])ابزادهم(?![\p{L}\x{200c}])", "ابزار هم", &t);
    t = sub(r"(?<=\p{L})و [کگ]ر ?نه(?![\p{L}\x{200c}])", " وگرنه", &t);
    t = sub(r"(?<![\p{L}\x{200c}])و [کگ]ر ?نه(?![\p{L}\x{200c}])", "وگرنه", &t);
    t = sub(r"(?<![\p{L}\x{200c}])دبیر ستان", "دبیرستان", &t);
    t = sub(r"(?<![\p{L}\x{200c}])خودا یمان", "خود ایمان", &t);
    t = sub(r"(?<![\p{L}\x{200c}])کار [کگ]ر(ها|های|ان|ی)?(?![\p{L}\x{200c}])", "کارگر\\1", &t);
    t = sub(r"(?<![\p{L}\x{200c}])[دذ] ?[کگ]ر ?[کگ]ون(ی|ها|های)?(?![\p{L}\x{200c}])", "دگرگون\\1", &t);
    t = sub(r"(?<![\p{L}\x{200c}])ازاین(?![\p{L}\x{200c}])", "از این", &t);
    t = sub(r"(?<![\p{L}\x{200c}])اکر(?![\p{L}\x{200c}])", "اگر", &t);
    t = sub(r"(?<![\p{L}\x{200c}])به(دست|عنوان|صورت|طرف|سوی|خاطر|وسیله)(?![\p{L}\x{200c}])", "به \\1", &t);
    t = sub(r"(?<![\p{L}\x{200c}])(ن?می)\x{200c}?حواه", "\\1\u{200c}خواه", &t);
    t = sub(r"(?<![\p{L}\x{200c}])دوس(?= نمره)", "روش", &t);
    t = sub(r"(?<![\p{L}\x{200c}])اذ(?=کیست|کجا|کی(?![\p{L}\x{200c}]))", "از ", &t);
    t = sub(r"(?<![\p{L}\x{200c}])(?<=مان |شان ) ?داو(?= )", "را و", &t);
    t = sub(r"(?<![\p{L}\x{200c}])به\x{200c}? ?تون بست", "به توپ بست", &t);
    t = sub(r"(?<![\p{L}\x{200c}])سرد داران(?![\p{L}\x{200c}])", "سرداران", &t);
    t = sub(r"(?<![\p{L}\x{200c}])درتبریز", "در تبریز", &t);
    t = sub(r"(?<=\p{L}{3})ازیک(?![\p{L}\x{200c}])", " از یک", &t);
    t = sub(r"(?<![\p{L}\x{200c}])ازیک(?![\p{L}\x{200c}])", "از یک", &t);
    t = sub(r"(?<![\p{L}\x{200c}])ویسر(?![\p{L}\x{200c}])", "و پسر", &t);
    t = sub(r"(?<![\p{L}\x{200c}])روز نامه", "روزنامه", &t);
    t = sub(r"(?<![\p{L}\x{200c}])نطیر(?![\p{L}\x{200c}])", "نظیر", &t);
    t = sub(r"(?<![\p{L}\x{200c}])بز[در] ?[کگ]وا[در](?![\p{L}\x{200c}])", "بزرگوار", &t);
    t = sub(r"(?<![\p{L}\x{200c}])مشر ?وط[به](?![\p{L}\x{200c}])", "مشروطه", &t);
    t = sub_fn(r"(?<![\p{L}\x{200c}])(را ?)?[کگ]ر ?فت(?=ن|ه|ار|ند|م|ی|یم|ید|(?![\p{L}\x{200c}]))", &t, |m| if m.get(1).is_some() { "را گرفت".into() } else { "گرفت".into() });
    t = sub_fn(r"(?<![\p{L}\x{200c}])(و)?نا ?بند ?[کگ]ان(?![\p{L}\x{200c}])", &t, |m| if m.get(1).is_some() { "و نمایندگان".into() } else { "نمایندگان".into() });
    // a verb and its «ند» read apart: «بخور ند», «بردار ند» («ند» alone is no word)
    t = sub_fn(r"(?<![\p{L}\x{200c}])(\p{L}{2,}) ند(?:(و)(?=\p{L}{2})|(?![\p{L}\x{200c}]))", &t, |m| {
        let x = &m[1];
        let short = ["را", "ما", "پر", "بر", "که", "نه", "تر", "سر", "در", "هر", "تو", "او"].contains(&x);
        if !short && word_cost(&format!("{x}ند")) <= 14.0 && (m.get(2).is_none() || x.chars().count() >= 3) {
            format!("{x}ند{}", if m.get(2).is_some() { " و" } else { "" })
        } else {
            m[0].to_string()
        }
    });
    // Latin junk from specks: «4rU^», «U;l,i;:/»
    t = sub(r"(?<!\S)(?=[A-Za-z0-9^;:,/.*]*[\^;])(?=[A-Za-z0-9^;:,/.*]*[A-Za-z])[A-Za-z0-9^;:,/.*]{3,10}(?!\S)", "", &t);
    t = sub(r"(?<!\S)(?=\d[A-Za-z]|[A-Za-z]+\d)[A-Za-z0-9^]{3,6}(?!\S)", "", &t);
    // «دا» for «را»: «دنیا دا با همه», «او دا»; Persian has no «دا» (Azeri does, but its «دا» is not after these)
    // (but not where «دا» is itself the word talked of: «حرف اضافه‌ی دا،», «دا نیز جانشین ... است», «قیش دا»)
    t = sub(r"(?<![\p{L}\x{200c}])شا[کگ]ر ?دا ?ن(شان|ش|م|ت)?(?![\p{L}\x{200c}])", "شاگردان\\1", &t);
    t = sub_fn(r"([\p{L}\x{200c}]+) دا( [\p{L}\x{200c}]+|(?=[.!؟])|$)", &t, |m| {
        let (a, b) = (&m[1], m[2].trim());
        let talked_of = ["اضافه", "اضافه\u{200c}ی", "قیش", "هی", "می", "دی", "ای"].contains(&a) || a.ends_with("ها") || ["نیز", "به", "ده", "=", "است"].contains(&b);
        if talked_of { m[0].to_string() } else { format!("{a} را{}", &m[2]) }
    });
    t = join_split_words(&t);
    t = sub_fn(r"[\w\x{200c}]+", &t, |m| glued_short_word(&m[0]).or_else(|| one_letter_too_many(&m[0])).or_else(|| plural_read_as_indefinite(&m[0])).unwrap_or_else(|| m[0].to_string()));
    // «بی برد»: پی بردن (to find out) with its dots lost; «بی» never comes before these
    t = sub(r"(?<![\p{L}\x{200c}])بی (?=(?:ن?ب?برد(?:ن|ه|م|ی|یم|ید|ند)?|ن?می\x{200c}?برد(?:م|ی|یم|ید|ند)?|ببر(?:م|ی|یم|ید|ند))(?![\p{L}\x{200c}]))", "پی ", &t);
    // the writer's name, the degree sign's word, and the words of «دومرول»
    t = sub(r"(?<![\p{L}\x{200c}])بهر ?ن[کگ]ی(?![\p{L}\x{200c}])", "بهرنگی", &t);
    t = sub(r"(?<![\p{L}\x{200c}])سا?ن ?تی ?[کگ] ?را[دذ](?![\p{L}\x{200c}])", "سانتی\u{200c}گراد", &t);
    t = sub(r"(?<![\p{L}\x{200c}])برعز[دذر]ا([یئ])یل(?![\p{L}\x{200c}])", "بر عزرا\\1یل", &t);
    t = sub(r"(?<![\p{L}\x{200c}])عز[دذ]ا([یئ])یل(?![\p{L}\x{200c}])", "عزرا\\1یل", &t);
    t = sub(r"(?<![\p{L}\x{200c}])آموزش ?و ?[یبس]{1,2}رورش(?![\p{L}\x{200c}])", "آموزش و پرورش", &t);
    t = sub_fn(r"[\w\x{200c}]+", &t, |m| mend_lost_dots(&m[0]).unwrap_or_else(|| m[0].to_string()));
    t = sub(r"(?<![\p{L}\x{200c}])(?:لنه|تنه|نته|فته|بنه) کلاغه(?![\p{L}\x{200c}])", "ننه کلاغه", &t);
    t = sub(r"(?<![\p{L}\x{200c}])صعد بهر[نکگ]{1,2}ی(?![\p{L}\x{200c}])", "صمد بهرنگی", &t);
    t = sub(r"(?<![\p{L}\x{200c}])مشد(?![\p{L}\x{200c}])", "می\u{200c}شد", &t);
    t = sub(r"(?<=\p{L}{3})ک(رانه|رایانه|رایان|رایی|راترین)(?=ی?(?![\p{L}]))", "گ\\1", &t);
    t = sub(r"(?<![\p{L}])فمی(?=[\s\x{200c}]\p{L}+(?:د|ند|یم|م|ان)(?![\p{L}]))", "نمی", &t);
    t = sub(r"(?<![\p{L}])(اجما|احتما)لً", "\\1لاً", &t);
    t = sub(r"نزاد", "نژاد", &t);
    t = sub(r"(?<![\p{L}])استرات[رز]", "استراتژ", &t);
    t = crate::normfa::join_compounds(&t);
    t = sub(r"(?<=\p{L}) (ها|های|هایی|هایشان|هایش|ترین)(?![\p{L}])", "\u{200c}\\1", &t);
    t = sub(r"(?<![\p{L}\x{200c}])(ن?می) (?=\p{L})", "\\1\u{200c}", &t);
    sub_fn(r"[\p{L}\x{200c}]+", &t, |m| m[0].split('\u{200c}').map(mend_word).collect::<Vec<_>>().join("\u{200c}"))
}

/// Whole words only: «خبر های» must not be taken for a phrase that begins inside it
fn mend_phrases(t: &str) -> String {
    let mut t = t.to_string();
    for (a, b) in OCR_PHRASES {
        if t.contains(a) {
            t = sub(&format!(r"(?<![\p{{L}}\x{{200c}}]){a}(?![\p{{L}}\x{{200c}}])"), b, &t);
        }
    }
    t
}

/// Parts that belong to the word beside them: a half space next to one stays
const HALF_SPACE_PARTS: &[&str] = &[
    "می", "نمی", "به", "بی", "نا", "هم", "پیش", "پس", "باز", "فرو", "بر", "در", "ها", "های", "هایی", "هاش", "هام", "هات", "هایش", "هایم", "هایت",
    "هاشان", "هامان", "هاتان", "هایشان", "هایمان", "هایتان", "ای", "ام", "ات", "اش", "تر", "ترین", "ترها", "ترین\u{200c}ها", "شان", "مان", "تان", "اند", "ایم",
    "اید", "است", "بود", "بودند", "شده", "کرده", "خورده", "گرفته", "زده", "داده", "بسته", "گو", "گوی", "وگو", "وجو", "ور", "وار", "مند", "دار", "پور", "زاده",
    "خان", "بیگ", "آقا", "خانم", "پاشا", "الله", "ال", "اوغلو", "قیزی", "تا", "نیم", "غیر", "ضد", "فوق", "چی", "باشی",
];

/// «بررسی‌کتاب», «می‌دانیم‌که»: in tight old print the narrow gap between two words looks like a half space, and the voice
/// then says them as one. They are parted when the lists do not know the pair and each side is an ordinary word by itself.
fn words_apart(text: &str) -> String {
    if !text.contains('\u{200c}') || crate::vocab::word_costs().is_empty() {
        return text.to_string();
    }
    let known = |w: &str| in_v(w) || crate::lexicon::is_dictionary_word(w) || crate::vocab::word_costs().contains_key(w.replace('\u{200c}', "").as_str());
    let word = |w: &str| len(w) >= 2 && !HALF_SPACE_PARTS.contains(&w) && word_cost(w) <= 13.0;
    sub_fn(r"[\p{L}\x{0654}]+(?:\x{200c}[\p{L}\x{0654}]+)+", text, |m| {
        let whole = m[0].to_string();
        if known(&whole) || kept_word(&whole) {
            return whole;
        }
        let parts: Vec<&str> = whole.split('\u{200c}').collect();
        let mut out = parts[0].to_string();
        for (i, p) in parts.iter().enumerate().skip(1) {
            let left = parts[i - 1];
            // («می‌دانیم»: a verb after its «می» is a word with it; «یواش‌یواش» is one word said twice)
            let verb = i >= 2 && matches!(parts[i - 2], "می" | "نمی");
            let apart = (word(left) || verb && len(left) >= 2) && word(p) && left != *p && !known(&format!("{left}\u{200c}{p}"));
            out.push(if apart { ' ' } else { '\u{200c}' });
            out.push_str(p);
        }
        out
    })
}

pub fn fix_ocr_farsi(text: &str) -> String {
    // «حقدهای»: عقده‌های with its ع read as ح and its ه lost; before the first pass, which would take «دهای» for «ده‌ای»
    let t = sub(r"(?<![\p{L}\x{200c}])حقد(?:ه\x{200c}?)?(?=(?:های|ها)(?![\p{L}\x{200c}]))", "عقده\u{200c}", text);
    let t = sub(r"(?<![\p{L}\x{200c}])حقده(?=(?:\x{200c}?(?:ای|ی))?(?![\p{L}\x{200c}]))", "عقده", &t);
    // «بره‌ی انگیزد» (برمی‌انگیزد), «مشر وطب» (مشروطه): before the first pass, which reads them as «بده‌ی», «وطن»
    let t = sub(r"(?<![\p{L}\x{200c}])بر ?ه\x{200c}?ی ?انگیز", "برمی\u{200c}انگیز", &t);
    let t = sub(r"(?<![\p{L}\x{200c}])مشر ?وط[به](?![\p{L}\x{200c}])", "مشروطه", &t);
    words_apart(&mend_in_context(&mend_scanned_words(&mend_ocr_page(&fix_ocr_farsi_first(&t)))))
}

fn fix_ocr_farsi_first(text: &str) -> String {
    let mut t = translate_map(&nfkc(text), YEH_KAF).replace('ة', "ه");
    t = fa_digits(&t);
    t = sub_fn(r"([^\W\d]+) ?([۰-۹]+)([^\W\d]+)\b", &t, |m| {
        if len(&m[3]) == 1 && &m[3] != "و" { format!("{}{} {}", &m[1], &m[3], &m[2]) } else { m[0].to_string() }
    });
    t = sub("ک\u{064e}", "گ", &t);
    t = sub(r"(?<![\d۰-۹])\+|\+(?![\d۰-۹])", "", &t);
    if t.contains('«') && !t.contains('»') {
        t = sub_n(r"[()](?=[^«]*$)", "»", &t, 1);
    }
    t = sub(r"\(\(|[%!][%!,\s]*(?=[^\W\d])", "«", &t);
    t = sub(r"\((?=[^()«»]{1,60}»)", "«", &t);
    t = sub(r"[%]+", "", &t);
    t = sub(r"[@/]{2,}", " ", &t);
    t = sub(r"(?<![\w‌])ب(?=آ)", "به ", &t);
    t = sub_fn(r"([ء-ی]+)-([ء-ی]+)", &t, |m| if len(&m[1]).min(len(&m[2])) <= 2 { format!("{}{}", &m[1], &m[2]) } else { m[0].to_string() });
    t = sub(r"(?<!\S)-+[^\s-]{0,3}-+(?!\S)", " ", &t);
    t = sub(r"(?:[-'’]{1,2}){2,}[ء-ی]?(?=\s|$)", "", &t);
    t = sub(r"[-'’]{3,}", " ", &t);
    t = sub(r"(?<=[ء-ی])\((?=[ء-ی])", " ", &t);
    t = sub(r"(?<=[ء-ی]) [۰-۹]{1,2} (?!و [۰-۹])(?=(?:برای|و|در|که|به|از|را|با|نیز|هم|بود|است|این|آن|تا|اما|یا)(?![ء-ی]))", " ", &t);
    t = sub(r"\(\s*»|«\s*\)", " ", &t);
    t = sub(r"(?<=[ء-ی])(?<!ه)ء(?=\s|$)", "", &t);
    t = sub(r"»(?=ای(?![\w]))", "\u{200c}", &t);
    t = sub(r"(?<=[ء-ی]ه) (اند|ایم|اید)(?![\w])", "\u{200c}\\1", &t);
    t = sub(r"(?<=[ء-ی])[۰-۹]{1,2}(?=[\s،.؛:»)]|$)", "", &t);
    t = sub(r"(?<=[ء-ی]ه) ی(?!\S)", "\u{200c}ی", &t);
    t = sub_fn(r"(?<!\S)[ء-ًیآا](?!\S)", &t, |m| if &m[0] == "و" { "و".into() } else { String::new() });
    t = sub(r"(?<![\w])أ(?=\w)", "ا", &t);
    t = sub(r"(?<!\S)[A-Za-z]{1,2}(?!\S)|[<>|]", "", &t);
    if t.matches('(').count() > t.matches(')').count() {
        t = sub(r"\((?![^()]*\))", "", &t);
    }
    t = strip(&sub(r"\s{2,}", " ", &t)).to_string();
    t = sub(r"(?<![\w‌])بس از(?![\w‌])", "پس از", &t);
    t = mend_phrases(&t);
    t = sub_fn(r"[\w‌]+", &t, |m| lk(OCR_GLUED, &m[0]).unwrap_or(&m[0]).to_string());
    t = sub(r"(?<=[ء-ی])ه(اند|ایم|اید)(?![\w])", "ه\u{200c}\\1", &t);
    t = sub(r"(?<=[ء-ی]{4})ه(است)(?![\w])", "ه\u{200c}\\1", &t);
    let vocab = farsi_words();
    if vocab.is_empty() {
        return t;
    }
    let have_sp = nllb_sp().is_some();

    let mut out: Vec<String> = Vec::new();
    for w in t.split(' ') {
        let core = word_core(w);
        let options = swap_options(&core);
        if core.is_empty() || unlisted_word(&core) || options.iter().map(|o| o.len()).product::<usize>() > 64
            || (options.iter().all(|o| o.len() == 1) && !core.chars().any(|c| lk(OCR_CONFUSE, &c.to_string()).is_some()))
        {
            out.push(w.to_string());
            continue;
        }
        let cands = product(&options);
        let mut best = min_rank(&cands, &core).unwrap();
        if best != core && !OCR_PREFER.contains(&best.as_str()) && !in_v(&best) {
            best = core.clone();
        }
        let clearly_better = word_cost(&core) >= 12.0 && word_cost(&best) + 4.5 <= word_cost(&core);
        let sp_better = have_sp && sp_len(&best) < sp_len(&core) && word_cost(&best) <= word_cost(&core) + 1.0;
        if best != core && !OCR_PREFER.contains(&best.as_str()) && in_v(&core) && !clearly_better && !sp_better {
            best = core.clone();
        }
        if best != core && best.contains('پ') && in_v(&core) && !clearly_better && !sp_better {
            best = core.clone();
        }
        let listed = in_v(&best);
        let rare_or_split = if have_sp { sp_len(&best) >= 3 || word_cost(&best) >= 13.5 } else { word_cost(&best) >= 13.5 };
        if (!listed || rare_or_split) && !OCR_PREFER.contains(&best.as_str()) {
            let cc: Vec<char> = core.chars().collect();
            let mut alt: Vec<String> = Vec::new();
            for (i, c) in cc.iter().enumerate() {
                for r in lk(OCR_CONFUSE, &c.to_string()).unwrap_or("").chars() {
                    // «ک» for «ی» only at the end of a word («براک» → «برای»); in the middle it misfires («فکو»)
                    if *c == 'ک' && r == 'ی' && i + 1 != cc.len() {
                        continue;
                    }
                    let mut x: String = cc[..i].iter().collect();
                    x.push(r);
                    x.extend(cc[i + 1..].iter());
                    alt.push(x);
                }
            }
            let br = rank(&best, &core).1;
            let bc = word_cost(&best);
            alt.retain(|a| {
                (in_v(a) || a.starts_with("خواه") || a.starts_with("نخواه"))
                    && ((!listed && word_cost(a) <= if cc.len() <= 4 { 12.0 } else { 17.0 }) || rank(a, &core).1 < br || a.starts_with("خواه") || a.starts_with("نخواه"))
                    && (!listed || (word_cost(a) <= 12.5 && word_cost(a) + 4.0 <= bc))
                    // (a word of the dictionary stays, unless it is a very rare one that looks like a common one)
                    && (!in_v(&core) || (word_cost(&core) >= 15.5 && word_cost(a) <= 12.0) || word_cost(a) + 8.0 <= word_cost(&core))
            });
            if !alt.is_empty() {
                best = min_rank(&alt, &core).unwrap();
            }
        }
        out.push(replace_all(w, &core, &best));
    }

    let glue = ["را", "از", "که", "به", "با", "در", "هیچ", "هیج", "این", "آن"];
    let mut k = 0;
    while k < out.len() {
        let core = word_core(&out[k]);
        let cc: Vec<char> = core.chars().collect();
        let mut parts: Option<Vec<String>> = None;
        // A word already joined with a zero-width non-joiner («این‌های») is a compound, not two words
        // (nor is a word the list lacks: «کفترها» is not «گفت رها»)
        if cc.len() >= 6 && !unlisted_word(&core) && !core.contains('\u{200c}') && (!in_v(&core) || word_cost(&core) >= 15.0) {
            let n = cc.len();
            let mut dp = vec![f32::INFINITY; n + 1];
            let mut prev = vec![0usize; n + 1];
            let mut seg_w: Vec<String> = vec![String::new(); n + 1];
            dp[0] = 0.0;
            for i in 0..n {
                if !dp[i].is_finite() {
                    continue;
                }
                for j in (i + 1)..=n {
                    let l = j - i;
                    let raw: String = cc[i..j].iter().collect();
                    let (sw, sc) = if l == 1 {
                        if raw == "و" && i >= 2 && j + 2 <= n { (raw, Some(8.2f32)) } else { (raw, None) }
                    } else {
                        let sw = best_swap(&raw);
                        let c = word_cost(&sw);
                        let ok = match l {
                            2 => c <= 10.0,
                            3 => c <= 11.8,
                            _ => c <= 13.0,
                        };
                        (sw, ok.then_some(c))
                    };
                    if let Some(sc) = sc {
                        let cand = dp[i] + sc + 1.5;
                        if cand < dp[j] {
                            dp[j] = cand;
                            prev[j] = i;
                            seg_w[j] = sw;
                        }
                    }
                }
            }
            if dp[n].is_finite() && prev[n] > 0 {
                let mut segs = Vec::new();
                let mut cur = n;
                while cur > 0 {
                    segs.push(seg_w[cur].clone());
                    cur = prev[cur];
                }
                segs.reverse();
                const FUNC_SHORT: &[&str] = &["و", "به", "در", "از", "با", "را", "که", "تا", "این", "آن", "می", "نمی"];
                let ok_multi = if segs.len() == 2 {
                    let (a, b) = (&segs[0], &segs[1]);
                    (FUNC_SHORT.contains(&a.as_str()) || (len(a) >= 2 && word_cost(a) <= 10.5))
                        && (FUNC_SHORT.contains(&b.as_str()) || (len(b) >= 3 && word_cost(b) <= 11.5))
                } else {
                    segs.len() >= 3
                        && (n >= 10 || segs.iter().all(|s| FUNC_SHORT.contains(&s.as_str()) || (len(s) >= 4 && word_cost(s) <= 11.5)))
                        && segs.iter().filter(|s| !FUNC_SHORT.contains(&s.as_str())).all(|s| len(s) >= 3 && word_cost(s) <= 11.5)
                };
                if segs.len() >= 2 && segs.iter().all(|s| !s.is_empty()) && ok_multi {
                    parts = Some(segs);
                }
            }
        }
        if parts.is_none() && cc.len() >= 5 && !core.contains('\u{200c}') && !kept_word(&core) && (!in_v(&core) || word_cost(&core) >= 14.0) {
            for g in glue {
                let rest = char_slice(&core, len(g), cc.len());
                let sw_rest = best_swap(&rest);
                let rare_whole = word_cost(&core) >= 14.0 && len(&rest) >= 4 && word_cost(&sw_rest) <= 9.5;
                let better_rest = if have_sp { pieces(&rest) < pieces(&core) } else { word_cost(&rest) + 2.0 < word_cost(&core) };
                if core.starts_with(g) && len(&rest) >= 2
                    && ((!in_v(&core) && (in_v(&sw_rest) || (["از", "را", "که"].contains(&g) && len(&rest) >= 3 && better_rest))) || rare_whole)
                {
                    parts = Some(vec![best_swap(g), sw_rest]);
                    break;
                }
            }
            if parts.is_none() && !in_v(&core) && cc[0] == 'ا' && vocab.contains(&char_slice(&core, 1, cc.len())) {
                parts = Some(vec![char_slice(&core, 1, cc.len())]);
            }
        }
        if parts.is_none() && core.starts_with("را") && cc.len() >= 4 {
            let rest = best_swap(&char_slice(&core, 2, cc.len()));
            let listed = in_v(&core);
            let ok = if have_sp {
                let (pc, pr) = (sp_len(&core), sp_len(&rest));
                ["با", "به", "از", "در", "هم", "نیز", "که"].contains(&rest.as_str()) || (in_v(&rest) && pr < pc && (!listed || pc >= 3))
            } else {
                ["با", "به", "از", "در", "هم", "نیز", "که"].contains(&rest.as_str())
                    || (in_v(&rest) && word_cost(&rest) <= 12.5 && (!listed || word_cost(&core) >= 15.0))
            };
            if ok && !["رایج", "راست", "راحت", "رابطه", "راهی", "رازی", "رامش"].contains(&core.as_str()) {
                parts = Some(vec!["را".into(), rest]);
            }
        }
        if parts.is_none() && cc.len() >= 5 && !core.contains('\u{200c}') && (!in_v(&core) || word_cost(&core) >= 15.5) {
            let mut best_split: Option<(f32, String, String)> = None;
            for cut in 2..cc.len().saturating_sub(1) {
                let left = best_swap(&char_slice(&core, 0, cut));
                let right = best_swap(&char_slice(&core, cut, cc.len()));
                let (ll, lr) = (len(&left), len(&right));
                let (cl, cr) = (word_cost(&left), word_cost(&right));
                let ok_side = |l: usize, c: f32| if l >= 3 { c <= 12.2 } else { l == 2 && c <= 8.5 };
                let ok_sp = !have_sp
                    || (sp_len(&left) + sp_len(&right) < sp_len(&core) && sp_len(&left).max(sp_len(&right)) <= 2)
                    || (cl <= 11.5 && cr <= 11.5);
                if ok_side(ll, cl) && ok_side(lr, cr) && ok_sp {
                    let tot = cl + cr;
                    if best_split.as_ref().is_none_or(|b| tot < b.0) {
                        best_split = Some((tot, left, right));
                    }
                }
            }
            if let Some((_, left, right)) = best_split {
                parts = Some(vec![left, right]);
            }
        }
        if parts.is_none() && cc.len() >= 6 && core.ends_with("هارا") {
            let head = best_swap(&char_slice(&core, 0, cc.len() - 2));
            if vocab.contains(&head) {
                parts = Some(vec![head, "را".into()]);
            }
        }
        if parts.is_none() && cc.len() >= 4 && (!in_v(&core) || word_cost(&core) >= 14.5) {
            for g in ["به", "را", "از", "با"] {
                let head = best_swap(&char_slice(&core, 0, cc.len() - len(g)));
                let ok_head = if len(&head) >= 3 {
                    vocab.contains(&head) && (word_cost(&head) <= 12.5 || (have_sp && sp_len(&head) <= 2))
                } else {
                    len(&head) == 2 && word_cost(&head) <= 8.5
                };
                if core.ends_with(g) && ok_head {
                    parts = Some(vec![head, g.to_string()]);
                    break;
                }
            }
        }
        if parts.is_none() && cc.len() >= 4 && core.ends_with("که") {
            let head = best_swap(&char_slice(&core, 0, cc.len() - 2));
            let ok = if have_sp {
                vocab.contains(&head) && sp_len(&head) == 1 && sp_len(&core) >= 2
            } else {
                vocab.contains(&head) && word_cost(&head) <= 11.5 && (!in_v(&core) || word_cost(&core) >= 15.0)
            };
            if ok {
                parts = Some(vec![head, "که".into()]);
            }
        }
        if let Some(parts) = parts.filter(|_| !unlisted_word(&core)) {
            let word = out[k].clone();
            let (head, tail) = match word.find(&core) {
                Some(i) if !core.is_empty() => (word[..i].to_string(), word[i + core.len()..].to_string()),
                _ => (String::new(), String::new()),
            };
            let mut repl = vec![format!("{head}{}", parts[0])];
            if parts.len() > 1 {
                repl.extend(parts[1..parts.len() - 1].iter().cloned());
                repl.push(format!("{}{tail}", parts[parts.len() - 1]));
            }
            if parts.len() == 1 {
                repl[0].push_str(&tail);
            }
            out.splice(k..k + 1, repl);
            continue;
        }
        k += 1;
    }

    let silent = |b: &str| pronounce_word(b).ends_with('e') && b != "اله";
    #[allow(clippy::needless_range_loop)]
    for i in 0..out.len() {
        let w = out[i].clone();
        let mut core = word_core(&w);
        let cc: Vec<char> = core.chars().collect();
        let rest = if cc.len() >= 4 { best_swap(&char_slice(&core, 1, cc.len())) } else { char_slice(&core, 1, cc.len()) };
        let head = core.split('\u{200c}').next().unwrap_or("").to_string();
        let tail1 = char_slice(&core, 1, cc.len());
        if cc.first() == Some(&'و')
            && (["از", "با", "در", "به", "بر", "این", "آن"].contains(&tail1.as_str())
                || (!(core.contains('\u{200c}') && len(&head) >= 3 && vocab.contains(&head))
                    && cc.len() >= 4
                    && in_v(&rest)
                    && !OCR_PREFER.contains(&core.as_str())
                    && !unlisted_word(&core)
                    && (!in_v(&core)
                        || (word_cost(&core) >= 14.0 && word_cost(&rest) <= 11.5)
                        || (have_sp && (pieces(&core) > pieces(&rest) || (pieces(&core) == pieces(&rest) && pieces(&rest) >= 3 && rest != tail1))))))
        {
            out[i] = replace_all(&w, &core, &format!("و {rest}"));
            core = rest;
        }
        let mut m2 = fullmatch_groups(r"(.+ه)(ای|است)", &core);
        if let Some(g) = &m2
            && !silent(g[1].as_deref().unwrap()) {
            m2 = None;
        }
        let plural = fullmatch_groups(r"(.+ها)(ی|ست)", &core);
        if let (Some(g2), Some(p)) = (&m2, &plural) {
            let (s2, sp) = (g2[1].clone().unwrap(), p[1].clone().unwrap());
            let prefer_plural = if have_sp {
                pieces(&sp) < pieces(&s2) || (pieces(&sp) == pieces(&s2) && vocab.contains(&sp))
            } else {
                vocab.contains(&sp) && word_cost(&sp) <= word_cost(&s2)
            };
            if prefer_plural {
                m2 = None;
            }
        }
        let segs: Vec<String> = nllb_sp().map(|s| s.encode_pieces(&core)).unwrap_or_default();
        if let (Some(g2), Some(p)) = (&m2, &plural) {
            let (s2, e2, sp) = (g2[1].clone().unwrap(), g2[2].clone().unwrap(), p[1].clone().unwrap());
            if e2 == "ای" && vocab.contains(&sp) {
                let last_id = nllb_sp().map(|s| s.encode(&s2).last().copied().unwrap_or(0)).unwrap_or(0);
                if segs.last().map(|x| x.as_str()) == Some("های") || (segs.len() == 1 && last_id > 120000) {
                    m2 = None;
                }
            }
        }
        if let Some(g2) = &m2 {
            let (s2, e2) = (g2[1].clone().unwrap(), g2[2].clone().unwrap());
            if vocab.contains(&s2) {
                out[i] = replace_all(&out[i], &core, &format!("{s2}\u{200c}{e2}"));
                continue;
            }
        }
        if let Some(m) = fullmatch_groups(r"(.+ه)(ی|ها|های|هایی)", &core) {
            let (s, e) = (m[1].clone().unwrap(), m[2].clone().unwrap());
            let last2: String = s.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
            let split_ok = if have_sp {
                !in_v(&core) || pieces(&core) > pieces(&s) || (pieces(&core) == pieces(&s) && !["ده", "جه", "به", "قه", "گه"].contains(&last2.as_str()))
            } else {
                !in_v(&core) || (word_cost(&core) >= 13.5 && !["ده", "جه", "به", "قه", "گه"].contains(&last2.as_str()))
            };
            if silent(&s) && in_v(&s) && split_ok {
                out[i] = replace_all(&out[i], &core, &format!("{s}\u{200c}{e}"));
            }
        }
    }

    let fragment = |x: &str| -> bool {
        let n = len(x);
        if n == 1 {
            return x != "و";
        }
        if n == 2 && !OCR_SHORT_WORDS.contains(&x) {
            if have_sp {
                let ids = nllb_sp().unwrap().encode(x);
                return ids.len() > 1 || ids.first().copied().unwrap_or(0) > 120000;
            }
            return word_cost(x) >= 13.5;
        }
        false
    };
    let costs = crate::vocab::word_costs();
    let wcost = |x: &str| costs.get(x).map_or(20.0f32, |c| c.cost);
    const KEEP_APART_OCR: &[&str] = &["و", "از", "در", "به", "با", "بر", "که", "را", "تا", "یا", "این", "آن", "هم", "نیز", "اما", "ولی", "اگر", "است", "بود", "شد", "می", "نمی"];
    let mut k = 0;
    while k + 1 < out.len() {
        let mut joined = false;
        for n in [3usize, 2] {
            if k + n > out.len() {
                continue;
            }
            let parts = &out[k..k + n];
            let whole: String = parts.concat();
            let swapped = if fullmatch(r"[\p{L}‌]+", &whole) { best_swap(&whole) } else { whole.clone() };
            let cand = if vocab.contains(&swapped) && (!vocab.contains(&whole) || word_cost(&swapped) + 3.0 < word_cost(&whole)) {
                &swapped
            } else {
                &whole
            };
            let join_frag = fullmatch(r"[\w‌]+", cand) && vocab.contains(cand) && parts.iter().any(|x| fragment(x));
            let join_broken_pair = !join_frag
                && n == 2
                && fullmatch(r"[\p{L}‌]+", cand)
                && !KEEP_APART_OCR.contains(&parts[0].as_str())
                && !KEEP_APART_OCR.contains(&parts[1].as_str())
                && costs.get(cand.as_str()).is_some_and(|c| {
                    let (ca, cb) = (wcost(&parts[0]), wcost(&parts[1]));
                    c.cost <= 12.5 && (!vocab.contains(&parts[0]) || !vocab.contains(&parts[1]) || ca >= 13.5 || cb >= 13.5 || (c.cost <= 9.0 && c.cost + 4.0 < ca + cb)) && c.cost + 2.5 < ca + cb
                });
            if join_frag || join_broken_pair {
                out.splice(k..k + n, [cand.clone()]);
                joined = true;
                break;
            }
        }
        if !joined {
            k += 1;
        }
    }
    let glued = |w: &str| -> String {
        let core = word_core(w);
        match lk(OCR_GLUED, &core) {
            Some(g) => replace_all(w, &core, g),
            None => w.to_string(),
        }
    };
    let mut t = out.iter().map(|w| glued(w)).collect::<Vec<_>>().join(" ");
    t = mend_phrases(&t);
    t = sub(r"(?<=[ء-ی]ه) (اند|ایم|اید)(?![\w])", "\u{200c}\\1", &t);
    sub(r"(?<=[.؟!»])\s*[()](?=\s|$)", "", &t)
}

#[cfg(test)]
mod reading_order_tests {
    use super::reading_order;

    #[test]
    fn a_seen_line_becomes_reading_order() {
        // Persian: turned round, its numbers and Latin words kept the right way
        assert_eq!(reading_order("دوب ۱۳۴۶ لاس"), "سال ۱۳۴۶ بود");
        assert_eq!(reading_order("دمآ .New York زا وا"), "او از New York. آمد");
        assert_eq!(reading_order("تسا B12 قاتا"), "اتاق B12 است");
        // English and German lines are left as seen
        assert_eq!(reading_order("The little black fish (1967)."), "The little black fish (1967).");
        assert_eq!(reading_order("Der Bach fließt über große Felsen"), "Der Bach fließt über große Felsen");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_break_low_on_a_scanned_page_does_not_end_it() {
        // eleven lines of a tale, a hole where «✵✵✵» stood, then the next scene
        let at = |t: &str, top: f64, h: f64| Line { t: t.into(), x0: 0.1, x1: 0.9, top, bot: top + h };
        let page: Vec<Line> = (0..11).map(|k| at("این سطری از متن کتاب است که ادامه دارد", 0.08 + 0.05 * k as f64, 0.03)).collect();
        let ends = |foot: Line| {
            let mut lines = page.clone();
            lines.push(foot);
            drop_footnotes(&lines).len()
        };
        assert_eq!(ends(at("نباید خیال کرد که طبیبان یکباره نابود شدند", 0.72, 0.03)), 12);
        assert_eq!(ends(at("۲- وزیر از چهره‌های منفی افسانه‌هاست", 0.72, 0.03)), 12);
        assert_eq!(ends(at("*** من عاشق کوه‌ها پر سوگ است", 0.72, 0.03)), 12);
        assert_eq!(ends(at("* سیر حکمت در اروپا، جلد ۲", 0.72, 0.03)), 11);
        assert_eq!(ends(at("*- یا «گلیروخ» در لهجه‌های مختلف", 0.72, 0.03)), 11);
        assert_eq!(ends(at("۱- سیر حکمت در اروپا، جلد ۲", 0.72, 0.02)), 11);
    }

    #[test]
    fn a_page_number_under_the_last_line_takes_nothing_with_it() {
        let at = |t: &str, x0: f64, top: f64, h: f64| Line { t: t.into(), x0, x1: 0.9, top, bot: top + h };
        let mut page: Vec<Line> = (0..9).map(|k| at("این سطری از متن کتاب است که ادامه دارد", 0.1, 0.08 + 0.05 * k as f64, 0.03)).collect();
        page.push(at("مجموعه‌ی مقاله‌ها تیر ۱۳۴۸", 0.1, 0.88, 0.028));
        page.push(at("۱۰۷", 0.8, 0.915, 0.012));
        let paras = finish_page(page, &mut Trace::default()).join(" ");
        assert!(paras.contains("مقاله‌ها") && !paras.contains("۱۰۷"), "{paras}");
    }

    #[test]
    fn a_signature_with_a_date_is_not_a_note() {
        let at = |t: &str, x0: f64, top: f64| Line { t: t.into(), x0, x1: 0.9, top, bot: top + 0.022 };
        let mut page: Vec<Line> = (0..9).map(|k| at("این سطری از متن کتاب است که ادامه دارد", 0.1, 0.08 + 0.05 * k as f64)).collect();
        let signed = |mut page: Vec<Line>, foot: [&str; 3]| {
            page.extend(foot.iter().enumerate().map(|(k, t)| at(t, 0.7, 0.60 + 0.025 * k as f64)));
            drop_note_block(page).len()
        };
        assert_eq!(signed(page.clone(), ["بابک بهرامی", "مهد آزادی", "۱۹ مهر ۱۳۴۳"]), 12);
        assert_eq!(signed(page.clone(), ["۱- «دئیدوخ» بر وزن می‌نوش.", "۲- «دئیدی» بر وزن مهری.", "و مانند این‌ها."]), 9);
        page.truncate(9);
        assert_eq!(signed(page, ["* نگاه کنید به کتاب", "تاریخ آزاد فکری", "صفحه‌ی ۱۰۷"]), 9);
    }

    #[test]
    fn sentence_running_from_right_page_to_left_page_is_one_paragraph() {
        // A two-page scan: right page read first; its last sentence goes on at the top of the left page
        let mut lines = Vec::new();
        for k in 0..8 {
            let top = 0.15 + 0.08 * k as f64;
            let right = if k == 7 { "بسیاری از نویسندگان قرون وسطا در آثار و نوشته‌های خود" } else { "این سطری از صفحه‌ی راست کتاب است که ادامه دارد" };
            lines.push(Line { t: right.into(), x0: 0.55, x1: 0.95, top, bot: top + 0.04 });
            let left = if k == 0 { "استبداد را به باد انتقاد گرفته‌اند و پیش رفتند" } else { "این سطری از صفحه‌ی چپ کتاب است که ادامه دارد" };
            lines.push(Line { t: left.into(), x0: 0.05, x1: 0.45, top, bot: top + 0.04 });
        }
        let paras = ocr_paragraphs(&lines);
        assert_eq!(paras.len(), 1, "{paras:?}");
        assert!(paras[0].contains("نوشته‌های خود استبداد را"), "{paras:?}");
    }

    #[test]
    fn misreadings_in_the_lists_are_not_real_words() {
        let words = farsi_words();
        let real = |w: &str| words.contains(w) || words.contains(&w.replace('\u{200c}', ""));
        // the letters alone, without spacing or marks
        let bare = |s: &str| s.replace([' ', '\u{200c}'], "").replace(['أ', 'آ'], "ا");
        for (from, to) in OCR_GLUED {
            assert!(words.is_empty() || !real(from) || bare(from) == bare(to), "«{from}» is a word, and would become «{to}»");
        }
        for (from, to) in OCR_PHRASES {
            assert!(words.is_empty() || !from.split(' ').all(real) || bare(from) == bare(to), "«{from}» is real words, and would become «{to}»");
        }
    }

    #[test]
    fn correct_words_stay_as_the_scan_has_them() {
        if farsi_words().is_empty() {
            return;
        }
        for s in ["سکه را باهاش خریدم و خوابم برد", "از تونل گذشت و درخت را برید", "هی داد زد و هی خندید", "خبر های تازه رسید", "او خواهد آمد و ما نخواهیم رفت", "کفترها را دید", "دانش آموز کار می‌کند"] {
            let got = fix_ocr_farsi(s).replace(['\u{200c}', ' '], "");
            assert_eq!(got, s.replace(['\u{200c}', ' '], ""), "{s}");
        }
    }

    #[test]
    fn the_scanned_kandokav_and_domrul_read_right() {
        if crate::vocab::word_costs().is_empty() {
            return;
        }
        let fix = |s: &str| fix_ocr_farsi(s);
        assert!(fix("به صورت مواد براکندهو بی ارتباط").contains("مواد پراکنده و بی"), "{}", fix("به صورت مواد براکندهو بی ارتباط"));
        assert!(fix("خیلی زود بی برد که").contains("زود پی برد"), "{}", fix("خیلی زود بی برد که"));
        assert!(fix("به راز اجسام فلکی بی برد؟").contains("فلکی پی برد"));
        assert!(fix("بهر نگی بر خلاف اکثر معلمان").starts_with("بهرنگی بر خلاف"), "{}", fix("بهر نگی بر خلاف اکثر معلمان"));
        assert!(fix("۶۰۰۰ درجه سان تیک راد حرارت").contains("سانتی\u{200c}گراد"), "{}", fix("۶۰۰۰ درجه سان تیک راد حرارت"));
        assert!(fix("و فکره‌ای نوی نتیجه").replace('\u{200c}', "").contains("فکرهای نوی"), "{}", fix("و فکره‌ای نوی نتیجه"));
        assert_eq!(fix("حقدهای سخت جان").replace('\u{200c}', ""), "عقدههای سخت جان");
        assert_eq!(fix("حتنی می‌توانند برعزداییل غلبه کنند"), "حتی می‌توانند بر عزراییل غلبه کنند");
        assert!(fix("با سیستم آموزش ویسرورش").ends_with("آموزش و پرورش"));
        assert!(fix("که درسهانه به صورت").contains("درسها نه") || fix("که درسهانه به صورت").contains("درس‌ها نه"), "{}", fix("که درسهانه به صورت"));
        // words that are right stay
        assert!(fix("گفته‌ها ونوشتدهای قدما").contains("و نوشته\u{200c}های"), "{}", fix("گفته‌ها ونوشتدهای قدما"));
        assert!(fix("برمی\u{200c}داردو فقط").contains("دارد و فقط"), "{}", fix("برمی\u{200c}داردو فقط"));
        for s in ["یک خانه‌ای بزرگ", "بی برادر ماند", "رادیو و تلویزیون", "او ویران شد", "بهرام آمد", "آدم دخترشو دست", "مشدی زامان آمد",
            "جان دومرول را بگیرد. عزراییل به صورت", "اولدوز و کلاغ‌ها", "آدی و بودی", "ننه‌ات را", "پهلوان ایواز را", "به پسرش صاحبعلی گفت", "پرنده‌ی ماهیخوار", "یک کیسه هم کاه",
            "پیش دده‌اش", "باغبان کرت کوچک", "این یکی انگشتهام شده", "حرف اضافه‌ی دا، ده"] {
            assert_eq!(fix(s).replace('\u{200c}', ""), s.replace('\u{200c}', ""), "{s}");
        }
    }

    #[test]
    fn the_scanned_seyr_e_hekmat_reads_right() {
        if crate::vocab::word_costs().is_empty() {
            return;
        }
        for (from, to) in [
            ("بر سطح کرؤماه خود", "بر سطح کره‌ی ماه خود"),
            ("برخورد می‌کرد ندوصفات آنهارایک", "برخورد می‌کردند و صفات آنها را یک"),
            ("و دنیا دا با همه", "و دنیا را با همه"),
            ("وازکیرنیک دفاع کرد", "و از کپرنیک دفاع کرد"),
            ("دوازده قرن برارویا", "دوازده قرن بر اروپا"),
            ("تحسین کنند کان و طرفداران کبر نیک", "تحسین کنندگان و طرفداران کپرنیک"),
            ("یش یای آن", "پیش پای آن"),
            ("اعضای بدن سر کرم شد.", "اعضای بدن سرگرم شد."),
            ("ستار کان است.", "ستارگان است."),
            ("هریک ازیر سشها", "هریک از پرسش‌ها"),
            ("سپس او دا می‌سونانند.", "سپس او را می‌سوزانند."),
            ("کره زمین را ازمد گزیت", "کره زمین را از مرکزیت"),
            ("البتهدرا ینجا", "البته در اینجا"),
            ("فیزیک گرفته نازیست شناسی", "فیزیک گرفته تا زیست‌شناسی"),
            ("منبع نود و انرژی", "منبع نور و انرژی"),
            ("ودبیرستانهاد کر کون نشده", "و دبیرستان‌ها دگرگون نشده"),
            ("یاد نگرفتهام، حطودمی توانم", "یاد نگرفته‌ام، چطور می‌توانم"),
            ("از من نخواهبدکه", "از من نخواهند که"),
            ("بعداز إستجان آخر سال", "بعد از امتحان آخر سال"),
            ("نصب ذییس فرهنگ‌ها", "نصب رئیس فرهنگ‌ها"),
            ("که ان سؤال شاکر دا نشان", "که این سؤال شاگردان\u{200c}شان"),
            ("دانش. آموز را بره‌ی انگیزد", "دانش‌آموز را برمی‌انگیزد"),
            ("مر کرمی‌های لازم", "سرگرمی‌های لازم"),
            ("دیبلمهمای عزیزان", "دیپلمه‌های عزیزان"),
            ("جزمال اندوزی و یولیرستی", "جز مال‌اندوزی و پول‌پرستی"),
            ("ابزادهم باید تغییر کندو کر نه", "ابزار هم باید تغییر کند وگرنه"),
            ("و دبیر ستانها خودا یمان دارند", "و دبیرستان‌ها خود ایمان دارند"),
            ("به ستار کان راه", "به ستارگان راه"),
            ("ازاین ذکر کونی", "از این دگرگونی"),
            ("سر کرمی‌هایی که داری یا می‌خواهی", "سرگرمی‌هایی که داری یا می‌خواهی"),
            ("می‌حواهند(، دوس نمره دادن", "می‌خواهند، روش نمره دادن"),
            ("تقصیر اذکیست؟", "تقصیر از کیست؟"),
            ("مجلس را به‌تون بست", "مجلس را به توپ بست"),
            ("درتبریزازیک سو", "در تبریز از یک سو"),
            ("فساد کاری‌هایش راکر فتند.", "فساد کاری‌هایش را گرفتند."),
            ("کر فتاریهای بی شمار نمی‌توانستند تکانی بخور ند", "گرفتاری‌های بی شمار نمی‌توانستند تکانی بخورند"),
            ("روز نامه‌های نطیر 4rU^", "روزنامه‌های نظیر"),
            ("دو سید بزد کواد تهرانی", "دو سید بزرگوار تهرانی"),
            ("بی خاصیت مشر وطب", "بی خاصیت مشروطه"),
            ("مجلس ونا بند کان U;l,i;:/", "مجلس و نمایندگان"),
            ("تو چه می‌خواهی؟ شاهی", "تو چه می‌خواهی؟ شاهی"),
            ("چیزی نگفت، گرفت و رفت", "چیزی نگفت، گرفت و رفت"),
            ("کسی را ندید. ترس نداشت.", "کسی را ندید. ترس نداشت."),
        ] {
            let got = fix_ocr_farsi(from);
            assert!(got.replace('\u{200c}', " ").starts_with(&to.replace('\u{200c}', " ")), "{from} → {got}");
        }
    }

    #[test]
    fn a_real_word_in_the_wrong_place_is_put_right_by_its_neighbours() {
        if crate::vocab::word_pairs().is_none() || crate::vocab::word_costs().is_empty() {
            return;
        }
        for (from, to) in [
            ("جوش و خروش بیش برد", "جوش و خروش پیش برد"),
            ("راهی برای شناخت ابن امر", "راهی برای شناخت این امر"),
            ("اگر کسی بخواهد کل لاله عباسی را", "اگر کسی بخواهد گل لاله عباسی را"),
            ("تهران به هیچ بک از این را", "تهران به هیچ یک از این را"),
            ("چهره‌های مشخص افسانه‌ها کجل یکی از", "چهره‌های مشخص افسانه‌ها کچل یکی از"),
            ("معتقدند که مجاهدان آذر پای جان یک مشت", "معتقدند که مجاهدان آذربایجان یک مشت"),
        ] {
            assert_eq!(fix_ocr_farsi(from), to);
        }
        // and right words stay: the negation, the person, the tale's own words
        for s in ["چکار بکند چکار نکند.", "این کار را کرده‌اند.", "گاه تو جلد اسب تا زودتر", "تور مرد ماهیگیر", "ابن سینا گفت", "دانش آموز کار می‌کند"] {
            assert_eq!(fix_ocr_farsi(s).replace('\u{200c}', " "), s.replace('\u{200c}', " "), "{s}");
        }
    }

    #[test]
    fn lost_dots_come_back() {
        if crate::vocab::word_costs().is_empty() {
            return;
        }
        for (bad, good) in [("نکاه", "نگاه"), ("بنج", "پنج"), ("جنگال", "چنگال"), ("برسیدم", "پرسیدم"), ("رشتدهای", "رشته\u{200c}های")] {
            assert_eq!(mend_lost_dots(bad).as_deref(), Some(good), "{bad}");
        }
        for same in ["فتند", "پاید", "بیر", "کتاب", "جنگ", "برده", "باک", "بلاس", "زنگ", "کاو", "گسترد", "می\u{200c}برد"] {
            assert_eq!(mend_lost_dots(same), None, "{same}");
        }
    }

    #[test]
    fn letters_of_other_dots_are_mended() {
        assert_eq!(mend_ocr_page("یکی اذ این بجه‌ها جیزی نگفت"), "یکی از این بچه‌ها چیزی نگفت");
        assert_eq!(mend_ocr_page("و اذ قال ربک"), "و اذ قال ربک");
        assert_eq!(mend_ocr_page("نان ومی خورند"), "نان و می\u{200c}خورند");
        assert_eq!(mend_ocr_page("به کریه افتاد"), "به گریه افتاد");
        assert_eq!(mend_ocr_page("او دی کند و دی ماه آمد"), "او می\u{200c}کند و دی ماه آمد");
    }

    #[test]
    fn cover_slashes_are_distinct_from_upright_letter_strokes() {
        let (w, h) = (120, 40);
        let mut gray = vec![255; w * h];
        for y in 7..33 {
            for x in 3..13 {
                gray[y * w + x] = 0;
            }
            for start in [25, 55, 85] {
                let x = start + (32 - y) / 3;
                gray[y * w + x] = 0;
                gray[y * w + x + 1] = 0;
            }
        }
        let line = Line { t: String::new(), x0: 0.0, x1: 1.0, top: 0.0, bot: 1.0 };
        assert_eq!(slash_columns(&gray, w, h, &line, 128), [(25, 35), (55, 65), (85, 95)]);
    }

    #[test]
    fn ocr_splits_columns_with_background_speckle_and_keeps_names_separate() {
        let (w, h) = (320usize, 120usize);
        let mut gray = vec![255u8; w * h];
        // Two text-like blocks on the same row separated by a 40px gap containing 1px dark speckle
        for y in 40..64 {
            for x in 30..120 { gray[y * w + x] = 20; }
            for x in 180..270 { gray[y * w + x] = 20; }
        }
        for x in 120..180 { gray[50 * w + x] = 40; } // 1px horizontal background noise across gap
        let boxes = find_lines(&gray, w, h);
        assert!(boxes.len() >= 2, "expected column split despite background speckle, got {}", boxes.len());

        let lines = vec![
            Line { t: "علی رضایی".into(), x0: 0.65, x1: 0.90, top: 0.30, bot: 0.36 },
            Line { t: "مریم احمدی".into(), x0: 0.15, x1: 0.40, top: 0.30, bot: 0.36 },
            Line { t: "سارا محمدی".into(), x0: 0.65, x1: 0.90, top: 0.38, bot: 0.44 },
        ];
        let paras = ocr_paragraphs(&lines);
        assert_eq!(paras, vec!["علی رضایی", "مریم احمدی", "سارا محمدی"]);
    }

    #[test]
    fn merge_ocr_preserves_words_and_rejects_glued_gibberish() {
        // Repeated «و» must never let a misaligned shorter span drop «مسلح»
        let m1 = merge_ocr(
            "كودك بايد از اين بل بكندد و اكاهانه ومسلح و",
            "كودك باید از اين بل بكنرد و آكاهانه و مسلح و",
        );
        assert!(m1.contains("مسلح"), "dropped word: {m1}");

        // Glued unknown blobs from PP-OCRv5 must never replace separate readable Vision words
        let m2 = merge_ocr(
            "اولدوز كفت: زن بابام بدش مى آيد. اكرنه ، يكى بهات مى آوردم",
            "اولوزکتزن باام شیداکرفه، بک بهات می‌آوردم",
        );
        assert!(m2.contains("بابام") && m2.contains("بدش"), "glued gibberish won: {m2}");

        let m3 = merge_ocr(
            "ننه كلاغه كفت: ينهانى بيار. زن بابات بونمى برد .",
            "ننهکلاغهکفتینهانی بیاد زنبابات بونمی برد",
        );
        assert!(m3.contains("ننه") && m3.contains("کلاغه"), "glued gibberish won: {m3}");
    }

    #[test]
    fn fix_ocr_farsi_repairs_persian_dots_and_glued_words_without_sp() {
        let s1 = fix_ocr_farsi("هميثه از آدمهاى بيجاره و بدبختى مثل تو دستكيرى مى كنم، البنه");
        assert!(s1.contains("همیشه") && s1.contains("بیچاره") && s1.contains("دستگیری") && s1.contains("البته"), "got: {s1}");

        let s2 = fix_ocr_farsi("اكنون زمان آن است كه درادبيات كودكان به دونكنه توجه كنيم واصولا اين دورا اساس كارقرار دهيم.");
        assert!(s2.contains("در ادبیات") && s2.contains("دو نکته") && s2.contains("دو را") && s2.contains("کار قرار"), "got: {s2}");

        let s3 = fix_ocr_farsi("مسائل كونا كون اخلاقى واجتماعى را درشرايط وموقعيتهاى");
        assert!(s3.contains("گوناگون") && s3.contains("در شرایط"), "got: {s3}");

        let s4 = fix_ocr_farsi("زن بابام بدش می‌آید");
        assert!(s4.contains("بابام"), "split colloquial word: {s4}");

        let s5 = fix_ocr_farsi("غیراز این دلشان می‌خواعد همیشه دم هوای تمیز");
        assert!(s5.contains("غیر از") && s5.contains("می‌خواهد") && s5.contains("دم هوای"), "got: {s5}");

        let s8 = fix_ocr_farsi("لنه کلاغه حی کند و هی شود در بیداری استانبول");
        assert!(s8.contains("ننه کلاغه") && s8.contains("می‌کند") && s8.contains("می‌شود") && s8.contains("بیداری") && s8.contains("استانبول"), "got: {s8}");

        // a correctly joined compound must not be split into two words
        let s6 = fix_ocr_farsi("همه‌ی این‌های خبر مانعت");
        assert!(s6.contains("این‌های"), "compound split: {s6}");

        // a word broken in two by the scan is joined back
        let s7 = fix_ocr_farsi("ادبیات کود کان را");
        assert!(s7.contains("کودکان"), "broken word: {s7}");

        // two words with a narrow gap are two words; a real compound, a verb and an ending keep their half space
        for (from, to) in [("بررسی\u{200c}کتاب", "بررسی کتاب"), ("می\u{200c}دانیم\u{200c}که", "می\u{200c}دانیم که"), ("به\u{200c}دانش", "به\u{200c}دانش"),
            ("یواش\u{200c}یواش", "یواش\u{200c}یواش"), ("کتاب\u{200c}هایشان", "کتاب\u{200c}هایشان"), ("گفته\u{200c}اند", "گفته\u{200c}اند"), ("پیش\u{200c}بینی", "پیش\u{200c}بینی")] {
            assert_eq!(fix_ocr_farsi(from), to);
        }

        // a final «ک» that is really «ی» («براک» → «برای»)
        let s8 = fix_ocr_farsi("مرا براک بچه");
        assert!(s8.contains("برای"), "final kaf for yeh: {s8}");
    }
}

#[cfg(test)]
mod spread_tests {
    #[test]
    fn splits_only_a_two_page_picture() {
        let (w, h) = (600, 400);
        let page = |gutter: bool| -> Vec<u8> {
            (0..w * h).map(|i| {
                let x = i % w;
                if gutter && (280..320).contains(&x) { 255 } else if x % 6 < 3 { 0 } else { 255 }
            }).collect()
        };
        assert!(super::spread_gutter(&page(true), w, h).is_some_and(|c| (280..320).contains(&c)));
        assert_eq!(super::spread_gutter(&page(false), w, h), None);
        assert_eq!(super::spread_gutter(&page(true), 400, 600), None);
    }
}

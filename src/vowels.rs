//! Which short vowels a reader said in a word.
//!
//! Persian script leaves out the short vowels (a, e, o), and the speech recognisers write
//! script, so they cannot tell «کَتاب» from «کِتاب». Instead the word is made in each of its
//! vowel versions by the app's own voices, and the reader's recording is matched against them:
//! sound features (MFCC, normalised per speaker) compared by time warping (DTW).

const RATE: usize = 16000;
const N_FFT: usize = 400;
const HOP: usize = 160;
const N_MELS: usize = 26;
const N_CEPS: usize = 13;

struct Tables {
    cos: Vec<f32>,
    sin: Vec<f32>,
    window: Vec<f32>,
    filters: Vec<f32>,
}

fn tables() -> &'static Tables {
    static T: std::sync::OnceLock<Tables> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let bins = N_FFT / 2 + 1;
        let mut cos = vec![0f32; bins * N_FFT];
        let mut sin = vec![0f32; bins * N_FFT];
        for k in 0..bins {
            for n in 0..N_FFT {
                let a = 2.0 * std::f64::consts::PI * ((k * n) % N_FFT) as f64 / N_FFT as f64;
                cos[k * N_FFT + n] = a.cos() as f32;
                sin[k * N_FFT + n] = a.sin() as f32;
            }
        }
        let window = (0..N_FFT).map(|n| (0.54 - 0.46 * (2.0 * std::f64::consts::PI * n as f64 / (N_FFT - 1) as f64).cos()) as f32).collect();
        // mel filters, 80 Hz .. 7.6 kHz
        let mel = |f: f64| 2595.0 * (1.0 + f / 700.0).log10();
        let hz = |m: f64| 700.0 * (10f64.powf(m / 2595.0) - 1.0);
        let (lo, hi) = (mel(80.0), mel(7600.0));
        let edges: Vec<f64> = (0..N_MELS + 2).map(|i| hz(lo + (hi - lo) * i as f64 / (N_MELS + 1) as f64)).collect();
        let mut filters = vec![0f32; N_MELS * bins];
        for m in 0..N_MELS {
            for k in 0..bins {
                let f = k as f64 * RATE as f64 / N_FFT as f64;
                let w = if f < edges[m] || f > edges[m + 2] {
                    0.0
                } else if f <= edges[m + 1] {
                    (f - edges[m]) / (edges[m + 1] - edges[m])
                } else {
                    (edges[m + 2] - f) / (edges[m + 2] - edges[m + 1])
                };
                filters[m * bins + k] = w as f32;
            }
        }
        Tables { cos, sin, window, filters }
    })
}

/// The voiced stretch of a recording: quiet lead-in and tail cut off.
pub fn trim(a: &[f32]) -> &[f32] {
    let frame = RATE / 100;
    let e: Vec<f32> = a.chunks(frame).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let Some(peak) = e.iter().cloned().reduce(f32::max) else { return a };
    let floor = (peak * 0.06).max(1e-4);
    let first = e.iter().position(|&v| v > floor).unwrap_or(0);
    let last = e.iter().rposition(|&v| v > floor).unwrap_or(e.len().saturating_sub(1));
    let s = first.saturating_sub(3) * frame;
    let t = ((last + 4) * frame).min(a.len());
    if s < t { &a[s..t] } else { a }
}

/// MFCC frames (c1..c12 and energy-free), each coefficient normalised over the recording.
pub fn features(a: &[f32]) -> Vec<[f32; N_CEPS - 1]> {
    let t = tables();
    let bins = N_FFT / 2 + 1;
    if a.len() < N_FFT {
        return Vec::new();
    }
    // pre-emphasis
    let mut p = Vec::with_capacity(a.len());
    p.push(a[0]);
    for i in 1..a.len() {
        p.push(a[i] - 0.97 * a[i - 1]);
    }
    let frames = (p.len() - N_FFT) / HOP + 1;
    let mut out = Vec::with_capacity(frames);
    let mut buf = vec![0f32; N_FFT];
    let mut power = vec![0f32; bins];
    let mut logmel = [0f32; N_MELS];
    for f in 0..frames {
        for n in 0..N_FFT {
            buf[n] = p[f * HOP + n] * t.window[n];
        }
        for k in 0..bins {
            let (c, s) = (&t.cos[k * N_FFT..(k + 1) * N_FFT], &t.sin[k * N_FFT..(k + 1) * N_FFT]);
            let (mut re, mut im) = (0f32, 0f32);
            for n in 0..N_FFT {
                re += buf[n] * c[n];
                im -= buf[n] * s[n];
            }
            power[k] = re * re + im * im;
        }
        for m in 0..N_MELS {
            let w = &t.filters[m * bins..(m + 1) * bins];
            logmel[m] = w.iter().zip(&power).map(|(a, b)| a * b).sum::<f32>().max(1e-10).ln();
        }
        let mut c = [0f32; N_CEPS - 1];
        for (i, ci) in c.iter_mut().enumerate() {
            let q = (i + 1) as f32;
            *ci = (0..N_MELS).map(|m| logmel[m] * (std::f32::consts::PI * q * (m as f32 + 0.5) / N_MELS as f32).cos()).sum();
        }
        out.push(c);
    }
    // per-recording mean and variance normalisation (takes out much of the speaker and the microphone)
    let n = out.len() as f32;
    for i in 0..N_CEPS - 1 {
        let mean = out.iter().map(|c| c[i]).sum::<f32>() / n;
        let var = out.iter().map(|c| (c[i] - mean).powi(2)).sum::<f32>() / n;
        let sd = var.sqrt().max(1e-3);
        for c in out.iter_mut() {
            c[i] = (c[i] - mean) / sd;
        }
    }
    out
}

/// Time-warped distance between two feature runs, per step of the warping path.
pub fn dtw(a: &[[f32; N_CEPS - 1]], b: &[[f32; N_CEPS - 1]]) -> f32 {
    let (n, m) = (a.len(), b.len());
    if n == 0 || m == 0 {
        return f32::MAX;
    }
    let d = |i: usize, j: usize| a[i].iter().zip(&b[j]).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt();
    let inf = f32::MAX / 4.0;
    let mut cost = vec![inf; n * m];
    let mut steps = vec![0u32; n * m];
    // a band keeps the path from wandering (half the length of the longer, at least 20 frames)
    let band = (n.max(m) / 2).max(20);
    for i in 0..n {
        let centre = i * m / n;
        let (lo, hi) = (centre.saturating_sub(band), (centre + band).min(m - 1));
        for j in lo..=hi {
            let here = d(i, j);
            let (best, st) = if i == 0 && j == 0 {
                (0.0, 0)
            } else {
                let mut best = (inf, 0);
                if i > 0 && cost[(i - 1) * m + j] < best.0 {
                    best = (cost[(i - 1) * m + j], steps[(i - 1) * m + j]);
                }
                if j > 0 && cost[i * m + j - 1] < best.0 {
                    best = (cost[i * m + j - 1], steps[i * m + j - 1]);
                }
                if i > 0 && j > 0 && cost[(i - 1) * m + j - 1] <= best.0 {
                    best = (cost[(i - 1) * m + j - 1], steps[(i - 1) * m + j - 1]);
                }
                best
            };
            if best < inf {
                cost[i * m + j] = best + here;
                steps[i * m + j] = st + 1;
            }
        }
    }
    let last = cost[n * m - 1];
    if last >= inf { f32::MAX } else { last / steps[n * m - 1].max(1) as f32 }
}

/// The versions of a word's phonemes with one short vowel changed (the word as written first).
pub fn variants(phonemes: &str) -> Vec<String> {
    let chars: Vec<char> = phonemes.chars().collect();
    let mut out = vec![phonemes.to_string()];
    for (i, &c) in chars.iter().enumerate() {
        // (a final e is written, as «ـه»: readers don't get it wrong)
        if !matches!(c, 'a' | 'e' | 'o') || (c == 'e' && i + 1 == chars.len()) {
            continue;
        }
        for v in ['a', 'e', 'o'] {
            if v != c {
                let mut w = chars.clone();
                w[i] = v;
                let s: String = w.into_iter().collect();
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
    }
    out
}

type Frame = [f32; N_CEPS - 1];

fn dist(a: &Frame, b: &Frame) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt()
}

/// For each frame of `a`, the frame of `b` the time warping pairs it with.
pub fn dtw_path(a: &[Frame], b: &[Frame]) -> Vec<usize> {
    let (n, m) = (a.len(), b.len());
    if n == 0 || m == 0 {
        return vec![0; n];
    }
    let inf = f32::MAX / 4.0;
    let mut cost = vec![inf; n * m];
    let mut from = vec![0u8; n * m];
    for i in 0..n {
        for j in 0..m {
            let here = dist(&a[i], &b[j]);
            if i == 0 && j == 0 {
                cost[0] = here;
                continue;
            }
            let mut best = (inf, 0u8);
            if i > 0 && j > 0 && cost[(i - 1) * m + j - 1] < best.0 {
                best = (cost[(i - 1) * m + j - 1], 0);
            }
            if i > 0 && cost[(i - 1) * m + j] < best.0 {
                best = (cost[(i - 1) * m + j], 1);
            }
            if j > 0 && cost[i * m + j - 1] < best.0 {
                best = (cost[i * m + j - 1], 2);
            }
            cost[i * m + j] = best.0 + here;
            from[i * m + j] = best.1;
        }
    }
    let mut map = vec![usize::MAX; n];
    let (mut i, mut j) = (n - 1, m - 1);
    loop {
        if map[i] == usize::MAX {
            map[i] = j;
        }
        if i == 0 && j == 0 {
            break;
        }
        match from[i * m + j] {
            0 if i > 0 && j > 0 => { i -= 1; j -= 1; }
            1 if i > 0 => i -= 1,
            _ if j > 0 => j -= 1,
            _ => i -= 1,
        }
    }
    map
}

/// How far the reader is from each version, judged where the versions differ.
/// `versions`: one voice's recordings of every version of the word.
pub fn focused(reader: &[Frame], versions: &[Vec<Frame>]) -> Vec<f32> {
    let base = &versions[0];
    if base.is_empty() || reader.is_empty() {
        return vec![f32::MAX; versions.len()];
    }
    let maps: Vec<Vec<usize>> = versions.iter().map(|v| dtw_path(base, v)).collect();
    // where the versions part: each base frame's spread across the versions
    let spread: Vec<f32> = (0..base.len())
        .map(|i| versions.iter().zip(&maps).map(|(v, mp)| dist(&base[i], &v[mp[i]])).fold(0.0, f32::max))
        .collect();
    let top = spread.iter().cloned().fold(0.0, f32::max).max(1e-3);
    let weight: Vec<f32> = spread.iter().map(|s| { let w = s / top; if w > 0.4 { w * w } else { 0.0 } }).collect();
    let total: f32 = weight.iter().sum::<f32>().max(1e-3);
    // (the reader is aligned to each version in turn: aligning to one alone favours that one)
    versions
        .iter()
        .zip(&maps)
        .map(|(v, mp)| {
            let reader_at = dtw_path(v, reader);
            (0..base.len()).map(|i| weight[i] * dist(&reader[reader_at[mp[i]]], &v[mp[i]])).sum::<f32>() / total
        })
        .collect()
}

/// Which version the reader's recording is nearest to: (version index, distance to each version).
/// `refs[voice][version]`: recordings by one or more voices of every version of the word.
pub fn nearest(reader: &[f32], refs: &[Vec<Vec<f32>>]) -> (usize, Vec<f32>) {
    let r = features(trim(reader));
    let n = refs.first().map_or(0, |v| v.len());
    let mut dist = vec![0f32; n];
    for voice in refs {
        let versions: Vec<Vec<Frame>> = voice.iter().map(|a| features(trim(a))).collect();
        for (k, d) in focused(&r, &versions).into_iter().enumerate() {
            dist[k] += d / refs.len() as f32;
        }
    }
    let best = (0..n).min_by(|&a, &b| dist[a].partial_cmp(&dist[b]).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
    (best, dist)
}

/// The word written with one vowel mark that makes it sound as `target` (a version from
/// `variants`), found by trying «َ ِ ُ» on each letter; `phonemes_of` is the reader's own
/// pronunciation of a marked spelling.
pub fn marked_spelling(word: &str, target: &str, phonemes_of: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    if phonemes_of(word).as_deref() == Some(target) {
        return Some(word.to_string());
    }
    let chars: Vec<char> = word.chars().collect();
    let is_mark = |c: char| ('\u{064b}'..='\u{0652}').contains(&c);
    let letters: Vec<usize> = (0..chars.len())
        .filter(|&i| ('\u{0621}'..='\u{064a}').contains(&chars[i]) || matches!(chars[i], 'پ' | 'چ' | 'ژ' | 'گ' | 'ک' | 'ی'))
        .collect();
    let marks = ['\u{064e}', '\u{0650}', '\u{064f}'];
    // the word with `with` marks put on letters (a mark already there is replaced)
    let marked = |with: &[(usize, char)]| -> String {
        let mut out = String::new();
        let mut i = 0;
        while i < chars.len() {
            out.push(chars[i]);
            if let Some(&(_, m)) = with.iter().find(|(at, _)| *at == i) {
                out.push(m);
                while i + 1 < chars.len() && is_mark(chars[i + 1]) {
                    i += 1;
                }
            }
            i += 1;
        }
        out
    };
    for &a in &letters {
        for m in marks {
            let s = marked(&[(a, m)]);
            if phonemes_of(&s).as_deref() == Some(target) {
                return Some(s);
            }
        }
    }
    // marking one letter can make the reader guess the next vowel anew («پَدر» padr): mark two
    for (x, &a) in letters.iter().enumerate() {
        for &b in &letters[x + 1..] {
            for m in marks {
                for n in marks {
                    let s = marked(&[(a, m), (b, n)]);
                    if phonemes_of(&s).as_deref() == Some(target) {
                        return Some(s);
                    }
                }
            }
        }
    }
    None
}

/// Phonemes as a reader would write them in Latin letters (ketâb, shahr).
pub fn readable(phonemes: &str) -> String {
    let mut out = String::new();
    for (i, c) in phonemes.chars().enumerate() {
        match c {
            'A' => out.push('â'),
            'S' => out.push_str("sh"),
            'C' => out.push_str("ch"),
            'Z' => out.push_str("zh"),
            'x' => out.push_str("kh"),
            'q' => out.push_str("gh"),
            '?' if i == 0 => {}
            '?' => out.push('\''),
            ';' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_change_one_short_vowel() {
        assert_eq!(variants("ketAb"), ["ketAb", "katAb", "kotAb"]);
        assert_eq!(variants("pedar").len(), 5);
        assert_eq!(variants("xub"), ["xub"]);
        assert_eq!(variants("xAne"), ["xAne"]);
        assert_eq!(readable("SahrdAr"), "shahrdâr");
        assert_eq!(readable("?omid"), "omid");
    }

    #[test]
    fn a_take_matches_itself() {
        // a rising and a falling tone: each nearer its own copy than the other
        let tone = |f0: f32, f1: f32| -> Vec<f32> {
            let n = RATE / 2;
            let mut ph = 0f32;
            (0..n).map(|i| { let f = f0 + (f1 - f0) * i as f32 / n as f32; ph += 2.0 * std::f32::consts::PI * f / RATE as f32; 0.3 * ph.sin() + 0.1 * (3.0 * ph).sin() }).collect()
        };
        let (up, down) = (tone(300.0, 1200.0), tone(1200.0, 300.0));
        let refs = vec![vec![up.clone(), down.clone()]];
        assert_eq!(nearest(&up, &refs).0, 0);
        assert_eq!(nearest(&down, &refs).0, 1);
    }
}

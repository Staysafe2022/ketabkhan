
use fancy_regex::{Assertion, Captures, Expr, LookAround, Regex};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{OnceLock, RwLock};

const W: &str = r"\p{L}\p{N}_";
const D: &str = r"\p{Nd}";
const S: &str = r"\t\n\x0B\x0C\r\x1C-\x1F \x{85}\x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}";

pub fn translate(p0: &str) -> String {
    let p = p0
        .replace(r"[^\W\d_]", r"[\p{L}\p{Nl}\p{No}]")
        .replace(r"[^\W\d]", r"[\p{L}\p{Nl}\p{No}_]");
    let c: Vec<char> = p.chars().collect();
    let mut out = String::with_capacity(p.len() + 16);
    let mut in_class = false;
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '\\' && i + 1 < c.len() {
            let n = c[i + 1];
            let rep: Option<String> = match n {
                'w' => Some(if in_class { W.into() } else { format!("[{W}]") }),
                'W' => {
                    assert!(!in_class, "\\W inside a class: {p0}");
                    Some(format!("[^{W}]"))
                }
                'd' => Some(if in_class { D.into() } else { format!("[{D}]") }),
                'D' => {
                    assert!(!in_class, "\\D inside a class: {p0}");
                    Some(format!("[^{D}]"))
                }
                's' => Some(if in_class { S.into() } else { format!("[{S}]") }),
                'S' => {
                    assert!(!in_class, "\\S inside a class: {p0}");
                    Some(format!("[^{S}]"))
                }
                'b' => Some(if in_class {
                    r"\x08".into()
                } else {
                    format!("(?:(?<=[{W}])(?![{W}])|(?<![{W}])(?=[{W}]))")
                }),
                'Z' => Some(r"\z".into()),
                _ => None,
            };
            match rep {
                Some(r) => out.push_str(&r),
                None => {
                    out.push(ch);
                    out.push(n);
                }
            }
            i += 2;
            continue;
        }
        if !in_class && ch == '[' {
            in_class = true;
            out.push('[');
            if i + 1 < c.len() && c[i + 1] == '^' {
                out.push('^');
                i += 1;
            }
            if i + 1 < c.len() && c[i + 1] == ']' {
                out.push_str(r"\]");
                i += 1;
            }
            i += 1;
            continue;
        }
        if in_class {
            match ch {
                '[' => out.push_str(r"\["),
                ']' => {
                    in_class = false;
                    out.push(']');
                }
                '-' if i + 1 < c.len() && c[i + 1] == '-' => out.push_str(r"\-"),
                '&' | '~' => {
                    out.push('\\');
                    out.push(ch);
                }
                _ => out.push(ch),
            }
            i += 1;
            continue;
        }
        if ch == '$' {
            out.push_str(r"(?=\n?\z)");
            i += 1;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

/// A pattern of the text rules, and its quick question. Most rules find nothing in most paragraphs, but a pattern with look-arounds
/// has to be tried at every letter to know that. The quick form has none, so the fast engine can run it. It finds something wherever
/// the exact pattern would: where it finds nothing, the exact one need not run.
struct Pattern {
    exact: Regex,
    uses: AtomicU32,
    quick: OnceLock<Option<Regex>>,
}

/// A pattern gets its quick form after this many uses (making it takes longer than a few searches)
const QUICK_AFTER: u32 = if cfg!(test) { 1 } else { 24 };

impl Pattern {
    fn may_match(&self, s: &str) -> bool {
        if self.uses.load(Ordering::Relaxed) < QUICK_AFTER {
            self.uses.fetch_add(1, Ordering::Relaxed);
            return true;
        }
        let may = self.quick.get_or_init(|| quick_form(self.exact.as_str())).as_ref().is_none_or(|q| q.is_match(s).unwrap_or(true));
        // (in the tests of every text rule: the quick form must never miss what the exact pattern finds)
        #[cfg(test)]
        assert!(may || !self.exact.is_match(s).unwrap_or(false), "the quick form of {} misses {s:?}", self.exact.as_str());
        may
    }
}

/// The quick form of a pattern; none if the exact one is as quick, or if the quick form would find something everywhere
fn quick_form(pattern: &str) -> Option<Regex> {
    let tree = Expr::parse_tree(pattern).ok()?.expr;
    let mut l = Loosener { groups: Vec::new(), changed: false };
    l.number(&tree);
    let loose = l.loosened(&tree, true, true)?;
    if !l.changed {
        return None;
    }
    let mut s = String::new();
    loose.to_str(&mut s, 0);
    Regex::new(&s).ok().filter(|q| !q.is_match("").unwrap_or(true))
}

struct Loosener<'a> {
    /// What stands in each pair of brackets, for the places that ask for the same again («\1»)
    groups: Vec<&'a Expr>,
    changed: bool,
}

impl<'a> Loosener<'a> {
    fn number(&mut self, e: &'a Expr) {
        match e {
            Expr::Group(x) => {
                self.groups.push(x);
                self.number(x);
            }
            Expr::Concat(v) | Expr::Alt(v) => v.iter().for_each(|x| self.number(x)),
            Expr::Repeat { child: x, .. } | Expr::LookAround(x, _) | Expr::AtomicGroup(x) => self.number(x),
            _ => {}
        }
    }

    /// `e` without what the fast engine cannot do, matching at least wherever `e` does. What a look-ahead asks for at the very end of
    /// the pattern, or a look-behind at its very start, stays as text to be found; `first` and `last` say whether `e` stands there.
    fn loosened(&mut self, e: &Expr, first: bool, last: bool) -> Option<Expr> {
        let gone = |e: &Expr| matches!(e, Expr::Empty);
        Some(match e {
            Expr::Empty | Expr::Any { .. } | Expr::Literal { .. } | Expr::Delegate { .. }
            | Expr::Assertion(Assertion::StartText | Assertion::EndText | Assertion::StartLine { .. } | Assertion::EndLine { .. }) => e.clone(),
            Expr::Group(x) => self.loosened(x, first, last)?,
            Expr::Repeat { child, lo, hi, greedy } => match self.loosened(child, false, false)? {
                Expr::Empty => Expr::Empty,
                c => Expr::Repeat { child: Box::new(c), lo: *lo, hi: *hi, greedy: *greedy },
            },
            Expr::Alt(branches) => {
                let b = branches.iter().map(|x| self.loosened(x, first, last)).collect::<Option<Vec<_>>>()?;
                // (at an edge of the pattern, what may be missing need not be looked for)
                if (first || last) && b.iter().any(gone) { Expr::Empty } else { Expr::Alt(b) }
            }
            Expr::Concat(parts) => {
                let mut lasts = vec![false; parts.len()];
                let mut at_end = last;
                for (i, x) in parts.iter().enumerate().rev() {
                    lasts[i] = at_end;
                    at_end &= gone(&self.loosened(x, false, at_end)?);
                }
                let mut out = Vec::new();
                for (x, l) in parts.iter().zip(lasts) {
                    let y = self.loosened(x, first && out.is_empty(), l)?;
                    if !gone(&y) {
                        out.push(y);
                    }
                }
                match out.len() {
                    0 => Expr::Empty,
                    1 => out.remove(0),
                    _ => Expr::Concat(out),
                }
            }
            _ => {
                self.changed = true;
                match e {
                    Expr::LookAround(x, LookAround::LookAhead) if last => self.loosened(x, false, true)?,
                    Expr::LookAround(x, LookAround::LookBehind) if first => self.loosened(x, true, false)?,
                    Expr::LookAround(..) | Expr::Assertion(_) => Expr::Empty,
                    Expr::AtomicGroup(x) => self.loosened(x, first, last)?,
                    Expr::Backref { group, casei: false } => match self.groups.get(group.checked_sub(1)?).copied() {
                        // (the same again is, at least, what the brackets ask for; a place in the text is not the same twice)
                        Some(x) if !matches!(x, Expr::Backref { .. }) && !placed(x) => self.loosened(x, false, false)?,
                        _ => Expr::Repeat { child: Box::new(Expr::Any { newline: true }), lo: 0, hi: usize::MAX, greedy: true },
                    },
                    Expr::Backref { .. } => Expr::Repeat { child: Box::new(Expr::Any { newline: true }), lo: 0, hi: usize::MAX, greedy: true },
                    _ => return None,
                }
            }
        })
    }
}

/// Whether an expression asks where in the text it stands, or for the same as another one
fn placed(e: &Expr) -> bool {
    match e {
        Expr::Assertion(_) | Expr::Backref { .. } => true,
        Expr::Concat(v) | Expr::Alt(v) => v.iter().any(placed),
        Expr::Group(x) | Expr::Repeat { child: x, .. } | Expr::AtomicGroup(x) => placed(x),
        _ => false,
    }
}

/// A quick sum for the tables of the app's own words and patterns. (The standard one is made to withstand keys chosen by an enemy;
/// into these tables go only the app's own lists, never the words of a book.)
#[derive(Default, Clone, Copy)]
pub struct QuickSum(u64);

impl QuickSum {
    fn add(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0xf135_7aea_2e62_a9c5);
    }
}

impl std::hash::Hasher for QuickSum {
    fn write(&mut self, bytes: &[u8]) {
        let (eights, rest) = bytes.as_chunks::<8>();
        for e in eights {
            self.add(u64::from_le_bytes(*e));
        }
        if !rest.is_empty() {
            let mut last = [0u8; 8];
            last[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(last));
        }
    }
    fn write_u8(&mut self, n: u8) {
        self.add(n.into());
    }
    fn write_u32(&mut self, n: u32) {
        self.add(n.into());
    }
    fn write_u64(&mut self, n: u64) {
        self.add(n);
    }
    fn finish(&self) -> u64 {
        self.0.rotate_left(26)
    }
}

pub type QuickMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<QuickSum>>;
pub type QuickSet<K> = std::collections::HashSet<K, std::hash::BuildHasherDefault<QuickSum>>;

type Patterns = QuickMap<&'static str, &'static Pattern>;

/// Every pattern made so far, for all threads
fn cache() -> &'static RwLock<Patterns> {
    static C: OnceLock<RwLock<Patterns>> = OnceLock::new();
    C.get_or_init(Default::default)
}

thread_local! {
    /// The patterns this thread has used: a page asks for them many thousand times, and here it need not wait for other threads
    static MINE: RefCell<Patterns> = RefCell::default();
}

fn pattern(p: &str) -> &'static Pattern {
    if let Some(r) = MINE.with_borrow(|m| m.get(p).copied()) {
        return r;
    }
    let (name, r) = shared_pattern(p);
    MINE.with_borrow_mut(|m| m.insert(name, r));
    r
}

fn shared_pattern(p: &str) -> (&'static str, &'static Pattern) {
    if let Some((name, r)) = cache().read().unwrap().get_key_value(p) {
        return (name, r);
    }
    let t = translate(p);
    let exact = fancy_regex::RegexBuilder::new(&t)
        .backtrack_limit(10_000_000)
        .build()
        .unwrap_or_else(|e| panic!("bad pattern {p:?} -> {t:?}: {e}"));
    let new = Pattern { exact, uses: AtomicU32::new(0), quick: OnceLock::new() };
    let mut all = cache().write().unwrap();
    if let Some((name, r)) = all.get_key_value(p) {
        return (name, r);
    }
    let (name, r): (&'static str, &'static Pattern) = (Box::leak(p.into()), Box::leak(Box::new(new)));
    all.insert(name, r);
    (name, r)
}

pub fn rx(p: &str) -> &'static Regex {
    &pattern(p).exact
}

pub fn search(p: &str, s: &str) -> bool {
    let p = pattern(p);
    p.may_match(s) && p.exact.is_match(s).unwrap_or(false)
}

pub fn is_match_start(p: &str, s: &str) -> bool {
    search(&format!(r"\A(?:{p})"), s)
}

pub fn fullmatch(p: &str, s: &str) -> bool {
    search(&format!(r"\A(?:{p})\z"), s)
}

pub fn fullmatch_groups(p: &str, s: &str) -> Option<Vec<Option<String>>> {
    let p = pattern(&format!(r"\A(?:{p})\z"));
    if !p.may_match(s) {
        return None;
    }
    let c = p.exact.captures(s).ok()??;
    Some((0..c.len()).map(|i| c.get(i).map(|m| m.as_str().to_string())).collect())
}

pub fn count(p: &str, s: &str) -> usize {
    let p = pattern(p);
    if p.may_match(s) { p.exact.find_iter(s).filter(|m| m.is_ok()).count() } else { 0 }
}

pub fn findall(p: &str, s: &str) -> Vec<String> {
    let p = pattern(p);
    if !p.may_match(s) {
        return Vec::new();
    }
    p.exact.find_iter(s).filter_map(|m| m.ok()).map(|m| m.as_str().to_string()).collect()
}

pub fn sub(p: &str, repl: &str, s: &str) -> String {
    sub_n(p, repl, s, 0)
}

pub fn sub_n(p: &str, repl: &str, s: &str, count: usize) -> String {
    sub_fn_n(p, s, count, |c| expand(repl, c))
}

pub fn sub_fn<F: FnMut(&Captures) -> String>(p: &str, s: &str, f: F) -> String {
    sub_fn_n(p, s, 0, f)
}

pub fn sub_fn_n<F: FnMut(&Captures) -> String>(p: &str, s: &str, count: usize, f: F) -> String {
    let p = pattern(p);
    if p.may_match(s) { sub_re(&p.exact, s, count, f) } else { s.to_string() }
}

pub fn sub_re<F: FnMut(&Captures) -> String>(r: &Regex, s: &str, count: usize, mut f: F) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    let mut n = 0;
    for c in r.captures_iter(s) {
        let c = match c {
            Ok(c) => c,
            Err(_) => break,
        };
        let m = c.get(0).unwrap();
        out.push_str(&s[last..m.start()]);
        out.push_str(&f(&c));
        last = m.end();
        n += 1;
        if count > 0 && n >= count {
            break;
        }
    }
    out.push_str(&s[last..]);
    out
}

pub fn expand(t: &str, c: &Captures) -> String {
    if !t.contains('\\') {
        return t.to_string();
    }
    let ch: Vec<char> = t.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < ch.len() {
        if ch[i] == '\\' && i + 1 < ch.len() && ch[i + 1].is_ascii_digit() {
            let g = ch[i + 1] as usize - '0' as usize;
            if let Some(m) = c.get(g) {
                out.push_str(m.as_str());
            }
            i += 2;
        } else if ch[i] == '\\' && i + 1 < ch.len() && ch[i + 1] == '\\' {
            out.push('\\');
            i += 2;
        } else {
            out.push(ch[i]);
            i += 1;
        }
    }
    out
}

pub fn g<'a>(c: &'a Captures, n: usize) -> Option<&'a str> {
    c.get(n).map(|m| m.as_str())
}

pub fn split(p: &str, s: &str) -> Vec<String> {
    let p = pattern(p);
    if !p.may_match(s) {
        return vec![s.to_string()];
    }
    let mut out = Vec::new();
    let mut last = 0;
    for c in p.exact.captures_iter(s) {
        let c = match c {
            Ok(c) => c,
            Err(_) => break,
        };
        let m = c.get(0).unwrap();
        if m.end() == m.start() && m.start() == last && false {
            continue;
        }
        out.push(s[last..m.start()].to_string());
        for i in 1..c.len() {
            out.push(c.get(i).map(|x| x.as_str().to_string()).unwrap_or_default());
        }
        last = m.end();
    }
    out.push(s[last..].to_string());
    out
}


pub fn is_space(c: char) -> bool {
    matches!(c, '\t'..='\r' | '\x1c'..='\x1f' | ' ' | '\u{85}' | '\u{a0}' | '\u{1680}'
        | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
}

pub fn split_ws(s: &str) -> Vec<&str> {
    s.split(is_space).filter(|w| !w.is_empty()).collect()
}

pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

pub fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

pub fn strip_chars<'a>(s: &'a str, chars: &str) -> &'a str {
    s.trim_matches(|c| chars.contains(c))
}

pub fn len(s: &str) -> usize {
    s.chars().count()
}

pub fn slice(s: &str, a: isize, b: Option<isize>) -> String {
    let c: Vec<char> = s.chars().collect();
    let n = c.len() as isize;
    let norm = |i: isize| -> usize {
        let i = if i < 0 { i + n } else { i };
        i.clamp(0, n) as usize
    };
    let a = norm(a);
    let b = norm(b.unwrap_or(n));
    if a >= b {
        return String::new();
    }
    c[a..b].iter().collect()
}

pub fn translate_map(s: &str, map: &[(char, &str)]) -> String {
    if !s.chars().any(|c| map.iter().any(|(k, _)| *k == c)) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match map.iter().find(|(k, _)| *k == c) {
            Some((_, v)) => out.push_str(v),
            None => out.push(c),
        }
    }
    out
}

pub fn translate_chars(s: &str, from: &str, to: &str) -> String {
    let f: Vec<char> = from.chars().collect();
    let t: Vec<char> = to.chars().collect();
    s.chars()
        .map(|c| match f.iter().position(|x| *x == c) {
            Some(i) => t[i],
            None => c,
        })
        .collect()
}

pub fn nfkc(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.nfkc().collect()
}

pub fn category(c: char) -> &'static str {
    use unicode_general_category::{get_general_category, GeneralCategory::*};
    match get_general_category(c) {
        UppercaseLetter => "Lu",
        LowercaseLetter => "Ll",
        TitlecaseLetter => "Lt",
        ModifierLetter => "Lm",
        OtherLetter => "Lo",
        NonspacingMark => "Mn",
        SpacingMark => "Mc",
        EnclosingMark => "Me",
        DecimalNumber => "Nd",
        LetterNumber => "Nl",
        OtherNumber => "No",
        ConnectorPunctuation => "Pc",
        DashPunctuation => "Pd",
        OpenPunctuation => "Ps",
        ClosePunctuation => "Pe",
        InitialPunctuation => "Pi",
        FinalPunctuation => "Pf",
        OtherPunctuation => "Po",
        MathSymbol => "Sm",
        CurrencySymbol => "Sc",
        ModifierSymbol => "Sk",
        OtherSymbol => "So",
        SpaceSeparator => "Zs",
        LineSeparator => "Zl",
        ParagraphSeparator => "Zp",
        Control => "Cc",
        Format => "Cf",
        Surrogate => "Cs",
        PrivateUse => "Co",
        Unassigned => "Cn",
        _ => "Cn",
    }
}

pub fn is_mark(c: char) -> bool {
    category(c).starts_with('M')
}

pub fn is_digit(c: char) -> bool {
    let cat = category(c);
    cat == "Nd" || (cat == "No" && matches!(c, '\u{b2}' | '\u{b3}' | '\u{b9}' | '\u{2070}'..='\u{2079}'
        | '\u{2080}'..='\u{2089}' | '\u{2460}'..='\u{2468}' | '\u{2474}'..='\u{247c}'
        | '\u{2488}'..='\u{2490}' | '\u{24ea}' | '\u{24f5}'..='\u{24fd}' | '\u{24ff}'
        | '\u{2776}'..='\u{277e}' | '\u{2780}'..='\u{2788}' | '\u{278a}'..='\u{2792}'))
}

pub fn is_alpha(c: char) -> bool {
    category(c).starts_with('L')
}

pub fn is_alnum(c: char) -> bool {
    let cat = category(c);
    cat.starts_with('L') || cat.starts_with('N')
}

pub fn is_upper(s: &str) -> bool {
    let mut any = false;
    for c in s.chars() {
        if c.is_lowercase() {
            return false;
        }
        if c.is_uppercase() {
            any = true;
        }
    }
    any
}

pub fn lower(s: &str) -> String {
    s.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_form_finds_at_least_what_the_exact_pattern_finds() {
        let patterns = [
            r"\bBox\s+\d", r"(?i)\bdoi\b|\b10\.\d{4,9}/|\bisbn", r"\s+([,،؛:!?؟]|\.(?![A-Za-z0-9]))", r"([،,:؛.])\s*\1+", r"[a-z]+\s*$|^\d+$",
            r"(?<=[ا-ی])(?=[0-9])", r"(?<![ا-ی])(ن?می) (?=[ا-ی])", r"(?<=a)(?<!ba)c(?=d)(?!de)", r"(?=ab)(?<=c)a", r"(?:(?<=a)|(?<=b)|x)c", r"(?>a+)b",
            r"(?<=[»”])[\d۰-۹]{1,2}(?=\s+[ء-ی])", r"^\s*(?:Notes|منابع)\s*[:.]?\s*$", r"(?:(?<!a)b)+c", r"a(?=b|$)", r"(?:a|(?=b))c", r"(\w)\1", r"(?<!\d)([12])\1(?!\d)", r"(?:(a)|b)c\1", r"(^a|b)\1",
        ];
        let pieces = ["a", "b", "c", "d", "e", "x", " ", "  ", "\n", "Box", "doi", "10.1234/", "1", "۱۲", "می", "نمی", "کتاب", "»", "،", ".", ":", "Notes", "منابع", "<b>", "</b>", "\u{200c}"];
        let mut seed = 7u64;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let (mut found, mut spared) = (vec![0; patterns.len()], vec![0; patterns.len()]);
        for _ in 0..30_000 {
            let s: String = (0..next(9)).map(|_| pieces[next(pieces.len())]).collect();
            for (i, p) in patterns.iter().enumerate() {
                let p = pattern(p);
                // (may_match itself checks, in the tests, that nothing is missed)
                if !p.may_match(&s) {
                    spared[i] += 1;
                } else if p.exact.is_match(&s).unwrap() {
                    found[i] += 1;
                }
            }
        }
        for (i, p) in patterns.iter().enumerate() {
            assert!(found[i] > 0, "{p} never found anything: the test proves nothing about it");
            assert!(spared[i] > 0, "{p} has no quick form");
        }
    }

    #[test]
    fn patterns_that_need_no_quick_form_get_none() {
        for p in [r"[a-z]+\d", r"(?i)press|journal", r"(?s)<b>.*?</b>", r"\w*(?=x)?"] {
            assert!(quick_form(&translate(p)).is_none(), "{p}");
        }
    }
}

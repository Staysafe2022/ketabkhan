//! Readings of the built-in books, checked sentence by sentence (checked.tsv): a word between its neighbours, and its sound there.
//! They have the last word: after the model, the word lists and every rule. Only the neighbours written in the list have to stand
//! there, so it holds wherever a sentence is cut for the voice, and for the same sentence in any other book.

use std::collections::HashMap;
use std::sync::LazyLock;

struct Reading {
    before: Vec<String>,
    after: Vec<String>,
    /// … the same half by half («خسته‌کننده» is «خسته کننده»)
    halves: (Vec<String>, Vec<String>),
    sound: &'static str,
}

/// A word as it is compared: without marks, vowel signs and half-spaces
fn bare(w: &str) -> String {
    // («عزراییل» is spoken from «عزرائیل»)
    crate::lexicon::core(w).chars().filter(|c| *c != '\u{200c}' && !('\u{064b}'..='\u{0655}').contains(c)).map(|c| if c == 'ئ' { 'ی' } else { c }).collect::<String>()
        // («اعضاء کمیته» is spoken from «اعضای کمیته»)
        .replace("اء", "ای")
}

fn bares(text: &str) -> Vec<String> {
    text.split_whitespace().map(bare).filter(|w| !w.is_empty()).collect()
}

/// Every word at its half-spaces: a book sets a word in halves where another ties them, and the voice reads both alike
fn halves<'a>(words: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    words.into_iter().flat_map(|w| w.split('\u{200c}')).map(bare).filter(|w| !w.is_empty()).collect()
}

fn parse(list: &'static str) -> HashMap<String, Vec<Reading>> {
    let mut all: HashMap<String, Vec<Reading>> = HashMap::new();
    for line in list.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (Some((text, sound)), Some(o), Some(c)) = (line.split_once('\t'), line.find('['), line.find(']')) else { continue };
        let r = Reading { before: bares(&text[..o]), after: bares(&text[c + 1..]), halves: (halves(text[..o].split_whitespace()), halves(text[c + 1..].split_whitespace())), sound };
        all.entry(bare(&text[o + 1..c])).or_default().push(r);
    }
    all
}

static LIST: LazyLock<HashMap<String, Vec<Reading>>> = LazyLock::new(|| parse(include_str!("checked.tsv")));

/// The consonants of a sound; «ژ» stands with «ز» («فرض هاروی» said as one word comes out as "far;Aruy")
fn bones(sound: &str) -> Vec<char> {
    let mut v: Vec<char> = sound.trim_end_matches('1').chars().map(|c| if c == ';' { 'z' } else { c })
        .filter(|c| c.is_ascii_alphabetic() && !matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'A' | 'y' | 'v' | 'w' | 'h')).collect();
    v.dedup();
    v
}

/// Two sounds of one spelling: the same consonants, whatever the vowels, a doubled letter or the joining «-e»
fn alike(a: &str, b: &str) -> bool {
    bones(a) == bones(b)
}

/// The same for a word of an Arabic pair, whose «ال» is said with the first word or with the second: «وظایف الاعضا» as "vazAyefe
/// ?ola?zA" or as "vazAyefol ?a?zA"
fn alike_with_al(a: &str, b: &str) -> bool {
    let root = |s: &str| {
        let s = s.trim_end_matches('1');
        let s = ["?al", "?ol", "?el", "?Al"].iter().find_map(|al| s.strip_prefix(al)).unwrap_or(s);
        bones(s.strip_suffix("ol").unwrap_or(s))
    };
    root(a) == root(b)
}

/// The sound lost one consonant («سگ هار» said as "sahAr"): only for the very word the list means
fn one_lost(said: &str, listed: &str) -> bool {
    let (s, l) = (bones(said), bones(listed));
    l.len() >= 3 && s.len() + 1 == l.len() && s[0] == l[0] && (1..l.len()).any(|k| l[..k].iter().chain(&l[k + 1..]).eq(s.iter()))
}

/// `before`, `after`: the book's text around the sentence; `taught`: a word whose sound the reader has set, which stays as it is
pub fn settle(sentence: &str, (before, after): (&str, &str), taught: &dyn Fn(&str) -> bool, phrases: &mut [(String, f64)]) {
    settle_with(&LIST, sentence, (before, after), taught, phrases);
}

fn settle_with(list: &HashMap<String, Vec<Reading>>, sentence: &str, (before, after): (&str, &str), taught: &dyn Fn(&str) -> bool, phrases: &mut [(String, f64)]) {
    let ws: Vec<String> = sentence.split_whitespace().filter(|w| !bare(w).is_empty()).map(str::to_string).collect();
    let own: Vec<String> = ws.iter().map(|w| bare(w)).collect();
    if !own.iter().any(|w| list.contains_key(w)) {
        return;
    }
    let words = |t: &'_ str| t.split_whitespace().filter(|w| !bare(w).is_empty()).map(str::to_string).collect::<Vec<String>>();
    let (words_before, words_after) = (words(before), words(after));
    let mut near: Vec<String> = before.split_whitespace().rev().take(12).map(bare).filter(|w| !w.is_empty()).collect();
    near.reverse();
    let from = near.len();
    near.extend(own.iter().cloned());
    near.extend(after.split_whitespace().take(12).map(bare).filter(|w| !w.is_empty()));
    let found: Vec<(usize, &str)> = own.iter().enumerate().filter_map(|(i, w)| {
        let (head, tail) = (&near[..from + i], &near[from + i + 1..]);
        let readings = list.get(w)?;
        if taught(&crate::lexicon::core(&ws[i])) {
            return None;
        }
        let head_halves = halves(words_before.iter().chain(&ws[..i]).map(String::as_str).rev().take(12).collect::<Vec<_>>().into_iter().rev());
        let tail_halves = halves(ws[i + 1..].iter().chain(&words_after).map(String::as_str).take(12));
        // (a word with a comma or a full stop after it is joined to nothing: «رسید به ده، خودش», «در ضمن، صحبت»)
        let shut = ws[i].ends_with(['،', '؛', ',', ';', '.', ':', '!', '؟', '?']);
        // (the one with the most neighbours)
        readings.iter().filter(|r| !(shut && r.sound.ends_with('1'))).filter(|r| head.ends_with(&r.before) && tail.starts_with(&r.after) || head_halves.ends_with(&r.halves.0) && tail_halves.starts_with(&r.halves.1))
            .max_by_key(|r| r.before.len() + r.after.len()).map(|r| (i, r.sound))
    }).collect();
    if found.is_empty() {
        return;
    }
    let said: Vec<(usize, usize, String)> = phrases.iter().enumerate()
        .flat_map(|(p, ph)| ph.0.split(' ').enumerate().map(move |(k, t)| (p, k, t.to_string()))).filter(|t| !t.2.is_empty()).collect();
    let sounds: Vec<String> = said.iter().map(|t| t.2.clone()).collect();
    let pairs: HashMap<usize, usize> = crate::lexicon::align_words(&ws, &sounds).into_iter().collect();
    for (i, sound) in &found {
        // (a word that got no sound, «چوخ» in "CuxbaxtiyAr", what follows «بچه هات» said as one, or a figure: where it would be beside
        // its neighbours, or the end of the sentence)
        let places: Vec<usize> = match pairs.get(i) {
            Some(j) => vec![*j],
            None => (1..=3).flat_map(|d| [i.checked_sub(d).and_then(|h| pairs.get(&h)).map(|j| j + d), pairs.get(&(i + d)).and_then(|j| j.checked_sub(d))]).flatten()
                .chain((i + 3 >= ws.len()).then(|| (sounds.len() + i).checked_sub(ws.len())).flatten()).collect(),
        };
        // (a word said in two parts, «پشت‌بام», has them joined by _ in the list; one sound of two words stands at either of them)
        let parts: Vec<&str> = sound.split('_').collect();
        let whole = parts.concat();
        // (words and sounds can be a step apart, after a figure or two words said as one: the neighbour that has these consonants)
        let arabic = whole.trim_end_matches('1').ends_with("ol") || own[*i].starts_with("ال");
        let at = |j: usize| sounds.get(j..j.saturating_add(parts.len())).map(|s| s.concat());
        let fits = |j: &usize| at(*j).is_some_and(|s| alike(&s, &whole) || arabic && alike_with_al(&s, &whole));
        let near = places.iter().flat_map(|j| [Some(*j), Some(j + 1), j.checked_sub(1), Some(j + 2), j.checked_sub(2)]).flatten().find(fits);
        let Some(j) = near.or_else(|| places.iter().copied().find(|j| at(*j).is_some_and(|s| one_lost(&s, &whole)))) else { continue };
        for (part, (p, k, _)) in parts.iter().zip(&said[j..]) {
            let mut t: Vec<&str> = phrases[*p].0.split(' ').collect();
            t[*k] = part;
            phrases[*p].0 = t.join(" ");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# a note\nخسته کننده ی [گرگ]\tgarge1\nآن [کرم] خاکی\tkerme1\n[کرم]\tkaram\nاز خدا\u{200c}ی [کرم] خواست\tkarim\nدست [بردار]\tbardAr\n[پشت\u{200c}بام] خانه\tpoSt_bAme1\nریش [سفید] ده\triSsefid\n[وظایف] الاعضا\tvazAyefol\nوظایف [الاعضا]\t?a?zA\n[سگ] هار\tsagehAr\n";

    fn read(s: &str, before: &str, after: &str, ph: &[&str]) -> String {
        let mut p: Vec<(String, f64)> = ph.iter().map(|x| (x.to_string(), 0.2)).collect();
        settle_with(&parse(SAMPLE), s, (before, after), &|w| w == "گرم", &mut p);
        p.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(" | ")
    }

    #[test]
    fn the_neighbours_decide_and_the_most_of_them_first() {
        assert_eq!(read("آن کرمِ خاکی را دید.", "", "", &["?An kerem xAki rA did"]), "?An kerme1 xAki rA did");
        assert_eq!(read("مردی باکرم، کرم داشت.", "", "", &["mardi bA karam", "kerm dASt"]), "mardi bA karam | karam dASt");
        assert_eq!(read("از خدای کرم خواست.", "", "", &["?az xodAye1 kerem xAst"]), "?az xodAye1 karim xAst");
        assert_eq!(read("هیچ نگفت.", "", "", &["hiC nagoft"]), "hiC nagoft");
        // (no «-e» before a comma)
        assert_eq!(read("آن کرم، خاکی بود.", "", "", &["?An karam", "xAki bud"]), "?An karam | xAki bud");
        // (a neighbour that the voice reads tied to the word beside it)
        assert_eq!(read("هوای خسته\u{200c}کننده\u{200c}ی گرگ دشت.", "", "", &["havAye1 xastekonandeye1 gorge1 daSt"]), "havAye1 xastekonandeye1 garge1 daSt");
    }

    #[test]
    fn what_the_reader_taught_stays() {
        let mut p = vec![("dast bordAr".to_string(), 0.2)];
        settle_with(&parse(SAMPLE), "دست بردار", ("", ""), &|w| w == "بردار", &mut p);
        assert_eq!(p[0].0, "dast bordAr");
    }

    #[test]
    fn a_sound_takes_the_place_of_its_own_word_only() {
        // (words and sounds a step apart: a figure has a sound and is no word here)
        assert_eq!(read("۱۲ از خدای کرم خواست.", "", "", &["davAzdah ?az xodAye1 kerem xAst"]), "davAzdah ?az xodAye1 karim xAst");
        // (two words said as one before it)
        assert_eq!(read("این را بچه هات بردار", "دست", "", &["?in rA baCCehAt bordAr"]), "?in rA baCCehAt bordAr");
        assert_eq!(read("او بچه هات کرم", "", "", &["?u baCCehAt kerem"]), "?u baCCehAt karam");
        // («گل» for «کرم»: nothing with its consonants is there)
        assert_eq!(read("هیچ کرم نبود.", "", "", &["hiC gol nabud"]), "hiC gol nabud");
        // (one word in two parts, also over a breath; two words in one)
        assert_eq!(read("از پشت\u{200c}بام خانه", "", "", &["?az poSt bAm", "xAne"]), "?az poSt bAme1 | xAne");
        assert_eq!(read("از پشت\u{200c}بام خانه", "", "", &["?az poSte1", "bAm xAne"]), "?az poSt | bAme1 xAne");
        assert_eq!(read("یک ریش سفید ده", "", "", &["yek riSsefide1 deh"]), "yek riSsefid deh");
        assert_eq!(read("تشریح و وظایف الاعضا آموخت", "", "", &["taSrih va vazAyefe1 ?ola?zA ?Amuxt"]), "taSrih va vazAyefol ?a?zA ?Amuxt");
        assert_eq!(read("مثل سگ هار", "", "", &["mesle1 sahAr"]), "mesle1 sagehAr");
        // (a figure has more sounds than words: its neighbour is found from the other side)
        assert_eq!(read("در سال ۱۹۱۲ کرم خاکی", "", "", &["dar sAle1 hezAr ?o nohsad ?o davAzdah kerm xAki"]), "dar sAle1 hezAr ?o nohsad ?o davAzdah karam xAki");
        // (nothing is said at all, or less than the sentence has: no place for it, and no fall)
        assert_eq!(read("کرم", "", "", &[""]), "");
        assert_eq!(read("بچه هات کرم", "", "", &["?u"]), "?u");
        assert_eq!(read("کرم بچه هات و دیگر هیچ", "", "", &["?u"]), "?u");
    }

    #[test]
    fn the_neighbours_may_stand_in_the_piece_before_or_after() {
        assert_eq!(read("کرم", "در باغ آن", " خاکی را دید.", &["karam"]), "kerme1");
        assert_eq!(read("بردار", "از این کار دست", "", &["bordAr"]), "bardAr");
    }

    #[test]
    fn every_line_of_the_list_is_whole() {
        for line in include_str!("checked.tsv").lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (text, sound) = line.split_once('\t').unwrap_or_else(|| panic!("no sound: {line}"));
            assert!(text.matches('[').count() == 1 && text.matches(']').count() == 1 && text.find('[') < text.find(']'), "one word in [ ]: {line}");
            assert!(!sound.is_empty() && !sound.contains([' ', '\t', '|']) && sound.is_ascii(), "one sound: {line}");
            assert!(!bare(&text[text.find('[').unwrap() + 1..text.find(']').unwrap()]).is_empty(), "no word: {line}");
        }
    }
}

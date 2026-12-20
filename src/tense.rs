//! «می‌برد» is mibarad (takes) or mibord (was taking): Persian spells both alike, and a sentence on its own may not tell
//! («ماهی سیاه از فراوانی آب لذت می‌برد»). The nearest clear verb of the sentence decides, else the story around it does.
//! What someone says between « and » does not follow the story's tense.

use crate::lexicon::core;

/// Past stems written unlike the present
const PAST: &[&str] = &["کرد", "شد", "بود", "گفت", "رفت", "آمد", "زد", "دید", "داشت", "نشست", "گرفت", "گذاشت", "ایستاد", "افتاد", "رسید", "پرسید", "شنید", "خواست", "توانست",
    "دانست", "ریخت", "انداخت", "ساخت", "شناخت", "فروخت", "آموخت", "سوخت", "پخت", "یافت", "خوابید", "پرید", "دوید", "کشید", "پیچید", "ترسید", "خندید", "چرخید", "جوید", "لرزید", "پاشید",
    "بوسید", "پوشید", "فهمید", "بخشید", "چسبید", "نوشت", "گشت", "برگشت", "برداشت", "گذشت", "جست", "شست", "بست", "داد", "مرد", "فرستاد", "گریخت", "کوشید", "بارید", "تابید", "درخشید", "جنبید",
    "غلتید", "نالید", "گردید", "چید", "خرید", "دزدید", "مالید", "لغزید", "نگریست", "گریست", "می‌زیست", "آویخت", "آمیخت", "شکافت", "کاشت", "نواخت", "پرداخت", "پنداشت"];
/// Words before which a past-looking form is not past: «خواهد رفت», «باید کرد»
const MODAL: &[&str] = &["خواهم", "خواهی", "خواهد", "خواهیم", "خواهید", "خواهند", "نخواهم", "نخواهی", "نخواهد", "نخواهیم", "نخواهید", "نخواهند", "باید", "نباید", "می‌توان", "نمی‌توان",
    "می‌شود", "نمی‌شود", "بتوان", "نتوان", "می‌بایست"];
/// «مبادا بو نبرد», «که نخورد»: a wish, not something that happened
const WISH: &[&str] = &["که", "تا", "اگر", "باید", "نباید", "مبادا", "بگذار", "نگذار", "کاش", "هرگز", "شاید", "چنانچه"];
/// The verbs written alike: spelling, present, past
const ALIKE: &[(&str, &str, &str)] = &[("برد", "barad", "bord"), ("خورد", "xorad", "xord"), ("آورد", "Avarad", "Avard"), ("یاورد", "Avarad", "Avard"), ("شمرد", "Somarad", "Somord"),
    ("سپرد", "separad", "sepord"), ("فشرد", "feSarad", "feSord"), ("اند", "Anad", "And")];

fn with_mi(w: &str) -> Option<&str> {
    ["نمی\u{200c}", "می\u{200c}", "برمی\u{200c}", "برنمی\u{200c}", "درمی\u{200c}", "درنمی\u{200c}"].iter().find_map(|p| w.strip_prefix(p))
}

/// The endings of a verb written alike (present, past), and whether it has «می»
fn alike(w: &str) -> Option<(&'static str, &'static str, bool)> {
    let pair = |stem: &str| ALIKE.iter().find(|(s, _, _)| if *s == "اند" { stem.chars().count() > 3 && stem.ends_with(s) } else { stem == *s }).map(|(_, a, b)| (*a, *b));
    if let Some(stem) = with_mi(w) {
        return if matches!(stem, "تواند" | "داند") { None } else { pair(stem).map(|(a, b)| (a, b, true)) };
    }
    let stem = w.strip_prefix("برن").or_else(|| w.strip_prefix('ن'))?;
    if !matches!(stem, "برد" | "خورد" | "یاورد" | "ماند" | "خواند") { return None; }
    if stem == "ماند" || stem == "خواند" { return Some(("Anad", "And", false)); }
    pair(stem).map(|(a, b)| (a, b, false))
}

/// Some(true): a verb in the past; Some(false): in the present
fn tense(w: &str, modal: bool) -> Option<bool> {
    if matches!(w, "است" | "نیست" | "هست" | "هستند" | "نیستند" | "هستم" | "هستیم" | "دارد" | "دارند" | "دارم" | "داریم" | "ندارد" | "ندارند") {
        return Some(false);
    }
    let past = |s: &str| ["", "م", "ند", "یم"].iter().any(|e| s.strip_suffix(e).is_some_and(|s| PAST.contains(&s)));
    if let Some(stem) = with_mi(w) {
        if past(stem) || ["م", "ند", "یم"].iter().any(|e| stem.strip_suffix(e).is_some_and(|s| alike(&format!("می\u{200c}{s}")).is_some())) {
            return Some(true);
        }
        return (alike(w).is_none() && stem.ends_with(['د', 'م'])).then_some(false);
    }
    let bare = w.strip_prefix('ن').filter(|s| past(s)).unwrap_or(w);
    (past(bare) && bare != "مردم" && !modal).then_some(true)
}

/// The words of `text`, each with whether somebody says it
fn words(text: &str, mut said: bool) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for line in text.split('\n') {
        let dash = line.trim_start().starts_with(['-', '–', '—', 'ـ']);
        for w in line.split_whitespace() {
            said |= w.contains('«');
            let k = core(w).to_string();
            if !k.is_empty() { out.push((k, said || dash)); }
            // («دختر گفت: خواب من به چه دردت می‌خورد؟»: said without « »)
            if w.rfind('»') > w.rfind('«') { said = false; } else if w.ends_with(':') { said = true; }
        }
    }
    out
}

fn clear_verbs(ws: &[(String, bool)]) -> Vec<(usize, bool, bool)> {
    (0..ws.len()).filter_map(|i| tense(&ws[i].0, ws[i.saturating_sub(4)..i].iter().any(|w| MODAL.contains(&w.0.as_str()))).map(|t| (i, ws[i].1, t))).collect()
}

/// The last few paragraphs of `text`: the part of the story a sentence belongs to
pub fn tail(text: &str) -> &str {
    let start = text.char_indices().rev().nth(900).map_or(0, |(i, _)| i);
    if start == 0 { return text; }
    // (from the start of a paragraph, so a « is never cut off from its »; else as it is)
    text[..start].rfind('\n').filter(|i| start - i < 4000).map_or(&text[start..], |i| &text[i + 1..])
}

/// Puts the verbs written alike in the tense of the sentence, or of the story `before` and `after` it
pub fn settle(sentence: &str, before: &str, after: &str, phrases: &mut [(String, f64)]) {
    // (whether `before` ends inside somebody's words; a new paragraph after a missing » starts afresh)
    let last = before.rsplit('\n').next().unwrap_or("");
    let said = last.rfind('«').is_some_and(|o| last.rfind('»').is_none_or(|c| c < o))
        || last.rfind([':', '»']).is_some_and(|k| last[k..].starts_with(':'))
        || last.trim_start().starts_with(['-', '–', '—', 'ـ']);
    let ws = words(sentence, said);
    if !ws.iter().any(|(w, _)| alike(w).is_some()) {
        return;
    }
    let clear = clear_verbs(&ws);
    let story = || -> Option<bool> {
        let (mut past, mut now) = (0, 0);
        for text in [before, after] {
            for (_, s, t) in clear_verbs(&words(text, false)) {
                if !s { if t { past += 1 } else { now += 1 } }
            }
        }
        if past >= 2 && past >= 2 * now { Some(true) } else if now >= 2 && now >= 2 * past { Some(false) } else { None }
    };
    let mut at = (0, 0);
    for (i, (w, s)) in ws.iter().enumerate() {
        let Some((present, past, mi)) = alike(w) else { continue };
        // its sound: the next one with either ending
        let found = (at.0..phrases.len()).find_map(|p| {
            phrases[p].0.split(' ').enumerate().skip(if p == at.0 { at.1 } else { 0 })
                .find(|(_, t)| { let t = t.trim_end_matches('1'); (t.ends_with(present) || t.ends_with(past)) && (t.contains("mi") == mi) && (mi || t.contains("na")) })
                .map(|(k, _)| (p, k))
        });
        let Some((p, k)) = found else { continue };
        at = (p, k + 1);
        // «ناگفته نماند» (be it said), «از آن نام می‌برد» (the writer, now), «و اکنون … می‌برد»
        let prev = if i > 0 { ws[i - 1].0.as_str() } else { "" };
        if matches!(prev, "ناگفته" | "نام") || ws[..i].iter().any(|w| w.0 == "اکنون") { continue; }
        let near = clear.iter().filter(|c| c.1 == *s).min_by_key(|c| c.0.abs_diff(i)).map(|c| c.2);
        let wish = !mi && ws[..i].iter().rev().take(8).any(|(w, _)| WISH.contains(&w.as_str()));
        let want = match near.or_else(|| if *s { None } else { story() }) {
            Some(true) if !wish => past,
            Some(false) if mi => present,
            _ => continue,
        };
        let mut t: Vec<String> = phrases[p].0.split(' ').map(str::to_string).collect();
        let bare = t[k].trim_end_matches('1');
        let other = if want == past { present } else { past };
        if let Some(stem) = bare.strip_suffix(other) {
            t[k] = format!("{stem}{want}");
            phrases[p].0 = t.join(" ");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(s: &str, before: &str, ph: &str) -> String {
        let mut p = vec![(ph.to_string(), 0.2)];
        settle(s, before, "", &mut p);
        p.remove(0).0
    }

    #[test]
    fn verbs_written_alike_follow_the_story() {
        let story = "ماهی به راه افتاد. آب همه‌جا را گرفته بود.";
        assert_eq!(read("ماهی از آب لذت می\u{200c}برد.", story, "mAhi ?az ?Ab lezzat mibarad"), "mAhi ?az ?Ab lezzat mibord");
        assert_eq!(read("ماهی از آب لذت می\u{200c}برد.", "", "mAhi ?az ?Ab lezzat mibarad"), "mAhi ?az ?Ab lezzat mibarad");
        assert_eq!(read("«حرف، حرف می\u{200c}آورد.»", story, "harf harf miAvarad"), "harf harf miAvarad");
        assert_eq!(read("او را می\u{200c}کشید و می\u{200c}خواباند.", "", "?u rA mikeSid va mixAbAnad"), "?u rA mikeSid va mixAbAnd");
        assert_eq!(read("تاب می\u{200c}خورد و فریاد می\u{200c}کشد", story, "tAb mixorad va faryAd mikeSad"), "tAb mixorad va faryAd mikeSad");
        assert_eq!(read("آنور رفت، به جایی برنخورد.", "", "?Anvar raft be jAyi barnaxorad"), "?Anvar raft be jAyi barnaxord");
        assert_eq!(read("گفت که غذا نخورد.", "", "goft ke qazA naxorad"), "goft ke qazA naxorad");
        assert_eq!(read("دختر گفت: به چه دردت می\u{200c}خورد؟", story, "doxtar goft be Ce dardat mixorad"), "doxtar goft be Ce dardat mixorad");
        assert_eq!(read("ناگفته نماند که رفتند.", "", "nAgofte namAnad ke raftand"), "nAgofte namAnad ke raftand");
        assert_eq!(read("او می\u{200c}داند و می\u{200c}تواند.", story, "?u midAnad va mitavAnad"), "?u midAnad va mitavAnad");
    }
}

//! «می‌برد» is mibarad (takes) or mibord (was taking): Persian spells both alike, and a sentence on its own may not tell
//! («ماهی سیاه از فراوانی آب لذت می‌برد»). The nearest clear verb of the sentence decides, else the story around it does.
//! What someone says between « and » does not follow the story's tense.

use crate::lexicon::core;

/// Past stems written unlike the present
const PAST: &[&str] = &["کرد", "شد", "بود", "گفت", "رفت", "آمد", "زد", "دید", "داشت", "نشست", "گرفت", "گذاشت", "ایستاد", "افتاد", "رسید", "پرسید", "شنید", "خواست", "توانست",
    "دانست", "ریخت", "انداخت", "ساخت", "شناخت", "فروخت", "آموخت", "سوخت", "پخت", "یافت", "خوابید", "پرید", "دوید", "کشید", "پیچید", "ترسید", "خندید", "چرخید", "جوید", "لرزید", "پاشید",
    "بوسید", "پوشید", "فهمید", "بخشید", "چسبید", "نوشت", "گشت", "برگشت", "برداشت", "گذشت", "جست", "شست", "بست", "داد", "مرد", "فرستاد", "گریخت", "کوشید", "بارید", "تابید", "درخشید", "جنبید",
    "غلتید", "مکید", "بلعید", "کوبید", "جنگید", "رقصید", "وزید", "رویید", "تراشید", "خراشید", "تکانید", "پسندید", "نالید", "گردید", "چید", "خرید", "دزدید", "مالید", "لغزید", "نگریست", "گریست",
    "می‌زیست", "آویخت", "آمیخت", "شکافت", "کاشت", "نواخت", "پرداخت", "پنداشت", "شکست", "کشت", "برید", "نوشید", "دوخت", "بافت", "ربود", "گشود", "افزود", "نهاد", "خزید", "تاخت", "باخت", "چکید", "تپید", "خفت"];
/// Words before which a past-looking form is not past: «خواهد رفت», «باید کرد»
const MODAL: &[&str] = &["خواهم", "خواهی", "خواهد", "خواهیم", "خواهید", "خواهند", "نخواهم", "نخواهی", "نخواهد", "نخواهیم", "نخواهید", "نخواهند", "باید", "نباید", "می‌توان", "نمی‌توان",
    "می‌شود", "نمی‌شود", "بتوان", "نتوان", "می‌بایست"];
/// «مبادا بو نبرد», «که نخورد»: a wish, not something that happened
const WISH: &[&str] = &["که", "تا", "اگر", "باید", "نباید", "مبادا", "بگذار", "نگذار", "کاش", "هرگز", "شاید", "چنانچه"];
/// The verbs written alike: spelling, present, past
const ALIKE: &[(&str, &str, &str)] = &[("برد", "barad", "bord"), ("خورد", "xorad", "xord"), ("آورد", "Avarad", "Avard"), ("یاورد", "Avarad", "Avard"), ("اورد", "Avarad", "Avard"), ("شمرد", "Somarad", "Somord"),
    ("سپرد", "separad", "sepord"), ("فشرد", "feSarad", "feSord"), ("اند", "Anad", "And")];

fn with_mi(w: &str) -> Option<&str> {
    ["نمی\u{200c}", "می\u{200c}", "برمی\u{200c}", "برنمی\u{200c}", "درمی\u{200c}", "درنمی\u{200c}"].iter().find_map(|p| w.strip_prefix(p))
        // («میاورد», «نمیکرد»: without the half-space only what cannot be another word)
        .or_else(|| ["نمی", "می"].iter().find_map(|p| w.strip_prefix(p)).filter(|s| matches!(*s, "برد" | "خورد" | "آورد" | "اورد") || s.chars().count() > 2 && PAST.contains(s)))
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
    if matches!(w, "است" | "نیست" | "هست" | "هستند" | "نیستند" | "بروم" | "هستم" | "هستیم" | "دارد" | "دارند" | "دارم" | "داریم" | "ندارد" | "ندارند") {
        return Some(false);
    }
    let past = |s: &str| ["", "م", "ند", "یم"].iter().any(|e| s.strip_suffix(e).is_some_and(|s| PAST.contains(&s)));
    let past_suffix = |s: &str| {
        ["یدم", "یدند", "یدیم", "ستند", "ستم", "ستیم", "ختند", "ختم", "ختیم", "فتند", "فتم", "فتیم", "شتند", "شتم", "شتیم", "ودند", "ودم", "ودیم", "ادند", "ادم", "ادیم"]
            .iter().any(|e| s.len() > e.len() && s.ends_with(e))
    };
    if let Some(stem) = with_mi(w) {
        if past(stem) || past_suffix(stem) || ["م", "ند", "یم"].iter().any(|e| stem.strip_suffix(e).is_some_and(|s| alike(&format!("می\u{200c}{s}")).is_some())) {
            return Some(true);
        }
        if matches!(stem, "آید" | "گوید" | "جوید" | "پاید" | "زاید" | "نماید" | "فرماید" | "گشاید") { return Some(false); }
        // («می\u{200c}مکید» was sucking, «می\u{200c}گویید» you say: not clear)
        if stem.ends_with("ید") { return None; }
        return (alike(w).is_none() && stem.ends_with(['د', 'م'])).then_some(false);
    }
    let bare = w.strip_prefix('ن').filter(|s| past(s)).unwrap_or(w);
    (past(bare) && bare != "مردم" && !modal).then_some(true)
}

/// The words of `text`, each with whether somebody says it and whether it carries explicit author vowel marks
fn words(text: &str, mut said: bool) -> Vec<(String, bool, bool)> {
    let mut out = Vec::new();
    for line in text.split('\n') {
        let dash = line.trim_start().starts_with(['-', '–', '—', 'ـ']);
        for w in line.split_whitespace() {
            said |= w.contains('«');
            let marked = w.chars().any(|c| matches!(c, '\u{064e}' | '\u{064f}' | '\u{0650}' | '\u{0651}' | '\u{0652}'));
            let k = core(w).to_string();
            if !k.is_empty() { out.push((k, said || dash, marked)); }
            // («دختر گفت: خواب من به چه دردت می‌خورد؟»: said without « »)
            if w.rfind('»') > w.rfind('«') { said = false; } else if w.ends_with(':') { said = true; }
        }
    }
    out
}

fn clear_verbs(ws: &[(String, bool, bool)]) -> Vec<(usize, bool, bool)> {
    (0..ws.len()).filter_map(|i| tense(&ws[i].0, ws[i.saturating_sub(4)..i].iter().any(|w| MODAL.contains(&w.0.as_str()))).map(|t| (i, ws[i].1, t))).collect()
}

/// The last few paragraphs of `text`: the part of the story a sentence belongs to
pub fn tail(text: &str) -> &str {
    let start = text.char_indices().rev().nth(900).map_or(0, |(i, _)| i);
    if start == 0 { return text; }
    // (from the start of a paragraph, so a « is never cut off from its »; else as it is)
    text[..start].rfind('\n').filter(|i| start - i < 4000).map_or(&text[start..], |i| &text[i + 1..])
}

/// «مو و ریشش را می\u{200c}کند»: mikand (was tearing out) or mikanad (tears out). (Which «می\u{200c}کند» is not mikonad, does, is known by now.)
fn tear(ws: &[(String, bool, bool)], clear: &[(usize, bool, bool)], story: &dyn Fn() -> Option<bool>, taught: &dyn Fn(&str) -> bool, phrases: &mut [(String, f64)]) {
    let written: Vec<usize> = (0..ws.len()).filter(|i| with_mi(&ws[*i].0) == Some("کند")).collect();
    let mut said: Vec<(usize, usize)> = Vec::new();
    for (p, (ph, _)) in phrases.iter().enumerate() {
        said.extend(ph.split(' ').enumerate().filter(|(_, t)| ["mikonad", "mikanad", "mikand"].iter().any(|m| t.ends_with(m))).map(|(k, _)| (p, k)));
    }
    if written.len() != said.len() { return; }
    let torn: Vec<bool> = said.iter().map(|(p, k)| !phrases[*p].0.split(' ').nth(*k).unwrap_or("").ends_with("mikonad")).collect();
    for (n, (i, (p, k))) in written.iter().zip(&said).enumerate() {
        if !torn[n] || ws[*i].2 || taught(&ws[*i].0) { continue; }
        let near = clear.iter().filter(|c| c.1 == ws[*i].1 && !written.iter().zip(&torn).any(|(w, t)| *w == c.0 && *t)).min_by_key(|c| c.0.abs_diff(*i)).map(|c| c.2);
        let Some(past) = near.or_else(|| if ws[*i].1 { None } else { story() }) else { continue };
        let mut t: Vec<String> = phrases[*p].0.split(' ').map(str::to_string).collect();
        let stem = t[*k].trim_end_matches("mikanad").trim_end_matches("mikand").to_string();
        t[*k] = format!("{stem}{}", if past { "mikand" } else { "mikanad" });
        phrases[*p].0 = t.join(" ");
    }
}

/// What a word means where the rest of its sentence stands in another phrase: «جواب: چشم» is the eye, not «yes!», and with
/// «قیچی پولاد در دستش، مخمل می\u{200c}برید» velvet was cut
fn apart(sentence: &str, taught: &dyn Fn(&str) -> bool, phrases: &mut [(String, f64)]) {
    let text = sentence.trim();
    if text.starts_with("جواب:") && !taught("چشم") && let Some((ph, _)) = phrases.last_mut().filter(|p| p.0 == "CaSm") {
        *ph = "CeSm".into();
    }
    // «ببر مرا، خنجر بردار و ببر مرا»: cut me down
    if text.contains("خنجر بردار و ببر") && !taught("ببر") {
        for (ph, _) in phrases.iter_mut() {
            *ph = ph.split(' ').map(|w| if w == "bebar" { "bebor" } else { w }).collect::<Vec<_>>().join(" ");
        }
    }
    let blade = ["قیچی", "چاقو", "ساطور", "خنجر"].iter().filter_map(|b| text.find(b)).min();
    if let Some(cut) = text.find("می\u{200c}برید") && blade.is_some_and(|b| b < cut) && !text.contains("شما") && !taught("می\u{200c}برید") {
        for (ph, _) in phrases.iter_mut() {
            *ph = ph.split(' ').map(|w| if w == "mibarid" { "miborid" } else { w }).collect::<Vec<_>>().join(" ");
        }
    }
}

/// Puts the verbs written alike in the tense of the sentence, or of the story `before` and `after` it
pub fn settle(sentence: &str, before: &str, after: &str, taught: &dyn Fn(&str) -> bool, phrases: &mut [(String, f64)]) {
    // (whether `before` ends inside somebody's words; a new paragraph after a missing » starts afresh)
    let last = before.rsplit('\n').next().unwrap_or("");
    let said = last.rfind('«').is_some_and(|o| last.rfind('»').is_none_or(|c| c < o))
        || last.rfind([':', '»']).is_some_and(|k| last[k..].starts_with(':'))
        || last.trim_start().starts_with(['-', '–', '—', 'ـ']);
    let ws = words(sentence, said);
    apart(sentence, taught, phrases);
    if !ws.iter().any(|(w, _, _)| alike(w).is_some() || w.ends_with("کند") && with_mi(w) == Some("کند")) {
        return;
    }
    let clear = clear_verbs(&ws);
    // «هر ملتی علم به دست می\u{200c}آورد»: always so («هر روز» is a story's); «ای دختر!»: said to somebody
    let spoken_to = ws.iter().any(|w| w.0 == "ای");
    let always = ws.len() > 1 && ws[0].0 == "هر" && !["روز", "شب", "سال", "وقت", "بار", "دفعه", "ماه", "هفته", "صبح", "عصر", "چه", "چند", "گاه", "لحظه", "دو", "سه", "یک", "کدام"].iter().any(|t| ws[1].0.starts_with(t));
    // «این سر را خواهند برید. پاهایم می\u{200c}ماند»: what is to come goes on
    let coming = last.split_whitespace().rev().take(5).any(|w| matches!(core(w).as_str(), "خواهد" | "خواهم" | "خواهند" | "خواهیم"));
    // «اگر بخوابی کارها لنگ می\u{200c}ماند»: what then happens
    let then = ws.iter().position(|w| w.0 == "اگر").and_then(|k| (k + 1..ws.len().min(k + 6)).find(|i| crate::readings::may_do(&ws[*i].0)));
    let story = || -> Option<bool> {
        if always || coming { return Some(false); }
        if spoken_to { return None; }
        let (mut past, mut now) = (0, 0);
        for text in [before, after] {
            for (_, s, t) in clear_verbs(&words(text, false)) {
                if !s { if t { past += 1 } else { now += 1 } }
            }
        }
        if past >= 2 && past >= 2 * now { Some(true) } else if now >= 2 && now >= 2 * past { Some(false) } else { None }
    };
    tear(&ws, &clear, &story, taught, phrases);
    let mut at = (0, 0);
    for (i, (w, s, marked)) in ws.iter().enumerate() {
        let Some((present, past, mi)) = alike(w) else { continue };
        // its sound: the next one with either ending (also match cutting `borrad` to stay aligned)
        let found = (at.0..phrases.len()).find_map(|p| {
            phrases[p].0.split(' ').enumerate().skip(if p == at.0 { at.1 } else { 0 })
                .find(|(_, t)| {
                    let t = t.trim_end_matches('1');
                    (t.ends_with(present) || t.ends_with(past) || (present == "barad" && t.ends_with("borrad")))
                        && (t.contains("mi") == mi) && (mi || t.contains("na"))
                })
                .map(|(k, _)| (p, k))
        });
        let Some((p, k)) = found else { continue };
        at = (p, k + 1);
        if *marked || taught(w) { continue; }
        // «ناگفته نماند» (be it said), «از آن نام می‌برد» (the writer, now), «و اکنون … می‌برد»
        let prev = if i > 0 { ws[i - 1].0.as_str() } else { "" };
        if matches!(prev, "ناگفته" | "نام") || ws[..i].iter().any(|w| w.0 == "اکنون") { continue; }
        let near = clear.iter().filter(|c| c.1 == *s).min_by_key(|c| c.0.abs_diff(i)).map(|c| c.2);
        let wish = !mi && ws[..i].iter().rev().take(8).any(|(w, _, _)| WISH.contains(&w.as_str()));
        let near = if mi && then.is_some_and(|k| k < i) { Some(false) } else { near };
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
        settle(s, before, "", &|_| false, &mut p);
        p.remove(0).0
    }

    #[test]
    fn verbs_written_alike_follow_the_story() {
        let story = "ماهی به راه افتاد. آب همه‌جا را گرفته بود.";
        assert_eq!(read("ماهی از آب لذت می\u{200c}برد.", story, "mAhi ?az ?Ab lezzat mibarad"), "mAhi ?az ?Ab lezzat mibord");
        assert_eq!(read("ماهی از آب لذت می\u{200c}برد.", "", "mAhi ?az ?Ab lezzat mibarad"), "mAhi ?az ?Ab lezzat mibarad");
        assert_eq!(read("«حرف، حرف می\u{200c}آورد.»", story, "harf harf miAvarad"), "harf harf miAvarad");
        assert_eq!(read("او را می\u{200c}کشید و می\u{200c}خواباند.", "", "?u rA mikeSid va mixAbAnad"), "?u rA mikeSid va mixAbAnd");
        assert_eq!(read("یقه\u{200c}اش را می\u{200c}گرفت و ریشش را می\u{200c}کند.", "", "yaqeaS rA migereft va riSaS rA mikanad"), "yaqeaS rA migereft va riSaS rA mikand");
        assert_eq!(read("پوستش را می\u{200c}کند و دور می\u{200c}ریزد.", story, "pustaS rA mikand va dur mirizad"), "pustaS rA mikanad va dur mirizad");
        assert_eq!(read("هر ملتی علم و هنر به دست می\u{200c}آورد، ای دختر!", story, "har mellati ?elm va honar be dast miAvard"), "har mellati ?elm va honar be dast miAvarad");
        assert_eq!(read("نگاه می\u{200c}کند.", story, "negAh mikonad"), "negAh mikonad");
        assert_eq!(read("از زمین می\u{200c}مکید و بالا می\u{200c}آورد.", story, "?az zamin mimakid va bAlA miAvarad"), "?az zamin mimakid va bAlA miAvard");
        assert_eq!(read("به لرزه در میاورد.", story, "be larze dar miAvarad"), "be larze dar miAvard");
        assert_eq!(read("قربان نام جوانمرد بروم که دوستش را به یاد می\u{200c}آورد.", story, "qorbAne1 nAme1 javAnmard beravam ke dustaS rA be yAd miAvard"), "qorbAne1 nAme1 javAnmard beravam ke dustaS rA be yAd miAvarad");
        assert_eq!(read("تاب می\u{200c}خورد و فریاد می\u{200c}کشد", story, "tAb mixorad va faryAd mikeSad"), "tAb mixorad va faryAd mikeSad");
        assert_eq!(read("آنور رفت، به جایی برنخورد.", "", "?Anvar raft be jAyi barnaxorad"), "?Anvar raft be jAyi barnaxord");
        assert_eq!(read("گفت که غذا نخورد.", "", "goft ke qazA naxorad"), "goft ke qazA naxorad");
        assert_eq!(read("دختر گفت: به چه دردت می\u{200c}خورد؟", story, "doxtar goft be Ce dardat mixorad"), "doxtar goft be Ce dardat mixorad");
        assert_eq!(read("ناگفته نماند که رفتند.", "", "nAgofte namAnad ke raftand"), "nAgofte namAnad ke raftand");
        assert_eq!(read("او می\u{200c}داند و می\u{200c}تواند.", story, "?u midAnad va mitavAnad"), "?u midAnad va mitavAnad");
    }
}

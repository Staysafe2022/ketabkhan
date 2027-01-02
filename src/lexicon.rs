
use crate::consts::*;
use crate::difflib::{Op, SequenceMatcher};
use crate::g2p::OnnxG2P;
use crate::phon::{pronounce, pronounce_word, PHONEME_WORD};
use crate::pyre::*;
use crate::text::repair_default;
use crate::vocab::{latin_phonemes, source_is_dutch};
use std::collections::HashMap;
use std::sync::Mutex;

type R = Result<String, String>;

pub fn collapse_loops(ph: &str) -> String {
    let mut words: Vec<String> = split_ws(ph).iter().map(|s| s.to_string()).collect();
    for n in 1..5 {
        let mut i = 0;
        let mut out: Vec<String> = Vec::new();
        while i < words.len() {
            let unit: Vec<String> = words[i..(i + n).min(words.len())].to_vec();
            let mut k = 1;
            while unit.len() == n && (words.get(i + k * n..(i + (k + 1) * n).min(words.len())) == Some(unit.as_slice())) {
                k += 1;
            }
            if k >= 3 && unit.len() == n {
                out.extend(unit);
                i += k * n;
            } else {
                out.push(words[i].clone());
                i += 1;
            }
        }
        words = out;
    }
    words.join(" ")
}

pub fn skeleton(ph: &str) -> String {
    sub(r"[aeoiuAy?1;\-]", "", &ph.to_lowercase())
}

pub fn core(word: &str) -> String {
    sub(r"^[^\w]+|[^\w‌]+$", "", word).replace('\u{064b}', "")
}

pub fn consonants_ok(word: &str, ph: &str) -> bool {
    let mut want = String::new();
    for c in word.chars() {
        let m = match c {
            'ب' => 'b', 'پ' => 'p', 'ت' | 'ط' => 't', 'ث' | 'س' | 'ص' => 's', 'ج' => 'j', 'چ' => 'C', 'خ' => 'x', 'د' => 'd',
            'ذ' | 'ز' | 'ض' | 'ظ' => 'z', 'ر' => 'r', 'ژ' => ';', 'ش' => 'S', 'غ' | 'ق' => 'q', 'ف' => 'f', 'ک' | 'ك' => 'k',
            'گ' => 'g', 'ل' => 'l', 'م' => 'm', 'ن' | '\u{064B}' | '\u{064C}' | '\u{064D}' => 'n',
            'ا' | 'آ' | 'و' | 'ی' | 'ي' | 'ى' | 'ه' | 'ة' | 'ۀ' | 'ع' | 'ء' | 'أ' | 'إ' | 'ئ' | 'ؤ' | 'ح' | '\u{200c}' => continue,
            c if ('\u{064E}'..='\u{0655}').contains(&c) || c == '\u{0670}' => continue,
            _ => return true,
        };
        if !want.ends_with(m) { want.push(m); }
    }
    let ends_yeh = word.ends_with(['ی', 'ي']) && word.chars().rev().nth(1).is_some_and(|c| !"اآوی‌".contains(c) && c != '\u{200c}');
    if ends_yeh && word.chars().count() >= 3 {
        let r = ph.trim_end_matches(['1', '-']);
        let r = r.strip_suffix("ye").unwrap_or(r);
        if !r.ends_with(['i', 'y', 'A']) { return false; }
    }
    if word.ends_with('ا') && !want.is_empty() && ph.trim_end_matches('1').ends_with("an") && !want.ends_with('n') { want.push('n'); }
    let ph = ph.replace("gh", "q");
    let mut got = String::new();
    for c in ph.chars().filter(|c| "bptsjCxdzr;Sqfkglmn".contains(*c)) {
        if !got.ends_with(c) { got.push(c); }
    }
    want == got
}

pub fn no_ezafe_before_verb(ph: &str) -> String {
    const VERBS: &[&str] = &[
        // past tense
        "kard", "kardam", "kardi", "kardim", "kardid", "kardand",
        "Sod", "Sodam", "Sodi", "Sodim", "Sodid", "Sodand",
        "bud", "budam", "budi", "budim", "budid", "budand",
        "raft", "raftam", "rafti", "raftim", "raftid", "raftand",
        "dAd", "dAdam", "dAdi", "dAdim", "dAdid", "dAdand",
        "goft", "goftam", "gofti", "goftim", "goftid", "goftand",
        "dASt", "dAStam", "dASti", "dAStim", "dAStid", "dAStand",
        "?Amad", "?Amadam", "?Amadi", "?Amadim", "?Amadid", "?Amadand",
        "mord", "mordam", "mordi", "mordim", "mordid", "mordand",
        "gereft", "gereftam", "gerefti", "gereftim", "gereftid", "gereftand",
        "baxSid", "baxSidam", "baxSidand",
        // past continuous
        "mikard", "mikardam", "mikardand", "nemikard", "nemikardam", "nemikardand",
        "miSod", "miSodam", "miSodand", "nemiSod", "nemiSodam", "nemiSodand",
        "midAd", "midAdam", "midAdand", "nemidAd", "nemidAdam", "nemidAdand",
        "miraft", "miraftam", "miraftand", "nemiraft", "nemiraftam", "nemiraftand",
        "migoft", "migoftam", "migoftand", "nemigoft", "nemigoftam", "nemigoftand",
        "midASt", "midAStam", "midAStand", "nemidASt", "nemidAStam", "nemidAStand",
        // present & subjunctive
        "konad", "konam", "koni", "konim", "konid", "konand",
        "mikonad", "mikonam", "mikoni", "mikonim", "mikonid", "mikonand",
        "nemikonad", "nemikonam", "nemikoni", "nemikonim", "nemikonid", "nemikonand",
        "bokonad", "bokonam", "bokoni", "bokonim", "bokonid", "bokonand",
        "bikonad", "bikonam", "bikoni", "bikonim", "bikonid", "bikonand",
        "dahad", "daham", "dahi", "dahim", "dahid", "dahand",
        "dehad", "deham", "dehi", "dehim", "dehid", "dehand",
        "midahad", "midaham", "midahi", "midahim", "midahid", "midahand",
        "midehad", "mideham", "midehi", "midehim", "midehid", "midehand",
        "nemidahad", "nemidaham", "nemidahi", "nemidahim", "nemidahid", "nemidahand",
        "nemidehad", "nemideham", "nemidehi", "nemidehim", "nemidehid", "nemidehand",
        "bedahad", "bedaham", "bedahi", "bedahim", "bedahid", "bedahand",
        "bedehad", "bedeham", "bedehi", "bedehim", "bedehid", "bedehand",
        "Savad", "Savam", "Savi", "Savim", "Savid", "Savand",
        "miSavad", "miSavam", "miSavi", "miSavim", "miSavid", "miSavand",
        "nemiSavad", "nemiSavam", "nemiSavi", "nemiSavim", "nemiSavid", "nemiSavand",
        "beSavad", "beSavam", "boSavad",
        "bASad", "bASam", "bASi", "bASim", "bASid", "bASand",
        "nabASad", "nabASam", "nabASi", "nabASim", "nabASid", "nabASand",
        "baxSad", "baxSam", "baxSi", "baxSim", "baxSid", "baxSand",
        "mibaxSad", "mibaxSam", "mibaxSi", "mibaxSim", "mibaxSid", "mibaxSand",
        "nemibaxSad", "nemibaxSam", "nemibaxSi", "nemibaxSim", "nemibaxSid", "nemibaxSand",
        "bebaxSad", "bebaxSam",
        "girad", "giram", "giri", "girim", "girid", "girand",
        "migirad", "migiram", "migirand", "nemigirad", "nemigiram", "nemigirand", "begirad",
        "guyad", "guyam", "guyi", "guyim", "guyid", "guyand",
        "miguyad", "miguyam", "miguyand", "nemiguyad", "nemiguyam", "nemiguyand", "beguyad",
        "dArad", "dAram", "dAri", "dArim", "dArid", "dArand",
        "nadArad", "nadAram", "nadAri", "nadArim", "nadArid", "nadArand",
        "namAyad", "nemAyad", "minamAyad", "minemAyad", "neminamAyad", "neminemAyad",
        "gardad", "gardam", "gardand", "migardad", "migardand", "nemigardad", "nemigardand",
        "?ast", "hast", "nist", "hastand", "nistand", "hastam", "nistam"
    ];
    const NUMBERS: &[&str] = &["yek", "do", "se", "CahAr", "panj", "SeS", "haft", "haSt", "noh", "dah", "yAzdah", "davAzdah", "sizdah",
        "CahArdah", "pAnzdah", "SAnzdah", "hefdah", "hejdah", "nuzdah", "bist", "si", "Cehel", "panjAh", "haftAd", "haStAd", "navad"];
    // the verbs of the tales: «در زد», «دختر رسید», «عهد کرده‌ام», «طاووس نشسته روی درخت»
    const MORE: &[&str] = &["resid", "residam", "residi", "residim", "residid", "residand", "miresid", "naresid",
        "did", "didam", "didi", "didim", "didid", "didand", "midid", "nadid", "zad", "zadam", "zadi", "zadim", "zadid", "zadand", "mizad", "nazad",
        "nakard", "naraft", "nadAd", "nagoft", "nadASt", "naSod", "nabord", "nagofte", "naSode", "neSaste", "Sode", "karde", "zade"];
    let perfect = |v: &str| {
        ["karde", "gerefte", "zade", "dide", "Sode", "gofte", "rafte", "dAde", "neSaste", "?Avarde", "xorde", "resid"].iter().any(|s| {
            let v = v.strip_prefix("na").filter(|r| r.starts_with(s)).unwrap_or(v);
            v.strip_prefix(s).is_some_and(|e| ["am", "i", "yi", "ei", "im", "id", "and", "ast", "?am", "?i", "?and", "eam", "ei", "eand"].contains(&e))
        })
    };
    const KEEP_EZ_NEXT: &[&str] = &[
        "farvardin", "ordibeheSt", "?ordibeheSt", "xordAd", "tir", "mordAd", "Sahrivar", "mehr", "?AbAn", "AbAn", "?Azar", "Azar", "dey", "bahman", "?esfand", "esfand",
        "moharram", "safar", "ramazAn", "SavvAl", "rajab", "Sa?bAn",
        "sobh", "zohr", "ba?dazzohr", "?asr", "qorub", "Sab", "bAmdAd", "nimeSab",
    ];
    const KEEP_EZ_PREV: &[&str] = &[
        "sA?ate", "safheye", "fasle", "kelAse", "darse", "nomreye", "SomAreye", "mAddeye", "?asle", "bande", "pelAke", "baxSe", "jelde",
    ];
    let mut w: Vec<String> = split_ws(ph).iter().map(|s| s.to_string()).collect();
    for i in 0..w.len().saturating_sub(1) {
        // «نقطه‌ی دید», «زاویه‌ی دید»: the word «دید», sight
        // («به جای دید و بازدید»: visits)
        let noun_did = ["noqte", "zAviye", "tarze", "dide", "jAye"].iter().any(|n| w[i].starts_with(n))
            || w.get(i + 2).is_some_and(|x| ["?o", "va", "o"].contains(&x.as_str())) && w.get(i + 3).is_some_and(|x| x.starts_with("bAzdid"));
        let verb = |v: &str| MORE.contains(&v) && !(v == "did" && noun_did) || perfect(v);
        let next_w = w[i + 1].trim_end_matches('1');
        let keep_num_ez = KEEP_EZ_NEXT.contains(&next_w) || (i > 0 && KEEP_EZ_PREV.contains(&w[i - 1].trim_end_matches('1')));
        let number = !keep_num_ez && NUMBERS.contains(&w[i].trim_end_matches("e1")) && !NUMBERS.contains(&w[i + 1].as_str()) && w[i + 1] != "?o";
        if (VERBS.contains(&next_w) || verb(next_w) || number) && w[i].ends_with("e1") && (w[i].chars().count() > 3 || number) {
            let base = &w[i][..w[i].len() - 2];
            let base = if base.ends_with('y') && base[..base.len() - 1].ends_with(['A', 'u', 'o', 'i', 'e']) { &base[..base.len() - 1] } else { base };
            w[i] = base.to_string();
        }
    }
    w.join(" ")
}

/// The G2P sometimes spells ش, ژ and خ as "sh", "zh" and "kh". Each becomes one sound unless its own
/// word is spelled with s+h, z+h or k+h («بحث‌ها», «نزهت», «اشک‌ها»), word by word, so one such word
/// doesn't leave the rest of the sentence with "sh" («بشه» as be-s-he). («که» and «تکه» have no "kh".)
fn digraphs(text: &str, ph: &str) -> String {
    const PAIRS: [(&str, &str, &str); 3] = [("sh", "S", "[سثص]\u{200c}?[هح]"), ("zh", ";", "[زذضظ]\u{200c}?[هح]"), ("kh", "x", "ک\u{200c}?ه\u{200c}?[ء-ی]")];
    if !PAIRS.iter().any(|(d, _, _)| ph.contains(d)) {
        return ph.to_string();
    }
    let ws: Vec<String> = split_ws(text).into_iter().filter(|w| search(&format!("[{FA_LETTER}]"), w)).map(|s| s.to_string()).collect();
    let mut pw: Vec<String> = split_ws(ph).iter().map(|s| s.to_string()).collect();
    let mut word_of: Vec<Option<usize>> = vec![None; pw.len()];
    for (i, j) in align_words(&ws, &pw) {
        word_of[j] = Some(i);
    }
    for (j, w) in pw.iter_mut().enumerate() {
        for (d, one, spelled) in PAIRS {
            if !w.contains(d) {
                continue;
            }
            // an unaligned word falls back to the whole sentence's spelling
            let keep = match word_of[j] {
                Some(i) => search(spelled, &ws[i]),
                None => search(spelled, text),
            };
            if !keep {
                *w = w.replace(d, one);
            }
        }
    }
    pw.join(" ")
}

pub fn align_words(words: &[String], phw: &[String]) -> Vec<(usize, usize)> {
    // (as many sounds as words: one each. But not when there is a figure, which is no word here and has a sound, and two words that
    // are said as one: «۴- روباه و گرگ … آشتی ناپذیرند» gave every word the sound of the one before it)
    let shifted = || {
        let fits = |i: usize, j: usize| {
            let (w, p) = (skeleton(&pronounce_word(&words[i])), skeleton(&phw[j]));
            crate::difflib::ratio_str(&w, &p, true) >= 0.6
        };
        let n = words.len();
        n >= 3 && !fits(0, 0) && fits(0, 1) && !(fits(1, 1) && fits(2, 2))
    };
    if words.len() == phw.len() && !shifted() {
        return (0..words.len()).map(|i| (i, i)).collect();
    }
    let a: Vec<String> = words.iter().map(|w| skeleton(&pronounce_word(&sub(r"[^\w‌]", "", w)))).collect();
    let b: Vec<String> = phw.iter().map(|p| skeleton(p)).collect();
    let mut out: Vec<(usize, usize)> = Vec::new();
    let set = |i: usize, j: usize, out: &mut Vec<(usize, usize)>| match out.iter_mut().find(|x| x.0 == i) {
        Some(x) => x.1 = j,
        None => out.push((i, j)),
    };
    for (op, i1, i2, j1, j2) in SequenceMatcher::new(&a, &b, false).get_opcodes() {
        match op {
            Op::Equal => {
                for k in 0..i2 - i1 {
                    set(i1 + k, j1 + k, &mut out);
                }
            }
            Op::Replace => {
                for k in 0..(i2 - i1).min(j2 - j1) {
                    let alike = crate::difflib::ratio_str(&a[i1 + k], &b[j1 + k], true);
                    // («ده» "d" vs "dh", «نه» "n" vs "nh": ratio is 2/3 = 0.667 < 0.7 because pronounce_word treats final ه as silent -e)
                    let heh_pair = a[i1 + k].len() == 1
                        && b[j1 + k].len() == 2
                        && b[j1 + k].starts_with(&a[i1 + k])
                        && b[j1 + k].ends_with('h')
                        && core(&words[i1 + k]).ends_with('ه');
                    // («سرما زده» said as one, "sarmAzade": it is not the sound of «سرما» alone)
                    let both = i2 - i1 > j2 - j1 && a.get(i1 + k + 1).is_some_and(|n| crate::difflib::ratio_str(&format!("{}{n}", a[i1 + k]), &b[j1 + k], true) > alike);
                    if (alike >= 0.7 || heh_pair) && !both {
                        set(i1 + k, j1 + k, &mut out);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn lookup<'a>(m: &'a [(&str, &str)], k: &str) -> Option<&'a str> {
    m.iter().find(|(a, _)| *a == k).map(|(_, v)| *v)
}

const GENERAL_LEXICON: &[(&str, &str)] = &[
    // the letters' names of two sounds, as `speech_clean` writes a letter that stands alone
    ("بِه", "be"), ("پِه", "pe"), ("تِه", "te"), ("ثِه", "se"), ("چِه", "Ce"), ("حِه", "he"), ("خِه", "xe"), ("رِه", "re"), ("زِه", "ze"),
    ("ژِه", ";e"), ("فِه", "fe"), ("هِه", "he"), ("یِه", "ye"), ("طا", "tA"), ("ظا", "zA"), ("الف", "?alef"),

    // Common word pronounced as a consonant cluster in Persian, not "saghaf".
    ("سقف", "saqf"),
    ("سقفِ", "saqfe"),
    ("مسلح", "mosallah"),
    ("مسلحِ", "mosallahe"),
    ("طرفدار", "tarafdAr"),
    ("طرفدارِ", "tarafdAre"),
    ("طرف‌دار", "tarafdAr"),
    ("طرف‌دارِ", "tarafdAre"),
    ("طرفداری", "tarafdAri"),
    ("طرف‌داری", "tarafdAri"),
    ("طرفداران", "tarafdArAn"),
    ("طرف‌داران", "tarafdArAn"),
    ("کنشمندی", "koneSmandi"),
    ("کنشمندیِ", "koneSmandiye"),
    ("ژ سه", ";e se"),
    ("ژسه", ";e se"),
    ("سیدی", "seyedi"),
    ("نیام", "niyAm"),
    // The Persian pronoun وی is pronounced vey, not vi.
    ("وی", "vey"),
    ("ویِ", "veye"),
    ("مشتی", "maSti"),
    ("بده‌بستان", "bedehbestAn"),
    ("بدهبستان", "bedehbestAn"),
    ("بده‌بستان‌ها", "bedehbestAnhA"),
    ("بدهبستانها", "bedehbestAnhA"),
    ("مشیت", "maSiyat"),
    ("مشیتِ", "maSiyate"),
    ("معاش", "ma?AS"),
    ("معاشِ", "ma?ASe"),
    ("خلق", "xalq"),
    ("خلق‌ها", "xalqhA"),
    ("خلقها", "xalqhA"),
    ("اجتماعی", "?ejtemA?i"),
    ("اجتماعیِ", "?ejtemA?iye"),
    ("روند", "ravand"),
    ("تأمل", "ta?ammol"),
    ("تأملی", "ta?ammoli"),
    ("نوار کاست", "navAre kAset"),
    ("نوارِ کاست", "navAre kAset"),
    ("شفق", "Safaq"),
    ("برش", "boreS"),

    ("فرداست", "fardAst"),
    ("پیش‌رو", "piSru"),
    // پیشرو is "progressive" (نیروهای پیشرو); پیش‌رو keeps "ahead"
    ("پیشرو", "piSro"),
    ("صحه", "sehhe"),
    ("لطایف‌الحیلی", "latAyefolhiyali"),
    ("ارمغان", "?armaqAn"),
    ("متاعی", "matA?i"),
    ("عرضه‌ای", "?arze?i"),
    ("فرضاً", "farzan"),
    ("ابژه‌ی", "?ob;eye"),
    ("ابژه", "?ob;e"),
    ("بینش", "bineS"),
    ("آتی", "?Ati"),
    ("مانوس", "ma?nus"),
    ("رویکردهای", "ruykardhAye"),
    ("حول", "havl"),
    ("موحشی", "muheSi"),
    ("اینده", "?Ayande"),
    ("آینده", "?Ayande"),
    ("کودک‌ازاری", "kudak?AzAri"),
    ("کودک‌آزاری", "kudak?AzAri"),
    ("سلسه‌مراتب", "selselemarAteb"),
    ("سلسله‌مراتب", "selselemarAteb"),
    ("سلسله‌مراتبِ", "selselemarAtebe"),
    ("خانه‌های", "xAnehAye"),
    ("مراقبتی", "morAqebati"),
    ("مبتنی", "mobtani"),
    ("آبزرور", "?Abzerver"),
    ("نشریه‌ی", "naSriyeye"),
    ("جیمی", "jimi"),
    ("سوایل", "sevil"),
    ("شنیع", "Sani?"),
    ("افشای", "?efSAye"),
    ("وست‌مینستر", "vestminster"),
    ("وست مینستر", "vestminster"),
    ("دهشتناک", "dahSatnAk"),
    ("صاحب‌منصبان", "sAhebmansebAn"),
    ("مالیات", "mAliyAt"),
    ("سرانه", "sarAne"),
    ("قضایی", "qazAyi"),
    ("باتلر-اسلاس", "bAtler ?eslAs"),
    ("رُلف", "rolf"),
    ("رلف", "rolf"),
    ("شریرانه‌ای", "SarirAne?i"),
    ("شریرانه", "SarirAne"),
    ("ملتهب", "moltaheb"),
    ("اسلاوی", "?eslAvi"),
    ("ژیژک", ";i;ek"),
    ("نوع", "nov?"),
    ("نادری", "nAderi"),
    ("میل", "meyl"),
    ("معینی", "mo?ayyani"),
    ("مداراطلب", "modArAtalab"),
    ("میلی", "meyli"),
    ("لیبیدوایی", "libiduvAyi"),
    ("موهن", "muhen"),
    ("موجهی", "movajjahi"),
    ("موجه", "movajjah"),
    ("زن‌ستیزتر", "zansetiztar"),
    ("طلیعه‌ی", "tali?eye"),
    ("طلیعه", "tali?e"),
    ("شق", "Saqq"),
    ("کیستی", "kisti"),
    ("بی‌ام‌ای", "bi ?em ?Ay"),
    ("بی‌ام ای", "bi ?em ?Ay"),
    ("آمارش", "?AmAraS"),
    ("اوان", "?avAn"),
    ("سهواً", "sahvan"),
    ("بوالهوس", "bolhavas"),
    ("جرم", "jorm"),
    ("شفیلد", "Sefild"),
    ("سوءاستفاده‌ی", "su?estefAdeye"),
    ("اغنیا", "?aqniyA"),
    ("قوادهای", "qavvAdhAye"),
    ("قواد", "qavvAd"),
    ("تن‌هایی", "tanhAyi"),
    ("سرشتی", "sereSti"),
    ("زنانه", "zanAne"),
    ("عرضه‌ی", "?arzeye"),
    ("عرضه", "?arze"),
    ("برمه", "berme"),
    ("بوردیو", "burdiyo"),
    ("کژکاری‌های", "ka;kArihAye"),
    ("کژکاری", "ka;kAri"),
    ("کذب", "kezb"),
    ("نشویند", "naSuyand"),
    ("نسیان", "nesyAn"),
    ("شن", "Sen"),
    ("جستجو", "jostoju"),
    ("رعب‌انگیزی", "ro?bangizi"),
    ("محرز", "mohraz"),
    ("امتزاجی", "?emtezAji"),
    ("سرخط", "sarxat"),
    ("حمیرا", "homeyrA"),
    ("مشیرزاده", "moSirzAde"),
    ("ماتریالیسم", "mAtriyAlism"),
    ("ماتریالیسمِ", "mAtriyAlisme"),
    ("تاریخیِ", "tArixiye"),
    ("فمینیستی", "feministi"),
    ("فمینیسم", "feminism"),
    ("مشخصاًفمینیستی", "moSaxxasan feministi"),
    ("پیکریافته", "peykaryAfte"),
    ("پیکر‌یافته", "peykaryAfte"),
    ("پایه‌ای", "pAye?i"),
    ("پایهای", "pAye?i"),
    ("پایه", "pAye"),
    ("پایه‌ی", "pAyeye"),
    ("متانظریه‌ای", "metAnazariye?i"),
    ("متانظریهای", "metAnazariyehAye"),
    ("متانظریه‌های", "metAnazariyehAye"),
    ("متانظریه‌ها", "metAnazariyehA"),
    ("متانظری", "metAnazari"),
    ("متانظریه", "metAnazariye"),
    ("دعوی", "da?vA"),
    ("دعویِ", "da?vAye"),
    ("تلویحاً", "talvihan"),
    ("تلویحا", "talvihan"),
    ("مشخصاً", "moSaxxasan"),
    ("مشخصا", "moSaxxasan"),
    ("متعهدانه", "mota?ahhedAne"),
    ("متعهدانه‌ی", "mota?ahhedAneye"),
    ("متعهدانهی", "mota?ahhedAneye"),
    ("ذی‌نفعانه", "zinaf?Ane"),
    ("ذینفعانه", "zinaf?Ane"),
    ("ذی‌نفع", "zinaf?"),
    ("ذینفع", "zinaf?"),
    ("حسن نیت", "hosne niyyat"),
    ("حسن‌نیت", "hosne niyyat"),
    ("بشر دوستی", "baSardusti"),
    ("بشردوستی", "baSardusti"),
    ("کژدیسه", "ka;dise"),
    ("کژدیسی", "ka;disi"),
    ("حسانی", "hessAni"),
    ("حسانیِ", "hessAniye"),
    ("تعین", "ta?ayyon"),
    ("تعیّن", "ta?ayyon"),
    ("تعی", "ta?ayyon"),
    ("صرف", "serf"),
    ("صرفِ", "serfe"),
    ("سلطه", "solte"),
    ("سلطه‌ی", "solteye"),
    ("بسط", "bast"),
    ("بسطِ", "baste"),
    ("وضع", "vaz?"),
    ("وضعِ", "vaz?e"),
    ("موضعی", "moze?i"),
    ("موضعیِ", "moze?iye"),
    ("رویکرد", "ruykard"),
    ("رویکردِ", "ruykarde"),
    ("رویکردی", "ruykardi"),
    ("سرشت", "sereSt"),
    ("سرشتِ", "sereSte"),
    ("دیدگاه", "didgAh"),
    ("دیدگاهِ", "didgAhe"),
    ("نگرش", "negareS"),
    ("نگرشِ", "negareSe"),
    ("طبقه", "tabaqe"),
    ("طبقه‌ی", "tabaqeye"),
    ("طبقهی", "tabaqeye"),
    ("طبقات", "tabaqAt"),
    ("مالکان", "mAlekAn"),
    ("مالکانِ", "mAlekAne"),
    ("مالک", "mAlek"),
    ("مالکِ", "mAleke"),
    ("کالا", "kAlA"),
    ("کالاها", "kAlAhA"),
    ("کالاهای", "kAlAhAye"),
    ("انسانی", "?ensAni"),
    ("انسانیِ", "?ensAniye"),
    ("بسطوشرح", "bastoSarh"),
    ("بسط‌وشرح", "bastoSarh"),
    ("اخذکردن", "?axzkardan"),
    ("اخذ", "?axz"),
    ("اخذِ", "?axze"),
    ("توانا کند", "tavAnA konad"),
    ("بسط دهم", "bast daham"),
    ("حکم", "hokm"),
    ("حکمِ", "hokme"),
    ("نماگرفت", "nemAgereft"),
    ("نمایه", "nemAye"),
    ("نماهنگ", "nemAhang"),
    ("نماپاد", "nemApAd"),
    ("فرانما", "farAnemA"),
    ("گپ", "gap"),
    ("رایانک", "rAyAnak"),
    ("تارنگاشت", "tArnegASt"),
    ("تصدانه", "tasdAne"),
    ("چندرسانهای", "Candresane?i"),
    ("چندرسانه‌ای", "Candresane?i"),
    ("پیام چندرسانه‌ای", "payAme Candresane?i"),
    ("پیام چندرسانهای", "payAme Candresane?i"),
    ("نمایه‌ها", "nemAyehA"),
    ("نمایهها", "nemAyehA"),
    ("نماگرفت‌ها", "nemAgerefthA"),
    ("نماگرفتها", "nemAgerefthA"),
    ("گوگل", "gugel"),
    ("اینستاگرام", "?instAgerAm"),
    ("کامنت", "kAment"),
    ("فالوور", "fAlover"),
    ("هشتگ", "haStag"),
    ("اندروید", "?andoroyd"),
    ("اکانت", "?akAnt"),
    ("پسورد", "pasvord"),
    ("یوزرنیم", "yuzernim"),
    ("هکر", "haker"),
    ("وی پی ان", "vipiyen"),
    ("ویپیان", "vipiyen"),
    ("وی‌پی‌ان", "vipiyen"),
    ("بلوتوث", "bolutus"),
    ("بارکد", "bArkod"),
    ("کیوآرکد", "kiyuArkod"),
    ("اکسل", "?eksel"),
    ("نوتیفیکیشن", "notifikeySen"),
    ("تارنگار", "tArnegAr"),
    ("بارگذاری", "bArgozAri"),
    ("صفحهکلید", "safheklid"),
    ("صفحه‌کلید", "safheklid"),
    ("صفحه کلید", "safheklid"),
    ("رایانش", "rAyAneS"),
    ("رایانش ابری", "rAyAneSe ?abri"),
    ("بروم", "beravam"),
    ("کشتی", "keSti"), ("کشتی‌ها", "keStihA"), ("کشتی گرفتن", "koSti gereftan"), ("کشتی گرفت", "koSti gereft"),
    ("کشتی گرفتند", "koSti gereftand"), ("کشتی می‌گیرند", "koSti migirand"), ("کشتی می‌گرفتند", "koSti migereftand"),
    ("کشتی آزاد", "koSti ?AzAd"), ("کشتی فرنگی", "koSti farangi"),
    ("نکند", "nakonad"), ("نکنی", "nakoni"), ("نکنم", "nakonam"), ("نکنند", "nakonand"), ("بکنید", "bekonid"), ("بکنم", "bekonam"),
    ("بکنی", "bekoni"), ("بکند", "bekonad"), ("بکنیم", "bekonim"), ("بکنند", "bekonand"),
    ("چهارشنبه‌سوری", "CahArSanbesuri"), ("چهارشنبه سوری", "CahArSanbesuri"),
    ("نشوید", "naSavid"), ("جلد", "jeld"), ("کبد", "kabed"), ("مایل", "mAyel"), ("پنل", "panel"), ("پانل", "pAnel"),
    ("فقه", "feqh"), ("جور", "jur"), ("جزو", "jozv"), ("مجتمع", "mojtama?"), ("السلام", "?assalAm"), ("بده", "bede"), ("نیا", "nayA"),
    ("شرب", "Sorb"), ("نوسان", "navasAn"), ("مشرق", "maSreq"), ("غدد", "qodad"), ("وزرا", "vozarA"), ("وزرای", "vozarAye"),
    ("روسای", "ro?asAye"), ("رؤسای", "ro?asAye"), ("روسا", "ro?asA"), ("رؤسا", "ro?asA"), ("مصدق", "mosaddeq"), ("مهدوی", "mahdavi"),
    ("روبه‌رو", "ruberu"), ("روبرو", "ruberu"), ("روبه رو", "ruberu"), ("جست‌وجو", "jostoju"), ("جستجو", "jostoju"), ("جست و جو", "jostoju"),
    ("گفت‌وگو", "goftogu"), ("گفتگو", "goftogu"), ("گفت و گو", "goftogu"), ("ارایه", "?erA?e"), ("ارائه", "?erA?e"), ("هیات", "hey?at"),
    ("هیأت", "hey?at"), ("هیئت", "hey?at"), ("گاها", "gAhan"), ("گاهاً", "gAhan"), ("ناچارا", "nACAran"), ("ناچاراً", "nACAran"),
    ("ایرانسل", "?irAnsel"),
    ("ارگ", "?arg"), ("مشترکان", "moStarekAn"), ("سرب", "sorb"), ("لکن", "lAken"), ("گریم", "gerim"), ("راهور", "rAhvar"), ("فورا", "foran"),
    ("فوراً", "foran"), ("یائسگی", "yA?esegi"), ("متد", "metod"), ("هفدهم", "hefdahom"), ("مجرای", "majrAye"), ("شنود", "Senud"),
    ("نبوت", "nobovvat"), ("نصاب", "nesAb"), ("شعاع", "So?A?"), ("مبدأ", "mabda?"), ("مبدا", "mabda?"), ("پرشین", "parSin"),
    ("مولف", "mo?allef"), ("مؤلف", "mo?allef"), ("بسم", "besm"), ("هیدروژن", "hidro;en"), ("مستر", "mester"), ("یوونتوس", "yuventus"),
    ("بطن", "batn"), ("صحیحی", "sahihi"), ("اهلبیت", "?ahlebeyt"), ("اهل‌بیت", "?ahlebeyt"), ("سیدالشهدا", "seyyedoSSohadA"),
    ("ارس", "?aras"), ("فول", "ful"), ("محول", "mohavval"), ("حکام", "hokkAm"),
    ("اسپم", "?espam"), ("بیع", "bey?"), ("ضایعه", "zAye?e"), ("گود", "god"), ("خلیج‌فارس", "xalije fArs"), ("خلیجفارس", "xalije fArs"),
    ("خلیج فارس", "xalije fArs"), ("سهیل", "sohayl"), ("طیبه", "tayyebe"), ("نامجو", "nAmju"), ("معراج", "me?rAj"),
    ("عبدالعزیز", "?abdol?aziz"), ("کوانتومی", "kuAntomi"), ("زیپ", "zip"), ("مسطح", "mosattah"), ("شمش", "SemS"), ("پُر", "por"),
    ("احد", "?ahad"), ("تاسوعا", "tAsu?A"), ("السّلام", "?assalAm"), ("سپه", "sepah"), ("گجت", "gajet"), ("چشمم", "CeSmam"),
    ("موید", "mo?ayyed"), ("مؤید", "mo?ayyed"), ("سه‌گانه", "segAne"), ("سهگانه", "segAne"), ("رؤیت", "ro?yat"), ("رویت", "ro?yat"),
    ("ولوو", "volvo"), ("راکد", "rAked"), ("متعاقبا", "mote?Aqeban"), ("متعاقباً", "mote?Aqeban"), ("معاند", "mo?Aned"),
    ("کرملین", "kremlin"),
    ("بایت", "bAyt"), ("کمیل", "komeyl"), ("بهسوی", "besuye"), ("به‌سوی", "besuye"), ("مبرم", "mobram"), ("هلال‌احمر", "helAle ?ahmar"),
    ("هلالاحمر", "helAle ?ahmar"), ("هلال احمر", "helAle ?ahmar"), ("هفدهمین", "hefdahomin"), ("ستار", "sattAr"), ("ستارخان", "sattArxAn"),
    ("لود", "lod"), ("ماکرون", "mAkron"), ("ملقب", "molaqqab"), ("تأویل", "ta?vil"), ("مصلای", "mosallAye"),
    ("مصلی", "mosallA"), ("مرودشت", "marvdaSt"), ("شهرری", "Sahre rey"), ("شهر ری", "Sahre rey"), ("والامقام", "vAlAmaqAm"),
    ("دیون", "doyun"), ("هامبورگ", "hAmburg"), ("زیمنس", "zimens"), ("وبر", "veber"), ("لیبل", "leybel"), ("تیمم", "tayammom"),
    ("ازن", "?ozon"), ("بهموقع", "bemoqe?"), ("به‌موقع", "bemoqe?"), ("عبارتاند", "?ebAratand"), ("عبارت‌اند", "?ebAratand"),
    ("مردد", "moraddad"), ("سهیلی", "sohayli"), ("سهیلا", "soheylA"), ("امثالهم", "?amsAlohom"), ("نهجالبلاغه", "nahjolbalAqe"),
    ("نهج‌البلاغه", "nahjolbalAqe"), ("اینشتین", "?inSteyn"),
    ("مبداء", "mabda?"), ("میلر", "miler"), ("مشاع", "moSA?"), ("تیمملی", "time melli"), ("پلیر", "pleyer"), ("مفتح", "mofatteh"),
    ("مفسد", "mofsed"), ("لوپز", "lopez"), ("کوانتوم", "kuAntom"), ("بیوقفه", "bivaqfe"), ("بی‌وقفه", "bivaqfe"), ("مجد", "majd"),
    ("المنت", "?elemAnt"), ("برگزیت", "bregzit"), ("هاوکینگ", "hAking"), ("میایستد", "mi?istad"), ("می‌ایستد", "mi?istad"),
    ("کارن", "kAren"), ("کمنظیر", "kamnazir"), ("کم‌نظیر", "kamnazir"), ("فوتون", "foton"), ("مشرک", "moSrek"),
    ("پرشیا", "parSiyA"),
    ("اخص", "?axass"), ("درایران", "dar ?irAn"), ("بهسمت", "besamte"), ("به‌سمت", "besamte"), ("دبلیو", "dabelyu"), ("پتنت", "patent"),
    ("دایرکت", "dAyrekt"), ("نساء", "nesA?"), ("سیدالشهداء", "seyyedoSSohadA"), ("کلود", "klod"), ("فولادوند", "fulAdvand"),
    ("شیوخ", "Soyux"), ("منصه", "manasse"), ("هاتف", "hAtef"),
    ("تأسی", "ta?assi"), ("دجال", "dajjAl"), ("فرقان", "forqAn"), ("حبیبالله", "habibollAh"), ("حبیب‌الله", "habibollAh"),
    ("ملانین", "melAnin"), ("قصهگویی", "qesseguyi"), ("قصه‌گویی", "qesseguyi"), ("ندبه", "nodbe"), ("مجرا", "majrA"),
    ("محرمات", "moharramAt"), ("مصراع", "mesrA?"), ("گلر", "goler"), ("عبدالعلی", "?abdol?ali"), ("شمر", "Semr"),
    ("متدولوژی", "metodolo;i"), ("تراورتن", "trAverten"), ("پرنسس", "prenses"), ("عالیرتبه", "?Alirotbe"), ("عالی‌رتبه", "?Alirotbe"), ("افکت", "?efekt"), ("گیتار", "gitAr"), ("عفو", "?afv"), ("اینست", "?inast"), ("والمسلمین", "valmoslemin"),
    ("یک و نیم", "yeko nim"),
    ("دو و نیم", "do?o nim"),
    ("سه و نیم", "se?o nim"),
    ("چهار و نیم", "CahAro nim"),
    ("پنج و نیم", "panjo nim"),
    ("شش و نیم", "SeSo nim"),
    ("هفت و نیم", "hafto nim"),
    ("هشت و نیم", "haSto nim"),
    ("نه و نیم", "noho nim"),
    ("ده و نیم", "daho nim"),
    ("یازده و نیم", "yAzdaho nim"),
    ("دوازده و نیم", "davAzdaho nim"),
    ("کلاه بردار", "kolAhbardAr"),
    ("پی آمد", "peyAmad"),
    ("پی آمدها", "peyAmadhA"),
    ("پی آمدهای", "peyAmadhAye"),
    ("آن لاین", "?AnlAyn"),
    ("پر قو", "pare qu"),
    ("ضرب مثل", "zarbe masal"),
    ("کش و قوس", "keS ?o qos"),
    ("جهان بینی", "jahAnbini"),
    ("شی", "Sey"),
    ("از کل", "?az koll"),
    ("بخشی از کل", "baxSi ?az koll"),
    ("اشکال جدید", "?aSkAle jadid"),
    ("اشکال جدیدی", "?aSkAle jadidi"),
    ("اشکال خارجی", "?aSkAle xAreji"),
    ("اشکال مختلف", "?aSkAle moxtalef"),
    ("اشکال دیگر", "?aSkAle digar"),
    ("اشکال گوناگون", "?aSkAle gunAgun"),
    ("اشکال گوناگونی", "?aSkAle gunAguni"),
    ("اشکال متفاوت", "?aSkAle motafAvet"),
    ("اشکال متفاوتی", "?aSkAle motafAveti"),
    ("اشکال متنوع", "?aSkAle motanavve?"),
    ("اشکال تازه", "?aSkAle tAze"),
    ("اشکال تازه‌ای", "?aSkAle tAze?i"),
    ("اشکال نوین", "?aSkAle novin"),
    ("اشکال سنتی", "?aSkAle sonnati"),
    ("اشکال اولیه", "?aSkAle ?avvaliyye"),
    ("اشکال پیشین", "?aSkAle piSin"),
    ("اشکال سیاسی", "?aSkAle siyAsi"),
    ("اشکال اجتماعی", "?aSkAle ?ejtemA?i"),
    ("اشکال اقتصادی", "?aSkAle ?eqtesAdi"),
    ("اشکال مبارزه", "?aSkAle mobAreze"),
    ("اشکال اعتراض", "?aSkAle ?e?terAz"),
    ("اشکال اعتراضی", "?aSkAle ?e?terAzi"),
    ("اشکال تولید", "?aSkAle tolid"),
    ("اشکال خشونت", "?aSkAle xoSunat"),
    ("اشکال قدرت", "?aSkAle qodrat"),
    ("اشکال بیان", "?aSkAle bayAn"),
    ("اشکال سازمان‌دهی", "?aSkAle sAzmAndehi"),
    ("اشکال سازماندهی", "?aSkAle sAzmAndehi"),
    ("اشکال خاصی", "?aSkAle xAssi"),
    ("اشکال خاص", "?aSkAle xAss"),
    ("انواع و اشکال", "?anvA? ?o ?aSkAl"),
    ("انواع و اشکالِ", "?anvA? ?o ?aSkAle"),
    ("این اشکال", "?in ?aSkAl"),
    ("همه‌ی اشکال", "hameye ?aSkAle"),
    ("همه اشکال", "hameye ?aSkAle"),
    ("اشکالی ندارد", "?eSkAli nadArad"),
    ("اشکال ندارد", "?eSkAl nadArad"),
    ("اشکالی نیست", "?eSkAli nist"),
    ("بی‌اشکال", "bi?eSkAl"),
    ("بیاشکال", "bi?eSkAl"),
    ("اشکالات", "?eSkAlAt"),
    ("اشکالاتی", "?eSkAlAti"),
    ("سپتامبر", "septAmbr"),
    ("اکتبر", "?oktobr"),
    ("نوامبر", "novAmbr"),
    ("دسامبر", "desAmbr"),
    ("تحت تاثیر", "tahte ta?sir"),
    ("تحت تأثیر", "tahte ta?sir"),
    ("هفته نامه", "haftenAme"),
    ("ویژه نامه", "vi;enAme"),
    ("گام جلوتر", "gAm jelotar"),
    ("دار و دسته", "dAr ?o daste"),
    ("هرج و مرج", "harj ?o marj"),
    ("با فرض اینکه", "bA farze ?inke"),
    ("فرض اینکه", "farze ?inke"),
    ("گو اینکه", "gu ?inke"),
    ("مبتنی بر", "mobtani bar"),
    ("مبتنی‌بر", "mobtani bar"),
    ("مبتنی", "mobtani"),
    ("چاره را", "CAre rA"),
    ("مورد ترحّم", "morede tarahhom"),
    ("مورد ترحم", "morede tarahhom"),
    ("مرد یا زن", "mard yA zan"),
    ("زن یا مرد", "zan yA mard"),
    ("اتنیک", "?etnik"),
    ("اتنیکی", "?etniki"),
    ("مترسکی", "matarsaki"),
    ("مترسک‌ها", "matarsakhA"),
    ("مترسکها", "matarsakhA"),
    ("رأی", "ra?y"),
    ("رای", "ra?y"),
    ("رأی دادن", "ra?y dAdan"),
    ("رای دادن", "ra?y dAdan"),
    ("رأی‌دادن", "ra?y dAdan"),
    ("رای‌دادن", "ra?y dAdan"),
    ("رأی‌گیری", "ra?ygiri"),
    ("رای‌گیری", "ra?ygiri"),
    ("رای گیری", "ra?ygiri"),
    ("رأی‌ها", "ra?yhA"),
    ("رأیها", "ra?yhA"),
    ("رای‌ها", "ra?yhA"),
    ("جبهه", "jebhe"),
    ("جبهه‌ی", "jebheye"),
    ("جبهه ی", "jebheye"),
    ("جبهه‌ی متحد", "jebheye mottahed"),
    ("جبهه متحد", "jebheye mottahed"),
    ("متحد", "mottahed"),
    ("مسئولان", "mas?ulAn"),
    ("مسئولین", "mas?ulin"),
    ("مسوولان", "mas?ulAn"),
    ("مسوولین", "mas?ulin"),
    ("علیکم", "?aleykom"),
    ("السلام علیکم", "?assalAmo ?aleykom"),
    ("روضه الاطهار", "rozatol ?athAr"),
    ("سلام علیکم", "salAmo ?aleykom"),
    ("علیکم السلام", "?aleykomossalAm"),
    ("رایانهای", "rAyAne?i"),
    ("رایانه‌ای", "rAyAne?i"),
    ("رایانه ای", "rAyAne?i"),
    ("خودنگاره", "xodnegAre"),
    ("دورنگار", "durnegAr"),
    ("الگوریتم", "?algoritm"),
    // Standard Persian calendar months & ordinals (all 12 months neutrally covered)
    ("فروردین‌ماه", "farvardinmAh"),
    ("اردیبهشت‌ماه", "?ordibeheStmAh"),
    ("خرداد‌ماه", "xordAdmAh"),
    ("خردادماه", "xordAdmAh"),
    ("تیر‌ماه", "tirmAh"),
    ("تیرماه", "tirmAh"),
    ("مرداد‌ماه", "mordAdmAh"),
    ("مردادماه", "mordAdmAh"),
    ("شهریور‌ماه", "SahrivarmAh"),
    ("شهریورماه", "SahrivarmAh"),
    ("مهر‌ماه", "mehrmAh"),
    ("مهرماه", "mehrmAh"),
    ("مهر ماه", "mehrmAh"),
    ("آبان‌ماه", "?AbAnmAh"),
    ("آذر‌ماه", "?AzarmAh"),
    ("آذرماه", "?AzarmAh"),
    ("آذر ماه", "?AzarmAh"),
    ("ماه آذر", "mAhe ?Azar"),
    ("ماه مهر", "mAhe mehr"),
    // In «اول ماه مه» (the First of May), preserve the two distinct words:
    // ماه is māh and مه is meh. A phrase entry prevents the reader from
    // assigning the short-e pronunciation to both tokens.
    ("ماه مه", "mAhe meh"),
    ("ماه دی", "mAhe dey"),
    ("دی‌ماه", "deymAh"),
    ("دی ماه", "deymAh"),
    ("دیماه", "deymAh"),
    ("دی", "dey"),
    ("بهمن‌ماه", "bahmanmAh"),
    ("اسفند‌ماه", "?esfandmAh"),
    ("اسفندماه", "?esfandmAh"),
    ("ازمان", "?azemAn"),
    ("آن‌هایی که روستاها", "?AnhAyi ke rustAhA"),
    ("فی الواقع", "felvAqe?"),
    ("فی‌الواقع", "felvAqe?"),
    ("مترمربع", "metre morabba?"),
    ("پی‌گیر", "peygir"),
    ("پی گیر", "peygir"),
    ("سنکا", "senekA"),
    ("سوینبرن", "suyinbern"),
    ("بایرون", "bAyron"),
    ("وردزورس", "vordzvors"),
    ("بیش از پیش بین", "biS ?az piS beyne"),
    ("بیش از پیش‌بین", "biS ?az piS beyne"),
    ("نورخورشید", "nure xorSid"),
    ("قوچ‌علی", "qoC ?ali"),
    ("مهدآزادی", "mahde ?AzAdiye"),
    ("بیرق سفید", "beyraqe sefid"),
    ("یکم", "yekom"),
    ("یکمِ", "yekome"),
    // General everyday Persian dictionary & homograph fixes
    ("اصناف", "?asnAf"),
    ("برش", "boreS"),
    ("برش‌ها", "boreShA"),
    ("برشها", "boreShA"),
    ("برش‌های", "boreShAye"),
    ("برشی", "boreSi"),
    ("دو برش", "do boreS"),
    ("دوبرش", "do boreS"),
    ("بحث", "bahs"),
    ("بحث‌ها", "bahshA"),
    ("بحثها", "bahshA"),
    ("بحث‌های", "bahshAye"),
    ("بحثهای", "bahshAye"),
    ("بحثی", "bahsi"),
    ("بی‌تأمل", "bita?ammol"),
    ("بی‌تأملی", "bita?ammoli"),
    ("بی‌تامل", "bita?ammol"),
    ("بی‌تاملی", "bita?ammoli"),
    ("بی‌رمق", "biramaq"),
    ("بی‌واسطه", "bivAsete"),
    ("پدرسالار", "pedarsAlAr"),
    ("پدرسالاری", "pedarsAlAri"),
    ("پیشبرد", "piSbord"),
    ("پیش‌برد", "piSbord"),
    ("پیشگیری", "piSgiri"),
    ("پیش‌گیری", "piSgiri"),
    ("پیگرد", "peygard"),
    ("پی‌گرد", "peygard"),
    ("تأمل", "ta?ammol"),
    ("تامل", "ta?ammol"),
    ("تشخیص", "taSxis"),
    ("تشخیصی", "taSxisi"),
    ("تنگ‌دست", "tangdast"),
    ("تنگ‌دستان", "tangdastAn"),
    ("تهی‌دست", "tohidast"),
    ("تهی‌دستان", "tohidastAn"),
    ("تهی‌دستی", "tohidasti"),
    ("جوّ", "javv"),
    ("جوِ", "javve"),
    ("جوّی", "javvi"),
    ("جوسازی", "javvsAzi"),
    ("خرد جمعی", "xerade jam?i"),
    ("خرد", "xerad"),
    ("خردی", "xeradi"),
    ("بی‌خرد", "bixerad"),
    ("بی خرد", "bixerad"),
    ("بیخرد", "bixerad"),
    ("بی‌خردی", "bixeradi"),
    ("بی‌خردان", "bixeradAn"),
    ("کم‌خرد", "kamxerad"),
    ("کم خرد", "kamxerad"),
    ("کمخرد", "kamxerad"),
    ("کم‌خردی", "kamxeradi"),
    ("خردورز", "xeradvarz"),
    ("خردورزی", "xeradvarzi"),
    ("خردورزان", "xeradvarzAn"),
    ("خردگرا", "xeradgarA"),
    ("خردگرایی", "xeradgerAyi"),
    ("خردگرایان", "xeradgarAyAn"),
    ("خردگرایانه", "xeradgarAyAne"),
    ("خردستیز", "xeradsetiz"),
    ("خردستیزی", "xeradsetizi"),
    ("خردپیشه", "xeradpiSe"),
    ("خردمندان", "xeradmandAn"),
    ("خردمند", "xeradmand"),
    ("خردمندانه", "xeradmandAne"),
    ("خرد و کلان", "xord ?o kalAn"),
    ("خرد و بزرگ", "xord ?o bozorg"),
    ("خرد و ریز", "xord ?o riz"),
    ("ریز و خرد", "riz ?o xord"),
    ("پول خرد", "pule xord"),
    ("سنگ خرد", "sange xord"),
    ("کاسب خرد", "kAsebe xord"),
    ("مالکیت خرد", "mAlekiyyate xord"),
    ("تولید خرد", "tolide xord"),
    ("سرمایه خرد", "sarmAyeye xord"),
    ("سرمایه‌ی خرد", "sarmAyeye xord"),
    ("مقیاس خرد", "meqyAse xord"),
    ("اقتصاد خرد", "?eqtesAde xord"),
    ("خرد شد", "xord Sod"),
    ("خرد شدند", "xord Sodand"),
    ("خرد شده", "xord Sode"),
    ("خرد شدن", "xord Sodan"),
    ("خرد شود", "xord Savad"),
    ("خرد می‌شود", "xord miSavad"),
    ("خرد کرد", "xord kard"),
    ("خرد کردند", "xord kardand"),
    ("خرد کرده", "xord karde"),
    ("خرد کردن", "xord kardan"),
    ("خرد کند", "xord konad"),
    ("خرد می‌کند", "xord mikonad"),
    ("خرده‌فرهنگ", "xordefarhang"),
    ("خرده فرهنگ", "xordefarhang"),
    ("خرده‌بورژوازی", "xordebor;uvAzi"),
    ("خرده بورژوازی", "xordebor;uvAzi"),
    ("خرده‌فروشی", "xordeforuSi"),
    ("خرده فروشی", "xordeforuSi"),
    ("خرده‌فروش", "xordeforuS"),
    ("خرده‌پا", "xordepA"),
    ("خرده پا", "xordepA"),
    ("خرده‌گیری", "xordegiri"),
    ("خرده گیری", "xordegiri"),
    ("خرده‌مالک", "xordemAlek"),
    ("نمی‌خرد", "nemixarad"),
    ("نخرد", "naxarad"),
    ("خلط", "xalt"),
    ("خلط مبحث", "xalte mabhas"),
    ("خودتشخیصی", "xodtaSxisi"),
    ("خود‌تشخیصی", "xodtaSxisi"),
    ("رمق", "ramaq"),
    ("روند", "ravand"),
    ("روندها", "ravandhA"),
    ("روند‌ها", "ravandhA"),
    ("روندهای", "ravandhAye"),
    ("روندی", "ravandi"),
    ("زن‌ستیز", "zansetiz"),
    ("زن‌ستیزی", "zansetizi"),
    ("سرخ‌پوست", "sorxpust"),
    ("سرخ‌پوستان", "sorxpustAn"),
    ("سفیدپوست", "sefidpust"),
    ("سفید‌پوست", "sefidpust"),
    ("سفید پوست", "sefidpust"),
    ("سفیدپوستان", "sefidpustAn"),
    ("سفید‌پوستان", "sefidpustAn"),
    ("سیاه‌پوست", "siyAhpust"),
    ("سیاهپوست", "siyAhpust"),
    ("سیاه پوست", "siyAhpust"),
    ("سیاه‌پوستان", "siyAhpustAn"),
    ("سیاهپوستان", "siyAhpustAn"),
    ("شکل‌گیر", "Seklgir"),
    ("شکل‌گیری", "Seklgiri"),
    ("صنف", "senf"),
    ("صنف‌ها", "senfhA"),
    ("صنفها", "senfhA"),
    ("صنفی", "senfi"),
    ("صنفی‌ها", "senfihA"),
    ("ظرفیت", "zarfiyyat"),
    ("ظرفیت‌ها", "zarfiyyathA"),
    ("ظرفیتها", "zarfiyyathA"),
    ("ظرفیت‌های", "zarfiyyathAye"),
    ("ظرفیتی", "zarfiyyati"),
    ("علی‌الاصول", "?alal?osul"),
    ("علی‌الحساب", "?alalhesAb"),
    ("علی الحساب", "?alalhesAb"),
    ("علی‌الظاهر", "?alazzAher"),
    ("علی‌القاعده", "?alalqa?ede"),
    ("علی‌ای‌حال", "?alA ?ayye hAl"),
    ("علی ای حال", "?alA ?ayye hAl"),
    ("علی‌رغم", "?alA raqme"),
    ("علی رغم", "?alA raqme"),
    ("علی", "?ali"),
    ("فرافکن", "farAfkan"),
    ("فرافکنی", "farAfkani"),
    ("قاضی", "qAzi"),
    ("قضات", "qozzAt"),
    ("کلاهبرداری", "kolAhbardAri"),
    ("کلاه‌برداری", "kolAhbardAri"),
    ("مردسالار", "mardsAlAr"),
    ("مردسالاری", "mardsAlAri"),
    ("مصرانه", "moserrAne"),
    ("معین", "mo?ayyan"),
    ("معینی", "mo?ayyani"),
    ("می‌خرد", "mixarad"),
    ("میخرد", "mixarad"),
    ("بخرد", "bexarad"),
    ("می‌رود", "miravad"),
    ("میرود", "miravad"),
    ("نمی‌رود", "nemiravad"),
    ("برود", "beravad"),
    ("نرود", "naravad"),
    ("به‌کار رود", "be kAr ravad"),
    ("به کار رود", "be kAr ravad"),
    ("به‌شمار رود", "be SomAr ravad"),
    ("به شمار رود", "be SomAr ravad"),
    ("پیش رود", "piS ravad"),
    ("از میان رود", "?az miyAn ravad"),
    ("از بین رود", "?az beyn ravad"),
    ("گمان رود", "gomAn ravad"),
    ("انتظار رود", "?entezAr ravad"),
    ("نابرابر", "nAbarAbar"),
    ("نابرابری", "nAbarAbari"),
    ("نابرابری‌ها", "nAbarAbarihA"),
    ("نابرابریها", "nAbarAbarihA"),
    ("واسط", "vAset"),
    ("واسطه", "vAsete"),
    ("ویژه", "vi;e"),
    ("ویژه‌ای", "vi;e?i"),
    ("ویژه ای", "vi;e?i"),
    ("ویژهای", "vi;e?i"),
    ("به‌ویژه", "bevi;e"),
    ("به ویژه", "bevi;e"),
    ("ویژگی", "vi;egi"),
    ("ویژگی‌ها", "vi;egihA"),
    ("ویژگیها", "vi;egihA"),
    ("ویژگی‌های", "vi;egihAye"),
    ("استوری", "?estori"),
    ("دانلود", "dAnlod"),
    ("آپلود", "?Aplod"),
    ("اینستاگرامی", "?instAgerAmi"),
    ("دانلودها", "dAnlodhA"),
    ("الگوریتم ها", "?algoritmhA"),
    ("الگوریتم‌ها", "?algoritmhA"),
    ("الگوریتمها", "?algoritmhA"),
    ("قویا", "qaviyyan"),
    ("کلاهبردار", "kolAhbardAr"),
    ("آنلاین", "?AnlAyn"),
    ("گنگ", "gong"),
    ("سنخ", "senx"),
    ("ترکه", "tarke"),
    ("مترسک", "matarsak"),
    ("کلنگ", "kolang"),
    ("ولگرد", "velgard"),
    ("سنگفرش", "sangfarS"),
    ("سوءظن", "su?ezan"),
    ("چکش", "CakoS"),
    ("انبر", "?anbor"),
    ("عالمه", "?Aleme"),
    ("وازلین", "vAzelin"),
    ("مثل", "mesle"),
    ("باربر", "bArbar"),
    ("شش", "SeS"),
    ("پرتره", "portre"),
    ("شیء", "Sey?"),
    ("منافع", "manAfe?"),
    ("منافعِ", "manAfe?e"),
    ("درباره", "darbAreye"),
    ("نکنند", "nakonand"),
    ("رای", "ra?y"),
    ("کریکت", "kriket"),
    ("قایقرانی", "qAyeqrAni"),
    ("رویارویی", "ruyAruyi"),
    ("مونتاژ", "montA;"),
    ("پروژکتور", "poro;ektor"),
    ("تألیفی", "ta?lifi"),
    ("تالیفی", "ta?lifi"),
    ("چاره", "CAre"),
    ("انهدام", "?enhedAm"),
    ("وانگهی", "vAngahi"),
    ("درکی", "darki"),
    ("بدوی", "badavi"),
    ("مضحک", "mozhek"),
    ("حول و حوش", "hol ?o hoS"),
    ("حول و ولا", "hol ?o valA"),
    ("کردار", "kerdAr"),
    ("کردار نیک", "kerdAre nik"),
    ("موطن", "mowten"),
    ("بنگریم", "bengarim"),
    ("ممارست", "momAresat"),
    ("جبلی", "jebelli"),
    ("ادعیه", "?ad?iye"),
    ("اینده", "?Ayande"),
    ("گوتیک", "gotik"),
    ("پژوهش‌گران", "pa;uheSgarAn"),
    ("ماکیان", "mAkiyAn"),
    ("علیرغم", "?alA raqme"),
    ("سحر و جادو", "sehr ?o jAdu"),
    ("جادو و سحر", "jAdu va sehr"),
    ("سحرآمیز", "sehr?Amiz"),
    ("سحر آمیز", "sehr?Amiz"),
    ("باطل‌السحر", "bAtelossehr"),
    ("سحر", "sahar"),
    ("فقدان", "foqdAn"),
    ("پرسمان", "porsmAn"),
    ("متهم", "mottaham"),
    ("متهمان", "mottahamAn"),
    ("محتمل", "mohtamal"),
    ("متداول", "motadAvel"),
    ("کشت و زرع", "keSt ?o zar?"),
    ("کشت و کار", "keSt ?o kAr"),
    ("کشتزار", "keStzAr"),
    ("کشتزارها", "keStzArhA"),
    ("شترمرغ", "Sotormorq"),
    ("مضاف الیه", "mozAfon ?elayh"),
    ("مضاف‌الیه", "mozAfon ?elayh"),
    ("شتر مرغ", "Sotormorq"),
    ("کرم ابریشم", "kerme ?abriSam"),
    ("کرم خاکی", "kerme xAki"),
    ("پلی از", "poli ?az"),
    ("گرد دلاور", "gorde delAvar"),
    ("بعد اول", "bo?de ?avval"),
    ("بعد دوم", "bo?de dovvom"),
    ("بعد سوم", "bo?de sevvom"),
    ("بعد چهارم", "bo?de CahArom"),
    ("بعد سیاسی", "bo?de siyAsi"),
    ("بعد اجتماعی", "bo?de ?ejtemA?i"),
    ("بعد اقتصادی", "bo?de ?eqtesAdi"),
    ("بعد فرهنگی", "bo?de farhangi"),
    ("بعد روانی", "bo?de ravAni"),
    ("بعد فلسفی", "bo?de falsafi"),
    ("بعد نظری", "bo?de nazari"),
    ("بعد عملی", "bo?de ?amali"),
    ("تک‌بعدی", "takbo?di"),
    ("تک بعدی", "takbo?di"),
    ("دوبعدی", "dobo?di"),
    ("دو بعدی", "dobo?di"),
    ("سه‌بعدی", "sebo?di"),
    ("سه بعدی", "sebo?di"),
    ("چندبعدی", "Candbo?di"),
    ("چند بعدی", "Candbo?di"),
    ("قرمه‌سبزی", "qormesabzi"),
    ("استریت", "?estreyt"),
];

const RUST_LEXICON: &[(&str, &str)] = &[
    ("حسن\u{200c}بیگ", "hasanbeyg"), ("امیربیگ", "?amirbeyg"), ("اوراباد", "?urAbAd"), ("سم‌هایت", "somhAyat"), ("تخم‌مرغ", "toxmemorq"), ("هم‌سن", "hamsenn"), ("پرده‌ام", "parde?am"), ("هیدیللی", "hidilli"), ("بانوی", "bAnuye"), ("پی\u{200c}سنگر", "peysangar"),
    ("ممقان", "mamaqAn"), ("ته دانسان", "te dAnsAn"), ("صدراعظم", "sadr?a?zam"), ("دخترعموی", "doxtaramuye"), ("گوولان", "guvalAn"), ("یوردو", "yurdu"), ("دیقلی", "diqli"), ("حلمه", "halme"),
    ("جنت\u{200c}مکان", "jannatmakAn"), ("قوجاباشی", "qojAbASi"), ("خال\u{200c}خالی", "xAlxAli"), ("کره\u{200c}شتر", "korreSotor"), ("ممدجعفر", "mamadja?far"), ("هن\u{200c}هن\u{200c}کنان", "henhenkonAn"),
    ("آفتابه\u{200c}لگن", "?AftAbelagan"), ("قارانقوش", "qArAnquS"), ("زیید", "ziyid"), ("وبالش", "vabAlaS"), ("بی\u{200c}عرضه", "bi?orze"), ("نره\u{200c}خر", "narrexar"),
    ("چوب\u{200c}خط", "Cubxat"), ("دربه\u{200c}در", "darbedar"), ("خونین\u{200c}جگر", "xuninjegar"), ("نایست", "na?ist"), ("عیب\u{200c}جو", "?eybju"), ("پری\u{200c}رو", "pariru"),
    ("پری\u{200c}رویان", "pariruyAn"), ("زلف\u{200c}بلندم", "zolfbolandam"), ("آهونگاه", "?AhunegAh"), ("مزه\u{200c}لی", "mazali"), ("مراددهنده", "morAddahande"), ("قره\u{200c}باغ", "qarebAq"),
    ("آفتاب\u{200c}رو", "?AftAbru"), ("سایه\u{200c}رو", "sAyeru"), ("قدقدکنان", "qodqodkonAn"),
    ("نیاورد", "nayAvard"),
    ("نوارپیچ", "navArpiC"),
    ("تبرپوش", "tabarpuS"),
    ("تبر‌پوش", "tabarpuS"),
    // After «در» the G2P reads ده as deh (village): «در ده شب» became "dar dehe shab".
    ("ده شب", "dah Sab"),
    ("ده‌شب", "dah Sab"),
    // ضمن is zemn (within), never "zamne".
    ("ضمن", "zemn"),
    // «بر سر» is bar sar; at a clause end the G2P said "bar ser".
    // (Only this phrase: a general «بر سر» entry drops the ezafe in «بر سرِ کار».)
    ("سقفی بر سر", "saqfi bar sar"),
    ("لاس‌وگاس", "lAsvegAs"),
    ("لاس وگاس", "lAsvegAs"),
    ("لاسوگاس", "lAsvegAs"),
    // Poetry: «درکار نیم اگرچه بی‌کار نیم» — نیم is niyam (I am not), not nim (half). Only after کار.
    ("درکار نیم", "dar kAr niyam"),
    ("در کار نیم", "dar kAr niyam"),
    ("بی‌کار نیم", "bikAr niyam"),
    ("بیکار نیم", "bikAr niyam"),
    ("بی کار نیم", "bikAr niyam"),
    // مشتی in prose is moshti (a handful: «مشتی عوام»), not the title mashti.
    ("مشتی", "moSti"),
    ("به‌نظر مشتی", "benazar moSti"),
    ("به نظر مشتی", "benazar moSti"),
    // سید / سیدی with the doubled y; a single y was slurred to "seedi".
    ("سیدی", "seyyedi"),
    ("سید", "seyyed"),
    // «کلاه سیدی برسر» — glued برسر was read "boresar".
    ("برسر", "bar sar"),
    ("ضدانقلاب", "zedde?enqelAb"),
    ("ضد‌انقلاب", "zedde?enqelAb"),
    ("ضد انقلاب", "zedde?enqelAb"),
    ("ضدانقلابیون", "zedde?enqelAbiyun"),
    ("ضدانقلابی", "zedde?enqelAbi"),
    // «برش زمانی» lost its ezafe in some sentences (boreS zamAni); دوم was sometimes "davam".
    ("برش زمانی", "boreSe zamAni"),
    ("برش دوم", "boreSe dovvom"),
    ("برش سوم", "boreSe sevvom"),
    ("دو برش زمانی", "do boreSe zamAni"),
    ("دوم", "dovvom"),
    ("سوم", "sevvom"),
    ("طلاب", "tollAb"),
    ("طلبه", "talabe"),
    ("رساند", "resAnd"),
    ("پروسه", "porose"),
    ("پروسه‌ی", "poroseye"),
    ("مقطع", "maqta?"),
    ("مقطعی", "maqta?i"),
    ("مقاطع", "maqAte?"),
    ("محرک", "moharrek"),
    ("محرکش", "moharrekaS"),
    ("محرکه", "moharreke"),
    ("انگلی", "?angali"),
    ("القا", "?elqA"),
    ("القاء", "?elqA"),
    ("القای", "?elqAye"),
    ("رفرم", "reform"),
    ("رفرمیسم", "reformism"),
    ("رفرمیست", "reformist"),
    ("رفرمیستی", "reformisti"),
    ("تاریخا", "tArixan"),
    ("مانند", "mAnand"),
    ("ای‌دی‌اچ‌دی", "?ey di ?eyC di"),
    ("علیه", "?aleyh"),
    ("بیگانه", "bigAne"),
    ("سرنوشت ساز", "sarneveStsAz"),
    ("سرنوشت‌ساز", "sarneveStsAz"),
    ("مصر", "mesr"),
    ("کارتر", "kArter"),
    ("کندِی", "kenedi"),
    ("برنامه‌ی کندی", "barnAmeye kenedi"),
    ("جان کندی", "jAn kenedi"),
    ("تقلا", "taqallA"),
    ("تقلای", "taqallAye"),
    ("تقلایی", "taqallAyi"),
    ("مادرید", "mAdrid"),
    ("بزبان", "bezabAn"),
    ("بزبان‌های", "bezabAnhAye"),
    ("سیری را", "seyri rA"),
    ("تز", "tez"),
    ("تزها", "tezhA"),
    ("تزهای", "tezhAye"),
    ("رمه", "rame"),
    ("روحانی", "ruhAni"),
    ("پرسوناژ", "personA;"),
    ("می‌دانستند", "midAnestand"),
    ("نمی‌دانستند", "nemidAnestand"),
    ("تصاویر", "tasAvir"),
    ("تصاویری", "tasAviri"),
    ("ربا", "rebA"),
    ("بی‌مورد", "bimored"),
    ("بی مورد", "bimored"),
    ("مضحکی", "mozheki"),
    ("اعتقادات", "?e?teqAdAt"),
    ("خفقان", "xafaqAn"),
    ("خفقانی", "xafaqAni"),
    ("ستم بر", "setam bar"),
    ("پیشه ور", "piSevar"),
    ("پیشه‌ور", "piSevar"),
    ("پیشه وران", "piSevarAn"),
    ("پیشه‌وران", "piSevarAn"),
    ("منزه‌طلبی", "monazzahtalabi"),
    ("منزه طلبی", "monazzahtalabi"),
    ("منزه", "monazzah"),
    ("پرپرشدگان", "parparSodegAn"),
    ("پرپر شدگان", "parparSodegAn"),
    ("پرپرشده", "parparSode"),
    ("بلا موضوع", "belAmozu?"),
    ("بلاموضوع", "belAmozu?"),
    ("پی برند", "pey barand"),
    ("پی ببرند", "pey bebarand"),
    ("پی برد", "pey bord"),
    ("پی بردند", "pey bordand"),
    ("پی بردن", "pey bordan"),
    ("ز", "ze"),
    ("چندش‌آور", "CendeSAvar"),
    ("چندش آور", "CendeSAvar"),
    ("چپ‌کشی", "CapkoSi"),
    ("چپ کشی", "CapkoSi"),
    ("چپ‌کشی‌های", "CapkoSihAye"),
    ("برهم", "barham"),
    ("برهم‌زننده", "barhamzanande"),
    ("برهم‌زننده‌ی", "barhamzanandeye"),
    ("برهم‌زدن", "barhamzadan"),
    ("برهم‌خوردن", "barhamxordan"),
    ("پینگ پنگ", "pingpong"),
    ("پینگ‌پنگ", "pingpong"),
    ("پینگ پونگ", "pingpong"),
    ("پینگ‌پونگ", "pingpong"),
    ("یکم", "yekom"),
    ("ابرمرد", "?abarmard"),
    ("ابر مرد", "?abarmard"),
    ("ابر‌مرد", "?abarmard"),
    ("ابَر مرد", "?abarmard"),
    ("ابَرمرد", "?abarmard"),
    // جوّ (atmosphere) is javv; bare جو is also barley (jow), so only in its usual phrases
    ("جو سیاسی", "javve siyAsi"),
    ("جو حاکم", "javve hAkem"),
    ("جو عمومی", "javve ?omumi"),
    ("جو جامعه", "javve jAme?e"),
    ("جو امنیتی", "javve ?amniyati"),
    ("جو اختناق", "javve ?extenAq"),
    ("جو رعب", "javve ro?b"),
    ("جو انقلابی", "javve ?enqelAbi"),
    ("جوّ", "javv"),
    ("تأمل برانگیز", "ta?ammolbarangiz"),
    ("تأمل‌برانگیز", "ta?ammolbarangiz"),
    ("تامل برانگیز", "ta?ammolbarangiz"),
    ("تامل‌برانگیز", "ta?ammolbarangiz"),
    ("ال‌جی‌بی‌تی‌کیو", "?el ji bi ti kyu"),
    ("ال جی بی تی کیو", "?el ji bi ti kyu"),
    ("ال‌جی‌بی‌تی", "?el ji bi ti"),
    ("ال جی بی تی", "?el ji bi ti"),
    ("الجی بی تی", "?el ji bi ti"),
    ("کوییر", "ku?ir"),
    ("کوئیر", "ku?ir"),
    ("کوییرِ", "ku?ire"),
    ("کوئیرِ", "ku?ire"),
    ("کوییرها", "ku?irhA"),
    ("کوئیرها", "ku?irhA"),
    ("لزبین", "lezbiyan"),
    ("لزبینِ", "lezbiyane"),
    ("گی", "gey"),
    ("ترنس‌جندر", "teransjender"),
    ("ترنسجندر", "teransjender"),
    ("ترنس‌ها", "teranshA"),
    ("ترنسها", "teranshA"),
    ("ترنسِ", "teranse"),
    ("ترنس", "terans"),
    ("دوجنس‌گرایی", "dojensgarAyi"),
    ("دوجنسگرایی", "dojensgarAyi"),
    ("دوجنس‌گرایان", "dojensgarAyAn"),
    ("دوجنسگرایان", "dojensgarAyAn"),
    ("دوجنس‌گرا", "dojensgarA"),
    ("دوجنسگرا", "dojensgarA"),
    ("همجنس‌گرایی", "hamjensgarAyi"),
    ("همجنسگرایی", "hamjensgarAyi"),
    ("همجنس‌گرایان", "hamjensgarAyAn"),
    ("همجنسگرایان", "hamjensgarAyAn"),
    ("همجنس‌گرا", "hamjensgarA"),
    ("همجنسگرا", "hamjensgarA"),
    ("دگرجنس‌گرایی", "degarjensgarAyi"),
    ("دگرجنسگرایی", "degarjensgarAyi"),
    ("دگرجنس‌گرایان", "degarjensgarAyAn"),
    ("دگرجنسگرایان", "degarjensgarAyAn"),
    ("دگرجنس‌گرا", "degarjensgarA"),
    ("دگرجنسگرا", "degarjensgarA"),
    ("غیردگرجنس‌گرا", "qeyredegarjensgarA"),
    ("غیرترنس", "qeyreterans"),
    ("غیر ترنس", "qeyre terans"),
    ("غیرِ ترنس", "qeyre terans"),
    ("غیرهمجنس‌گرا", "qeyrehamjensgarA"),
    ("همجنس‌خواه", "hamjensxAh"),
    ("همجنسخواه", "hamjensxAh"),
    ("روان‌شناختی", "ravAnSenAxti"),
    ("روانشناختی", "ravAnSenAxti"),
    ("روان‌شناسی", "ravAnSenAsi"),
    ("روانشناسی", "ravAnSenAsi"),
    ("اشنا", "?ASnA"),
    ("سکس", "seks"),
    ("می‌دانی", "midAni"),
    ("نمی‌دانی", "nemidAni"),
    ("می‌رسد", "miresad"),
    ("نمی‌رسد", "nemiresad"),
    ("می‌رسند", "miresand"),
    ("نمی‌رسند", "nemiresand"),
    ("می‌رسم", "miresam"),
    ("می‌رسی", "miresi"),
    ("می‌رسیم", "miresim"),
    ("می‌رسید", "miresid"),
    ("چشم به هم", "CeSm be ham"),
    ("چشم‌به‌هم", "CeSm be ham"),
    ("تخمی", "toxmi"),
    ("دور هم", "dore ham"),
    ("دور خودش", "dore xodeS"),
    ("دور خود", "dore xod"),
    ("دور خودشان", "dore xodeSAn"),
    ("سر در بیاورم", "sar dar biyAvaram"),
    ("سر در بیاورد", "sar dar biyAvarad"),
    ("سر در بیاورند", "sar dar biyAvarand"),
    ("سر در آورد", "sar dar ?Avard"),
    ("سر در آوردم", "sar dar ?Avardam"),
    ("سر در نیاورد", "sar dar nayAvard"),
    ("تو این", "tu ?in"),
    ("تو آن", "tu ?An"),
    ("تو فکر", "tu fekr"),
    ("تو فکرم", "tu fekram"),
    ("تو دلش", "tu delaS"),
    ("تو دلم", "tu delam"),
    ("تو خانه", "tu xAne"),
    ("تو کوچه", "tu kuCe"),
    ("عالم و فیلسوف", "?Alem ?o filsuf"),
    ("کوراوغلو", "kuroqlu"),
    ("کوراوغلی", "kuroqli"),
    ("دومرول", "domrul"),
    ("لبوفروش", "labuforuS"),
    ("لبو فروش", "labuforuS"),
    ("لبو‌فروش", "labuforuS"),
    ("لبو", "labu"),
    ("گرسنه", "gorosne"),
    ("موش گرسنه", "muSe gorosne"),
    ("آفتاب‌نزده", "?AftAb nazade"),
    ("آفتاب نزده", "?AftAb nazade"),
    ("آفتابنزده", "?AftAb nazade"),
    ("کوراوغلوست", "kuroqlust"),
    ("اوغلو", "?oqlu"),
    ("آقاکلاغه", "?AqA kalAqe"),
    ("چنلی بل", "Canli bel"),
    ("چنلی بئل", "Canli bel"),
    ("چنلی\u{200c}بل", "Canli bel"),
    ("چنلی بلی\u{200c}ها", "Canli belihA"),
    ("مهتر", "mehtar"),
    ("مورتوز", "murtuz"),
    ("همه\u{200c}تان", "hametAn"),
    ("برگ\u{200c}ها", "barghA"),
    ("دوشیزه", "duSize"),
    ("بریم", "berim"),
    ("خواهی", "xAhi"),
    ("نخواهی", "naxAhi"),
    ("دور و بر", "dor ?o bar"),
    ("دور و برش", "dor ?o baraS"),
    ("دور و برشان", "dor ?o bareSAn"),
    ("دور و برم", "dor ?o baram"),
    ("تنگ غروب", "tange qorub"),
    ("کرم شب\u{200c}تاب", "kerme SabtAb"),
    ("کرم شب تاب", "kerme SabtAb"),
    ("پاشد", "pA Sod"),
    ("نوبت تست", "nobate tost"),
    ("خانه\u{200c}ی تست", "xAneye tost"),
    ("خانه تست", "xAneye tost"),
    ("می\u{200c}رشت", "mireSt"),
    ("می\u{200c}ترکم", "mitarekam"),
    ("پشتک\u{200c}وارو", "poStak vAru"),
    ("پشتک وارو", "poStak vAru"),
    ("بیاد می\u{200c}آورد", "be yAd mi?Avarad"),
    ("نوک پر", "noke par"),
    ("جو شیهه", "jow Seyhe"),
    ("جور و جفا", "jor ?o jafA"),
    ("حلوا شکری", "halvA Sekari"),
    ("جور و جفای", "jor ?o jafAye"),
    ("شاه مردان", "SAhe mardAn"),
    ("حق و حقوق", "haqq ?o hoquq"),
    ("پی برده", "pey borde"),
    ("تاب\u{200c}دیده", "tAbdide"),
    ("تاب\u{200c}دیده\u{200c}ام", "tAbdideam"),
    ("طره\u{200c}ی طرار", "torreye tarrAr"),
    ("وزر و وبال", "vezr ?o vabAl"),
    ("وزر و وبالش", "vezr ?o vabAlaS"),
    ("وزر و وبالت", "vezr ?o vabAlat"),
    ("قیل\u{200c}وقال", "qiloqAl"),
    ("خیر و شرت", "xeyr ?o Sarrat"),
    ("خیر و شرش", "xeyr ?o SarraS"),
    ("علی\u{200c}اکبر", "?ali?akbar"),
    ("علی\u{200c}اصغر", "?ali?asqar"),
    ("بی\u{200c}سروپا", "bisaropA"),
    ("بی\u{200c}سروپایی", "bisaropAyi"),
    ("دم\u{200c}دراز", "domderAz"),
    ("دم\u{200c}درازی", "domderAzi"),
    ("دم\u{200c}کوتاه", "domkutAh"),
    ("دم\u{200c}کوتاهی", "domkutAhi"),
    ("دم\u{200c}بریده", "domboride"),
    ("دم\u{200c}بریده\u{200c}ای", "domborideyi"),
    ("دم\u{200c}کلفت", "domkoloft"),
    ("دم\u{200c}کلفتی", "domkolofti"),
    ("دم\u{200c}پهن", "dompahn"),
    ("دم\u{200c}پهنی", "dompahni"),
    ("دمدراز", "domderAz"),
    ("ست", "?ast"),
    ("برکه", "berke"),
    ("برکه\u{200c}ی", "berkeye"),
    ("برکه\u{200c}ای", "berkeyi"),
    ("معلق زنان", "mo?allaq zanAn"),
    ("معلق\u{200c}زنان", "mo?allaq zanAn"),
    ("شنا کند", "SenA konad"),
    ("گل و گشاد", "gal ?o goSAd"),
    ("گل و گشادی", "gal ?o goSAdi"),
    ("دختران ده", "doxtarAne deh"),
    ("دهی بود", "dehi bud"),
    ("مردم ده", "mardome deh"),
    ("توی ده", "tuye deh"),
    ("آب تنی", "?Abtani"),
    ("آب\u{200c}تنی", "?Abtani"),
    ("نورم", "nuram"),
    ("جلو نورم", "jeloye nuram"),
    ("پیشت", "piSat"),
    ("روی من", "ruye man"),
    ("روی تو", "ruye to"),
    ("روی او", "ruye ?u"),
    ("روی ما", "ruye mA"),
    ("روی شما", "ruye SomA"),
    ("قورتتان", "qurtetAn"),
    ("قورتت", "qurtat"),
    ("قورتش", "qurtaS"),
    ("قورت", "qurt"),
    ("قهقهه\u{200c}ی", "qahqaheye"),
    ("قبول نکنید", "qabul nakonid"),
    ("در می\u{200c}برید", "dar mibarid"),
    ("حقه باز", "hoqqe bAz"),
    ("حقه\u{200c}باز", "hoqqe bAz"),
    ("آی حقه باز", "?Ay hoqqe bAz"),
    ("آی حقه\u{200c}باز", "?Ay hoqqe bAz"),
    ("دور تا دور", "dor tA dore1"),
    ("به\u{200c}آسانی", "be?AsAni"),
    ("شگفت\u{200c}انگیز", "Segeft?angiz"),
    ("مسؤلیت\u{200c}پذیری", "mas?uliyatpaziri"),
    ("مسئولیت\u{200c}پذیری", "mas?uliyatpaziri"),
    ("قصه\u{200c}ای", "qesse?i"),
    ("تو کارت", "tu kArat"),
    ("شلپی", "Solopi"),
    ("بکشیمش", "bekoSimaS"),
    ("بکشمش", "bekoSamaS"),
    ("می\u{200c}کشدش", "mikoSadaS"),
    ("می\u{200c}کشمش", "mikoSamaS"),
    ("می\u{200c}کشدت", "mikoSadat"),
    ("همه\u{200c}تان را می\u{200c}کشم", "hametAn rA mikoSam"),
    ("ماهیخوار را بکشم", "mAhixAr rA bekoSam"),
    ("ماهیخوار را بکشی", "mAhixAr rA bekoSi"),
    ("بدجنس را نکشم", "badjens rA nakoSam"),
    ("مرا هم بکشید", "marA ham bekoSid"),
    ("مرا می\u{200c}کشد", "marA mikoSad"),
    ("سگه را بکشیم", "sage rA bekoSim"),
    ("کسی را می\u{200c}کشند", "kasi rA mikoSand"),
    ("کوراوغلو را بکشند", "kuroqlu rA bekoSand"),
    ("زن را بکشند", "zan rA bekoSand"),
    ("او را بکشد", "?u rA bekoSad"),
    ("خودش را بکشد", "xodaS rA bekoSad"),
    ("آدم نکشد", "?Adam nakoSad"),
    ("مع مع", "me? me?"),
    ("مع\u{200c}مع", "me? me?"),
    ("بع بع", "ba? ba?"),
    ("بع\u{200c}بع", "ba? ba?"),
    ("راپر", "rA por"),
    ("لاک پشت\u{200c}ها", "lAkpoSthA"),
    ("لاک\u{200c}پشت\u{200c}ها", "lAkpoSthA"),
    ("چرت می\u{200c}زدند", "Cort mizadand"),
    ("جای دیگر قهقهه\u{200c}ی", "jAye digar qahqaheye"),
    ("قیرآت", "qirAt"),
    ("دورآت", "durAt"),
    ("خانهای", "xAnhAye"),
    ("حسن\u{200c}خان", "hasan xAn"),
    ("حسن خان", "hasan xAn"),
    ("علی\u{200c}کیشی", "?ali kiSi"),
    ("علی کیشی", "?ali kiSi"),
    ("علی\u{200c}کیشی\u{200c}نام", "?ali kiSi nAm"),
    ("توقات", "toqAt"),
    ("ایلخی", "?ilxi"),
    ("ایلخی\u{200c}بان", "?ilxibAn"),
    ("ایلخی بان", "?ilxibAn"),
    ("میخلی بابا", "mixeli bAbA"),
    ("جلالی لر", "jalAli lar"),
    ("جلالی\u{200c}لر", "jalAli lar"),
    ("ایواز", "?eyvAz"),
    ("مهترزاده", "mehtarzAde"),
    ("مهترزاده\u{200c}ی", "mehtarzAdeye"),
    ("دلی حسن", "dali hasan"),
    ("دلی\u{200c}ها", "dalihA"),
    ("حمزه\u{200c}بگ", "hamze beg"),
    ("حمزه بیگ", "hamze beyg"),
    ("بالی\u{200c}بیگ", "bAli beyg"),
    ("بالی\u{200c}بگ", "bAli beg"),
    ("دونا خانم", "dunA xAnom"),
    ("آخور", "?Axor"),
    ("تیهو", "tihu"),
    ("کره\u{200c}ها", "korrehA"),
    ("کره اسب", "korre ?asb"),
    ("کره اسب\u{200c}ها", "korre ?asbhA"),
    ("کره\u{200c}اسبی", "korre ?asbi"),
    ("قشون بکشد", "qoSun bekeSad"),
    ("قشون بکشند", "qoSun bekeSand"),
    ("لشکر بکشیم", "laSkar bekeSim"),
    ("به چرا ول", "be CarA vel"),
    ("به چرا نبری", "be CarA nabari"),
    ("سم بر زمین", "som bar zamin"),
    ("مرد میدانی", "marde meydAni"),
    ("عیش\u{200c}وعشرت", "?eyS ?o ?eSrat"),
    ("درهم\u{200c}تراز", "darhamtar ?az"),
    // samad-06 p3 Azeri poem (Ali-Jan Mowji)
    ("گئتمک گرک بیرئوز گه دیاره بوملکدن", "getmak gerak bir ?ozge diyAre bu molkdan"),
    ("کیم گون به گون زیاده گلیر ماجرا سسی", "kim gun be gun ziyAde galir mAjarA sasi"),
    ("خدادن ایسته", "xodAdan ?ista"),
    ("بوبحر ایچره بیرنجات", "bu bahr ?iCre bir nejAt"),
    ("گردابه دوشسه کشتی نئلر ناخداسسی", "gerdAbe duSsa keSti neylar nAxodA sasi"),
    // samad-06 p8 Azeri poem
    ("منی بینادان بسله دی", "mani binAdAn basladi"),
    ("داغلار قوینوندا قوینوندا", "dAqlAr qoynundA qoynundA"),
    ("تولک ترلانلار سسله دی", "tulak tarlAnlAr sasladi"),
    ("دولاندا ایگیت یاشیما", "dolAndA ?igit yASimA"),
    ("یاغی چیخدی ساواشیما", "yAqi Cixdi sAvASimA"),
    ("دلیلر گلدی باشیما", "dalilar galdi bASimA"),
    ("سفر اییله دیم هر یانا", "safar ?eyladim har yAnA"),
    ("دئو لاری گتیردیم جانا", "devlAri gatirdim jAnA"),
    ("قیرآتیم گلدی جولانا", "qirAtim galdi julAnA"),
    // samad-06 p9 Azeri poem
    ("قیرآتی گتیردیم جولانا", "qirAti gatirdim julAnA"),
    ("وارسا ایگیدلرین میدانا گلسین", "vArsA ?igidlarin meydAnA galsin"),
    ("گؤرسون دلیلرین ایندی گوجونو", "gorsun dalilarin ?indi gojunu"),
    ("بویانسین اندامی آل قانا", "boyAnsin ?andAmi ?Al qAnA"),
    ("گلسین", "galsin"),
    ("کوراوغلو اییلمز یاغی یا", "kuroqlu ?eyilmaz yAqiyA"),
    ("مردین اسگیک اولماز باشیندان قادا", "mardin ?asgik ?olmAz bASindAn qAdA"),
    ("نعره لر چکرم من بو دو نیادا", "na?ralar Cakaram man bu donyAdA"),
    ("گؤستررم محشری دوشمانا", "gostararam mahSari doSmAnA"),
    ("گؤسترم محشری دوشمانا", "gostaram mahSari doSmAnA"),
    // samad-06 p10 Azeri poem
    ("ایگیت اولان هئچ آیریلماز ائلیندن", "?igit ?olAn heC ?AyrilmAz ?elindan"),
    ("ترلان اولان سونا و ئرمز گؤلوندن", "tarlAn ?olAn sonA vermaz golundan"),
    ("ترلان اولان سونا وئرمز گؤلوندن", "tarlAn ?olAn sonA vermaz golundan"),
    ("سونا وئرمز گؤلوندن", "sonA vermaz golundan"),
    ("گؤستره رم محشری دوشمانا", "gostararam mahSari doSmAnA"),
    ("لشین أوستونه قالایان منم", "laSin ?ostona qAlAyAn manam"),
    ("یاغی آمان چکیر جومرد الیندن", "yAqi ?AmAn Cakir jomard ?alindan"),
    ("لش لشین اوستو نه قالایان منم", "laS laSin ?ostona qAlAyAn manam"),
    ("قول دئیه رلر", "qul deyarlar"),
    ("قولون بوینون بورارلار", "qulun boynun burArlAr"),
    ("قوللار قاباغیندا گئدن تیرم من", "qullAr qAbAqindA gedan tiram man"),
    // Azeri names, verses, proverbs and folk rhymes across Samad Behrangi's books (samad-07, 26, 28, 31, 32, 35, 37, 38)
    ("دده قورقود", "dade qorqud"),
    ("تاپماجالار", "tApmAjAlAr"),
    ("قوشماجالار", "qoSmAjAlAr"),
    ("سازیمین سؤزو", "sAzimin sozu"),
    ("ائلجه بیلن", "?elje bilan"),
    ("هر نه ایش اولسه", "har na ?iS ?olsa"),
    ("دئدیگینیز عزراییل", "dediginiz ?ezrA?il"),
    ("نه أوچون او غافل غافل", "na ?uCun ?o qAfel qAfel"),
    ("ائل ایچینه قیرقین سالا", "?el ?iCina qirqin sAlA"),
    ("ئولدو گول ئولدو", "?oldu gul ?oldu"),
    ("ئولمه رم یارام آزدی", "?olmaram yArAm ?Azdi"),
    ("بولبول ئونمز", "bolbol ?onmaz"),
    ("گول بیتمز", "gul bitmaz"),
    ("قانلی سئویل", "qAnli sevil"),
    ("قانلی گول", "qAnli gul"),
    ("گؤرو کن کنده بلدچی لازم دگیل", "gorukan kanda baladCi lAzem degil"),
    ("گؤروکن کنده بلدچی لازم دگیل", "gorukan kanda baladCi lAzem degil"),
    ("گؤرو کن کنده", "gorukan kanda"),
    ("گؤروکن کنده", "gorukan kanda"),
    ("بلدچی لازم دگیل", "baladCi lAzem degil"),
    ("سئللر سولار اتکلریمدن آخدی", "sellar sulAr ?ataklarimdan ?Axdi"),
    ("اوغوللار ئوزون ووردو سئللره", "?oqullAr ?ozun vurdu sellara"),
    ("آپارسینلار سلامیمی ائللره", "?ApArsinlAr salAmimi ?ellara"),
    ("تهران گؤزللری یولون کج ایتدی", "tehrAn gozallari yolun kaj ?etdi"),
    ("کؤنلونی آپاریب سنی گیج ایتدی", "konlunu ?ApArib sani gij ?etdi"),
    ("دی گؤروم یا فلک سنله لج ایتدی", "de gorum yA falak sanla laj ?etdi"),
    ("دؤنگه وارمیش", "donge vArmiS"),
    ("دؤنوم وارمیش بیلمه دین", "donum vArmiS bilmadin"),
    ("دؤنوم وارمیش بیلمه‌دین", "donum vArmiS bilmadin"),
    ("آیریلیق وار", "?Ayriliq vAr"),
    ("ئولوم وارمیش بیلمه دین", "?olum vArmiS bilmadin"),
    ("ئولوم وارمیش بیلمه‌دین", "?olum vArmiS bilmadin"),
    ("بیلمه دین", "bilmadin"),
    ("بیلمه‌دین", "bilmadin"),
    ("ائل دایاغینا سلام", "?el dAyAqinA salAm"),
    ("برائل دایاغی", "bar ?el dAyAqi"),
    ("بوقیز اوقیزدان گؤزل راخدی", "bu qiz ?o qizdAn gozalrAxdi"),
    ("بوقیز او قیزدان گؤزلدی", "bu qiz ?o qizdAn gozaldi"),
    ("بوقیز هامیدان گؤزلدی", "bu qiz hAmidAn gozaldi"),
    ("بوقیز قیزلارین گؤزل راخیدی", "bu qiz qizlArin gozalrAxidi"),
    ("یئریشده دده سینه چکیبدی", "yeriSda dadasina Cakibdi"),
    ("یئریشده دده‌سینه چکیبدی", "yeriSda dadasina Cakibdi"),
    ("بونجا أوره گون داغلاما", "bunjA ?oragun dAqlAmA"),
    ("گئجه قوناغی ئوز کیسه سیندن ییه ر", "geja qonAqi ?oz kisasindan yeyar"),
    ("گئجه قوناغی ئوز کیسه‌سیندن ییه‌ر", "geja qonAqi ?oz kisasindan yeyar"),
    ("حساب ائله", "hesAb ?ela"),
    ("گؤردوم جمالیزی اولدوم شرمنده", "gordum jamAlizi ?oldum Sarmande"),
    ("ییرمی أوچ ایل ئومروم اولدو سنده برباد ای چینار", "yirmi ?uC ?il ?omrum ?oldu sanda barbAd ?ey CinAr"),
    ("قان تؤکون تا جوشه گلسین کاینات", "qAn tokun tA juSa galsin kAyenAt"),
    ("یاشاسین گؤزل عمواوغلو", "yASAsin gozal ?amu ?oqlu"),
    ("تومار وئریب ئوز آتینا", "tumAr verib ?oz ?AtinA"),
    ("پاریلدایان دان اولدوزویام", "pArildAyAn dAn ?olduzuyAm"),
    ("اوتوران وزیر بیر جوت اوغلوم ئولدوردو", "?oturAn vazir bir jut ?oqlum ?oldurdu"),
    ("ای قانیما قان آلان درویش", "?ey qAnimA qAn ?AlAn darviS"),
    ("شاه اوغلو شاهزاده", "SAh ?oqlu SAhzAde"),
    ("گؤیده اولدوز", "goyda ?olduz"),
    ("یاتمیسان", "yAtmisAn"),
    ("اویان باجی", "?oyAn bAji"),
    ("اویاقسان", "?oyAqsAn"),
    ("دیللن باجی", "dillan bAji"),
    ("باجین دئدی", "bAjin dedi"),
    ("گئتمیشدیک باغا", "getmiSdik bAqA"),
    ("گؤزوم بیر گوله دوشدو", "gozum bir gula duSdu"),
    ("سیاه سونبوله", "siyAh sonbula"),
    ("سن نهدن گوژلیسن", "san nadan gu;lisan"),
    ("سن نه‌دن گوژلیسن", "san nadan gu;lisan"),
    ("سن نه دن گوژلیسن", "san nadan gu;lisan"),
    ("من گوژلی اولسایدیم", "man gu;li ?olsAydim"),
    ("گون منی ارتیمزدی", "gun mani ?aritmazdi"),
    ("بولود اوستومی آلمازیدی", "bulud ?ostumu ?AlmAzidi"),
    ("یاغیش مندن یاغمازیدی", "yAqiS mandan yAqmAzidi"),
    ("اوت مندن گؤگرمزیدی", "?ot mandan gogarmazidi"),
    ("قویون منی یئمزدی", "qoyun mani yemazdi"),
    ("قورد منی ییرتمازدی", "qurd mani yirtmAzdi"),
    ("ایت منی قاومازدی", "?it mani qAvmAzdi"),
    ("قری منی اورمازدی", "qari mani vurmAzdi"),
    ("سیچان بوغدامی آپارمازدی", "siCAn buqdAmi ?ApArmAzdi"),
    ("پیشیک منی توتمازدی", "piSik mani tutmAzdi"),
    ("گوژلییمها", "gu;liyam hA"),
    ("گوژلییم‌ها", "gu;liyam hA"),
    ("گوژلییم", "gu;liyam"),
    ("یئل بولوددان تؤرمه", "yel buluddAn torama"),
    ("گه گئداخ داش بولاغا", "ga gedAx dAS bulAqA"),
    ("تؤکاخ قان یاش بولاغا", "tokAx qAn yAS bulAqA"),
    ("یوسف گؤزل", "yusef gozal"),
    ("زیقیلدیسان", "ziqildisAn"),
    ("یوخون گلمیر اوزان قال", "yuxun galmir ?uzAn qAl"),
    ("گلیر کؤپ قورتار", "galir kop qurtAr"),
    ("هؤلوندن اوخوردی", "holundan ?oxurdu"),
    ("گؤزنظرها", "goznazarhA"),
    ("گؤزنظر", "goznazar"),
    // Unambiguous South Azerbaijani single words (orthography with ئ / ؤ / أو or Turkic stems with zero Persian collisions)
    ("أوستونه", "?ustuna"),
    ("أوسته", "?usta"),
    ("أوچون", "?uCun"),
    ("أوزوم", "?ozum"),
    ("أوره گی", "?oragi"),
    ("أوره‌گی", "?oragi"),
    ("أوره ک", "?orak"),
    ("أوره‌ک", "?orak"),
    ("دئدیم", "dedim"),
    ("دئدی", "dedi"),
    ("دئیر", "deyar"),
    ("گئدیر", "gedir"),
    ("گئدن", "gedan"),
    ("گئدیش", "gediS"),
    ("گئداخ", "gedAx"),
    ("گئجه", "geja"),
    ("گئتمک", "getmak"),
    ("وئرمز", "vermaz"),
    ("وئریب", "verib"),
    ("وئر", "ver"),
    ("سئللر", "sellar"),
    ("سئللره", "sellara"),
    ("سئویرم", "seviram"),
    ("یئریش", "yeriS"),
    ("یئمزدی", "yemazdi"),
    ("یئل", "yel"),
    ("هئچ", "heC"),
    ("بئله", "bela"),
    ("نئجه", "neja"),
    ("ائو", "?ev"),
    ("ائوی", "?evi"),
    ("ائوه", "?eva"),
    ("ائودن", "?evdan"),
    ("ائل", "?el"),
    ("ائللر", "?ellar"),
    ("ائللره", "?ellara"),
    ("ائلیندن", "?elindan"),
    ("ائله", "?ela"),
    ("ئوز", "?oz"),
    ("ئوزوم", "?ozum"),
    ("ئوزون", "?ozun"),
    ("ئوزگه", "?ozge"),
    ("ئولوم", "?olum"),
    ("ئولدو", "?oldu"),
    ("ئومروم", "?omrum"),
    ("ئوردک", "?ordak"),
    ("ئوردگی", "?ordagi"),
    ("ئوکوز", "?okuz"),
    ("ئیل", "?il"),
    ("گؤزل", "gozal"),
    ("گؤزلدی", "gozaldi"),
    ("گؤزللری", "gozallari"),
    ("گؤز", "goz"),
    ("گؤزوم", "gozum"),
    ("گؤزده", "gozda"),
    ("گؤزی", "gozi"),
    ("گؤردوم", "gordum"),
    ("گؤردی", "gordu"),
    ("گؤروم", "gorum"),
    ("گؤروش", "goruS"),
    ("گؤرسون", "gorsun"),
    ("گؤیده", "goyda"),
    ("گؤی", "goy"),
    ("سؤز", "soz"),
    ("سؤزو", "sozu"),
    ("کؤنلوم", "konlum"),
    ("کؤنلومه", "konluma"),
    ("کؤنلونی", "konlunu"),
    ("کؤلگه", "kolge"),
    ("کؤمکچی", "komakCi"),
    ("کؤرپوسو", "korpusu"),
    ("دؤنگه", "donge"),
    ("دؤنوم", "donum"),
    ("تؤکاخ", "tokAx"),
    ("تؤکون", "tokun"),
    ("وارمیش", "vArmiS"),
    ("دگیل", "degil"),
    ("گوژلیسن", "gu;lisan"),
    ("گوژلی", "gu;li"),
    ("ساغول", "sAqol"),
    ("یاشاسین", "yASAsin"),
    ("قارداش", "qArdAS"),
    ("قارداشلار", "qArdASlAr"),
    ("اوشاق", "?uSAq"),
    ("پاپاق", "pApAq"),
    ("پاپاغی", "pApAqi"),
    ("قاراباغ", "qArA bAq"),
    ("میخلی", "mixeli"),
    ("نهضت میخلی بابا", "nehzate mixeli bAbA"),
    ("مهتری سالخورده", "mehtari sAlxorde"),
    ("مهتر خان بزرگ", "mehtare xAne bozorg"),
    ("کوراوغلوی", "kuroqluye"),
    ("تبریزلی آراکل", "tabrizli ?ArAkel"),
    ("گیزیر اوغلومصطفابگ", "gizir ?oqlu mostafA beg"),
    ("اوغلومصطفابگ", "?oqlu mostafA beg"),
    ("گیزیر", "gizir"),
    ("بدو جرئت", "bedu jor?at"),
    // Systemic & full 21-book Samad Behrangi audit fixes
    ("به ز", "beh ze"),
    ("هرهر", "herher"),
    ("هر هر", "herher"),
    ("ره توشه", "rahtuSe"),
    ("ره\u{200c}توشه", "rahtuSe"),
    ("رهتوشه", "rahtuSe"),
    ("کاه گلی", "kAhgeli"),
    ("کاه\u{200c}گلی", "kAhgeli"),
    ("کاهگلی", "kAhgeli"),
    ("زوار در رفته", "zevAr dar rafte"),
    ("زوار دررفته", "zevAr dar rafte"),
    ("زواردررفته", "zevAr dar rafte"),
    ("مثه", "mese"),
    ("ترگل ورگل", "targol vargol"),
    ("ترگل\u{200c}ورگل", "targol vargol"),
    ("کنیز ترگل ورگل", "kanize targol vargol"),
    ("کنیز مطبخی", "kanize matbaxi"),
    ("ته تغاری", "tahtaqAri"),
    ("ته\u{200c}تغاری", "tahtaqAri"),
    ("تهتغاری", "tahtaqAri"),
    ("کشکت رو بساب", "kaSket ro besAb"),
    ("کشکت رو", "kaSket ro"),
    ("قابی پلو", "qAbi polo"),
    ("شبق رنگ", "Sabaqrang"),
    ("شبق\u{200c}رنگ", "Sabaqrang"),
    ("تنه لش", "tanelaS"),
    ("تنه\u{200c}لش", "tanelaS"),
    ("رشته منجوق", "reSteye monjuqe"),
    ("ندیم مادر", "nadime mAdare"),
    ("دبیرستان شما", "dabirestAne SomA"),
    ("جلز و ولز", "jelez ?o velez"),
    ("عسل و کره", "?asal ?o kare"),
    ("گور بگور شی", "gur begur Si"),
    ("کله ش", "kalleS"),
    ("کله\u{200c}ش", "kalleS"),
    ("بد و بیراه", "bad ?o birAh"),
    ("قاقات", "qA qAt"),
    ("تک و توکی", "tak ?o tuki"),
    ("تک و توک", "tak ?o tuk"),
    ("آش و لاش", "?AS ?o lAS"),
    ("زرت و پرت اداره", "zert ?o perte ?edAre"),
    ("زرت و پرت", "zert ?o pert"),
    ("سنگ مرده شور خانه", "sange mordeSurxAne"),
    ("مرده شور خانه", "mordeSurxAne"),
    ("مرده\u{200c}شورخانه", "mordeSurxAne"),
    ("شلوغ پلوغ", "Soluq poluq"),
    ("از لای در", "?az lAye dar"),
    ("سرش", "saraS"),
    ("ترا", "torA"),
    ("کز کرد", "kez kard"),
    ("کز کرده", "kez karde"),
    ("کز کرده بود", "kez karde bud"),
    ("کز کردم", "kez kardam"),
    ("کز کردی", "kez kardi"),
    ("کز کردیم", "kez kardim"),
    ("کز کردند", "kez kardand"),
    ("کز کردن", "kez kardan"),
    ("کز می‌کرد", "kez mikard"),
    ("کز می‌کند", "kez mikonad"),
    ("کز می‌کنم", "kez mikonam"),
    ("کز می‌کردند", "kez mikardand"),
    ("کز کن", "kez kon"),
    ("کز نکن", "kez nakon"),
    ("تو آمد", "tu ?Amad"),
    ("تو بیاید", "tu biyAyad"),
    ("تو رفت", "tu raft"),
    ("تو برود", "tu beravad"),
    ("تو نیاید", "tu nayAyad"),
    ("تو کرد", "tu kard"),
    ("تو دل", "tu del"),
    ("تو صورت", "tu surat"),
    ("تو سرش", "tu saraS"),
    ("تو سرت", "tu sarat"),
    ("تو جیبش", "tu jibaS"),
    ("تو اتاق", "tu ?otAq"),
    ("تو صحرا", "tu sahrA"),
    ("پچ پچ", "peC peC"),
    ("پچ\u{200c}پچ", "peC peC"),
    ("قاه قاه", "qAh qAh"),
    ("هاه هاه هاه", "hAh hAh hAh"),
    ("پس\u{200c}پسکی", "paspasaki"),
    ("بع\u{200c}بع", "ba?ba?"),
    ("مع\u{200c}مع", "ma?ma?"),
    ("قاه\u{200c}قاه", "qAh qAh"),
    ("سر و روش", "sar ?o ruS"),
    ("روش را بوسید", "ruS rA busid"),
    ("روش را کرد", "ruS rA kard"),
    ("روش نشست", "ruS neSast"),
    ("دوشیزه\u{200c}کلاغه", "duSize kalAqe"),
    ("دوشیزه کلاغه", "duSize kalAqe"),
    ("آقاکلاغه\u{200c}ی", "?AqA kalAqeye"),
    ("قراول", "qarAvol"),
    ("قراول\u{200c}ها", "qarAvolhA"),
    ("قراولها", "qarAvolhA"),
    ("جلدت", "jeldat"),
    ("دگنک", "daganak"),
    ("دگنکی", "daganaki"),
    ("دوخاقوجا", "duxA qojA"),
    ("میاوو", "miyAvu"),
    ("لندید", "londid"),
    ("آلونکش", "?AlunakaS"),
    ("کورمکوری", "kurmakuri"),
    ("خرخرم", "xerxeram"),
    ("کفرآمیزی", "kofrAmizi"),
    ("کفرآمیز", "kofrAmiz"),
    ("شکرخوریها", "SekarxorihA"),
    ("شکرخوری\u{200c}ها", "SekarxorihA"),
    ("بخره\u{200c}ها", "bexarehA"),
    ("واشدنی", "vA Sodani"),
    ("شاهسون", "SAhsevan"),
    ("اره\u{200c}ی دو دم", "?arreye do dam"),
    ("دنیا گردی", "donyA gardi"),
    ("کرم هم می\u{200c}خورد", "kerm ham mixorad"),
    ("کرم مهربانی", "kerme mehrabAni"),
    ("فقط پهن بود", "faqat pehen bud"),
    ("توی پهن", "tuye pehen"),
    ("شکر می\u{200c}گزارد", "Sokr migozArad"),
    ("شکر یگانگی", "Sokre yegAnegi"),
    ("تل خارها", "talle xArhA"),
    ("تل خار", "talle xAr"),
    ("گلوله خورد و مرد", "golule xord ?o mord"),
    ("دیوانگیش گل کرده", "divAnegiS gol karde"),
    ("جو و علوفه\u{200c}اش", "jo ?o ?olufeaS"),
    ("از این ملک", "?az ?in molk"),
    ("ملک و ملت", "molk va mellat"),
    ("سم اسب", "some ?asb"),
    ("مرد تاجر", "marde tAjer"),
    ("مرد گفت", "mard goft"),
    ("مرد صابون\u{200c}پز", "marde sAbunpaz"),
    ("مرد و مرکب", "mard va markab"),
    ("مرد سن و سال داری", "marde sen ?o sAldAri"),
    ("مرد شاد و خندان", "marde SAd va xandAn"),
    ("مرد از سیر تا پیاز", "mard ?az sir tA piyAz"),
    ("مرد سطل به دست", "marde satl be dast"),
    ("مرد سطل بدست", "marde satl bedast"),
    ("رفتم به باغ", "raftam be bAq"),
    ("پر را به آب زد", "par rA be ?Ab zad"),
    ("پاشد نشست", "pA Sod neSast"),
    ("زبروزرنگ", "zebr ?o zerang"),
    ("شوخی موخی", "Suxi muxi"),
    ("لند لند", "lond lond"),
    ("لند لندی", "lond londi"),
    ("لای لای", "lAy lAy"),
    ("دست مریزاد", "dast marizAd"),
    ("ملچ و ملوچ", "molC ?o moluC"),
    ("از این\u{200c}رو", "?az ?in ru"),
    ("از این رو", "?az ?in ru"),
    ("یک عالمه", "yek ?Alame"),
    ("گل و گشاد", "gal ?o goSAd"),
    ("خره کشید", "xorre keSid"),
    ("فرز و چابک", "ferz va CAbok"),
    ("زخم و زیلش", "zaxm ?o zilaS"),
    ("زخم و زیل", "zaxm ?o zil"),
    ("نرم نرمک", "narm narmak"),
    ("خرخر و فس\u{200c}فسش", "xorxor ?o fesfesaS"),
    ("خرخر و فس\u{200c}فس", "xorxor ?o fesfes"),
    ("خرخرش", "xorxoraS"),
    ("از کوره در رفت", "?az kure dar raft"),
    ("از گوش\u{200c}های", "?az guShAye"),
    ("منجوق گوش\u{200c}هاش", "monjuq guShAS"),
    ("منجوق گوش\u{200c}های", "monjuq guShAye"),
    ("سیاهه گاه و بی\u{200c}گاه", "siyAhe gAh ?o bigAh"),
    ("حرف شنوی", "harfSenavi"),
    ("رساندی ها", "resAndi hA"),
    ("چرخ\u{200c}ریسک", "Carxrisak"),
    ("چرخریسک", "Carxrisak"),
    // heard wrong in the books of the shelf
    ("چشمک بزن", "CeSmak bezan"),
    ("تازه رس", "tAze ras"),
    ("فریاد رسی", "faryAd rasi"),
    ("خس و نس", "xas ?o nas"),
    ("مراه الکتب", "mer?Atolkotob"),
    ("مسکن گزیده", "maskan gozide"),
    ("او را مکش", "?u rA makoS"),
    ("تری و طراوت", "tari ?o tarAvat"),
    ("رسم بر این", "rasm bar ?in"),
    ("فکرهای نوی", "fekrhAye novi"),
    ("سور رئالیستی", "surre?Alisti"),
    ("کوره پز خانه", "kurepaz xAne"),
    ("یکی بدو", "yeki bedo"),
    ("پی نخود سیاه", "peye noxod siyAh"),
    ("تقی مدرسی", "taqi modarresi"),
    ("هر و کر", "herr ?o kerr"),
    ("کش برود", "keS beravad"),
    ("و شست و رفت", "va Sost ?o raft"),
    ("را خر کند", "rA xar konad"),
    ("اشک خون بگرید", "?aSke xun begeryad"),
    ("گلی و سفید", "goli ?o sefid"),
    ("مبین این", "mobayyene ?in"),
    ("چندر قاز", "Candar qAz"),
    ("صاحب می‌شوید", "sAheb miSavid"),
    ("نوش جان کنی", "nuSe jAn koni"),
    ("قلب الاسد", "qalbol?asad"),
    ("توهم که", "to ham ke"),
    ("دختر عمو", "doxtar?amu"),
    ("مطلع این", "matla?e ?in"),
    ("صرف اباطیلی", "sarfe ?abAtili"),
    ("سر اذانگو", "sare ?azAngu"),
    ("کنیز و کلفتها", "kaniz ?o kolfathA"),
    ("جمیع الجهات", "jami?oljahAt"),
    ("خرت و خورت", "xert ?o xurt"),
    ("فضه بیگم", "fezze beygom"),
    ("کلاه کپی", "kolAh kepi"),
    ("مفعول عنه", "maf?ulon ?anh"),
    ("یک فرق اساسی", "yek farqe ?asAsi"),
    ("تر وخشکشان", "tar ?o xoSkeSAn"),
    ("وغیره", "va qeyre"),
    ("عمواوغلو", "?amu?oqlu"),
    ("حیدرعمواوغلو", "heydar ?amu?oqlu"),
    ("علی‌جان", "?ali jAn"),
    ("علی‌اصغر", "?ali?asqar"),
    ("علی‌اصغرخان", "?ali?asqar xAn"),
    ("لطایف‌الحیل", "latAyefolhiyal"),
    ("متحدالسلطان", "mottahedossoltAn"),
    ("دایرةالمعارف", "dAyeratolma?Aref"),
    ("ثقةالاسلام", "seqatol?eslAm"),
    ("ثقه الاسلام", "seqatol?eslAm"),
    ("عین‌الدوله", "?eynoddole"),
    ("عین الدوله", "?eynoddole"),
    ("پلی‌کپی", "polikopi"),
    ("قره‌داغ", "qaredAq"),
    ("فوق الذکر", "foqozzekr"),
    ("صاحب الزمان", "sAhebozzamAn"),
    ("صاحب الامر", "sAhebol?amr"),
    ("حسب الامر", "hasbol?amr"),
    ("شجاع الدوله", "SojA?oddole"),
    ("ضیاء الدوله", "ziyA?oddole"),
    ("علیک السلام", "?aleykassalAm"),
    ("صبیه", "sabiyye"),
    ("آخواوخ", "?Axo?ux"),
    ("بهتان", "bohtAn"),
    ("صلا", "salA"),
    ("موجزاً", "mujazan"),
    ("جداجدا", "jodAjodA"),
    ("عنقریباً", "?anqariban"),
    ("عاجلاً", "?Ajelan"),
    ("گزمه", "gazme"),
    ("پرت‌ها", "parthA"),
    ("غیراز", "qeyr?az"),
    // from «نظری به ادبیات امروز» (in samad-26.pdf)
    ("شله‌گندم", "Solegandom"),
    ("ده‌ها لغت", "dahhA loqat"),
    ("ویلیام هاروی", "viliyAm hArvi"),
    ("فیلسوف مآبانه", "filsufma?AbAne"),
    ("قدر ما را بداند", "qadre mA rA bedAnad"),
    ("تن شهید تشنه لب", "tane Sahide teSnelab"),
    ("هق هق به گریه", "heq heq be gerye"),
    ("مرکب اولا مئشه‌لر قلم", "morakkab ?olA meSalar qalam"),
    ("میرزالار یازدیقجا دردون وار سنون", "mirzAlAr yAzdiqjA dardun vAr sanun"),
    // the app's own help
    ("نسخه‌ی سبک حدود", "nosxeye sabok hodude"),
    ("نه «ي» و", "na ye va"),
    ("دکل", "dakal"),
    ("دکل‌ها", "dakalhA"),
    ("دکل‌های", "dakalhAye"),
    ("تخته‌سیاه صفحه‌ی", "taxtesiyAhe safheye"),
    ("تخته‌سیاه", "taxtesiyAh"),
    // compounds a book writes as two words
    ("روان‌شناسان خوش بین", "ravAnSenAsAne xoSbin"),
    ("شایسته پیش کش امیر", "SAyesteye piSkeSe ?amir"),
    ("کره‌ای زایید", "korreyi zAyid"),
    ("پای بند ایمان", "pAybande ?imAne"),
    ("پس‌ماند سگ", "pasmAnde sag"),
    ("خوب گوش‌های‌تان", "xub guShAyetAn"),
    ("کل قشون", "kolle qoSun"),
    ("کل کلمه", "kolle kalame"),
    ("منهای نُه صد", "menhAye nohsad"),
    ("به‌افتخار مهمانان", "be ?eftexAre mehmAnAne"),
    ("ایده آلیست‌ها", "?ideAlisthA"),
    ("همه جای دنیا", "hame jAye donyA"),
    ("پیاله‌ای میِ", "piyAlei mey"),
    ("دهِ من نرسیده", "dehe man naraside"),
    ("خوش بین", "xoSbin"),
    ("بد بین", "badbin"),
    ("نزدیک بین", "nazdikbin"),
    ("کوته بین", "kutahbin"),
    ("خاک روبه‌ها", "xAkrubehA"),
    ("راست راستکی", "rAst rAstaki"),
    ("هق هق", "heq heq"),
    ("هق\u{200c}هق", "heqheq"),
    ("سوءتفاهم", "su?etafAhom"),
    ("سوءنیت", "su?eniyyat"),
    ("سوءقصد", "su?eqasd"),
    ("سوءتغذیه", "su?etaqziye"),
    ("سوءپیشینه", "su?epiSine"),
    ("خونه‌مون", "xunemun"),
    ("خونه‌شون", "xuneSun"),
    ("سرشو", "sareSo"),
    ("سروته", "sarotah"),
    ("چرت و پرت", "Cert ?o part"),
    ("ملک\u{200c}الموت", "malakolmot"),
    ("ملک الموت", "malakolmot"),
    ("مع\u{200c}الوصف", "ma?alvasf"),
    ("مع الوصف", "ma?alvasf"),
    ("مع\u{200c}ذلک", "ma?azAlek"),
    ("مع ذلک", "ma?azAlek"),
    ("مشارالیه", "moSAron?elayh"),
    ("وإلا", "va?ellA"),
    ("بُعدهای", "bo?dhAye"),
    ("بعدهای", "bo?dhAye"),
    ("بُعدها", "bo?dhA"),
    ("د گم شو", "de gom So"),
    ("د بلند شو", "de boland So"),
    ("د بیا", "de biyA"),
    ("د برو", "de boro"),
    ("د بگو", "de begu"),
    ("د پاشو", "de pASo"),
    ("هق هق گریه‌اش", "heq heqe geryeaS"),
    ("هه هه", "heh heh"),
    ("زنگوله منگوله", "zangule mangule"),
    ("دله دزدی", "dalle dozdi"),
    ("پیش کش", "piSkeS"),
    ("صاحب خانه چند", "sAhebxAne Cand"),
    ("صاحب خانه تا", "sAhebxAne tA"),
    ("چاره‌ی سر درد", "CAreye sardard"),
    ("خرافات کلیسایی را بر کند", "xorAfAte kelisAyi rA bar kanad"),
    ("نه گاو نر وحشی", "noh gAve nare vahSi"),
    ("نُه صد", "nohsad"),
    ("پرُ زور", "porzur"),
    ("پیش رو داریم", "piSe ru dArim"),
    ("پر مدعا", "pormodda?A"),
    ("دوست بازی‌ها", "dustbAzihA"),
    ("روشن فکر بازی", "roSanfekrbAzi"),
    ("پیام آور", "payAm?Avar"),
    ("خاتون آبادی‌ها", "xAtun?AbAdihA"),
    ("فرنگ نشین", "farangneSin"),
    ("حرف تو دهان", "harf tu dahAne"),
    ("هزاران خون دل", "hezArAn xune del"),
    ("حضرت چنین وصف", "hazrat Conin vasf"),
    ("قصه وحشت‌آور", "qesse vahSat?Avar"),
    ("نوحه سرایی", "nohesarAyi"),
    ("نمایش نامه‌هایش", "namAyeSnAmehAyaS"),
    ("نمایش نامه‌اش", "namAyeSnAmeaS"),
    ("نمایش نامه‌ی", "namAyeSnAmeye"),
    ("نمایش نامه", "namAyeSnAme"),
    ("راه ره‌آورد سفر", "rAhe rahAvarde safare"),
    ("حضرت گرد و خاک", "hazrat gardoxAk"),
    ("ده‌ها فیلسوف", "dahhA filsuf"),
    ("علم‌هاست", "?alamhAst"),
    ("تشنه‌لب به خاک", "teSnelab be xAk"),
    ("مشدی حسن خودش", "maSdi hasan xodaS"),
    ("که قبل از", "ke qabl ?az"),
    ("برف سرد", "barfe sard"),
    ("نبی آقا", "nabi ?AqA"),
    ("ساوالان کوه", "sAvAlAn kuh"),
    ("این حسن را دارد", "?in hosn rA dArad"),
    ("آن همه علم که", "?An hame ?alam ke"),
    ("علم‌ها به انتظار دست‌هایی", "?alamhA be ?entezAre dasthAyi"),
    ("سر علم‌ها", "sare ?alamhA"),
    ("علم‌ها رد می‌شوند", "?alamhA rad miSavand"),
    ("گاو مشدی حسن", "gAve maSdi hasan"),
    ("سنه قوربان اولوم ای دردلی", "sana qurbAn ?olum ?ey dardli"),
    ("سنه قوربان اولوم ای در دلی", "sana qurbAn ?olum ?ey dardli"),
    ("دریالار مرکب اولا مئشه‌لر قلم", "daryAlAr morakkab ?olA meSalar qalam"),
    ("میرزالار یازدیقجا دردون وار سنون", "mirzAlAr yAzdiqjA dardun vAr sanun"),
    ("چنان که افتد و دانی", "CenAn ke ?oftad ?o dAni"),
    ("برف سرد و سپید", "barfe sard ?o sepide"),
    ("مغز متفکر ده", "maqze motafakkere deh"),
    ("قوم و خویش", "qom ?o xiS"),
    // (fixed pairs: the «و» is an «o», and nothing stops between the two)
    ("حضور و غیاب", "hozur ?o qiyAb"),
    ("بحث و فحص", "bahs ?o fahs"),
    ("چشم و گوش", "CeSm ?o guS"),
    ("کار و بار", "kAr ?o bAr"),
    ("ته و توی", "tah ?o tuye"),
    ("داد و بیداد", "dAd ?o bidAd"),
    ("نشست و برخاست‌ها", "neSast ?o barxAsthA"),
    ("ریخت و پاش‌ها", "rixt ?o pAShA"),
    ("ثبت و ضبط", "sabt ?o zabt"),
    ("ساخت و پاخت", "sAxt ?o pAxt"),
    ("جن و بسم‌الله", "jen ?o besmellAh"),
    ("حساب و کتاب", "hesAb ?o ketAb"),
    ("خرید و فروششان", "xarid ?o foruSeSAn"),
    ("خورد و خوراک", "xord ?o xorAk"),
    ("دم و دستگاهی", "dam ?o dastgAhi"),
    ("دوز و کلک", "duz ?o kalak"),
    ("پیر و پاتالی", "pir ?o pAtAli"),
    ("واویلایی", "vAveylAyi"),
    ("زورپیسی", "zure pisi"),
    ("مترسکان", "matarsakAn"),
    ("سرجایش", "sare jAyaS"),
    ("سرجات", "sare jAt"),
    ("تورنسل", "turnesol"),
    ("حتی الامکان", "hattal?emkAn"),
    ("فولکس واگن", "folks vAgen"),
    ("حق کشی", "haqqkoSi"),
    ("حق کشی‌ها", "haqqkoSihA"),
    ("حق کشی‌های", "haqqkoSihAye"),
    ("خروس کشی‌های", "xoruskoSihAye"),
    ("مفتخورند", "moftxorand"),
    ("چسبانده اند", "CasbAnde ?and"),
    ("سر درختی‌ها", "sarderaxtihA"),
    ("چوب تر", "Cube tar"),
    ("اسپانیولی", "?espAnyoli"),
    ("من جمیع الجهات", "men jami?oljahAt"),
    // (fixed pairs: the «و» is an «o», and nothing stops between the two)
    ("گوشه و کنار", "guSe ?o kenAr"),
    ("گوشه و کنارش", "guSe ?o kenAraS"),
    ("ریز و درشت", "riz ?o doroSt"),
    ("کت و شلوار", "kot ?o SalvAr"),
    ("صاف و صوف", "sAf ?o suf"),
    ("لخت و پتی", "loxt ?o pati"),
    ("لخت و پتیش", "loxt ?o patiS"),
    ("بیل و کلنگ", "bil ?o kolang"),
    ("زن و بچه", "zan ?o baCCe"),
    ("زن و بچه‌ها", "zan ?o baCCehA"),
    ("زن و بچه‌هایشان", "zan ?o baCCehAyeSAn"),
    ("زن و بچه‌اش", "zan ?o baCCeaS"),
    ("کوه و کمر", "kuh ?o kamar"),
    ("در و پنجره", "dar ?o panjare"),
    ("در و پنجره‌اش", "dar ?o panjareaS"),
    ("در و دیوار", "dar ?o divAr"),
    ("کیا و بیا", "kiyA ?o biyA"),
    ("امر و نهی", "?amr ?o nahy"),
    ("سوراخ و سمبه", "surAx ?o sombe"),
    ("سوراخ و سمبه‌هایی", "surAx ?o sombehA?i"),
    ("فراز و نشیب", "farAz ?o naSib"),
    ("فراز و نشیب‌های", "farAz ?o naSibhAye"),
    ("له و لورده", "leh ?o lavarde"),
    ("کشت و زرعش", "keSt ?o zar?aS"),
    ("کشت و زرع‌شان", "keSt ?o zar?eSAn"),
    ("سوت و کور", "sut ?o kur"),
    ("فوری و فوتی", "fori ?o foti"),
    ("فلان و بهمان", "folAn ?o bahmAn"),
    ("دوا و درمان", "davA ?o darmAn"),
    ("چنین و چنان", "Conin ?o CenAn"),
    ("نشست و برخاست", "neSast ?o barxAst"),
    ("نشست و برخاستشان", "neSast ?o barxAsteSAn"),
    ("آب و رنگی", "?Ab ?o rangi"),
    ("رک و راست", "rok ?o rAst"),
    ("کت و کلفت", "kat ?o koloft"),
    ("قوم و خویشان", "qom ?o xiSAn"),
    ("جوش و خروش", "juS ?o xoruS"),
    ("جوش و خروشمان", "juS ?o xoruSemAn"),
    ("هیچ و پوچ", "hiC ?o puC"),
    ("پس و پیش", "pas ?o piS"),
    ("اسم و رسم", "?esm ?o rasm"),
    ("توپ و تشر", "tup ?o taSar"),
    ("توپ و تشرش", "tup ?o taSaraS"),
    ("افت و خیز", "?oft ?o xiz"),
    ("هاج و واج", "hAj ?o vAj"),
    ("سر و کار", "sar ?o kAr"),
    ("آه و زاری", "?Ah ?o zAri"),
    ("آه و زاری‌ها", "?Ah ?o zArihA"),
    ("قر و غمزه", "qer ?o qamze"),
    ("سوز و گداز", "suz ?o godAz"),
    ("چادر و چاقچور", "CAdor ?o CAqCur"),
    ("خشک و خالی", "xoSk ?o xAli"),
    ("خشک و خالی‌اش", "xoSk ?o xAliaS"),
    ("عجیب و غریب", "?ajib ?o qarib"),
    ("می‌چرد", "miCarad"),
    ("تاده", "tA deh"),
    ("دست کم", "dastekam"),
    ("فارغ التحصیلان", "fAreqottahsilAn"),
    ("سرراه", "sare rAh"),
    ("رفت و آمدهای", "raft ?o ?AmadhAye"),
    ("درس و مشق", "dars ?o maSq"),
    ("سبع‌السماوات", "sab?ossamAvAt"),
    ("نام ده‌ها", "nAme dehhA"),
    ("بئش دی", "beS di"),
    ("سرخرمن", "sare xarman"),
    ("وئره‌م", "veram"),
    ("کاسد", "kAsed"),
    ("فی‌المثل", "felmasal"),
    ("پیک نیک", "piknik"),
    ("پیک‌نیک", "piknik"),
    ("تبختر", "tabaxtor"),
    ("کافرند", "kAferand"),
    ("ئوکوز دریسی", "?okuz darisi"),
    ("اله‌یین", "?elayin"),
    ("بیفزایم", "biyafzAyam"),
    ("وقت کشی", "vaqtkoSi"),
    ("نیومده", "nayumade"),
    ("کلنگ تو ده", "kolang tu deh"),
    ("موش تو آسیا", "muS tu ?AsiyA"),
    ("هم آن تو هست", "ham ?An tu hast"),
    ("علم‌خانه", "?alamxAne"),
    ("سازش را برمی‌دارد", "sAzaS rA barmidArad"),
    ("بن هر سنگی", "bone har sangi"),
    ("کی خدا باران خواهد باراند", "key xodA bArAn xAhad bArAnd"),
    ("که سم پیدا کرده", "ke som peydA karde"),
    ("رو گذاشته‌اند که", "ru gozASte?and ke"),
    // names in «سالشمار صمد بهرنگی» (friend-03)
    ("نابدل", "nAbdel"), ("فرنود", "farnud"), ("بی\u{200c}ینال", "biyenAl"), ("براتیسلاوای", "berAtislAvAye1"), ("چکسلواکی", "CekoslovAki"),
    // «مجموعه مقاله‌ها» and «شش مقاله» read aloud whole (December 2026)
    ("حبشه", "habaSe"), ("حکمروایی", "hokmravAyi"), ("سهلتر", "sahltar"), ("درشگه", "doroSge"), ("لومونوسوف", "lomonosof"),
    ("لاادری", "lA?adri"), ("محتوی\u{200c}شان", "mohtavASAn"), ("جوع الکلب", "ju?ol kalb"), ("کیم", "kim"), ("بیرده نامردم ایه ائتسه مسنی یاد", "birda nAmardam ?aya ?etsam sani yAd"), ("خویلولارا قرار قویا", "xoylulArA qarAr qoyA"), ("خون\u{200c}بهای", "xunbahAye1"),
    ("حکم\u{200c}فرما", "hokmfarmA"), ("حکم\u{200c}فرماست", "hokmfarmAst"),
    // the verses, songs and grammar notes of «مجموعه مقاله‌ها» (samad-34), by the printed pages
    ("خویا", "xoyA"), ("خویلولارا", "xoylulArA"), ("یتیملرین", "yetimlarin"), ("قارنی", "qArni"), ("گلدی", "galdi"), ("گلیر", "galir"),
    ("دویا", "doyA"), ("مینیب", "minib"), ("آتینا", "?AtinA"), ("چؤرک", "Corak"), ("یئنیب", "yenib"), ("یوزآلتین", "yuzAltin"),
    ("یوزآلتینا", "yuzAltinA"), ("راستابازارلار", "rAstAbAzArlAr"), ("عمواوغلوی", "?amu?oqluye1"), ("عمواوغلوست", "?amu?oqlust"),
    ("عمواوغلودور", "?amu?oqludur"), ("باققال", "bAqqAl"), ("چیراق", "CirAq"), ("قویدو", "qoydu"), ("قویدوم", "qoydum"), ("کاسیب", "kAsib"),
    ("باخدی", "bAxdi"), ("جانیمدا", "jAnimdA"), ("ائتمه", "?etma"), ("ائتمک", "?etmak"), ("ائتمیش", "?etmiS"), ("ائتدی", "?etdi"),
    ("آراسیندا", "?ArAsindA"), ("شهرده", "Saharda"), ("یئرلرده", "yerlarda"), ("یئرلرین", "yerlarin"), ("یئرده", "yerda"), ("یئره", "yera"),
    ("یئری", "yeri"), ("قیرقین", "qirqin"), ("ایگیدلرین", "?igidlarin"), ("یاخالاییب", "yAxAlAyib"), ("آلسام", "?AlsAm"), ("عاییب", "?Ayib"),
    ("اولماز", "?olmAz"), ("نه\u{200c}دی", "nadi"), ("قوینوندا", "qoynundA"), ("گیزله\u{200c}تیرسن", "gizladirsan"),
    ("ایگله\u{200c}دیگیم", "?igladigim"), ("اوتاغینا", "?otAqinA"), ("ایسته\u{200c}رم", "?istaram"), ("دوستلوق", "dostluq"), ("سینه\u{200c}ن", "sinan"),
    ("یورقان", "yorqAn"), ("ممه\u{200c}ن", "maman"), ("یاسدیق", "yAsdiq"), ("عاشیغینام", "?ASiqinAm"), ("یوخلا", "yuxlA"), ("باغریمین", "bAqrimin"),
    ("اوخلا", "?oxlA"), ("ئولدورمه", "?oldurma"), ("ساخلا", "sAxlA"), ("گوناهکاری", "gunAhkAri"), ("دوشسه", "duSsa"), ("نئلر", "neylar"),
    ("ناخداسسی", "nAxodAsesi"), ("ائیله\u{200c}دیم", "?eyladim"), ("ائیله\u{200c}میش", "?eylamiS"), ("قیرآتیم", "qirAtim"), ("میدانا", "meydAnA"),
    ("دلیلرین", "dalilarin"), ("گوجونو", "gujunu"), ("بویانسین", "boyAnsin"), ("اییلمز", "?ayilmaz"), ("یاغی\u{200c}یا", "yAqiyA"), ("مردین", "mardin"),
    ("اسگیک", "?asgik"), ("باشیندان", "bASindAn"), ("نعره\u{200c}لر", "na?ralar"), ("چکره\u{200c}م", "Cakaram"), ("دونیادا", "dunyAdA"),
    ("گؤستره\u{200c}رم", "gostararam"), ("دوشمانا", "duSmAnA"), ("دئیه\u{200c}رلر", "deyarlar"), ("لشین", "laSin"), ("یاخشی\u{200c}نین", "yAxSinin"),
    ("قیبله\u{200c}سینه", "qiblasina"), ("باشینا", "bASinA"), ("باغلار", "bAqlAr"), ("زولفون", "zulfun"), ("بولبول", "bulbul"), ("قالدی", "qAldi"),
    ("یاسدی", "yAsdi"), ("باسدی", "bAsdi"), ("دوققوز", "doqquz"), ("رقیبدن", "raqibdan"), ("جامالین", "jAmAlin"), ("ذره\u{200c}سی", "zarrasi"),
    ("مارال", "mArAl"), ("آزدی", "?Azdi"), ("اووچو", "?ovCu"), ("یاریم", "yArim"), ("ئولمه\u{200c}رم", "?olmaram"), ("عاشیغام", "?ASiqAm"),
    ("باغچالار", "bAqCAlAr"), ("ئوتمز", "?otmaz"), ("سارالسین", "sArAlsin"), ("یئمیش", "yemiS"), ("باغرینی", "bAqrini"), ("آغزی", "?Aqzi"),
    ("لبیندن", "labindan"), ("غنچه\u{200c}نی", "qonCani"), ("گلشنده", "golSanda"), ("نازیکلیگی", "nAzikligi"), ("لطفیله", "lutfila"),
    ("کؤلگه\u{200c}سی", "kolgasi"), ("طرحین", "tarhin"), ("گؤتورموش", "goturmuS"), ("عکسیندن", "?aksindan"), ("اونون", "?onun"), ("اوندان", "?ondAn"),
    ("اوغورلامیش", "?oqurlAmiS"), ("اویور", "?uyur"), ("زلفینده", "zolfinda"), ("ایچمیش", "?iCmiS"), ("لبلریندن", "lablarindan"), ("بولمش", "bolmuS"),
    ("شانه\u{200c}دن", "SAnadan"), ("سالمیش", "sAlmiS"), ("قیلین", "qilin"), ("سببدن", "sababdan"), ("اولموش", "?olmuS"), ("اودی", "?odi"),
    ("تؤکمکده", "tokmakda"), ("ایکن", "?ikan"), ("تؤکمه\u{200c}دین", "tokmadin"), ("قیلدیلار", "qildilAr"), ("ایشیگین", "?iSigin"), ("عشقین", "?eSqin"),
    ("حسنین", "hosnin"), ("حسنینه", "hosnina"), ("کیمسه", "kimsa"), ("اولمادی", "?olmAdi"), ("گلمه\u{200c}دی", "galmadi"), ("تختینه", "taxtina"),
    ("دوشمه\u{200c}دی", "duSmadi"), ("عالمده", "?Alamda"), ("چکدی", "Cakdi"), ("چشمینه", "CaSmina"), ("گؤرمه\u{200c}دن", "gormadan"),
    ("دوشدی", "duSdi"), ("داغدر", "dAqdur"), ("حلقه\u{200c}لنمیش", "halqalanmiS"), ("زلفنیز", "zolfuniz"), ("رخسارین", "roxsArin"), ("بنزر", "banzar"),
    ("یاتمیش", "yAtmiS"), ("دورور", "durur"), ("ساناسان", "sAnAsAn"), ("حیوانین", "heyvAnin"), ("خطین", "xattin"), ("یوزین", "yuzin"),
    ("قیلمادی", "qilmAdi"), ("مطلقدر", "motlaqdur"), ("گلمز", "galmaz"), ("اولدی", "?oldi"), ("گؤروکن", "goruknan"), ("منیم", "manim"),
    ("باشیمدان", "bASimdAn"), ("شاخدی", "SAxdi"), ("سولار", "sulAr"), ("اتکلریمدن", "?ataklarimdan"), ("اوزاخدان", "?uzAxdAn"),
    ("اوغوللار", "?oqullAr"), ("آپارسینلار", "?ApArsinlAr"), ("سلامیمی", "salAmimi"), ("سنله", "sanla"), ("گئجه\u{200c}سی", "gejasi"),
    ("ائده\u{200c}ردیم", "?edardim"), ("قیزدان", "qizdAn"), ("گؤزل\u{200c}راخدی", "gozalrAxdi"), ("گؤزل\u{200c}راخیدی", "gozalrAxidi"),
    ("هاممی\u{200c}دان", "hAmmidAn"), ("هامیدان", "hAmidAn"), ("بیردن", "birdan"), ("بیره", "bira"), ("گئج", "gej"), ("بئواخ", "bevAx"),
    ("اول\u{200c}مینجی", "?avvalminji"), ("ایکی\u{200c}مینجی", "?ikiminji"), ("أوچی\u{200c}مینجی", "?uCiminji"), ("بوللی", "bolli"), ("بونجا", "bunjA"),
    ("آغلاما", "?AqlAmA"), ("داغلاما", "dAqlAmA"), ("أوره\u{200c}گون", "?uragun"), ("گلمه\u{200c}دون", "galmadun"), ("بئله\u{200c}کی", "belaki"),
    ("ایچون", "?iCun"), ("آخیرینا", "?AxirinA"), ("گتیریلیر", "gatirilir"), ("عوضلیک", "?avazlik"), ("ایدین", "?idin"), ("ایدیک", "?idik"),
    ("ایدیز", "?idiz"), ("ایدیلر", "?idilar"), ("یئمک", "yemak"), ("یئماق", "yemAq"), ("گلیرم", "galiram"), ("گلیرسن", "galirsan"),
    ("گلیریک", "galirik"), ("گلیرسیز", "galirsiz"), ("گلیرسوز", "galirsuz"), ("گلیرلر", "galirlar"), ("گلیردیم", "galirdim"), ("گلیردین", "galirdin"),
    ("گلیردیک", "galirdik"), ("گلیردیز", "galirdiz"), ("گلیردیلر", "galirdilar"), ("قوناخلار", "qonAxlAr"), ("ده\u{200c}دیلر", "dadilar"),
    ("دده\u{200c}م", "dadam"), ("ده\u{200c}دی", "dadi"), ("گلده\u{200c}دیلر", "galdadilar"), ("گئتدی", "getdi"), ("وور", "vur"), ("بوواخ", "buvAx"),
    ("دونن", "dunan"), ("ننهم", "nanam"), ("مصحف", "moshaf"), ("اضحی", "?azhA"), ("پیف", "pif"), ("صندوقخانه", "sanduqxAne"), ("صندوق\u{200c}خانه", "sanduqxAne"), ("صندوقخانه\u{200c}ای", "sanduqxAneyi"), ("صندوق\u{200c}خانه\u{200c}ای", "sanduqxAneyi"),
    ("اکبیری", "?ekbiri"), ("ازمابهتران", "?azmAbehtarAn"), ("سقائک", "saqqA?ak"), ("دخیلتم", "daxiletam"), ("آذربایجانند", "?AzarbAyjAnand"), ("واغلت", "vAqalt"), ("هشلهف", "haSalhaf"), ("هکماواری\u{200c}ها", "hokmAvArihA"), ("میقیردیش", "miqirdiS"), ("نرمنرم", "narmnarm"), ("فوجفوج", "fojfoj"), ("تاپتاپ", "tAptAp"), ("قاهقاه", "qAhqAh"), ("پ\u{064e}رپ\u{064e}ر", "parpar"),
    ("قر و غمزه\u{200c}ی", "qer ?o qamzeye"), ("قر و غمزهی", "qer ?o qamzeye"), ("سیدالشهدائی", "seyyedoSSohadA?i"), ("سیدالشهدایی", "seyyedoSSohadAyi"), ("کبلا", "kablA"), ("دهطبقه\u{200c}ی", "dahtabaqeye"), ("دهطبقه", "dahtabaqe"), ("برهکباب", "barrekabAb"), ("دلورودهات", "delorudehAt"), ("خانهایند", "xAneand"), ("میااوو", "miyAu"), ("میاووو", "miyAu"), ("لمیدند", "lamidand"), ("می لمیدند", "milamidand"), ("می\u{200c}لمیدند", "milamidand"), ("شوهرامون", "SoharAmun"), ("چستک\u{200c}هایش", "CostakhAyaS"), ("برقبرق", "barq barq"), ("سه\u{200c}گرهش", "segerehaS"), ("سوراخسنبه", "surAxsombe"), ("سوراخسنبه\u{200c}ها", "surAxsombehA"), ("سوراخسنبه\u{200c}های", "surAxsombehAye"), ("سوراخسنبه\u{200c}ای", "surAxsombeyi"), ("بزنبشکنی", "bezanbeSkani"), ("بیرونروش", "birunraveS"), ("گردشکنان", "gardeSkonAn"), ("کبرهبسته", "kabrebaste"),
    ("یئریدی", "yeridi"), ("جیتدان", "jitdAn"), ("ووردو", "vurdu"), ("ناققا", "nAqqA"), ("مئشه", "meSe"), ("میرزالار", "mirzAlAr"), ("ایدرلردی", "?edarlardi"), ("اولماق", "?olmAq"), ("بارماغی", "barmAqi"), ("اورمازدی", "?urmAzdi"), ("پیچاقلار", "piCAqlAr"), ("اتیمه", "?atima"), ("یئریکله\u{200c}ییب", "yeriklayib"), ("نجه\u{200c}سن", "nejasan"),
    ("جیبیمده", "jibimda"), ("باشلادیم", "bASlAdim"), ("گیردهکان", "girdakAn"), ("گونونده", "gununda"), ("دوربونونده", "durbununda"), ("شاققیلی", "SAqqili"), ("قیشلاغیم\u{200c}دی", "qiSlAqimdi"), ("قویماغیم\u{200c}دی", "qoymAqimdi"), ("وورمازدی", "vurmAzdi"), ("درهده", "darada"), ("اندیردی", "?endirdi"), ("قوتوسو", "qutusu"),
    ("ائشیت", "?eSit"), ("ائشیتدیم", "?eSitdim"), ("اوش", "?uS"), ("اتک", "?atak"), ("گولله", "gulla"),
    ("بنزه\u{200c}ییر", "banzayir"), ("دگیرمانی", "dayirmAni"), ("ائتسه", "?etsa"), ("شکره", "Sakara"), ("کتدی", "katdi"),
];

const ALWAYS_EZAFE: &[&str] = &["علیه"];
/// Letter abbreviations the G2P reads as nonsense (none listed now).
const INITIALS: &[&str] = &[];
const EZAFE_PRONE: &[&str] = &["ستم", "نوع", "ضلع", "فرع"];
const EZAFE_STOP: &[&str] = &[
    "و", "را", "که", "از", "در", "به", "با", "تا", "یا", "است", "نیست", "بود", "شد", "شده", "می", "نمی", "هم", "نیز", "بر", "بی", "چون", "اما", "ولی", "اگر", "آنکه", "هیچ", "نه", "هر", "چه", "پس", "بلکه",
];

fn mode_is_farsi() -> bool {
    !crate::vocab::is_finglish() && !source_is_dutch()
}

fn ezafe_after_ain(w: &str) -> String {
    let w = sub(r"^(.+?[uoAi])(?:ye1?|e)\?e(1?)$", r"\1?e\2", w);
    // «مدافع آن», «منابع غنی»: the model writes the ezafe twice, before and after the ع (modAfeye1?e)
    let w = sub(r"^(.+?[^aeiouA])e(?:ye1?|1)\?e(1?)$", r"\1e?e\2", &w);
    let w = sub(r"^(.+?[^aeiouA])e1\?ye(1?)$", r"\1e?e\2", &w);
    // An ezafe written inside the word, before its ع/ء: «تداعی» tadAye1?iye, «مطبوعات» matbuye1?Ate
    let w = sub(r"^(.+?[aeiouA])ye1\?(.+)$", r"\1?\2", &w);
    // …or with the ع last: «توزیع» toziye1?, «منابع» manAbe1? (the ezafe then goes after the ع)
    let w = sub(r"^(.+?)ye1\?$", r"\1?e1", &w);
    sub(r"^(.+?[^y])e1\?$", r"\1e?e1", &w)
}


fn mikon_fixed(w: &str) -> String {
    sub(r"^(ne)?mikan(am|i|ad|im|id|and)$", r"\1mikon\2", w)
}


fn has_vowel(p: &str) -> bool {
    p.chars().any(|c| "aeoiuA".contains(c))
}

fn ends_any(s: &str, e: &[&str]) -> bool {
    e.iter().any(|x| s.ends_with(x))
}

type LexiconEntryList = (Vec<(String, String)>, Option<fancy_regex::Regex>);

pub struct LexiconG2P {
    pub base: OnnxG2P,
    lexicon: Mutex<LexiconEntryList>,
    last_user: Mutex<Option<Vec<(String, String)>>>,
    plain: Mutex<HashMap<String, String>>,
    memo: Mutex<HashMap<(String, bool), String>>,
    marked_memo: Mutex<HashMap<String, String>>,
}

fn ipa_dictionary_key(word: &str) -> String {
    let trimmed = word.trim().trim_matches(|c: char| "«»()[]{}،؛:.!?؟\"'-–—".contains(c));
    trimmed.chars().filter_map(|ch| match ch {
        'ي' | 'ى' => Some('ی'),
        'ك' => Some('ک'),
        '\u{200c}' | '\u{0640}' | '\u{064b}'..='\u{0655}' | '\u{0670}' => None,
        ch => Some(ch),
    }).collect()
}

fn ipa_dictionary_rescue(word: &str) -> Option<&'static str> {
    type Entries = HashMap<&'static str, &'static str>;
    type Aliases = HashMap<String, Option<&'static str>>;
    static DICT: std::sync::OnceLock<(Entries, Aliases)> = std::sync::OnceLock::new();
    let (entries, aliases) = DICT.get_or_init(|| {
        let entries: Entries = include_str!("ipa_dict.tsv").lines()
            .filter_map(|line| line.split_once('\t'))
            .collect();
        let mut aliases = Aliases::new();
        for (&word, &pronunciation) in &entries {
            // Light spelling normalization can merge distinct entries.
            // Keep an alias only when every matching spelling agrees.
            aliases.entry(ipa_dictionary_key(word))
                .and_modify(|stored| {
                    if *stored != Some(pronunciation) {
                        *stored = None;
                    }
                })
                .or_insert(Some(pronunciation));
        }
        (entries, aliases)
    });
    entries.get(word).copied()
        .or_else(|| aliases.get(&ipa_dictionary_key(word)).copied().flatten())
        .or_else(|| kaamel_dict_lookup(word))
}

fn kaamel_dict() -> &'static HashMap<String, String> {
    static KAAMEL: std::sync::OnceLock<HashMap<String, String>> = std::sync::OnceLock::new();
    KAAMEL.get_or_init(|| {
        use std::io::Read;
        let bytes = include_bytes!("kaamel_dict.zip");
        let mut text = String::new();
        if let Ok(mut arc) = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..]))
            && let Ok(mut f) = arc.by_index(0) {
            let _ = f.read_to_string(&mut text);
        }
        let mut m = HashMap::with_capacity(115_000);
        for line in text.lines() {
            if let Some((w, ph)) = line.split_once('\t') {
                m.insert(w.to_string(), ph.to_string());
            }
        }
        m
    })
}

/// Whether the big dictionary has the word, exactly as written
pub fn is_dictionary_word(word: &str) -> bool {
    kaamel_dict().contains_key(word)
}

/// Look up a word's phoneme string in the bundled offline Persian dictionaries.
pub fn lookup_phonemes(word: &str) -> Option<&'static str> {
    let w = word.trim();
    if w.is_empty() { None } else { ipa_dictionary_rescue(w) }
}

/// Convert internal phoneme symbols (e.g. `?AbAdi`, `manteqi`) to a reader-friendly Latin guide.
pub fn readable_pronunciation(ph: &str) -> String {
    let mut out = String::with_capacity(ph.len() + 8);
    for (i, ch) in ph.chars().enumerate() {
        match ch {
            'A' => out.push('ā'),
            'S' => out.push_str("sh"),
            'C' => out.push_str("ch"),
            'Z' | ';' => out.push_str("zh"),
            'q' => out.push_str("gh"),
            'x' => out.push_str("kh"),
            '?' => {
                if i > 0 { out.push('\''); }
            }
            _ => out.push(ch),
        }
    }
    out
}

fn kaamel_dict_lookup(word: &str) -> Option<&'static str> {
    let map = kaamel_dict();
    map.get(word).map(|s| s.as_str())
        .or_else(|| map.get(&ipa_dictionary_key(word)).map(|s| s.as_str()))
}

fn word_has_ezafe_tail(w_raw: &str, p: &str) -> bool {
    if p.ends_with('1') || !p.ends_with('e') {
        return false;
    }
    let trimmed = w_raw.trim_matches(|c: char| {
        !('\u{0621}'..='\u{06cc}').contains(&c) && c != '\u{200c}' && !('\u{064b}'..='\u{0655}').contains(&c) && c != '\u{0670}'
    });
    if trimmed.is_empty() {
        return false;
    }
    let base: String = trimmed.chars().filter(|c| !('\u{064b}'..='\u{0655}').contains(c) && *c != '\u{0670}').collect();
    if matches!(base.as_str(), "و" | "نه" | "که" | "چه" | "بله" | "آره" | "به" | "سه") {
        return false;
    }
    if trimmed.ends_with(['\u{0650}', '\u{0654}', 'ۀ']) || trimmed.ends_with("\u{200c}ی") {
        return true;
    }
    if (base.ends_with("ای") || base.ends_with("وی")) && p.ends_with("ye") {
        return true;
    }
    !base.ends_with(['ه', 'ۀ', 'ة', 'ی', 'ا', 'و'])
}

fn mark_internal_ezafe(word: &str, ph: &str) -> String {
    let ws = split_ws(word);
    let mut ps: Vec<String> = split_ws(ph).into_iter().map(|s| s.to_string()).collect();
    if ws.len() >= 2 && ws.len() == ps.len() {
        for k in 0..ws.len() - 1 {
            if !EZAFE_STOP.contains(&core(ws[k + 1]).as_str()) && word_has_ezafe_tail(ws[k], &ps[k]) {
                ps[k].push('1');
            }
        }
        return ps.join(" ");
    }
    ph.to_string()
}

fn builtin_lexicon_entries() -> &'static Vec<(String, String)> {
    static BUILTIN: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    BUILTIN.get_or_init(|| {
        let mut out: Vec<(String, String)> = Vec::new();
        let mut idx_by_word: HashMap<String, usize> = HashMap::new();
        for (a, b) in BUILTIN_LEXICON.iter().chain(GENERAL_LEXICON).chain(RUST_LEXICON) {
            let word = repair_default(a);
            let ph = mark_internal_ezafe(&word, &pronounce(b.trim_end_matches('1')));
            if !word.is_empty() && !ph.is_empty() {
                if let Some(&idx) = idx_by_word.get(&word) {
                    out[idx].1 = ph;
                } else {
                    idx_by_word.insert(word.clone(), out.len());
                    out.push((word, ph));
                }
            }
        }
        // The neural G2P inserts a vowel into these consonant clusters once a suffix is attached
        // (سقفی read "saghafi"), so cover the common suffixed forms of each stem too.
        for (stem, ph) in INFLECTED_STEMS {
            for (suffix, ph_suffix) in [("ی", "i"), ("یِ", "iye"), ("ها", "hA"), ("‌ها", "hA"), ("های", "hAye"), ("‌های", "hAye"), ("ان", "An"), ("ش", "aS")] {
                let word = repair_default(&format!("{stem}{suffix}"));
                if !idx_by_word.contains_key(&word) {
                    idx_by_word.insert(word.clone(), out.len());
                    out.push((word, pronounce(&format!("{ph}{ph_suffix}"))));
                }
            }
        }
        out
    })
}

// Cries, calls and the sounds of animals, as stories have them: alone, the model stammers or guesses («آخ» akhe,
// «آهای» aha). In a sentence it reads a stand-in in their place («ای», or «آواز» for the sounds that are nouns and may
// take an ezafe), and the cry's own sound goes there. They are not in the word list: a listed word cuts the sentence
// in two, and the words beside it were then read differently («عزراییل سرخ‌بال», «بز ریشوی», «و هی»).
// (word without half-spaces, sound, stand-in)
const CRIES: &[(&str, &str, &str)] = &[("آخ", "?Ax", "ای"), ("بهبه", "bahbah", "ای"), ("نچ", "noC", "ای"), ("نچنچ", "noCnoC", "ای"),
    ("چخه", "Cexe", "ای"), ("اه", "?ah", "ای"), ("آهای", "?AhAy", "ای"), ("اوهوی", "?ohoy", "ای"), ("ایوای", "?eyvAy", "ای"),
    ("وایوای", "vAyvAy", "ای"), ("وایهای", "vAyhAy", "بابا"), ("ووی", "vuy", "ای"), ("ماشاءالله", "mASAllAh", "ای"), ("انشاءالله", "?enSAllAh", "ای"),
    // (Arabic phrases, said as one word: `speech_clean` ties their words together)
    ("انشاالله", "?enSAllAh", "ای"), ("بسمالله", "besmellAh", "ای"), ("بسماللهالرحمنالرحیم", "besmellAherrahmAnerrahim", "ای"),
    ("الحمدلله", "?alhamdolellAh", "ای"), ("ربالعالمین", "rabbel?Alamin", "ای"), ("لاالهالاالله", "lA?elAha?ellallAh", "ای"),
    ("اللهاکبر", "?allAho?akbar", "ای"), ("سبحانالله", "sobhAnallAh", "ای"), ("استغفرالله", "?astaqforellAh", "ای"),
    ("علیهالسلام", "?aleyhessalAm", "ای"), ("علیهاالسلام", "?aleyhAssalAm", "ای"), ("علیهمالسلام", "?aleyhemossalAm", "ای"),
    ("صلیاللهعلیه", "sallallAho?aleyh", "ای"), ("وآلهوسلم", "va?Alehivasallam", "ای"), ("رضیاللهعنه", "raziyallAho?anh", "ای"),
    ("بارکالله", "bArikallAh", "ای"), ("میو", "miyu", "آواز"), ("میومیو", "miyumiyu", "آواز"), ("خشخش", "xeSxeS", "آواز"),
    ("هوهو", "huhu", "آواز"), ("واقواق", "vAqvAq", "آواز")];

/// The cry each of `words` is, if it is one: its sound and stand-in. «به به!» is two words.
fn cries(words: &[String]) -> Vec<Option<(&'static str, &'static str)>> {
    let bare: Vec<String> = words.iter().map(|w| core(w).replace('\u{200c}', "")).collect();
    let open = |k: usize| !words[k].ends_with(['.', '،', '؛', ':', '!', '؟', '…', ')', '»', '«']);
    let pair = |k: usize| bare[k] == "به" && bare.get(k + 1).is_some_and(|w| w == "به") && open(k);
    (0..words.len()).map(|i| {
        if pair(i) || i > 0 && pair(i - 1) {
            return Some(("bah", "ای"));
        }
        CRIES.iter().find(|x| x.0 == bare[i]).map(|x| (x.1, x.2))
    }).collect()
}

/// Each cry's sound where its word was read, in `ph`, the reading of `words`; None when one was not read on its own
fn put_cries(words: &[String], cried: &[Option<(&str, &str)>], ph: &str) -> Option<String> {
    let mut phw: Vec<String> = split_ws(ph).iter().map(|s| s.to_string()).collect();
    let pairs = align_words(words, &phw);
    for (i, cry) in cried.iter().enumerate() {
        let Some((sound, stand)) = *cry else { continue };
        let &(_, j) = pairs.iter().find(|p| p.0 == i)?;
        phw[j] = if stand == "آواز" { crate::readings::keep_ezafe(&phw[j], sound) } else { sound.to_string() };
    }
    Some(phw.join(" "))
}

// Some listed words came out several ways on one page: fix them with their suffixes.
const INFLECTED_STEMS: &[(&str, &str)] = &[("سقف", "saqf"), ("ضدانقلاب", "zedde?enqelAb"), ("ضد‌انقلاب", "zedde?enqelAb")];

impl LexiconG2P {
    pub fn new(base: OnnxG2P) -> Self {
        LexiconG2P {
            base,
            lexicon: Mutex::new((Vec::new(), None)),
            last_user: Mutex::new(None),
            plain: Mutex::new(HashMap::new()),
            memo: Mutex::new(HashMap::new()),
            marked_memo: Mutex::new(HashMap::new()),
        }
    }

    pub fn clear_caches(&self) {
        for ((mut k, _), mut v) in self.memo.lock().unwrap_or_else(|e| e.into_inner()).drain() {
            crate::ffi::wipe::string(&mut k);
            crate::ffi::wipe::string(&mut v);
        }
        for (mut k, mut v) in self.marked_memo.lock().unwrap_or_else(|e| e.into_inner()).drain() {
            crate::ffi::wipe::string(&mut k);
            crate::ffi::wipe::string(&mut v);
        }
        for (mut k, mut v) in self.plain.lock().unwrap_or_else(|e| e.into_inner()).drain() {
            crate::ffi::wipe::string(&mut k);
            crate::ffi::wipe::string(&mut v);
        }
        self.base.clear_memo();
    }

    /// Clears all cached pronunciations AND scrubs the in-memory user pronunciation dictionary
    /// (reloaded from the encrypted vault on next unlock).
    pub fn clear_all(&self) {
        self.clear_caches();
        let mut lex = self.lexicon.lock().unwrap_or_else(|e| e.into_inner());
        for (mut w, mut p) in lex.0.drain(..) {
            crate::ffi::wipe::string(&mut w);
            crate::ffi::wipe::string(&mut p);
        }
        lex.1 = None;
        if let Some(mut last) = self.last_user.lock().unwrap_or_else(|e| e.into_inner()).take() {
            for (mut w, mut p) in last.drain(..) {
                crate::ffi::wipe::string(&mut w);
                crate::ffi::wipe::string(&mut p);
            }
        }
    }

    pub fn spelling_phonemes(&self, spelling: &str) -> R {
        let spelling = strip(spelling);
        if spelling.is_empty() {
            return Ok(String::new());
        }
        // If user typed a single Latin vowel letter (a/e/o) right after a Persian letter (e.g. «دeهی», «دeه», «ببoرد»),
        // treat it as the Persian vowel mark (َ / ِ / ُ) as long as there are no 2+ consecutive ASCII letters (real English words).
        let mixed_owned: String;
        let spelling = if spelling.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c))
            && spelling.chars().any(|c| matches!(c, 'a' | 'e' | 'o' | 'A' | 'E' | 'O'))
            && !search(r"[A-Za-z]{2}", spelling)
        {
            let mut out = String::with_capacity(spelling.len() + 4);
            let mut prev_fa = false;
            for ch in spelling.chars() {
                if prev_fa && matches!(ch, 'a' | 'e' | 'o' | 'A' | 'E' | 'O') {
                    out.push(match ch.to_ascii_lowercase() {
                        'a' => '\u{064e}',
                        'e' => '\u{0650}',
                        _ => '\u{064f}',
                    });
                    prev_fa = false;
                } else {
                    prev_fa = ('\u{0600}'..='\u{06ff}').contains(&ch) && !('\u{064b}'..='\u{0655}').contains(&ch);
                    out.push(ch);
                }
            }
            mixed_owned = out;
            mixed_owned.as_str()
        } else {
            spelling
        };
        // 1) User-typed Finglish pronunciation (e.g. "mobtani", "boresh", "shekl giri", or with accents "âzâdi")
        let latin = crate::phon::plain_latin(spelling);
        if crate::phon::is_plain_finglish_spelling(&latin) {
            return Ok(crate::phon::finglish_to_phonemes(&latin));
        }
        // 2) Built-in internal Parsigo phoneme code (contains uppercase A/S/C/?/;)
        if search(PHONEME_WORD, &spelling.replace(' ', "")) {
            return Ok(pronounce(spelling));
        }
        // 3) Persian spelling WITH vowel marks (َ ِ ُ ْ ّ ً ٌ ٍ ٓ ٔ ٰ): merge user's explicit marks onto base G2P
        //    so marking even 1 letter (e.g. "بُرش" or "مُبتنی" or "اَشکال") keeps all other vowels natural!
        if search(r"[ً-ٕ\u{0670}]", spelling) {
            let mut out_words = Vec::new();
            for w in split_ws(spelling) {
                let plain: String = w.chars().filter(|c| !('\u{064b}'..='\u{0655}').contains(c) && *c != '\u{0670}').collect();
                let base_ph = if !plain.is_empty() {
                    let p = self.base_checked(&repair_default(&plain)).unwrap_or_default();
                    if plain == "ده\u{200c}ای" && p == "deh ?ey" { "dehi".to_string() } else { p }
                } else {
                    String::new()
                };
                let base_joined = base_ph.replace(' ', "");
                let base_one = base_joined.as_str();
                let merged = if !base_one.is_empty() {
                    crate::phon::apply_user_marks(w, base_one)
                } else {
                    pronounce_word(w)
                };
                if !merged.is_empty() {
                    out_words.push(merged);
                }
            }
            if !out_words.is_empty() {
                return Ok(out_words.join(" "));
            }
            return Ok(pronounce(spelling));
        }
        if let Some(p) = self.plain.lock().unwrap().get(spelling) {
            return Ok(p.clone());
        }
        let cleaned = repair_default(spelling);
        let explicit_ezafe = cleaned.ends_with(['\u{0650}', '\u{0654}']) || cleaned.ends_with("\u{200c}ی");
        let p = if !cleaned.contains(' ')
            && let Some((_, ph)) = builtin_lexicon_entries().iter().find(|(w, _)| *w == cleaned)
        {
            if explicit_ezafe { ph.clone() } else { ph.trim_end_matches('1').to_string() }
        } else {
            let raw = self.phonemise_marked(&cleaned, explicit_ezafe)?;
            if explicit_ezafe { raw } else { raw.trim_end_matches('1').to_string() }
        };
        self.plain.lock().unwrap().insert(spelling.to_string(), p.clone());
        Ok(p)
    }

    pub fn set_lexicon(&self, user: &[(String, String)]) {
        // Normalize keys first so Arabic/Persian duplicates resolve deterministically (newer/normalized wins).
        let mut norm_map: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
        for (w, s) in user {
            let clean_w = repair_default(w.trim().trim_matches(|c: char| "«»()[]{}،؛:.!?؟\"'-–—".contains(c)));
            if !clean_w.is_empty() {
                norm_map.insert(clean_w, s.clone());
            }
        }
        let sorted_user: Vec<(String, String)> = norm_map.into_iter().collect();
        {
            let last = self.last_user.lock().unwrap();
            if last.as_deref() == Some(sorted_user.as_slice()) {
                return;
            }
        }
        let mut lex: Vec<(String, String)> = builtin_lexicon_entries().clone();
        let mut idx_by_word: HashMap<String, usize> = lex.iter().enumerate().map(|(i, (w, _))| (w.clone(), i)).collect();
        let user_explicit: std::collections::HashSet<String> = sorted_user.iter().map(|(w, _)| w.clone()).collect();
        for (clean_w, s) in &sorted_user {
            let ph = mark_internal_ezafe(clean_w, &self.spelling_phonemes(s).unwrap_or_default());
            if ph.is_empty() {
                continue;
            }
            if let Some(&idx) = idx_by_word.get(clean_w) {
                lex[idx].1 = ph.clone();
            } else {
                idx_by_word.insert(clean_w.clone(), lex.len());
                lex.push((clean_w.clone(), ph.clone()));
            }
            // Auto-cover ezafe forms for user-taught single Persian words, overwriting built-in ezafe
            // entries unless the user explicitly taught that ezafe key themselves.
            let plain_single = !clean_w.contains(' ')
                && !clean_w.ends_with(['\u{0650}', '\u{0654}'])
                && !clean_w.ends_with("\u{200c}ی")
                && clean_w.chars().last().is_some_and(|c| ('\u{0621}'..='\u{06cc}').contains(&c));
            if plain_single && !ph.ends_with('1') {
                let mut variants: Vec<(String, String)> = Vec::new();
                if clean_w.ends_with('ه') {
                    let eph = if ph.ends_with('e') { format!("{ph}ye") } else { format!("{ph}e") };
                    if ph.ends_with('h') {
                        variants.push((format!("{clean_w}\u{0650}"), eph.clone()));
                    }
                    variants.push((format!("{clean_w}\u{200c}ی"), eph.clone()));
                    variants.push((format!("{clean_w}\u{0654}"), eph));
                } else if clean_w.ends_with(['ا', 'و']) {
                    variants.push((format!("{clean_w}ی"), format!("{ph}ye")));
                } else if clean_w.ends_with('ی') {
                    let eph = if ph.ends_with('i') { format!("{ph}ye") } else if !ph.ends_with('e') { format!("{ph}e") } else { ph.clone() };
                    variants.push((format!("{clean_w}\u{0650}"), eph));
                } else if !ph.ends_with('e') {
                    variants.push((format!("{clean_w}\u{0650}"), format!("{ph}e")));
                } else {
                    variants.push((format!("{clean_w}\u{0650}"), ph.clone()));
                }
                for (ew, eph) in variants {
                    if user_explicit.contains(&ew) {
                        continue;
                    }
                    if let Some(&idx) = idx_by_word.get(&ew) {
                        lex[idx].1 = eph;
                    } else {
                        idx_by_word.insert(ew.clone(), lex.len());
                        lex.push((ew, eph));
                    }
                }
            }
        }
        let mut cur = self.lexicon.lock().unwrap_or_else(|e| e.into_inner());
        if lex != cur.0 {
            let mut words: Vec<&String> = lex.iter().map(|x| &x.0).collect();
            words.sort_by_key(|b| std::cmp::Reverse(len(b)));
            let re = if words.is_empty() {
                None
            } else {
                let mut alt = words.iter().map(|w| fancy_regex::escape(w).into_owned()).collect::<Vec<_>>().join("|");
                let mut pat = format!("(?<![\\w\u{200c}\u{064b}-\u{0655}\u{0670}])({alt})(?![\\w\u{200c}\u{064b}-\u{0655}\u{0670}])");
                let compiled = fancy_regex::Regex::new(&pat).ok();
                crate::ffi::wipe::string(&mut alt);
                crate::ffi::wipe::string(&mut pat);
                compiled
            };
            *cur = (lex, re);
            self.clear_caches();
        }
        *self.last_user.lock().unwrap_or_else(|e| e.into_inner()) = Some(sorted_user);
    }

    /// Whether the user has set this word's sound (including auto-generated ezafe variants and words in user-taught phrases)
    pub(crate) fn taught(&self, word: &str) -> bool {
        fn base_of(s: &str) -> &str {
            let s = s.trim_end_matches(['\u{0650}', '\u{0654}']);
            s.strip_suffix("\u{200c}ی").unwrap_or(s)
        }
        let wb = base_of(word);
        self.last_user.lock().unwrap().iter().flatten().any(|(w, _)| {
            let clean = repair_default(w.trim().trim_matches(|c: char| "«»()[]{}،؛:.!?؟\"'-–—".contains(c)));
            clean == word
                || (!clean.contains(' ') && base_of(&clean) == wb && !wb.is_empty())
                || (clean.contains(' ') && clean.split_whitespace().any(|part| part == word || base_of(part) == wb))
        })
    }

    pub fn phonemise(&self, text: &str, keep_ezafe: bool) -> R {
        let mode = if crate::vocab::is_finglish() { "fg|" } else if source_is_dutch() { "nl|" } else { "" };
        let key = (if mode.is_empty() { text.to_string() } else { format!("{mode}{text}") }, keep_ezafe);
        if let Some(p) = self.memo.lock().unwrap().get(&key) {
            return Ok(p.clone());
        }
        let r = self.phonemise_uncached(text, keep_ezafe)?;
        let mut m = self.memo.lock().unwrap();
        if m.len() > 20000 {
            m.clear();
        }
        m.insert(key, r.clone());
        Ok(r)
    }

    fn phonemise_uncached(&self, text: &str, keep_ezafe: bool) -> R {
        let text_norm = translate_map(&translate_map(text, YEH_KAF), HEH).replace('\u{0640}', "");
        let mut text = sub(r"ق\.\s?م\.?", "قبل از میلاد", &text_norm);
        text = sub(r"(?<![\w\u200c])نوار‌پیچ(?![\w\u200c])", "نوارپیچ", &text);
        // PDF text can use an Arabic yeh, a presentation form, or an extra half-space.
        // Match only the standalone pronoun so words such as ویژه keep their own vowels.
        text = sub(
            r"(?<![\w\u200c])وِ?\u200c?[یيى\uFEF1-\uFEF4\uFBFC-\uFBFF](ِ?)(?![\w\u200c])",
            r"وی\1",
            &text,
        );
        text = sub(r"([\u0600-\u06FF]{2,})ه\u200c(گی|گان|گانی)(?![\u0600-\u06FF])", "\\1\\2", &text);
        text = sub(r"(?<=[\u0600-\u06FF]ه) +(ی|ای|ایست)(?![\u0600-\u06FF\u200c])", "\u{200c}\\1", &text);
        // «دست کم ده نفر»: at least ("dastekam", one word)
        text = sub(r"(?<![\u0600-\u06FF\u200c])دست[ \u200c]کم(?=[،,]? [\u0600-\u06FF\d])(?! (آور|دار|ندار|داشت|نداشت|بود|است))", "دستکم", &text);
        // «نمی برد», «سری ها»: one word each, as the text of a book has it already (what is typed or pasted may not)
        text = sub(r"(?<![\u0600-\u06FF\u200c])نمی +(?=[ء-غف-يپچژکگی]{2})", "نمی\u{200c}", &text);
        text = sub(r"(?<=[ء-غف-يپچژکگی]{3}) +(ها|های|هایی|هایم|هایت|هایش|هایمان|هایتان|هایشان)(?![\u0600-\u06FF\u200c])", "\u{200c}\\1", &text);
        // Fix floating kasra (ezafe) preceded by space (e.g. "سلسه‌مراتب ِ" -> "سلسه‌مراتبِ", "حسانی ِ" -> "حسانیِ", "بسط‌وشرح ِ" -> "بسط‌وشرحِ")
        text = sub(r"(?<=[ء-غف-يپچژکگی])\s+ِ", "ِ", &text);
        // Fix tanwin glued directly to following Persian word (e.g. "مشخصاًفمینیستی" -> "مشخصاً فمینیستی")
        text = sub(r"(?<=[\u0600-\u06FF]اً)(?=[\u0600-\u06FF])", " ", &text);
        // Fix common OCR fused or split words
        text = sub(r"(?<![ء-غف-يپچژکگی\u200c])بسط[\u200c]?و[\u200c]?شرح(?![ء-غف-يپچژکگی\u200c])", "بسط و شرح", &text);
        text = sub(r"(?<![ء-غف-يپچژکگی\u200c])ح\s+کم(?![ء-غف-يپچژکگی\u200c])", "حکم", &text);
        text = sub(r"(?<![ء-غف-يپچژکگی\u200c])چسب\s+یده(?![ء-غف-يپچژکگی\u200c])", "چسبیده", &text);
        text = sub(r"(?<![ء-غف-يپچژکگی\u200c])ب\s+ب?یستم(?![ء-غف-يپچژکگی\u200c])", "بیستم", &text);
        // Rejoin OCR-split Persian participles/stems (e.g. "رس یده" -> "رسیده", "کش یده" -> "کشیده") when the joined word is in our dictionary
        text = sub_fn(r"(?<![ء-غف-يپچژکگی\u200c])([ء-غف-يپچژکگی]{2,})\s+(یده|یدن|یدند|یدم|یدی|یدیم|یدید)(?![ء-غف-يپچژکگی\u200c])", &text, |m| {
            let joined = format!("{}{}", &m[1], &m[2]);
            if kaamel_dict_lookup(&joined).is_some() || crate::vocab::word_costs().contains_key(joined.as_str()) {
                joined
            } else {
                m[0].to_string()
            }
        });
        text = sub(r"(?<![ء-غف-يپچژکگی\u200c])تعی\s+(?=(?:نمی‌|نمی\s+|می‌|می\s+)?بخش)", "تعین ", &text);
        text = sub(r"(?<![ء-غف-يپچژکگی\u200c])اخذکردن", "اخذ کردن", &text);
        text = sub(r"(?<![ء-غف-يپچژکگی\u200c])پایهای(?![ء-غف-يپچژکگی\u200c])", "پایه\u{200c}ای", &text);
        // Only split OCR-fused silent-heh ezafe ("طبقهی" -> "طبقه‌ی") when vocabulary confirms `...ه\u{200c}ی`;
        // never corrupt consonant-heh words like "بدیهی", "فرماندهی", "سازماندهی", "زرهی", "آگهی", "فقهی", "وجهی", "توجیهی"!
        text = sub_fn(r"(?<![ء-غف-يپچژکگی\u200c])([ء-غف-يپچژکگی]{2,}ه)ی(?![ء-غف-يپچژکگی\u200c])", &text, |m| {
            let whole = &m[0];
            let stem = &m[1];
            let costs = crate::vocab::word_costs();
            let norm = |s: &str| translate_map(&translate_map(&nfkc(s), HEH), YEH_KAF).replace(['\u{200c}', '\u{0640}'], "");
            let kw = norm(whole);
            let ks = norm(stem);
            let split_ezafe = match costs.get(kw.as_str()) {
                Some(e) => e.spelling.as_deref().is_some_and(|s| s.ends_with("ه\u{200c}ی")),
                None => costs.contains_key(ks.as_str())
                    && !(ks.ends_with("ده")
                        && (!ks.ends_with("یده") || ks.ends_with("امیده") || ks.ends_with("نویده"))
                        && !matches!(ks.as_str(), "ماده" | "جاده" | "ساده" | "آماده" | "پیاده" | "اراده" | "استفاده" | "فوقالعاده" | "خانواده" | "آلوده" | "فرسوده" | "آسوده" | "ستوده" | "افزوده" | "گشوده" | "ربوده" | "سروده" | "آزموده" | "پیموده" | "فرموده" | "نموده" | "بوده" | "زده" | "مانده" | "رانده" | "خوانده" | "نده" | "شرمنده" | "آینده" | "نماینده" | "پرنده" | "درنده" | "برنده" | "خنده" | "بنده" | "زنده" | "کنده" | "گنده"))
                    && !ks.ends_with(['ا', 'آ', 'و', 'ی'])
                    && !matches!(ks.as_str(), "فقه" | "وجه" | "زره" | "آگه" | "ابله" | "شبه" | "تبه" | "خواه" | "نخواه"),
            };
            if split_ezafe { format!("{stem}\u{200c}ی") } else { whole.to_string() }
        });
        text = sub(r"(?<![ء-غف-يپچژکگی\u200c])پیکریافته", "پیکر\u{200c}یافته", &text);
        text = sub(r"(?<![ء-غف-يپچژکگی\u200c])متانظری", "متا\u{200c}نظری", &text);
        // General Persian compound ZWNJ boundary rules on glued forms only (never eat real spaces before verbs like "بگیر"/"بردار" or "خود دست"!)
        text = sub(
            r"([\u0600-\u06FF]{2,})\u200c?(سالار(?:ی|ان|انه)?|ستیز(?:ی|ان|انه)?)(?![\u0600-\u06FF\u200c])",
            "\\1\u{200c}\\2",
            &text,
        );
        text = sub(
            r"(?<![\u0600-\u06FF\u200c])(بی|تهی|تنگ)\u200c?(تأمل(?:ی)?|تامل(?:ی)?|واسطه|رمق|دست(?:ان|ی)?)(?![\u0600-\u06FF\u200c])",
            "\\1\u{200c}\\2",
            &text,
        );
        // General all-12 Persian calendar months + year rule (e.g. "مهر ۵۷", "آذر ۱۳۹۸", "دی ۱۴۰۲")
        text = sub(
            r"(?<![\u0600-\u06FF\u200c])(فروردین|اردیبهشت|خرداد|تیر|مرداد|شهریور|مهر|آبان|آذر|دی|بهمن|اسفند)\s+(?=[\d۰-۹٠-٩]{2,4}(?![\d۰-۹٠-٩]))",
            "\\1\u{200c}ماه ",
            &text,
        );
        text = sub(r"(?<=[\d۰-۹٠-٩]) قم(?![\w])", " قبل از میلاد", &text);
        text = sub(r"(?<=[\d۰-۹٠-٩])\s*ص\.?(?![\w])", " صفحه", &text);
        let parse_digits = |s: &str| -> Option<u32> {
            let mut v = 0u32;
            for ch in s.chars() {
                let d = match ch {
                    '0'..='9' => ch as u32 - '0' as u32,
                    '۰'..='۹' => ch as u32 - '۰' as u32,
                    '٠'..='٩' => ch as u32 - '٠' as u32,
                    _ => return None,
                };
                v = v * 10 + d;
            }
            Some(v)
        };
        text = sub_fn(
            r"(?<![\d۰-۹٠-٩])([\d۰-۹٠-٩]{2,4})\s*[-–]\s*([\d۰-۹٠-٩]{2,4})(?![\d۰-۹٠-٩])(\s*قبل از میلاد)?",
            &text,
            |c| {
                let (a_s, b_s) = (&c[1], &c[2]);
                let bce = g(c, 3).unwrap_or("");
                if bce.is_empty() && a_s.chars().count() == 4 && b_s.chars().count() == 4
                    && let (Some(a), Some(b)) = (parse_digits(a_s), parse_digits(b_s))
                        && (1000..=2100).contains(&a) && (1000..=2100).contains(&b) && a > b {
                            return format!("{b_s} تا {a_s}");
                        }
                format!("{a_s} تا {b_s}{bce}")
            },
        );
        let mut found: Vec<(usize, usize, String)> = Vec::new();
        {
            let lex = self.lexicon.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(re) = lex.1.as_ref() {
                for c in re.captures_iter(text.as_str()).flatten() {
                    let m = c.get(0).unwrap();
                    let ph = lex.0.iter().find(|x| x.0 == c[1]).map(|x| x.1.clone()).unwrap_or_default();
                    // «ترس برش داشت», «خرد کردن»: another word than the list's, and `readings` knows it by its neighbours (unless user explicitly taught it)
                    if !self.taught(&c[1]) && (
                        &c[1] == "برش" && ph == "boreS" && search(r"((ترس|فکر|خیال|شک|زود|دور و|سر و) برش$)", &text[..m.end()])
                        || &c[1] == "برش" && ph == "boreS" && search(r"^برش (گرد|برگرد|برمی|داشت|دار|می.?دار|می.?داشت|نگرد|آورد|گفت|خرید|فرست|گذاشت|داد|بده|برد|ساخت|نوشت|پخت|دوخت|گرفت|انداخت|کشید|یک|یه)", &text[m.start()..])
                        || matches!(&c[1], "تو این" | "تو آن" | "تو فکر") && crate::readings::you(&text[..m.start()], &text[m.start() + "تو ".len()..])
                        || &c[1] == "خرد" && ph == "xerad" && search(r"^خرد ((می.?|ن|نمی.?)?(کن|کرد|شد|شو)|و (خمیر|خاکشیر|خاکستر|خراب))", &text[m.start()..])
                        || &c[1] == "خواهی" && search(r"(?<![آ-ی\u200c])ن?می\s+$", &text[..m.start()])
                    ) {
                        continue;
                    }
                    // the list has one reading, the sentence may ask for the other («جرم زمین» jerm); what the user taught stays
                    let ph = if crate::readings::lookalikes::known(&c[1]) && !self.taught(&c[1]) { crate::readings::lookalikes::in_text(&text, m.start(), &ph).unwrap_or(ph) } else { ph };
                    found.push((m.start(), m.end(), ph));
                }
            }
        }
        for m in rx(r"(?<![\d۰-۹٠-٩٫٬.,/])[9۹٩](?![\d۰-۹٠-٩٫٬]|[.,/][\d۰-۹٠-٩])").find_iter(text.as_str()).flatten() {
            if !found.iter().any(|(a, b, _)| *a < m.end() && m.start() < *b) {
                found.push((m.start(), m.end(), "noh".into()));
            }
        }
        for m in rx(LATIN_WORD).find_iter(text.as_str()).flatten() {
            let ph_opt = match m.as_str().to_ascii_lowercase().as_str() {
                "lgbtq" => Some("?el ji bi ti kyu".to_string()),
                "lgbt" => Some("?el ji bi ti".to_string()),
                "queer" => Some("ku?ir".to_string()),
                "gay" => Some("gey".to_string()),
                "lesbian" => Some("lezbiyan".to_string()),
                "bisexual" => Some("bAysekSu?Al".to_string()),
                "transgender" => Some("teransjender".to_string()),
                "trans" => Some("terans".to_string()),
                _ => latin_phonemes(m.as_str()),
            };
            if let Some(ph) = ph_opt
                && !found.iter().any(|(a, b, _)| *a < m.end() && m.start() < *b) {
                found.push((m.start(), m.end(), ph));
            }
        }
        if found.is_empty() {
            let ph = self.phonemise_marked(&text, keep_ezafe)?;
            return Ok(if keep_ezafe && mode_is_farsi() {
                let taught = |w: &str| self.taught(w);
                crate::readings::dates(crate::readings::ezafe::settle(&text, crate::readings::once(&text, ph), &taught), &taught)
            } else { ph });
        }
        found.sort();
        let mut parts: Vec<String> = Vec::new();
        let mut pos = 0;
        for (start, end, ph) in found {
            let seg = &text[pos..start];
            if search(r"^[\s،,]*و[\s،,]*$", seg) {
                parts.push("va".into());
            } else if search(r"\w", seg) {
                let span = &text[start..end];
                let mut nxt: Vec<String> = split_ws(&self.phonemise_marked(span, keep_ezafe)?).iter().map(|s| s.to_string()).collect();
                let mut cut: Vec<String> = split_ws(&self.phonemise_marked(&format!("{} {span}", rstrip(seg)), keep_ezafe)?)
                    .iter()
                    .map(|s| s.to_string())
                    .collect();
                let plain_seg = !search(r"[\d۰-۹٠-٩A-Za-z]", seg);
                let n_seg = if !plain_seg { 1 } else { split_ws(seg).iter().filter(|w| search(r"\w", w)).count() };
                // Letter abbreviations read as nonsense to the G2P, which then drops the ezafe before them; a plain noun stands in.
                if INITIALS.contains(&span.trim()) {
                    cut = split_ws(&self.phonemise_marked(&format!("{} حزب", rstrip(seg)), keep_ezafe)?).iter().map(|s| s.to_string()).collect();
                    nxt = cut.last().cloned().into_iter().collect();
                } else if nxt.is_empty() || cut.len() < nxt.len() + n_seg {
                    cut = split_ws(&self.phonemise_marked(&format!("{} او", rstrip(seg)), keep_ezafe)?).iter().map(|s| s.to_string()).collect();
                    nxt = cut.last().cloned().into_iter().collect();
                }
                if plain_seg && cut.len() > nxt.len() + n_seg {
                    cut = split_ws(&self.phonemise_marked(&format!("{} او", rstrip(seg)), keep_ezafe)?).iter().map(|s| s.to_string()).collect();
                    nxt = cut.last().cloned().into_iter().collect();
                }
                let k = nxt.len();
                let mut kept = if cut.len() >= k + n_seg { Some(cut[..cut.len() - k].join(" ")) } else { None };
                // The kept part must still say every word of the segment. The span read alone can
                // split into more tokens than inside the phrase («مرداد‌ماه» → "mordad mah" alone,
                // "mordadmah" after «28»), and cutting that many off the end cuts a segment word
                // too: then mark the span with «او» instead, and failing that read the segment alone.
                let seg_norm = crate::normfa::normalize(seg);
                let fits = |p: &String| (!plain_seg || split_ws(p).len() <= n_seg) && crate::g2p::phoneme_misses(&seg_norm, p) < 2;
                if !kept.as_ref().is_some_and(fits) {
                    let mut marked: Vec<String> = split_ws(&self.phonemise_marked(&format!("{} او", rstrip(seg)), keep_ezafe)?).iter().map(|s| s.to_string()).collect();
                    marked.pop();
                    kept = Some(marked.join(" ")).filter(fits);
                }
                if let Some(kept) = kept {
                    parts.push(kept);
                } else {
                    parts.push(self.phonemise_marked(seg, keep_ezafe)?);
                }
            }
            parts.push(self.listed_ezafe(&text, start, end, ph, keep_ezafe)?);
            pos = end;
        }
        let tail = &text[pos..];
        if search(r"\w", tail) {
            let lone = split_ws(tail).iter().filter(|w| search(r"\w", w)).count() == 1;
            let after: Vec<String> = if lone {
                split_ws(&self.phonemise_marked(&format!("او {}", tail.trim_start()), keep_ezafe)?).iter().skip(1).map(|s| s.to_string()).collect()
            } else {
                Vec::new()
            };
            if after.len() == 1 {
                parts.push(after[0].clone());
            } else {
                parts.push(self.phonemise_marked(tail, keep_ezafe)?);
            }
        }
        let ph = parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
        // each piece was read without its neighbours: «مثل» is listed, and «مشک» after it saw no hair
        let ph = if mode_is_farsi() {
            let taught = |w: &str| self.taught(w);
            crate::readings::dates(crate::readings::ezafe::settle(&text, crate::readings::whole(&text, crate::readings::once(&text, ph), &taught), &taught), &taught)
        } else { ph };
        Ok(if keep_ezafe { ph } else { ph.replace('1', "") })
    }

    fn listed_ezafe(&self, text: &str, start: usize, end: usize, ph: String, keep_ezafe: bool) -> R {
        let ph = if keep_ezafe { ph } else { ph.replace('1', "") };
        let span = &text[start..end];
        let Some(last) = split_ws(&ph).last().map(|s| s.to_string()) else { return Ok(ph) };
        if !search(&format!("[{FA_LETTER}]"), span) || last.ends_with('1') {
            return Ok(ph);
        }
        let rest = &text[end..];
        let has_next_fa = search(&format!(r"^\s+[{FA_LETTER}]"), rest);
        let next: Vec<&str> = if has_next_fa { split_ws(rest).into_iter().take(2).collect() } else { Vec::new() };
        if last.ends_with('e') && (!span.trim_end().ends_with(['ه', 'ۀ', 'ة']) || last.ends_with("eye")) {
            if keep_ezafe && !next.is_empty() && !EZAFE_STOP.contains(&core(next[0]).as_str()) && core(split_ws(span).last().unwrap_or(&"")) != "ز" {
                let mut words: Vec<String> = split_ws(&ph).iter().map(|s| s.to_string()).collect();
                if let Some(w) = words.last_mut() {
                    w.push('1');
                }
                return Ok(words.join(" "));
            }
            return Ok(ph);
        }
        if !has_next_fa {
            return Ok(ph);
        }
        // South Azerbaijani words and clauses never take a Persian ezafe («ساغول قارداش», «یاشاسین آذربایجان», «دده قورقود», «من گوژلی اولسایدیم قویون...»)
        let last_src = core(split_ws(span).last().unwrap_or(&""));
        let persian_waw = ["مؤلف", "مؤسس", "رؤسا", "رؤیا", "سؤال", "مؤثر", "مؤمن", "مؤخر", "مؤنث", "مؤید", "رؤیت"].iter().any(|p| last_src.contains(p));
        if (last_src.contains('ؤ') && !persian_waw)
            || last_src.starts_with("أو")
            || last_src.starts_with("ئو")
            || matches!(
                last_src.as_str(),
                "پیف" | "مثه" | "اولسایدیم" | "ساغول" | "یاشاسین" | "وارمیش" | "دگیل" | "قورقود" | "گوژلی" | "گوژلیسن" | "گلسین"
                    | "دئدی" | "دئدیم" | "دئیر" | "گئدیر" | "گئدن" | "گئداخ" | "گئجه" | "وئرمز" | "وئریب" | "وئر"
                    | "سئللر" | "سئویرم" | "بئله" | "نئجه" | "هئچ" | "ائو" | "ائل" | "ائله"
                    | "بارماغی" | "اتیمه" | "قاراواش" | "یئریدی" | "ناققا" | "نجه‌سن" | "هشلهف"
            )
        {
            return Ok(ph);
        }
        // A preposition like «علیه» always takes the ezafe before a word («علیهِ هر»); the G2P only sometimes says so.
        let always = ALWAYS_EZAFE.contains(&core(span).as_str()) && next.first().is_some_and(|n| !matches!(core(n).as_str(), "و" | "که" | "را" | "است" | "یا"));
        if next.is_empty() || (!always && EZAFE_STOP.contains(&core(next[0]).as_str())) {
            return Ok(ph);
        }
        let n = split_ws(span).iter().filter(|w| search(r"\w", w)).count().max(1);
        if always {
            let add = if ends_any(&last, &["A", "u", "i", "o", "e"]) { "ye" } else { "e" };
            let mut words: Vec<String> = split_ws(&ph).iter().map(|s| s.to_string()).collect();
            let k = words.len() - 1;
            words[k] = format!("{last}{add}{}", if keep_ezafe { "1" } else { "" });
            return Ok(words.join(" "));
        }
        let probe = split_ws(&self.phonemise_marked(&format!("{span} {}", next.join(" ")), true)?).iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // When the G2P splits the listed word in two (a word and the next one → two pieces), its last
        // piece sits just before the next words' phonemes, not at n - 1.
        let at = if probe.len() > n + next.len() { probe.len() - next.len() - 1 } else { n - 1 };
        let Some(with) = probe.get(at) else { return Ok(ph) };
        let alone = split_ws(&self.phonemise_marked(span, true)?).last().map(|s| s.trim_end_matches('1').to_string()).unwrap_or_default();
        let w = with.trim_end_matches('1');
        let grew = !alone.is_empty() && (w == format!("{alone}e") || w == format!("{alone}ye"));
        if !(with.ends_with('1') && !alone.ends_with('e')) && !grew {
            return Ok(ph);
        }
        let add = if ends_any(&last, &["A", "u", "i", "o", "e"]) { "ye" } else { "e" };
        let mut words: Vec<String> = split_ws(&ph).iter().map(|s| s.to_string()).collect();
        let k = words.len() - 1;
        words[k] = format!("{last}{add}{}", if keep_ezafe { "1" } else { "" });
        Ok(words.join(" "))
    }

    fn base_checked(&self, text: &str) -> R {
        let words: Vec<&str> = split_ws(text).into_iter().filter(|w| search(r"\w", w)).collect();
        // (for «ژِ» alone the model wrote the same sound over five hundred times, and for «ه‌ه» it looped «hah»: collapse repeated letters or syllables)
        let raw = sub(r"(\S)\1{3,}", "\\1", &self.base.phonemise(text, true)?);
        let raw = sub(r"([a-zA-Z?;]{2,4})\1{3,}", "\\1", &raw);
        let mut ph = if split_ws(&raw).len() > words.len() { collapse_loops(&raw) } else { raw };
        // A very short word alone is sometimes guessed wrong («گل» → ole, «گر» → gorg); after «این» it is read right
        if words.len() == 1 && search(&format!("[{FA_LETTER}]"), text) && !consonants_ok(words[0], &ph) {
            let carried = self.base.phonemise(&format!("این {text}"), true)?;
            if let [_, w] = split_ws(&carried)[..]
                && consonants_ok(words[0], w) {
                ph = w.to_string();
            }
        }
        if words.len() >= 2 && words.len() <= 4 && split_ws(&ph).len() < words.len() && words.iter().all(|w| *w == words[0]) {
            let one = collapse_loops(&self.base.phonemise(words[0], true)?);
            if split_ws(&one).len() == 1 { ph = vec![one; words.len()].join(" "); }
        }
        let n = split_ws(&ph).len();
        let nw = words.len();
        if (nw as isize - 1 <= n as isize && n <= nw) || nw < 4 || (n > nw && search(r"[0-9۰-۹٠-٩A-Za-z]", text)) {
            return Ok(ph);
        }
        let mid = nw / 2;
        let cuts: Vec<usize> = (2..nw.saturating_sub(1)).filter(|&k| words[k] == "و").collect();
        let h = cuts.iter().copied().min_by_key(|&k| (k as isize - mid as isize).abs()).unwrap_or(mid);
        let mut left: Vec<String> = if !cuts.is_empty() {
            split_ws(&self.base_checked(&words[..h].join(" "))?).iter().map(|s| s.to_string()).collect()
        } else {
            let mut l: Vec<String> = split_ws(&self.base_checked(&(words[..h].join(" ") + " او"))?).iter().map(|s| s.to_string()).collect();
            l.pop();
            l
        };
        left.extend(split_ws(&self.base_checked(&words[h..].join(" "))?).iter().map(|s| s.to_string()));
        Ok(left.join(" "))
    }

    /// The model's reading of `text` with a stand-in for each cry, and the cry's sound put where its stand-in was read
    fn with_stand_ins(&self, text: &str, words: &[String], cried: &[Option<(&str, &str)>]) -> R {
        let (mut shown, mut rest, mut k) = (String::new(), text, 0);
        let mut stood = words.to_vec();
        for w in split_ws(text) {
            let at = rest.find(w).unwrap_or(0);
            shown.push_str(&rest[..at]);
            rest = &rest[at + w.len()..];
            if words.get(k).is_some_and(|x| x == w) {
                if let Some((_, stand)) = cried[k] {
                    stood[k] = w.replacen(&core(w), stand, 1);
                }
                shown.push_str(&stood[k]);
                k += 1;
            } else {
                shown.push_str(w);
            }
        }
        shown.push_str(rest);
        let ph = no_ezafe_before_verb(&self.base_checked(&shown)?);
        // a stand-in not read as a word of its own: better the model's own try than «ای» aloud
        match put_cries(&stood, cried, &ph) {
            Some(ph) => Ok(ph),
            None => Ok(no_ezafe_before_verb(&self.base_checked(text)?)),
        }
    }

    fn phonemise_marked(&self, text: &str, keep_ezafe: bool) -> R {
        let mode = if crate::vocab::is_finglish() { "fg|" } else if source_is_dutch() { "nl|" } else { "" };
        let mkey = if mode.is_empty() { text.to_string() } else { format!("{mode}{text}") };
        if let Some(cached) = self.marked_memo.lock().unwrap().get(&mkey).cloned() {
            return Ok(if keep_ezafe { cached } else { cached.replace('1', "") });
        }
        let words: Vec<String> = split_ws(text).into_iter().filter(|w| search(&format!("[{FA_LETTER}]"), w)).map(|s| s.to_string()).collect();
        let cried = cries(&words);
        // nothing but cries: the model has nothing to read
        let only_cries = !words.is_empty() && cried.iter().all(Option::is_some) && !search(r"[0-9۰-۹٠-٩A-Za-z]", text);
        let mut ph = if only_cries {
            cried.iter().flatten().map(|c| c.0).collect::<Vec<_>>().join(" ")
        } else if cried.iter().any(Option::is_some) {
            self.with_stand_ins(text, &words, &cried)?
        } else {
            no_ezafe_before_verb(&self.base_checked(text)?)
        };
        let mut phw: Vec<String> = split_ws(&ph).iter().map(|s| s.to_string()).collect();
        let mut pairs = align_words(&words, &phw);
        // «آن‌ها» / «این‌ها» read as two tokens ("?An hA", "?in hA"): when another pair in the same clause merges
        // («شده اند» → "Sodeand"), alignment shifts the next word onto "hA" and replaces "hA" with a duplicate of that word.
        let mut split_ha: Vec<usize> = pairs
            .iter()
            .filter_map(|&(i, j)| {
                let k = core(&words[i]);
                let stem = match k.as_str() {
                    "آن\u{200c}ها" => "?An",
                    "این\u{200c}ها" => "?in",
                    _ => return None,
                };
                let next_is_ha = words.get(i + 1).is_some_and(|w| core(w) == "ها");
                if next_is_ha {
                    return None;
                }
                if phw[j] == stem && phw.get(j + 1).is_some_and(|p| p == "hA" || p == "hA1") {
                    Some(j)
                } else if (phw[j] == "hA" || phw[j] == "hA1") && j > 0 && phw[j - 1] == stem {
                    Some(j - 1)
                } else {
                    None
                }
            })
            .collect();
        split_ha.sort_unstable();
        split_ha.dedup();
        if !split_ha.is_empty() {
            for j in split_ha.into_iter().rev() {
                let tail = phw.remove(j + 1);
                phw[j].push_str(&tail);
            }
            pairs = align_words(&words, &phw);
            ph = phw.join(" ");
        }
        // «لحظه‌ی» read "lahze ye": one word
        if phw.len() > words.len() {
            let apart = |&(i, j): &(usize, usize)| core(&words[i]).ends_with("ه\u{200c}ی") && phw[j].ends_with('e') && phw.get(j + 1).is_some_and(|p| p == "ye" || p == "ye1") && !pairs.iter().any(|p| p.1 == j + 1);
            let joined: Vec<usize> = pairs.iter().filter(|p| apart(p)).map(|p| p.1).collect();
            for j in joined.into_iter().rev() {
                phw.remove(j + 1);
                let e = if phw[j].ends_with("eye") { "1" } else { "ye1" };
                phw[j].push_str(e);
                pairs = align_words(&words, &phw);
                ph = phw.join(" ");
            }
        }
        // «کمی بعد صدای نازکی» read "kami ba?d ?az sedAye1 nAzoki": an «از» that is not written
        let unwritten: Vec<usize> = pairs.iter()
            .filter(|&&(i, j)| core(&words[i]) == "بعد" && phw[j] == "ba?d" && phw.get(j + 1).is_some_and(|p| p == "?az") && words.get(i + 1).is_some_and(|w| !core(w).starts_with("از")))
            .map(|p| p.1 + 1).collect();
        if !unwritten.is_empty() {
            for j in unwritten.into_iter().rev() {
                phw.remove(j);
            }
            pairs = align_words(&words, &phw);
            ph = phw.join(" ");
        }
        let suspect = |i: usize, j: usize| (len(&phw[j]) >= 3 && !has_vowel(&phw[j])) || !consonants_ok(&words[i], &phw[j]);
        if pairs.iter().any(|&(i, j)| suspect(i, j)) {
            // A word the model merged with its neighbour («خیزش ناشی» → one token) or split in two
            // («شکل‌دهی» → two tokens) pairs with the wrong token here: replacing that token with
            // the word read alone drops or doubles a word. Keep each repair only when the whole
            // window's consonants still follow the text at least as well as before.
            let fits = |p: &[String]| crate::g2p::phoneme_misses(text, &p.join(" "));
            let paired: Vec<usize> = pairs.iter().map(|p| p.1).collect();
            let mut mended: Vec<usize> = Vec::new();
            for (i, j) in pairs {
                let before = phw[j].clone();
                let was = fits(&phw);
                let no_vowel = len(&phw[j]) >= 3 && !has_vowel(&phw[j]);
                if no_vowel || !consonants_ok(&words[i], &phw[j]) {
                    let clean_key = core(&words[i]).trim_end_matches('\u{0650}').to_string();
                    let ez_keep = if !phw[j].ends_with('1') {
                        ""
                    } else if phw[j].ends_with("ye1") {
                        "ye1"
                    } else if phw[j].ends_with("e1") {
                        "e1"
                    } else {
                        "1"
                    };
                    if let Some(ipa_ph) = ipa_dictionary_rescue(&clean_key)
                        .filter(|ph| has_vowel(ph) && consonants_ok(&words[i], ph))
                    {
                        let suf = if ez_keep.is_empty() {
                            ""
                        } else if ends_any(ipa_ph, &["A", "u", "o", "i", "e"]) {
                            "ye1"
                        } else {
                            "e1"
                        };
                        phw[j] = format!("{ipa_ph}{suf}");
                        if fits(&phw) > was {
                            phw[j] = before;
                        } else {
                            mended.push(j);
                        }
                        continue;
                    }
                    let alone: Vec<String> = split_ws(&self.base.phonemise(&words[i], true)?).iter().map(|s| s.to_string()).collect();
                    if alone.len() == 1 && has_vowel(&alone[0]) && (no_vowel || consonants_ok(&words[i], &alone[0])) {
                        let a = alone[0].trim_end_matches('1');
                        let ez = if !phw[j].ends_with('1') || alone[0].ends_with('1') { "" }
                            else if phw[j].ends_with("ye1") && a.ends_with(['A', 'u', 'o', 'i', 'e']) { "ye1" }
                            else if phw[j].ends_with("e1") { "e1" } else { "1" };
                        phw[j] = format!("{}{ez}", alone[0]);
                        if fits(&phw) > was {
                            phw[j] = before;
                        } else {
                            mended.push(j);
                        }
                    }
                }
            }
            // («شکل‌دهی» read as two: the first now says the whole word, and its second half goes)
            for j in mended.into_iter().rev() {
                let k = j + 1;
                let half = |phw: &[String]| { let (tail, all) = (skeleton(&phw[k]), skeleton(&phw[j])); !tail.is_empty() && all.len() > tail.len() && all.ends_with(&tail) };
                if k < phw.len() && !paired.contains(&k) && half(&phw) {
                    let second = phw.remove(k);
                    if second.ends_with('1') && !phw[j].ends_with('1') {
                        let e = if ends_any(&phw[j], &["A", "u", "i", "o", "e"]) { "ye1" } else { "e1" };
                        phw[j].push_str(e);
                    }
                }
            }
            ph = phw.join(" ");
        }
        let in_fix = |w: &str| lookup(WORD_FIX, w).is_some();
        let has_harakat = |w: &str| {
            let trimmed = w.trim_end_matches(|c: char| !"آابپتثجچحخدذرزژسشصضطظعغفقکگلمنوهیيئؤأإةۀ\u{064b}\u{064c}\u{064d}\u{064e}\u{064f}\u{0650}\u{0651}\u{0652}\u{0653}\u{0654}\u{0655}\u{0670}".contains(c));
            let without_ezafe_kasra = trimmed.strip_suffix('\u{0650}').unwrap_or(trimmed);
            without_ezafe_kasra.chars().any(|c| ('\u{064b}'..='\u{0655}').contains(&c) || c == '\u{0670}')
        };
        let word_key = |w: &str| core(w).trim_end_matches('\u{0650}').to_string();
        let pair_fix = |a: &str, b: &str| WORD_FIX_PAIRS.iter().find(|((x, y), _)| *x == a && *y == b).map(|(_, v)| *v);
        if words.iter().any(|w| EZAFE_PRONE.contains(&word_key(w).as_str())) || words.iter().any(|w| {
            let k = word_key(w);
            has_harakat(w) || search(KASRA_END, w) || w.contains("ساخت") || w.contains("جستار") || in_fix(&k)
        }) || words.windows(2).any(| pair | pair_fix(&word_key(&pair[0]), &word_key(&pair[1])).is_some()) {
            let aligned = align_words(&words, &phw);
            let has = |k: usize| aligned.iter().find(|x| x.0 == k).map(|x| x.1);
            // a word of two halves read as two words («تُرک‌بودگی» tarak budegi): each half has its own marks
            let mut in_halves = vec![false; words.len()];
            for i in (0..words.len()).filter(|&i| has_harakat(&words[i])) {
                let clean_w = words[i].trim_matches(|c: char| !('\u{0600}'..='\u{06ff}').contains(&c));
                let from = if i == 0 { Some(0) } else { has(i - 1).map(|k| k + 1) };
                let to = if i + 1 == words.len() { Some(phw.len()) } else { has(i + 1) };
                let (Some((first, second)), Some(from), Some(to)) = (clean_w.split_once('\u{200c}'), from, to) else { continue };
                if to != from + 2 || second.contains('\u{200c}') || !consonants_ok(first, &phw[from]) || !consonants_ok(second, &phw[from + 1]) {
                    continue;
                }
                for (half, k) in [(first, from), (second, from + 1)] {
                    if has_harakat(half) {
                        let end = ["ye1", "e1", "1"].iter().find(|e| phw[k].ends_with(*e)).copied().unwrap_or("");
                        phw[k] = format!("{}{end}", crate::phon::apply_user_marks(half.trim_end_matches('\u{0650}'), phw[k].strip_suffix(end).unwrap_or(&phw[k])));
                    }
                }
                in_halves[i] = true;
            }
            for &(i, j) in &aligned {
                if in_halves[i] {
                    continue;
                }
                if has_harakat(&words[i]) {
                    let clean_w = words[i].trim_matches(|c: char| "«»()[]{}،؛:.!?؟\"'-–—".contains(c));
                    let ez_kasra = search(KASRA_END, clean_w);
                    // (the kasra of the ezafe may be written before the shadda or the sukun of its letter: «حقِّ» haqqe)
                    let said = if ez_kasra {
                        let end = clean_w.trim_end_matches(['\u{0650}', '\u{0651}', '\u{0652}']);
                        format!("{end}{}", if clean_w[end.len()..].contains('\u{0651}') { "\u{0651}" } else { "" })
                    } else {
                        clean_w.to_string()
                    };
                    let w_for_marks = said.as_str();
                    let had_ez = phw[j].ends_with('1') || ez_kasra;
                    let base = if let Some(b) = phw[j].strip_suffix("ye1") {
                        if w_for_marks.ends_with(['ی', 'ي']) { &phw[j][..phw[j].len() - 2] } else { b }
                    } else if let Some(b) = phw[j].strip_suffix("e1") {
                        b
                    } else {
                        phw[j].trim_end_matches('1')
                    };
                    // (the marks change what the word list says, not what the model made of it: «حَتّی» hattA)
                    let bare: String = word_key(&words[i]).chars().filter(|c| !('\u{064b}'..='\u{0655}').contains(c) && *c != '\u{0670}').collect();
                    let base = match bare.as_str() {
                        "حتی" => "hattA",
                        "دول" => "doval",
                        key => lookup(WORD_FIX, key).unwrap_or(base),
                    };
                    let marked = crate::phon::apply_user_marks(w_for_marks, base);
                    if !marked.is_empty() {
                        phw[j] = if had_ez && !marked.ends_with('1') {
                            let has_yeh_ezafe = w_for_marks.ends_with(['ی', 'ي', '\u{0654}']) && marked.ends_with("ye");
                            if has_yeh_ezafe {
                                format!("{marked}1")
                            } else if marked.ends_with('y') {
                                format!("{marked}e1")
                            } else {
                                let suf = if ends_any(&marked, &["A", "u", "i", "o", "e"]) { "ye1" } else { "e1" };
                                format!("{marked}{suf}")
                            }
                        } else {
                            marked
                        };
                        continue;
                    }
                }
                let key = word_key(&words[i]);
                let pair = if i + 1 < words.len() { pair_fix(&key, &word_key(&words[i + 1])) } else { None };
                if let (Some((a, b)), Some(j2)) = (pair, has(i + 1)) {
                    phw[j] = a.to_string();
                    phw[j2] = b.to_string();
                } else if let Some(fix) = lookup(WORD_FIX, &key) {
                    if i > 0 && pair_fix(&word_key(&words[i - 1]), &key).is_some() {
                        continue;
                    }
                    // A vowel-final word's ezafe often comes as a bare "ye" («بعدی آن» → "ba?diye").
                    let bare_ye = ends_any(fix, &["A", "u", "i", "o"]) && !fix.ends_with("ye") && phw[j].ends_with("ye");
                    let ezafe = (phw[j].contains('1') || bare_ye || search(KASRA_END, &words[i])) && !NAMES.contains(&fix);
                    phw[j] = if ezafe {
                        match lookup(EZAFE_FORM, fix) {
                            Some(e) => e.to_string(),
                            None => format!("{fix}{}", if ends_any(fix, &["A", "u", "i", "o", "e"]) { "ye1" } else { "e1" }),
                        }
                    } else {
                        fix.to_string()
                    };
                }
            }
            for (i, j) in align_words(&words, &phw) {
                if EZAFE_PRONE.contains(&core(&words[i]).as_str()) && !phw[j].ends_with('1') && !phw[j].ends_with('e') {
                    let punct_after = sub(r"[^\w\u200c]+$", "", &words[i]) != words[i];
                    let next_ok = words.get(i + 1).is_some_and(|n| !EZAFE_STOP.contains(&core(n).as_str()) && !core(n).is_empty());
                    if !punct_after && next_ok {
                        phw[j] = format!("{}e1", phw[j]);
                    }
                }
                if search(KASRA_END, &words[i]) && !phw[j].ends_with('1') {
                    let stripped = sub(r"[^\w]|[ً-ْ]", "", &words[i]);
                    let last = stripped.chars().last();
                    let sound = if matches!(last, Some('ا') | Some('و') | Some('ی') | Some('ه')) { "ye" } else { "e" };
                    let p = phw[j].clone();
                    phw[j] = format!("{}1", if p.ends_with(sound) { p } else { format!("{p}{sound}") });
                }
                if words[i].contains("ساخت") {
                    phw[j] = phw[j].replace("soxt", "sAxt");
                }
                if words[i].contains("جستار") {
                    phw[j] = phw[j].replace("jastAr", "jostAr");
                }
            }
            ph = phw.join(" ");
        }
        {
            let mut pw: Vec<String> = split_ws(&ph).iter().map(|s| s.to_string()).collect();
            for (i, j) in align_words(&words, &pw) {
                let has_punct = sub(r"[،,;؛.:!?؟]+$", "", &words[i]) != words[i];
                let next_ok = words.get(i + 1).is_some_and(|n| !EZAFE_STOP.contains(&core(n).as_str()) && !core(n).is_empty());
                if !has_punct && next_ok && word_has_ezafe_tail(&words[i], &pw[j]) {
                    pw[j].push('1');
                }
            }
            ph = pw.join(" ");
        }
        // (no word begins with two glottal stops)
        ph = split_ws(&ph).iter().map(|w| w.strip_prefix('?').filter(|r| r.starts_with('?')).unwrap_or(w)).map(|w| lookup(PHONEME_FIX, w).unwrap_or(w).to_string()).collect::<Vec<_>>().join(" ");
        ph = split_ws(&ph).iter().map(|w| mikon_fixed(w)).collect::<Vec<_>>().join(" ");
        ph = split_ws(&ph).iter().map(|w| sub(r"^(.+?)e?ye1?\?e?ye(1?)$", r"\1e?e\2", w)).collect::<Vec<_>>().join(" ");
        // «خانه‌ای» xAne?i is said xAneyi; the ع of «واقعی», «جامعی», «منابعی» is the word's own and stays
        let own_ain: Vec<usize> = if ph.contains("e?i") {
            let pw: Vec<String> = split_ws(&ph).iter().map(|s| s.to_string()).collect();
            align_words(&words, &pw).into_iter().filter(|&(i, _)| core(&words[i]).trim_end_matches('\u{0650}').ends_with("عی")).map(|(_, j)| j).collect()
        } else {
            Vec::new()
        };
        ph = split_ws(&ph).iter().enumerate().map(|(j, w)| if own_ain.contains(&j) { w.to_string() } else { sub(r"^(.+e)\?(aS|at|am)$", r"\1\2", &sub(r"^(.+e)\?i$", r"\1yi", w)) }).collect::<Vec<_>>().join(" ");
        ph = sub(r"\b(\S+?e(am|at|aS|im|id|and))\s+\?\2\b", r"\1", &ph);
        ph = split_ws(&ph).iter().map(|w| ezafe_after_ain(w)).collect::<Vec<_>>().join(" ");
        // را never takes the ezafe («راه‌های دیگری را آزمودند» → "rAye1"); the same sound is رای (vote), so only when no رای is written
        if !search(r"(?<![\x{0621}-\x{06D3}])(ر[اآ][یئ]|رأی)", text) {
            ph = split_ws(&ph).iter().map(|w| if *w == "rAye1" { "rA" } else { w }).collect::<Vec<_>>().join(" ");
        }
        // کندی is the US president in a sentence about the US, the Shah or a government, not "slowness"
        if text.contains("کندی") && search(r"آمریکا|امریکا|دولت|دوره|دوران|رئیس|جمهور|شاه|کاخ|جان", text) {
            ph = split_ws(&ph).iter().map(|w| match *w { "kondi" | "kandi" => "kenedi", "kondiye1" | "kandiye1" => "kenediye1", "kondiye" | "kandiye" => "kenediye", _ => w }).collect::<Vec<_>>().join(" ");
        }
        ph = sub(r"(?<=[^\s?])allAh(?=e?1?\b)", "ollAh", &ph);
        if text.contains("شها") || text.contains("ش\u{200c}ها") {
            let ws: Vec<String> = split_ws(text).into_iter().filter(|w| search(&format!("[{FA_LETTER}]"), w)).map(|s| s.to_string()).collect();
            let mut pw: Vec<String> = split_ws(&ph).iter().map(|s| s.to_string()).collect();
            for (i, j) in align_words(&ws, &pw) {
                if search("ش\u{200c}?ها(?:ی|یی|یم|یت|یش|یمان|یتان|یشان)?[^\\p{L}]*$", &ws[i]) && !pw[j].contains("ShA") {
                    let ends = ["", "y", "ye", "yi", "yam", "yat", "yaS", "yemAn", "yetAn", "yeSAn"];
                    let at = pw[j].match_indices("SA").map(|(k, _)| k).filter(|&k| ends.contains(&pw[j][k + 2..].trim_end_matches('1'))).last();
                    if let Some(k) = at {
                        pw[j].replace_range(k..k + 2, "ShA");
                    }
                }
            }
            ph = pw.join(" ");
        }
        let ph = digraphs(text, &ph);
        let ph = if mode.is_empty() {
            if text.chars().any(|c| c.is_ascii_digit() || ('۰'..='۹').contains(&c) || ('٠'..='٩').contains(&c)) {
                let with_nums: Vec<String> = split_ws(text).into_iter().filter(|w| w.chars().any(char::is_alphanumeric)).map(|s| s.to_string()).collect();
                crate::readings::mend(&with_nums, ph)
            } else {
                crate::readings::mend(&words, ph)
            }
        } else {
            ph
        };
        // (the rules above read «به به» as the preposition again)
        let ph = put_cries(&words, &cried, &ph).unwrap_or(ph);
        {
            let mut m = self.marked_memo.lock().unwrap();
            if m.len() > 24000 {
                m.clear();
            }
            m.insert(mkey, ph.clone());
        }
        Ok(if keep_ezafe { ph } else { ph.replace('1', "") })
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn no_ezafe_before_the_verbs_of_the_tales() {
        assert_eq!(no_ezafe_before_verb("be dare1 xAne residand va dare1 zad"), "be dare1 xAne residand va dar zad");
        assert_eq!(no_ezafe_before_verb("doxtare1 resid be dar"), "doxtar resid be dar");
        assert_eq!(no_ezafe_before_verb("man ?ahde1 kardeam"), "man ?ahd kardeam");
        assert_eq!(no_ezafe_before_verb("tAvuse1 neSaste ruye1 deraxt"), "tAvus neSaste ruye1 deraxt");
        // an infinitive or a participle that is a noun or an adjective keeps it
        assert_eq!(no_ezafe_before_verb("barAye1 residan be"), "barAye1 residan be");
        assert_eq!(no_ezafe_before_verb("holuye1 reside va"), "holuye1 reside va");
        assert_eq!(no_ezafe_before_verb("az noqteye1 did"), "az noqteye1 did");
        assert_eq!(no_ezafe_before_verb("be jAye1 did ?o bAzdid"), "be jAye1 did ?o bAzdid");
    }
    use super::*;

    #[test]
    fn g2p_preserves_consonant_heh_words_and_separate_verbs() {
        let dir = std::path::Path::new("models/parsigo/model/onnx");
        if !dir.exists() {
            return;
        }
        let g2p = LexiconG2P::new(crate::g2p::OnnxG2P::new(dir).unwrap());
        g2p.set_lexicon(&[]);
        assert_eq!(ipa_dictionary_rescue("كتابفروش"), Some("ketAbforuS"));
        for word in ["وی", "وي", "وى", "وِی", "و‌ی", "وﻱ"] {
            let sentence = format!("از {word} پرسیدم.");
            assert_eq!(g2p.phonemise(&sentence, false).unwrap(), "?az vey porsidam");
        }
        assert_eq!(g2p.phonemise("ويِ", false).unwrap(), "veye");
        assert_eq!(g2p.phonemise("ویژه", false).unwrap(), "vi;e");
        for (word, expected) in [
            ("نوارپیچ", "navArpiC"), ("نوار‌پیچ", "navArpiC"),
            ("تبرپوش", "tabarpuS"), ("تبر‌پوش", "tabarpuS"),
        ] {
            assert_eq!(g2p.phonemise(word, false).unwrap(), expected, "{word}");
        }
        let bad_eye = g2p.phonemise("بدیهی است", false).unwrap();
        assert!(bad_eye.starts_with("badihi "), "got: {bad_eye}");

        let cmd = g2p.phonemise("فرماندهی کرد", false).unwrap();
        assert!(cmd.starts_with("farmAndehi "), "got: {cmd}");

        let armor = g2p.phonemise("تیپ زرهی", false).unwrap();
        assert!(armor.ends_with("zerehi"), "got: {armor}");

        let sep = g2p.phonemise("خود دست به کار شد", false).unwrap();
        assert!(sep.starts_with("xod dast "), "got: {sep}");

        let imp = g2p.phonemise("آن را بگیر", false).unwrap();
        assert!(imp.ends_with(" rA begir"), "got: {imp}");

        let manafe = g2p.phonemise("منافع را", false).unwrap();
        assert_eq!(manafe, "manAfe? rA");

        let chahar = g2p.phonemise("چهار و نیم", false).unwrap();
        assert_eq!(chahar, "CahAro nim");

        let tabaqe = g2p.phonemise("طبقهی کارگر", false).unwrap();
        assert!(tabaqe.starts_with("tabaqeye "), "got: {tabaqe}");

        g2p.set_lexicon(&[("برش".into(), "boresh".into()), ("مبنا".into(), "mabnA".into())]);
        assert_eq!(g2p.phonemise("برشِ", false).unwrap(), "boreSe");
        assert_eq!(g2p.phonemise("مبنای", false).unwrap(), "mabnAye");

        g2p.set_lexicon(&[]);
        assert_eq!(g2p.phonemise("پستی و بلندی", false).unwrap(), "pasti va bolandi");
        assert_eq!(g2p.phonemise("پستیِ اخلاقی", false).unwrap(), "pastiye ?axlAqi");
        assert_eq!(g2p.phonemise("پستی‌ها", false).unwrap(), "pastihA");
        assert_eq!(g2p.phonemise("کد پستی", false).unwrap(), "kode posti");
        assert!(g2p.phonemise("از ارزش آن کاست", false).unwrap().ends_with(" kAst"));
        assert_eq!(g2p.phonemise("نوار کاست", false).unwrap(), "navAre kAset");
        assert_eq!(g2p.phonemise("جامعه دینی", false).unwrap(), "jAme?eye dini");
        assert_eq!(g2p.phonemise("ولی این جمله را در کتاب جدید خواند", false).unwrap(), "vali ?in jomle rA dar ketAbe jadid xAnd");
        assert_eq!(g2p.phonemise("مسلح شده", false).unwrap(), "mosallah Sode");
        assert_eq!(g2p.phonemise("رایج و جعلی", false).unwrap(), "rAyej va ja?li");
        assert_eq!(g2p.phonemise("تلاش‌ها و جانفشانی‌ها", false).unwrap(), "talAShA va jAnfeSAnihA");
        assert_eq!(g2p.phonemise("مگر نه اینست که", false).unwrap(), "magar na ?inast ke");
        assert_eq!(g2p.phonemise("می‌دانی مادر", false).unwrap(), "midAni mAdar");
        assert_eq!(g2p.phonemise("کوراوغلو", false).unwrap(), "kuroqlu");
        assert_eq!(g2p.phonemise("دومرول", false).unwrap(), "domrul");
        assert_eq!(g2p.phonemise("پسرک لبوفروش", false).unwrap(), "pesarake labuforuS");
        assert_eq!(g2p.phonemise("موش گرسنه", false).unwrap(), "muSe gorosne");
        assert_eq!(g2p.phonemise("هر چیزی به آخر می‌رسد", false).unwrap(), "har Cizi be ?Axar miresad");
        assert_eq!(g2p.phonemise("چشم به هم نگذاشته‌ام", false).unwrap(), "CeSm be ham nagozASteam");
        assert_eq!(g2p.phonemise("سر در بیاورم", false).unwrap(), "sar dar biyAvaram");
        assert_eq!(g2p.phonemise("دور خودش", false).unwrap(), "dore xodeS");
        assert_eq!(g2p.phonemise("عالم و فیلسوف", false).unwrap(), "?Alem ?o filsuf");
        assert_eq!(g2p.phonemise("همه‌تان", false).unwrap(), "hametAn");
        assert_eq!(g2p.phonemise("برگ‌ها", false).unwrap(), "barghA");
        assert_eq!(g2p.phonemise("دوشیزه", false).unwrap(), "duSize");
        assert_eq!(g2p.phonemise("تو خواهی رفت", false).unwrap(), "to xAhi raft");
        assert_eq!(g2p.phonemise("چنلی بل", false).unwrap(), "Canli bel");
        assert_eq!(g2p.phonemise("کرم شب‌تاب", false).unwrap(), "kerme SabtAb");
        assert_eq!(g2p.phonemise("دور و برشان", false).unwrap(), "dor ?o bareSAn");
        assert_eq!(g2p.phonemise("تنگ غروب", false).unwrap(), "tange qorub");
        assert_eq!(g2p.phonemise("نوبت تست", false).unwrap(), "nobate tost");
        assert_eq!(g2p.phonemise("دختر پاشد", false).unwrap(), "doxtar pA Sod");
        assert_eq!(g2p.phonemise("پشم می‌رشت", false).unwrap(), "paSm mireSt");
        assert!(g2p.phonemise("وقتی این را بیاد می‌آورد", false).unwrap().contains("be yAd mi?Avarad"));
        assert!(g2p.phonemise("حقش بود بکشیمش", false).unwrap().contains("bekoSimaS"));
        assert_eq!(g2p.phonemise("لب برکه", false).unwrap(), "labe berke");
        assert_eq!(g2p.phonemise("معلق زنان", false).unwrap(), "mo?allaq zanAn");
        assert!(g2p.phonemise("کیسه‌ی گل و گشادی", false).unwrap().contains("gal ?o goSAdi"));
        assert_eq!(g2p.phonemise("دختران ده", false).unwrap(), "doxtarAne deh");
        assert_eq!(g2p.phonemise("جلو نورم", false).unwrap(), "jeloye nuram");
        assert_eq!(g2p.phonemise("روی من بتابد", false).unwrap(), "ruye man betAbad");
        assert_eq!(g2p.phonemise("قورتتان بدهم", false).unwrap(), "qurtetAn bedaham");
        assert_eq!(g2p.phonemise("همه‌تان را می‌کشم", false).unwrap(), "hametAn rA mikoSam");
        assert_eq!(g2p.phonemise("آی حقه باز", false).unwrap(), "?Ay hoqqe bAz");
        assert_eq!(g2p.phonemise("خوب کاری ست", false).unwrap(), "xub kAri ?ast");
        assert_eq!(g2p.phonemise("ماهیخوار را بکشم", false).unwrap(), "mAhixAr rA bekoSam");
        assert_eq!(g2p.phonemise("ماهیخوار را بکشی", false).unwrap(), "mAhixAr rA bekoSi");
        assert_eq!(g2p.phonemise("بدجنس را نکشم", false).unwrap(), "badjens rA nakoSam");
        assert_eq!(g2p.phonemise("بعد شلپی افتاد", false).unwrap(), "ba?d Solopi ?oftAd");
        let mm = g2p.phonemise("صدای مع مع و بع بع دره را پر کرده بود", false).unwrap();
        assert!(mm.contains("me? me?") && mm.contains("ba? ba?") && mm.contains("rA por"), "got: {mm}");
        assert_eq!(g2p.phonemise("قیرآت", false).unwrap(), "qirAt");
        assert_eq!(g2p.phonemise("دورآت", false).unwrap(), "durAt");
        assert_eq!(g2p.phonemise("توقات", false).unwrap(), "toqAt");
        assert_eq!(g2p.phonemise("ایلخی", false).unwrap(), "?ilxi");
        assert_eq!(g2p.phonemise("خانهای بسیار", false).unwrap(), "xAnhAye besyAr");
        assert_eq!(
            g2p.phonemise("گئتمک گرک بیرئوز گه دیاره بوملکدن", false).unwrap(),
            "getmak gerak bir ?ozge diyAre bu molkdan"
        );
        assert_eq!(
            g2p.phonemise("کیم گون به گون زیاده گلیر ماجرا سسی", false).unwrap(),
            "kim gun be gun ziyAde galir mAjarA sasi"
        );
        let moj = g2p.phonemise("«موجی» خدادن ایسته. بوبحر ایچره بیرنجات", false).unwrap();
        assert!(moj.contains("xodAdan ?ista") && moj.contains("bu bahr ?iCre bir nejAt"), "got: {moj}");
        assert_eq!(
            g2p.phonemise("گردابه دوشسه کشتی نئلر ناخداسسی؟", false).unwrap(),
            "gerdAbe duSsa keSti neylar nAxodA sasi"
        );
        assert_eq!(
            g2p.phonemise("ایگیت اولان هئچ آیریلماز ائلیندن", false).unwrap(),
            "?igit ?olAn heC ?AyrilmAz ?elindan"
        );
        assert_eq!(
            g2p.phonemise("ترلان اولان سونا و ئرمز گؤلوندن", false).unwrap(),
            "tarlAn ?olAn sonA vermaz golundan"
        );
        assert_eq!(
            g2p.phonemise("ترلان اولان سونا وئرمز گؤلوندن", false).unwrap(),
            "tarlAn ?olAn sonA vermaz golundan"
        );
        assert_eq!(g2p.phonemise("دده قورقود", false).unwrap(), "dade qorqud");
        assert_eq!(g2p.phonemise("تاپماجالار، قوشماجالار", false).unwrap(), "tApmAjAlAr qoSmAjAlAr");
        assert_eq!(
            g2p.phonemise("سئللر سولار اتکلریمدن آخدی", false).unwrap(),
            "sellar sulAr ?ataklarimdan ?Axdi"
        );
        assert_eq!(
            g2p.phonemise("دؤنگه وارمیش، دؤنوم وارمیش بیلمه‌دین", false).unwrap(),
            "donge vArmiS donum vArmiS bilmadin"
        );
        assert_eq!(
            g2p.phonemise("دئدیم: بوز، سن نه‌دن گوژلیسن!", false).unwrap(),
            "dedim buz san nadan gu;lisan"
        );
        assert_eq!(
            g2p.phonemise("دئدی: من گوژلی اولسایدیم قویون منی یئمزدی.", false).unwrap(),
            "dedi man gu;li ?olsAydim qoyun mani yemazdi"
        );
        assert_eq!(
            g2p.phonemise("یاشاسین گؤزل عمواوغلو", false).unwrap(),
            "yASAsin gozal ?amu ?oqlu"
        );
        assert_eq!(
            g2p.phonemise("گه گئداخ داش بولاغا", false).unwrap(),
            "ga gedAx dAS bulAqA"
        );
        assert_eq!(g2p.phonemise("دبیرستان شما عدمش به ز وجود نیست", false).unwrap(), "dabirestAne SomA ?adamaS beh ze vojud nist");
        assert_eq!(g2p.phonemise("بیا ره توشه برداریم", false).unwrap(), "biyA rahtuSe bardArim");
        assert_eq!(g2p.phonemise("یک رشته منجوق الوان یک هفته هرهر می‌خندیدند", false).unwrap(), "yek reSteye monjuqe ?alvAn yek hafte herher mixandidand");
        assert_eq!(g2p.phonemise("دو تا کنیز ترگل ورگل", false).unwrap(), "do tA kanize targol vargol");
        assert_eq!(g2p.phonemise("ته تغاری بود", false).unwrap(), "tahtaqAri bud");
        assert_eq!(g2p.phonemise("برو کشکت رو بساب", false).unwrap(), "boro kaSket ro besAb");
        assert_eq!(g2p.phonemise("یا کنیز مطبخی", false).unwrap(), "yA kanize matbaxi");
        assert_eq!(g2p.phonemise("با قابی پلو", false).unwrap(), "bA qAbi polo");
        assert_eq!(g2p.phonemise("دیوارهای کاه گلی", false).unwrap(), "divArhAye kAhgeli");
        assert_eq!(g2p.phonemise("عسل و کره را", false).unwrap(), "?asal ?o kare rA");
        assert_eq!(g2p.phonemise("جلز و ولز می‌کرد", false).unwrap(), "jelez ?o velez mikard");
        assert_eq!(g2p.phonemise("گور بگور شی", false).unwrap(), "gur begur Si");
        assert_eq!(g2p.phonemise("سی و دو تا بد و بیراه", false).unwrap(), "si ?o do tA bad ?o birAh");
        assert_eq!(g2p.phonemise("قاقات میدیم برگرد!", false).unwrap(), "qA qAt midim bargard");
        assert_eq!(g2p.phonemise("به زرت و پرت اداره", false).unwrap(), "be zert ?o perte ?edAre");
        assert_eq!(g2p.phonemise("تک و توکی درخت بادام", false).unwrap(), "tak ?o tuki deraxte bAdAm");
        assert_eq!(g2p.phonemise("سنگ مرده شور خانه", false).unwrap(), "sange mordeSurxAne");
        assert_eq!(g2p.phonemise("اعتراض شلوغ پلوغ آقای فتحی", false).unwrap(), "?e?terAze Soluq poluqe ?AqAye fathi");
        let qara = g2p.phonemise("در قاراباغ مردی به نام میخلی بابا", false).unwrap();
        assert!(qara.contains("qArA bAq") && qara.contains("mixeli bAbA"), "got: {qara}");
        assert_eq!(g2p.phonemise("نهضت میخلی بابا", false).unwrap(), "nehzate mixeli bAbA");
        let meh = g2p.phonemise("به وسیله‌ی مهتری سالخورده علی‌کیشی‌نام", false).unwrap();
        assert!(meh.contains("mehtari sAlxorde ?ali kiSi nAm"), "got: {meh}");
        let arakel = g2p.phonemise("تبریزلی آراکل (۱۶۷۰- ۱۶۰۲)", false).unwrap();
        assert!(arakel.contains("tabrizli ?ArAkel") && arakel.contains("do tA hezAr"), "got: {arakel}");
        assert_eq!(g2p.phonemise("گیزیر اوغلومصطفابگ که", false).unwrap(), "gizir ?oqlu mostafA beg ke");
        assert_eq!(g2p.phonemise("جلالی لر بودند", false).unwrap(), "jalAli lar budand");
        assert!(g2p.phonemise("در میدان جنگ بدو جرئت می‌بخشد", false).unwrap().contains("bedu jor?at"));
        assert_eq!(g2p.phonemise("سرش را بوسید و روش را بوسید", false).unwrap(), "saraS rA busid va ruS rA busid");
        assert_eq!(g2p.phonemise("آمد ترا خبر کند", false).unwrap(), "?Amad torA xabar konad");
        assert_eq!(g2p.phonemise("توی پهن کز کرده بود", false).unwrap(), "tuye pehen kez karde bud");
        assert!(g2p.phonemise("زن بابا تو آمد", false).unwrap().contains("tu ?Amad"));
        let s21 = g2p.phonemise("دوشیزه‌کلاغه و قراول‌ها و دوخاقوجا و میاوو", false).unwrap();
        assert!(
            s21.contains("duSize kalAqe") && s21.contains("qarAvolhA") && s21.contains("duxA qojA") && s21.contains("miyAvu"),
            "got: {s21}"
        );
        let hom = g2p.phonemise("شکر می‌گزارد و کرم هم می‌خورد و تل خارها", false).unwrap();
        assert!(hom.contains("Sokr migozArad") && hom.contains("kerm ham mixorad") && hom.contains("talle xArhA"), "got: {hom}");
        let hom2 = g2p.phonemise("دختر پاشد نشست و پر را به آب زد و سم اسب و مرد تاجر", false).unwrap();
        assert!(
            hom2.contains("pA Sod neSast") && hom2.contains("par rA be ?Ab zad") && hom2.contains("some ?asb") && hom2.contains("marde tAjer"),
            "got: {hom2}"
        );
        let snd = g2p.phonemise("اره‌ی دو دم و پچ پچ و قاه قاه", false).unwrap();
        assert!(snd.contains("?arreye do dam") && snd.contains("peC peC") && snd.contains("qAh qAh"), "got: {snd}");
        let mard_line = g2p.phonemise("مرد گفت: سلام و گلوله خورد و مرد", false).unwrap();
        assert!(mard_line.starts_with("mard goft ") && mard_line.ends_with("golule xord ?o mord"), "got: {mard_line}");

        // All 11 harakat inline through phonemise without lexicon-boundary corruption
        for (word, want) in [
            ("دَست", "dast"), ("نِشَست", "neSast"), ("شِکَست", "Sekast"),
            ("پَست", "past"), ("هَست", "hast"), ("سُست", "sost"),
            ("زَده", "zade"), ("بَرایِ", "barAye"), ("خانه‌ٔ", "xAneye"),
            ("خانهٔ", "xAneye"), ("بُرش", "boreS"), ("شِیر", "Sir"),
            ("دُور", "dur"), ("دَور", "dor"), ("مُوسٰی", "musA"),
            ("اِلٰهی", "?elAhi"), ("فَورًا", "foran"), ("مُضافٌ", "mozAfon"),
            ("شَکلٍ", "Saklen"), ("قرآن", "qor?An"),
        ] {
            assert_eq!(g2p.phonemise(word, false).unwrap(), want, "inline harakat: {word}");
        }

        // User dictionary fixing "مرد" as "مَرد" works consistently across contexts
        g2p.set_lexicon(&[("مرد".into(), "مَرد".into())]);
        assert_eq!(g2p.phonemise("مرد گفت", false).unwrap(), "mard goft");
        assert_eq!(g2p.phonemise("یک مرد", false).unwrap(), "yek mard");
        assert_eq!(g2p.phonemise("مرد فقیر", false).unwrap(), "marde faqir");
        assert_eq!(g2p.phonemise("مردِ پیر", false).unwrap(), "marde pir");
        g2p.set_lexicon(&[]);
        // a listed word takes its other reading where the sentence asks for it, unless the user taught it one
        assert_eq!(g2p.phonemise("جرم زمین", false).unwrap(), "jerme zamin");
        assert_eq!(g2p.phonemise("به جرم دزدی", false).unwrap(), "be jorme dozdi");
        assert_eq!(g2p.phonemise("موهایش مثل مشک سیاه بود", false).unwrap(), "muhAyaS mesle moSk siyAh bud");
        // «هی» inside a sentence leaves its neighbours alone; called out it is «hey»
        assert_eq!(g2p.phonemise("دست برنمی‌داشت و هی می‌گفت که", false).unwrap(), "dast barnemidASt va hey migoft ke");
        assert!(g2p.phonemise("هی! کجا می‌روی؟", false).unwrap().starts_with("hey"));
        // cries have their own sounds, and the sentence around them is read as one
        assert_eq!(g2p.phonemise("آخ", false).unwrap(), "?Ax");
        assert_eq!(g2p.phonemise("آهای، آهای، آهای!", false).unwrap(), "?AhAy ?AhAy ?AhAy");
        assert_eq!(g2p.phonemise("آهای بز ریشوی زرنگم", true).unwrap(), "?AhAy boz riSuye1 zerangam");
        assert_eq!(g2p.phonemise("صدای خش‌خش برگ‌ها آمد", true).unwrap(), "sedAye1 xeSxeSe1 barghA ?Amad");
        // («بعد» brought an «از» with it that is not written)
        assert_eq!(g2p.phonemise("کمی بعد صدای نازکی پشت در گفت", true).unwrap(), "kami ba?d sedAye1 nAzoki poSte1 dar goft");
        assert!(g2p.phonemise("بعد از صدای او همه رفتند", true).unwrap().starts_with("ba?d ?az sedAye1"));
        assert_eq!(g2p.phonemise("بارک‌الله پسرم", false).unwrap(), "bArikallAh pesaram");
        assert!(g2p.phonemise("به به، چه خوب", false).unwrap().starts_with("bah bah"));
        assert!(g2p.phonemise("من به علی گفتم", false).unwrap().contains(" be "));
        // after a cry, at the end of the clause, «مردم» is «I am dying»
        assert!(g2p.phonemise("ولم کنید! آخ مردم!", false).unwrap().ends_with("mordam"));
        assert!(g2p.phonemise("وای، مردم!", false).unwrap().ends_with("mordam"));
        assert!(g2p.phonemise("وای مردم چه می‌گویند", false).unwrap().contains("mardom"));
        g2p.set_lexicon(&[("جرم".into(), "jorm".into()), ("گل".into(), "gol".into())]);
        assert_eq!(g2p.phonemise("جرم زمین", false).unwrap(), "jorme zamin");
        assert_eq!(g2p.phonemise("در گل گیر کرد", false).unwrap(), "dar gol gir kard");
        g2p.set_lexicon(&[]);
    }

    #[test]
    fn lookup_phonemes_and_readable_pronunciation() {
        assert_eq!(lookup_phonemes("منطقی"), Some("manteqi"));
        assert_eq!(readable_pronunciation("manteqi"), "manteghi");
        assert_eq!(lookup_phonemes("آبادی"), Some("?AbAdi"));
        assert_eq!(readable_pronunciation("?AbAdi"), "ābādi");
        assert_eq!(readable_pronunciation("?AbA;ur"), "ābāzhur");
        assert_eq!(readable_pronunciation("manAfe?"), "manāfe'");
    }
}



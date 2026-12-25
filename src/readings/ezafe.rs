//! The joining «-e» (ezafe) that the model puts where none can be: «کوچه خلوت بود» said "kuCeye xalvat bud" (the quiet alley
//! was…). Only takes it away, never adds one, and only where the words around leave no other sense; a word whose ezafe is
//! written («کتاب‌های», «چاره‌ی», «شهرِ») keeps it.
use super::{core, no_ezafe, related, vowel_end};
use std::collections::HashSet;
use std::sync::LazyLock;

fn set(s: &'static str) -> HashSet<&'static str> {
    s.split_whitespace().collect()
}

/// What a thing can be: before «است», «بود» or «شد» these are said of the noun, not joined to it («لبو سرخ بود»)
static STATE: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "خوب بد بزرگ کوچک کوچیک کوچولو گنده سیاه سفید سرخ قرمز زرد سبز بنفش کبود صورتی تاریک روشن گرم سرد خنک داغ ولرم تلخ شیرین شور ترش \
     خوشمزه بدمزه تند کند بلند کوتاه دراز پهن باریک تنگ گشاد سنگین سبک سخت آسان دشوار ساده پیچیده زیبا زشت قشنگ خوشگل خلوت شلوغ ساکت \
     آرام خاموش خراب ویران سالم بیمار مریض ناخوش خسته گرسنه تشنه شاد غمگین خوشحال ناراحت نگران عصبانی عصبی راضی ناراضی خشمگین پشیمان \
     خالی لبریز تمیز کثیف پاک آلوده خشک خیس نرم سفت زبر تیز عمیق گود ارزان گران فقیر ثروتمند پولدار زنده مرده بیدار آزاد بسته باز \
     شکسته پاره کهنه نو تازه پیر جوان کور لال لنگ لخت برهنه آشکار پنهان پیدا معلوم نامعلوم مشخص واضح حاضر آماده بیکار کافی کامل ناقص \
     درست نادرست غلط مهم لازم بیهوده مفید مضر خطرناک ترسناک وحشتناک دردناک نزدیک دور زیاد کم فراوان نایاب داغون نابود سیر طولانی عجیب \
     غریب مشهور معروف محبوب مهربان نامهربان شجاع ترسو تنبل زرنگ باهوش احمق نادان دانا ضعیف قوی محکم سست لاغر چاق یکسان متفاوت جالب \
     آبی خاکستری قهوه\u{200c}ای طلایی صاف ابری آفتابی بارانی برفی \
     تعطیل برقرار جدی خطا حرام حلال ممنوع مجبور ناچار محتاج موفق ناموفق تنها"));

/// …and what it can only become («کار تمام شد», «برگ جدا شد»)
static BECOME: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "تمام چاپ پا خم جمع کباب گم پاره پیاده ساکت قطع وصل شروع آغاز انجام عوض قبول رد ثبت منتشر اعدام کشته زخمی دستگیر بازداشت ناپدید \
     سرازیر منتقل تکرار حل لغو تایید تأیید بهتر بدتر بزرگتر بیشتر کمتر گنده‌تر بلندتر زیادتر سردتر گرمتر پیر جدا گلاویز آب پهن پر \
     غرق فلج متولد نصب افتتاح تقسیم تخریب آواره بیهوش دیوانه مات سوراخ گشوده ساخته نوشته گفته دیده شنیده فراموش مسموم محو پخش روانه آبستن محاصره ترجمه بلند زمستان بهار تابستان پاییز صبح ظهر غروب"));

/// «آش پخته بود»: the verb itself
static DONE: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "آمده نیامده رفته نرفته گفته نگفته شده نشده کرده نکرده زده نزده خورده نخورده برگشته برنگشته افتاده نیفتاده ایستاده نشسته خوابیده \
     رسیده نرسیده گرفته نگرفته داده نداده دیده ندیده شنیده نشنیده گذاشته نگذاشته برداشته کشیده پوشیده پیچیده دوخته پخته نپخته ریخته \
     شکسته مانده نمانده مرده نمرده ساخته نساخته نوشته ننوشته جسته بریده چسبیده آورده نیاورده برده نبرده خریده نخریده فروخته بخشیده \
     فرستاده گریخته سوخته پریده دویده یافته نیافته داشته نداشته بوده نبوده"));

static IS: LazyLock<HashSet<&str>> = LazyLock::new(|| set("است نیست بود نبود هستند نیستند بودند نبودند باشد نباشد باشند نباشند"));
/// «قندون خالیه»: the same, as it is spoken
static SPOKEN: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "خالیه پره مریضه بزرگه کوچیکه کوچکه قشنگه خوشگله سرده گرمه داغه تلخه شیرینه شوره سیاهه سفیده قرمزه آبیه تمومه درسته غلطه سخته آسونه راحته زیاده کمه نزدیکه معلومه روشنه خاموشه بازه بسته\u{200c}ست \
     خرابه سالمه تمیزه کثیفه خیسه خشکه گرونه ارزونه بلنده کوتاهه سنگینه سبکه تاریکه شلوغه خلوته مهمه لازمه خطرناکه زنده\u{200c}ست مرده\u{200c}ست"));
static BECAME: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "شد نشد شدند نشدند شود نشود شوند نشوند شده نشده بشود بشوند می\u{200c}شود می\u{200c}شوند می\u{200c}شد می\u{200c}شدند نمی\u{200c}شود نمی\u{200c}شوند نمی\u{200c}شد نمی\u{200c}شدند میشود میشد نمیشود نمیشد"));

/// Words that hold the whole phrase after them, so «وارد اتاق تاریک شد» and «مال مرد فقیر بود» stay joined
static HOLDS: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "وارد سوار عاشق صاحب داخل مشغول منتظر دچار متوجه مال اهل وقت جای موقع مخصوص مثل مانند شبیه برای پر پُر نزدیک توی تو روی رو زیر \
     کنار پشت پیش میان بین درون بیرون وسط نظیر همچون بدون بی سر لب ته بالای پایین جلو جلوی حاصل نتیجه نوعی تبدیل محو گرفتار شامل \
     نوع جور رئیس فرزند فصل مانع مطیع نوکر نماد نشانه نشان"));

/// Before the noun, these make the phrase one piece: «یک روز سرد بود», «این همان مرد پیر است»
static ONE: LazyLock<HashSet<&str>> = LazyLock::new(|| set("یک یه همان همون چه چنین چنان تنها در از با به بر تا مثل مانند دو سه چهار پنج شش هفت هشت ده چند"));

/// Not a noun that something is said of: «غیر ممکن», «حال حاضر», «نیمه تاریک»
static PART: LazyLock<HashSet<&str>> = LazyLock::new(|| set("غیر نا بی هم خوش نیمه حال تر کاملا کاملاً بسیار خیلی پیش قبل همه"));

/// Nouns said to be what follows: «چاره این است که»
static CLAIM: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "چاره علت مسئله مساله مسأله مطلب مشکل حقیقت واقعیت واقع شرط منظور مقصود فرق تفاوت دلیل معنی معنا اصل سوال سؤال پرسش هدف قرار نکته نتیجه \
     عیب عیبش بدی خوبی درد کار قصد آرزو خواهش پیشنهاد عقیده جواب پاسخ راز ایراد تصمیم"));

/// «دست هم را گرفتند»: each other's
static EACH_OTHER: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "دست دور کنار حق شبیه مثل مانند پشت رو روی تو توی پهلو پهلوی بغل مال جلو جلوی عاشق سر دنبال نزدیک همراه ضد علیه مقابل برابر روبرو \
     روبروی بین میان دوش گوش چشم پا پای دشمن یار صورت گردن احوال حال دل برای به\u{200c}دست با بر پیش زیر بالای لای دوست رفیق حرف جان خون \
     کمک گرد خلاف عکس همانند نظیر جواب خواهر برادر زن شوهر پسرعموی"));

/// Takes the ezafe before these all the same: «برای وقتی که», «بدون که»
static BEFORE_ALL: LazyLock<HashSet<&str>> = LazyLock::new(|| set("برای بدون مثل مانند به\u{200c}خاطر خاطر بین میان جز سوای مال درباره علیه برخلاف پشت"));

static WE: LazyLock<HashSet<&str>> = LazyLock::new(|| set("ماست من\u{200c}ست توست اوست شماست منست همه\u{200c}ست"));
static ADJECTIVE: LazyLock<HashSet<&str>> = LazyLock::new(|| set("خوب بد بزرگ مهربان دانا نادان باهوش زرنگ وفادار تنبل شجاع"));

/// Function words and verbs the model joins to the next word: (word, its sound)
const NEVER: &[(&str, &str)] = &[
    ("است", "?ast"), ("با", "bA"), ("به", "be"), ("از", "?az"), ("که", "ke"), ("هم", "ham"), ("را", "rA"), ("آمد", "?Amad"), ("شدند", "Sodand"),
    ("شد", "Sod"), ("بود", "bud"), ("این", "?in"), ("ممیز", "momayyez"),
];

/// «این جور آدم», «یک نوع بازی»: counted like «یک عدد», with no ezafe («جورِ دیگر» keeps it)
const POINTS: &[&str] = &["این", "آن", "اون", "چه", "هر", "یک", "یه", "همه", "همین", "همان", "همون", "هزار", "هیچ", "دو", "سه", "چند", "چندین"];
const OTHER_KIND: &[&str] = &["دیگر", "دیگری", "دیگه", "خاص", "خاصی", "عجیب", "عجیبی", "مختلف", "مختلفی", "متفاوت", "متفاوتی", "جدید", "جدیدی", "تازه", "تازه\u{200c}ای", "بهتر", "بهتری", "بد", "بدی", "خوب", "خوبی", "اول", "دوم", "سوم", "و", "از", "که", "او", "آن"];

/// «مثل برف سفید شد»: white as snow, not «white snow»
const ALIKE: &[(&str, &str)] = &[("برف", "سفید"), ("گچ", "سفید"), ("پنبه", "سفید"), ("پنبه", "نرم"), ("شیر", "سفید"), ("خون", "سرخ"), ("خون", "قرمز"), ("لبو", "سرخ"), ("لبو", "قرمز"), ("انار", "سرخ"), ("یخ", "سرد"),
    ("زغال", "سیاه"), ("ذغال", "سیاه"), ("قیر", "سیاه"), ("مشک", "سیاه"), ("کلاغ", "سیاه"), ("سنگ", "سخت"), ("سنگ", "سفت"), ("روز", "روشن"), ("زهر", "تلخ"), ("عسل", "شیرین"), ("قند", "شیرین"), ("آتش", "داغ"),
    ("کوه", "استوار"), ("کوه", "محکم"), ("زعفران", "زرد"), ("مخمل", "نرم"), ("موم", "نرم"), ("ابریشم", "نرم"), ("تیغ", "تیز"), ("پر", "سبک"), ("مو", "باریک"), ("ماه", "زیبا"), ("ماه", "قشنگ")];

const MONTHS: &[&str] = &["فروردین", "اردیبهشت", "خرداد", "تیر", "مرداد", "شهریور", "مهر", "آبان", "آذر", "دی", "بهمن", "اسفند"];
/// Where a thing is: «کتاب روی میز است»
static PLACE: LazyLock<HashSet<&str>> = LazyLock::new(|| set("روی توی زیر بالای کنار پشت جلوی داخل درون وسط نزدیک لای پهلوی روبروی"));
static LIES: LazyLock<HashSet<&str>> = LazyLock::new(|| set("نشست نشستند نشسته ایستاد ایستادند ایستاده خوابید خوابیدند خوابیده افتاد افتادند افتاده"));
/// «قیمت بالا رفت» up, against «به طبقه بالا رفت» the upper floor
const UP: &[&str] = &["بالا", "پایین", "پائین"];
static GOES: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "رفت رفتند رفته رفتم می\u{200c}رود می\u{200c}روند می\u{200c}رفت می\u{200c}رفتند برود نرفت آمد آمدند آمده می\u{200c}آید می\u{200c}آیند می\u{200c}آمد بیاید نیامد گرفت گرفته می\u{200c}گیرد می\u{200c}گرفت بگیرد برد بردند می\u{200c}برد ببرد برده آورد آوردند می\u{200c}آورد"));
static STOREY: LazyLock<HashSet<&str>> = LazyLock::new(|| set("طبقه قسمت سمت طرف اتاق اطاق پله کوچه محله خانه همسایه ده روستا شهر بخش سطح رده لایه جهت ردیف صفحه خط"));

fn flat(w: &str) -> String {
    core(w).trim_end_matches('\u{0650}').replace('ي', "ی").replace('ك', "ک")
}

/// The writer wrote the ezafe: «شهرِ», «خانهٔ», «چاره‌ی», «کتاب‌های», «موی»
fn written(w: &str) -> bool {
    let w = w.trim_end_matches(|c: char| !c.is_alphanumeric() && !('\u{064b}'..='\u{0655}').contains(&c));
    w.ends_with(['\u{0650}', '\u{0654}', 'ۀ']) || w.ends_with("\u{200c}ی") || w.ends_with("های") || w.ends_with("ای") || w.ends_with("وی")
}

/// A mark after the word ends its phrase
fn stop(w: &str) -> bool {
    w.ends_with(['،', '؛', ':', '.', '!', '؟', '»', ')', ',', ';', '?'])
}

/// `ph` (one sound for each word of `text`, «1» after an ezafe) without the ezafes that cannot be
pub(crate) fn settle(text: &str, ph: String) -> String {
    // «۳٫۵»: the point of a decimal is joined to nothing (its figures are one word of the text and several sounds, so the
    // words below are not counted out for such a sentence)
    let c: Vec<char> = text.chars().collect();
    let decimal = c.windows(3).any(|w| w[0].is_numeric() && matches!(w[1], '٫' | '.' | '/') && w[2].is_numeric());
    let ph = if decimal { ph.replace("momayyeze1", "momayyez") } else { ph };
    let words: Vec<&str> = text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).collect();
    let mut said: Vec<String> = ph.split_whitespace().map(str::to_string).collect();
    if words.len() < 2 || !ph.contains('1') {
        return ph;
    }
    // one sound for each word; where a figure or «آن‌ها» is several, the words are matched, and one without a match has none
    let mut place: Vec<Option<usize>> = (0..words.len()).map(Some).collect();
    if words.len() != said.len() {
        let own: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        place = vec![None; words.len()];
        for (i, j) in crate::lexicon::align_words(&own, &said) {
            place[i] = Some(j);
        }
    }
    let mut one = false;
    // («پشت‌بام» "poSte1 bAme1": inside one word there is no «-e»)
    for (i, w) in words.iter().enumerate() {
        if let (Some(j), Some((half, _))) = (place[i], w.split_once('\u{200c}'))
            && place.iter().all(|p| *p != Some(j + 1)) && said[j].ends_with('1') && !written(half)
            && said.get(j + 1).is_some_and(|x| related(w, &format!("{}{x}", said[j]), 0.9)) {
            said[j] = no_ezafe(half, &said[j]);
            one = true;
        }
    }
    // («پشت‌بام» "poSt bAme1": one word in two sounds, and the «-e» is on the second)
    let two: Vec<bool> = (0..words.len()).map(|i| place[i].is_some_and(|j| !said[j].ends_with('1')
        && said.get(j + 1).is_some_and(|x| x.ends_with('1')) && !place.contains(&Some(j + 1)) && related(words[i], &format!("{}{}", said[j], said[j + 1]), 0.9))).collect();
    let mut pw: Vec<String> = place.iter().zip(&two).map(|(j, two)| j.and_then(|j| said.get(j).map(|x| if *two { format!("{x}{}", said[j + 1]) } else { x.clone() })).unwrap_or_default()).collect();
    let key: Vec<String> = words.iter().map(|w| flat(w)).collect();
    let mut off: Vec<usize> = Vec::new();
    for i in 0..words.len() {
        // «قورباغه‌یی را» a frog, as «قورباغه‌ای»
        if key[i].ends_with("ه\u{200c}یی") && pw[i].ends_with("eye1") {
            let n = pw[i].len();
            pw[i].truncate(n - 2);
            pw[i].push('i');
            one = true;
        }
    }
    for i in 0..words.len() {
        // (nothing is joined over a full stop or a comma: «تو خارج شده است.»)
        let shut = words[i].ends_with(['،', '؛', '.', '!', '؟', ',', ';', '?']) && related(&key[i], &pw[i], 0.6);
        // («گربهی سیاه»: an old file that lost the half-space; the «-e» is written)
        let lost = key[i].ends_with("هی") && pw[i].ends_with("eye1");
        if pw[i].ends_with('1') && !written(words[i]) && !lost && (shut || i + 1 < words.len() && !stop(words[i]) && wrong(&words, &key, &pw, i)) {
            off.push(i);
        }
    }
    if off.is_empty() && !one {
        return ph;
    }
    for i in off {
        pw[i] = match NEVER.iter().find(|x| x.0 == key[i]) {
            Some((_, p)) => p.to_string(),
            None => {
                let p = no_ezafe(&key[i], &pw[i]);
                match p.strip_suffix('y').filter(|b| key[i].ends_with('ی') && !vowel_end(b)) {
                    Some(b) => format!("{b}i"),
                    None => p,
                }
            }
        };
    }
    for (i, j) in place.into_iter().enumerate() {
        let Some(j) = j else { continue };
        let new = std::mem::take(&mut pw[i]);
        if two[i] {
            let first = said[j].len();
            said[j + 1] = new.get(first..).unwrap_or_default().to_string();
        } else {
            said[j] = new;
        }
    }
    said.join(" ")
}

/// What is done to me: «باران مرا بیدار کرد» (but «صدای مرا شنید»: my voice)
static TO_ME: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "بیدار صدا خسته اذیت مسخره نجات خیس کتک غضب می\u{200c}ترساند ترساند گول خوشحال ناراحت غمگین عصبانی شاد راضی مجبور وادار"));
/// Verbs that are nothing else, so nothing is joined to them
static VERB: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "دوید پرید خندید پرسید فهمید شنید ایستاد خوابید ترسید چسبید کشید گرفت انداخت بخشید بوسید بارید پیچید لرزید چرخید غرید نالید گریخت \
     ریخت آویخت گذاشت فرستاد افتاد دویدند پریدند خندیدند پرسیدند گرفتند انداختند گذاشتند افتادند گفتند رفتند آمدند کردند زدند شدند بودند \
     داشت نداشت دارد ندارد است نیست بود نبود"));

fn wrong(words: &[&str], key: &[String], pw: &[String], i: usize) -> bool {
    let at = |k: usize| key.get(k).map_or("", String::as_str);
    let before = if i > 0 { at(i - 1) } else { "" };
    let (me, next, then) = (at(i), at(i + 1), if stop(words[i + 1]) { "" } else { at(i + 2) });
    let bare = pw[i].trim_end_matches('1');
    if let Some((_, p)) = NEVER.iter().find(|x| x.0 == me) {
        return bare.trim_end_matches('e') == p.trim_end_matches('e') || bare == format!("{p}ye");
    }
    // a sound that is not this word's (the sounds and the words are out of step): hands off
    if !related(me, &pw[i], 0.6) {
        return false;
    }
    // «سرش را بلند کرد دید بز…»; but «از دید من»
    if me == "دید" {
        return !matches!(before, "از" | "در" | "به" | "با" | "نقطه" | "زاویه" | "افق" | "میدان" | "قدرت") && !(before == "و" && i > 1 && matches!(at(i - 2), "گاه" | "نظر" | "نظرگاه")) && !matches!(next, "من" | "تو" | "او" | "ما" | "شما");
    }
    if me == "کرد" {
        return bare == "karde" && (before == "شروع" || next == "به");
    }
    if matches!(me, "جور" | "نوع") && POINTS.contains(&before) && !stop(words[i - 1]) {
        return !OTHER_KIND.contains(&next);
    }
    if matches!(before, "مثل" | "مانند" | "عین" | "چون" | "همچون") && ALIKE.contains(&(me, next)) {
        return true;
    }
    if UP.contains(&next) && GOES.contains(then) && !stop(words[i + 1]) {
        return !STOREY.contains(me);
    }
    // «در راه مرد و او ماند»: died, not «the man of the road»
    if next == "مرد" && pw[i + 1] == "mord" {
        return true;
    }
    if matches!(next, "مرا" | "ترا" | "تورا") {
        return matches!(me, "اول" | "دوباره" | "بعد" | "حالا" | "باز") || TO_ME.contains(then);
    }
    // «حرف دوید»; «جاده خوابش برده»; «در می‌زد»
    if VERB.contains(next) || next.starts_with("می\u{200c}") || next.starts_with("نمی\u{200c}") || next.starts_with("خواب") && matches!(then, "برد" | "برده" | "می\u{200c}برد" | "نبرد") {
        return !BEFORE_ALL.contains(me);
    }
    // «پنیر خرید.» bought cheese, not «مرکز خرید»; «از شکار برگشت»
    if matches!(next, "خرید" | "برگشت") && (stop(words[i + 1]) || then == "و" || i + 2 == words.len()) {
        return !matches!(me, "مرکز" | "لیست" | "فهرست" | "قدرت" | "سبد" | "قیمت" | "پول" | "هزینه" | "قصد" | "وقت" | "حق" | "سفارش" | "توان" | "کارت" | "راه" | "بلیت" | "بلیط" | "مسیر" | "نقطه" | "سفر" | "امکان" | "برای" | "زمان" | "هنگام");
    }
    // «ماه مهر مدرسه باز می‌شود»: the month is a whole
    if before == "ماه" && MONTHS.contains(&me) && matches!(next, "مدرسه" | "مدرسه\u{200c}ها" | "هوا" | "برف" | "باران") {
        return true;
    }
    // «ایستاده دم در»: how it stood, and where
    if matches!(me, "ایستاده" | "نشسته" | "خوابیده" | "افتاده" | "آویخته" | "وایستاده") && (PLACE.contains(next) || matches!(next, "دم" | "لب" | "سر")) {
        return true;
    }
    // «این جنس ۲۵ درصد تخفیف دارد»
    if then == "درصد" && next.chars().all(char::is_numeric) && matches!(before, "این" | "آن") {
        return true;
    }
    if matches!(next, "را" | "که" | "و" | "یا" | "وقتی" | "چون") {
        return !BEFORE_ALL.contains(me);
    }
    if next == "هم" {
        return !EACH_OTHER.contains(me) && then != "دیگر";
    }
    if next == "به" {
        return true;
    }
    // the phrase this word stands in: from the first word joined to the next one
    let mut from = i;
    while from > 0 && pw[from - 1].ends_with('1') && !stop(words[from - 1]) {
        from -= 1;
    }
    let lead = if from > 0 && !stop(words[from - 1]) { at(from - 1) } else { "" };
    let held = (from..=i).any(|k| HOLDS.contains(at(k))) || HOLDS.contains(lead);
    // «کتاب روی میز است»: where it is (the place and then the verb), not which one
    if PLACE.contains(next) && !held && !ONE.contains(lead) && !stop(words[i + 1]) && i + 3 < words.len() {
        let mut end = i + 2;
        while end + 1 < words.len() && pw[end].ends_with('1') && !stop(words[end]) {
            end += 1;
        }
        if end + 1 < words.len() && !stop(words[end]) && (IS.contains(at(end + 1)) || LIES.contains(at(end + 1))) && !matches!(at(end), "زیبا" | "مهم" | "مشخص") {
            return true;
        }
    }
    if matches!(next, "این" | "آن") && matches!(then, "است" | "نیست" | "بود" | "نبود") {
        return CLAIM.contains(me) && from == i && !ONE.contains(lead) && !matches!(lead, "برای" | "بی");
    }
    if PART.contains(me) || STATE.contains(me) && !matches!(me, "جوان" | "پیر" | "تنها") {
        // «کتاب خوب دوست ماست»: a good book is our friend, not the book of our good friend
        let end = (i + 1..words.len()).find(|&k| stop(words[k])).unwrap_or(words.len() - 1);
        let whole = i > 0 && from == 0 && i == 1 && !held && (i + 1..end).all(|k| pw[k].ends_with('1') || IS.contains(at(k + 1)));
        let ours = WE.contains(at(end)) || at(end) == "است" && end >= i + 3;
        return ADJECTIVE.contains(me) && whole && ours && end >= i + 2;
    }
    if SPOKEN.contains(next) && (i + 2 == words.len() || stop(words[i + 1])) {
        return !held && !ONE.contains(lead);
    }
    // «کوچه خلوت بود», «برگ‌های درخت زرد شد»
    if pw[i + 1].ends_with('1') || stop(words[i + 1]) {
        return false;
    }
    if DONE.contains(next) && IS.contains(then) {
        return true;
    }
    // names, not something said of them
    if matches!((me, next), ("دیو", "سفید") | ("گل", "سرخ")) {
        return false;
    }
    // «خوف پیچیده شده در صورت»: the fear that is wrapped
    if matches!(then, "شده" | "نشده") && !stop(words[i + 2]) && i + 3 < words.len() && !IS.contains(at(i + 3)) && at(i + 3) != "و" {
        return false;
    }
    // «سنگ راه دانش نو می‌شدند»: they are many, the knowledge is one
    let many = |w: &str| w.ends_with("ها") || w.ends_with("های") || w.ends_with("ان") || w == "و";
    if then.ends_with("ند") && !matches!(me, "عصر" | "صبح" | "شب" | "ظهر" | "بعد" | "اول") && !(from.saturating_sub(3)..=i).any(|k| many(at(k))) {
        return false;
    }
    if held {
        return false;
    }
    if BECAME.contains(then) {
        return BECOME.contains(next) || STATE.contains(next) && !matches!(lead, "یک" | "یه" | "همان" | "چه" | "چنین");
    }
    IS.contains(then) && STATE.contains(next) && !ONE.contains(lead)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, ph: &str, want: &str) {
        assert_eq!(settle(text, ph.to_string()), want, "{text}");
    }

    #[test]
    fn what_is_said_of_a_thing_is_not_joined_to_it() {
        read("کوچه خلوت بود.", "kuCeye1 xalvat bud", "kuCe xalvat bud");
        read("آسمان سیاه شد.", "?AsemAne1 siyAh Sod", "?AsemAn siyAh Sod");
        read("آب حوض کثیف است.", "?Abe1 hoze1 kasif ?ast", "?Abe1 hoz kasif ?ast");
        read("ناهار آش پخته بود.", "nAhAr ?ASe1 poxte bud", "nAhAr ?AS poxte bud");
        read("چاره این است که برویم.", "CAreye1 ?in ?ast ke beravim", "CAre ?in ?ast ke beravim");
        read("کتاب خوب دوست ماست.", "ketAbe1 xube1 duste1 mAst", "ketAbe1 xub duste1 mAst");
    }

    #[test]
    fn verbs_and_small_words_are_not_joined() {
        read("بلند کرد دید بز دارد", "boland kard dide1 boz dArad", "boland kard did boz dArad");
        read("از دید من غلط است", "?az dide1 man qalat ?ast", "?az dide1 man qalat ?ast");
        read("دختر هم آمد", "doxtare1 ham ?Amad", "doxtar ham ?Amad");
        read("روز به روز", "ruze1 be ruz", "ruz be ruz");
        read("بهتر است آن را", "behtar ?aste1 ?An rA", "behtar ?ast ?An rA");
        read("این جور آدم\u{200c}ها را", "?in jure1 ?AdamhA rA", "?in jur ?AdamhA rA");
        read("یک نوع بازی بود", "yek nov?e1 bAzi bud", "yek nov? bAzi bud");
        read("صورتش مثل برف سفید شد", "surataS mesle1 barfe1 sefid Sod", "surataS mesle1 barf sefid Sod");
        read("کتاب روی میز است.", "ketAbe1 ruye1 miz ?ast", "ketAb ruye1 miz ?ast");
        read("مرد کنار در خانه نشست.", "marde1 kenAre1 dare1 xAne neSast", "mard kenAre1 dare1 xAne neSast");
        read("قیمت بالا رفت", "qeymate1 bAlA raft", "qeymat bAlA raft");
        read("از دیوار بالا رفت", "?az divAre1 bAlA raft", "?az divAr bAlA raft");
        read("سه ممیز پنج دهم", "se momayyeze1 panj dahom", "se momayyez panj dahom");
        read("وزنش ۳٫۵ کیلو بود", "vazneS se momayyeze1 panj dahome1 kilu bud", "vazneS se momayyez panj dahome1 kilu bud");
        // the old «‌یی» is «‌ای»
        read("قورباغه\u{200c}یی را", "qurbAqeye1 rA", "qurbAqeyi rA");
    }

    #[test]
    fn nothing_is_joined_to_a_verb_or_over_a_stop() {
        read("باران مرا بیدار کرد", "bArAne1 marA bidAr kard", "bArAn marA bidAr kard");
        read("صدای مرا شنید و نام مرا گفت", "sedAye1 marA Senid va nAme1 marA goft", "sedAye1 marA Senid va nAme1 marA goft");
        read("وسط حرف دوید و", "vasate1 harfe1 david va", "vasate1 harf david va");
        read("کنار جاده خوابش برده بود", "kenAre1 jAddeye1 xAbaS borde bud", "kenAre1 jAdde xAbaS borde bud");
        read("تو خارج شده است.", "to xArej Sode ?aste1", "to xArej Sode ?ast");
        read("دست یاشار را بست.", "daste1 yASAr rA baste1", "daste1 yASAr rA bast");
        read("کسی ایستاده دم در", "kasi ?istAdeye1 dame1 dar", "kasi ?istAde dame1 dar");
        read("روی پشت\u{200c}بام مرا بیدار کرد", "ruye1 poSt bAme1 marA bidAr kard", "ruye1 poSt bAm marA bidAr kard");
        read("نوبت گربهی سیاه بود", "nowbate1 gorbeye1 siyAh bud", "nowbate1 gorbeye1 siyAh bud");
        read("روی پشت\u{200c}بام مرا بیدار کرد", "ruye1 poSte1 bAme1 marA bidAr kard", "ruye1 poSt bAm marA bidAr kard");
        read("روی پشت بام مرا بیدار کرد", "ruye1 poSt bAme1 marA bidAr kard", "ruye1 poSt bAm marA bidAr kard");
        read("در راه مرد و او ماند", "dar rAhe1 mord va ?u mAnd", "dar rAh mord va ?u mAnd");
        // a figure is several sounds: the words are matched
        read("این جنس ۲۵ درصد تخفیف دارد", "?in jense1 bist ?o panj darsad taxfif dArad", "?in jens bist ?o panj darsad taxfif dArad");
    }

    #[test]
    fn right_ones_stay() {
        for (text, ph) in [
            ("یک روز سرد بود.", "yek ruze1 sard bud"),
            ("وارد اتاق تاریک شد.", "vArede1 ?otAqe1 tArik Sod"),
            ("دست هم را گرفتند.", "daste1 ham rA gereftand"),
            ("این همان مرد پیر است.", "?in hamAn marde1 pir ?ast"),
            ("کتاب‌های بزرگ بودند.", "ketAbhAye1 bozorg budand"),
            ("به علت این بود که", "be ?ellate1 ?in bud ke"),
            ("کار سختی است.", "kAre1 saxti ?ast"),
            ("شهرِ بزرگ است.", "Sahre1 bozorg ?ast"),
            ("جای قشنگی بود.", "jAye1 qaSangi bud"),
            ("خوف پیچیده شده در صورت", "xofe1 piCide Sode dar surat"),
            ("سنگ راه دانش نو می\u{200c}شدند", "sange1 rAhe1 dAneSe1 no miSodand"),
            ("مهمان هم دیگر باشند", "mehmAne1 ham digar bASand"),
            ("یک جور دیگر است", "yek jure1 digar ?ast"),
            ("به طبقه بالا رفت", "be tabaqeye1 bAlA raft"),
            ("کتاب روی میز مال من است.", "ketAbe1 ruye1 miz mAle1 man ?ast"),
            ("برف سفید همه جا را گرفت", "barfe1 sefid hame jA rA gereft"),
        ] {
            read(text, ph, ph);
        }
    }
}

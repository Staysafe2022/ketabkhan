//! The joining «-e» (ezafe) that the model puts where none can be: «کوچه خلوت بود» said "kuCeye xalvat bud" (the quiet alley
//! was…). Takes it away where the words around leave no other sense, and adds it in the few places that always have it
//! (`lacks`: «شماره پادکست», «برد اخیر»); a word whose ezafe is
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

/// The shelf's own list joins these two («راه دانش نو می‌شدند»)
fn asked(key: &[String], i: usize) -> bool {
    let before = if i > 0 { key[i - 1].as_str() } else { "" };
    super::habits::joined_to(before, &key[i], key.get(i + 1).map_or("", String::as_str)) == Some(true)
}

/// `ph` (one sound for each word of `text`, «1» after an ezafe) without the ezafes that cannot be
pub(crate) fn settle(text: &str, ph: String, skip: &dyn Fn(&str) -> bool) -> String {
    // «۳٫۵»: the point of a decimal is joined to nothing (its figures are one word of the text and several sounds, so the
    // words below are not counted out for such a sentence)
    let c: Vec<char> = text.chars().collect();
    let decimal = c.windows(3).any(|w| w[0].is_numeric() && matches!(w[1], '٫' | '.' | '/') && w[2].is_numeric());
    let ph = if decimal { ph.replace("momayyeze1", "momayyez") } else { ph };
    let mut words: Vec<&str> = Vec::new();
    // «راه ارومی – تبریز», «اجتماعی - سیاسی»: a dash of its own stands between two things; nothing is joined over it
    let mut dashed: Vec<bool> = Vec::new();
    for w in text.split_whitespace() {
        if w.chars().any(char::is_alphanumeric) {
            words.push(w);
            dashed.push(false);
        } else if matches!(w, "–" | "—" | "-")
            && let Some(d) = dashed.last_mut() {
            *d = true;
        }
    }
    let mut said: Vec<String> = ph.split_whitespace().map(str::to_string).collect();
    if words.len() < 2 {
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
        if skip(&key[i]) || skip(words[i]) {
            continue;
        }
        // (nothing is joined over a full stop or a comma: «تو خارج شده است.», «توی کیسه اش بروی.»)
        let shut = (dashed[i] || words[i].trim_end_matches(['»', '«', ')', '"']).ends_with(['،', '؛', '.', '!', '؟', ',', ';', '?'])) && related(&key[i], &pw[i], 0.6);
        // («گربهی سیاه»: an old file that lost the half-space; the «-e» is written)
        let lost = key[i].ends_with("هی") && pw[i].ends_with("eye1");
        if pw[i].ends_with('1') && !written(words[i]) && !lost && (shut || i + 1 < words.len() && !stop(words[i]) && !asked(&key, i) && wrong(&words, &key, &pw, i)) {
            off.push(i);
        } else if i + 1 < words.len() && !shut && !stop(words[i]) && !pw[i].is_empty() && !pw[i].ends_with('1') && related(&key[i], &pw[i], 0.6) && lacks(&words, &key, &pw, i) {
            // («SomAreye» is the «-e» without its mark, «vi;a» the word itself)
            let bare = if key[i].ends_with('ه') { pw[i].strip_suffix("eye").map(|b| format!("{b}e")).or_else(|| pw[i].strip_suffix('a').map(|b| format!("{b}e"))) } else { None };
            pw[i] = super::keep_ezafe("1", &bare.unwrap_or_else(|| pw[i].clone()));
            one = true;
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

/// Words that end what stands before them: nothing is joined to them
static ENDS: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "را و یا که تا از به با در بر برای اما ولی چون زیرا هم نیز اگر پس سپس یعنی نه شد شده شدند شدن شود شوند نشود نشوند نشده بشود گردد گردید گشت نگردد کرد کردند کرده کردن کند کنند کنم کن داد دادند داده دهد دهند بده گرفت گرفتند گرفته بگیر \
     زد زدند زده زدن بزن آمد آمده رفت رفته است نیست بود بودند نبود باشد هست هستند دارد دارند داشت داشتند ندارد خواهد باید نباید می نمی نمی\u{200c}شد نشد نکرد نداد نداشت نبودند گذاشت برد خورد دید گفت"));
fn ends(w: &str) -> bool {
    w.is_empty() || ENDS.contains(w) || VERB.contains(w) || w.starts_with("می\u{200c}") || w.starts_with("نمی\u{200c}") || !w.chars().any(char::is_alphabetic)
}
/// What is done to a thing: «نحوه درمان این بیماری», «برای حل آن مشکل»
static ACT: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "درمان حل انجام ایجاد ساخت ساختن پایان آغاز شروع بررسی اجرای پخش چاپ انتشار حذف تغییر کنترل حفظ جبران ترجمه مطالعه تولید تهیه کشف نابودی خواندن نوشتن دیدن شنیدن گفتن کشتن خریدن فروش فهم درک بیان تحمل رفع"));
/// Of what a man has, when «خود را» follows: «تا اعتراض خود را برسانند»
static OWN: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "رزومه اعتراض نظر کار وقت زندگی کتاب خانه پول حرف سخن راه لباس زبان خشم درد عشق علاقه مخالفت موافقت رضایت تصمیم حق وظیفه تلاش فعالیت سفر درس نامه داستان قصه اسلحه شمشیر اسب جان عمر جوانی کودکی خواب غذا شغل \
     مقام هویت فرهنگ تاریخ کشور وطن شهر روستا گذشته آینده آرزو هدف نقش سهم ارزش قدرت نیرو اعتماد احترام محبت دوستی صدا چهره صورت چشم دست پا سر موی اتاق میز ماشین"));
/// A size of a thing, only ever said of a noun: «برد اخیر او»
static ONLY_OF_A_NOUN: LazyLock<HashSet<&str>> = LazyLock::new(|| set("اخیر مذکور مزبور کنونی نامبرده برگزیده"));
/// How many of what: «چهار مورد اتهام», «سه نفر کارگر»
static COUNTER: LazyLock<HashSet<&str>> = LazyLock::new(|| set("مورد نفر عدد دانه جلد فقره رأس راس کیلو متر لیتر تن دستگاه جفت"));
static FIGURE: LazyLock<HashSet<&str>> = LazyLock::new(|| set(
    "دو سه چهار پنج شش هفت هشت نه ده یازده دوازده سیزده چهارده پانزده شانزده هفده هجده نوزده بیست سی چهل پنجاه شصت هفتاد هشتاد نود صد دویست سیصد هزار چند چندین"));

/// Whether the «-e» that the model left out has to be there
fn lacks(words: &[&str], key: &[String], pw: &[String], i: usize) -> bool {
    let at = |k: usize| key.get(k).map_or("", String::as_str);
    let before = if i > 0 && !stop(words[i - 1]) { at(i - 1) } else { "" };
    let (me, next, then) = (at(i), at(i + 1), if stop(words[i + 1]) { "" } else { at(i + 2) });
    if me == next || ends(next) || words[i + 1].contains('\u{064b}') {
        return false;
    }
    match me {
        // «کتابی ویژه کودکان»; «به ویژه مردم» is «above all», «افراد ویژه» are special themselves
        "ویژه" => return before != "به" && !before.ends_with("به") && (i == 0 || !pw[i - 1].ends_with('1')) && !matches!(next, "این" | "آن"),
        "شماره" => return !matches!(before, "این" | "آن" | "هر" | "چه" | "یک") && !matches!(next, "این" | "آن" | "هر" | "ها"),
        "باعث" => return !matches!(next, "این" | "آن") || ends(then),
        "تمامی" => return true,
        "هم\u{200c}سن" | "همسن" => return !ends(next),
        // «برد این موشک هزار کیلومتر است»: its range
        "برد" if i == 0 && matches!(next, "این" | "آن") => return key.iter().any(|w| matches!(w.as_str(), "کیلومتر" | "متر" | "مایل")),
        "نحوه" | "شیوه" | "مجموعه" if before != "این" && before != "آن" => return !matches!(next, "این" | "آن" | "ای"),
        // «به سمت شمال فنلاند»
        "شمال" | "جنوب" | "شرق" | "غرب" => return matches!(before, "در" | "از" | "به" | "سمت" | "طرف" | "سوی") && !matches!(next, "شرقی" | "غربی" | "این" | "آن") && !next.starts_with("بر")
            // («به جنوب سرازیر می‌شود», «به شمال سفر کرد»)
            && !["کرد", "کن", "شد", "شو", "می\u{200c}ک", "می\u{200c}ش", "نمی\u{200c}ک", "نمی\u{200c}ش"].iter().any(|v| then.starts_with(v)),
        _ => {}
    }
    // «برادر بزرگ تو»
    if matches!(me, "بزرگ" | "کوچک") && matches!(next, "تو" | "من" | "او" | "ما" | "شما") && ["برادر", "خواهر", "پسر", "دختر", "عموی", "دایی"].contains(&before) && pw[i - 1].ends_with('1')
        // («برادر بزرگ تو خانه نشسته بود»: in the house)
        && !(next == "تو" && pw.get(i + 1).is_some_and(|p| p.starts_with("tu"))) {
        return true;
    }
    // «شوهر ندارت»: your poor husband («شوهر ندارم»: I have none)
    if matches!(next, "ندارت" | "ندارش") {
        return !ends(me);
    }
    if ONLY_OF_A_NOUN.contains(next) {
        return !(next == "برگزیده" && ends(then) && !then.is_empty()) && !IS.contains(then) && (!ends(me) || me == "برد" && i == 0) && !matches!(me, "این" | "آن" | "هر" | "یک" | "های" | "دو" | "سه" | "چند") && !me.ends_with('ی');
    }
    if next == "خود" && then == "را" {
        return OWN.contains(me) && !matches!(before, "این" | "آن" | "هر");
    }
    ACT.contains(me) && matches!(next, "این" | "آن") && !ends(then) && (before == "برای" || i > 0 && !stop(words[i - 1]) && pw[i - 1].ends_with('1'))
}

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
    // «در ضمن یادت نرود»: adverbial "by the way", no ezafe on ضمن
    if me == "ضمن" && before == "در" && !matches!(next, "این" | "آن" | "صحبت" | "سخنان" | "گفتگو" | "بحث" | "کار") {
        return true;
    }
    // «شیشه ترک خورد»: subject before compound verb ترک خورد/برداشت takes no ezafe
    if next == "ترک" && matches!(then, "خورد" | "خورده" | "برداشت" | "برداشته" | "می\u{200c}خورد" | "میخورد") {
        return true;
    }
    // «آخر این اضطراب هلاکم می\u{200c}کند»: after all («آخر این هفته»: its end)
    if me == "آخر" && (i == 0 || stop(words[i - 1])) && matches!(next, "این" | "آن") {
        return !matches!(then, "هفته" | "ماه" | "سال" | "داستان" | "قصه" | "کتاب" | "راه" | "خیابان" | "کوچه" | "شب" | "فیلم" | "بازی" | "جاده" | "کار" | "ماجرا" | "صفحه" | "فصل" | "خط" | "بحث" | "");
    }
    // «زندگی همه مال بیگانگان باشد»: all of it
    if me == "زندگی" && next == "همه" && !then.is_empty() && !ends(then) && then != "مردم" && then != "ما" {
        return true;
    }
    // «در کشور این همه عیب\u{200c}جو نبود»
    if next == "این" && then == "همه" && before == "در" {
        return true;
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
    // «در راه مرد و او ماند», «از ترس مردم!»: verb «died», not a noun taking ezafe
    if next == "مرد" && pw[i + 1] == "mord" || next == "مردم" && pw[i + 1] == "mordam" {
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
    // «چهار مورد اتهام», «سه نفر کارگر»; but «دو مورد اول», «هر دو نفر ما»
    if COUNTER.contains(me) && FIGURE.contains(before) && !stop(words[i - 1]) {
        return !STATE.contains(next) && !matches!(next, "اهل" | "اول" | "دوم" | "سوم" | "آخر" | "آخری" | "اخیر" | "دیگر" | "دیگه" | "بالا" | "زیر" | "ما" | "شما" | "آن\u{200c}ها" | "آنها" | "بعدی" | "قبلی" | "باقی\u{200c}مانده" | "باقیمانده" | "مهم" | "فوق" | "مذکور" | "مربع" | "مکعب" | "گذشته")
            && !next.ends_with("شان") && !next.ends_with("مان");
    }
    // «روز غم همدم\u{200c}هایم غرق اشک شدند», «مقصود فنا بود»
    if me == "غم" && before == "روز" || (me, next) == ("مقصود", "فنا") {
        return true;
    }
    // «برای جنگ مسلح کردن», «به نیرنگ متوسل شدن»: what is done, not what the war is like
    if me == "جنگ" && next == "مسلح" || next == "متوسل" {
        return true;
    }
    // «خرم آباد»: one name in two words
    if next == "آباد" && matches!(me, "خرم" | "نجف" | "حسین" | "علی" | "عباس" | "اسلام" | "سعادت" | "حسن" | "کریم" | "رحیم" | "دولت" | "عشق" | "شاه" | "ملک" | "مهر" | "فتح" | "نصرت" | "یوسف" | "امین" | "صالح" | "نازی") {
        return true;
    }
    if matches!((me, next), ("دختر", "خانم") | ("دختر", "خانم\u{200c}ها") | ("آقا", "پسر") | ("پسر", "بچه") | ("دختر", "بچه")) {
        return true;
    }
    if matches!(next, "به" | "بدیشان" | "بدو" | "بدان" | "بدین") {
        return true;
    }
    // «دوان دوان از راه رسید»: reduplicated manner adverb takes no ezafe
    if me == "دوان" && (next == "دوان" || before == "دوان") {
        return true;
    }
    // «هنر ذاتاً و مستقیماً»: nothing takes an ezafe before a tanwin adverb («اً»)
    if words[i + 1].contains('\u{064b}') {
        return !BEFORE_ALL.contains(me);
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
        assert_eq!(settle(text, ph.to_string(), &|_| false), want, "{text}");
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
    fn the_e_that_was_left_out_is_put_back() {
        read("آخرین شماره پادکست را شنیدم", "?Axarin SomAre pAdkast rA Senidam", "?Axarin SomAreye1 pAdkast rA Senidam");
        read("سایتی است ویژه فعالیت\u{200c}های هنری", "sAyti ?ast vi;e fa??AliyathAye1 honari", "sAyti ?ast vi;eye1 fa??AliyathAye1 honari");
        read("برد اخیر او", "bord ?axir ?u", "borde1 ?axir ?u");
        read("برد این موشک هزار کیلومتر است", "bord ?in muSak hezAr kilometr ?ast", "borde1 ?in muSak hezAr kilometr ?ast");
        read("سفر باعث کسب تجربه می\u{200c}شود", "safar bA?es kasbe1 tajrobe miSavad", "safar bA?ese1 kasbe1 tajrobe miSavad");
        read("نحوه درمان این بیماری", "nahveye1 darmAn ?in bimAri", "nahveye1 darmAne1 ?in bimAri");
        read("به سمت شمال فنلاند رفتند", "be samte1 SomAl fanlAnd raftand", "be samte1 SomAle1 fanlAnd raftand");
        read("تا اعتراض خود را برسانند", "tA ?e?terAz xod rA beresAnand", "tA ?e?terAze1 xod rA beresAnand");
        // where it does not belong
        for (text, ph) in [("به ویژه مردم شهر", "be vi;e mardome1 Sahr"), ("این باعث شد", "?in bA?es Sod"), ("به شمال رفتند", "be SomAl raftand"), ("مرد خود را کشت", "mard xod rA koSt"),
            ("این شماره را بگیر", "?in SomAre rA begir"), ("بعد از درمان، این مرد", "ba?d ?az darmAn ?in mard")] {
            read(text, ph, ph);
        }
        read("در چهار مورد اتهام گناهکار شد", "dar CahAr morede1 ?ettehAm gonAhkAr Sod", "dar CahAr mored ?ettehAm gonAhkAr Sod");
        read("دو مورد دیگر هم هست", "do morede1 digar ham hast", "do morede1 digar ham hast");
        read("در خرم آباد بودم", "dar xorrame1 ?AbAd budam", "dar xorram ?AbAd budam");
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

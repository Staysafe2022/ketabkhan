//! Who speaks in a story, so that its characters can be read in voices of their own: «مادرش گفت: …», « », and lines that
//! begin with a dash. What is not clear is the narrator's: a wrong voice is worse than none.

use std::collections::{HashMap, HashSet};

/// Somebody's words: a paragraph, from and to (in bytes), and who says them (a character's key, see [`Cast`])
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub para: usize,
    pub start: usize,
    pub end: usize,
    pub who: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum K { Word, Stop, Comma, Colon, Open, Close, Dash, Mark }

#[derive(Clone, Debug)]
struct Tok { w: String, at: usize, end: usize, k: K }

// ---------------------------------------------------------------- the words of the language

/// Past stems (the third person's past)
const PAST: &[&str] = &["پاشد", "کرد", "شد", "بود", "گفت", "رفت", "آمد", "زد", "دید", "داشت", "نشست", "گرفت", "گذاشت", "ایستاد", "افتاد", "رسید", "پرسید", "شنید", "خواست", "توانست", "دانست", "ریخت",
    "انداخت", "ساخت", "شناخت", "فروخت", "آموخت", "سوخت", "پخت", "یافت", "خوابید", "پرید", "دوید", "کشید", "پیچید", "ترسید", "خندید", "چرخید", "جوید", "لرزید", "پاشید", "بوسید", "پوشید", "فهمید",
    "بخشید", "چسبید", "نوشت", "گشت", "برگشت", "برداشت", "گذشت", "جست", "شست", "بست", "داد", "فرستاد", "گریخت", "کوشید", "بارید", "تابید", "درخشید", "جنبید", "غلتید", "مکید", "بلعید", "کوبید",
    "جنگید", "رقصید", "وزید", "رویید", "تراشید", "خراشید", "تکانید", "پسندید", "نالید", "لندید", "گردید", "چید", "خرید", "دزدید", "مالید", "لغزید", "نگریست", "گریست", "زیست", "آویخت", "آمیخت", "شکافت", "کاشت",
    "نواخت", "پرداخت", "پنداشت", "برد", "خورد", "آورد", "سپرد", "شمرد", "فشرد", "خواند", "ماند", "راند", "نشاند", "رساند", "پوشاند", "خواباند", "چرخاند", "ترساند", "گرداند", "برگرداند", "دواند", "پراند", "لرزاند",
    "تکاند", "چسباند", "گنجاند", "پیچاند", "جنباند", "کشاند", "چشاند", "نوشاند", "خوراند", "فهماند", "دوخت", "افروخت", "پذیرفت", "خفت", "آشفت", "برآشفت", "شکست", "بایست", "آراست", "برخاست", "برخواست", "درآورد",
    "برآورد", "درآمد", "برآمد", "درگذشت", "جهید", "لیسید", "چشید", "بویید", "خزید", "لنگید", "لولید", "تپید", "خشکید", "ترکید", "پلکید", "قاپید", "چاپید", "غرید", "توپید", "زایید", "پایید", "سایید", "آفرید", "برید",
    "درید", "چرید", "نوشید", "جوشید", "خروشید", "نهاد", "گشاد", "زاد", "نمود", "فرمود", "افزود", "ربود", "سرود", "آسود", "گشود", "پیمود", "پاسید", "رنجید", "گنجید", "ارزید", "چکید", "سرید", "رمید", "لمید", "پوسید",
    "پرستید", "پرورد", "گزید", "گسیخت", "انگیخت", "برانگیخت", "بیخت", "تاخت", "باخت", "گداخت", "شتافت", "بافت", "تافت", "کوفت", "روفت", "رفتید", "گندید", "چلاند", "سوزاند", "شناساند", "میراند", "خنداند", "گریاند"];

/// Present stems, without «می» and «ب»
const PRESENT: &[&str] = &["کن", "شو", "رو", "آی", "آ", "ده", "گوی", "گو", "زن", "بین", "دار", "خور", "بر", "گیر", "گذار", "ذار", "ایست", "افت", "رس", "پرس", "شنو", "خواه", "خوا", "توان", "تون", "دان", "دون", "ریز", "انداز",
    "نداز", "ساز", "شناس", "فروش", "آموز", "سوز", "پز", "یاب", "خواب", "پر", "دو", "کش", "پیچ", "ترس", "خند", "چرخ", "جو", "جوی", "لرز", "پاش", "بوس", "پوش", "فهم", "بخش", "چسب", "نویس", "گرد", "برگرد", "بردار", "گذر",
    "جه", "شوی", "شور", "بند", "میر", "فرست", "گریز", "کوش", "بار", "تاب", "درخش", "جنب", "غلت", "مک", "بلع", "کوب", "جنگ", "رقص", "وز", "روی", "تراش", "خراش", "پسند", "نال", "چین", "خر", "دزد", "مال", "لغز", "نگر", "گری",
    "آویز", "آمیز", "شکاف", "کار", "نواز", "پرداز", "پندار", "خوان", "خون", "مان", "مون", "ران", "نشین", "شین", "نشان", "نشون", "رسان", "آور", "آر", "یار", "سپار", "شمار", "شمر", "فشار", "دوز", "پذیر", "شکن", "باش", "خیز", "لیس", "چش",
    "بوی", "خز", "آفرین", "زای", "پای", "سای", "افزای", "گشای", "فرمای", "نمای", "ربای", "سرای", "خوابان", "ترسان", "پوشان", "چرخان", "گردان", "برگردان", "دوان", "پران", "لرزان", "تکان", "چسبان", "سوزان", "خوران", "فهمان", "کشان", "لند",
    "باف", "تاز", "باز", "گداز", "شتاب", "روب", "بای", "پا", "جنبان", "پلک", "رنج", "گنج", "ارز", "چک", "پرست", "پرور", "پیمای", "آسای", "خروش", "جوش", "نوش", "چر", "در"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum T { Past, Was, Now, May, Do }

/// A finite verb: its person (1, 2, 3 and the plurals 4, 5, 6) and tense: past, «می‌کرد», «می‌کند», «بکند», «بکن»
fn verb(w: &str) -> Option<(u8, T)> {
    match w {
        "است" | "ست" | "نیست" | "هست" | "دارد" | "ندارد" | "داره" | "نداره" | "نیس" => return Some((3, T::Now)),
        "هستم" | "نیستم" | "دارم" | "ندارم" | "ام" => return Some((1, T::Now)),
        "هستی" | "نیستی" | "داری" | "نداری" => return Some((2, T::Now)),
        "هستیم" | "نیستیم" | "داریم" | "نداریم" | "ایم" => return Some((4, T::Now)),
        "هستید" | "نیستید" | "دارید" | "ندارید" | "دارین" | "ندارین" | "اید" | "هستین" => return Some((5, T::Now)),
        "هستند" | "نیستند" | "دارند" | "ندارند" | "اند" | "هستن" => return Some((6, T::Now)),
        "خواهم" | "نخواهم" => return Some((1, T::Now)),
        "خواهی" | "نخواهی" => return Some((2, T::Now)),
        "خواهد" | "نخواهد" => return Some((3, T::Now)),
        "خواهیم" | "نخواهیم" => return Some((4, T::Now)),
        "خواهید" | "نخواهید" => return Some((5, T::Now)),
        "خواهند" | "نخواهند" => return Some((6, T::Now)),
        "بیا" | "نیا" | "بایست" | "وایستا" | "پاشو" | "بدو" | "برگرد" | "بردار" | "باش" | "نباش" | "کن" | "نکن" | "مکن" | "شو" | "نشو" | "بگذار" | "بذار" | "نگذار" | "مباش" | "یالله" | "بنشین" | "بشین" | "ببین" | "بگو" | "نگو" | "مگو"
            | "برو" | "نرو" | "مرو" | "بده" | "نده" | "مده" => return Some((2, T::Do)),
        "بیایید" | "بیائید" | "بیاید" | "نیایید" | "کنید" | "نکنید" | "بیاین" | "پاشید" | "کنین" | "نکنین" | "شوید" | "بفرمایید" | "بفرمائید" | "بفرما" => return Some((5, T::Do)),
        // (not verbs, or not surely)
        "مردم" | "مردی" | "مرد" | "کشتی" | "زنی" | "ماندنی" | "راستی" | "بند" | "بار" | "باز" | "نشان" | "بخش" | "ببر" | "در" | "بر" | "بودن" | "بشر" | "ناز" | "نماز" | "نو" | "نان" | "نام" | "بام" | "نیم" | "بیم" | "بید" | "امید"
            | "شدید" | "جدید" | "سفید" | "خورشید" | "کلید" => return None,
        _ => {}
    }
    let pre = |s: &'static str| w.strip_prefix(s).filter(|r| !r.is_empty());
    let mi = ["نمی\u{200c}", "می\u{200c}", "برمی\u{200c}", "برنمی\u{200c}", "درمی\u{200c}", "درنمی\u{200c}", "وامی\u{200c}", "ورمی\u{200c}", "فرومی\u{200c}"].iter().find_map(|p| pre(p))
        .map(|r| (r, true)).or_else(|| ["نمی", "می"].iter().find_map(|p| pre(p)).map(|r| (r, false)));
    const ENDS: &[(&str, u8)] = &[("یم", 4), ("ید", 5), ("ین", 5), ("ند", 6), ("م", 1), ("ی", 2), ("", 3)];
    if let Some((r, sure)) = mi {
        for (e, p) in ENDS {
            if let Some(s) = r.strip_suffix(e) && PAST.contains(&s) { return Some((*p, T::Was)); }
        }
        for (e, p) in [("یم", 4), ("ید", 5), ("ین", 5), ("ند", 6), ("ن", 6), ("م", 1), ("ی", 2), ("د", 3), ("ه", 3)] {
            if let Some(s) = r.strip_suffix(e) && PRESENT.contains(&s) { return Some((p, T::Now)); }
        }
        if !sure { return if matches!(w, "میگه" | "میگن" | "میاد" | "میره" | "میشه" | "میکنه") { Some((3, T::Now)) } else { None }; }
        // (a verb that is not in the lists: «می‌» says that it is one)
        for (e, p) in [("یم", 4), ("ید", 5), ("ند", 6), ("م", 1), ("ی", 2)] {
            if r.ends_with(e) && r.chars().count() > 2 { return Some((p, T::Now)); }
        }
        return Some((3, T::Now));
    }
    for (s, neg) in [(w, false), (w.strip_prefix('ن').unwrap_or(""), true), (w.strip_prefix("نی").unwrap_or(""), true)] {
        if s.is_empty() { continue; }
        for (e, p) in ENDS {
            if let Some(x) = s.strip_suffix(e) && (PAST.contains(&x) || neg && w.starts_with("نی") && PAST.contains(&format!("آ{x}").as_str())) {
                return Some((*p, T::Past));
            }
        }
    }
    let may = |s: &str| [("یم", 4), ("ید", 5), ("ین", 5), ("ند", 6), ("ن", 6), ("م", 1), ("ی", 2), ("د", 3), ("ه", 3)].iter().find_map(|(e, p)| s.strip_suffix(e).filter(|x| PRESENT.contains(x) && x.chars().count() > 1).map(|_| *p));
    for p in ["بی", "ب", "نی", "ن", "بر", "در"] {
        if let Some(r) = pre_of(w, p) {
            let long = if p.ends_with('ی') { format!("آ{r}") } else { r.to_string() };
            if let Some(n) = may(&long) && !(p == "ن" && r.chars().count() < 4) && !matches!(w, "بدن" | "بدی" | "برده" | "بازی" | "بنده" | "برنده" | "نبرد" | "بلند" | "بچه" | "برم" | "دره" | "درد" | "برد") {
                return Some((n, if n == 2 || n == 5 { T::Do } else { T::May }));
            }
            if matches!(p, "ب" | "بی" | "ن") && PRESENT.contains(&long.as_str()) && long.chars().count() > 2 && !matches!(w, "بدر" | "بکار" | "بخش" | "بمان" | "نبین" | "نساز" | "نکوش" | "بچین" | "بدان" | "بدون") {
                return Some((2, T::Do));
            }
        }
    }
    match w {
        "بدان" | "بمان" => Some((2, T::Do)),
        "کنم" | "شوم" | "باشم" | "دهم" | "روم" | "بدهم" | "گویم" => Some((1, T::May)),
        "کنی" | "شوی" | "باشی" | "دهی" => Some((2, T::May)),
        "کند" | "شود" | "باشد" | "دهد" => Some((3, T::May)),
        "کنیم" | "شویم" | "باشیم" | "دهیم" | "رویم" => Some((4, T::May)),
        "باشید" | "دهید" | "روید" => Some((5, T::May)),
        "کنند" | "شوند" | "باشند" | "دهند" => Some((6, T::May)),
        _ => None,
    }
}

fn pre_of<'a>(w: &'a str, p: &str) -> Option<&'a str> {
    w.strip_prefix(p).filter(|r| r.chars().count() > 1)
}

/// Those who can speak in a story, by what they are: f a woman, m a man, n neither or either
const PEOPLE: &[(char, &str)] = &[
    ('f', "ننه مادر مامان مامانی زن زنک زنیکه زنه دختر دخترک دختره خانم خانوم بانو خاتون خاله عمه پیرزن پیره‌زن پیرزنه پیرزنک عروس کنیز کنیزک کلفت دایه خواهر آبجی باجی ملکه شهبانو مادربزرگ ننه‌بزرگ بی‌بی دوشیزه پری عجوزه نامادری زن‌بابا زن‌عمو \
        زن‌دایی مادرزن مادرشوهر خواهرزن دختربچه دخترعمو دخترخاله معشوقه بیوه کدبانو شاهدخت شهدخت"),
    ('m', "مرد مردک مردکه مرده پدر بابا دده داداش برادر عمو دایی پسر پسرک پسره پسربچه پادشاه شاه شاهزاده سلطان وزیر وکیل امیر خان خلیفه بیگ بگ پاشا سردار سرکرده سرباز پاسبان ژاندارم پلیس افسر سرهنگ سرگرد استوار گروهبان قاضی ملا آخوند شیخ درویش \
        گدا چوپان دهقان دهاتی روستایی کشاورز باغبان آشپز نانوا قصاب بقال عطار تاجر بازرگان حاجی حاج کربلایی کبله مشدی مشهدی مش آقا آقای آقاجان ارباب کدخدا مباشر نوکر غلام مهتر نجار آهنگر بنا عمله کارگر استاد اوستا شاگرد معلم مدیر ناظم دبیر دکتر حکیم \
        طبیب پزشک مهندس راننده شوفر پیرمرد پیره‌مرد پیرمرده جوان جوانک جوانمرد پهلوان راهزن دزد جلاد داروغه شوهر داماد پدربزرگ بابابزرگ پسرعمو پسردایی پسرخاله شکارچی صیاد ماهیگیر خارکن کچل کچلک کوسه درزی قهوه‌چی دربان نگهبان ایلخی‌بان ساربان \
        کشیش مسلمان ارمنی بزاز پینه‌دوز چاروادار سقا سلمانی دلاک مؤذن اذان‌گو اذانگو عموجان کدخدای ولیعهد فرمانده سرکارگر رئیس رییس بازرس رفتگر سپور دوره‌گرد طوطی‌فروش آسیابان قناد چاه‌کن کله‌پز حلوافروش خیاط نوکرها غلامها غلام‌ها حرامیان سربازها"),
    ('n', "جوجه جوجه‌ها روباه روباهه گرگ گرگه خرس شیر پلنگ خرگوش گربه سگ سگه موش کلاغ کلاغه گنجشک کبوتر کفتر خروس مرغ اردک غاز قاز بلبل طوطی هدهد سیمرغ عقاب شتر اسب الاغ خر گاو گوساله بز بزه بزغاله گوسفند بره قوچ میش ماهی قورباغه مار مارمولک خرچنگ عقرب مورچه \
        زنبور پروانه عنکبوت کرم آهو شغال طاووس لک‌لک چلچله سوسک میمون فیل دیو دیوه اژدها غول جن فرشته عزراییل عزرائیل خداوند خدا بچه بچه‌ها کودک نوزاد دوست رفیق همسایه همکار همکلاسی مسافر مهمان صاحبخانه صاحب‌خانه فروشنده خریدار مشتری خبرنگار \
        نویسنده شاعر عروسک آدمک سرنشین گوینده کسی دیگری یکی اولی دومی سومی چهارمی پنجمی ششمی هفتمی اولیها جماعت مردم سایه صدا صدایی"),
];

/// Names of people, by which a man is told from a woman
const WOMEN: &str = "اولدوز سارا مریم فاطمه زهرا زینب کلثوم پریا نگار لیلا لیلی شیرین زیور زری زیبا طاهره صغری کبری ربابه رباب سکینه خدیجه معصومه نرگس گلناز گلنار پروین پروانه مهین مهری مینا مینو ژاله لاله نسرین نسترن سوسن شهلا شهین آذر آلما سولماز آیدا آیلین تلخون انارخاتون گلپری شهرزاد فرنگیس منیژه تهمینه رودابه سودابه گردآفرید آنا ماریا سوفیا الیزابت مری";
const MEN: &str = "یاشار علی حسن حسین محمد احمد محمود قاسم رضا مهدی جعفر نوروز بهرام حمزه ابراهیم اسماعیل موسی عیسی یوسف یعقوب داوود داود سلیمان ایوب صالح هادی حمید سعید مجید رشید کریم رحیم صمد بهروز بهمن بهزاد فریدون ایرج رستم سهراب اسفندیار سیاوش کاوه اسکندر خسرو فرهاد حاتم \
    ذوالفقار غضنفر عباس اکبر اصغر باقر کاظم نقی تقی مراد مرتضی مصطفی پولاد صاحبعلی احمدحسین کوراوغلو ایواز دومرول ستارخان یاشا آدی بودی ملک‌محمد ملک‌ابراهیم ملک‌جمشید لطیف کامران منوچهر هوشنگ داریوش کورش جمشید بیژن امیرارسلان جان پیتر پل ژان ایوان";

/// Words that open or colour a clause and are never a name
const ASIDE: &str = "بعد بعدا بعداً آنوقت آن‌وقت آنگاه آن‌گاه سپس ناگهان ناگاه یکهو یکدفعه یک‌دفعه یکمرتبه یک‌مرتبه روزی شبی فردا فردایش عاقبت بالاخره سرانجام آخر آخرش آخرسر خلاصه القصه باری باز بازهم دوباره صبح ظهر عصر شب حالا اینک ناچار فوراً فورا فوری زود زودی آرام آهسته یواش یواشکی \
    بلند بلندبلند بلندتر آهسته‌تر فقط هم نیز هی همیشه همه‌اش مدام گاهی گاه‌گاهی گاهگاهی اول اولش دیگر تازه خودمانی دستپاچه ناراحت عصبانی خشمگین غمگین شاد خوشحال ناامید نومید دلخور همینطور همینطوری همان‌طور همانطور هنوز اما ولی لیکن ولیکن پس و یا نه آری بله البته امروز دیروز امشب دیشب \
    تندتند تند زیرلب سرآخر همانجا همان‌جا آنجا اینجا سرحال مثلا مثلاً ضمنا ضمناً گریان خندان خندان‌خندان گریه‌کنان خنده‌کنان نالان لرزان هراسان ترسان حیران شتابان دوان‌دوان خواب‌آلود خواب‌آلوده غضبناک آشفته پریشان جدی خونسرد بلافاصله همزمان هم‌زمان یکصدا هم‌صدا همآواز یک‌صدا مرتب پشت‌سرهم راستی انگار انگاری گویی گوئی ناخودآگاه اکنون روزگاری یکبار یک‌بار بنابراین بنابر‌این هنگامی‌که";
/// Prepositions
const TO: &str = "به از با در بر برای روی رو توی تو زیر پشت پیش کنار جلو جلوی سر دم میان بین نزدیک بدون مثل دنبال طرف سوی بالای پایین دور لب پای وسط بیرون داخل بی همراه درباره بخاطر ضمن موقع هنگام وقت بیخ بغل روبروی";
/// Words that stand for somebody named before
const HE: &str = "او وی این آن آنها آن‌ها اینها این‌ها آنان ایشان خودش خود خودشان همه هردو هر‌دو همگی هیچکس هیچ‌کس هیچکدام هرکس هرکه دوتایی سه‌تایی دوتاییشان همه‌شان هردوشان هیچکدامشان کی چه";
/// What belongs to a body or to a voice: «زبان اولدوز به تته‌پته افتاد» is still about اولدوز
const OF: &str = "چشم چشمش چشمهای چشم‌های دل دلش زبان زبانش رنگ صدا صدای دهن دهان خنده گریه حرف حرفهای حرف‌های سخن سخنان اشک اشکهای سر دست دستهای دست‌های پای قلب نفس لب لبهای لب‌های صورت قیافه حال حوصله اوقات خواب فکر بغض نوبت";
/// Words that open a clause inside another
const WHEN: &str = "که وقتی وقتیکه وقتی‌که تا همینکه همین‌که چون اگر هرچند گرچه اگرچه چونکه زیرا هنگامی موقعی زمانی";

struct Lists { people: HashMap<&'static str, char>, aside: HashSet<&'static str>, to: HashSet<&'static str>, he: HashSet<&'static str>, of: HashSet<&'static str>, when: HashSet<&'static str> }

fn lists() -> &'static Lists {
    static L: std::sync::OnceLock<Lists> = std::sync::OnceLock::new();
    L.get_or_init(|| {
        let mut people = HashMap::new();
        for (sex, words) in PEOPLE { people.extend(words.split_whitespace().map(|w| (w, *sex))); }
        people.extend(WOMEN.split_whitespace().map(|w| (w, 'F')));
        people.extend(MEN.split_whitespace().map(|w| (w, 'M')));
        let set = |s: &'static str| s.split_whitespace().collect();
        Lists { people, aside: set(ASIDE), to: set(TO), he: set(HE), of: set(OF), when: set(WHEN) }
    })
}

/// A word as the lists write it: one spelling of ی and ک, no vowel signs
fn norm(w: &str) -> String {
    let mut out = String::with_capacity(w.len());
    for c in w.chars() {
        match c {
            'ي' | 'ى' => out.push('ی'),
            'ك' => out.push('ک'),
            'ۀ' => out.push('ه'),
            'أ' | 'إ' => out.push('ا'),
            '\u{64b}'..='\u{652}' | '\u{654}' | '\u{670}' | '\u{640}' => {}
            c => out.push(c),
        }
    }
    // «خانه‌ی», «ننه‌ی»: the «ی» that joins a word to the next is no part of it
    for e in ["ه\u{200c}ی", "ه\u{200c}\u{200c}ی"] {
        if out.ends_with(e) { out.truncate(out.len() - (e.len() - 2)); }
    }
    out
}

fn toks(text: &str) -> Vec<Tok> {
    let cs: Vec<(usize, char)> = text.char_indices().collect();
    let word = |c: char| c.is_alphanumeric() || c == '\u{200c}' || matches!(c, '\u{64b}'..='\u{652}' | '\u{654}' | '\u{670}' | '\u{640}');
    let mut out: Vec<Tok> = Vec::new();
    let mut i = 0;
    let mut straight = false;
    while i < cs.len() {
        let (at, c) = cs[i];
        if c.is_whitespace() { i += 1; continue; }
        // Tatweel dialogue prefix «ـ …» at paragraph start
        if c == '\u{640}' && out.is_empty() && cs.get(i + 1).is_some_and(|x| x.1.is_whitespace()) {
            i += 1;
            out.push(Tok { w: c.to_string(), at, end: cs.get(i).map_or(text.len(), |x| x.0), k: K::Dash });
            continue;
        }
        if word(c) && c != '\u{200c}' {
            let from = i;
            while i < cs.len() && word(cs[i].1) { i += 1; }
            let end = cs.get(i).map_or(text.len(), |x| x.0);
            out.push(Tok { w: norm(text[at..end].trim_end_matches('\u{200c}')), at, end, k: K::Word });
            debug_assert!(from < i);
            continue;
        }
        let digit = |j: usize| cs.get(j).is_some_and(|x| x.1.is_numeric());
        let k = match c {
            '.' if i > 0 && digit(i - 1) && digit(i + 1) => K::Mark,
            '.' | '!' | '?' | '؟' | '…' => K::Stop,
            '،' | ',' | '؛' | ';' => K::Comma,
            ':' => K::Colon,
            '«' | '“' | '„' => K::Open,
            '»' | '”' => K::Close,
            '"' => {
                // Handle multi-paragraph straight quotes: a quote preceded by word/punctuation and followed by whitespace/end closes.
                let prev_ch = if i > 0 { Some(cs[i - 1].1) } else { None };
                let next_ch = cs.get(i + 1).map(|x| x.1);
                if !straight && prev_ch.is_some_and(|p| !p.is_whitespace()) && next_ch.is_none_or(|n| n.is_whitespace() || matches!(n, '.' | '،' | ',' | '؛' | ';' | '!' | '?' | '؟')) {
                    K::Close
                } else {
                    straight = !straight;
                    if straight { K::Open } else { K::Close }
                }
            }
            '-' | '–' | '—' | '−' => K::Dash,
            _ => K::Mark,
        };
        i += 1;
        out.push(Tok { w: c.to_string(), at, end: cs.get(i).map_or(text.len(), |x| x.0), k });
    }
    out
}

// ---------------------------------------------------------------- «گفت:»

/// The first-person endings aside, whether the tokens before `end` close with a verb of saying: where it begins, and its person
fn saying(t: &[Tok], end: usize) -> Option<(usize, u8)> {
    let w = |back: usize| end.checked_sub(back).and_then(|i| t.get(i)).filter(|x| x.k == K::Word).map_or("", |x| x.w.as_str());
    let last = w(1);
    if last.is_empty() { return None; }
    let person = |stem: &str, s: &str| [("", 3u8), ("ند", 6), ("م", 1), ("یم", 4), ("ی", 2), ("ید", 5), ("ش", 3)].iter().find(|(e, _)| s.strip_suffix(e) == Some(stem)).map(|x| x.1);
    let spaced_mi = w(2) == "می";
    let start_simple = if spaced_mi { end - 2 } else { end - 1 };
    let bare = last.strip_prefix("می\u{200c}").or_else(|| last.strip_prefix("می").filter(|r| r.starts_with("گفت") || r.starts_with("پرسید") || r.starts_with("گوید") || r.starts_with("گویند") || r.starts_with("پرسد") || r.starts_with("پرسند"))).unwrap_or(last);
    let has_mi = spaced_mi || bare != last;
    for stem in ["گفت", "پرسید", "فرمود", "غرید", "توپید", "نالید", "لندید", "افزود", "جیرجیر\u{200c}کرد", "اندیشید", "گفتا"] {
        if let Some(p) = person(stem, bare) { return Some((start_simple, p)); }
    }
    match bare {
        "گوید" | "پرسد" | "گه" | "پرسه" | "فرماید" => return Some((start_simple, 3)),
        "گویند" | "پرسند" | "گن" => return Some((start_simple, 6)),
        "گویم" | "پرسم" | "گم" if has_mi => return Some((start_simple, 1)),
        "گوییم" | "گوئیم" | "پرسیم" => return Some((start_simple, 4)),
        "گویی" | "گوئی" | "پرسی" | "گی" if has_mi => return Some((start_simple, 2)),
        _ => {}
    }
    if matches!(last, "میگه" | "می\u{200c}گه" | "میگوید" | "میگن" | "می\u{200c}گن") {
        return Some((end - 1, if last.ends_with('ن') { 6 } else { 3 }));
    }
    // «گفته بود», «گفته است», «جواب داده بود», «فریاد زده بود»
    if matches!(w(2), "گفته" | "پرسیده") && let Some((p, _)) = verb(last) { return Some((end - 2, p)); }
    fn trim_noun(raw: &str) -> &str {
        let s = raw.trim_end_matches("\u{200c}ای");
        s.strip_suffix('ی').filter(|n| matches!(*n, "فریاد" | "جیغ" | "نعره" | "بانگ" | "داد" | "نهیب" | "تشر" | "جواب" | "پاسخ" | "لبخند" | "صدا" | "فحش")).unwrap_or(s)
    }
    if let Some((p, _)) = verb(last) {
        let n3 = trim_noun(w(3));
        let perf = (w(2) == "زده" && matches!(n3, "داد" | "فریاد" | "صدا" | "جیغ" | "بانگ" | "نعره" | "نهیب" | "تشر" | "هوار" | "عربده" | "هی" | "غر" | "لبخند" | "زار"))
            || (w(2) == "کشیده" && matches!(n3, "داد" | "فریاد" | "جیغ" | "نعره" | "هوار" | "عربده" | "زوزه"))
            || (w(2) == "داده" && matches!(n3, "جواب" | "پاسخ" | "ندا" | "دستور" | "فرمان" | "ادامه" | "توضیح" | "دلداری" | "سفارش" | "هشدار" | "فحش" | "پیشنهاد" | "تذکر"))
            || (w(2) == "کرده" && matches!(n3, "التماس" | "خواهش" | "اعتراض" | "زمزمه" | "تکرار" | "ناله" | "اضافه" | "اعلام" | "عرض" | "امر" | "صدا" | "سؤال" | "سوال" | "زاری" | "تمنا" | "پچ\u{200c}پچ" | "نجوا" | "اقرار" | "اعتراف" | "جیرجیر" | "فریاد" | "اخطار" | "شکایت" | "تعارف" | "فکر" | "حکم"));
        if perf { return Some((end - 3, p)); }
    }
    let (p, _) = verb(last).or_else(|| spaced_mi.then(|| verb(&format!("می\u{200c}{last}"))).flatten())?;
    let stem = last.strip_prefix("می\u{200c}")
        .or_else(|| last.strip_prefix("می").filter(|r| ["زد", "زن", "کش", "داد", "ده", "دم", "دی", "دن", "کرد", "کن"].iter().any(|s| r.starts_with(s))))
        .unwrap_or(last);
    let is = |list: &[&str]| list.iter().any(|s| stem.strip_prefix(s).is_some_and(|e| matches!(e, "" | "ند" | "م" | "یم" | "ی" | "ید")));
    let noun_back = if spaced_mi { 3 } else { 2 };
    let noun = trim_noun(w(noun_back));
    let one = (is(&["زد", "زن", "زند", "زنه", "زنن"]) && matches!(noun, "داد" | "فریاد" | "صدا" | "جیغ" | "بانگ" | "نعره" | "نهیب" | "تشر" | "هوار" | "عربده" | "هی" | "غر" | "لبخند" | "زار"))
        || (is(&["کشید", "کش", "کشد", "کشه", "کشن"]) && matches!(noun, "داد" | "فریاد" | "جیغ" | "نعره" | "هوار" | "عربده" | "زوزه"))
        || (is(&["داد", "دهد", "ده", "دم", "دی", "دن"]) && matches!(noun, "جواب" | "پاسخ" | "ندا" | "دستور" | "فرمان" | "ادامه" | "توضیح" | "دلداری" | "سفارش" | "هشدار" | "فحش" | "پیشنهاد" | "تذکر"))
        || (is(&["کرد", "کن", "کند", "کنه", "کنن"]) && matches!(noun, "التماس" | "خواهش" | "اعتراض" | "زمزمه" | "تکرار" | "ناله" | "اضافه" | "اعلام" | "عرض" | "امر" | "صدا" | "سؤال" | "سوال" | "زاری" | "تمنا" | "پچ\u{200c}پچ" | "نجوا" | "اقرار" | "اعتراف" | "جیرجیر" | "فریاد" | "اخطار" | "شکایت" | "تعارف" | "فکر" | "حکم"))
        || (is(&["برآورد", "بر\u{200c}آورد"]) && matches!(noun, "فریاد" | "بانگ" | "ناله" | "نعره"));
    if one { return Some((end - noun_back, p)); }
    // «به حرف آمد», «درآمد که:», «دادش بلند شد:», «دنبال حرفش را گرفت:»
    if is(&["آمد"]) && matches!(w(2), "حرف" | "زبان" | "صدا" | "سخن") && w(3) == "به" { return Some((end - 3, p)); }
    if is(&["شد"]) && w(2) == "بلند" && matches!(w(3), "دادش" | "فریادش" | "صداش" | "صدایش") { return Some((end - 3, p)); }
    if is(&["گرفت"]) && w(2) == "را" && matches!(w(3), "حرفش" | "سخنش") && w(4) == "دنبال" { return Some((end - 4, p)); }
    if last == "درآمد" { return Some((end - 1, 3)); }
    None
}

/// What stands before a verb of saying, when it says who speaks
#[derive(Clone, Debug, PartialEq)]
enum Who {
    /// a character by name
    Named(String),
    /// «گفت:» alone, «او گفت:»: somebody already in the story
    Same,
    /// the narrator («گفتم»)
    Me,
    /// not clear
    Lost,
}

/// Names as they are known so far: the key (its words run together), and how often it speaks
#[derive(Default, Clone, Debug)]
pub struct Names {
    lines: HashMap<String, usize>,
    /// the words each key was made of
    words: HashMap<String, Vec<String>>,
    longest: usize,
}

/// A name's words as one key: «آقا کلاغه» and «آقاکلاغه», «مادرش» and «مادر» are the same
fn key(words: &[&str]) -> String {
    let mut n = words.len();
    if n >= 2
        && matches!(words[n - 1], "اش" | "ام" | "ات" | "شان" | "مان" | "تان")
        && lists().people.get(words[n - 2]).is_some_and(|c| c.is_lowercase())
    {
        n -= 1;
    }
    let mut out = String::new();
    for (i, w) in words[..n].iter().enumerate() {
        let w = if i + 1 == n || i == 0 { own(w) } else { w.to_string() };
        out.push_str(&w.replace('\u{200c}', "").replace('آ', "ا"));
    }
    out
}

/// «مادرش», «ننه‌ام», «پدرشان»: whose mother it is does not matter
fn own(w: &str) -> String {
    let kin = |s: &str| {
        let s = s.trim_end_matches('\u{200c}');
        lists().people.get(s).is_some_and(|c| c.is_lowercase()).then(|| s.to_string())
    };
    if kin(w).is_some() && !w.ends_with("ام") { return w.to_string(); }
    for e in ["\u{200c}اش", "\u{200c}ام", "\u{200c}ات", "\u{200c}شان", "\u{200c}مان", "\u{200c}تان", "یشان", "یمان", "یتان", "یش", "یم", "یت", "شان", "مان", "تان", "شون", "مون", "تون", "ش", "م", "ت", "\u{200c}ای", "\u{200c}یی", "یی", "ئی", "ی"] {
        if let Some(s) = w.strip_suffix(e) && let Some(k) = kin(s) { return k; }
    }
    // Non-ZWNJ possessives after final «ه» in old PDFs («ننهاش» -> «ننه», «ننهام» -> «ننه»)
    for e in ["اش", "ام", "ات"] {
        if let Some(s) = w.strip_suffix(e) && s.ends_with('ه') && let Some(k) = kin(s) { return k; }
    }
    w.to_string()
}

impl Names {
    /// The longest known name that begins at `i`: its key and how many words it has
    fn at(&self, t: &[Tok], i: usize, end: usize) -> Option<(String, usize)> {
        let most = (i..end.min(i + self.longest.max(1))).take_while(|j| t[*j].k == K::Word).count();
        (1..=most).rev().find_map(|n| {
            let words: Vec<&str> = t[i..i + n].iter().map(|x| x.w.as_str()).collect();
            let k = key(&words);
            self.lines.contains_key(&k).then_some((k, n))
        }).or_else(|| {
            // («آقا بز», «رفیق بره»: the same as «بز», «بره»)
            let title = i + 1 < end && matches!(t[i].w.as_str(), "آقا" | "آقای" | "رفیق" | "حضرت") && t[i + 1].k == K::Word;
            if title { self.at(t, i + 1, end).map(|(k, n)| (k, n + 1)) } else { None }
        })
    }
}

fn person(w: &str) -> bool {
    lists().people.contains_key(w) || lists().people.contains_key(own(w).as_str())
        // («کباب‌پز», «زین‌ساز»: by the trade)
        || ["پز", "فروش", "چی", "ساز", "دوز", "بان"].iter().any(|e| w.strip_suffix(e).is_some_and(|r| r.ends_with('\u{200c}') && r.chars().count() > 3))
}

/// «گرگها», «دختران»: more than one, by the key (never a singular noun like «اژدها» listed in `plain_people`)
fn crowd(k: &str) -> bool {
    k.ends_with("ها") && k.chars().count() > 3 && !plain_people().contains_key(k)
        || k.ends_with("ان") && !person(k) && person(&k[..k.len() - 4])
}

/// Some way of doing it, not a name: «موذیانه», «خنده‌کنان», «یواشکی»
fn manner(w: &str) -> bool {
    let l = lists();
    let flat = w.replace('\u{200c}', "");
    let half = flat.len() / 2;
    let doubled = flat.len().is_multiple_of(2) && flat.is_char_boundary(half) && flat.chars().count() >= 6 && flat[..half] == flat[half..];
    l.aside.contains(w) || l.aside.contains(flat.as_str()) || doubled || w.split_once('\u{200c}').is_some_and(|(a, b)| a == b && a.chars().count() > 2) || w.ends_with("انه") && !person(w) && w.chars().count() > 5 || w.ends_with("اً") || w.ends_with("کنان") || w.ends_with("زنان") && !matches!(w, "زنان" | "راهزنان") || w.ends_with("کی") && matches!(w, "دزدکی" | "یواشکی" | "الکی" | "زورکی")
        || matches!(w, "بار" | "دفعه" | "مرتبه" | "روز" | "سر")
        // («به‌تندی» / «بهتندی», «بیخ‌گوشی» / «بیخگوشی», «خوابآلود», «ذوق‌زده»)
        || w.strip_prefix("به\u{200c}").is_some_and(|r| r.ends_with('ی') && r.chars().count() > 3)
        || matches!(flat.as_str(), "بیخگوشی" | "خوابآلود" | "خوابآلوده" | "بهتندی" | "بهآرامی" | "بهسردی" | "بهگرمی" | "بهنرمی" | "بهتلخی" | "بهسختی" | "بهکندی" | "بهآهستگی")
        || w.strip_suffix("زده").is_some_and(|r| r.trim_end_matches('\u{200c}').chars().count() > 1)
}

/// Words that are never the name of one who speaks, though they stand before «گفت»
fn nobody(w: &str) -> bool {
    matches!(w, "باید" | "شاید" | "بلکه" | "ازش" | "بهش" | "بش" | "چند" | "هر" | "چنین" | "هولکی" | "شام" | "ناهار" | "دیدش" | "سرش" | "سرپا" | "بهانه" | "بخود" | "پی" | "نصف" | "هروقت" | "نگاهی" | "یکبار" | "راه" | "خیلی" | "صاف" | "را" | "رو"
        | "نزدیک\u{200c}های" | "نزدیکهای" | "حتی" | "حتا" | "چون" | "مگر" | "کم" | "کمی" | "بهتان" | "بهم" | "به\u{200c}اش" | "ازم" | "برایش" | "بیخ" | "اسم" | "اسمش" | "چی" | "چه" | "یا" | "نه" | "همین"
        // («ننه‌کلاغه پچ و پچ گفت», «مادرش ناله کنان گفت», «پس از سلام و علیک گفت», «آدم به خودش می‌گفت»)
        | "پچ" | "ناله" | "حیرت" | "وحشت" | "دنبالش" | "سلام" | "علیک" | "حرف" | "دست" | "بگیردش" | "آدم"
        | "هرگز" | "مرا" | "بهاش" | "چیزی")
}

fn object_at(t: &[Tok]) -> impl FnMut(usize) -> bool + '_ { |i| matches!(t[i].w.as_str(), "را" | "رو") }

struct Before { who: Who, to: Option<String>, many: bool }

/// The words of a clause without the « » around a name: ««سنگ آسیاب چرخان» گفت»
fn unquoted(t: &[Tok]) -> Vec<Tok> {
    let mut drop = vec![false; t.len()];
    for i in 0..t.len() {
        if t[i].k != K::Open { continue; }
        let n = t[i + 1..].iter().take_while(|x| x.k == K::Word).count();
        if (1..=5).contains(&n) && t.get(i + 1 + n).is_some_and(|x| x.k == K::Close) { drop[i] = true; drop[i + 1 + n] = true; }
    }
    t.iter().zip(drop).filter(|x| !x.1).map(|x| x.0.clone()).collect()
}

/// Who does the saying, from the words of the sentence before the verb (`a..v`)
fn subject(t: &[Tok], a: usize, v: usize, person_of_verb: u8, names: &Names, learn: bool) -> Before {
    let l = lists();
    let plain = unquoted(&t[a..v]);
    let (t, a, v) = (&plain[..], 0, plain.len());
    if matches!(person_of_verb, 1 | 4) { return Before { who: Who::Me, to: None, many: false }; }
    if matches!(person_of_verb, 2 | 5) { return Before { who: Who::Lost, to: None, many: false }; }
    // the clauses of the sentence: cut at commas, at «که», and at «و» after a verb
    let many = person_of_verb == 6;
    let mut segs: Vec<(usize, usize, bool)> = Vec::new();
    // («دید که زنش گریه می‌کند», «دید نه دورآت... و نه کچل‌حمزه»: what was seen is not who saw it)
    let mut seen: Vec<usize> = Vec::new();
    let mut in_seen = false;
    let (mut from, mut sub) = (a, false);
    for i in a..v {
        let w = t[i].w.as_str();
        if i == from && matches!(w, "دید" | "دیدند" | "فهمید" | "فهمیدند" | "شنید" | "شنیدند") && i + 1 < v {
            in_seen = true;
            seen.push(from);
        }
        let cut = match t[i].k {
            K::Comma | K::Colon | K::Stop | K::Dash => { in_seen = false; Some(false) }
            K::Word if matches!(w, "که") => {
                // («داشت می‌رفت که دیو دستش را گرفت و گفت»: here «که» is «when»)
                let before = if i > a { verb(&t[i - 1].w).filter(|x| x.0 != 2) } else { None };
                let x = if i > a { t[i - 1].w.as_str() } else { "" };
                let when = before.is_some_and(|(p, n)| matches!(p, 3 | 6) && (n == T::May || n == T::Was && !x.starts_with('ن')
                    && !["دید", "گفت", "دانست", "کرد", "ترسید", "خواست", "شنید", "فهمید", "پرسید", "گفتند", "دیدند", "کردند"].iter().any(|v| x.ends_with(v))));
                if before.is_some() && !when { seen.push(i + 1); }
                Some(!when)
            }
            K::Word if w == "و" && i > a && (verb(&t[i - 1].w).is_some() || t[i - 1].w.ends_with('ه') && i + 1 == v) => {
                if in_seen { seen.push(i + 1); }
                Some(false)
            }
            _ => None,
        };
        if let Some(s) = cut {
            segs.push((from, i, sub));
            from = i + 1;
            sub = s;
        }
    }
    segs.push((from, v, sub));
    // whom it is said to
    let (la, lb, _) = *segs.last().unwrap();
    let mut to = None;
    let mut to_pronoun = false;
    for i in la..lb {
        if t[i].k == K::Word && matches!(t[i].w.as_str(), "به" | "از") && i + 1 < lb {
            if let Some((k, _)) = names.at(t, i + 1, lb) { to = Some(k); } else if person(&t[i + 1].w) { to = Some(key(&[&t[i + 1].w])); }
            to_pronoun = matches!(t[i + 1].w.as_str(), "او" | "وی" | "آنها" | "آن\u{200c}ها" | "ایشان");
        }
    }
    let mut possessor = None;
    for (back, &(a, b, sub)) in segs.iter().rev().enumerate() {
        if seen.contains(&a) { continue; }
        let mut i = a;
        let mut sub = sub;
        // («وقتی», «در این وقت», «آن‌وقت», «روز دیگر» before the name)
        loop {
            if i >= b { break; }
            let w = t[i].w.as_str();
            let next = t.get(i + 1).filter(|_| i + 1 < b).map_or("", |x| x.w.as_str());
            if t[i].k != K::Word { i += 1; }
            else if l.when.contains(w) { sub = true; i += 1; }
            // («کمی که گذشت کچل به پادشاه گفت»)
            else if i == a && matches!(w, "گذشت" | "شد" | "رسید") && i + 1 < b { i += 1; }
            else if names.at(t, i, b).is_some_and(|(_, n)| n > 1) { break; }
            else if matches!(w, "بیچاره" | "حیوانکی" | "طفلک" | "طفلکی") && person(next) { i += 1; }
            else if matches!(w, "روزی" | "یکی" | "شبی") && next == "از" && t.get(i + 2).is_some_and(|x| matches!(x.w.as_str(), "روزها" | "روزهای" | "شبها" | "شب\u{200c}ها")) { i += 3; }
            // («پس از شام پیرزن گفت», «هر وقت دیو از او می‌پرسید»)
            else if w == "از" && i > a && matches!(t[i - 1].w.as_str(), "پس" | "بعد" | "قبل" | "پیش") && !person(next) {
                // (as far as the one who is named: «پس از سلام و علیک صاحبخانه گفت»)
                i = (i + 2..b.min(i + 6)).take_while(|j| verb(&t[*j].w).is_none_or(|x| x.0 == 2)).find(|j| person(&t[*j].w) || names.at(t, *j, b).is_some()).unwrap_or(i + 2);
            }
            else if w == "هر" && next == "وقت" { sub = true; i += 2; }
            else if w == "هروقت" { sub = true; i += 1; }
            else if matches!(w, "در" | "از") && matches!(next, "این" | "همین" | "آن" | "همان") { i += 3; }
            else if (matches!(w, "این" | "آن" | "یک" | "همان" | "همین") && matches!(next, "دفعه" | "بار" | "روز" | "شب" | "وقت" | "مرتبه" | "موقع" | "سو" | "طرف" | "هنگام" | "گاه"))
                || (matches!(w, "روز" | "شب" | "صبح" | "عصر" | "ظهر" | "بار" | "دفعه" | "لحظه\u{200c}ای" | "کمی" | "مدتی") && matches!(next, "دیگر" | "بعد" | "سوم" | "دوم" | "زود" | "شد")) { i += 2; }
            else if manner(w) && !(w == "دیگر" && i + 1 == b) || matches!(w, "یک" | "همان" | "این" | "آن") && person(next) { i += 1; }
            else { break; }
        }
        if i >= b { continue; }
        // («ابراهیم به یادش آمد»: still about the one who remembers)
        if (i..b).any(|j| j > i && t[j].w == "یادش" && t[j - 1].w == "به") { continue; }
        let w = t[i].w.as_str();
        let near = back == 0;
        // «به او گفت»: not the one whom «او» stands for, who is in the clause beside it
        if to_pronoun && !near && (sub || t.get(b).is_some_and(|x| x.w == "که")) { continue; }
        // («زن بابا رو کرد به پری» has no object)
        let object = |j: usize| t.get(j).filter(|_| j < b).is_some_and(|x| x.w == "را" || x.w == "رو" && !t.get(j + 1).is_some_and(|y| y.w.contains("کرد") || y.w == "به"));
        if l.of.contains(w) && !names.at(t, i, b).is_some_and(|(_, n)| n > 1) && !(near && i + 1 == b) {
            // (somebody's eyes, tongue, laughter: about that one)
            if possessor.is_none() && let Some((k, m)) = names.at(t, i + 1, b) && !object(i + 1 + m) { possessor = Some(k); }
            continue;
        }
        if l.to.contains(w) && !names.at(t, i, b).is_some_and(|(_, n)| n > 1) { continue; }
        if l.he.contains(w) && (1..=3).any(|d| (i + 1..i + d).all(|j| j < b && verb(&t[j].w).is_none()) && object(i + d)) { continue; }
        if l.he.contains(w) {
            // «آن مرد گفت», «این یکی گفت»; «او گفت» is somebody named before
            if near && i + 1 == b || !person(t.get(i + 1).map_or("", |x| x.w.as_str())) {
                if near || !sub { return Before { who: if matches!(w, "همه" | "همگی" | "کی" | "هیچکس" | "هیچ\u{200c}کس") { Who::Lost } else { Who::Same }, to, many }; }
                continue;
            }
        }
        // how far a new name may go: to a verb, a preposition, «را», or a word that is no name
        let mut e = i;
        while e < b && t[e].k == K::Word && e - i < 6 {
            let x = t[e].w.as_str();
            let mixed = e > i && (x == "گل" && t.get(e + 1).is_some_and(|y| y.w == "از") || l.to.contains(x) && x != "سر" || manner(x) && !matches!(x, "دیگر" | "خندان") || matches!(x, "را" | "رو" | "و" | "که" | "هم" | "نیز") || nobody(x) && x != "چی" || l.when.contains(x) || l.he.contains(x));
            let spaced_verb = e > i && matches!(x, "می" | "نمی") && t.get(e + 1).is_some_and(|y| verb(&format!("{x}\u{200c}{}", y.w)).is_some());
            if mixed || spaced_verb || e > i && verb(x).is_some_and(|(p, _)| p != 2) { break; }
            e += 1;
        }
        let clean = e == b && near;
        // («اولدوز با خشم گفت»: the name stops at the preposition, and no other verb follows)
        let plain = near && e > i && t[e..b].iter().all(|x| x.k == K::Word && verb(&x.w).is_none() && !matches!(x.w.as_str(), "را" | "رو"));
        let first = t[i].w.as_str();
        let spell = |m: usize| key(&t[i..i + m].iter().map(|x| x.w.as_str()).collect::<Vec<_>>());
        let fresh = (clean || plain) && e - i <= 4 && verb(first).is_none_or(|(p, _)| p == 2) && first.chars().count() > 1 && !first.chars().any(|c| c.is_numeric()) && !nobody(first);
        let named = if learn { fresh.then(|| (spell(e - i), e - i)) } else {
            names.at(t, i, b).or_else(|| if fresh { Some((spell(e - i), e - i)) } else {
                // («آقای بهرنگ خوشش آمد و گفت»: a title is not the whole name)
                let m = if first == "آقای" && e > i + 1 { 2 } else { 1 };
                (person(first) && !object(i + m)).then(|| (spell(m), m))
            })
        };
        if let Some((k, m)) = named {
            if object(i + m) { continue; }
            // («مرد که پیشش رسید، به او گفت»: said by the other)
            // («یاشار و اولدوز گفتند»: no one voice)
            let both = t.get(i + m).is_some_and(|x| i + m < b && x.w == "و") && t.get(i + m + 1).is_some_and(|x| person(&x.w) || names.at(t, i + m + 1, b).is_some());
            return Before { who: if both { Who::Lost } else { Who::Named(k) }, to, many };
        }
    }
    // («صبح دلی مهتر آمد…»: somebody, but not one who is known)
    let new = segs.iter().any(|&(a, b, sub)| !sub && !seen.contains(&a) && {
        let e = (a..b).find(|i| t[*i].k != K::Word || verb(&t[*i].w).is_some() || l.to.contains(t[*i].w.as_str()) || l.he.contains(t[*i].w.as_str())).unwrap_or(b);
        let o = (a..b).take(6).any(object_at(t));
        !o && (a..e).take(4).any(|i| person(&t[i].w)) && !(a..e).any(|i| names.at(t, i, b).is_some())
    });
    if new && possessor.is_none() { return Before { who: Who::Lost, to, many }; }
    match possessor {
        Some(k) => Before { who: Who::Named(k), to, many },
        None => Before { who: Who::Same, to, many },
    }
}

// ---------------------------------------------------------------- telling somebody's words from the story

/// How a sentence sounds: above 0 like somebody's words, below 0 like the story
#[derive(Default, Clone, Debug)]
struct Mood { score: f64, me: bool, you: bool }

/// Verbs whose past and present are written alike with «می», «ن» or «ب»: «نماند», «می‌خورد»
fn alike(w: &str) -> bool {
    ["می\u{200c}", "نمی\u{200c}", "ن", "نی"].iter().any(|p| w.strip_prefix(p).is_some_and(|r| {
        matches!(r, "برد" | "خورد" | "آورد" | "اورد" | "ورد" | "شمرد" | "سپرد" | "فشرد" | "درد" | "گردد") || r.ends_with("اند") || r.ends_with("ید") && !p.ends_with('ن') && !PAST.contains(&r)
    }))
}

/// `me`: how much of the story the narrator tells of themself
fn mood(t: &[Tok], a: usize, b: usize, names: &Names, speaker: Option<&str>, me: f64) -> Mood {
    let l = lists();
    let mut m = Mood::default();
    let ws: Vec<usize> = (a..b).filter(|i| t[*i].k == K::Word).collect();
    if ws.is_empty() { return m; }
    let w = |n: usize| ws.get(n).map_or("", |i| t[*i].w.as_str());
    let first = w(0);
    let skip = (0..ws.len()).take_while(|n| *n < 3 && (manner(w(*n)) || w(*n) == "سر") && names.at(t, ws[*n], b).is_none()).count().min(ws.len() - 1);
    let known = names.at(t, ws[skip], b);
    let after = skip + known.as_ref().map_or(1, |x| x.1);
    let comma = |n: usize| ws.get(n).is_some_and(|i| t.get(i + 1).is_some_and(|x| x.k == K::Comma));
    let called = (known.is_some() || person(first)) && comma(after - 1) && !comma(after)
        || matches!(first, "ای" | "آهای" | "آی" | "اوهوی" | "هی") && known.is_none() || matches!(w(1), "جان" | "جون") || matches!(first, "جانم" | "عزیزم" | "پسرجان" | "دخترجان" | "ننه\u{200c}جان" | "داداش" | "رفقا" | "بچه\u{200c}ها") && comma(0);
    // the storyteller talking to the listener: «حالا بشنو از…», «این‌ها را همین‌جا داشته باش», «چه دردسر بدهم»
    let has = |x: &str| ws.iter().any(|i| t[*i].w == x);
    if has("بشنو") && has("از") || has("بشنوید") && has("از") || has("داشته") && (has("باش") || has("باشید")) && (has("اینجا") || has("این\u{200c}جا") || has("همینجا") || has("همین\u{200c}جا")) || has("دردسر") || has("دردسرتان") || has("دردسرت") {
        m.score = -5.0;
        return m;
    }
    // the words that count: up to «که» after a verb of the story («اشاره کرد که بیا…» is told, not said)
    let (mut i1, mut i2, mut now1) = (0.0, 0.0, false);
    let (mut told, mut said) = (0.0f64, 0.0f64);
    let mut inside = 1.0;
    let mut verbs = 0;
    for n in 0..ws.len() {
        let (x, next, prev) = (w(n), w(n + 1), if n > 0 { w(n - 1) } else { "" });
        if x == "که" && told > 0.0 && said == 0.0 && i1 + i2 == 0.0 { inside = 0.25; }
        // («بگو مگو», «بگو و بخند» are things, not orders)
        if matches!(x, "بگو" | "مگو" | "بخند" | "بگیر" | "ببند" | "بزن" | "بکش") && (matches!(next, "مگو" | "بخند" | "ببند" | "بکوب") || next == "و" && matches!(w(n + 2), "مگو" | "بخند") || matches!(prev, "بگو" | "بگیر" | "بزن") || prev == "و" && n > 1 && w(n - 2) == "بگو") { continue; }
        // («بودی» may be a name)
        if n < after && known.is_some() { continue; }
        if let Some((p, tense)) = verb(x) {
            verbs += 1;
            let future = matches!(x.trim_start_matches('ن'), "خواهم" | "خواهی" | "خواهد" | "خواهیم" | "خواهید" | "خواهند");
            match p { 1 | 4 => { i1 += inside; if tense == T::Now || tense == T::May { now1 = true; } } 2 | 5 => i2 += inside, _ => {} }
            if tense == T::Do { i2 += 0.5 * inside; }
            if matches!(p, 3 | 6) && !alike(x) {
                match tense {
                    T::Past | T::Was if !matches!(prev, "خواهد" | "خواهند" | "نخواهد" | "نخواهند" | "باید" | "نباید" | "شاید" | "اگر") && !(x == "بود" && prev.ends_with('ه') && told > 0.0) => told += inside,
                    T::Now if future || !matches!(x, "ست") => said += inside,
                    _ => {}
                }
            }
            continue;
        }
        if x.contains("خواهم") || x.contains("خواهیم") { i1 += inside; now1 = true; continue; }
        match x {
            "من" | "مرا" | "منو" | "منم" | "خودم" | "ما" | "مارا" | "خودمان" | "بهم" | "ازم" | "برایم" | "برام" | "واسم" => i1 += inside,
            "شما" | "ترا" | "تورا" | "تورو" | "خودت" | "خودتان" | "خودتون" | "بهت" | "ازت" | "برایت" | "برات" | "باهات" | "شماها" | "بهتان" | "تویی" | "شمایی" | "توی\u{200c}ی" => i2 += inside,
            // («تو» is also «in»)
            "تو" if matches!(next, "را" | "هم" | "که" | "چه" | "چرا" | "چی" | "مگر" | "باید" | "دیگر" | "خودت" | "فقط" | "هیچ" | "حالا" | "رو" | "و" | "کی" | "کجا") || matches!(prev, "به" | "از" | "با" | "برای" | "مثل" | "پیش" | "مال" | "ای")
                || verb(next).is_some_and(|(p, _)| p == 2) || n == 0 && !person(next) => i2 += inside,
            _ => {
                if x.ends_with("\u{200c}ام") || x.ends_with("\u{200c}ایم") { i1 += inside; }
                if x.ends_with("\u{200c}ات") || x.ends_with("ه\u{200c}ای") && n + 1 == ws.len() || x.ends_with("\u{200c}اید") || x.ends_with("\u{200c}تان") { i2 += inside; }
                if x.ends_with('م') && own(x) != x || matches!(x, "دلم" | "سرم" | "دستم" | "چشمم" | "جانم" | "اسمم" | "پایم" | "حالم" | "زندگیم" | "کارم" | "حرفم") { i1 += inside; }
                if x.ends_with('ت') && person(x.trim_end_matches('ت').trim_end_matches('ا').trim_end_matches('\u{200c}')) && !person(x) || matches!(x, "دلت" | "سرت" | "دستت" | "چشمت" | "جانت" | "اسمت" | "پایت" | "حالت" | "کارت" | "حرفت" | "جایت" | "رویت" | "دستتان" | "کارتان" | "حالتان" | "اسمتان" | "دلتان" | "سرتان") { i2 += inside; }
            }
        }
    }
    m.me = i1 >= 0.5;
    m.you = i2 >= 0.5;
    if t[a..b].iter().any(|x| x.w == "؟" || x.w == "?") { m.score += 1.6; }
    if t[a..b].iter().any(|x| x.w == "!") { m.score += 1.2; }
    // («من» in a story told by «من» says little, but «می‌روم» in a story of the past does)
    if m.me { m.score += if now1 { 2.2 - 1.2 * me } else { 2.2 * (1.0 - 2.5 * me).max(-0.4) }; }
    if m.you { m.score += 2.8; }
    if called { m.score += 2.5; }
    if matches!(first, "نه" | "آره" | "بله" | "بلی" | "آری" | "خوب" | "خب" | "آخر" | "آخه" | "واه" | "وای" | "آخ" | "اوه" | "خیر" | "چشم" | "سلام" | "راستی" | "مگر" | "کاش" | "کاشکی" | "یعنی" | "لابد" | "والا" | "البته" | "حیف" | "باشد" | "ببین" | "معلوم" | "چرا" | "چطور" | "چه"
        | "کجا" | "کی" | "هیچ" | "شاید" | "انشاالله" | "اگر") || first == "پس" && w(1) != "از" { m.score += 1.4; }
    if first == "این" || first == "همین" { m.score += 0.6; }
    if ws.iter().any(|&i| matches!(t[i].w.as_str(), "حالا" | "امروز" | "امشب" | "اینجا" | "این\u{200c}جا" | "الان" | "الانه" | "دیشب" | "دیروز" | "پارسال" | "همینجا" | "امسال")) { m.score += 0.6; }
    if told > 0.0 && told >= said { m.score -= if m.you || m.me && me < 0.2 { 0.6 } else { 2.0 }; }
    else if said > 0.0 { m.score += 1.2; }
    if verbs == 0 && ws.len() > 3 { m.score -= 0.3; }
    if l.aside.contains(first) && matches!(first, "بعد" | "بعدا" | "بعداً" | "آنوقت" | "آن\u{200c}وقت" | "آنگاه" | "آن\u{200c}گاه" | "سپس" | "ناگهان" | "یکهو" | "روزی" | "شبی" | "عاقبت" | "بالاخره" | "سرانجام" | "خلاصه" | "القصه") { m.score -= 1.0; }
    if let Some((k, _)) = &known && !comma(after - 1) {
        let n = ws[after - 1] + 1 - ws[0];
        // («بابا گفت…», without a colon)
        if saying(t, ws[0] + n + 1).is_some_and(|(v, p)| v == ws[0] + n && matches!(p, 3 | 6)) || told > 0.0 && ws.iter().any(|i| matches!(t[*i].w.as_str(), "گفت" | "گفتند" | "پرسید")) && !m.me && !m.you { m.score -= 4.0; }
        else if speaker == Some(k.as_str()) { m.score -= 3.0; } else if told > 0.0 { m.score -= 0.8; }
    }
    if first == "او" || first == "وی" { m.score -= 0.5; }
    m
}

/// The sentences of `a..b` (a stop inside « » does not end one)
fn sentences(t: &[Tok], a: usize, b: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let (mut from, mut i, mut deep) = (a, a, 0i32);
    while i < b {
        match t[i].k {
            K::Open => deep += 1,
            K::Close => deep = (deep - 1).max(0),
            K::Stop if deep == 0 => {
                while i + 1 < b && matches!(t[i + 1].k, K::Stop | K::Close) { i += 1; }
                out.push((from, i + 1));
                from = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if from < b { out.push((from, b)); }
    out
}

// ---------------------------------------------------------------- the story from beginning to end

/// The «I» who tells the story, as one of those who talk: «گفتم: …» is the narrator's, and the «گفت: …» after it the other one's
const ME: &str = "من";

/// The conversation as it goes: who spoke last, and with whom
#[derive(Clone, Debug, Default)]
struct Talk {
    /// the last speakers, the latest at the end, with the paragraph each spoke in (None: it is not known who)
    turns: Vec<(Option<String>, usize)>,
    /// whom the last speaker spoke to, when it is said
    to: Option<String>,
    /// whether something of the story was told since the last words
    told: bool,
}

impl Talk {
    fn said(&mut self, who: Option<String>, to: Option<String>, para: usize) {
        if self.turns.last().is_none_or(|x| x.0 != who || who.is_none()) { self.to = None; }
        if to.is_some() { self.to = to; }
        self.turns.push((who, para));
        if self.turns.len() > 12 { self.turns.remove(0); }
        self.told = false;
    }

    /// The other one of two who talk with each other
    fn other(&self, para: usize) -> Option<String> {
        let (last, at) = self.turns.last()?;
        let last = last.as_ref()?;
        if para.saturating_sub(*at) > 2 { return None; }
        let mut seen: Vec<&String> = Vec::new();
        for (who, p) in self.turns.iter().rev().skip(1).take(5) {
            if para.saturating_sub(*p) > 5 { break; }
            let Some(who) = who else { break };
            if who != last && !seen.contains(&who) && !crowd(who) { seen.push(who); }
        }
        match (&self.to, seen.as_slice()) {
            (Some(to), _) if to != last => Some(to.clone()),
            // («گفتم: …» in a tale that somebody tells: who was heard before may be the teller)
            _ if last == ME => None,
            (_, [one]) => Some((*one).clone()),
            _ => None,
        }
    }
}

/// What is known of the story before a page
#[derive(Clone, Debug, Default)]
struct State {
    talk: Talk,
    /// whom the story is about just now, and how many sentences ago it was said
    about: Option<(String, usize)>,
    /// the paragraph before ended with «گفت:», or in the middle of somebody's words
    open: Open,
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Open {
    #[default]
    No,
    /// «گفت:» at the end: the words come in the next paragraph (who, to)
    Next(Option<String>, Option<String>),
    /// words without « », which may go on; whether the last sentence was cut off by the end of the paragraph
    On(Option<String>, bool),
    /// words in « » that are not closed yet
    Quote(Option<String>),
}

/// The words between « and »: where they end, in this paragraph or in one of the next few
fn closing(paras: &[Vec<Tok>], p: usize, open: usize) -> Option<(usize, usize)> {
    let mut deep = 0i32;
    for (q, t) in paras.iter().enumerate().skip(p).take(24) {
        for (i, x) in t.iter().enumerate().skip(if q == p { open } else { 0 }) {
            match x.k {
                // Persian/French typography often repeats opening « at the start of a continued paragraph.
                K::Open if !(q > p && i == 0) => deep += 1,
                K::Close => {
                    deep -= 1;
                    if deep == 0 { return Some((q, i)); }
                }
                _ => {}
            }
        }
    }
    None
}

struct Lead { from: usize, verb: usize, words: usize, before: Before }

struct Finder<'a> {
    paras: &'a [&'a str],
    t: Vec<Vec<Tok>>,
    names: &'a Names,
    me: &'a dyn Fn(usize) -> f64,
    out: Vec<Said>,
    st: State,
}

impl Finder<'_> {
    fn put(&mut self, p: usize, a: usize, b: usize, who: &Option<String>) {
        let t = &self.t[p];
        let who = &who.clone().filter(|k| k != ME).unwrap_or_else(|| "?".into());
        if a >= b || !t[a..b].iter().any(|x| x.k == K::Word) { return; }
        let (start, end) = (t[a].at, t[b - 1].end);
        if let Some(last) = self.out.last_mut() && last.para == p && last.who == *who && self.paras[p][last.end..start].trim().is_empty() {
            last.end = end;
            return;
        }
        self.out.push(Said { para: p, start, end, who: who.clone() });
    }

    /// The next «گفت:» of paragraph p from token i, in the sentence that begins at `from`
    fn lead(&self, p: usize, i: usize, upto: usize) -> Option<Lead> {
        let t = &self.t[p];
        let mut from = i;
        let mut deep = 0i32;
        for j in i..upto {
            match t[j].k {
                K::Stop if deep == 0 => { from = j + 1; continue; }
                K::Close => { deep = (deep - 1).max(0); if deep == 0 && t[j].k == K::Close { continue; } }
                K::Open => {
                    // «گفت «…»» or «گفت، «…»», without a colon
                    let mut e = j;
                    if e > from && t[e - 1].k == K::Comma { e -= 1; }
                    if e > from && t[e - 1].w == "که" { e -= 1; }
                    if deep == 0 && e > from && t[e - 1].k == K::Word && let Some((v, who)) = saying(&t[from..e], e - from) {
                        return Some(Lead { from, verb: from + v, words: j, before: subject(t, from, from + v, who, self.names, false) });
                    }
                    deep += 1;
                }
                K::Colon if deep == 0 => {
                    let mut e = j;
                    if e > from && t[e - 1].w == "که" { e -= 1; }
                    if e > from && t[e - 1].k == K::Comma { e -= 1; }
                    if let Some((v, who)) = saying(&t[from..j], e - from) {
                        // («قصه می‌گفت:», «شعر گفت:»: a story or a poem follows)
                        if v > 0 && matches!(t[from + v - 1].w.as_str(), "قصه" | "شعر" | "افسانه" | "داستان" | "اذان" | "ترانه" | "متل") { continue; }
                        return Some(Lead { from, verb: from + v, words: j + 1, before: subject(t, from, from + v, who, self.names, false) });
                    }
                    // «گفت با خنده:», «گفت به او:», «گفتند به او:»
                    if let Some(v) = (from..j).rev().take(5).find(|v| t[*v].k == K::Word && matches!(t[*v].w.as_str(), "گفت" | "گفتند" | "پرسید" | "پرسیدند"))
                        && t.get(v + 1).is_some_and(|x| matches!(x.w.as_str(), "به" | "با" | "از" | "در" | "رو")) && t[v + 1..j].iter().all(|x| x.k == K::Word && verb(&x.w).is_none()) {
                        let pers = if t[v].w.ends_with("ند") { 6 } else { 3 };
                        return Some(Lead { from, verb: v, words: j + 1, before: subject(t, from, v, pers, self.names, false) });
                    }
                    // «مارمولک خندید: …»: no verb of saying, but somebody's words by the look of them
                    let quoted = t.get(j + 1).is_some_and(|x| x.k == K::Open);
                    if j > from + 1 && let Some((pers @ (3 | 6), T::Past | T::Was)) = verb(&t[e - 1].w) {
                        let end = sentences(t, j + 1, t.len()).first().copied();
                        let sounds = end.is_some_and(|(a, b)| { let m = mood(t, a, b, self.names, None, (self.me)(p)); m.score > 2.5 && (m.you || m.me) });
                        let b = subject(t, from, e - 1, pers, self.names, false);
                        // («خبرنگار لبخندی زد:» and then a line that begins with a dash)
                        let dashed = j + 1 == t.len() && self.t.get(p + 1).is_some_and(|n| n.len() > 1 && n[0].k == K::Dash);
                        if (sounds || quoted || dashed) && matches!(&b.who, Who::Named(k) if self.names.lines.contains_key(k)) {
                            return Some(Lead { from, verb: e - 1, words: j + 1, before: b });
                        }
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Who speaks, after what stands before «گفت:»
    fn who(&self, p: usize, lead: &Lead, first: bool) -> Option<String> {
        let t = &self.t[p];
        // (words that call somebody by name are not that one's: «عمو، نمی‌توانی…»)
        let calls = |k: &str| {
            let i = (lead.words..t.len()).find(|i| t[*i].k == K::Word);
            i.and_then(|i| self.names.at(t, i, t.len()).filter(|(_, n)| t.get(i + n).is_none_or(|x| matches!(x.k, K::Comma | K::Stop)))).is_some_and(|(x, _)| x == k)
        };
        match &lead.before.who {
            Who::Named(k) => Some(k.clone()),
            Who::Me => Some(ME.into()),
            Who::Lost => None,
            Who::Same => {
                let told = self.st.talk.told || self.st.talk.turns.is_empty();
                // («وقتی به خانه آمد به ننه‌اش گفت»: about whom it tells, not an answer)
                let bare = !t[lead.from..lead.verb].iter().any(|x| x.k == K::Word && verb(&x.w).is_some());
                let again = t[lead.from..lead.verb].iter().any(|x| matches!(x.w.as_str(), "بعد" | "باز" | "دوباره" | "و" | "آنوقت" | "آن\u{200c}وقت" | "سپس"));
                // («روز دیگر به دختر گفت»: the same one again, to somebody)
                let last = self.st.talk.turns.last().and_then(|x| x.0.clone());
                let answer = lead.before.to.is_none() || lead.before.to == last;
                let again = again || !answer;
                let who = if first && bare && answer && !told { self.st.talk.other(p) }
                    else if bare && !told && !again { None }
                    else { self.st.about.as_ref().filter(|x| x.1 <= 3).map(|x| x.0.clone()) };
                // («گفتند» is not one person's, and «گفت» not a crowd's)
                who.filter(|k| !calls(k) && crowd(k) == lead.before.many)
            }
        }
    }

    /// Whom the words from token `a` on call by name: «گفتم: ننه‌ات چه‌اش است، تاری‌وردی؟»
    fn called(&self, p: usize, a: usize) -> Option<String> {
        let t = &self.t[p];
        let (_, b) = *sentences(t, a, t.len()).first()?;
        (a..b).filter(|i| t[*i].k == K::Word && (*i == a || t[*i - 1].k != K::Word)).find_map(|i| {
            let (k, n) = self.names.at(t, i, b)?;
            let n = if t.get(i + n).is_some_and(|x| x.w == "جان") { n + 1 } else { n };
            (!crowd(&k) && t.get(i + n).is_none_or(|x| matches!(x.k, K::Comma | K::Stop | K::Close))).then_some(k)
        })
    }

    /// Goes through a part of the story, to know whom it is about
    fn tell(&mut self, p: usize, a: usize, b: usize) {
        for (s, e) in sentences(&self.t[p], a, b) {
            let t = &self.t[p];
            if !t[s..e].iter().any(|x| x.k == K::Word) { continue; }
            let end = (s..e).rev().find(|i| t[*i].k == K::Word).map_or(e, |i| i + 1);
            // (the sentence as if it ended in «گفت»: who is it about)
            let found = subject(t, s, end, 3, self.names, false).who;
            let last = (s..end).rev().find_map(|i| verb(&t[i].w));
            self.st.talk.told = true;
            match found {
                Who::Named(k) if self.names.lines.contains_key(&k) => self.st.about = Some((k, 0)),
                Who::Named(_) => {
                    // Don't grab a known character from a complement or negative clause («دید نه دورآت... و نه کچل‌حمزه»)
                    let limit = (s..end).find(|&j| matches!(t[j].w.as_str(), "دید" | "دیدند" | "فهمید" | "شنید" | "که" | "نه")).unwrap_or(end);
                    let known = (s..limit).find_map(|j| (t[j].k == K::Word).then(|| self.names.at(t, j, limit)).flatten().map(|(k, _)| k));
                    self.st.about = known.map(|k| (k, 0));
                }
                Who::Lost => self.st.about = None,
                _ if last.is_some_and(|(p, _)| matches!(p, 1 | 4)) => self.st.about = None,
                _ => if let Some(x) = self.st.about.as_mut() { x.1 += 1; },
            }
        }
    }

    /// How far words without « » go: the token at which the story goes on, and whether they reach the end of the paragraph
    fn reach(&self, p: usize, a: usize, who: &Option<String>, sure: bool) -> usize {
        let t = &self.t[p];
        let me = (self.me)(p);
        let dash = a == 1 && !t.is_empty() && t[0].k == K::Dash;
        let all = sentences(t, a, t.len());
        let mut odds: Vec<f64> = Vec::new();
        let mut retold = false;
        for (n, (s, e)) in all.iter().enumerate() {
            let m = mood(t, *s, *e, self.names, who.as_deref(), me);
            // somebody's «گفت:» further on: the story's, or told by the one who speaks («ننه‌ام گفت: …»)
            if let Some(l) = self.lead(p, *s, *e).filter(|l| l.from >= *s) {
                let own_words = |i: usize| t[*s..i].iter().any(|x| x.k == K::Word && (matches!(x.w.as_str(), "من" | "ما" | "مرا" | "شما") || x.w.ends_with("\u{200c}ام") || x.w.ends_with('م') && own(&x.w) != x.w));
                let mine = me < 0.15 && (l.before.who == Who::Me || own_words(l.verb));
                if !mine && !(retold && matches!(l.before.who, Who::Same)) {
                    if n == 0 && l.from > *s { return l.from; }
                    if n > 0 { break; }
                }
                if n > 0 || mine { retold = true; }
            }
            let has_past3 = t[*s..*e].iter().any(|x| x.k == K::Word && matches!(verb(&x.w), Some((3 | 6, T::Past))));
            let dash_bias = if dash && !has_past3 { 2.0 } else { 0.0 };
            odds.push(if n == 0 && sure { 9.0 } else { m.score + dash_bias + if retold { 1.5 } else { 0.0 } });
        }
        // the chance that the words go on to each sentence, from the ones after it too
        let k = odds.len();
        if k == 0 { return a; }
        const BACK: f64 = 0.16; // (how often the story comes back after a sentence, before looking at it)
        let mut weight = vec![0.0f64; k + 1]; // words end before sentence i
        let (mut stay, mut sum) = (1.0f64, 0.0f64);
        for i in 0..=k {
            let ends = if i == k { stay } else { stay * BACK };
            weight[i] = ends.ln() + sum;
            if i < k { stay *= 1.0 - BACK; sum += odds[i].clamp(-6.0, 9.0); }
        }
        let top = weight.iter().cloned().fold(f64::MIN, f64::max);
        let p_end: Vec<f64> = weight.iter().map(|w| (w - top).exp()).collect();
        let total: f64 = p_end.iter().sum();
        let mut upto = 0;
        let mut rest = total;
        for (i, &p) in p_end.iter().enumerate().take(k) {
            rest -= p;
            if rest / total < 0.62 { break; }
            upto = i + 1;
        }
        if upto == 0 { return a; }
        let mut cut = all[upto - 1].1;
        // Trim an explicit trailing narration clause («- بفرمائید، و رفت پی کارش.») from a dash-led turn.
        if dash && cut > a + 3 {
            let tail_from = all[upto - 1].0;
            if let Some(comma) = (tail_from + 1..cut.saturating_sub(2)).rfind(|&j| t[j].k == K::Comma && t[j + 1].w == "و") {
                let tail_m = mood(t, comma + 1, cut, self.names, who.as_deref(), me);
                let tail_past3 = t[comma + 1..cut].iter().any(|x| x.k == K::Word && matches!(verb(&x.w), Some((3 | 6, T::Past))));
                if tail_past3 && !tail_m.me && !tail_m.you {
                    cut = comma + 1;
                }
            }
        }
        cut
    }

    fn retells(&self, p: usize, l: &Lead) -> bool {
        let w = &self.t[p][l.verb].w;
        verb(w).is_none_or(|(_, n)| n == T::Now) && !w.ends_with("گفت")
    }

    fn run(&mut self) {
        for p in 0..self.t.len() {
            self.para(p);
        }
    }

    fn para(&mut self, p: usize) {
        let n = self.t[p].len();
        if n == 0 { return; }
        let mut i = 0;
        let open = std::mem::take(&mut self.st.open);
        let dash = self.t[p][0].k == K::Dash && n > 1;
        let quote = self.t[p][if dash { 1 } else { 0 }].k == K::Open;
        match open {
            Open::Next(who, to_who) => {
                // the words that «گفت:» promised
                let a = if dash { 1 } else { 0 };
                if quote {
                    i = self.quoted(p, a, &who, Some(to_who));
                } else if self.lead(p, a, n).is_some_and(|l| l.from == a && l.before.who != Who::Same && !(dash && self.retells(p, &l))) {
                    i = a;
                } else {
                    let to = self.reach(p, a, &who, true);
                    self.put(p, a, to, &who);
                    self.st.talk.said(who.clone(), to_who, p);
                    self.goes_on(p, to, who);
                    i = to;
                }
            }
            Open::Quote(who) => {
                // up to the » that closes them (ignoring repeated opening « at start of continued paragraph)
                let mut deep = 1i32;
                let mut e = n;
                for (j, x) in self.t[p].iter().enumerate() {
                    match x.k {
                        K::Open if j > 0 => deep += 1,
                        K::Close => { deep -= 1; if deep == 0 { e = j + 1; break; } }
                        _ => {}
                    }
                }
                self.put(p, 0, e, &who);
                if e == n && deep > 0 { self.st.open = Open::Quote(who); return; }
                self.st.talk.said(who, None, p);
                i = e;
            }
            Open::On(who, cut) if !dash && !quote => {
                let own_lead = self.lead(p, 0, n).is_some_and(|l| sentences(&self.t[p], 0, n).first().is_some_and(|s| l.from < s.1));
                let me = (self.me)(p);
                let m = sentences(&self.t[p], 0, n).first().map(|s| mood(&self.t[p], s.0, s.1, self.names, who.as_deref(), me));
                let clear = m.is_some_and(|m| m.score > 3.0 && (m.me || m.you)) && self.t[p].iter().any(|x| x.k == K::Stop);
                if !own_lead && who.is_some() && (cut || clear) {
                    let to = self.reach(p, 0, &who, true);
                    self.put(p, 0, to, &who);
                    self.goes_on(p, to, who);
                    i = to;
                }
            }
            _ => {}
        }
        if i == 0 && dash {
            // «- …»: the other one's turn, when two are talking and nothing was told in between
            let lead = self.lead(p, 1, n);
            // («- پسرم می‌گه: …» is all said by the one who speaks)
            if lead.as_ref().is_some_and(|l| l.from == 1 && !self.retells(p, l)) { i = 1; }
            else {
                let who = if self.st.talk.told { None } else { self.st.talk.other(p) };
                let to = self.reach(p, 1, &who, true);
                self.put(p, 1, to, &who);
                self.st.talk.said(who.clone(), None, p);
                self.goes_on(p, to, who);
                i = to;
            }
        }
        // the rest: the story, up to the next «گفت:» or post-attributed «…»
        while i < n {
            let next_lead = self.lead(p, i, n);
            let next_open = (i..n).find(|&j| self.t[p][j].k == K::Open);
            if let Some(op) = next_open
                && next_lead.as_ref().is_none_or(|l| op < l.verb)
                && let Some(after_end) = self.after_at(p, i, op)
            {
                i = after_end;
                continue;
            }
            let Some(l) = next_lead else {
                self.tell(p, i, n);
                return;
            };
            if l.from > i { self.tell(p, i, l.from); }
            let who = self.who(p, &l, l.from == 0 || dash && l.from == 1);
            let to = l.before.to.clone().or_else(|| self.called(p, l.words).filter(|k| who.as_deref() != Some(k.as_str())));
            if l.before.who == Who::Me { self.st.about = None; }
            else if let Some(k) = who.as_ref().filter(|k| *k != ME) { self.st.about = Some((k.clone(), 0)); }
            let a = l.words;
            if a >= n || self.t[p][a..].iter().all(|x| x.k == K::Dash) {
                self.st.open = Open::Next(who.clone(), to);
                return;
            }
            self.st.talk.said(who.clone(), to, p);
            let a = if self.t[p][a].k == K::Dash { a + 1 } else { a };
            if self.t[p][a].k == K::Open {
                i = self.quoted(p, a, &who, None);
                self.st.talk.told = false;
            } else {
                let to = self.reach(p, a, &who, true);
                self.put(p, a, to, &who);
                self.goes_on(p, to, who);
                i = to.max(a + 1);
            }
        }
    }

    /// Notes whether the words may go on in the next paragraph
    fn goes_on(&mut self, p: usize, to: usize, who: Option<String>) {
        let who = who.filter(|k| k != ME);
        let t = &self.t[p];
        if to < t.len() { return; }
        let cut = !matches!(t[to - 1].k, K::Stop | K::Close | K::Colon);
        self.st.open = Open::On(who, cut);
    }

    /// Words in « »: puts them down and says where they end.
    /// Pass `Some(to)` when this call starts a new turn; `None` when the caller already called `talk.said`.
    fn quoted(&mut self, p: usize, a: usize, who: &Option<String>, record_to: Option<Option<String>>) -> usize {
        let n = self.t[p].len();
        match closing(&self.t, p, a) {
            Some((q, e)) if q == p => {
                self.put(p, a, e + 1, who);
                if let Some(to) = record_to { self.st.talk.said(who.clone(), to, p); }
                e + 1
            }
            Some(_) => {
                self.put(p, a, n, who);
                if let Some(to) = record_to { self.st.talk.said(who.clone(), to, p); }
                self.st.open = Open::Quote(who.clone());
                n
            }
            // (never closed: a whole story told in « », or a » left out)
            None => {
                let story = sentences(&self.t[p], a, n).len() > 3 && self.st.open == Open::No && a == 0;
                if story { return a + 1; }
                self.put(p, a, n, who);
                if let Some(to) = record_to { self.st.talk.said(who.clone(), to, p); }
                self.goes_on(p, n, who.clone());
                n
            }
        }
    }

    /// ««…» مادرش گفت.» / ««…» گفت مادر.» / ««…،» مادر گفت: «…»»: who said it stands after the words
    fn after_at(&mut self, p: usize, from: usize, open: usize) -> Option<usize> {
        let t = &self.t[p];
        let (q, e) = closing(&self.t, p, open)?;
        if q != p { return None; }
        let mut s = e + 1;
        while s < t.len() && matches!(t[s].k, K::Comma | K::Dash) { s += 1; }
        let stop = (s..t.len()).find(|i| matches!(t[*i].k, K::Stop | K::Colon | K::Open)).unwrap_or(t.len());
        let v = (s..stop).find_map(|i| saying(&t[s..stop], i + 1 - s).map(|(v, w)| (s + v, i + 1, w)));
        let (who, is_me) = match v {
            Some((v_start, v_end, w)) => {
                let before_subj = subject(t, s, v_start, w, self.names, false);
                match before_subj.who {
                    Who::Named(k) => (Some(k), false),
                    Who::Me => (Some(ME.into()), true),
                    Who::Same | Who::Lost => {
                        // VS order (even with pre-verb adverb: «کجا می‌روی؟» با تعجب پرسید پیرزن.)
                        let post_named = if v_end < stop {
                            match subject(t, v_end, stop, w, self.names, false).who {
                                Who::Named(k) => Some(k),
                                _ => None,
                            }
                        } else {
                            None
                        };
                        if let Some(k) = post_named {
                            (Some(k), false)
                        } else if before_subj.who == Who::Same {
                            let lead = Lead { from: s, verb: v_start, words: stop, before: before_subj };
                            (self.who(p, &lead, false), false)
                        } else {
                            (None, false)
                        }
                    }
                }
            }
            None => (None, false),
        };
        let whole = open <= 1 && s >= t.len();
        if v.is_none() && !whole { return None; }
        let who = who.or_else(|| if whole && !self.st.talk.told { self.st.talk.other(p) } else { None });
        if open > from { self.tell(p, from, open); }
        self.put(p, open, e + 1, &who);
        self.st.talk.said(who.clone(), None, p);
        if is_me {
            self.st.about = None;
        } else if let Some(ref k) = who
            && k != ME
        {
            self.st.about = Some((k.clone(), 0));
        }
        let n = self.t[p].len();
        // Mid-quote attribution («بیا تو،» مادر گفت: «هوا سرد است.» / «بیا تو،» مادر گفت، «هوا سرد است.» / «بیا تو!» مادر گفت. «هوا سرد است.»):
        // attribute the immediately following quote to the same speaker.
        if v.is_some() && stop < n {
            let next_open = match self.t[p][stop].k {
                K::Colon => {
                    let mut a = stop + 1;
                    if a < n && self.t[p][a].k == K::Dash { a += 1; }
                    (a < n && self.t[p][a].k == K::Open).then_some(a)
                }
                K::Open => Some(stop),
                K::Stop if stop + 1 < n && self.t[p][stop + 1].k == K::Open => {
                    // Only treat «...» X گفت. «...» as the same speaker if the second quote has no post-quote attribution of its own.
                    let has_own_attr = closing(&self.t, p, stop + 1)
                        .filter(|&(q2, _)| q2 == p)
                        .is_some_and(|(_, e2)| {
                            let mut s2 = e2 + 1;
                            while s2 < n && matches!(self.t[p][s2].k, K::Comma | K::Dash) { s2 += 1; }
                            let stop2 = (s2..n).find(|i| matches!(self.t[p][*i].k, K::Stop | K::Colon | K::Open)).unwrap_or(n);
                            (s2..stop2).any(|i| saying(&self.t[p][s2..stop2], i + 1 - s2).is_some())
                        });
                    (!has_own_attr).then_some(stop + 1)
                }
                _ => None,
            };
            if let Some(a) = next_open {
                let next_i = self.quoted(p, a, &who, None);
                self.st.talk.told = false;
                return Some(next_i);
            }
        }
        let after_stop = if stop < n && self.t[p][stop].k == K::Stop { stop + 1 } else { stop };
        if s < after_stop { self.tell(p, s, after_stop); }
        Some(after_stop)
    }
}

/// How much of the story its narrator tells of themself («من», «رفتم»), from 0 to 1, around each paragraph
fn self_told(t: &[Vec<Tok>]) -> Vec<f64> {
    let share: Vec<(f64, f64)> = t.iter().map(|t| {
        if t.is_empty() || t[0].k == K::Dash || t.iter().any(|x| matches!(x.k, K::Open | K::Colon)) { return (0.0, 0.0); }
        let mut c = (0.0, 0.0);
        for (a, b) in sentences(t, 0, t.len()) {
            let v: Vec<u8> = t[a..b].iter().filter(|x| x.k == K::Word).filter_map(|x| verb(&x.w)).map(|x| x.0).collect();
            if v.is_empty() || t[a..b].iter().any(|x| x.w == "؟") { continue; }
            c.1 += 1.0;
            if v.iter().any(|p| matches!(p, 1 | 4)) { c.0 += 1.0; }
        }
        c
    }).collect();
    (0..t.len()).map(|i| {
        let (a, b) = (i.saturating_sub(40), (i + 40).min(t.len()));
        let (me, all) = share[a..b].iter().fold((0.0, 2.0), |s, x| (s.0 + x.0, s.1 + x.1));
        me / all
    }).collect()
}

/// The names of those who speak in a book: whoever stands before «گفت:»
fn gather(t: &[Vec<Tok>]) -> Names {
    let mut names = Names::default();
    let mut words: HashMap<String, usize> = HashMap::new();
    for t in t {
        let mut from = 0;
        for j in 0..t.len() {
            if t[j].k == K::Stop { from = j + 1; continue; }
            if t[j].k != K::Colon && t[j].k != K::Open || j <= from { continue; }
            let e = if t[j - 1].w == "که" { j - 1 } else { j };
            let Some((v, who)) = saying(&t[from..j], e.saturating_sub(from)) else { continue };
            // (after somebody's words the sentence begins anew: «…» ننه‌اش گفت)
            let a = (from..from + v).rev().find(|i| t[*i].k == K::Colon || t[*i].k == K::Close && t[from..*i].iter().rev().take_while(|x| x.k != K::Open).count() > 5).map_or(from, |i| i + 1);
            if let Who::Named(k) = subject(t, a, from + v, who, &names, true).who {
                // (the words the key was made of, for «مرد تاجر» and «تاجر»)
                let clause = unquoted(&t[a..from + v]);
                let found = (0..clause.len()).find_map(|i| (1..=4.min(clause.len() - i)).find(|n| key(&clause[i..i + n].iter().map(|x| x.w.as_str()).collect::<Vec<_>>()) == k).map(|n| (i, n)));
                if let Some((i, n)) = found { names.words.entry(k.clone()).or_insert_with(|| (i..i + n).map(|j| key(&[&clause[j].w])).collect()); }
                *words.entry(k).or_insert(0) += 1;
            }
            from = j + 1;
        }
        // Second pass: index post-attributed speaker names («...» مرد تاجر گفت. / «...» گفت پیرزن.)
        for j in 0..t.len() {
            if t[j].k != K::Close { continue; }
            let mut s = j + 1;
            while s < t.len() && matches!(t[s].k, K::Comma | K::Dash) { s += 1; }
            let stop = (s..t.len()).find(|i| matches!(t[*i].k, K::Stop | K::Colon | K::Open)).unwrap_or(t.len());
            if let Some((v_start, v_end, who)) = (s..stop).find_map(|i| saying(&t[s..stop], i + 1 - s).map(|(v, w)| (s + v, i + 1, w))) {
                let found_subj = match subject(t, s, v_start, who, &names, true).who {
                    Who::Named(k) => Some((k, s, v_start)),
                    _ if v_end < stop => match subject(t, v_end, stop, who, &names, true).who {
                        Who::Named(k) => Some((k, v_end, stop)),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some((k, ca, cb)) = found_subj {
                    let clause = unquoted(&t[ca..cb]);
                    let found = (0..clause.len()).find_map(|i| (1..=4.min(clause.len() - i)).find(|n| key(&clause[i..i + n].iter().map(|x| x.w.as_str()).collect::<Vec<_>>()) == k).map(|n| (i, n)));
                    if let Some((i, n)) = found { names.words.entry(k.clone()).or_insert_with(|| (i..i + n).map(|m| key(&[&clause[m].w])).collect()); }
                    *words.entry(k).or_insert(0) += 1;
                }
            }
        }
    }
    // «اولدوز آه», once, beside «اولدوز» a hundred times, is no other character
    let once: Vec<String> = words.iter().filter(|(k, n)| **n == 1 && words.iter().any(|(p, m)| *m >= 5 && k.len() > p.len() && k.starts_with(p.as_str())
        && (plain_people().get(p.as_str()).is_some_and(|c| c.is_uppercase()) || names.words.get(*k).is_some_and(|w| w.iter().any(|w| nobody(w) || w == "حرف" || w == "اه" || w.starts_with("به")))))).map(|x| x.0.clone()).collect();
    for k in once { words.remove(&k); }
    names.longest = 5;
    names.lines = words;
    names
}

/// All spoken lines of a stretch of text; those whose speaker is not clear belong to «?»
fn listen(paras: &[&str], t: Vec<Vec<Tok>>, names: &Names, me: &dyn Fn(usize) -> f64) -> Vec<Said> {
    let mut f = Finder { paras, t, names, me, out: Vec::new(), st: State::default() };
    f.run();
    f.out
}

// ---------------------------------------------------------------- who gets which voice

/// What a voice sounds like
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sex { Man, Woman }

/// The characters of a book: their names, and who talks with whom
#[derive(Clone, Debug, Default)]
pub struct Cast {
    names: Names,
    /// how much each page is told by an «I»
    me: Vec<f64>,
    /// every character with its lines, the one with the most first
    who: Vec<(String, usize)>,
    /// how often two of them answer each other
    near: HashMap<(usize, usize), f64>,
    /// how surely two names are one character: «تاجر» and «مرد تاجر»
    same: HashMap<(usize, usize), f64>,
}

impl Cast {
    /// From the paragraphs of every page of a book
    pub fn of<S: AsRef<str>>(pages: &[Vec<S>]) -> Cast {
        let paras: Vec<&str> = pages.iter().flatten().map(|p| p.as_ref()).collect();
        let t: Vec<Vec<Tok>> = paras.iter().map(|p| toks(p)).collect();
        let names = gather(&t);
        let told = self_told(&t);
        let said = listen(&paras, t, &names, &|p| told.get(p).copied().unwrap_or(0.0));
        let mut at = 0;
        let me = pages.iter().map(|p| {
            let m = told.get(at + p.len() / 2).or(told.last()).copied().unwrap_or(0.0);
            at += p.len();
            m
        }).collect();
        let mut lines: HashMap<&str, usize> = HashMap::new();
        for s in said.iter().filter(|s| s.who != "?") { *lines.entry(&s.who).or_insert(0) += 1; }
        let mut who: Vec<(String, usize)> = lines.into_iter().map(|(k, n)| (k.to_string(), n)).collect();
        who.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let no: HashMap<&str, usize> = who.iter().enumerate().map(|(i, x)| (x.0.as_str(), i)).collect();
        let mut near: HashMap<(usize, usize), f64> = HashMap::new();
        let mut answers: HashMap<(usize, usize), f64> = HashMap::new();
        let mut close: HashSet<(usize, usize)> = HashSet::new();
        let turns: Vec<(Option<usize>, usize)> = said.iter().map(|s| (no.get(s.who.as_str()).copied(), s.para)).collect();
        for (i, &(a, p)) in turns.iter().enumerate() {
            let Some(a) = a else { continue };
            for (d, &(b, q)) in turns[i + 1..].iter().take(12).enumerate() {
                let Some(b) = b else { continue };
                if a == b { continue; }
                let pair = (a.min(b), a.max(b));
                if d == 0 && q - p <= 3 { *near.entry(pair).or_insert(0.0) += 1.0; *answers.entry(pair).or_insert(0.0) += 1.0; }
                // (three who talk together are better told apart too)
                else if d < 4 && q - p <= 6 { *near.entry(pair).or_insert(0.0) += 0.25; }
                if q - p <= 25 { close.insert(pair); }
            }
        }
        let mut same = HashMap::new();
        for pair in close {
            let (Some(a), Some(b)) = (names.words.get(&who[pair.0].0), names.words.get(&who[pair.1].0)) else { continue };
            let answers = answers.get(&pair).copied().unwrap_or(0.0);
            if variant(a, b) && (answers <= 0.3 * who[pair.1].1 as f64 || who[pair.1].1 == 1 && answers <= 1.0) { same.insert(pair, who[pair.1].1 as f64 * 0.7 + 1.0); }
        }
        for pair in same.keys() { near.remove(pair); }
        Cast { names, me, who, near, same }
    }

    /// A voice for every character, by its place among `voices` (those that are not the narrator's). The same book and the
    /// same voices always give the same answer.
    pub fn voices(&self, voices: &[Sex]) -> HashMap<String, usize> {
        let n = self.who.len();
        if voices.is_empty() { return HashMap::new(); }
        let choice = voices.contains(&Sex::Man) && voices.contains(&Sex::Woman);
        // (a list for each, so that the order of the map plays no part)
        let mut links: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        for (map, sign) in [(&self.near, 1.0), (&self.same, -1.0)] {
            for (&(a, b), w) in map { links[a].push((b, w * sign)); links[b].push((a, w * sign)); }
        }
        for l in &mut links { l.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))); }
        let mut of: Vec<Option<usize>> = vec![None; n];
        for round in 0..12 {
            let mut moved = false;
            for i in 0..n {
                let cost = |v: usize| {
                    let mut c: f64 = links[i].iter().filter(|(j, _)| of[*j] == Some(v)).map(|x| x.1).sum();
                    if choice { c += self.who[i].1 as f64 * unlike(&self.who[i].0, &self.names, voices[v]); }
                    // (and every voice has its share)
                    c + 0.002 * (0..n).filter(|j| *j != i && of[*j] == Some(v)).map(|j| self.who[j].1 as f64).sum::<f64>()
                };
                let best = (0..voices.len()).min_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap_or(0);
                if of[i] != Some(best) && of[i].is_none_or(|old| cost(best) + 1e-9 < cost(old)) { of[i] = Some(best); moved = true; }
            }
            if !moved && round > 0 { break; }
        }
        self.who.iter().zip(of).filter_map(|(w, v)| Some((w.0.clone(), v?))).collect()
    }

    /// A voice for one character from its name alone, for a book that is not known to its end (a scan, a translation): the
    /// same name has the same voice on every page.
    pub fn voice_by_name(&self, who: &str, voices: &[Sex]) -> Option<usize> {
        let words = self.names.words.get(who);
        let title = |w: &&String| !matches!(w.as_str(), "مرد" | "زن" | "اقا" | "اقای" | "خانم" | "حاجی" | "ملا" | "مشدی" | "کبله");
        let head = words.and_then(|w| w.iter().find(title).or(w.first())).map_or(who, |w| w.as_str());
        // (FNV: the same on every device and in every version)
        let hash = head.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
        let fit: Vec<usize> = voices.iter().enumerate().flat_map(|(i, v)| {
            let c = unlike(who, &self.names, *v);
            std::iter::repeat_n(i, if c > 0.5 { 0 } else if c > 0.2 { 1 } else { 2 })
        }).collect();
        if fit.is_empty() { return (!voices.is_empty()).then_some(0); }
        Some(fit[((hash >> 32) % fit.len() as u64) as usize])
    }

    /// Who speaks in the paragraphs of a page (`paras`), which has `before` in front of it. `page` counts from 0.
    pub fn page(&self, page: usize, before: &[&str], paras: &[&str]) -> Vec<Said> {
        let all: Vec<&str> = before.iter().chain(paras).copied().collect();
        let t = all.iter().map(|p| toks(p)).collect();
        let me = self.me.get(page).copied().unwrap_or(0.0);
        let mut said = listen(&all, t, &self.names, &|_| me);
        said.retain(|s| s.para >= before.len() && s.who != "?");
        for s in &mut said { s.para -= before.len(); }
        said
    }
}

/// «تاجر» and «مرد تاجر», «ماهی» and «ماهی سیاه کوچولو», «گل بادام» and «محمد گل بادام»
fn variant(a: &[String], b: &[String]) -> bool {
    let (a, b) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let (Some(head), Some(first)) = (a.first(), b.first()) else { return false };
    if !a.iter().all(|w| b.contains(w)) { return false; }
    head == first || matches!(first.as_str(), "مرد" | "زن" | "اقا" | "اقای" | "خانم" | "حاجی" | "ملا" | "مشدی" | "کبله" | "پهلوان" | "کچل" | "استاد" | "اوستا" | "دکتر" | "عمو" | "دایی" | "خاله" | "ننه" | "بابا" | "شاه" | "پادشاه" | "سلطان" | "دوشیزه" | "میرزا" | "سید" | "شیخ" | "بیبی" | "اقاجان" | "کلاغ" | "گربه" | "ماهی") && a == &b[1..]
        || plain_people().get(first.as_str()).is_some_and(|c| c.is_uppercase()) && a == &b[1..]
}

/// How badly a voice suits a character (0: well)
fn unlike(k: &str, names: &Names, voice: Sex) -> f64 {
    let words = names.words.get(k);
    let sex = words.and_then(|w| w.iter().find_map(|w| plain_people().get(w.as_str()).copied())).or_else(|| plain_people().get(k).copied());
    let child = words.is_some_and(|w| w.first().is_some_and(|w| matches!(w.as_str(), "پسر" | "پسرک" | "پسربچه" | "پسره")));
    match (sex.map(|c| c.to_ascii_lowercase()), voice) {
        (Some('f'), Sex::Man) => 0.9,
        (Some('m'), Sex::Woman) => if child { 0.1 } else { 0.3 },
        _ => 0.0,
    }
}

/// The list of people, spelled as the words of a key are
fn plain_people() -> &'static HashMap<String, char> {
    static P: std::sync::OnceLock<HashMap<String, char>> = std::sync::OnceLock::new();
    P.get_or_init(|| lists().people.iter().map(|(w, c)| (key(&[w]), *c)).collect())
}

#[cfg(test)]
mod tests {
    use super::{Cast, Sex};

    const STORY: &[&str] = &[
        "روزی روزگاری پیرزنی بود که با پسرش در ده کوچکی زندگی می‌کرد.",
        "پیرزن گفت: پسرم، برو از چشمه آب بیاور.",
        "پسر گفت: چشم، ننه جان. حالا می‌روم.",
        "پسر کوزه را برداشت و راه افتاد. سر راه گرگی دید.",
        "گرگ پرسید: «کجا می‌روی؟»",
        "پسر گفت: «می‌روم آب بیاورم.» و کوزه را نشان داد.",
        "گرگ گفت: من هم با تو می‌آیم.",
    ];

    /// «who: words» for every line with a voice of its own
    fn said(paras: &[&str]) -> Vec<String> {
        let cast = Cast::of(&[paras.to_vec()]);
        cast.page(0, &[], paras).iter().map(|s| format!("{}: {}", s.who, paras[s.para][s.start..s.end].trim())).collect()
    }

    #[test]
    fn the_one_named_before_the_words_says_them() {
        assert_eq!(said(STORY), [
            "پیرزن: پسرم، برو از چشمه آب بیاور.",
            "پسر: چشم، ننه جان. حالا می‌روم.",
            "گرگ: «کجا می‌روی؟»",
            "پسر: «می‌روم آب بیاورم.»",
            "گرگ: من هم با تو می‌آیم.",
        ]);
    }

    #[test]
    fn what_is_not_clear_is_the_narrators() {
        // the narrator's own words, a crowd of two, a quoted name, and a thought of nobody known
        for p in [&["من گفتم: حالا نمی‌آیم."][..], &["یاشار و اولدوز گفتند: ما هم می‌آییم."], &["کتاب «ماهی سیاه کوچولو» را خواندم."], &["هوا سرد بود. باد می‌وزید."], &["- کجا بودی؟", "- همین‌جا."]] {
            assert_eq!(said(p), Vec::<String>::new(), "{p:?}");
        }
    }

    #[test]
    fn the_object_is_not_the_speaker() {
        let p = ["پادشاه گفت: بیا.", "دختر گفت: آمدم.", "پادشاه دست دختر را گرفت و گفت: برویم."];
        assert_eq!(said(&p).last().unwrap(), "پادشاه: برویم.");
    }

    #[test]
    fn compound_and_pluperfect_dialogue_leads_keep_the_speaker() {
        let p = [
            "گربه‌ی سفید گفت: تو گرسنه‌ای؟",
            "گربه‌ی سیاه گفت: نه.",
            "گربه‌ی سیاه لندید و گفت: من هم گرسنه هستم.",
            "عروسک سخنگو جواب داده بود: این گاو معمولی نبوده.",
            "ناگهان زن بابا دادش بلند شد: دختر، صدات را ببر!",
            "ننه‌بزرگ دنبال حرفش را گرفت: اما این پستانک را دور می‌اندازیم.",
        ];
        assert_eq!(said(&p), [
            "گربهسفید: تو گرسنه‌ای؟",
            "گربهسیاه: نه.",
            "گربهسیاه: من هم گرسنه هستم.",
            "عروسکسخنگو: این گاو معمولی نبوده.",
            "زنبابا: دختر، صدات را ببر!",
            "ننهبزرگ: اما این پستانک را دور می‌اندازیم.",
        ]);
    }

    #[test]
    fn how_it_is_said_is_not_who_says_it() {
        assert_eq!(said(&["مادرش ناله کنان گفت: پسرم را بردند."]), ["مادر: پسرم را بردند."]);
        assert_eq!(said(&["یاشار گفت: سلام.", "یاشار به~تندی گفت: زود باش."].map(|p| p.replace('~', "\u{200c}")).iter().map(|p| p.as_str()).collect::<Vec<_>>()), ["یاشار: سلام.", "یاشار: زود باش."]);
        // a title is not the whole name
        assert_eq!(said(&["آقای بهرنگ خوشش آمد و گفت: آفرین."]), ["اقایبهرنگ: آفرین."]);
        // a smile, and then a line that begins with a dash
        assert_eq!(said(&["خبرنگار گفت: سلام.", "خبرنگار لبخندی زد:", "- خوب، بعد چی شد؟"]).last().unwrap(), "خبرنگار: خوب، بعد چی شد؟");
    }

    #[test]
    fn the_one_called_by_the_teller_answers() {
        let p = ["تاری‌وردی گفت: من رفتم.", "گفتم: ننه‌ات چه‌اش است، تاری‌وردی؟", "گفت: مریض است."];
        assert_eq!(said(&p).last().unwrap(), "تاریوردی: مریض است.");
        // (the teller's own words stay with the narrator)
        assert!(!said(&p).iter().any(|l| l.contains("چه‌اش")));
    }

    #[test]
    fn a_character_keeps_its_voice_and_those_who_talk_together_differ() {
        let cast = Cast::of(&[STORY.to_vec()]);
        let women = [Sex::Woman; 3];
        let of = cast.voices(&women);
        assert_eq!(of, cast.voices(&women));
        assert_ne!(of["پسر"], of["گرگ"]);
        assert_ne!(of["پسر"], of["پیرزن"]);
        // a man's voice among them is not the old woman's
        let mixed = cast.voices(&[Sex::Man, Sex::Woman, Sex::Woman]);
        assert_ne!(mixed["پیرزن"], 0);
        assert!(cast.voices(&[]).is_empty());
        // and by the name alone it is the same on every page
        let other = Cast::of(&[vec!["پیرزن گفت: بیا.", "گرگ گفت: نه."]]);
        assert_eq!(cast.voice_by_name("گرگ", &women), other.voice_by_name("گرگ", &women));
        assert_ne!(cast.voice_by_name("پیرزن", &[Sex::Man, Sex::Woman]), Some(0));
    }

    #[test]
    fn places_lie_between_letters_whatever_the_text() {
        for p in ["", ":", "«", "»", "گفت:", "- ", "«» گفت: «", "😀 گفت: «😀»", "مادرش گفت:\u{200c}", "\"a\" گفت: \"", "…گفت:…"] {
            let paras = [p, "مادر گفت: بیا 😀 برویم!", p];
            for s in Cast::of(&[paras.to_vec()]).page(0, &[p], &paras) {
                assert!(s.start < s.end && paras[s.para].is_char_boundary(s.start) && paras[s.para].is_char_boundary(s.end), "{p:?} {s:?}");
            }
        }
    }

    #[test]
    fn spaced_mi_colloquial_midquote_and_aliases_work() {
        assert_eq!(said(&["دوشیزه کلاغه می گفت: «سلام.»"]), ["دوشیزهکلاغه: «سلام.»"]);
        assert_eq!(said(&["مادر داد می‌زنه: «بیا تو!»"]), ["مادر: «بیا تو!»"]);
        assert_eq!(said(&["پسر جواب می‌ده: «الان می‌آم.»"]), ["پسر: «الان می‌آم.»"]);
        assert_eq!(said(&["پیرمرد نهیبی زد: «ساکت!»"]), ["پیرمرد: «ساکت!»"]);
        assert_eq!(said(&["مادر گفت، «بیا تو.»"]), ["مادر: «بیا تو.»"]);
        assert_eq!(said(&["«بیا تو،» مادر گفت: «هوا سرد است.»"]), ["مادر: «بیا تو،»", "مادر: «هوا سرد است.»"]);
        assert_eq!(said(&["«بیا تو.» گفت مادر."]), ["مادر: «بیا تو.»"]);
        assert_eq!(said(&["در را باز کرد. «کیست؟» مادر پرسید."]), ["مادر: «کیست؟»"]);
        assert_eq!(said(&["«بیا.» مادر گفت. «نمی‌آیم.» پسر گفت."]), ["مادر: «بیا.»", "پسر: «نمی‌آیم.»"]);
        assert_eq!(said(&["پیرمرد گفت:", "«سال‌ها پیش مردی بود.", "«روزی به کوه رفت.»"]), ["پیرمرد: «سال‌ها پیش مردی بود.", "پیرمرد: «روزی به کوه رفت.»"]);
        assert_eq!(said(&["ننهاش گفت: بیا.", "ننه گفت: رفتم."]), ["ننه: بیا.", "ننه: رفتم."]);
        // Negated «نمی گفت:» must not trigger affirmative dialogue
        assert!(said(&["او هرگز نمی گفت: «سلام.»"]).is_empty());
        // 2nd-person & spaced possessives unify with kin name
        assert_eq!(said(&["پدرت گفت: بیا.", "پدرتان گفت: برو.", "دده اش گفت: صبر کن."]), ["پدر: بیا.", "پدر: برو.", "دده: صبر کن."]);
        // 3-way vocative sets addressee for dash reply, and Open::Next preserves `to`
        let three = [
            "مادر گفت: شام آماده است.",
            "پدر گفت: دستت درد نکند.",
            "اولدوز گفت: سلام.",
            "مادر به اولدوز گفت:",
            "کجا بودی؟",
            "- همین‌جا بودم.",
        ];
        assert_eq!(said(&three).last().unwrap(), "اولدوز: همین‌جا بودم.");
        let voc = [
            "مادر گفت: شام آماده است.",
            "پدر گفت: دستت درد نکند.",
            "اولدوز گفت: سلام.",
            "مادر گفت: اولدوز، کجا بودی؟",
            "- همین‌جا بودم.",
        ];
        assert_eq!(said(&voc).last().unwrap(), "اولدوز: همین‌جا بودم.");
        // Unknown subject seeing a known character in a negative clause must not steal speaker
        let neg = [
            "کچل‌حمزه گفت: من رفتم.",
            "صبح دلی مهتر آمد و دید نه دورآت سر جایش است و نه کچل‌حمزه.",
            "گفت: وای بر من!",
        ];
        assert!(!said(&neg).last().unwrap().starts_with("کچلحمزه: وای"));
    }
}

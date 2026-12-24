//! Persian words the speech model reads wrong, found by reading all of Samad Behrangi's books aloud against the dictionary.
//! `STEMS` have one right reading and are mended with any ending («گنجشک‌ها»); `in_context` picks between two real readings
//! by the words around («پهلوی پدرش» pahluye, «رژیم پهلوی» pahlavi).
//! Words from the lists and the user's own corrections never come here: they are put in before this step.

use crate::lexicon::{align_words, core, is_dictionary_word, skeleton};

pub(crate) mod ezafe;
pub(crate) mod lookalikes;

/// Words with one reading. In the phoneme code of the model: S ش, C چ, ; ژ, A آ, ? ع/ء.
const STEMS: &[(&str, &str)] = &[
    // verbs
    ("رفت", "raft"), ("رفتم", "raftam"), ("رفته", "rafte"), ("رفتی", "rafti"), ("رفتیم", "raftim"), ("رفتید", "raftid"), ("رفتند", "raftand"), ("نشست", "neSast"), ("نشسته", "neSaste"), ("می‌رفت", "miraft"), ("می‌رفتم", "miraftam"), ("می‌رفتیم", "miraftim"), ("می‌رفتند", "miraftand"),
    ("نمیرد", "namirad"), ("ببرم", "bebaram"), ("نچینی", "naCini"), ("بخند", "bexand"), ("بخشکم", "bexoSkam"),
    ("می‌جویدند", "mijavidand"), ("می‌رویاند", "miruyAnad"), ("بجود", "bejavad"), ("نیافته", "nayAfte"), ("پلکید", "pelekid"), ("می‌پلکیدند", "mipelekidand"),
    ("توپید", "tupid"), ("می‌پلکم", "mipelekam"), ("می‌پلکد", "mipelekad"), ("می‌پلکند", "mipelekand"), ("تپید", "tapid"), ("سرید", "sorid"), ("نمودن", "nemudan"), ("می‌کشمش", "mikoSamaS"),
    // everyday words
    ("بز", "boz"), ("تف", "tof"), ("لب", "lab"), ("کرت", "kart"), ("کور", "kur"), ("قدم", "qadam"), ("دره", "darre"), ("تکه", "tekke"), ("کله", "kalle"),
    ("کپه", "koppe"), ("حقه", "hoqqe"), ("بته", "botte"), ("گنده", "gonde"), ("هلو", "holu"), ("شفتالو", "SaftAlu"), ("گنجشک", "gonjeSk"), ("کلوخ", "kolux"),
    ("زگیل", "zegil"), ("سرگین", "sergin"), ("سندان", "sendAn"), ("سپور", "supur"), ("سرنا", "sornA"), ("کلش", "kolaS"), ("یابو", "yAbu"), ("قوچ", "quC"),
    ("قوز", "quz"), ("منقار", "menqAr"), ("منجوق", "monjuq"), ("دمرو", "damaru"), ("دودل", "dodel"), ("متکا", "motakkA"), ("پستانک", "pestAnak"),
    ("پستان", "pestAn"), ("پشک", "peSk"), ("پتک", "potk"), ("پکر", "pakar"), ("پاورچین", "pAvarCin"), ("چمباتمه", "CombAtme"), ("چلاق", "ColAq"),
    ("چلفتی", "Colofti"), ("چغاله", "CaqAle"), ("هچل", "haCal"), ("کرچک", "karCak"), ("گرز", "gorz"), ("جنگل", "jangal"), ("خرمن", "xarman"),
    ("چارک", "CArak"), ("تغار", "taqAr"), ("دنج", "denj"), ("سمج", "semej"), ("زردک", "zardak"), ("سنبه", "sonbe"), ("چرک", "Cerk"), ("نقب", "naqb"),
    ("سوخاری", "soxAri"), ("گازوییل", "gAzoyil"), ("دله‌دزد", "daledozd"), ("توله‌سگ", "tulesag"), ("ردپا", "raddepA"), ("دخمه", "daxme"),
    ("بیات", "bayAt"), ("گرنه", "garna"), ("وگرنه", "vagarna"), ("هرهر", "herher"), ("هق‌هق", "heqheq"), ("له‌له", "lahlah"), ("قهقهه", "qahqahe"),
    ("قشقرق", "qeSqereq"), ("ولوله", "velvele"), ("عربده", "?arbade"), ("خش‌وخش", "xeSoxeS"), ("پی‌درپی", "peydarpey"), ("تته‌پته", "tetepete"),
    ("هیجده", "hijdah"), ("نیمشب", "nimeSab"), ("همره", "hamrah"), ("هلم", "holam"), ("نیرو", "niru"), ("پیرزن", "pirezan"), ("گلوله‌باران", "golulebArAn"),
    ("دخترعمو", "doxtaramu"), ("مشدی", "maSdi"), ("بیگم", "beygom"), ("وردی", "verdi"), ("گله‌دار", "galledAr"), ("قدغن", "qadeqan"),
    ("سهند", "sahand"), ("عزراییل", "?ezrA?il"), ("عزرائیل", "?ezrA?il"), ("مرجع", "marja?"), ("بهمان", "bahmAn"), ("دگنک", "daganak"), ("خیال", "xiyAl"),
    ("خاک", "xAk"), ("رگ", "rag"), ("سگ", "sag"), ("اجلت", "?ajalat"), ("کتک", "kotak"), ("گورتان", "guretAn"), ("گولت", "gulat"), ("کشکت", "kaSkat"),
    ("گاوش", "gAvaS"), ("نیششان", "niSeSAn"), ("سرت", "sarat"), ("چشمانش", "CeSmAnaS"), ("تشک", "toSak"), ("چادر", "CAdor"),
    ("ندای", "nedAye"), ("زنت", "zanat"), ("دوستت", "dustat"), ("اسبت", "?asbat"), ("مچش", "moCaS"),
    // adjectives and nouns of the essays
    ("قطع", "qat?"), ("نفع", "naf?"), ("رفع", "raf?"), ("منع", "man?"), ("طبع", "tab?"), ("جمع", "jam?"), ("وقایع", "vaqAye?"), ("وضع", "vaz?"),
    ("ضم", "zamm"), ("طب", "tebb"), ("طبابت", "tebAbat"), ("سنن", "sonan"), ("تطور", "tatavvor"), ("فصد", "fasd"), ("مسهل", "moshel"), ("قبور", "qobur"),
    ("قدما", "qodamA"), ("ملتفت", "moltafet"), ("موعظه", "mo?eze"), ("هبوط", "hobut"), ("پرورده", "parvarde"), ("جلاد", "jallAd"), ("خوانین", "xavAnin"),
    ("بطلان", "botlAn"), ("بذل", "bazl"), ("تبرئه", "tabra?e"), ("تفنن", "tafannon"), ("تفننی", "tafannoni"), ("تفنگچی", "tofangCi"), ("جنت", "jannat"),
    ("جنرال", "jenerAl"), ("جبارانه", "jabbArAne"), ("حشم", "haSam"), ("خدعه", "xod?e"), ("خراج", "xarAj"), ("خیانتکار", "xiyAnatkAr"), ("دلال", "dallAl"),
    ("دکاندار", "dokkAndAr"), ("رعایا", "ro?AyA"), ("رباخوار", "rebAxAr"), ("روشویی", "ruSuyi"), ("زجردیده", "zajrdide"), ("ستبر", "setabr"),
    ("سجایا", "sajAyA"), ("سرتیپ", "sartip"), ("شیردل", "Sirdel"), ("صحاف", "sahhAf"), ("عریضه", "?arize"), ("عصیان", "?osyAn"), ("عصیانگر", "?osyAngar"),
    ("عفریت", "?efrit"), ("عمال", "?ommAl"), ("عیاش", "?ayyAS"), ("غمی", "qami"), ("فتوت", "fotovvat"), ("فراست", "ferAsat"), ("فرورونده", "foruravande"),
    ("قحبه", "qahbe"), ("قرق", "qoroq"), ("قرمساق", "qoromsAq"), ("قمر", "qamar"), ("لعل", "la?l"), ("مبصر", "mobser"), ("متناقض", "motanAqez"),
    ("مجال", "majAl"), ("مراعات", "morA?At"), ("مروت", "morovvat"), ("مسخ", "masx"), ("مشاطه", "maSSAte"), ("مفلس", "mofles"), ("ملوکانه", "molukAne"),
    ("موجه", "movajjah"), ("موخره", "mo?axxare"), ("میسیونر", "misiyoner"), ("ناجوانمرد", "nAjavAnmard"), ("ناسالم", "nAsAlem"), ("ناکس", "nAkes"),
    ("نامکشوف", "nAmakSuf"), ("نحوست", "nohusat"), ("نفاق", "nefAq"), ("نوبر", "nobar"), ("نوگل", "nogol"), ("نوخاسته", "noxAste"), ("نونوار", "nonavAr"),
    ("هرویین", "hero?in"), ("هودج", "hodaj"), ("پابرهنگی", "pAberehnegi"), ("برهنگی", "berehnegi"), ("پرارج", "por?arj"), ("پرافتخار", "por?eftexAr"),
    ("پردل", "pordel"), ("پردامنه", "pordAmane"), ("پرقیمت", "porqeymat"), ("پرچانه", "porCAne"), ("پرچانگی", "porCAnegi"), ("پرتوان", "portavAn"),
    ("پیاده‌روی", "piyAderavi"), ("پیشه‌ور", "piSevar"), ("چشم‌پوشی", "CeSmpuSi"), ("نیمه‌تاریک", "nimetArik"), ("گیل‌گمش", "gilgameS"),
    ("منجم", "monajjem"), ("ملحد", "molhed"), ("مطبخ", "matbax"), ("متوقف", "motavaqqef"), ("مستعمره", "mosta?mere"), ("صدراعظم", "sadra?zam"),
    ("مخصوصی", "maxsusi"), ("اطلاعات", "?ettelA?At"), ("اندرون", "?andarun"), ("بلندقد", "bolandqad"), ("تزلزل", "tazalzol"), ("تفاوت", "tafAvot"),
    ("تغزل", "taqazzol"), ("تصحیح", "tashih"), ("ترشرویی", "torSruyi"), ("حواس", "havAs"), ("اصحاب", "?ashAb"), ("مشهور", "maShur"), ("درویش", "darviS"),
    ("جبل", "jabal"), ("جربزه", "jorboze"), ("کوردل", "kurdel"), ("کودن", "kowdan"), ("فیلسوفان", "filsufAn"), ("وزرا", "vozarA"), ("هردمبیل", "hardambil"),
    ("سراینده", "sarAyande"), ("رطب", "rotab"), ("ثقل", "seql"), ("پاشوره", "pASure"), ("زوزه", "zuze"), ("کرم‌ها", "kermhA"), ("کرم‌های", "kermhAye1"), ("اشارت", "?eSArat"),
    ("سرزنش", "sarzaneS"), ("انگلیس", "?engelis"), ("جهت", "jahat"), ("شکوائیه", "SekvA?iye"), ("حداقل", "haddeaqal"), ("کج‌ومعوج", "kajomo?avvaj"),
    ("رسول", "rasul"), ("ماوقع", "mAvaqa?"), ("پان‌ترکیسم", "pAntorkism"), ("رمیده", "ramide"), ("انگیزد", "?angizad"), ("مسئول", "mas?ul"), ("تپش", "tapeS"),
    ("صدادار", "sedAdAr"), ("گوشتالو", "guStAlu"), ("یمین", "yamin"), ("فیلسوف", "filsuf"), ("نطق", "notq"),
    // names
    ("نیوتن", "niyoton"), ("کپرنیک", "kopernik"), ("کپلر", "kepler"), ("بطلمیوس", "batlamiyus"), ("ارسطو", "?arastu"), ("قورقود", "qorqud"), ("ژول", ";ul"),
    ("بابلی", "bAbeli"), ("پرتستان", "porotestAn"),
    // from his essays
    ("قره", "qare"), ("مسیل", "masil"), ("پیه", "pih"), ("خیط", "xit"), ("کاینات", "kAyenAt"), ("بلی", "bali"), ("بیتوته", "beytute"), ("بیسبال", "beysbAl"),
    ("تلمبار", "talambAr"), ("خصوصی", "xosusi"), ("خیمه", "xeyme"), ("دنبک", "dombak"), ("دیپلمه", "diplome"), ("رختشویی", "raxtSuyi"), ("زمهریر", "zamharir"), ("زوار", "zavvAr"),
    ("سرتق", "serteq"), ("شکم", "Sekam"), ("طرار", "tarrAr"), ("طمع", "tama?"), ("غمزه", "qamze"), ("فضلا", "fozalA"), ("فلکلور", "folklor"), ("قباله", "qabAle"),
    ("قرقی", "qerqi"), ("مترقی", "moteraqqi"), ("متلک", "matalak"), ("مستخدم", "mostaxdem"), ("مسیو", "mosiyo"), ("مظفرالدین", "mozaffareddin"), ("چشم", "CeSm"), ("مدتی", "moddati"),
    ("مرخصی", "moraxxasi"), ("توسری", "tusari"), ("جانفشانی", "jAnfeSAni"), ("جسارت", "jesArat"), ("سیدان", "seyyedAn"), ("براده", "borAde"), ("بلورین", "bolurin"), ("بگذرد", "begzarad"),
    ("بگذریم", "begzarim"), ("تروتمیز", "tarotamiz"), ("تلیت", "tilit"), ("بخیل", "baxil"), ("دوزنده", "duzande"), ("سرسلسله", "sarselsele"), ("شیردلی", "Sirdeli"), ("صنایع", "sanAye?"),
    ("عدوان", "?odvAn"), ("عیاشی", "?ayyASi"), ("لجن", "lajan"), ("متوسل", "motevassel"), ("پرفسور", "porofosor"), ("پرمدعا", "pormodda?A"), ("کفاش", "kaffAS"), ("کفاف", "kafAf"),
    ("کلنل", "kolonel"), ("کمره", "kamare"), ("خضر", "xezr"), ("صناعی", "sanA?i"), ("متنوع", "motenavve?"), ("آدم‌کشی", "?AdamkoSi"), ("والله", "vallAh"), ("بینگارند", "biyengArand"),
    ("ضدبشری", "zeddebaSari"), ("مدول", "modul"), ("علیا", "?olyA"), ("حسنی", "hasani"), ("جنگ‌های", "janghAye1"), ("آدمهای", "?AdamhAye1"), ("جنگ‌ها", "janghA"), ("نهم", "nohom"), ("دهم", "dahom"),
    ("فساد", "fesAd"), ("استخوان", "?ostoxAn"), ("گندم", "gandom"), ("اخت", "?oxt"), ("فتیله", "fetile"),
    // found reading all 37 books again (December 2026)
    ("کجاوه", "kajAve"), ("خجل", "xejel"), ("توپر", "topor"), ("صفا", "safA"), ("شپش", "SepeS"), ("پاپی", "pApey"), ("های\u{200c}های", "hAyhAy"),
    ("بنگرد", "benegarad"), ("قهرآمیز", "qahrAmiz"), ("ببری", "bebari"), ("دیوئی", "diyu?i"), ("صاحبعلی", "sAheb?ali"), ("داغون", "dAqun"),
    ("اژدها", "?e;dehA"), ("زاگرس", "zAgros"), ("ذوق", "zoq"), ("محتکرین", "mohtakerin"), ("اصحابه", "?ashAbe"), ("بیخودی", "bixodi"),
    ("سینما", "sinemA"), ("شوروی", "Suravi"), ("اکبیری", "?ekbiri"), ("بخوری", "bexori"), ("می\u{200c}مرد", "mimord"), ("بگذر", "begzar"),
    ("بگذرم", "begzaram"), ("چلاقی", "ColAqi"), ("چغلی", "Coqoli"), ("جلوت", "jelot"), ("مشهدی", "maShadi"), ("عوعو", "?o?o"), ("پریزاد", "parizAd"),
    ("پرشکسته", "parSekaste"), ("اتراق", "?otrAq"), ("گند", "gand"), ("کیلومتر", "kilometr"), ("مف", "mof"), ("عنقریب", "?anqarib"), ("ادات", "?adAt"),
    ("پشکل", "peSkel"), ("کله\u{200c}شقی", "kalleSaqqi"), ("نک", "nok"), ("چسبانده", "CasbAnde"), ("می\u{200c}و", "miyu"), ("گل\u{200c}آلود", "gelAlud"),
    // heard wrong by the user in «ماهی سیاه کوچولو»
    ("لجم", "lajam"), ("پسکی", "pasaki"), ("ماهی\u{200c}ای", "mAhiyi"), ("ماهیگیر", "mAhigir"),
    // «افسانه‌های آذربایجان» and the letters
    ("گنج", "ganj"), ("موج", "moj"), ("سنگ", "sang"), ("ملا", "mollA"), ("امت", "?ommat"), ("چشمش", "CeSmaS"), ("طرفش", "tarafaS"), ("جلوش", "jeloS"), ("تیزتن", "tiztan"),
    ("شقه", "Saqqe"), ("خمره", "xomre"), ("خمره\u{200c}سوار", "xomresavAr"), ("خمره\u{200c}سواری", "xomresavAri"), ("النگو", "?alangu"), ("انارخاتون", "?anArxAtun"), ("قلیچ", "qeliC"), ("اذانگو", "?azAngu"),
    ("اذان\u{200c}گو", "?azAngu"), ("توبره", "tubre"), ("سله", "salle"), ("قراول", "qarAvol"), ("انعام", "?en?Am"), ("حلوافروش", "halvAforuS"), ("منگول", "mangul"), ("رشتن", "reStan"), ("غلتاند", "qaltAnd"),
    ("کلکش", "kalakaS"), ("بسش", "basaS"), ("قدش", "qaddaS"), ("مرضش", "marazaS"), ("کفشش", "kafSaS"), ("کدخداست", "kadxodAst"), ("قدمتان", "qadametAn"), ("نزدش", "nazdaS"), ("نورس", "noras"),
    ("ککت", "kakat"), ("نگزد", "nagazad"), ("پاشوی", "pASavi"), ("رکعت", "rak?at"), ("بچران", "beCarAn"), ("خرچسونه", "xarCosune"), ("چاقو", "CAqu"), ("مترس", "matars"), ("درنیاور", "darnayAvar"),
    ("افتان", "?oftAn"), ("ملازمان", "molAzemAn"), ("دخترعموجان", "doxtaramujAn"), ("چنباتمه", "CombAtme"), ("شیربهای", "SirbahAye1"), ("شیربهایش", "SirbahAyaS"), ("نئون", "ne?on"), ("اشل", "?eSel"), ("موهبت", "mohebat"),
    // found by letting it read the app's own help aloud
    ("منوها", "menuhA"), ("منوهای", "menuhAye1"), ("عمرتان", "?omretAn"), ("عمرشان", "?omreSAn"), ("عمرمان", "?omremAn"), ("منبع", "manba?"), ("مجمع", "majma?"), ("شمع", "Sam?"), ("مرورگر", "morurgar"),
    ("ظفر", "zafar"), ("آدرست", "?Adreset"), ("نفرتان", "naferetAn"), ("عواملی", "?avAmeli"), ("لایحه\u{200c}ی", "lAyeheye1"), ("ظنی", "zanni"), ("رضی", "razi"), ("مفصلی", "mofassali"), ("کوته\u{200c}بینانه", "kutahbinAne"),
    ("زاهدنمایی", "zAhednamAyi"), ("صمدآقا", "samadAqA"), ("هیجده\u{200c}ساله", "hijdahsAle"), ("تلگرافخانه", "telgrAfxAne"), ("متنفر", "motenaffer"), ("متنفریم", "motenafferim"), ("برگ", "barg"), ("مسخش", "masxaS"), ("می\u{200c}ماندم", "mimAndam"), ("می\u{200c}حسابی", "meye1 hesAbi"),
];

/// The endings a listed word takes: spelling, sound after a consonant, after ه (e), after و (u)
const ENDINGS: &[(&str, &str, &str, &str)] = &[
    ("هایشان", "hAyeSAn", "hAyeSAn", "hAyeSAn"), ("هایتان", "hAyetAn", "hAyetAn", "hAyetAn"), ("هایمان", "hAyemAn", "hAyemAn", "hAyemAn"),
    ("هایش", "hAyaS", "hAyaS", "hAyaS"), ("هایم", "hAyam", "hAyam", "hAyam"), ("هایت", "hAyat", "hAyat", "hAyat"), ("هایی", "hAyi", "hAyi", "hAyi"),
    ("های", "hAye1", "hAye1", "hAye1"), ("هاش", "hAS", "hAS", "hAS"), ("هام", "hAm", "hAm", "hAm"), ("هات", "hAt", "hAt", "hAt"), ("ها", "hA", "hA", "hA"),
    ("شان", "eSAn", "SAn", "SAn"), ("تان", "etAn", "tAn", "tAn"), ("مان", "emAn", "mAn", "mAn"), ("اش", "aS", "aS", "aS"), ("ام", "am", "am", "am"),
    ("ات", "at", "at", "at"), ("ای", "i", "i", "i"), ("یش", "iyaS", "yaS", "yaS"), ("یم", "iyam", "yam", "yam"), ("یت", "iyat", "yat", "yat"), ("یی", "iyi", "yi", "yi"),
    ("ان", "An", "", ""), ("ش", "aS", "", ""), ("م", "am", "", ""), ("ت", "at", "", ""), ("ی", "i", "ye1", "ye1"),
];

fn vowel_end(p: &str) -> bool {
    p.ends_with(['A', 'u', 'i', 'o', 'e'])
}

/// `base` with the ezafe the old reading `cur` had
pub(crate) fn keep_ezafe(cur: &str, base: &str) -> String {
    if !cur.ends_with('1') || base.ends_with('1') {
        return base.to_string();
    }
    format!("{base}{}", if vowel_end(base) { "ye1" } else { "e1" })
}

/// `cur` without its ezafe
fn no_ezafe(key: &str, cur: &str) -> String {
    // «مجموعه را» read "majmu?e1": the e is the word's own
    if key.ends_with('ه') && !cur.ends_with("ye1") && !cur.ends_with("he1") {
        return cur.trim_end_matches('1').to_string();
    }
    cur.strip_suffix("ye1").filter(|p| vowel_end(p)).or_else(|| cur.strip_suffix("e1")).unwrap_or(cur.trim_end_matches('1')).to_string()
}

/// What the letters at the end of `key` say for certain
fn ending(key: &str, cur: &str) -> Option<String> {
    let bare = cur.trim_end_matches('1');
    // «ان» has an alef: «کارخانه‌هایشان» kArxAnehAyeSAn, never ‑San
    if key.chars().count() > 4 && key.ends_with("ان") {
        for (wrong, tail) in [("an", ""), ("ane", "e")] {
            if let Some(p) = bare.strip_suffix(wrong).filter(|_| tail.is_empty() || cur.ends_with('1')) {
                return Some(format!("{p}An{tail}{}", if cur.ends_with('1') { "1" } else { "" }));
            }
        }
    }
    // «جامعه‌ی» jAme?eye
    if key.ends_with("عه\u{200c}ی") && bare.ends_with("?e") {
        return Some(format!("{bare}ye1"));
    }
    None
}

/// «رمزتان», «عمرشان»: before these endings the model puts a vowel between the word's own last two consonants (ramazetAn,
/// ?omereSAn). The word as the dictionary has it, and the ending; a word with a second reading («کرم») is left to the sentence
fn possessive(key: &str, cur: &str) -> Option<String> {
    let (end, tail) = [("تان", "etAn"), ("شان", "eSAn"), ("مان", "emAn")].into_iter().find(|e| key.ends_with(e.0))?;
    let stem = key.strip_suffix(end)?.trim_end_matches('\u{200c}');
    // («هرزمان» is هر and زمان)
    if stem.chars().count() < 3 || stem == "هرز" || is_dictionary_word(key) || lookalikes::known(stem) {
        return None;
    }
    let p = crate::lexicon::lookup_phonemes(stem)?;
    let consonant = |c: char| !"aeiouAy1".contains(c);
    let mut last = p.chars().rev();
    let cluster = last.next().is_some_and(consonant) && last.next().is_some_and(consonant);
    let want = format!("{p}{tail}");
    (cluster && cur.trim_end_matches('1') != want && sounds(cur) == sounds(&want)).then(|| keep_ezafe(cur, &want))
}

/// Whether `cur` already says `want`, bar the ezafe and the glottal stops
fn same(cur: &str, want: &str) -> bool {
    let plain = |s: &str| s.chars().filter(|c| *c != '1' && *c != '?').collect::<String>();
    let (c, w) = (plain(cur), plain(want));
    c == w || c == format!("{w}e") || c == format!("{w}ye")
}

/// The consonants, a doubled one once
fn sounds(ph: &str) -> String {
    // (S is ش and s is س: the case stays)
    let mut s: String = ph.chars().filter(|c| !"aeoiuAy?1;-".contains(*c)).collect();
    let mut last = '\0';
    s.retain(|c| { let keep = c != last; last = c; keep });
    s
}

/// Old print joins «به» to the next word, and the model then reads one strange word («باو» bAv, not «به او»). Only
/// these whole words: many ordinary words begin the same way («باور», «بابا»)
const JOINED_POINTING: &[(&str, &str)] = &[
    ("باو", "be?u"), ("بآن", "be?An"), ("بآنها", "be?AnhA"), ("باین", "be?in"), ("باینها", "be?inhA"), ("بایشان", "be?iSAn"),
    ("بآنجا", "be?AnjA"), ("باینجا", "be?injA"), ("بآنسو", "be?Ansu"), ("باینسو", "be?insu"), ("بآنسوی", "be?Ansuye1"),
    ("باینسوی", "be?insuye1"),
];
/// The same with a noun, which may still carry the «-e» that joins it to the next word
const JOINED_NOUNS: &[(&str, &str)] = &[("بآب", "be?Ab"), ("بابرو", "be?abru"), ("بنابودی", "benAbudi"), ("بخانه", "bexAne"), ("بکوه", "bekuh")];

fn joined(key: &str, cur: &str) -> Option<String> {
    let key = key.replace('\u{200c}', "");
    let find = |t: &[(&str, &'static str)]| t.iter().find(|x| x.0 == key).map(|x| x.1);
    // (no «-e» after «او», «آن», «این»: the model put one after its strange word)
    let p = find(JOINED_POINTING).map(|p| p.to_string()).or_else(|| find(JOINED_NOUNS).map(|p| keep_ezafe(cur, p)))?;
    (p != cur).then_some(p)
}

fn listed(key: &str, cur: &str) -> Option<String> {
    type Map = std::collections::HashMap<String, &'static str>;
    static MAP: std::sync::OnceLock<Map> = std::sync::OnceLock::new();
    let map = MAP.get_or_init(|| STEMS.iter().map(|(w, p)| (w.replace('\u{200c}', ""), *p)).collect());
    let whole = key;
    let key = key.replace('\u{200c}', "");
    if let Some(p) = map.get(&key) {
        // «نشسته اند» read as one word: neSasteand holds both
        let holds_more = { let (c, w) = (sounds(cur), sounds(p)); c.len() > w.len() && c.starts_with(&w) };
        return (!same(cur, p) && !holds_more).then(|| keep_ezafe(cur, p));
    }
    // «دلالت» is not «دلال» with an ending
    if is_dictionary_word(whole) {
        return None;
    }
    for (end, after_consonant, after_e, after_u) in ENDINGS {
        let Some(stem) = key.strip_suffix(end) else { continue };
        // «رفته‌ام» is رفته and ام, not رفت and هام
        if end.starts_with('ه') && whole.contains("ه\u{200c}ا") {
            continue;
        }
        let Some(p) = map.get(stem) else { continue };
        let short = stem.chars().count() < 4;
        if short && !end.starts_with('ه') && !matches!(stem, "لب" | "بز" | "سگ" | "هلو") {
            return None;
        }
        let tail = if p.ends_with('e') && stem.ends_with('ه') { after_e } else if p.ends_with('u') { after_u } else { after_consonant };
        if tail.is_empty() || (p.ends_with(['A', 'i']) && !end.starts_with('ه')) {
            return None;
        }
        // the word is right up to the ending: the model's own ending stays
        let plain = |s: &str| s.chars().filter(|c| *c != '1' && *c != '?').collect::<String>();
        if plain(cur).starts_with(&plain(p)) {
            return None;
        }
        return Some(keep_ezafe(cur, &format!("{p}{tail}")));
    }
    None
}

const NUMBERS: &[&str] = &["یک", "دو", "سه", "چهار", "پنج", "شش", "هفت", "هشت", "نه", "ده", "یازده", "دوازده", "پانزده", "بیست", "سی", "چهل", "پنجاه", "شصت",
    "هفتاد", "هشتاد", "نود", "صد", "دویست", "پانصد", "هزار", "میلیون", "میلیارد", "چند"];
const UNITS: &[&str] = &["تا", "نفر", "نفری", "سال", "ساله", "سالم", "سالش", "سالگی", "روز", "روزه", "روزی", "روزمان", "روزش", "دقیقه", "دقیقه‌ای", "ثانیه", "ساعت",
    "ماه", "ماهه", "هفته", "متر", "متری", "کیلومتر", "کیلومتری", "کیلو", "گرم", "سیر", "تومان", "تومن", "تومانی", "ریال", "ریالی", "شاهی", "قران", "بار", "برابر",
    "درصد", "قدم", "جلد", "صفحه", "شماره", "منبع", "نوع", "کتاب", "برگ", "فرسخ", "فرسنگ", "نامه", "دفعه", "اصل", "فرمان", "درجه"];
/// Words that show «پهلوی» is the shahs' name or the old language
const PAHLAVI_BEFORE: &[&str] = &["شاه", "رضاشاه", "رضا", "محمدرضا", "محمدرضاشاه", "اشرف", "فرح", "شمس", "رژیم", "حکومت", "دولت", "دوره", "دوره‌ی", "دورهٔ", "دوران", "عصر", "عهد",
    "زمان", "سلسله", "سلسله‌ی", "سلسلهٔ", "خاندان", "خانواده", "خانواده‌ی", "سلطنت", "دربار", "زبان", "خط", "متون", "متن", "ادبیات", "فارسی", "خیابان", "دانشگاه", "بنیاد", "بندر",
    "کلاه", "دیکتاتوری", "استبداد", "ارتش", "ایران", "سقوط", "سرنگونی", "کودتای", "سیاست", "سیاست‌های", "سرکوب", "خاندانِ",
    "نظام", "رژیمِ", "قدرت", "تاریخ", "آثار", "کتیبه‌ی", "کتیبه", "واژه", "واژه‌ی", "مخالفان", "طرفداران", "هواداران"];
const PAHLAVI_AFTER: &[&str] = &["اول", "دوم", "ها", "اشکانی", "ساسانی", "و", "را", "که", "است", "بود", "شد", "در", "از", "با", "به", "تا", "نیز", "سقوط", "باستان"];

/// The word's reading among these neighbours, when the one the model chose is wrong
fn in_context(words: &[String], i: usize, cur: &str) -> Option<String> {
    let at = |k: isize| -> String {
        let k = i as isize + k;
        if k < 0 || k as usize >= words.len() { String::new() } else { core(&words[k as usize]).trim_end_matches('\u{0650}').to_string() }
    };
    let stop = |k: usize| words.get(k).is_some_and(|w| w.ends_with(['.', '،', '؛', ':', '!', '؟', '?', ',', '…', ')', '»']));
    let key = at(0);
    // a neighbour across a comma or a full stop says nothing
    let (b1, b2) = if i > 0 && stop(i - 1) { (String::new(), String::new()) } else if i > 1 && stop(i - 2) { (at(-1), String::new()) } else { (at(-1), at(-2)) };
    let (n1, n2) = if stop(i) { (String::new(), String::new()) } else if stop(i + 1) { (at(1), String::new()) } else { (at(1), at(2)) };
    let (b1, b2, n1, n2) = (b1.as_str(), b2.as_str(), n1.as_str(), n2.as_str());
    let bare = cur.trim_end_matches('1');
    let is = |w: &str, list: &[&str]| list.contains(&w);
    let set = |p: &str| (cur != p).then(|| p.to_string());
    let keep = |p: &str| (!same(cur, p)).then(|| keep_ezafe(cur, p));
    let starts = |w: &str, list: &[&str]| list.iter().any(|x| w.starts_with(x));
    match key.as_str() {
        // «پهلوی پدرش نشست» beside, «رژیم پهلوی» the dynasty
        "پهلوی" => {
            if n1.is_empty() || is(b1, PAHLAVI_BEFORE) || is(n1, PAHLAVI_AFTER) {
                return None;
            }
            let politics = words.iter().any(|w| is(&core(w), &["رضاشاه", "محمدرضا", "رژیم", "سلطنت", "سلسله", "خاندان", "اشرف", "دیکتاتوری", "انقلاب", "شاهنشاهی"]));
            let beside = starts(b1, &["نشست", "نشین", "بنشین", "می‌نشین", "ایستاد", "ایستاده", "خوابید", "آمد", "رفت", "برو", "بیا"]) || is(b1, &["را", "هم", "به", "روی", "بالا"]);
            if politics && !beside { None } else { set("pahluye1") }
        }
        "ده" => {
            let number = is(n1, NUMBERS) || is(n1, UNITS) || (is(b1, &["تا", "یا", "و"]) && is(b2, NUMBERS));
            let village = is(b1, &["به", "از", "توی", "تو", "در", "همان", "این", "آن", "مردم", "اهل", "اهالی", "ارباب", "دختران", "زنان", "بچه‌های", "طرف", "نزدیک", "بیرون", "وسط",
                "کدخدای", "ملای", "سفید", "آب", "آبِ", "دور", "تمام"]);
            // «تو ده غریبه», «یک کوره ده», «اهل ده تا خرخره»: the village whatever follows
            if bare.starts_with("dehy") { Some(keep_ezafe(cur, "deh")) }
            else if is(b1, &["کوره", "اهل", "اهالی", "مدرسه\u{200c}ی", "خود"]) { keep("deh") }
            else if number { keep("dah") } else if village { keep("deh") } else { None }
        }
        // «در دهی معلم بودم»: a village, not «you give»
        "دهی" if bare.starts_with("dahi") && !is(b1, &["پاسخ", "سود", "شکل", "سازمان", "گزارش", "جواب", "وام"]) => Some(cur.replacen("dahi", "dehi", 1)),
        // «ده سالم را تمام کردم», «وقتی هفت سالم شد»: my years, not «healthy» («دو سالم و سه بیمار», «کدام یک سالم برمی‌گردد»)
        "سالم" if bare == "sAlem" && (is(b1, NUMBERS) && (b1 != "یک" || b2 == "و") || crate::consts::NF_TEENS.contains(&b1)) && !(n1 == "و" && is(n2, NUMBERS)) => Some("sAlam".into()),
        "تو" => {
            let place = starts(n1, &["خانه", "آشپزخانه", "صندوق‌خانه", "کارخانه", "اتاق", "اطاق", "حیاط", "کوچه", "خیابان", "لانه", "جیب", "بشقاب", "استکان", "کاسه", "دنیا", "جنگل", "باغ", "قفس",
                "کیسه", "سبد", "مدرسه", "کلاس", "رختخواب", "سوراخ", "حوض", "استخر", "تنور", "برف", "جلد", "بغل", "دهن", "دهان", "دست", "گوش", "صورت", "چشم", "دل", "تاقچه", "طویله", "صحرا", "شهر", "هوا"])
                && !is(n1, &["دست‌وپا", "شهری", "دلیر", "دنیایی"]) && !is(b1, &["به", "از", "با", "برای", "مال", "مثل", "و"]);
            let third = is(n1, &["دوید", "رفت", "آمد", "برد", "بیاید", "نیاید", "نیامد", "می‌آید", "می‌آمد", "می‌رود", "می‌رفت", "پرید", "رفتند", "آمدند", "رفتم"]);
            // «در را باز کرد و رفت تو»: in, at the end of the clause
            let inside = n1.is_empty() && is(b1, &["رفت", "رفتم", "رفتی", "رفتیم", "رفتند", "آمد", "آمدم", "آمدی", "آمدند", "آمدیم", "بیا", "بیایید", "بیاید", "بیایند", "برو", "بروید", "بروم", "برود", "برویم",
                "پرید", "پریدند", "دوید", "دویدند", "می\u{200c}آید", "می\u{200c}آیم", "می\u{200c}آیند", "می\u{200c}رود", "می\u{200c}روم", "می\u{200c}رفت", "می\u{200c}آمد", "برد", "آورد", "کشید", "انداخت", "خزید", "سرید",
                "اومد", "اومدم", "اومدن", "رفتن", "بیاد", "بیان", "بیام", "بره", "برم", "بریم", "برن", "میاد", "میام"]);
            // «سرگذشت تو را تو کتاب می‌نویسم»: in the book (the verb is not «you»)
            let in_book = n1 == "کتاب" && is(n2, &["می\u{200c}نویسم", "می\u{200c}نویسد", "می\u{200c}نویسند", "می\u{200c}نویسیم", "نوشتم", "نوشته", "نوشته\u{200c}اند", "خواندم", "خوانده\u{200c}ام", "دیدم"]);
            if place || third || inside || in_book { set("tu") }
            else if is(n1, &["را", "قصه", "جانور", "کارت"]) && !is(b1, &["این", "آن"]) { set("to") }
            else { None }
        }
        // «شهر مرد اذان‌گو», «پدر، مرد،», «آن مرد»: the man, not «died»
        "مرد" if bare == "mord" => {
            let called = at(-1) == "باشد" || i > 0 && words[i - 1].ends_with(':') && words[i].ends_with(['،', ',']);
            if n1 == "سیاسی" || starts(n1, &["اذان", "گنده"]) { Some("marde1".into()) }
            else if b1.is_empty() && !n1.is_empty() && !is(n1, &["و", "تا", "که", "اما", "ولی"]) || n1 == "تا" && !n2.is_empty() || b1 == "باشد" || called
                || b1 == "و" && b2 == "خودش" && n1 == "و" || is(b1, &["آن", "این", "اون", "همان", "همین", "هر", "هیچ", "یک"]) { Some("mard".into()) }
            else { None }
        }
        "گل" if bare.starts_with("gel") => {
            let mud = |w: &str| is(w, &["آب", "لای", "لجن", "خاک", "رس", "پا", "کاهگل", "کفش", "پای"]);
            if mud(b1) || mud(b2) || mud(n1) || mud(n2) || (b1 == "توی" && n1 != "و") { None } else { set(&keep_ezafe(cur, "gol")) }
        }
        // flowers: «گل‌ها» (mud is rarely many), «گلی بچیند», «رنگ … و گلی»; «کاه‌گلی» stays mud
        "گلی" if bare == "geli" && (starts(n1, &["بچین", "چید", "بچید"]) || (1..=4).any(|k| at(-k).starts_with("رنگ"))) => Some("goli".into()),
        _ if key.replace('\u{200c}', "").starts_with("گلها") && bare.starts_with("gelhA") && !is(b1, &["کاه", "لای"]) => Some(cur.replacen("gel", "gol", 1)),
        // «خلق‌های ایران»: the peoples («خُلق» is a temper, and has no such plural)
        _ if (key.replace('\u{200c}', "").starts_with("خلقها") || key == "خلقی" && b1 == "ضد") && bare.starts_with("xolq") => Some(cur.replacen("xolq", "xalq", 1)),
        "دم" if bare == "dome" && starts(n1, &["دهان", "دهن", "تیغ", "استانبول", "در", "لانه", "سوراخ", "خانه", "پنجره", "دکان", "مغازه", "مدرسه", "غروب", "صبح", "ظهر", "دست", "آفتاب", "باغ", "قهوه"]) => set("dame1"),
        "بعد" if bare.starts_with("bo?d") => {
            let size = is(b1, NUMBERS) || starts(n1, &["زمان", "مکان", "سیاسی", "اجتماعی", "اقتصادی", "تاریخی", "فرهنگی", "مسافت", "جهانی"]);
            (!size).then(|| "ba?d".to_string())
        }
        // «خلق و خوی» the temper, «در خوی» the town
        "خوی" if (bare == "xoy" || bare == "xoye") && !is(b1, &["در", "به", "از", "شهر", "تا"]) => set(&keep_ezafe(cur, "xuy")),
        // «کتاب نام برده»: the one just named, «روزی خود» one day himself
        "نام" if n1 == "برده" && cur.ends_with('1') => set("nAm"),
        "روزی" if is(n1, &["خود", "خودش", "خودم"]) && cur.ends_with('1') => set("ruzi"),
        "سر" if (bare == "ser" || bare == "serr") && !is(n1, &["نگهدار", "مگو", "درون"]) && !is(b2, &["راز", "رمز"]) => Some("sar".into()),
        "نه" if bare == "nah" => Some("na".into()),
        "نه" if b1 == "دل" && n1 == "صد" => set("na"),
        "نه" if bare == "noh" && b1 == "و" && !is(b2, NUMBERS) && !is(n1, UNITS) && !is(n1, NUMBERS) => Some("na".into()),
        "رو" if bare == "ro" => {
            let face = is(n1, &["به", "کرد", "کردم", "کردند", "در", "ترش", "برگرداند", "برنمی‌گرداند", "برمی‌گرداند", "برمی‌گرداندند", "برگردانید", "می‌گرفت", "گرفت", "می‌کنند", "می‌خواهد"])
                || is(b1, &["پیاده", "پیش", "کاروان"]);
            if !face { None } else if is(b1, &["پیاده", "کاروان"]) { None } else { Some("ru".into()) }
        }
        "کن" if bare == "kan" => Some("kon".into()),
        "قوت" if bare.starts_with("qovvat") && is(n1, &["غالب", "لایموت"]) => Some(keep_ezafe(cur, "qut")),
        // «بی‌عرضه»: the knack, not the offering
        "عرضه" | "عرضه‌ی" | "عرضه‌اش" if bare.starts_with("?arz") && (b1 == "بی" || n1 == "دزدی" || b1 == "و" && b2 == "غیرت") => Some(cur.replacen("?arz", "?orz", 1)),
        // the month («اواخر مهر»), not the seal
        "مهر" if bare.starts_with("mohr") && (words[i].ends_with(':') && b1.is_empty() || is(b1, &["اواخر", "اوایل", "اواسط", "ماه", "اول", "آخر", "دوم", "دهم", "بیستم"])) => Some(cur.replacen("mohr", "mehr", 1)),
        "قسم" if bare == "qesm" && (n1 == "به" || starts(n1, &["خور", "می‌خور", "نخور", "بخور", "یاد"])) && !is(b1, NUMBERS) && !is(b1, &["چند", "این", "آن", "هر"]) => Some(keep_ezafe(cur, "qasam")),
        "گرم" if bare == "giram" => Some(if is(b1, NUMBERS) { "geram" } else { "garm" }.into()),
        // «دور گردن»: round it; «از دور»: far off, with no «e»
        "دور" if bare == "dure" && b1 == "از" && !is(n1, &["کمر", "گردن"]) => Some("dur".into()),
        "دور" if bare == "dure" && !n1.starts_with("دست") && (is(n1, &["من", "او", "خم", "گل", "سر", "خود", "آن‌ها", "آنها"])
            || starts(n1, &["کمر", "برکه", "زمین", "گردن", "میز", "گاری", "استخر", "قاب", "کلمه", "دنیا", "اتاق", "اطاق", "کوچه", "خاتون", "سفید", "خانه", "حیاط", "درخت", "آتش", "حوض"])) => Some("dore1".into()),
        "دور" if bare == "dur" && n1 == "و" && is(n2, &["بر", "برش", "برم", "برت", "برشان", "برمان"]) => Some("dor".into()),
        "دورش" if bare == "duraS" && !is(b1, &["راه", "سفر"]) => Some("doraS".into()),
        "دورت" if bare == "durat" && !is(b1, &["راه", "سفر"]) => Some("dorat".into()),
        "دوری" if bare.starts_with("duri") && (starts(n1, &["پلو"]) || n1 == "طلا" || n1 == "پر" && n2 == "از") => Some(cur.replacen("duri", "dori", 1)),
        "برو" if bare == "berav" || (bare == "bero" && n1 != "یئریش") => Some("boro".into()),
        "دو" if bare == "du" => Some("do".into()),
        // «منو مسخره کرده» is «من را»; the list of dishes or choices has something that points at it
        "منو" => set(if is(b1, &["این", "آن", "یک", "هر", "در", "از", "روی", "توی", "با"]) || n1 == "را" { "menu" } else { "mano" }),
        "منوی" => set("menuye1"),
        "علم" if bare.starts_with("?alam") && !is(n1, &["یزید", "شنگه", "کرد", "کردن", "شد", "کند", "و"]) => set(&keep_ezafe(cur, "?elm")),
        // who, not when («تا کی» stays when)
        "کی" if bare == "key" && b1 != "تا" && (is(n1, &["را", "باور", "حوصله", "حوصله‌ی", "گفته", "گفت", "می‌تواند", "نوکر", "ببرد", "است"]) || starts(n1, &["هست"])
            || is(b1, &["هر", "دست"]) || b2 == "وقت" || b1 == "از" && n1 == "یاد" || b1 == "پس" && n1 == "کار") => Some("ki".into()),
        "کردی" if bare == "kordi" && !is(b1, &["زبان", "لباس", "شعر", "مردم", "رقص", "پنیر", "فارسی", "ترکی", "و"]) && !words.iter().any(|w| w.contains("اکراد") || w.contains("کردستان")) => Some("kardi".into()),
        "سیر" if bare.starts_with("seyr") => (starts(b1, &["شکم"]) || starts(b2, &["شکم"]) || starts(n2, &["شکم"]) || b1 == "را" && starts(n1, &["کن", "کرد", "می‌کن"])).then(|| "sir".to_string()),
        "جنگ" if bare.starts_with("jong") && !is(n1, &["ادبی", "شعر", "هنر"]) => Some(keep_ezafe(cur, "jang")),
        "سرم" if n1 != "فاش" && !(n1 == "را" && n2 == "به" && words.get(i + 3).is_some_and(|w| core(w) == "کسی" || core(w) == "هیچ")) && bare.starts_with("serom") && !is(n1, &["وصل", "تزریق"]) && !is(b1, &["یک", "زیر", "تزریق"]) => Some("saram".into()),
        "ول" if is(bare, &["vol", "val"]) => Some("vel".into()),
        "برده" if bare.starts_with("barde") && (is(b1, &["بویی", "بو", "نام", "پی", "کار"]) || is(n1, &["بود", "بودند", "بودم", "ام", "اند", "ای", "شد", "شده", "گذاشته", "باشد"])) => Some("borde".into()),
        "دوره" if bare == "dure" => Some(keep_ezafe(cur, "dore")),
        "جست" if bare == "jost" && (b1 == "جا" || b2 == "جا") => Some("jast".into()),
        // persons and bodies; «ton» only for goods («دو تن گندم») and the tuna fish
        "تن" if (bare == "ton" || bare == "tone") && !is(n1, &["گندم", "برنج", "زغال", "آهن", "نفت", "سیمان", "شکر", "قند", "کود", "فولاد", "پنبه", "کاغذ", "ماهی", "بار"]) && !is(b1, &["ماهی", "کنسرو"]) => Some(cur.replacen("ton", "tan", 1)),
        "جو" => {
            if is(b1, &["لب", "توی", "کنار", "سر", "آب"]) || n1 == "آب" { set("ju") } else if is(n1, &["زمین", "حاکم", "سیاسی"]) { set("javve1") }
            // «پرس و جو», «سود جو»: seeking; «یک جو نمک»: a grain
            else if b1 == "و" && b2 == "پرس" || is(b1, &["پرس", "ستیزه", "سود", "عیب", "انتقام", "بهانه"]) { set("ju") }
            else if is(b1, &["یک", "یه"]) && bare == "jave" { set("jow") } else { None }
        }
        "پهن" => {
            if is(b1, &["کود", "بوی", "سرگین"]) || (b1 == "و" && is(b2, &["کود"])) { set("pehen") }
            else if bare.starts_with("pehen") && b1 == "روشنایی" { set("pahn") } else { None }
        }
        "کره" => {
            let next_to = |w: &str| is(w, &["نان", "عسل", "گوشت", "مربا", "پنیر", "خامه", "شیر"]);
            if starts(n1, &["اسب", "خر", "الاغ", "مادیان"]) { keep("korre") }
            else if is(n1, &["زمین", "ماه", "خورشید", "مریخ", "خاکی"]) { set("koreye1") }
            else if next_to(b1) || next_to(n1) || (n1 == "و" && next_to(n2)) || (b1 == "و" && next_to(b2)) { keep("kare") }
            else if b1 == "دو" { keep("korre") } else { None }
        }
        "قدم" if is(n1, &["زنان", "زدن", "زد", "می‌زد", "می‌زدم", "می‌زدند", "زدم", "بزن", "بزند"]) => set("qadam"),
        "کله" if n1.starts_with("پاچه") => set("kalle"),
        "بره" if b1 == "آقا" || is(n1, &["و", "را", "گفت", "ترسان", "گوساله"]) || n1.starts_with("ترسان") || b1 == "رفیق" || (b1 == "سر" && n1 == "تشر") => keep("barre"),
        "برش" if is(b1, &["زود", "ترس", "فکر", "خیال", "شک"]) || n1 == "داره" || starts(n1, &["داشت", "دارد", "دارم", "داری", "دار", "می‌دار", "می‌داشت", "گرد", "می‌گرد", "نگرد", "برگرد", "برمی‌گرد"])
            || (b1 == "و" && is(b2, &["دور", "سر"])) => set("baraS"),
        "نفس" if bare == "nafse" && !is(b1, &["عزت", "اعتماد", "به", "هوای", "کف", "تهذیب"]) => Some("nafase1".into()),
        "نبرد" if is(b1, &["بو", "خوابش", "بین", "خوابم", "سود"]) => set("nabord"),
        "نبرد" if b1 == "خوابت" => set("nabarad"),
        "گرد" if bare.starts_with("gard") && is(n1, &["آورده", "آورد", "آمده", "آمد", "آمدند", "هم", "آوردن", "آمدن"]) => Some("gerd".into()),
        // dust and powder, and the «گرد» of turning about («دوره‌گرد», «خیابان‌گردی»)
        "گرد" if bare.starts_with("gerd") && (n1 == "و" && is(n2, &["غبار", "خاک"]) || is(n1, &["گرفته‌ی", "بیهوشی", "استخوان"]) || is(b1, &["عقب", "دوره", "خیابان"])) => Some(keep_ezafe(cur, "gard")),
        "گردی" if bare.starts_with("gerdi") && is(b1, &["دوره", "خیابان", "کوچه"]) => Some(cur.replacen("gerdi", "gardi", 1)),
        "ترک" if starts(n1, &["اسب"]) && n1 != "اسباب" => set("tarke1"),
        "ترک" if is(n1, &["برداشته", "برداشت", "برداشتن", "خورد", "خورده", "خورده‌بودند", "شده", "می‌خورد", "می‌خورند"]) => set("tarak"),
        "ترک" if is(n1, &["کرد", "نکرده", "کرده", "کردن", "کند", "کنم", "نکند", "می‌کنم", "می‌کند"]) => set("tark"),
        "خیر" if bare == "xayyer" && (n1.is_empty() && !starts(b1, &["مردی", "مرد", "آدم", "افراد"]) || b1 == "یا") => Some("xeyr".into()),
        "رحم" if bare.starts_with("rahem") && !is(b1, &["دهانه", "دهانه‌ی", "سرطان", "دیواره", "در"]) => Some(keep_ezafe(cur, "rahm")),
        "عمر" if bare.starts_with("?omar") && (is(n1, &["جاودانی", "دراز", "خود", "من", "طولانی"]) || is(b1, &["داشتن", "یک", "تمام"])) => Some(keep_ezafe(cur, "?omr")),
        "خرد" if bare.starts_with("xerad") && (starts(n1, &["می‌کن", "کن", "کرد", "شد", "می‌شو"]) || n1 == "و" && starts(n2, &["خمیر", "خاکشیر", "خاکستر", "خراب"])) => Some("xord".into()),
        "ملک" if n1 == "محمد" => set("malek"),
        "هل" => if n1 == "و" && n2 == "میخک" { set("hel") } else if starts(n1, &["داد", "بده", "می‌داد", "می‌ده", "ده"]) { set("hol") } else { None },
        "جنب" if n1.contains("خور") || n1 == "و" && n2 == "جوش" => set("jonb"),
        "نخورد" if b1 == "جنب" => set("naxord"),
        "سری" if bare.starts_with("ser") && !(b1 == "و" && b2 == "سر") && !is(b1, &["خیلی", "محرمانه"])
            && (is(n1, &["به", "بهش", "هم", "بیرون", "جوانمرگ", "گرم", "پرشور", "زد", "بزن", "بزند", "بزنم", "بزنی", "بزنید", "بزنند", "بزنیم"]) || is(b1, &["تو", "بالا", "آخر"]) || n1 == "که" && n2 == "درد") => set("sari"),
        "سرای" if bare.starts_with("serA") => Some(cur.replacen("ser", "sar", 1)),
        // «سر کوه», «سر آنها»: the head; a secret is asked for as «سر این کار را بگو»
        "سر" if (bare == "sere" || bare == "serre") && cur.ends_with('1') => {
            let secret = is(n1, &["خود", "خودم", "این", "آن", "اذانگو", "اذان‌گو"]) && (1..=4).any(|k| words.get(i + k).is_some_and(|w| core(w) == "را"));
            (!secret && !is(n1, &["درون", "مگو"]) && !is(b2, &["راز", "رمز"])).then(|| "sare1".to_string())
        }
        // «sor» is only slipping («سر خورد»); «سر بریدن», «آواز سر داد» are «sar»
        "سر" if bare == "sor" || bare == "sore" => {
            if n1.contains("خور") || b1.contains("خور") { None }
            else if !cur.ends_with('1') || b1 == "آخر" || n1 == "خم" && starts(n2, &["نمی", "کرد", "کن", "می‌کن"]) { Some("sar".into()) }
            else { Some("sare1".into()) }
        }
        // a secret, not the head
        "سرم" if n1 == "فاش" || n1 == "باخبر" || n1 == "را" && n2 == "به" && words.get(i + 3).is_some_and(|w| is(&core(w), &["کسی", "هیچ", "تو"])) => set("serram"),
        "دمش" if !is(n1, &["گرم", "صبح"]) => set("domaS"),
        // the tail («دمت گرم» is the breath)
        "دمم" if bare == "damam" && n1 != "گرم" => set("domam"),
        "دمت" if (bare == "damat" || bare == "demat") && n1 != "گرم" => set("domat"),
        "بکن" if bare == "bekkan" => Some(if b1 == "را" && starts(b2, &["لباس", "پیراهن", "پیرهن", "شلوار", "کفش", "پوست", "مو"]) { "bekan" } else { "bokon" }.into()),
        "شو" if bare == "Sav" => Some("So".into()),
        "مارش" if is(b1, &["شوهر", "زن"]) => set("mAraS"),
        "مشک" if is(n1, &["آب", "شراب", "دوغ"]) => set("maSke1"),
        "خرت" if n1 == "و" && n2.starts_with("پرت") => set("xert"),
        "پرت" | "پرت\u{200c}ها" | "پرت\u{200c}هایش" if b1 == "و" && b2 == "خرت" => Some(cur.replacen("part", "pert", 1)).filter(|p| p != cur),
        "نقل" if bare.starts_with("noql") && !is(n1, &["و", "نبات"]) && !is(b1, &["و", "مثل", "یک"]) => Some(keep_ezafe(cur, "naql")),
        "لت" if n1 == "و" && starts(n2, &["پار"]) => set("lat"),
        "ولت" if starts(n1, &["کن", "می‌کن", "نمی‌کن", "نکن", "کرد"]) => set("velet"),
        "کفرش" if is(n1, &["بالا", "درآمد", "درآمده", "را"]) => set("kofraS"),
        "قسمش" if starts(n1, &["داد", "بده", "می‌ده"]) || n1 == "را" && n2.starts_with("بشک") => set("qasamaS"),
        "انس" if b1 == "و" && b2 == "جن" => set("?ens"),
        "بخور" if bare == "buxur" && b1 != "کندر" => Some("boxor".into()),
        "سحر" if is(b1, &["به", "و"]) && n1 == "و" && is(n2, &["طلسم", "جادو", "افسون"]) || key == "سحر" && b1 == "و" && is(b2, &["طلسم", "جادو"]) => set("sehr"),
        "گرمی" if bare.starts_with("geram") => Some(keep_ezafe(cur, "garmi")),
        "چپ" if n1 == "چپ" || b1 == "چپ" => set("Cap"),
        "کارت" if is(b1, &["دنبال", "پی", "سر"]) && !is(n1, &["عروسی", "دعوت", "ملی", "بانکی"]) => set("kArat"),
        // «گلوله هم بهم زده», «بهم گفت»: to me; «بهم زدن»: together
        "یکصدا" => set("yeksedA"),
        "می‌کند" if b1 == "علف" || b1.starts_with("ناخن") => set("mikand"),
        "بهم" | "به\u{200c}هم" if b1 == "هم" || is(n1, &["گفت", "گفتند", "گفته", "بگو", "بگویید", "بگوید", "داد", "دادند", "داده", "بده", "بدهید", "می‌گوید", "می‌گویند", "می‌گفت", "می‌گفتند"]) => set("behem"),
        "بهم" => set("beham"),
        "راه" if n1 == "در" && is(n2, &["برده", "بردند", "برد", "ببرد", "نبر", "رفت", "رفته", "رفتند"]) => set("rAh"),
        "اره" => if n1 == "ماهی" { set("?arre") } else { keep("?arre") },
        "کفچه" if n1.starts_with("ماهی") => set("kafCe"),
        "مرغ" if n1 == "سقا" => set("morqe1"),
        "گرمی" if is(n1, &["سوزان", "آفتاب", "خورشید"]) => set("garmiye1"),
        "قران" if is(b1, NUMBERS) => keep("qerAn"),
        "گله" if bare == "gele" && (is(b1, &["پهلوی", "به", "سگ", "یک"]) && n1 != "و" || b1 == "بر" || n1.starts_with("می‌پلک")) => Some("galle".into()),
        "دومی" if !n1.is_empty() || !b1.is_empty() => keep("dovvomi"),
        "روش" if (b1 == "و" && is(b2, &["دست", "سر"])) || starts(n1, &["ریخت", "نریخت", "بریز", "پیچید", "نشست", "انداخت", "کشید", "گذاشت"]) => set("ruS"),
        "ابروی" => set("?abruye1"),
        "مشت" if bare.starts_with("maSt") => Some(keep_ezafe(cur, "moSt")),
        "دختر" | "پسر" | "پادشاه" | "دیو" | "مادر" | "پدر" | "خواهر" | "برادر" if cur.ends_with("e1") && is(n1, &["هم", "دید", "خواست", "گفت", "رفت", "آمد"]) => Some(no_ezafe(&key, cur)),
        // (no «e» is ever said before «را» or «یا»)
        _ if cur.ends_with('1') && (n1 == "را" || n1 == "یا") && !words[i].ends_with('\u{0650}') => Some(no_ezafe(&key, cur)),
        _ => kesh(&key, bare, b1, b2, n1).map(|p| keep_ezafe(cur, &p)).or_else(|| u_ezafe(&key, bare)),
    }
}

/// «بکشد»: keSidan (to pull, draw, smoke) or koStan (to kill). What is pulled, smoked or suffered stands right before it.
fn kesh(key: &str, bare: &str, b1: &str, b2: &str, n1: &str) -> Option<String> {
    let flat = key.replace('\u{200c}', "");
    let rest = ["نمی", "می", "ب", "ن", ""].iter().find_map(|p| flat.strip_prefix(p).and_then(|r| r.strip_prefix("کش")))?;
    if !matches!(rest, "م" | "ی" | "د" | "یم" | "ید" | "ند") {
        return None;
    }
    const PULLED: &[&str] = &["بیرون", "نفس", "نفسی", "راحتی", "زحمت", "دراز", "پر", "آب", "قد", "طول", "شمشیر", "نقشه", "نقشه‌ای", "سرک", "فریاد", "جیغ", "نعره", "زوزه", "خجالت", "تریاک",
        "سیگار", "دست", "خط", "درد", "لشکر", "قشون", "جدایی", "کنار", "انتظار", "عذاب", "رنج", "تیغ", "شکل", "عکس", "تصویر", "بالا", "پایین", "پیش", "آه", "آهی", "هوار", "داد", "سرمه", "منت",
        "بار", "چپق", "قلیان", "خنجر", "عربده", "گرسنگی", "سختی", "بو", "اجبار", "ناز", "نقاشی", "صف", "جارو", "خمیازه", "سوت", "کار", "رسوایی"];
    const KILLED: &[&str] = &["خودم", "خودت", "خودش", "همه‌تان", "همه‌شان", "همه‌مان"];
    // («عکس خود مرا بکشند»)
    if PULLED.contains(&b1) || (b1 == "مرا" && b2 == "خود") {
        return bare.contains("koS").then(|| bare.replace("koS", "keS"));
    }
    if b1 == "را" && KILLED.contains(&b2) && !matches!(n1, "کنار" | "بالا" | "روی" | "به" | "جلو" | "عقب" | "توی" | "بیرون" | "رو") {
        return bare.contains("keS").then(|| bare.replace("keS", "koS"));
    }
    None
}

/// «ریشوی», «آهوی»: a word in -u with its ezafe, which the model takes for an adjective in -vi
fn u_ezafe(key: &str, bare: &str) -> Option<String> {
    let stem = key.strip_suffix('ی').filter(|s| s.ends_with('و') && s.chars().count() >= 4)?;
    let p = crate::lexicon::lookup_phonemes(stem).filter(|p| p.ends_with('u'))?;
    if is_dictionary_word(key) || !(bare.ends_with("vi") || bare.ends_with("viye")) {
        return None;
    }
    Some(format!("{p}ye1"))
}

/// Whether `ph` can be a reading of `word` at all: in a sentence where the model dropped a word, the pairs may be shifted
/// «سگ‌ها» read "saqA", «خاک‌هایش» "xAxAyaS": the g or k of a word that ends in گ or ک, with the h of «ها», heard as one
/// sound (q, x). When a reading has more q or x than the word has letters for them, the last one before the «hA» is put back.
fn plural_g_k(words: &[String], pw: &mut [String]) -> bool {
    let mut changed = false;
    for (i, j) in align_words(words, pw) {
        let w = core(&words[i]).replace('\u{200c}', "");
        let Some(at) = w.find("گها").or_else(|| w.find("کها")) else { continue };
        let g = w[at..].starts_with('گ');
        let (one, two, letters) = if g { ("q", "gh", "قغ") } else { ("x", "kh", "خ") };
        let p = &pw[j];
        if p.contains(two) || p.matches(one).count() <= w.chars().filter(|c| letters.contains(*c)).count() {
            continue;
        }
        let Some(k) = p.rmatch_indices(&format!("{one}A")).map(|(k, _)| k).next() else { continue };
        pw[j] = format!("{}{two}{}", &p[..k], &p[k + 1..]);
        changed = true;
    }
    changed
}

fn related(word: &str, ph: &str, least: f64) -> bool {
    let want = skeleton(&crate::phon::pronounce_word(word));
    want.is_empty() || crate::difflib::ratio_str(&want, &skeleton(ph), true) >= least
}

/// Mends the reading of `text` (`words`: its Persian words) in the model's phonemes
pub fn mend(words: &[String], ph: String) -> String {
    // «به ده(.یادتان»: no space after the mark, and still two words
    let words: Vec<String> = words.iter().flat_map(|w| {
        let mut parts: Vec<String> = vec![String::new()];
        let mut mark = false;
        for c in w.chars() {
            let m = matches!(c, '.' | '،' | '؛' | ':' | '!' | '؟' | '(' | ')');
            if mark && !m && c.is_alphabetic() && parts.last().is_some_and(|p| p.chars().any(char::is_alphabetic)) {
                parts.push(String::new());
            }
            mark = m;
            parts.last_mut().unwrap().push(c);
        }
        parts
    }).collect();
    let words = &words[..];
    let mut pw: Vec<String> = ph.split_whitespace().map(|s| s.to_string()).collect();
    let mut changed = plural_g_k(words, &mut pw);
    let least = if pw.len() == words.len() { 0.6 } else { 0.8 };
    // «نه، من…» read "nah": no word sounds so
    if words.iter().any(|w| core(w) == "نه") {
        for p in pw.iter_mut().filter(|p| *p == "nah") {
            *p = "na".into();
            changed = true;
        }
    }
    for (i, j) in align_words(words, &pw) {
        let key = core(&words[i]).trim_end_matches('\u{0650}').to_string();
        // the writer's own vowel marks decide
        if words[i].chars().any(|c| ('\u{064b}'..='\u{0652}').contains(&c) && c != '\u{0650}') || key != "نه" && !related(&key, &pw[j], least) {
            continue;
        }
        if let Some(p) = joined(&key, &pw[j]).or_else(|| lookalikes::choose(words, i, &pw[j])).or_else(|| in_context(words, i, &pw[j])).or_else(|| listed(&key, &pw[j])).or_else(|| possessive(&key, &pw[j])).or_else(|| ending(&key, &pw[j])) {
            changed |= p != pw[j];
            pw[j] = p;
        }
    }
    let ph = if changed { pw.join(" ") } else { ph };
    // the prince of the tales, written as one word and read as two
    if !words.iter().any(|w| w.contains("ملک")) || !ph.contains("mohammad") {
        return ph;
    }
    ["melke1 mohammad", "melke mohammad", "maleke1 mohammad", "maleke mohammad", "melk mohammad", "melkmohammad"].iter().fold(ph, |p, x| p.replace(x, "malek mohammad"))
}


#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, ph: &str) -> String {
        mend(&text.split(' ').map(|s| s.to_string()).collect::<Vec<_>>(), ph.to_string())
    }

    #[test]
    fn a_word_keeps_its_last_two_consonants_before_tan_shan_man() {
        for (word, model, right) in [("رمزتان", "ramazetAn", "ramzetAn"), ("سنگ\u{200c}شان", "sangSAn", "sangeSAn"), ("درسمان", "darsamAn", "darsemAn"), ("عمرتان", "?omeretAn", "?omretAn"),
            ("عشق\u{200c}شان", "?eSqSAne1", "?eSqeSAne1"), ("کتابتان", "ketAbetAn", "ketAbetAn"), ("داستان", "dAstAn", "dAstAn"), ("درمان", "darmAn", "darmAn"), ("هرزمان", "harzamAn", "harzamAn")] {
            assert_eq!(read(word, model), right, "{word}");
        }
    }

    #[test]
    fn mano_in_a_story_and_menu_on_a_screen() {
        assert_eq!(read("مادرم منو زد", "mAdaram meno zad"), "mAdaram mano zad");
        assert_eq!(read("در منو بگردید", "dar meno begardid"), "dar menu begardid");
        assert_eq!(read("منوی تنظیمات", "manviye1 tanzimAt"), "menuye1 tanzimAt");
        assert_eq!(read("منبع معتبر", "manbaye?e1 mo?tabar"), "manba?e1 mo?tabar");
    }

    #[test]
    fn the_be_that_old_print_joins_to_a_word_is_said() {
        assert_eq!(read("خم بابرو نیاورد", "xam bAbaru nayAvard"), "xam be?abru nayAvard");
        assert_eq!(read("گفت باو", "goft bAv"), "goft be?u");
        assert_eq!(read("باینسوی رود", "bAynsuye1 rud"), "be?insuye1 rud");
        assert_eq!(read("بآنها گفت", "bAnhA goft"), "be?AnhA goft");
        assert_eq!(read("بخانه رفت", "baxAne raft"), "bexAne raft");
        assert_eq!(read("بآن سو", "bAne1 su"), "be?An su");
        assert_eq!(read("بنابودی فرهنگ", "banAbudiye1 farhang"), "benAbudiye1 farhang");
        // words that only look like it are left alone
        assert_eq!(read("باور کرد", "bAvar kard"), "bAvar kard");
        assert_eq!(read("بابا آمد", "bAbA ?Amad"), "bAbA ?Amad");
    }

    #[test]
    fn beside_is_not_the_shahs_name() {
        assert_eq!(read("نشست پهلوی پدرش", "neSast pahlaviye1 pedaraS"), "neSast pahluye1 pedaraS");
        assert_eq!(read("دختر پهلوی من", "doxtar pahlavi man"), "doxtar pahluye1 man");
        assert_eq!(read("رژیم پهلوی دوم", "re;ime1 pahlaviye1 dovvom"), "re;ime1 pahlaviye1 dovvom");
        assert_eq!(read("محمدرضا پهلوی گریخت", "mohammadrezA pahlavi gorixt"), "mohammadrezA pahlavi gorixt");
        assert_eq!(read("سقوط پهلوی نزدیک بود", "soqute1 pahlavi nazdik bud"), "soqute1 pahlavi nazdik bud");
        assert_eq!(read("زبان پهلوی را", "zabAne1 pahlavi rA"), "zabAne1 pahlavi rA");
    }

    #[test]
    fn two_readings_follow_the_neighbours() {
        assert_eq!(read("زحمت بکشد", "zahmat bekoSad"), "zahmat bekeSad");
        assert_eq!(read("او را بکشد", "?u rA bekoSad"), "?u rA bekoSad");
        assert_eq!(read("به ده هزار", "be deh hezAr"), "be dah hezAr");
        assert_eq!(read("به ده رفتم", "be dah raftam"), "be deh raftam");
        assert_eq!(read("یک قران", "yek qorAn"), "yek qerAn");
        assert_eq!(read("به ده رفتم", "be deh roftam"), "be deh raftam");
        assert_eq!(read("می‌روند به ده(.یادتان باشد", "miravand be dah yAdetAn bASad"), "miravand be deh yAdetAn bASad");
        assert_eq!(read("قدم زنان آمدم", "qadame1 zanAn ?Amadam"), "qadam zanAn ?Amadam");
        assert_eq!(read("قران را", "qorAn rA"), "qorAn rA");
        assert_eq!(read("پا در گل", "pA dar gel"), "pA dar gel");
        assert_eq!(read("یک گل سرخ", "yek gele1 sorx"), "yek gole1 sorx");
    }

    #[test]
    fn the_tales_of_azerbaijan() {
        assert_eq!(read("یک دل نه صد دل", "yek del noh sad del"), "yek del na sad del");
        assert_eq!(read("دود کارخانه‌هایشان زیاد", "dude1 kArxAnehAyeSan ziyAd"), "dude1 kArxAnehAyeSAn ziyAd");
        assert_eq!(read("با جامعه‌ی بشری", "bA jAme?e1 baSari"), "bA jAme?eye1 baSari");
        assert_eq!(read("چشم را نبیند", "CeSme1 rA nabinad"), "CeSm rA nabinad");
        assert_eq!(read("مجموعه را خواند", "majmu?e1 rA xAnd"), "majmu?e rA xAnd");
        assert_eq!(read("راه را رفت", "rAhe1 rA raft"), "rAh rA raft");
        assert_eq!(read("قوطی را باز", "qutiye1 rA bAz"), "quti rA bAz");
        assert_eq!(read("پهلوی هم نشستند", "pahluye1 ham neSastand"), "pahluye1 ham neSastand");
        assert_eq!(read("هل داد", "hel dAd"), "hol dAd");
        assert_eq!(read("ملک\u{200c}محمد گفت", "melke1 mohammad goft"), "malek mohammad goft");
        assert_eq!(read("او را برش می\u{200c}داری", "?u rA boreS midAri"), "?u rA baraS midAri");
        assert_eq!(read("افتاد و مرد", "?oftAd ?o mord"), "?oftAd ?o mord");
        assert_eq!(read("مردان ایران", "mardAne1 ?irAn"), "mardAne1 ?irAn");
    }

    #[test]
    fn the_words_of_olduz_on_the_blackboard() {
        assert_eq!(read("امسال ده سالم را تمام کردم", "?emsAl dah sAlem rA tamAm kardam"), "?emsAl dah sAlam rA tamAm kardam");
        assert_eq!(read("وقتی هفده سالم شد", "vaqti hefdah sAlem Sod"), "vaqti hefdah sAlam Sod");
        assert_eq!(read("بچه‌ی سالم", "baCCeye1 sAlem"), "baCCeye1 sAlem");
        assert_eq!(read("کدام یک سالم برمی‌گردد", "kodAm yek sAlem barmigardad"), "kodAm yek sAlem barmigardad");
        assert_eq!(read("بیست و یک سالم بود", "bist ?o yek sAlem bud"), "bist ?o yek sAlam bud");
        assert_eq!(read("دو سالم و سه بیمار", "do sAlem va se bimAr"), "do sAlem va se bimAr");
        assert_eq!(read("و تو کتاب می‌نویسم", "va to ketAb minevisam"), "va tu ketAb minevisam");
        assert_eq!(read("تو کتاب داری", "to ketAb dAri"), "to ketAb dAri");
        assert_eq!(read("آدمهای بزرگ", "?Adamhaye1 bozorg"), "?AdamhAye1 bozorg");
        assert_eq!(read("آدمهای بزرگ", "?AdamhayAye1 bozorg"), "?AdamhAye1 bozorg");
    }

    #[test]
    fn the_books_read_again() {
        // the g and k of «سگ‌ها», «جنگها», «خاک‌هایش», not one sound with the h
        assert_eq!(read("سگها حتی جرئت نمی‌کنند", "saqA hattA jor?at nemikonand"), "saghA hattA jor?at nemikonand");
        assert_eq!(read("در تمام جنگها", "dar tamAme1 janqA"), "dar tamAme1 janghA");
        assert_eq!(read("بعضی خاک‌هایش خشک بود", "ba?zi xAxAyaS xoSk bud"), "ba?zi xAkhAyaS xoSk bud");
        // a real q stays
        assert_eq!(read("کلاغها رفتند", "kalAqhA raftand"), "kalAqhA raftand");
        assert_eq!(read("مگر نمی‌بینی سر برهنه‌ام", "magar nemibini serr berahneam"), "magar nemibini sar berahneam");
        assert_eq!(read("در کتاب نام برده چنین", "dar ketAb nAme1 borde Conin"), "dar ketAb nAm borde Conin");
        assert_eq!(read("پادشاه خلق و خوی حیوانی", "pAdeSAh xalq ?o xoye1 heyvAni"), "pAdeSAh xolq ?o xuye1 heyvAni");
        assert_eq!(read("مسأله‌ی نان در خوی بود", "mas?aleye1 nAn dar xoy bud"), "mas?aleye1 nAn dar xoy bud");
        assert_eq!(read("کجاوه ساز کنند", "kojAve sAz konand"), "kajAve sAz konand");
    }

    #[test]
    fn the_look_alikes_of_the_books() {
        let same = |t: &str, ph: &str| assert_eq!(read(t, ph), ph, "{t}");
        let to = |t: &str, ph: &str, want: &str| assert_eq!(read(t, ph), want, "{t}");
        // the village
        to("تو ده غریبه", "tu dehye1 qaribe", "tu dehe1 qaribe");
        to("یک کوره ده بود", "yek kure dah bud", "yek kure deh bud");
        to("اهل ده تا خرخره", "?ahle1 dah tA xerxere", "?ahle1 deh tA xerxere");
        to("در دهی معلم بودم", "dar dahi mo?allem budam", "dar dehi mo?allem budam");
        same("پاسخ دهی آسان", "pAsox dahi ?AsAn");
        // the man
        to("گفت: باشد، مرد. ناهار", "goft bASad mord nAhAr", "goft bASad mard nAhAr");
        to("به پدر گفت: مرد، دیگر", "be pedar goft mord digar", "be pedar goft mard digar");
        to("شهر مرد اذان‌گو", "Sahr mord ?azAngu", "Sahr marde1 ?azAngu");
        same("پادشاه مرد. مدت‌ها", "pAdeSAh mord moddathA");
        // the tail, the edge
        to("دمم را نگاه کنید", "damam rA negAh konid", "domam rA negAh konid");
        to("دمت کنده شود", "damat kande Savad", "domat kande Savad");
        same("دمت گرم", "damet garm");
        to("دم دهانه‌ی غار", "dome1 dahAneye1 qAr", "dame1 dahAneye1 qAr");
        // round it, or far off
        to("دستش را دور گردنش", "dastaS rA dure1 gardanaS", "dastaS rA dore1 gardanaS");
        to("از دور سوسویی دیده", "?az dure1 susuyi dide", "?az dur susuyi dide");
        same("ستارگان دور دست", "setAregAn dure1 dast");
        to("دورش را گرفتند", "duraS rA gereftand", "doraS rA gereftand");
        to("یک دوری پلو آورده", "yek duri polow ?Avarde", "yek dori polow ?Avarde");
        same("از راه دوری آمده", "?az rAhe1 duri ?Amade");
        // head, slip, secret, visit
        to("سر کوه که رسید", "sere1 kuh ke rasid", "sare1 kuh ke rasid");
        to("پسرت را سر خواهم برید", "pesarat rA sor xAham borid", "pesarat rA sar xAham borid");
        same("لای کتاب سر خورد", "lAye1 ketAb sor xord");
        to("آخر سر خسته شد", "?Axar sore1 xaste Sod", "?Axar sar xaste Sod");
        same("سر این کار را بگو", "serre1 ?in kAr rA begu");
        to("تو سری خور", "tu serri xor", "tu sari xor");
        same("سر و سری داشته", "sar ?o seri dASte");
        to("دانش سرای تبریز", "dAneS serAye1 tabriz", "dAneS sarAye1 tabriz");
        // persons, not tons
        to("هزاران تن آموزگار", "hezArAn ton ?AmuzgAr", "hezArAn tan ?AmuzgAr");
        same("دو تن گندم", "do ton gandom");
        // who, not when
        to("داد زدن که: کی نوکر می‌خواهد", "dAd zadan ke key nowkar mixAhad", "dAd zadan ke ki nowkar mixAhad");
        to("هر کی دم", "har key dam", "har ki dam");
        same("تا کی باید", "tA key bAyad");
        same("پس کی می‌آیی", "pas key mi?Ayi");
        // the rest
        to("قوت غالب شاگردان", "qovvate1 qAleb SAgerdAn", "qute1 qAleb SAgerdAn");
        to("زن بی عرضه", "zan bi ?arzeye1", "zan bi ?orzeye1");
        to("اواخر مهر: پراکندن", "?avAxere1 mohr parAkandan", "?avAxere1 mehr parAkandan");
        same("امضاء و مهر", "?emzA ?o mohr");
        to("قسم به این سر", "qesm be ?in sar", "qasam be ?in sar");
        same("دو قسم است", "do qesm ?ast");
        to("سرش گرم کار بود", "saraS giram kAr bud", "saraS garm kAr bud");
        to("شصت گرم خون", "Sast giram xun", "Sast geram xun");
        to("کمی گرد بیهوشی", "kami gerde1 bihuSi", "kami garde1 bihuSi");
        same("مگس گرد شیرینی", "magas gerde1 Sirini");
        to("خواست گلی بچیند", "xAst geli beCinad", "xAst goli beCinad");
        same("خانه‌ها گلی بود", "xAnehA geli bud");
        to("از همان گل‌هایی که", "?az hamAn gelhAyi ke", "?az hamAn golhAyi ke");
        to("خلقهای ایران", "xolqhAye1 ?irAn", "xalqhAye1 ?irAn");
        to("سود جو و جبون", "sud jow ?o jabun", "sud ju ?o jabun");
        to("از همان چاپ یا چاپ دیگر", "?az hamAn CApe1 yA CApe1 digar", "?az hamAn CAp yA CApe1 digar");
        to("دور و بر گله می‌پلکم", "dor ?o bar gele mipolakam", "dor ?o bar galle mipelekam");
    }

    #[test]
    fn listed_words_keep_their_endings() {
        assert_eq!(read("گنجشک‌ها رفتند", "ganjeSkhA raftand"), "gonjeSkhA raftand");
        assert_eq!(read("هلوی رسیده", "heloye1 reside"), "holuye1 reside");
        assert_eq!(read("قطع درخت", "qate?e1 deraxt"), "qat?e1 deraxt");
        assert_eq!(read("دلالت دارد", "delAlat dArad"), "delAlat dArad");
        assert_eq!(read("تُف", "tof"), "tof");
        assert_eq!(read("من رفته‌ام", "man rafteam"), "man rafteam");
        assert_eq!(read("من رفته‌ام", "man rofteam"), "man rafteam");
        assert_eq!(read("من نشسته‌ام", "man neSasteam"), "man neSasteam");
        assert_eq!(read("همه یکصدا گفتند", "hame yeksedan goftand"), "hame yeksedA goftand");
        assert_eq!(read("یک گلوله هم بهم زده", "yek golule ham beham zade"), "yek golule ham behem zade");
        assert_eq!(read("دو گروه بهم زدند", "do goruh beham zadand"), "do goruh beham zadand");
        assert_eq!(read("چپ چپ نگاهش کرد", "Cape1 Cape1 negAhaS kard"), "Cap Cap negAhaS kard");
        assert_eq!(read("مرا بکشد", "marA bekoSad"), "marA bekoSad");
        assert_eq!(read("خصوصی اش", "xsusiaSe1"), "xsusiaSe1");
        assert_eq!(read("نشسته اند و", "neSasteand va"), "neSasteand va");
    }
}

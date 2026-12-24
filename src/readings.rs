//! Persian words the speech model reads wrong, found by reading all of Samad Behrangi's books aloud against the dictionary.
//! `STEMS` have one right reading and are mended with any ending («گنجشک‌ها»); `in_context` picks between two real readings
//! by the words around («پهلوی پدرش» pahluye, «رژیم پهلوی» pahlavi).
//! Words from the lists and the user's own corrections never come here: they are put in before this step.

use crate::lexicon::{align_words, core, is_dictionary_word, skeleton};

pub(crate) mod ezafe;
pub(crate) mod lookalikes;

/// Words with one reading. In the phoneme code of the model: S ش, C چ, ; ژ, A آ, ? ع/ء.
const STEMS: &[(&str, &str)] = &[
    ("نحوست", "nohusat"), ("صومعه", "some?e"),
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
    ("ندای", "nedAye"), ("زنت", "zanat"), ("دوستت", "dustat"), ("اسبت", "?asbat"), ("اسبش", "?asbaS"), ("مچش", "moCaS"),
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
    ("سینما", "sinemA"), ("شوروی", "Soravi"), ("اکبیری", "?ekbiri"), ("بخوری", "bexori"), ("می\u{200c}مرد", "mimord"), ("بگذر", "begzar"),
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
    // found reading 12,800 paragraphs of 886 books against two dictionaries (24 December 2026)
    ("مورد", "mored"), ("میان", "miyAn"), ("البته", "?albatte"), ("تغییر", "taqyir"), ("تغییرات", "taqyirAt"), ("نیاز", "niyAz"), ("خیلی", "xeyli"), ("معنا", "ma?nA"), ("معنای", "ma?nAye1"),
    ("خانواده", "xAnevAde"), ("خانوادگی", "xAnevAdegi"), ("تقاضا", "taqAzA"), ("تقاضای", "taqAzAye1"), ("متقاضی", "motaqAzi"), ("متقاضیان", "motaqAziyAn"), ("تدارک", "tadArok"), ("تدارکات", "tadArokAt"),
    ("برجسته", "barjaste"), ("تولیدات", "tolidAt"), ("خیانت", "xiyAnat"), ("حداکثر", "hadde?aksar"), ("خلال", "xelAl"), ("اقدام", "?eqdAm"), ("اقدامات", "?eqdAmAt"), ("متفاوت", "motafAvet"), ("روشی", "raveSi"),
    ("جلو", "jelo"), ("جلوی", "jeloye1"), ("وفور", "vofur"), ("اوج", "?oj"), ("کمابیش", "kamAbiS"), ("میت", "meyyet"), ("اسلوب", "?oslub"), ("اتکا", "?ettekA"), ("اتکاء", "?ettekA"), ("اتکای", "?ettekAye1"),
    ("الغا", "?elqA"), ("الغاء", "?elqA"), ("الغای", "?elqAye1"), ("شبه", "Sebh"), ("تحرکات", "taharrokAt"), ("رفقا", "rofaqA"), ("رفقای", "rofaqAye1"), ("اشغال", "?eSqAl"), ("اشغالگر", "?eSqAlgar"), ("انگل", "?angal"),
    ("دول", "doval"), ("مولد", "movalled"), ("مولده", "movallede"), ("فرو", "foru"), ("قوا", "qovA"), ("قوای", "qovAye1"), ("جانشین", "jAneSin"), ("نمود", "nemud"), ("نمودند", "nemudand"), ("نمودم", "nemudam"), ("می\u{200c}نمود", "minemud"), ("می\u{200c}نمودند", "minemudand"), ("نمونه", "nemune"),
    ("خلع", "xal?"), ("صاحبان", "sAhebAn"), ("کلیت", "kolliyat"), ("رهایی", "rahAyi"), ("رهائی", "rahAyi"), ("مواجه", "movAjeh"), ("رغم", "raqm"), ("فناوری", "fannAvari"), ("شایعه", "SAye?e"), ("شایعات", "SAye?At"),
    ("خلافت", "xelAfat"), ("مقیم", "moqim"), ("تاسف", "ta?assof"), ("تأسف", "ta?assof"), ("نشانه", "neSAne"), ("گرسنگی", "gorosnegi"), ("مهمترین", "mohemtarin"), ("بالاتر", "bAlAtar"), ("بالاترین", "bAlAtarin"),
    ("تایید", "ta?yid"), ("تأیید", "ta?yid"), ("اتفاقات", "?ettefAqAt"), ("تعهدات", "ta?ahhodAt"), ("طراح", "tarrAh"), ("زندانیان", "zendAniyAn"), ("جزییات", "joz?iyAt"), ("جزئیات", "joz?iyAt"), ("جزیی", "joz?i"), ("جزئی", "joz?i"),
    ("ناامید", "nA?omid"), ("مرمت", "maremmat"), ("تکریم", "takrim"), ("تمتع", "tamatto?"), ("یبوست", "yobusat"), ("ابداع", "?ebdA?"), ("تبلور", "tabalvor"), ("شأن", "Sa?n"), ("بیند", "binad"), ("ایست", "?ist"),
    ("مزد", "mozd"), ("مزدی", "mozdi"), ("مزدبگیر", "mozdbegir"), ("منشأ", "manSa?"), ("منشا", "manSa?"), ("منشاء", "manSa?"), ("بقا", "baqA"), ("بقاء", "baqA"), ("بقای", "baqAye1"), ("ابقا", "?ebqA"), ("ابقاء", "?ebqA"), ("خوانش", "xAneS"),
    ("شرکا", "SorakA"), ("شرکای", "SorakAye1"), ("فوران", "favarAn"), ("مبارزین", "mobArezin"), ("مصطلح", "mostalah"), ("مهلک", "mohlek"), ("نوسان", "navasAn"), ("نوسانات", "navasAnAt"), ("نیشکر", "neySekar"),
    ("ابلهانه", "?ablahAne"), ("ازا", "?ezA"), ("ازای", "?ezAye1"), ("اعلم", "?a?lam"), ("اقبال", "?eqbAl"), ("بالطبع", "bettab?"), ("بالنتیجه", "bennatije"), ("بایستد", "be?istad"), ("بایستند", "be?istand"), ("بایستم", "be?istam"),
    ("بنجل", "bonjol"), ("ثلث", "sols"), ("جزیه", "jezye"), ("حدت", "heddat"), ("دانشور", "dAneSvar"), ("درفش", "derafS"), ("دستورالعمل", "dasturol?amal"), ("دهشت", "dehSat"), ("دولتمرد", "dolatmard"), ("رایگان", "rAygAn"), ("ربح", "rebh"),
    ("زمام", "zemAm"), ("فجایع", "fajAye?"), ("قلت", "qellat"), ("قهرا", "qahran"), ("قیم", "qayyem"), ("لاینقطع", "lAyanqate?"), ("ماخذ", "ma?xaz"), ("مأخذ", "ma?xaz"), ("مبرا", "mobarrA"), ("معذالک", "ma?zAlek"), ("معذلک", "ma?zAlek"),
    ("مغازله", "moqAzele"), ("ملغی", "molqA"), ("موسم", "mosem"), ("مکر", "makr"), ("همگن", "hamgen"), ("هوو", "havu"), ("پربها", "porbahA"), ("چپاول", "CapAvol"), ("چپاولگر", "CapAvolgar"), ("ژرفا", ";arfA"), ("کبریا", "kebriyA"),
    ("گرماگرم", "garmAgarm"), ("متنوعی", "motenavve?i"), ("سی\u{200c}ام", "si?om"), ("سی\u{200c}امین", "si?omin"), ("نیاکان", "niyAkAn"), ("بی\u{200c}عرضه", "bi?orze"), ("دنجی", "denji"), ("سمجی", "semeji"), ("علوی", "?alavi"), ("کلیه\u{200c}اش", "kolyeaS"), ("کلیه\u{200c}ام", "kolyeam"), ("کلیه\u{200c}ات", "kolyeat"), ("کلیه\u{200c}ها", "kolyehA"), ("کلیه\u{200c}های", "kolyehAye1"), ("کلیه\u{200c}هایش", "kolyehAyaS"),
    ("درج", "darj"), ("سرب", "sorb"), ("زنا", "zenA"), ("زناکار", "zenAkAr"), ("عدل", "?adl"), ("قیر", "qir"), ("کبر", "kebr"), ("کعب", "ka?b"), ("هجو", "hajv"), ("هزل", "hazl"), ("فسق", "fesq"), ("زهد", "zohd"), ("یشم", "yaSm"),
    ("بلخ", "balx"), ("بافق", "bAfq"), ("ولز", "velz"), ("دگم", "dogm"), ("فاکت", "fAkt"), ("مدح", "madh"), ("لعب", "la?b"), ("جبن", "jobn"), ("هرس", "haras"), ("طبس", "tabas"), ("ترد", "tord"), ("ترب", "torob"), ("سوگ", "sug"),
    ("دوک", "duk"), ("غور", "qor"), ("کید", "keyd"), ("تنب", "tonb"), ("رنه", "rene"), ("ژنو", ";enev"), ("رزا", "rozA"), ("نکو", "neku"), ("عدو", "?adu"), ("هبه", "hebe"), ("قبه", "qobbe"), ("خطه", "xette"), ("امم", "?omam"),
    ("حوله", "hole"), ("گنه", "gonah"), ("مفر", "mafarr"), ("ممر", "mamarr"), ("مغرض", "moqrez"), ("مغرضانه", "moqrezAne"), ("شورت", "Sort"), ("صلب", "solb"), ("سلک", "selk"), ("هجا", "hejA"), ("سیده", "seyyede"),
    ("سودا", "sodA"), ("عمرو", "?amr"), ("نمرد", "namord"), ("نامبرده", "nAmborde"), ("بالعکس", "bel?aks"), ("لومومبا", "lumumbA"), ("کریستف", "keristof"), ("الهیات", "?elAhiyAt"), ("رویزیونیسم", "reviziyonism"),
    ("رویزیونیزم", "reviziyonizm"), ("رویزیونیست", "reviziyonist"), ("شگرف", "Segarf"), ("جبرئیل", "jebra?il"), ("جبرییل", "jebra?il"), ("کارمزد", "kArmozd"), ("مترادف", "motarAdef"), ("اوهام", "?ohAm"), ("اپیکور", "?epikur"),
    ("هرمزد", "hormozd"), ("دگردیسی", "degardisi"), ("الفتح", "?alfath"), ("جماع", "jemA?"), ("بربر", "barbar"), ("مرتد", "mortad"), ("پلنوم", "pelenom"), ("مغرب", "maqreb"), ("دگماتیسم", "dogmAtism"), ("دگماتیک", "dogmAtik"),
    ("دگماتیست", "dogmAtist"), ("لوتر", "luter"), ("قیود", "qoyud"), ("نظار", "nozzAr"), ("هرات", "herAt"), ("دترمینیسم", "determinism"), ("دترمینیستی", "deterministi"), ("بناپارت", "bonApArt"), ("بناپارتیسم", "bonApArtism"),
    ("بناپارتیست", "bonApArtist"), ("متمم", "motammem"), ("خودانگیخته", "xod?angixte"), ("خودانگیختگی", "xod?angixtegi"), ("دهلی", "dehli"), ("ارعاب", "?er?Ab"), ("الکساندر", "?aleksAnder"), ("موجد", "mujed"),
    ("فرانتس", "farAnts"), ("استکهلم", "?estokholm"), ("جیمز", "jeymz"), ("مفصل\u{200c}بندی", "mafsalbandi"), ("داود", "dAvud"), ("داوود", "dAvud"), ("رقت", "reqqat"), ("ادنا", "?adnA"), ("ادنی", "?adnA"),
    ("متبلور", "motabalver"), ("مناصب", "manAseb"), ("مناقب", "manAqeb"), ("آمر", "?Amer"), ("آمریت", "?Ameriyyat"), ("اسرا", "?osarA"), ("نزهت", "nozhat"), ("بصره", "basre"), ("آمستردام", "?AmesterdAm"), ("منکوب", "mankub"),
    ("ویلهلم", "vilhelm"), ("ریسمان", "rismAn"), ("می\u{200c}نگرد", "minegarad"), ("می\u{200c}نگرند", "minegarand"), ("ارتدکس", "?ortodoks"), ("ارتودکس", "?ortodoks"), ("ارتدوکس", "?ortodoks"), ("شورایعالی", "SorAye?Ali"),
    ("همگون", "hamgun"), ("ناهمگون", "nAhamgun"), ("بنفع", "benaf?"), ("برغم", "beraqm"), ("تغییرناپذیر", "taqyirnApazir"), ("اروتیک", "?erotik"), ("بزهکار", "bezehkAr"), ("بزهکاری", "bezehkAri"), ("بیرق", "beyraq"),
    ("حسنک", "hasanak"), ("نبوی", "nabavi"), ("روزولت", "ruzvelt"), ("سرخورده", "sarxorde"), ("سرخوردگی", "sarxordegi"), ("تدین", "tadayyon"), ("سرگرد", "sargord"), ("سویس", "su?is"), ("فراشد", "farASod"), ("اجنه", "?ajenne"),
    ("اندیشمند", "?andiSmand"), ("بزنگاه", "bezangAh"), ("قدیس", "qeddis"), ("بروشنی", "beroSani"), ("بولتن", "bultan"), ("علیزاده", "?alizAde"), ("کفران", "kofrAn"), ("بطریق", "betariq"), ("فدراتیو", "federAtiv"),
    ("رمانتیسم", "romAntism"), ("رمانتیک", "romAntik"), ("جهرم", "jahrom"), ("خواربار", "xArobAr"), ("راسا", "ra?san"), ("رأسا", "ra?san"), ("فرضا", "farzan"), ("اوتوریته", "?otorite"), ("حکمیت", "hakamiyyat"), ("لیون", "liyon"),
    ("هرمنوتیک", "hermenotik"), ("ولیکن", "valikan"), ("پابرهنه", "pAberehne"), ("سوما", "somA"), ("دوما", "dumA"), ("موجز", "mujez"), ("مولفه", "mo?allefe"), ("مؤلفه", "mo?allefe"), ("ادبار", "?edbAr"),
    ("جنید", "joneyd"), ("رئوس", "ro?us"), ("متناهی", "motenAhi"), ("بمبئی", "bamba?i"), ("محراب", "mehrAb"), ("ناحق", "nAhaqq"), ("پرنس", "perans"), ("طفیلی", "tofeyli"), ("قسطنطنیه", "qostantaniyye"),
    ("نجم\u{200c}آبادی", "najmAbAdi"), ("ایوانف", "?ivAnof"), ("حریت", "horriyyat"), ("خادم", "xAdem"), ("سکنی", "soknA"), ("غیابی", "qiyAbi"), ("قندهار", "qandehAr"), ("نجوا", "najvA"), ("نسل\u{200c}کشی", "naslkoSi"),
    ("نشات", "naS?at"), ("نشأت", "naS?at"), ("آلفرد", "?Alfred"), ("دودلی", "dodeli"), ("دوگل", "dogol"), ("مسخر", "mosaxxar"), ("ابژکتیف", "?ob;ektif"), ("السلطان", "?assoltAn"), ("بختک", "baxtak"), ("شوکت", "Sokat"),
    ("فریبرز", "fariborz"), ("مصباح", "mesbAh"), ("سبعانه", "sabo?Ane"), ("صیانت", "siyAnat"), ("عبدالناصر", "?abdonnAser"), ("محارب", "mohAreb"), ("مستأجر", "mosta?jer"), ("مستاجر", "mosta?jer"), ("معیت", "ma?iyyat"),
    ("مواجب", "mavAjeb"), ("مکشوف", "makSuf"), ("هاینه", "hAyne"), ("بالکل", "belkol"), ("تباین", "tabAyon"), ("هشام", "heSAm"), ("گزیدند", "gozidand"), ("تک\u{200c}حزبی", "takhezbi"), ("جبرا", "jabran"),
    ("عمواوغلی", "?amu?oqli"), ("مشیرالدوله", "moSiroddole"), ("مهملات", "mohmalAt"), ("هندوکش", "hendukoS"), ("پطرزبورگ", "peterzburg"), ("پترزبورگ", "peterzburg"), ("سن\u{200c}پترزبورگ", "sanpeterzburg"), ("تیرک", "tirak"),
    ("جزایی", "jazAyi"), ("جزائی", "jazA?i"), ("جوهره", "johare"), ("سترون", "setarvan"), ("فرات", "forAt"), ("لایزال", "lAyazAl"), ("مایع", "mAye?"), ("نخوت", "nexvat"), ("نمور", "namur"), ("هائیتی", "hA?iti"), ("کمیک", "komik"),
    ("کوثر", "kosar"), ("اراجیف", "?arAjif"), ("اغراض", "?aqrAz"), ("امجدیه", "?amjadiyye"), ("خوئی", "xu?i"), ("رباخواری", "rebAxAri"), ("عراده", "?arrAde"), ("عرفات", "?arafAt"), ("عسکری", "?askari"),
    ("فی\u{200c}نفسه", "finafse"), ("لینکلن", "linkoln"), ("منبعث", "monba?es"), ("نیامدند", "nayAmadand"), ("هروی", "heravi"), ("پستو", "pastu"), ("اسکوئی", "?osku?i"), ("برنز", "boronz"), ("خزرج", "xazraj"), ("روبنا", "rubanA"),
    ("روبنایی", "rubanAyi"), ("روبنائی", "rubanA?i"), ("سیامک", "siyAmak"), ("ظفرنمون", "zafarnemun"), ("عبدالمطلب", "?abdolmottaleb"), ("لایتغیر", "lAyataqayyar"), ("مشرب", "maSrab"), ("منور", "monavvar"), ("نیکولا", "nikolA"),
    ("پانویس", "pAnevis"), ("آمرزنده", "?Amorzande"), ("بی\u{200c}گمان", "bigomAn"), ("حقنه", "hoqne"), ("زیدیه", "zeydiyye"), ("سروری", "sarvari"), ("قداست", "qedAsat"), ("موقر", "movaqqar"), ("مونث", "mo?annas"),
    ("مؤنث", "mo?annas"), ("کمبریج", "kembrij"), ("ابوسفیان", "?abusofyAn"), ("اعانه", "?e?Ane"), ("اندرونی", "?andaruni"), ("ترکش", "tarkeS"), ("تفقه", "tafaqqoh"), ("تیررس", "tirras"), ("دهشتناک", "dehSatnAk"),
    ("ذکور", "zokur"), ("زانوان", "zAnovAn"), ("سرفراز", "sarfarAz"), ("ضدانسانی", "zedde?ensAni"), ("غیرمولد", "qeyremovalled"), ("مرزبان", "marzbAn"), ("موژیک", "mu;ik"), ("میگو", "meygu"), ("نیشابور", "neySAbur"),
    ("پرچمدار", "parCamdAr"), ("کروبی", "karrubi"), ("گدایی", "gedAyi"), ("گدائی", "gedA?i"), ("الساعه", "?assA?e"), ("باضافه", "be?ezAfe"), ("باصطلاح", "be?estelAh"), ("بلوا", "balvA"), ("دوراندیش", "dur?andiS"),
    ("دوراندیشی", "dur?andiSi"), ("دوراندیشانه", "dur?andiSAne"), ("رجحان", "rojhAn"), ("شریان", "SaryAn"), ("فارغ\u{200c}التحصیل", "fAreqottahsil"), ("فارغ\u{200c}التحصیلی", "fAreqottahsili"), ("مضرات", "mazarrAt"),
    ("مقاطعه", "moqAte?e"), ("ملتمسانه", "moltamesAne"), ("مهدویت", "mahdaviyyat"), ("مکنت", "meknat"), ("هیاهو", "hayAhu"), ("پرهیاهو", "porhayAhu"), ("کشتار", "koStAr"), ("کشتارگاه", "koStArgAh"), ("کویتی", "koveyti"),
    ("ولش", "veleS"), ("ولشون", "veleSun"), ("ولشان", "veleSAn"), ("اشتباها", "?eStebAhan"), ("اهداکننده", "?ehdAkonande"), ("اولتیماتوم", "?oltimAtom"), ("ایروان", "?iravAn"), ("بولشویک", "bolSevik"), ("تاتر", "te?Atr"), ("تاویل", "ta?vil"), ("تأویل", "ta?vil"), ("تبرزین", "tabarzin"),
    ("تحت\u{200c}الحمایه", "tahtolhemAye"), ("تحت\u{200c}الحمایگی", "tahtolhemAyegi"), ("جرم\u{200c}انگاری", "jorm?engAri"), ("جفرسون", "jeferson"), ("دودستگی", "dodastegi"), ("سپاسگزار", "sepAsgozAr"),
    ("سپاسگزاری", "sepAsgozAri"), ("شکاک", "SakkAk"), ("شکاکیت", "SakkAkiyyat"), ("فقاهت", "feqAhat"), ("قلهک", "qolhak"), ("لگدکوب", "lagadkub"), ("مابعدالطبیعی", "mAba?dottabi?i"), ("مابعدالطبیعه", "mAba?dottabi?e"),
    ("مایوس", "ma?yus"), ("مأیوس", "ma?yus"), ("مجعد", "moja??ad"), ("مستثنیات", "mostasnayAt"), ("مهمیز", "mehmiz"), ("می\u{200c}سراید", "misorAyad"), ("می\u{200c}شویند", "miSuyand"), ("همدان", "hamedAn"), ("همدانی", "hamedAni"),
    ("همسن", "hamsenn"), ("والرشتاین", "vAlerStAyn"), ("والسلام", "vassalAm"), ("چخوف", "Cexof"), ("گرجی", "gorji"), ("گرجستان", "gorjestAn"), ("یقه\u{200c}سفید", "yaqesefid"), ("اردلان", "?ardalAn"), ("اسامه", "?osAme"),
    ("امداد", "?emdAd"), ("امدادی", "?emdAdi"), ("بسهولت", "besohulat"), ("بیکباره", "beyekbAre"), ("تادیب", "ta?dib"), ("تأدیب", "ta?dib"), ("حنین", "honeyn"), ("رواقی", "ravAqi"), ("زرگری", "zargari"), ("سفاک", "saffAk"),
    ("غیراروپایی", "qeyre?orupAyi"), ("مباح", "mobAh"), ("متارکه", "motAreke"), ("مرعشی", "mar?aSi"), ("مسکین", "meskin"), ("مفتضح", "moftazah"), ("ممیزه", "momayyeze"), ("منافی", "monAfi"), ("ولگا", "volgA"),
    ("پرنسیب", "peransib"), ("پرنسیپ", "peransip"), ("کراهت", "kerAhat"), ("گزیر", "gozir"), ("اعلاحضرت", "?a?lAhazrat"), ("اعلیحضرت", "?a?lAhazrat"), ("شاهرگ", "SAhrag"), ("بشکافیم", "beSkAfim"), ("الازهر", "?al?azhar"),
    ("فسفر", "fosfor"), ("غصبی", "qasbi"), ("قربانعلی", "qorbAn?ali"), ("نگریخت", "nagorixt"), ("وانهاده", "vAnahAde"), ("نورسیده", "noreside"), ("اسفل", "?asfal"), ("قنادی", "qannAdi"), ("گلوگیر", "galugir"), ("اخوی", "?axavi"),
    ("سرزنده", "sarzende"), ("بوسیله", "bevasile"), ("ترامپ", "terAmp"), ("هویچ", "havij"), ("زینوویف", "zinoviyef"), ("کامنف", "kAmenef"), ("مارتینف", "mArtinof"), ("هایدگر", "hAydeger"), ("بقایا", "baqAyA"),
    ("استانبول", "?estAnbol"), ("بعمل", "be?amal"), ("معضلات", "mo?zalAt"), ("هیجدهم", "hejdahom"), ("مورخ", "movarrex"), ("مورخان", "movarrexAn"), ("مورخین", "movarrexin"), ("می\u{200c}شکند", "miSekanad"),
    ("می\u{200c}شکنند", "miSekanand"), ("بشکند", "beSkanad"), ("تفقد", "tafaqqod"),
    // …words from other languages and names
    ("انگلستان", "?engelestAn"), ("بورژوا", "bor;uvA"), ("بورژوازی", "bor;uvAzi"), ("بورژوایی", "bor;uvAyi"), ("بورژوائی", "bor;uvAyi"), ("خرده\u{200c}بورژوا", "xordebor;uvA"), ("خرده\u{200c}بورژوازی", "xordebor;uvAzi"),
    ("سوسیال", "sosiyAl"), ("سوسیالیسم", "sosiyAlism"), ("سوسیالیزم", "sosiyAlizm"), ("سوسیالیست", "sosiyAlist"), ("کمونیسم", "komunism"), ("کمونیزم", "komunizm"), ("کمونیست", "komunist"), ("کمینترن", "komintern"),
    // (Moin: پُ رُ لِ)
    ("پرولتاریا", "poroletAriyA"), ("پرولتاریای", "poroletAriyAye1"), ("پرولتاریایی", "poroletAriyAyi"), ("پرولتاریائی", "poroletAriyAyi"), ("پرولتر", "poroleter"), ("پرولتری", "poroleteri"), ("پرولتاری", "poroletAri"), ("غیرپرولتری", "qeyreporoleteri"),
    ("بلشویک", "bolSevik"), ("بلشویسم", "bolSevism"), ("بلشویزم", "bolSevizm"), ("منشویک", "menSevik"), ("منشویسم", "menSevism"), ("بوروکراسی", "burokrAsi"), ("بوروکرات", "burokrAt"), ("بوروکراتیک", "burokrAtik"), ("بوروکراتیسم", "burokrAtism"),
    ("مارکسیسم", "mArksism"), ("مارکسیزم", "mArksizm"), ("فاشیسم", "fASism"), ("فاشیزم", "fASizm"), ("انترناسیونال", "?enternAsiyonAl"), ("انقلابیون", "?enqelAbiyun"), ("شورا", "SorA"), ("شورای", "SorAye1"), ("اپورتونیسم", "?oportonism"), ("اپورتونیست", "?oportonist"),
    ("آنارشی", "?AnArSi"), ("آنارشیسم", "?AnArSism"), ("آنارشیست", "?AnArSist"), ("آنتاگونیسم", "?AntAgonism"), ("آنتاگونیستی", "?AntAgonisti"), ("فمینیسم", "feminism"), ("فمینیست", "feminist"), ("ابژه", "?ob;e"), ("ابژکتیو", "?ob;ektiv"), ("سوبژکتیو", "sub;ektiv"),
    ("مانیفست", "mAnifest"), ("مولوتف", "molotof"), ("سرواژ", "servA;"), ("سنتز", "santez"), ("کوپن", "kopon"), ("ژاندارم", ";AndArm"), ("ژاندارمری", ";AndArmeri"), ("وبسایت", "vebsAyt"), ("پارکینگ", "pArking"),
    ("هگل", "hegel"), ("هگلی", "hegeli"), ("انگلس", "?engels"), ("تروتسکی", "terotski"), ("تروتسکیسم", "terotskism"), ("تروتسکیست", "terotskist"), ("برنشتاین", "bernStAyn"), ("کائوتسکی", "kA?utski"), ("پرودون", "porudon"), ("پلخانف", "pelexAnof"), ("فوکو", "fuko"),
    ("جزنی", "jazani"), ("فردریش", "feredriS"), ("فردریک", "feredrik"), ("ایاز", "?ayAz"), ("امیه", "?omayye"), ("آرش", "?AraS"), ("رجایی", "rajAyi"), ("رجائی", "rajAyi"),
    ("فرانسه", "farAnse"), ("فرانسوی", "farAnsavi"), ("فرانس", "farAns"), ("امریکا", "?amrikA"), ("امریکایی", "?amrikAyi"), ("امریکائی", "?amrikAyi"), ("آمریکا", "?AmrikA"), ("آمریکایی", "?AmrikAyi"), ("آمریکائی", "?AmrikAyi"), ("نیویورک", "niyuyork"),
    ("آذربایجان", "?AzarbAyjAn"), ("آذربایجانی", "?AzarbAyjAni"), ("خرمشهر", "xorramSahr"), ("هرمزگان", "hormozgAn"), ("کهگیلویه", "kohgiluye"), ("انزلی", "?anzali"), ("ورشو", "varSo"), ("ورسای", "versAy"), ("اتریش", "?otriS"), ("اطریش", "?otriS"),
    ("اورشلیم", "?urSalim"), ("اوکراین", "?okrAyn"), ("اوین", "?evin"), ("قبرس", "qebres"), ("استرالیا", "?ostorAliyA"),
    // the spoken language
    ("باهاش", "bAhAS"), ("باهام", "bAhAm"), ("باهات", "bAhAt"), ("باهاشون", "bAhASun"), ("باهامون", "bAhAmun"), ("باهاتون", "bAhAtun"), ("میدون", "meydun"),
    ("می\u{200c}دونم", "midunam"), ("می\u{200c}دونی", "miduni"), ("می\u{200c}دونه", "midune"), ("می\u{200c}دونیم", "midunim"), ("می\u{200c}دونید", "midunid"), ("می\u{200c}دونین", "midunin"), ("می\u{200c}دونن", "midunan"),
    ("نمی\u{200c}دونم", "nemidunam"), ("نمی\u{200c}دونی", "nemiduni"), ("نمی\u{200c}دونه", "nemidune"), ("نمی\u{200c}دونیم", "nemidunim"), ("نمی\u{200c}دونید", "nemidunid"), ("نمی\u{200c}دونین", "nemidunin"), ("نمی\u{200c}دونن", "nemidunan"),
    ("خونه", "xune"), ("دکون", "dokkun"), ("دکان", "dokkAn"), ("خونواده", "xunevAde"), ("آسمون", "?Asemun"), ("آسمونا", "?AsemunA"), ("بتونه", "betune"), ("بتونم", "betunam"), ("بتونی", "betuni"), ("بتونیم", "betunim"), ("بتونید", "betunid"), ("بتونین", "betunin"), ("بتونن", "betunan"), ("نتونه", "natune"), ("نتونم", "natunam"), ("نتونی", "natuni"), ("نتونن", "natunan"), ("بخونه", "bexune"), ("بخونم", "bexunam"), ("بخونی", "bexuni"), ("بخونیم", "bexunim"), ("بخونید", "bexunid"), ("بخونن", "bexunan"), ("بخون", "bexun"), ("می\u{200c}ره", "mire"), ("نمی\u{200c}ره", "nemire"), ("وایسا", "vAysA"), ("منشویزم", "menSevizm"),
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
    // «پوشیده» read "puSida": the «ه» of what is done is -e
    if key.chars().count() > 4 && ["یده", "شته", "سته", "فته", "نده", "رده"].iter().any(|e| key.ends_with(e)) && let Some(p) = bare.strip_suffix('a') {
        return Some(format!("{p}e"));
    }
    // «می‌زندت» read "mizanadt"
    if key.ends_with("دت") && bare.ends_with("dt") {
        return Some(format!("{}at", &bare[..bare.len() - 1]));
    }
    // «ان» has an alef: «کارخانه‌هایشان» kArxAnehAyeSAn, never ‑San
    if key.chars().count() > 4 && key.ends_with("ان") {
        for (wrong, tail) in [("an", ""), ("ane", "e")] {
            if let Some(p) = bare.strip_suffix(wrong).filter(|_| tail.is_empty() || cur.ends_with('1')) {
                return Some(format!("{p}An{tail}{}", if cur.ends_with('1') { "1" } else { "" }));
            }
        }
    }
    // «سازمان‌دهی» (the giving), «می‌دهی», «بدهی» (you give): all «dehi», as the owner says it
    if key.ends_with("دهی") && (bare.ends_with("dahi") || bare.ends_with("dahiye")) {
        return Some(match cur.rfind("dahi") { Some(k) => format!("{}dehi{}", &cur[..k], &cur[k + 4..]), None => cur.to_string() });
    }
    // «جامعه‌ی» jAme?eye
    if key.ends_with("عه\u{200c}ی") && bare.ends_with("?e") {
        return Some(format!("{bare}ye1"));
    }
    plural_long_a(key, cur).or_else(|| ism(key, cur))
}

/// «نیروها» read "niruha": the «ها» of many is always long
fn plural_long_a(key: &str, cur: &str) -> Option<String> {
    const TAILS: &[(&str, &[&str])] = &[("ها", &[""]), ("های", &["ye", "y", ""]), ("هایی", &["yi", "?i"]), ("هایش", &["yaS"]), ("هایم", &["yam"]), ("هایت", &["yat"]),
        ("هایشان", &["yeSAn"]), ("هایمان", &["yemAn"]), ("هایتان", &["yetAn"]), ("هاش", &["S"]), ("هاشون", &["Sun"])];
    let tails = TAILS.iter().filter(|t| key.strip_suffix(t.0).is_some_and(|s| s.trim_end_matches('\u{200c}').chars().count() > 1)).max_by_key(|t| t.0.len())?.1;
    let bare = cur.trim_end_matches('1');
    let at = bare.rfind("ha").filter(|k| *k > 0 && tails.contains(&&bare[k + 2..]))?;
    let end = match &bare[at + 2..] { "" | "y" if key.ends_with('ی') => "ye", rest => rest };
    Some(format!("{}hA{end}{}", &bare[..at], if cur.ends_with('1') { "1" } else { "" }))
}

/// «مارکسیسم» read "mArksisam", «سوسیالیزم» "susiAlizam": no vowel stands before the m of ‑ism (the verbs «می‌نویسم» and
/// «می‌ریزم» do have one)
fn ism(key: &str, cur: &str) -> Option<String> {
    let s = key.ends_with("یسم");
    if !(s || key.ends_with("یزم")) || key.chars().count() < 6 || key.starts_with("می") || key.starts_with("نمی") || key.ends_with("نویسم") || key.starts_with("بر") {
        return None;
    }
    // «لیبرالیزم», «تروریزم»; not «بپرهیزم», «برانگیزم», «عزیزم»
    if !s && !key.trim_end_matches("یزم").ends_with(['ل', 'ن', 'س', 'ش', 'ئ', 'ت', 'ث', 'و']) && !key.ends_with("وریزم") {
        return None;
    }
    let (bare, e) = match cur.strip_suffix("e1") { Some(b) => (b, "e1"), None => (cur, "") };
    let b = ["am", "em", "om"].iter().find_map(|v| bare.strip_suffix(v)).filter(|b| b.ends_with(if s { "is" } else { "iz" }))?;
    Some(format!("{b}m{e}"))
}

/// Nouns made from a verb with ‑eS that the word list does not have («خیزش» a rising, not «its rise»)
const DEEDS: &[&str] = &["کوشش", "خیزش", "جوشش", "جهش", "پرش", "پویش", "رویش", "گویش", "خزش", "غلتش", "چینش", "زایش", "پایش", "رانش", "کنش", "خوانش", "گزینش", "سنجش", "انگیزش", "آویزش", "آمیزش", "تابش", "تپش",
    "دهش", "رهش", "زهش", "مکش", "لغزش", "لرزش", "نازش", "سایش", "شورش", "سوزش", "بخشش", "پاشش", "ریزش", "رمش", "گردش", "گریزش", "ورزش", "نرمش", "چرخش", "پیچش", "برش", "یورش", "خورش", "کنکاش"];

/// «رمزتان», «عمرشان»: before these endings the model puts a vowel between the word's own last two consonants (ramazetAn,
/// ?omereSAn). The word as the dictionary has it, and the ending; a word with a second reading («کرم») is left to the sentence
fn possessive(key: &str, cur: &str) -> Option<String> {
    // «حالش» read "hAleS": his is said ‑aS
    if let (Some(stem), Some(b)) = (key.strip_suffix('ش'), cur.trim_end_matches('1').strip_suffix("eS")) {
        let own = DEEDS.contains(&key) || is_dictionary_word(key) || stem.chars().count() < 2;
        return (!own && crate::lexicon::lookup_phonemes(stem).is_some_and(|p| same(b, &p))).then(|| format!("{b}aS{}", if cur.ends_with('1') { "e1" } else { "" }).replace("e1e1", "e1"));
    }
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
    type Map = std::collections::HashMap<String, (&'static str, &'static str)>;
    static MAP: std::sync::OnceLock<Map> = std::sync::OnceLock::new();
    let map = MAP.get_or_init(|| STEMS.iter().map(|(w, p)| (w.replace('\u{200c}', ""), (*w, *p))).collect());
    let whole = key;
    let key = key.replace('\u{200c}', "");
    // «می‌گویم» is not «میگو» with an ending
    let verb = |w: &str| w.starts_with("می\u{200c}") || w.starts_with("نمی\u{200c}");
    let find = |k: &str| map.get(k).filter(|(w, _)| !verb(whole) || verb(w));
    if let Some((_, p)) = find(&key) {
        // «نشسته اند» read as one word: neSasteand holds both
        let holds_more = { let (c, w) = (sounds(cur), sounds(p)); c.len() > w.len() && c.starts_with(&w) };
        return (!same(cur, p) && !holds_more).then(|| keep_ezafe(cur, p));
    }
    // «دلالت» is not «دلال» with an ending
    if is_dictionary_word(whole) {
        return None;
    }
    // «خونواده‌ش»: after ه the spoken ending is its consonant alone
    if let Some((stem, last)) = whole.rsplit_once('\u{200c}') {
        let last = match last { "ش" => "S", "م" => "m", "ت" => "t", _ => "" };
        if let Some((_, p)) = find(&stem.replace('\u{200c}', "")).filter(|(w, p)| !last.is_empty() && w.ends_with('ه') && p.ends_with('e')) {
            return (!same(cur, &format!("{p}{last}"))).then(|| keep_ezafe(cur, &format!("{p}{last}")));
        }
    }
    for (end, after_consonant, after_e, after_u) in ENDINGS {
        let Some(stem) = key.strip_suffix(end) else { continue };
        // «رفته‌ام» is رفته and ام, not رفت and هام
        if end.starts_with('ه') && whole.contains("ه\u{200c}ا") {
            continue;
        }
        // (a form with its ezafe takes no ending, nor does an adverb: «اشتباهات» is not «اشتباها»)
        let Some((_, p)) = find(stem).filter(|(w, p)| !p.ends_with('1') && !(w.ends_with('ا') && p.ends_with("an"))) else { continue };
        let short = stem.chars().count() < 4;
        if short && !end.starts_with('ه') && !matches!(stem, "لب" | "بز" | "سگ" | "هلو") {
            return None;
        }
        let tail = if p.ends_with('e') && stem.ends_with('ه') { after_e } else if p.ends_with(['u', 'A']) { after_u } else { after_consonant };
        // («معنایی» takes its ی after the A)
        if tail.is_empty() || p.ends_with('A') && !end.starts_with(['ه', 'ی']) || p.ends_with('i') && !end.starts_with('ه') {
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
    "هفتاد", "هشتاد", "نود", "صد", "دویست", "سیصد", "چهارصد", "پانصد", "ششصد", "هفتصد", "هشتصد", "نهصد", "هزار", "میلیون", "میلیارد", "چند"];
const UNITS: &[&str] = &["تا", "نفر", "نفری", "سال", "ساله", "سالم", "سالش", "سالگی", "روز", "روزه", "روزی", "روزمان", "روزش", "دقیقه", "دقیقه‌ای", "ثانیه", "ساعت",
    "ماه", "ماهه", "هفته", "متر", "متری", "کیلومتر", "کیلومتری", "کیلو", "گرم", "سیر", "تومان", "تومن", "تومانی", "ریال", "ریالی", "شاهی", "قران", "بار", "برابر",
    "درصد", "قدم", "جلد", "صفحه", "شماره", "منبع", "نوع", "کتاب", "برگ", "فرسخ", "فرسنگ", "نامه", "دفعه", "اصل", "فرمان", "درجه"];
/// Words that show «پهلوی» is the shahs' name or the old language
const PAHLAVI_BEFORE: &[&str] = &["شاه", "رضاشاه", "رضا", "محمدرضا", "محمدرضاشاه", "اشرف", "فرح", "شمس", "رژیم", "حکومت", "دولت", "دوره", "دوره‌ی", "دورهٔ", "دوران", "عصر", "عهد",
    "زمان", "سلسله", "سلسله‌ی", "سلسلهٔ", "خاندان", "خانواده", "خانواده‌ی", "سلطنت", "دربار", "زبان", "خط", "متون", "متن", "ادبیات", "فارسی", "خیابان", "دانشگاه", "بنیاد", "بندر",
    "کلاه", "دیکتاتوری", "استبداد", "ارتش", "ایران", "سقوط", "سرنگونی", "کودتای", "سیاست", "سیاست‌های", "سرکوب", "خاندانِ",
    "نظام", "رژیمِ", "قدرت", "تاریخ", "آثار", "کتیبه‌ی", "کتیبه", "واژه", "واژه‌ی", "مخالفان", "طرفداران", "هواداران"];
const PAHLAVI_AFTER: &[&str] = &["اول", "دوم", "ها", "اشکانی", "ساسانی", "و", "را", "که", "است", "بود", "شد", "در", "از", "با", "به", "تا", "نیز", "سقوط", "باستان"];

/// Whether the «تو» before `after` («این …», «آن …», «فکر …») is the person: «تو این حرف را می‌زنی», «تو فکر می‌کنی», «به نظر تو این
/// بد نیست»; else it is the place («تو این خانه», «تو فکر بود»)
pub(crate) fn you(before: &str, after: &str) -> bool {
    let words: Vec<String> = after.split(['.', '!', '؟', '?', '؛', ':', '»', '\n']).next().unwrap_or("").split_whitespace().map(core).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let verb = |w: &&str| w.ends_with('ی') && ["می\u{200c}", "نمی\u{200c}"].iter().any(|p| w.starts_with(p))
        || matches!(*w, "نیستی" | "هستی" | "باشی" | "نباشی" | "داری" | "نداری" | "خواهی" | "بودی" | "نبودی" | "شدی" | "کردی" | "نکردی" | "گفتی" | "نگفتی" | "رفتی" | "آمدی" | "اومدی" | "زدی" | "دیدی" | "ندیدی" | "بکنی" | "بزنی" | "بگویی"
            | "بگی" | "بشی" | "بشوی" | "بروی" | "بری" | "بکشی" | "بدهی" | "بدی" | "بیاوری" | "بخواهی" | "بخوای" | "ببینی" | "بدانی" | "بدونی");
    let has = |from: usize| words.iter().skip(from).take(8).any(verb);
    match words[..] {
        ["فکر", next, ..] => matches!(next, "کن" | "نکن" | "بکن" | "کنی" | "نکنی" | "بکنی" | "کردی" | "نکردی") || next.starts_with("می\u{200c}کنی") || next.starts_with("نمی\u{200c}کنی") || next.ends_with("می\u{200c}کردی"),
        ["این" | "آن", next, ..] => {
            if before.trim_end().ends_with("به نظر") || before.trim_end().ends_with("بنظر") {
                return true;
            }
            match (2..6).find(|k| words.get(*k).is_some_and(|w| matches!(*w, "را" | "رو"))) {
                Some(ra) => has(ra + 1),
                None => matches!(next, "قدر" | "جور" | "جوری" | "طور" | "طوری" | "جا" | "همه" | "گونه") && has(2),
            }
        }
        _ => false,
    }
}

/// The word's reading among these neighbours, when the one the model chose is wrong
const PAIRS: &[(&str, &str)] = &[("نعل", "اسب"), ("نعل", "الاغ"), ("نعل", "قاطر"), ("نحوست", "سیزده"), ("طبق", "این"), ("طبق", "آن")];

/// «بیست و دومِ بهمن‌ماهِ ۱۳۵۷», «اکتبرِ ۱۹۱۷»: the day is joined to its month and the month to its year
/// (the sentence is cut at the month, and the «-e» gets lost there)
pub(crate) fn dates(ph: String) -> String {
    const MONTHS: &[&str] = &["farvardin", "?ordibeheSt", "xordAd", "tir", "mordAd", "Sahrivar", "mehr", "?AbAn", "?Azar", "dey", "bahman", "?esfand", ";Anviye", "fevriye", "mArs", "?Avril", "meh", ";u?an",
        ";u?iye", "?ut", "septAmbr", "?oktobr", "novAmbr", "desAmbr"];
    let month = |t: &str| MONTHS.contains(&t.strip_suffix("mAh").unwrap_or(t));
    let ordinal = |t: &str| t.len() > 4 && t.ends_with("om") && t.contains(['k', 'v', 'h', 'j', 'S', 'f', 'n', 'i']) || t == "?avval";
    let mut pw: Vec<String> = ph.split_whitespace().map(str::to_string).collect();
    let mut changed = false;
    for i in 1..pw.len() {
        let year = pw[i] == "hezAr" && pw.get(i + 1).is_some_and(|n| n == "?o") || pw[i] == "do" && pw.get(i + 1).is_some_and(|n| n == "hezAr") && pw.get(i + 2).is_some_and(|n| n == "?o");
        let (a, b) = pw.split_at_mut(i);
        let (last, this) = (&mut a[i - 1], b[0].trim_end_matches('1'));
        let this = this.strip_suffix("ye").filter(|m| month(m)).or_else(|| this.strip_suffix('e').filter(|m| month(m))).unwrap_or(this);
        if year && month(last) || month(this) && ordinal(last) {
            last.push_str(if last.ends_with('e') { "ye1" } else { "e1" });
            changed = true;
        }
    }
    if changed { pw.join(" ") } else { ph }
}

/// What is severe («انتقاد شدید», «تضعیف شدیدِ دولت»), not what someone became («خسته شدید», «تسلیم شدید»)
fn severe(w: &str) -> bool {
    const THINGS: &[&str] = &["انتقاد", "انتقادات", "انتقادهای", "مخالفت", "فعالیت", "توجه", "فشار", "باران", "سرمای", "گرمای", "ضربه\u{200c}ی", "ضربات", "درد", "سردرد", "تب", "کاهش", "افزایش", "رشد",
        "کمبود", "حمله\u{200c}ی", "حملات", "نفرت", "خشم", "علاقه\u{200c}ی", "میل", "تمایل", "احساس", "اعتراض", "اعتراضات", "بحران", "تضاد", "اختلاف", "اختلافات", "نیاز", "عشق", "ترس", "وحشت", "باد", "طوفان",
        "برف", "رقابت", "درگیری", "درگیری\u{200c}های", "خونریزی", "مبارزه", "مبارزه\u{200c}ی", "سرکوب", "استثمار", "واکنش", "تاثیر", "تأثیر", "لرزش", "سوزش", "ضعف", "فقر", "گرسنگی", "تشنگی", "خستگی", "ناراحتی",
        "بیماری", "دلتنگی", "تمرکز", "اشتیاق", "هیجان", "اضطراب", "افسردگی", "خسارت", "خسارات", "محدودیت", "نارضایتی", "دشمنی", "کینه\u{200c}ی", "حرکت", "مقاومت", "سانسور", "خفقان", "کنترل", "مجازات", "وابستگی"];
    let c: Vec<char> = w.chars().collect();
    THINGS.contains(&w) || c.len() == 5 && c[0] == 'ت' && c[3] == 'ی' && !matches!(w, "تسلیم" | "تعطیل" | "تبدیل" | "تقسیم" | "تبعید" | "تکمیل" | "تعقیب" | "ترغیب")
}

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
    // the words of the clause before it, the nearest first
    let earlier: Vec<String> = (1..=i.min(7)).take_while(|k| !stop(i - k)).map(|k| at(-(k as isize))).collect();
    let bare = cur.trim_end_matches('1');
    let is = |w: &str, list: &[&str]| list.contains(&w);
    // (also when the model said so itself: no later rule then thinks otherwise)
    let set = |p: &str| Some(p.to_string());
    let keep = |p: &str| Some(if same(cur, p) { cur.to_string() } else { keep_ezafe(cur, p) });
    let starts = |w: &str, list: &[&str]| list.iter().any(|x| w.starts_with(x));
    // «تضعیف شدید دولت»: severe, and the thing is joined to it
    if n1 == "شدید" && severe(&key) && !n2.is_empty() && !earlier.iter().any(|w| w == "شما") && !cur.ends_with('1') {
        return Some(format!("{cur}{}", if cur.ends_with(['A', 'e', 'i', 'o', 'u']) { "ye1" } else { "e1" }));
    }
    // «نعل اسب»: two nouns that the model leaves apart
    if PAIRS.contains(&(key.as_str(), n1)) && !cur.ends_with(['1', 'A', 'e', 'i', 'o', 'u']) {
        return Some(format!("{}e1", listed(&key, cur).unwrap_or_else(|| cur.to_string())));
    }
    match key.as_str() {
        "شدید" if bare == "Sodid" => (severe(b1) && !n1.is_empty() && !earlier.iter().any(|w| w == "شما")).then(|| "Sadid".into()),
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
            // «مزد در ده بیست و پنج ریال بود» (but «ده بیست نفر»: ten or twenty)
            else if b1 == "در" && is(n1, &["بیست", "سی", "چهل", "پنجاه", "شصت", "هفتاد", "هشتاد", "نود", "صد"]) && n2 == "و" { keep("deh") }
            else if number { keep("dah") } else if village { keep("deh") } else { None }
        }
        // «در دهی» (a village), «سازمان دهی» (the giving), «انجام دهی» (you give): all «dehi», as the owner says it
        "دهی" if bare.starts_with("dahi") => Some(cur.replacen("dahi", "dehi", 1)),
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
            let person = is(n1, &["این", "آن", "فکر"]) && you(&at(-1).replace("نظر", "به نظر"), &words[i + 1..].join(" "));
            if person { set("to") }
            else if place || third || inside || in_book { set("tu") }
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
        // «خلق‌های ایران», «ارتش خلقی»: the peoples («خُلق» is a temper, and has no such plural)
        _ if (key.replace('\u{200c}', "").starts_with("خلقها") || key == "خلقی" && !is(b1, &["کج", "بد", "خوش", "تند", "نیک", "صفات", "خصوصیات"])) && bare.starts_with("xolq") => Some(cur.replacen("xolq", "xalq", 1)),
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
        // «در رو بست», «چایی رو ریخت»: what the verb is done to
        "رو" if bare == "ru" && !b1.is_empty() && !is(b1, &["از", "به", "و", "پیاده", "تند", "کند", "پیش", "زیر", "دم", "با", "بی"])
            && (is(n1, &["ببند", "ببندید", "ببندی", "ببنده", "بریز", "بریزید", "نریز", "بخور", "نخور", "بزن", "نزن", "بده", "نده", "بدید", "بگیر", "نگیر", "بشکن", "ببین", "بگو", "نگو", "بخون", "بنویس", "بذار", "بگذار",
                "بنداز", "بپوش", "بشور", "بردار", "بیار", "ببر", "نبر", "بکش", "بفروش", "بپز", "بخر", "باز", "پر", "خالی", "پاک", "تمیز", "جمع", "پیدا", "ول", "روشن", "خاموش"])
                || starts(n1, &["ریخت", "بست", "برد", "آورد", "خورد", "شکست", "دید", "خوند", "خواند", "نوشت", "گذاشت", "انداخت", "پوشید", "شست", "برداشت", "کشت", "فروخت", "خرید", "پخت"])) => set("ro"),
        "کن" if bare == "kan" => Some("kon".into()),
        "قوت" if bare.starts_with("qovvat") && is(n1, &["غالب", "لایموت"]) => Some(keep_ezafe(cur, "qut")),
        // «بی‌عرضه»: the knack, not the offering
        "عرضه" | "عرضه‌ی" | "عرضه‌اش" if bare.starts_with("?arz") && (b1 == "بی" || n1 == "دزدی" || b1 == "و" && b2 == "غیرت") => Some(cur.replacen("?arz", "?orz", 1)),
        // the month («اواخر مهر»), not the seal
        "مهر" if bare.starts_with("mohr") && (words[i].ends_with(':') && b1.is_empty() || is(b1, &["اواخر", "اوایل", "اواسط", "ماه", "اول", "آخر", "دوم", "دهم", "بیستم"])) => Some(cur.replacen("mohr", "mehr", 1)),
        "قسم" if bare == "qesm" && (n1 == "به" || starts(n1, &["خور", "می‌خور", "نخور", "بخور", "یاد"])) && !is(b1, NUMBERS) && !is(b1, &["چند", "این", "آن", "هر"]) => Some(keep_ezafe(cur, "qasam")),
        "گرم" if bare == "garm" && (is(b1, NUMBERS) || b1.chars().all(char::is_numeric) && !b1.is_empty()) && !matches!(n1, "" | "است" | "بود" | "شد" | "و" | "تر" | "کرد") => Some("geram".into()),
        "گرم" if bare == "giram" => Some(if is(b1, NUMBERS) { "geram" } else { "garm" }.into()),
        // «دور گردن»: round it; «از دور»: far off, with no «e»
        "دور" if bare == "dure" && b1 == "از" && !is(n1, &["کمر", "گردن"]) => Some("dur".into()),
        "دور" if bare == "dure" && !n1.starts_with("دست") && (is(n1, &["من", "او", "خم", "گل", "سر", "خود", "آن‌ها", "آنها"])
            || starts(n1, &["کمر", "برکه", "زمین", "گردن", "میز", "گاری", "استخر", "قاب", "کلمه", "دنیا", "اتاق", "اطاق", "کوچه", "خاتون", "سفید", "خانه", "حیاط", "درخت", "آتش", "حوض"])) => Some("dore1".into()),
        "دور" if bare == "dur" && n1 == "و" && is(n2, &["بر", "برش", "برم", "برت", "برشان", "برمان"]) => Some("dor".into()),
        // «دورش را گرفتند», «دورش جمع شدند»: round him («از دورش»: from his far off)
        "دورش" if (bare == "duraS" || bare == "dureS" && (n1 == "را" || starts(n1, &["جمع", "حلقه", "گشت", "گرد", "چرخ"]))) && !is(b1, &["راه", "سفر", "از"]) => Some("doraS".into()),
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
        // «بروی زمین»: on it, in old print one word; «اگر بروی»: you go
        "بروی" => {
            let go = earlier.iter().take(4).any(|w| is(w, &["باید", "نباید", "شاید", "اگر", "اگه", "که", "تو", "تا", "کاش", "مبادا", "هرجا", "هرجاکه", "اینکه", "کجا", "آنجا", "اینجا", "برو", "به", "جای", "جایی", "بهتر", "وقتی", "هروقت", "هر"])
                    || w.ends_with('ی') && starts(w, &["می\u{200c}خواه", "نمی\u{200c}خواه", "می\u{200c}توان", "نمی\u{200c}توان", "بخواه", "بتوان", "نتوان", "خواهی", "نخواه", "داشت", "مجبور"]))
                || is(b1, &["راه", "فرو", "در", "پیاده", "بیرون", "بالا", "پایین"])
                || n1.is_empty() || is(n1, &["و", "که", "تا", "یا", "به", "از", "در", "با", "پیش", "دنبال", "بیرون", "سراغ", "بالا", "پایین", "خانه", "شهر", "مدرسه", "سفر"]);
            if go { set("beravi") } else { set("beruye1") }
        }
        // a little; «kammi» (of quantity) only as the other half of «کیفی»
        "کمی" if bare.starts_with("kamm") && !(n1 == "و" && starts(n2, &["کیف"]) || is(n1, &["کیفی"]) || b1 == "و" && starts(b2, &["کیف"]) || b1 == "کیفی"
            || is(b1, &["جنبه\u{200c}ی", "جنبه", "نظر", "لحاظ", "رشد", "تغییرات", "تغییر", "انباشت", "افزایش", "گسترش", "تراکم", "صرفا", "صرفاً", "روش", "روش\u{200c}های", "تحلیل", "ابعاد", "بعد"])) => Some("kami".into()),
        "اعلام" if bare != "?e?lAm" && !is(b1, &["فرهنگ", "آیات", "فهرست", "علمای", "مراجع", "فقهای"]) => Some(keep_ezafe(cur, "?e?lAm")),
        // the country; «به یمن همت او»: thanks to it
        "یمن" => {
            let luck = b1 == "به" && starts(n1, &["وجود", "تلاش", "کوشش", "همت", "برکت", "حضور", "قدوم", "لطف", "مبارزه", "مبارزات", "پیروزی", "انقلاب", "تجربه", "تجارب", "فداکاری", "سقوط", "این", "همین", "آن"]);
            if luck { set("yomne1") } else { keep("yaman") }
        }
        // «به طور کلی», «طوری که»: the way of it; «کوه طور» is Sinai
        "طور" | "طوری" if bare.starts_with("tur") && !is(b1, &["کوه", "وادی", "جبل"]) && !starts(n1, &["سین"]) => Some(cur.replacen("tur", "tor", 1)),
        "سند" if bare.starts_with("send") && !is(b1, &["رود", "رودخانه", "رودخانه\u{200c}ی", "استان", "ایالت", "دره", "دره\u{200c}ی"]) && b1 != "هند" && b2 != "هند" => Some(keep_ezafe(cur, "sanad")),
        // a page that begins in the middle of a sentence («…کرد به این ترتیب»)
        "کرد" if bare == "kord" && b1.is_empty() && is(n1, &["به", "این", "آن", "باید", "همان\u{200c}طور", "تا", "که", "در", "از", "با", "اما", "ولی", "چون", "زیرا", "برای", "بر"]) => Some("kard".into()),
        // of a story; «پایایی و روایی آزمون»: that it measures what it should
        "روایی" => if is(b2, &["پایایی"]) || is(n2, &["پایایی"]) || is(n1, &["آزمون", "پرسشنامه", "پرسش\u{200c}نامه"]) { set(&keep_ezafe(cur, "ravAyi")) } else { keep("revAyi") },
        // the quince
        // the quince («مربای به», «به را پوست کند»), not the preposition
        "به" if is(b1, &["مربای", "دانه\u{200c}ی", "دانهٔ", "لعاب"]) && !is(n1, &["درد", "دردنخور", "نظر", "دست", "راه", "جا", "دردبخور"]) || n1 == "را"
            || b1 == "و" && is(b2, &["سیب", "انار", "گلابی"]) && n1.is_empty() => set("beh"),
        // the thirtieth
        "ام" if b1 == "سی" => set("?om"),
        // «مشتی حسن»: he has been to Mashhad; «مشتی سنگ» is a fistful
        "مشتی" if is(n1, &["حسن", "حسین", "علی", "عباس", "غلام", "قنبر", "رجب", "رمضان", "ممد", "محمد", "اکبر", "اصغر", "جعفر", "تقی", "نقی", "رضا", "قربان", "مراد", "کریم", "رحیم", "اسماعیل", "ابراهیم", "یدالله", "احمد", "کاظم"]) => set("maSti"),
        // sown, not killed («هرچه کشته بودند درو کردند»)
        "کشته" if bare.starts_with("koSt") && words.iter().any(|w| is(&core(w), &["درو", "دروید", "درویدند", "می\u{200c}درویم", "می\u{200c}دروند", "بدروی", "خرمن"])) => Some(cur.replacen("koSt", "keSt", 1)),
        // the forefather, not «you do not come» («می‌ترسم نیای»)
        "نیای" if bare.starts_with("nayA") && !n1.is_empty() && !is(b1, &["که", "اگه", "اگر", "تا", "فردا", "دیگه", "دیگر", "تو", "چرا"]) => set("niyAye1"),
        "شان" if bare.starts_with("Sa?n") && !is(b1, &["در", "دون", "کسر", "این", "از"]) && !(n1 == "و" && is(n2, &["منزلت", "مقام", "شوکت", "مرتبه", "جلال"])) && !is(n1, &["نزول", "والای", "والا"]) => set("SAn"),
        // «محمد بن عبدالله»: son of, never joined; the root («از بیخ و بن», «بن درخت»), the dead end, the city
        "بن" => {
            let root = b1 == "و" && is(b2, &["بیخ", "ریشه"]);
            let of = starts(n1, &["درخت", "کوه", "چاه", "دیوار", "دندان", "بوته", "دریا", "خار"]);
            if n1.starts_with("بست") || is(b1, &["شهر", "دانشگاه"]) || root && n1 != "دندان" { set("bon") } else if of { set("bone1") } else if b1 == "از" && !n1.is_empty() && !is(n1, &["لادن", "سلمان", "علی", "سعود", "عبدالله", "زاید", "راشد"]) { set("bon") } else if cur == "bene1" { set("ben") } else { None }
        }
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
        _ => kesh(&key, bare, &earlier, n1).or_else(|| kan(&key, bare, &earlier)).or_else(|| cut_or_chew(&key, bare, &earlier)).map(|p| keep_ezafe(cur, &p)).or_else(|| u_ezafe(&key, bare)),
    }
}

/// `w` is `stem` with an ending («دست», «دستش», «دست‌هایش»; after a stem of up to three letters only a known ending)
fn of(w: &str, stem: &str) -> bool {
    lookalikes::fits(&w.replace('\u{200c}', ""), &format!("{}*", stem.replace('\u{200c}', "")))
}

/// What a verb is done to: the words before «را» when it stands right before the verb («او را هم کشت», «خودمو می‌کشم»)
fn object(earlier: &[String]) -> Option<Vec<&str>> {
    let mut w = earlier.iter().map(String::as_str);
    let mut first = w.next()?;
    if matches!(first, "هم" | "نیز") {
        first = w.next()?;
    }
    if matches!(first, "مرا" | "ترا" | "منو" | "تورو" | "اونو" | "خودمو" | "خودتو" | "خودشو") {
        return Some(vec![first]);
    }
    if !matches!(first, "را" | "رو") {
        return None;
    }
    // («شمشیر می‌کشد که او را بکشد»: him, not the sword)
    let mut o: Vec<&str> = w.take(4).take_while(|w| !matches!(*w, "که" | "تا" | "اگر" | "چون" | "وقتی" | "را" | "داد" | "دادند" | "دادم" | "داده" | "گفت" | "گفتند" | "خواست" | "خواستند")).collect();
    // «با این خنجر همه‌تان را»: all of you, not the dagger
    if let Some(k) = o.iter().position(|w| matches!(*w, "با" | "از" | "به" | "در" | "بر")) {
        let pointed = k > 0 && matches!(o[k - 1], "این" | "آن" | "یک" | "همین" | "همان" | "هر");
        o.truncate(k.saturating_sub(1 + pointed as usize).max(1));
    }
    Some(o)
}

/// «بکشد»: keSidan (to pull, draw, smoke) or koStan (to kill). What is pulled, smoked or suffered stands right before it;
/// what is killed stands before «را».
fn kesh(key: &str, bare: &str, earlier: &[String], n1: &str) -> Option<String> {
    let flat = key.replace('\u{200c}', "");
    let (prefix, rest) = ["نمی", "می", "ب", "ن", ""].iter().find_map(|p| flat.strip_prefix(p).and_then(|r| r.strip_prefix("کش")).map(|r| (*p, r)))?;
    if !matches!(rest, "م" | "ی" | "د" | "یم" | "ید" | "ند" | "") || rest.is_empty() && !matches!(prefix, "ب" | "ن") {
        return None;
    }
    const PULLED: &[&str] = &["بیرون", "نفس", "نفسی", "راحتی", "زحمت", "دراز", "پر", "آب", "قد", "طول", "شمشیر", "نقشه", "نقشه‌ای", "سرک", "فریاد", "جیغ", "نعره", "زوزه", "خجالت", "تریاک",
        "سیگار", "دست", "خط", "درد", "لشکر", "قشون", "جدایی", "کنار", "انتظار", "عذاب", "رنج", "تیغ", "شکل", "عکس", "تصویر", "بالا", "پایین", "پائین", "پیش", "آه", "آهی", "هوار", "داد", "سرمه", "منت",
        "بار", "چپق", "قلیان", "خنجر", "عربده", "گرسنگی", "سختی", "بو", "اجبار", "ناز", "نقاشی", "صف", "جارو", "خمیازه", "سوت", "کار", "رسوایی", "شیهه", "زجر", "ستم", "حصار", "دیوار", "هورا", "شعله",
        "زبانه", "زبونه", "یدک", "عقب", "جلو", "سر", "دوش", "بدوش", "گردن", "پرده", "حرف", "مرز", "ریسمان", "ریسمانی", "دایره", "اسلحه", "وسط", "درازا", "میان", "رخ", "چالش", "نقد", "تنگ", "خمیازه‌ای", "تشنگی", "بیگاری", "بند", "صلیب", "دار", "آتش", "آشوب", "لجن"];
    // what is not killed, though «را» follows it
    const THINGS: &[&str] = &["دست", "پا", "پای", "گوش", "مو", "موی", "ریش", "گیس", "زلف", "دم", "دامن", "آستین", "یقه", "گردن", "بازو", "زبان", "ناخن", "بینی", "دماغ", "لنگ", "پرده", "پتو", "لحاف", "چادر", "روسری",
        "طناب", "ریسمان", "نخ", "بند", "زنجیر", "افسار", "مهار", "لگام", "کمند", "تور", "قلاب", "ماشه", "زیپ", "سیفون", "دستگیره", "اهرم", "ترمز", "کشو", "صندلی", "میز", "گاری", "ارابه", "واگن", "قایق", "کالسکه", "سورتمه",
        "بار", "کیسه", "گونی", "چمدان", "کوله", "جسد", "نعش", "جنازه", "لاشه", "نقشه", "عکس", "تصویر", "شکل", "خط", "نقش", "طرح", "دایره", "زحمت", "درد", "رنج", "عذاب", "ناز", "جور", "انتظار", "بدبختی", "سختی", "گرسنگی",
        "تشنگی", "حسرت", "خجالت", "منت", "نفس", "آه", "فریاد", "داد", "شمشیر", "خنجر", "کارد", "چاقو", "اسلحه", "تفنگ", "هفت\u{200c}تیر", "تپانچه", "سیگار", "چپق", "قلیان", "پیپ", "تریاک", "آب", "شیره", "شیرۀ", "خون", "نفت",
        "غذا", "پلو", "جنس", "وزن", "سنجاق", "میخ", "دندان", "دیوار", "حصار", "مرز", "حرف", "پول", "در", "سیم", "لوله", "جاده", "کابل", "لشکر", "قشون", "کمان", "پوست", "روده", "شلوار", "پیراهن", "جوراب", "کلاه", "فتیله",
        "سایه", "آدرس", "کروکی", "منظره", "کاریکاتور", "نگاه", "توجه", "پرچم", "علم"];
    let either = bare.contains("koS") || bare.contains("keS");
    let pull = || either.then(|| bare.replace("koS", "keS"));
    let kill = || either.then(|| bare.replace("keS", "koS"));
    let near = |k: usize| earlier.get(k).map_or("", String::as_str);
    // («عکس خود مرا بکشند»)
    if PULLED.contains(&near(0)) || near(0) == "مرا" && near(1) == "خود" {
        return pull();
    }
    if let Some(o) = object(earlier) {
        // «او را می‌کشد کنار»; «می‌کشید» may be the past, and that is only pulling
        if matches!(n1, "کنار" | "بالا" | "پایین" | "روی" | "به" | "جلو" | "عقب" | "توی" | "بیرون" | "رو" | "سمت" | "طرف") || prefix.is_empty() || rest == "ید" && prefix != "ب" {
            return None;
        }
        return if o.iter().any(|w| THINGS.iter().any(|x| of(w, x))) { pull() } else { kill() };
    }
    if ["آدم", "گوسفند", "مرغ", "گاو"].iter().any(|x| of(near(0), x)) && !prefix.is_empty() {
        return kill();
    }
    // «فرمان داد بکشند», «اگر کشتنی بود بکشد»
    if earlier.iter().take(4).any(|w| matches!(w.as_str(), "دستور" | "فرمان" | "حکم" | "کشتنی" | "کشتن" | "قتل")) && !prefix.is_empty() && near(1) != "به" {
        return kill();
    }
    // «کس دیگری را جای او بکشند», «او را با چاقو می‌کشد», «آنها را یکی یکی می‌کشند»
    if let Some(ra) = earlier.iter().position(|w| w == "را" || w == "رو").filter(|k| *k > 0) {
        let (between, thing) = (&earlier[..ra], earlier[ra + 1..].iter().take(3).any(|w| THINGS.iter().any(|x| of(w, x))));
        let killing = between.iter().any(|w| matches!(w.as_str(), "جای" | "یکی" | "خواب" | "شبانه" | "ناحق" | "بی\u{200c}رحمانه" | "بیرحمانه" | "ناجوانمردانه" | "گلوله" | "زهر" | "سم" | "تیر"))
            || between.iter().rev().zip(between.iter().rev().skip(1)).any(|(a, b)| a == "با" && ["چاقو", "کارد", "خنجر", "تفنگ", "شمشیر", "تبر", "داس", "تپانچه", "اسلحه"].iter().any(|x| of(b, x)));
        if killing && !thing && !prefix.is_empty() {
            return kill();
        }
    }
    // «به چالش می‌کشد», «به دنبال خود بکشد»
    let to = earlier.iter().position(|w| w == "به" || w == "بسوی" || w == "بدنبال");
    if to.is_some_and(|k| k > 0 && k <= 4) && !earlier.iter().any(|w| matches!(w.as_str(), "خاطر" | "جرم" | "جای" | "قصد" | "ناحق")) {
        return pull();
    }
    None
}

/// «چاه می‌کند», «از جا بکند», «لباسش را بکند»: kandan (to dig, to tear off), not kardan (to do)
fn kan(key: &str, bare: &str, earlier: &[String]) -> Option<String> {
    let flat = key.replace('\u{200c}', "");
    let (sound, rest) = [("نمی", "nemi"), ("می", "mi"), ("ب", "be"), ("ن", "na")].iter().find_map(|(p, s)| flat.strip_prefix(p).and_then(|r| r.strip_prefix("کن")).map(|r| (*s, r)))?;
    let end = [("م", "am"), ("ی", "i"), ("د", "ad"), ("یم", "im"), ("ید", "id"), ("ند", "and")].iter().find(|x| x.0 == rest)?.1;
    if !bare.contains("kon") {
        return None;
    }
    let near = |k: usize| earlier.get(k).map_or("", String::as_str);
    let dug = ["چاه", "چاهی", "چاله", "چاله\u{200c}ای", "گودال", "گودالی", "قبر", "قبری", "گور", "گوری", "خندق", "نقب", "تونل", "پوست", "علف"].contains(&near(0)) && near(1) != "در"
        || near(0) == "جان" && !matches!(near(1), "نوش" | "به" | "از" | "با" | "ای" | "دل")
        || near(0) == "دل" && matches!(near(2), "از" | "") && near(1) != "درد" && near(1) != "و"
        || near(1) == "از" && matches!(near(0), "جا" | "جای" | "ریشه" | "بیخ" | "بن" | "زمین" | "جایش")
        || object(earlier).is_some_and(|o| o.iter().take(2).any(|w| ["لباس", "پیراهن", "پیرهن", "شلوار", "کفش", "جوراب", "پوست", "ریش", "موی", "زمین", "چاه", "گودال", "قبر", "خندق", "علف", "پالتو", "چکمه"].iter().any(|x| of(w, x)))
            // «زمین را چه می‌کند», «لباسش را عوض می‌کند» have a word between; right after «را» it is torn off
            && matches!(near(0), "را" | "رو"));
    dug.then(|| format!("{sound}kan{end}"))
}

/// «با چاقو می‌برد» cuts (not takes); «ناخنش را می‌جوید» was chewing (not seeks)
fn cut_or_chew(key: &str, bare: &str, earlier: &[String]) -> Option<String> {
    let flat = key.replace('\u{200c}', "");
    let with_blade = (0..earlier.len()).any(|k| k > 0 && earlier[k] == "با" && ["چاقو", "کارد", "قیچی", "اره", "تبر", "ساطور", "داس", "خنجر", "تیغ", "شمشیر"].iter().any(|x| of(&earlier[k - 1], x)));
    let cloth = object(earlier).is_some_and(|o| o.iter().take(2).any(|w| ["پارچه", "نان", "گوشت", "کاغذ", "شاخه", "چوب"].iter().any(|x| of(w, x))));
    match flat.as_str() {
        // «این چاقو خوب می‌برد»: a blade that cuts, with nothing it takes
        "میبرد" | "نمیبرد" if earlier.iter().take(3).any(|w| ["چاقو", "کارد", "قیچی", "اره", "تیغ", "ساطور"].iter().any(|x| of(w, x))) && !earlier.iter().any(|w| matches!(w.as_str(), "را" | "رو" | "به" | "با" | "از")) =>
            Some(if flat == "میبرد" { "miborrad" } else { "nemiborrad" }.into()),
        "میبرد" | "نمیبرد" | "ببرد" if (with_blade && earlier.iter().any(|w| w == "را" || w == "رو") || cloth && earlier.iter().any(|w| w == "دارد" || w == "قصاب" || w == "خیاط" || w == "نجار")) && !bare.contains("borr") =>
            Some(match flat.as_str() { "میبرد" => "miborrad", "نمیبرد" => "nemiborrad", _ => "beborrad" }.into()),
        "میجوید" if bare.ends_with("juyad") => {
            let food = |w: &str| ["ناخن", "لب", "سبیل", "سقز", "آدامس", "لقمه", "غذا", "نان", "علف", "ساقه", "گوشت", "پوست", "دندان", "لوچه", "تنباکو", "چوب", "انگشت", "برگ"].iter().any(|x| of(w, x));
            (earlier.first().is_some_and(|w| food(w)) || object(earlier).is_some_and(|o| o.iter().take(3).any(|w| food(w)))).then(|| "mijavid".to_string())
        }
        _ => None,
    }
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

/// Whether `ph` can be a reading of `word` at all: in a sentence where the model dropped a word, the pairs may be shifted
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
        // «شعله بالا گرفت» So?leye, «معنی این کلمه» ma?niye: the «-e» is there and its mark is not
        if (key.ends_with('ه') || key.ends_with("ه\u{200c}ی")) && pw[j].ends_with("eye") || key.ends_with('ی') && !key.ends_with("ه\u{200c}ی") && pw[j].ends_with("iye") {
            pw[j].push('1');
            changed = true;
        }
        // «داره می‌ره» mireh: the last letter of a spoken verb is not said
        if key.ends_with('ه') && pw[j].ends_with("eh") && (key.starts_with("می\u{200c}") || key.starts_with("نمی\u{200c}")) {
            pw[j].pop();
            changed = true;
        }
    }
    // «همهٔ مردم» read "hmeye"
    for p in pw.iter_mut().filter(|p| p.starts_with("hmeye")) {
        *p = "hameye1".into();
        changed = true;
    }
    let ph = if changed { pw.join(" ") } else { ph };
    // the prince of the tales, written as one word and read as two
    if !words.iter().any(|w| w.contains("ملک")) || !ph.contains("mohammad") {
        return ph;
    }
    ["melke1 mohammad", "melke mohammad", "maleke1 mohammad", "maleke mohammad", "melk mohammad", "melkmohammad"].iter().fold(ph, |p, x| p.replace(x, "malek mohammad"))
}

/// The end of a word said a second time: «درباره‌ی» "darbAreye ye", «اذان‌گو» "?azAngu gu". (Only at the very end of the
/// reading: what a piece of a sentence is read as also counts its sounds)
pub(crate) fn once(text: &str, ph: String) -> String {
    let words: Vec<String> = text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).map(str::to_string).collect();
    let mut pw: Vec<String> = ph.split_whitespace().map(str::to_string).collect();
    if pw.len() <= words.len() || words.iter().any(|w| core(w) == "یه") {
        return ph;
    }
    let aligned = align_words(&words, &pw);
    let before = pw.len();
    for j in (1..pw.len()).rev() {
        if aligned.iter().any(|x| x.1 == j) {
            continue;
        }
        let (a, b) = (pw[j - 1].trim_end_matches('1'), pw[j].trim_end_matches('1'));
        let half = aligned.iter().any(|x| x.1 == j - 1 && words[x.0].contains('\u{200c}'));
        if a.len() > b.len() && a.ends_with(b) && (b == "ye" || b == "yeye" || half && b.len() >= 2) {
            pw.remove(j);
        }
    }
    if pw.len() < before { pw.join(" ") } else { ph }
}

/// A sentence that was read in pieces, now with all its words in sight: the look-alikes and the words their neighbours decide
/// (`skip`: words that keep their sound)
pub(crate) fn whole(text: &str, ph: String, skip: &dyn Fn(&str) -> bool) -> String {
    let words: Vec<String> = text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).map(str::to_string).collect();
    let mut pw: Vec<String> = ph.split_whitespace().map(str::to_string).collect();
    let least = if words.len() == pw.len() { 0.6 } else { 0.8 };
    let mut changed = false;
    for (i, j) in align_words(&words, &pw) {
        let key = core(&words[i]).trim_end_matches('\u{0650}').to_string();
        let marked = words[i].chars().any(|c| ('\u{064b}'..='\u{0652}').contains(&c) && c != '\u{0650}');
        // (a «به» read «bah» is the cry)
        if marked || skip(&core(&words[i])) || pw[j] == "bah" || !related(&key, &pw[j], least) {
            continue;
        }
        if let Some(p) = lookalikes::choose(&words, i, &pw[j]).or_else(|| in_context(&words, i, &pw[j])).filter(|p| *p != pw[j]) {
            pw[j] = p;
            changed = true;
        }
    }
    if changed { pw.join(" ") } else { ph }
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
        to("پاسخ دهی آسان", "pAsox dahi ?AsAn", "pAsox dehi ?AsAn");
        to("سازمان\u{200c}دهی کارگران", "sAzmAndahiye1 kArgarAn", "sAzmAndehiye1 kArgarAn");
        to("باید این کار را انجام دهی", "bAyad ?in kAr rA ?anjAm dahi", "bAyad ?in kAr rA ?anjAm dehi");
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

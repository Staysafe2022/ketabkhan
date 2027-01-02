//! Two lists found by reading the whole shelf aloud and comparing every place a word stands in: what the model says right
//! nearly everywhere and garbles once («پنجره» panjere), and which neighbours the «-e» joins or leaves apart.
use super::{core, listed, no_ezafe, NUMBERS};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// Word (no half-spaces), the garbled sound it begins with, the right one. A sound that is right never changes: only these do
/// (the first «?» of a word is left out here)
const SLIPS: &str = "
دفع dafe? daf?
دهنهی dahne dahane
دهنهاش dahne dahane
باباکلاه bAbAklAh bAbAkolAh
باباکلاهش bAbAklAh bAbAkolAh
باباکلاهی bAbAklAh bAbAkolAh
آخرسر Axersar Axarsar
اقلا aqlan aqallan
اقلاً aqlan aqallan
اقلا aqlA aqallan
اولش avvaleS avvalaS
خواهرت xAharet xAharat
شامت SAmet SAmat
اندامش andAmeS andAmaS
نشانت neSAnet neSAnat
ناپذیرش nApazireS nApaziraS
نگاهم negAhem negAham
حواسش havAseS havAsaS
حواست havAset havAsat
آزادش AzAdeS AzAdaS
ننهت nanet nanat
میانش miyAneS miyAnaS
کنارت kenAret kenArat
شاهم SAhem SAham
شمالش SomAleS SomAlaS
استوارش ostovAreS ostovAraS
نانش nAneS nAnaS
آدرست Adreset Adresat
آنورش AnvareS AnvaraS
یارانش yArAneS yArAnaS
یارانش yArAnS yArAnaS
سرخش sorxeS sorxaS
نگهداشتش negahdASteS negahdAStaS
دهنت dahanet dahanat
تارش tAreS tAraS
کلهش kalleS kallaS
گذاشتهم gozAStem gozAStam
بیادش biyAdeS beyAdaS
خطش xateS xattaS
کمش kameS kamaS
انشایش enSAyeS enSAyaS
ازبرش az_bareS az_baraS
نوکرش nokareS nokaraS
آلتش AlteS AlataS
حسنش hosneS hosnaS
تنت tanet tanat
گلویت galuyet galuyat
پرتش parteS partaS
سراغش sorAqeS sorAqaS
گرفتنت gereftanet gereftanat
گرفتنش gereftaneS gereftanaS
خوشمزهش xoSmazzeS xoSmazzaS
ارهش arreS arraS
نمک manamak namak
ایمامزادا imAmzAdan imAmzAdA
تهش taheS tahaS
همهش hameS hamaS
اوهو ohu oho
ترکید terakid tarkid
تایش tAyeS tAyaS
تماشایش tamASAyeS tamASAyaS
تویش tuyeS tuyaS
جیبش jibeS jibaS
درش dareS daraS
دسته daste1 dasteye1
سد sade1 sadde1
رانش rAneS rAnaS
زورش zureS zuraS
نشانش neSAneS neSAnaS
نفسش nafaseS nafasaS
وزیرش vazireS vaziraS
مزخرفی mozaxarafi mozaxrafi
منتها montehA montahA
صحیحش SahihaS sahihaS
صحیحش SahehaS sahihaS
فراموشت farAmuSt farAmuSat
نیاری nayari nayAri
پخمه poxme paxme
پخمهاند poxme paxme
صندوقخانهی sandoqxAneyi sanduqxAneye1
هه he heh
هه hah heh
پندواندرز pendovAndarze1 pandoandarze1
مسیو mosiyoe1 mosiyoye1
فرمانده farmAndee1 farmAndeye1
مزرعهی mazrae?eye1 mazra?eye1
سخنگوی soxanguyeye1 soxanguye1
گوی guyeye1 guye1
روی ruyyeye1 ruye1
ممانعت momAneat momAne?at
پندواندرز pendoandarze1 pandoandarze1
رحمهالله rahmeollAh rahmatollAh
نبرد naborad nabarad
هق haqq heq
هق haq heq
تنظیمات tan; tanz
اشخاصی aSkhAsi aSxAsi
بیخودی bikhudi bixodi
برگشتنی baraStani bargaStani
گریزها gori;A gorizhA
خانها xAnA xAnhA
خانها xAne?a xAnhA
شکافهای SekAfei SekAfhAye
خواستهای xAstei xAsthAye
زروزیوری ;eroziori zarozivari
فایدهای fAyyede fAyede
فایدهای fA?yede fAyede
سالها sAlhAye1 sAlhA
اینقدرها ingadrhA inqadrhA
پیکسل peyksal piksel
پادشاه pAdSAh pAdeSAh
پادشاهی pAdSAh pAdeSAh
پادشاهان pAdSAh pAdeSAh
کرد karrd kard
کرد karda kard
بر ber bar
بر bor bar
خیلی xayli xeyli
چنین Cenin Conin
خودش xodaS xodeS
تلخون telxun talxun
دده dedeh dade
دده dede dade
چنلی Ceneli Canli
بل bal bel
پنجره panjere panjare
پنجره panjareh panjare
ننهی nanaye naneye
برده bordeh borde
درد darad dard
نشسته naSoste neSaste
نشستهاند naSoste neSaste
نشستهبودند naSoste neSaste
رسیده raside reside
میروی miri miravi
نتوانست natAvanest natavAnest
تاجر tAjor tAjer
روشنایی roSanAi roSanAyi
آخرش AkhareS AxaraS
یواش yavaS yavAS
بردار bordAr bardAr
بردار bardAre1 bardAr
آلتین Alatin Altin
بالاخره balAxare belaxare
دلت delet delat
حس hass hes
حس hess hes
میبرد mibard mibarad
کوچک kuCek kuCak
آوردن Avordan Avardan
آورد Avord Avard
خوراند xorAnad xorAnd
مالاند mAlAnad mAlAnd
تپاند tapand tapAnd
بروی beru beravi
برو boru boro
استخوان ostoxun ostoxAn
مشهور maSur maShur
بعد bo?od ba?d
خرت xerat xert
بین bin beyn
میدادند middAd midAd
میدانند meydAn midAn
سیل sil seyl
حاجیقلی hAjiqali hAjiqoli
خیابانها xiyabAnhA xiyAbAnhA
آلونک Alonak Alunak
دق daq deq
رسیدن residen residan
چشمه CaSme CeSme
سرچشمه sarCaSme sarCeSme
چشمشان CaSmeSAn CeSmeSAn
چشمت CaSmat CeSmat
شبها SabhhA SabhA
صدایش sedAS sedAyaS
فرق feraq farq
نقاشی naqASi naqqASi
کتابش ketAbeS ketAbaS
گوئی go?i gu?i
گوئی guyi gu?i
گوتز gotez gotz
گوتز gutz gotz
بیخودی bikhudi bixodi
تلنبار telanbAr talanbAr
مناسبی monAsabi monAsebi
جلوتر jelutar jelotar
دورادور dorAdur dorAdor
دورادور durAdur dorAdor
دورادورش dorAdur dorAdor
دورادورش durAdur dorAdor
بوران borAn burAn
لورده lovarde lavarde
لوردهاش lovarde lavarde
نرهای nare narre
دوروبر doruber dorobar
دوروبر dorubar dorobar
دوروبرش durubar dorobar
دوروبرش dorubar dorobar
شترم Sotorm Sotoram
عید id eyd
عید eid eyd
قطعه qet?e qat?e
قطعهی qet?e qat?e
متأسفانه mote?assefane mote?assefAne
متأسفانه mota?assefAne mote?assefAne
میرساند mirasAnd miresAnd
ییلاق yilAq yeylAq
آجر ajor Ajor
آذربایجانیان AzerbAyjaniyAn AzarbAyjAniyAn
بعدازظهر bo?adazzohr ba?dazzohr
جرینگ jering jaring
خور xur xor
درازه darAze derAze
محتوی mahtavi mohtavi
میایستاد miistad miistAd
پدرسگ pedarseg pedarsag
چسبانده CasbAnande CasbAnde
کچلک kaClak kaCalak
یاخشی yAxoSi yAxSi
یاخشی yaxSi yAxSi
یاخشی yAxeSi yAxSi
خوشش xoSeS xoSaS
نارنج nAranj nArenj
نارنجی nAranj nArenj
نارنجها nAranj nArenj
نارنجستان nAranj nArenj
خوشه xoSe xuSe
خوشهی xoSe xuSe
اطهار attehAr athAr
بدسیرت badsiret badsirat
برت bert barat
بزک bezak bazak
بگومگو begumgu begumagu
بگومگو begumgo begumagu
توکی toki tuki
جلوم jelum jelom
جلوم jolum jelom
جلویش jeluyaS jeloyaS
جن jan jen
جنها jonhA jenhA
خودتی xodati xodeti
دورت doret dorat
دورت duret dorat
دورش doreS doraS
گاومیشت gAvmiSt gAvmiSat
عیالت iyAlat ayAlat
عیالت iyAlet ayAlat
عیالت eyAlat ayAlat
شوهرت Soharet Soharat
جوی ju juy
چشمت CeSmet CeSmat
آرزویت Arzuyat Arezuyat
بگذرد begzarad begozarad
کافر kAfar kAfer
شلوپ Salup Solup
نعلبکی na?labaki na?lbaki
نعلبکی nalbaki na?lbaki
نعلبکیها nalbakihA na?lbakihA
روسو rusu ruso
روسو roso ruso
سنجد sanjad senjed
سنجد sanjed senjed
شاگردانش SAgerdAneS SAgerdAnaS
شمردن Semordan Somordan
صندوقی sandoqi sanduqi
صندوقخانه sandoq sanduq
علتش elateS ellataS
متفکر motafakker motefakker
متفکران motafakker motefakker
میلیونها miliyunhA milyunhA
میلیونها miliyonhA milyunhA
میلیونها miliunhA milyunhA
نباشه nabaSe nabASe
نبریده nabaride naboride
ورجه varaje varje
ولم valam velam
چهارتا CehArtA CahArtA
گذشتهی gozaStaye gozaSteye
یقهی yeqe yaqe
یکدفعه yekdafe yekdaf?e
چهارم CAhArom CahArom
شستشو SosteSu SostoSu
قرائت qarA?at qerA?at
نشو naSu naSo
آبهای AbhhA AbhA
آشوبگر ASubegar ASubgar
آگنوستیک Agonostik Agnostik
آگنوستیکها Agonustik Agnostik
احوالپرسی peresi porsi
اشرافیت eSrAfiyyat aSrAfiyyat
اشرافیت aSrAfiyat aSrAfiyyat
الاغش olaqaS olAqaS
الاغمون olAqemun olAqamun
انتهای entAye1 entehAye1
اولسون ulson olson
اولمادی avval ol
اولمادی aval ol
اولدوز avval ol
اولدوز aval ol
بزش bozS bozaS
بگوئید beguoid beguyid
تحفهای tahfei tohfei
تحفهای tahaffeyi tohfei
جوراجوری jurajuri jurAjuri
جیتدان jitedAn jitadAn
خوشمزگی xoSmazegi xoSmazzegi
خوشمزه xoSmaze xoSmazze
داره dAra dAre
درزش darzeS darzaS
دورانی davarAni dorAni
دورانی davArAni dorAni
دورانهای durAn dorAn
روشویی roSavi ruSuyi
سخاوتمند sexAvatmAnd sexAvatmand
سسی sessi sasi
سمبل sombol sambol
شیهه Sihe Seyhe
شیههای Sihe Seyhe
صمدآقا semdAqan samadAqA
صمدآقا samdAqan samadAqA
طی te1 teyye1
سودجو sudjo sudju
سودجویان sudjo sudju
سودجویی sudjo sudju
مهمترین mohem?tar mohemtar
مهمتر mohem?tar mohemtar
مهمترینش mohem?tar mohemtar
جزیی jozi joz?i
مغلقنویسی moqalleq moqlaq
تغییرپذیری taqirpazir taqyirpazir
تغییرپذیر taqirpazir taqyirpazir
تغییرناپذیر taqirnApazir taqyirnApazir
خلقپذیر xalaqpazir xalqpazir
سفسطهآمیز safasteAmiz safsateAmiz
جزیی joziy joz?iy
کل kole1 kolle1
حل hale1 halle1
محل mahale1 mahalle1
ضد zede1 zedde1
رد rade1 radde1
سد sade1 sadde1
فن fane1 fanne1
مث mess mes
برین berin barin
موسا mussA musA
موسی mussa musA
موسی mussA musA
علیکالسلام alikolessalAm aleykassalAm
علیکالسلام aleykolessalAm aleykassalAm
فرمانده farmAndehy farmAnde
قزلباش qazelbAS qezelbAS
قویون qaviyon qoyun
قویون qaviyun qoyun
لبهایش labhhA labhA
لقا laqA leqA
مادرشان mAdarSAn mAdareSAn
پدرشان pedarSAn pedareSAn
پدرمان pedarmAn pedaremAn
متحجران motehajjer motahajjer
محبتی mohebbati mohabbati
منکه monke manke
نمردن nomordan namordan
نهایی nahAyi nehAyi
نوز nuz noz
نوز navaz noz
هق heqq heq
هلویی heluyi holuyi
وصفش safSe1 vasfaS
ویار vayAr viyAr
تنباکو tanbAko tanbAku
گذراندن gozarandan gozarAndan
گرومبگرومب gorumbgerumb gorombgoromb
گرومبگرومب gorumbgorumb gorombgoromb
گرومبگرومب gorombgerumab gorombgoromb
گرومبگرومب gorombgorumb gorombgoromb
گلش goleS golaS
گناهکار gonahkAr gonAhkAr
گورکی guraki gorki
گیرت giret girat
ینگه yange yenge
اسکولاستیک eskul eskol
مانعی mA?ni mAne?i
نمیرسید nemiras nemires
اوغوز uqoz uquz
برگه barg1 barge
دردت dordat dardat
سمفونی samfuni samfoni
نخجوانسکی naxjavAnsaki naxjavAnski
نخجوانسکی naxjavAneski naxjavAnski
پیشنهاد piSnehAd piSnahAd
آخیرجان AxeyrjAn AxirjAn
اونا una unA
ترکید terekid tarkid
شعرش Se?reS Se?raS
شلوارش SalvareS SalvAraS
نامبرده nAmbordeh nAmborde
خطائی xattA?i xatA?i
پچ paC peC
اسپرم esperam esparam
اسپرم espram esparam
الابختکی alabaxtaki allAbaxtaki
الابختکی alAbaxtaki allAbaxtaki
انسانلا ensAnela ensAnlA
ایله ayle ile
باوفایی bAvofAyi bAvafAyi
بدستش badastaS bedastaS
بفرمائین befarmayin befarmAyin
بولاق bolAq bulAq
قوشابولاق quSAbolAq quSAbulAq
بوملکدن bumalkadan bumolkdan
بوواخ bevax buvAx
تلگراف telgerAf telegrAf
تختت taxtet taxtat
تورک turak turk
حقش haqqeS haqqaS
حرفش harfeS harfaS
حرفت harfet harfat
خبرش xabareS xabaraS
دردسرتان dardasaret dardesaret
دردسرها dardasar dardesar
دیوئی deyvay diyu?i
زرینم zarinam zarrinam
سروسری sarosari saroserri
سروسری sarvasari saroserri
سریشم sariSam seriSom
سریشم seriSam seriSom
شوهرهامون SohArh Soharh
شیار SyAr SiyAr
صامت sAmat sAmet
عرضهاش orzeS orzeaS
عیوضعلی ayvaz eyvaz
فرعون far?ovn fer?on
فرعون fer?un fer?on
فرعون fer?own fer?on
فضلا fazlan fozalA
قصبهها qasbeh qasabeh
قصبهها qesbeh qasabeh
قناعت qenA?at qanA?at
مادیانی mAddi mAdi
ماییم mAiyam mAyim
ماییم mA?iyam mAyim
متقدمان moteqaddem motaqaddem
متقدمان motaqedam motaqaddem
مته mate matte
مته mote matte
مزخرفی mazxarafi mozaxrafi
مزقان mozaqAn mozqAn
معوج mo?vvaj mo?avvaj
میسپردم miseporadam misepordam
نازکش nAzkeS nAzokaS
ندا nadA nedA
نوی navi1 novi
نوی nuy1 novi
هوم havam hum
وورغون vorqun vurqun
پخمهای poxme paxme
پلی peli poli
پوروسی poru puru
پوروسی poro puru
چغاله CeqAle CaqAle
کبریتی kebrity1 kebriti
کرمه karame kerme
کلیهی koliye kolliye
کمیسیون komision komisiyon
کورزاد korzAd kurzAd
کیلومتری kilumetri kilometri
گئتدی gatedi getdi
گئتدی goatdi getdi
گئتدی gotadi getdi
گئتدیم gettedim getdim
گئومات geomAt gaumAt
گاوم gAvm gAvam
گاونر gAvner gAvnar
گرک gerek gerak
گوشهاش guSAS guShAS
محمدعلی mohammada?li mohammad?ali
صاحبعلی sAheba?li sAheb?ali
ماهیخوار mAhixvAr mAhixAr
آرزویش ArzuyeS ArezuyaS
دومان dovomAn domAn
دومان dovmAn domAn
دوشان duSAn doSAn
مسیو masiv mosiyo
مسیو mosiv mosiyo
صدراعظمی sadrA?azam sadr?a?zam
مستشرق mostaSerq mostaSreq
مستشرق mostaSarq mostaSreq
مستشرقان mostaSerq mostaSreq
مستشرقان mostaSarq mostaSreq
کچلکم kaCalkam kaCalakam
گداری godAri gedAri
میلش mileS meylaS
نکنید nakanid nakonid
نکنیم nakanim nakonim
وزال vozAl vazAl
میفشرد mifeSorad mifeSord
آبرویت Abruyt Abruyat
آخوندوف Axunduf Axundof
آذربایجانیان AzerbAyj AzarbAyj
آنورتر Anvorter Anvartar
آهوی Ahoviye Ahuye
آوای Avaye AvAye
اتوی atuye otuye
ادعایی bi?edda?Ayi bi?edde?Ayi
ادیسون Adison edison
ارسی Arsi orosi
اشمیت aSammiyat eSmit
اغوز Aquz oquz
افروختند Afruxt afruxt
الحمداله alhamdAle alhamdolellAh
السموات alsamuvAt assamAvAt
الکنش alkoneS alkanaS
الکلب alkalab alkalb
الوزرا ra?isalozrA ra?isolvozarA
المؤمنین jami?almo jami?olmo
العین al?in al?eyn
امرود emrud amrud
امرودی emrud amrud
اتک ottak atak
اش AS aS
اش eS aS
انگلیش angaliyaS engeliS
اودی avadi odi
انارم anArom anAram
قطارم qatArom qatAram
اوغلی uqoli oqli
اوقاتش uqAt oqAt
اوقاتی uqAt oqAt
اولار avvalAr olAr
اولون avvalon olun
اورمیه avarmiye urmiye
اولیای auliyAy oliyAy
اگرنه agarne agarna
ایلخیاش ilax ilx
ایلخیبانش ilax ilx
ایگیدلرین eygidlerin igidlarin
آغزی Aqozi Aqzi
آلسان AlesAn AlsAn
بابای bAbAyi bAbAye
بحرام bahrAm beharAm
بدرخونت bedarxunat bedarexunat
برک barak bark
بریدم beridam boridam
بریدند beridand boridand
بزندم bezandam bezanadam
بسرت basarat besarat
بسمان besemAn basemAn
بعلی be?ali bali
برام berAm barAm
برمیگرداندند barmigardAnadand barmigardAndand
برگرداندند bargardAnadand bargardAndand
بطالت betAlat batAlat
بلغور balqur bolqur
بنافش banAfaS benAfaS
خردهپا xeradepA xordepA
خردی xeradi xordi
بگذر begzar begozar
بیابد beyAb biyAb
بیابم beyAb biyAb
بیابند beyAb biyAb
بیابید beyAb biyAb
بیابی beyAb biyAb
بینبارد beynbArad biyanbArad
بیندیشد biyAndiS biyandiS
بیندیشم biyAndiS biyandiS
بیندیشی biyAndiS biyandiS
بیشهیی biSeye1 biSeyi
تدریس ta?dris tadris
تشرش taSarroS taSaraS
تفی tafi tofi
تماشای tamASay tamASAy
توزی tozi tuzi
تایی tA?yi tAyi
جلدم jaldam jeldam
جانور jAnvar jAnevar
جانورهایی jAnvar jAnevar
میجود mijuyad mijavad
حواسشان havAsse havAse
حیوونا heyvuna heyvunA
خاصیتش xAsiyateS xAsiyyataS
خبرت xebrat xabarat
خرش xoreS xaraS
خطرناکتر xatarnak xatarnAk
خطرناکتری xatarnak xatarnAk
خلاصم xolAsam xalAsam
خنکش xonkeS xonakaS
خوشحالی bAxoSA bAxoShA
خوشحالند xoSA xoShA
خوشحالیم xoSA xoShA
خیطش xeytaS xitaS
خونهای xuneiye xunhAye
خیابانهای xiyabAn xiyAbAn
دارالشوری dArolSorA dAroSSorA
ددان dedAn dadAn
درشو darSo dareSo
دروش doruS deroveS
دشمنان doSmAn doSmanAn
دلهدزدی dale dalle
دهنیت dahaniyya dahaniya
دهنه dahne dahane
دهندرهای dahandare dahandarre
دهندره dahandare dahandarre
دوایت devAyat davAyat
دورش davara dora
دوسه duse dose
دوششان doSeSAn duSeSAn
دولادولا dolAdollA dollAdollA
دومین dovomin dovvomin
سومین sevomin sevvomin
سومیها sevomi sevvomi
سومی sevomi sevvomi
دونن donan dunan
دوه doh dava
دوکم dokam dukam
دویمان davimAn doyemAn
دکانهائی dokAn dokkAn
دیمیشون deymiSavan deymiSun
شون Savan Sun
روشون roSun ruSun
روشور roSur ruSur
رساتر resAtar rasAtar
رنجانده rAnjand ranjAnd
روهم roham ruham
زرلی zoroli zarli
زلزل zelzel zolzol
زونوز zunuz zonuz
سالداتهای sAledAt sAldAt
سالداتها sAledAt sAldAt
سالک sAlak sAlek
سرایی sorAyi sarAyi
سردت sordat sardat
سرلج sarlaj sarelaj
سرمهای saramei sormeyi
سرنگهدار sorange serrnegah
سروبرت sorubert sarobarat
سروته sorute sarotah
سروروی soruruy saroruy
سروه soruhe serve
سرگرگها sargarg saregorg
سفتم softam seftam
سنه sanneye saneye
سنش seneS sennaS
سنگام sengAm sangAm
سوزو suzu sozu
سگه sagge sage
سگ sae sag
سیدالشهدائی SeyyedolSahdA SeyyedolSohadA
شتریان SatariyAn SotoriyAn
موصوف mo?suf mosuf
شقهی Soqqe Saqqe
شقهاش Soqqe Saqqe
شفقت Sefaqat Safaqat
شمعهای Same1?hAye Sam?hAye
شنیدنی Sanidani Senidani
شنیدنیها Sanidani Senidani
شهوانیشان SahavAni SahvAni
شهوانی SahavAni SahvAni
شورشیان SoreSiyAn SureSiyAn
شوفرها Sufar Sofer
شکرآب SekrAb SekarAb
شکوفانی SekufAni SokufAni
شگرفی Segerfi Segarfi
صدی saddi sadi
صعبالعبور sa?bolobur sa?bol?obur
صندوقخانهی sandoqx sanduqx
گاوصندوق gAvsandoq gAvsanduq
طورکلی turkolli torekolli
اینطور intur intor
آنطور Antur Antor
آنطورها Antur Antor
همانطور hamAntur hamAntor
همانطوری hamAntur hamAntor
هرطوری harturi hartori
عاشیغی aSiqi ASiqi
عالیقدر Aliq1 Aliqadr
عق aq oq
عوضلیک avazik avazlik
عوعوی u?u o?o
عیادت ayAdat iyAdat
غریدنهای qaridan qorridan
چشمغرهای CeSmqarreyi CeSmqorreyi
غنای qenA qanA
غوغاست quqA qoqA
فعالیتهای fa?aliyAt fa??Aliyat
فعالیتها fa?aliyAt fa??Aliyat
فحشش fahSaS fohSaS
فروخته furuxt foruxt
پرفروشترین porfuruS porforuS
فلاکت felAk falAk
فلانت folAnt folAnat
قرانی qorAni qerAni
قصبهی qesbe qasabe
قزلآلا qazalA qezelA
قورتم quratam qurtam
قویی qavi quyi
کارندان kArandAn kArnadAn
لطفآمیزش lotfami lotfAmi
لکنتهی lokonte lakante
لمپنهائی lompen lompan
لومپن lompen lompan
مأخوذ maxuz ma?xuz
ماشینا maSinA mASinA
مبارزان mobAraz mobArez
متشکرم moteSakeram moteSakkeram
متهمین motehamin mottahamin
مجاهدهایی mojAhad mojAhed
محیلانهاش mohayyelAne mohilAne
مخت moxt moxat
مردمند mardmand mardomand
مرزباننامه marzabAn marzbAn
مرکبیم morakabim morakkabim
مزاج mazAj mezAj
مستنسخ mostanasx mostansax
مش maSy maS
مشاهداتی moSAhadAti moSAhedAti
مشکن moSken maSekan
مطربها motarreb motreb
معر ma?r me?r
ملیه malayhe melliyye
ممد momedd mamad
ممدقلی momadaqeli mamadqoli
مهوشی mahuSi mahvaSi
مچم maCam moCam
مپل mapel mopol
مپلی mapli mopoli
مکش makeS makoS
میمکیدند mimekid mimakid
نارونهای nArun nArvan
نارون nArun nArvan
نارونی nArun nArvan
نازکم nAzkam nAzokam
ناشتا nASta nAStA
نافذش nAfazeS nAfezaS
نامریی nAmeri nAmar?i
نخش naxS naxaS
نفرتان naferet nafaret
نفلهات naflea neflea
ننمود nanamud nanemud
ننهم nanehom nanam
نوروش nuroS noruS
نوروش noraveS noruS
نکشیدم nakoSidam nakeSidam
هبه habah hebe
هرکدام harkodam harkodAm
همشو hamaSo hameSo
هنهنکنان hanhon henhen
هوویش huoyaS havuyaS
وزیرش aziraS vaziraS
وعلیک aleak aleyk
وقعی vaqi vaq?i
پادشاهم pAdSAh pAdeSAh
پاشوم pASum pASavam
پاشوید pASuyad pASavid
پاشویم pASuyam pASavim
پرکشان porkeS parkeS
پهلویی pahlavi pahluyi
پوزهتان puzeet puzet
پدرانتان pedaranetAn pedarAnetAn
چلفتیای Celftii Coloftii
چندر Candar Cender
چندرقاز Candr1 Cender
کاسبیمان kAsbi kAsebi
کاهدان kAhedAn kAhdAn
کدر keder kader
کدوحلوایی kadoh kaduh
کشتگی kaStegi koStegi
کشکیات keSki kaSki
کفرم kafaram kofram
کلاً kolan kollan
کلههاشان kalehA kallehA
کلهپز kalepaz kallepaz
کلهپزی kalepaz kallepaz
کهنسالی kohens kohans
کودن kowdan kodan
کوراوغلویی korAvqaluyi kuroqluyi
کورمالکورمال kormAlk kurmAlk
کورمکوریام kuramkuri kurmakuri
کپهی kopeye koppeye
کیفم keifam keyfam
کیلوها kilu kilo
کیلوگرم kilu kilo
کیلو kilu kilo
کیلویی kilu kilo
کیه keye kiye
نمیگزد nemigozad nemigazad
گردسوز gordsuz gerdsuz
گندمزارهای gandmaz gandomz
میگیرمتان migiremtAn migiremetAn
گیسوهایش gisuhAS gisuhAyaS
گوزیدهام gozide guzide
یکشبه Sebh yekSabe
یئرلرده arlar yerlar
یئرلرین arlar yerlar
تحولات tahavolAt tahavvolAt
تشکش taSakkoS toSakaS
تشکری taSakori taSakkori
توانگران tavAneg tavAng
توفارقانلی tufArqAneli tufArqAnli
توفارقانلی tofArqAneli tufArqAnli
توفارقان tofAreqAn tufArqAn
تکهای teke tekke
تیمارش timArS timAraS
تیمارت timArt timArat
تیولداران tiyoldArAn tiyuldArAn
خدانشناس xodAnSenAs xodAnaSnAs
خمود xamud xomud
خمودانگیز xamud xomud
باردگر bArdgar bAredegar
بخانهشان baxAneSAn bexAneSAn
بهشون beSavan beheSun
ائتدی e?tedi etdi
ائتسه e?tese etsa
ائتمه e?teme etma
ائتمک e?temak etmak
ائتمیش e?temiS etmiS
ائشیت a?eSiyat eSit
ائشیتدیم a?eSitedim eSitdim
ائیله a?ile eyla
آراشتیرما ArAStiramA ArAStirmA
آخیرینا AxeyrinA AxirinA
اولموش avlamuS olmuS
میبلعد mibala?ad mibal?ad
بلیتفروشی bilitfuruSi belitforuSi
براون beravan berAvn
بنویسمت benevismet benevisamat
سوسکها susakhA suskhA
مهترهای mohtar mehtar
نهمیها nohemi nohomi
اپیکوری Apikuri epikuri
اپارین ApArin oparin
اکمک okmak akmak
ایکن aykan ikan
جربزهتر jarbeze jorboze
جداً jodan jeddan
صدامان saddAmAn sedAmAn
طی taye1 teyye1
طی teye1 teyye1
طی tay1 tey1
تغییردهندهی taqir taqyir
تغییردهندهای taqir taqyir
چشمغره CeSmqarre CeSmqorre
کشوی keSovi1 keSoye1
شهرده Sahrde Saharda
باشمنج bASmanj bASmenj
باشمنج baSmanj bASmenj
باسمنج basmanj bAsmenj
یادش yAdSe yAdaS
مزه maze mazze
مزهی maze mazze
مزهای maze mazze
خوشمزهتر xoSmaze xoSmazze
بامزه bAmaze bAmazze
بامزهای bAmaze bAmazze
مزهاش maze mazze
بیمزهترین maze mazze
بیمزه maze mazze
خوشمزهش xoSmaze xoSmazze
بامزهتر bAmaze bAmazze
خوشمزهای xoSmaze xoSmazze
خوشمزهاند xoSmaze xoSmazze
خوشمزهتری xoSmaze xoSmazze
مفرد mofarrad mofrad
مصدر mosadder masdar
ولو valo velo
مؤخره moxare mo?axxare
مؤخرهی muxareye1 mo?axxareye1
فرسخ farsox farsax
بیگ big beyg
بیگزاده big beyg
بیگزادهام big beyg
بیگزادهها big beyg
بیگها big beyg
بیگاند big beyg
آهو Ahuye Ahu
شیروان SiravAn SirvAn
ترمهام torme terme
گنجهاش gonje ganje
پاهایم pA?hA pAhA
کاه kAhe kAh
شاه SAhe SAh
نگاه negAhe negAh
کو ko ku
پهلویت pahlaviyyat pahluyat
تایش tAyS tAyaS
تایشان tAySAn tAyeSAn
وسطشان voste vasate
هاپی hApey hApi
قلقل qelqel qolqol
زرگرم zargarm zargaram
تنگش tangeS tangaS
دوبیتیها dubiti dobeyti
پایینتر pAyintare1 pAyintar
مدفن modefn madfan
وطنش vatanS vatanaS
مفلساند maflas mofles
ملاست mallAst mollAst
بیگلیم bigelyam bigelim
رویش raviS ruyaS
نکن nakkan nakon
وزر vazr vezr
خصمت xesmat xasmat
ندهید nadaheid nadehid
علیاکبر Ali ali
برزگر barzgar barzegar
برزگر barzagar barzegar
برزگر bozgar barzegar
چهارراهها CAhArrAh CahArrAh
چهارراهی CAhArrAh CahArrAh
قرهبولاغ qarre qare
قرهچمن qarre qare
تپه tape tappe
تپهها tape tappe
تپههای tape tappe
تپههایی tape tappe
تپهای tape tappe
تپهی tape tappe
پشه paSe paSSe
پشهها paSe paSSe
پشههای paSe paSSe
پشهای paSe paSSe
پشهی paSe paSSe
کفه kafe kaffe
کفهی kafe kaffe
کفهها kafe kaffe
تکهی teke tekke
تکهاش teke tekke
تکهپاره tekep tekkep
مدتها modat moddat
سکوی saku sakku
سکویی saku sakku
اولت olat avvalat
اولها aval avval
دلاکی del dall
درنده darande darrande
درندهای darande darrande
فراش farAS farrAS
فراشها farAS farrAS
فراشهای farAS farrAS
لله lele lale
چهارراه CAhArrAh CahArrAh
جریتر jerri jari
دورها dorhA durhA
دورهای dorhAye durhAye
قیز qeyz qiz
پادشاه pAdeSAhe pAdeSAh
فایدهی fA?yede fAyede
فایده fA?yede fAyede
علیکالسلام alikoleslAm aleykassalAm
خوششان xoSSAn xoSeSAn
سرمشق saramaSq sarmaSq
الابختکی al?abaxtaki allAbaxtaki
دستکم dastkam dastekam
سیاره sayAre sayyAre
جذبهی jazabe jazbe
تکهپارهاش tekepAreaS tekkepAreaS
دورهای durei dorei
روشهای raveSAye raveShAye
ارزشهای arzeSAye arzeShAye
پاشاها pASA pASAhA
حسنپاشا hosnpASA hasanpASA
همهمان hameyemAn hamemAn
دستهایش dast?hAyaS dasthAyaS
بناگوش bannAguS banAguS
ننهها nanahA nanehA
گندگی gandegi gondegi
مسافرها mosaferhA mosAferhA
میربود mirabud mirobud
گلویش galu?yaS galuyaS
کشک kaSak kaSk
پشم paSam paSm
بکن bekkan bekon
فروشها foruSA foruShA
گریهاش geryaS geryeaS
پذیرای paziriyA pazirA
عیوضعلی ay?zo?li eyvaz?ali
شدیدا Sodidan Sadidan
کفشهاش kafSAS kafShAS
شپشهاش SepeSAS SepeShAS
گریزها gori;A gorizhA
زروزیوری ;eroziori zarozivari
خوشهها xoSehA xuSehA
درم darm daram
بستانت bastAnat bostAnat
فقراست foqrAst foqarAst
خواهشت xAheSt xAheSat
شأنش SAneS Sa?naS
زهرهام zahram zahream
جناند jonand jennand
تریاکت taryAkt taryAkat
شعار So?Ar Se?Ar
جمالت jemAlat jamAlat
طرهی tareye torreye
چهرهی Cehrehye1 Cehreye1
خط xate1 xatte1
قد qade1 qadde1
حق haqe1 haqqe1
صف safe1 saffe1
ازمان azmAn azemAn
ازمان AzmAn azemAn
سنه sanne sane
بیحراس biherAs biharAs
روایت ravAyat revAyat
روایت revayat revAyat
درآوردم darAvordam darAvardam
خویشان xeySAn xiSAn
وزر vazar vezr
شیهه Siye Seyhe
مور mor mur
گویا guyAye1 guyA
گوهرم guharam goharam
زلفت zoloft zolfat
فنا fannA fanA
روزگارم ruzgAram ruzegAram
رسیدم rasidam residam
کشتیای koSti keSti
کشتیام koSti keSti
تارم tArom tAram
کرشمه karSame kereSme
لعلت le?lat la?lat
جنون janun jonun
انیس Anis anis
شهرت Sahrat Sohrat
جلت jelt jolat
جلت jelat jolat
جلش jalaS jolaS
بعد ba?ad ba?d
منگوله mongule mangule
انار anAreye1 anAre1
خمار xammAr xomAr
مرحبا morahhabA marhabA
ابر abare1 abr
سمهایت samhAyat somhAyat
صفحهی safhe1 safheye1
صفحهی safhe safheye1
سن sene1 senne1
گورت gurt gurat
دههای dehAy dehhAy
کشتها koSthA keSthA
قهرمانان qahremanAn qahremAnAn
قهرمانان qahremanAne1 qahremAnAne1
واقعی vAqei vAqe?i
رسیدن residean residan
گروههای gruhhA goruhhA
سنتی senneti sonnati
مشابهی moSabehi moSAbehi
هنگامیکه hangAmike hengAmike
اصلا aslon aslan
انتقادات enteqidAt enteqAdAt
میخواند mixAnd1 mixAnad
سرکوبگر sarkubegar sarkubgar
اضداد ezdAd azdAd
تائید ta?eid ta?id
آنصورت Ansurt Ansurat
مشی maS1 maSye1
متغیر motaqayyer moteqayyer
ستیزهای seti;hA setizhA
سرمایهگذاری sarmAyegozari sarmAyegozAri
قلابی qolAbi qollAbi
رویا roya royA
خودبیگانگی xodbieg xodbig
خودبیگانه xodbieg xodbig
زحمتکشان zahmatkaS zahmatkeS
مینماید minAyad minamAyad
استالینیستها estAlien estAlin
شرکاء SorkA SorakA
شرکا SorkA SorakA
اخوان axAn exvAn
اخوان axvAn exvAn
بگوئیم beguoim begu?im
تلویح telvih talvih
حکمفرما hekm hokm
تهدیدات tahdidat tahdidAt
آیتی Ayti Ayati
جورج joraj jorj
فریدریش faridri feridri
اورست urest everest
حماس hammAs hamAs
کمپرادور komperadver komperAdor
کلکتیوهای kelektiyohA kolektivhA
خطرات xatarat xatarAt
خطراتی xatarat xatarAt
خطرناکی xatarnaki xatarnAki
محصولات mahasul mahsul
محصولاتی mahasul mahsul
محصولاتش mahasul mahsul
محصولاتشان mahasul mahsul
راهحلی rAhholi rAhehalli
تضاد tazad1 tazAd
تضاد tazadd tazAd
تضادها tazadhA tazAdhA
تضادهای tazadhA tazAdhA
فرارسیدن fararesidan farAresidan
ابتکارات ebtekarAt ebtekArAt
موافقتنامه movafeqat movAfeqat
تواناترین tavAnatar tavAnAtar
والاترین vAlatar vAlAtar
بلااثر bela?asar belA?asar
سوالات so?alAt so?AlAt
سئوالها so?ulhA so?AlhA
بدهیهایشان bedehihAyeSan bedehihAyeSAn
خنازیری xanaziri xanAziri
بالاشهرها bAlaSahr bAlASahr
پیمان peymann peymAn
موسا mussa musA
لیبرال liberol liberAl
سرمایهدارانه sarmAyedArane sarmAyedArAne
سرمایهدارانهی sarmAyedArane sarmAyedArAne
ضدسرمایهدارانه zedsarmAyedArane zeddesarmAyedArAne
مواردی mavaredi mavAredi
مواقعی mavaqe?i mavAqe?i
ماکدونالد mAkdonald mAkdonAld
شانزدهم Sanzdahom SAnzdahom
تراجنسی tarajensi tarAjensi
پستاندار pestandAr pestAndAr
پستانداران pestandArAn pestAndArAn
قهرمانانه qahremanAne qahremAnAne
بیمارش bimareS bimAreS
پرورانده parvarande parvarAnde
کاشفان kaSefAn kASefAn
انتظاراتی entezarAti entezArAti
تصحیحات tashihat tashihAt
خریدارانش xaridAranaS xaridArAnaS
دوتا dota dotA
رسانه resaneh resAne
مشاوران moSaverAn moSAverAn
گناهکاران gonahkAr gonAhkAr
مادامیکه mAdamike mAdAmike
کاپیتولاسیون kApitulasi kApitulAsi
دیکتاتوری diktatori diktAtori
دیکتاتوریها diktatori diktAtori
دیکتاتوریهای diktatori diktAtori
نمیباشند nemi-bAS nemibAS
مستقلتر mostagel mostaqel
دسیسهگر dasisehgar dasisegar
توطئهگر tote?ehgar tote?egar
حداقلیست hadaqalist haddeaqallist
ادعای eddAye edde?Aye
مهم moheme1 mohemme1
جامعۀ jAme?e1 jAme?eye1
نبردی nabordi nabardi
قدرت qodret qodrat
چپق Capaq Copoq
چپقی Capaq Copoq
چپقش Capaq Copoq
چپقم Capaq Copoq
چپقها Capaq Copoq
چپقهای Capaq Copoq
چپقهایش Capaq Copoq
چپقشان Capaq Copoq
چپق Capq Copoq
چپقش Capq Copoq
چپقها Capq Copoq
چپقی Capq Copoq
چپقشان Capq Copoq
چارق CArq CAroq
چارقش CArq CAroq
چارقی CArq CAroq
چارقها CArq CAroq
چارقهای CArq CAroq
چارقهایش CArq CAroq
چارقم CArq CAroq
چغندر Coqandar Coqondar
چغندری Coqandar Coqondar
چغندرها Coqandar Coqondar
چغندرهای Coqandar Coqondar
چغندرش Coqandar Coqondar
چغندرکاری Coqandar Coqondar
دروگر deroger derogar
دروگرها deroger derogar
دروگرهای deroger derogar
دروگران deroger derogar
دروگری deroger derogar
طبقها tebqhA tabaqhA
طبقهای tebqhA tabaqhA
متخلفین motexallef motaxallef
صمغ somq samq
صمغی somq samq
صمغها somq samq
همدانی hamedAni hamadAni
همدانی hemedAni hamadAni
ورزو varzu varzo
ورزوها varzu varzo
ورزوی varzu varzo
ورزوهای varzu varzo
ورزوهایش varzu varzo
لندوک landok landuk
بزمنش bazmaneS bozmaneS
بزمنشی bazmaneS bozmaneS
گلدواتر goldovAter goldvAter
گلدواتر goldvAtar goldvAter
گلدواترها goldvAtar goldvAter
شلوارشان SalvAraS SalvAreS
کوکلس kuklas kukles
گندمزارهای gandmzAr gandomzAr
گندمزارها gandmzAr gandomzAr
شخمزن Soxmazn Soxmzan
شخمزن Soxmazan Soxmzan
شخمزن Saxmazan Soxmzan
شخمزن Saxmzan Soxmzan
شخمزنها Soxmazn Soxmzan
شخمزنها Soxmazan Soxmzan
شخمزنها Saxmazan Soxmzan
شخمزنها Saxmzan Soxmzan
شخمزنهای Soxmazn Soxmzan
شخمزنهای Soxmazan Soxmzan
شخمزنهای Saxmazan Soxmzan
شخمزنهای Saxmzan Soxmzan
شخمزنهایی Soxmazn Soxmzan
شخمزنهایی Soxmazan Soxmzan
شخمزنهایی Saxmazan Soxmzan
شخمزنهایی Saxmzan Soxmzan
شخمزنان Soxmazn Soxmzan
شخمزنان Soxmazan Soxmzan
شخمزنان Saxmazan Soxmzan
شخمزنان Saxmzan Soxmzan
شخمزنی Soxmazn Soxmzan
شخمزنی Soxmazan Soxmzan
شخمزنی Saxmazan Soxmzan
شخمزنی Saxmzan Soxmzan
نگهدار negAhdAr negahdAr
";

/// Word: the next words its «-e» joins it to
const JOIN: &str = "
امرود: وحشی
امیر: صف
وصل: تو
خونخوار: چشم
طره‌ی: طرار
راستین: مردم
خویشان: شوهر
سمفونی: شور
تخم: مرغ مرغی مرغ‌ها مرغش
فرمانده: کل
کلیک: راست
وضوح: دست‌کم
اجتماعیون: عامیون
رفورم: مذهبی
سیاست: روز
مرکز: غیبی
مهد: آزادی
کودکان: دیرآموز
آب: آشامیدنی حوض دره
آخر: ریشه سال
اتاق: دختر
اثر: خود
اداره: مبارزه
ادبیات: شفاهی
ادوار: گذشته
اسم: مصدر
اعتبار: این
امرار: معاش
امید: شب
انباشتن: ذهن
انتقاد: شعر
انجمن: ایالتی تبریز
انگور: تازه‌چین
ایالتی: تبریز
بارندگی: زیاد
بازار: برده
بازی: عجیبان
برادر: دیگرش
بزرگ: راهزنان
بزرگی: کوه
بشقاب: طلا پر
بند: رخت
بیخ: گوش گوشش
بیستی: پدرم
بینی: دراز
تألیف: کتاب‌های
تار: مو
تازه: آذربایجان
تبلیغ: افکار
تربیتی: سالم
ترس: جان
تعطیل: تابستان
تمثیل: خلق
ته: آب دره دلم چاه
توده: مردم
تکامل: شعور
ثروت: من
جان: من پدر
جلد: اول کبوتر
جلو: دکان زبان چشم
جنگل: خلوتی
حاکم: طالش
حزب: اعتدال
حضرت: امام
حمام: فولاد
حکیم: پیر
حیاط: پیرزن
خاطر: این
خان: بزرگ
خرس: دم
خرگوش: سفیدی
خط: تازه
خلاف: گفته‌ی
خواهر: بچه ملک‌محمد
خود: ابزار ده روستا مؤلف مردم کتاب کوراوغلو کچل من او
خوراک: اژدها
خورشید: سرخ
خوشگلک: زبر
خون: دل
داخل: مغازه
دادن: این
دانش: نو
دبستان: آذر پیروزی
دختر: وزیر پادشاه
دختران: انار
درخت: بادام مو هلو هلوی بزرگ‌تر کوچک‌تر
درد: دل دلش
درس: تاریخ
دست: او خالی زن چه یکی
دسته: گل مجاهدان
دشمنان: مردم
دفتر: نمره
دل: غافل
دم: درآمد سوراخ
دنبال: تو
ده: دیگر ما
دهان: او
دور: سرش
دوربین: عکاسی
دوره: کتاب
دوست: تو دیگر
دولت: روس قاجاری
دچار: اشتباه
دیو: زرد سیاه
رئیس: فرهنگ
راه: تحول حل فرار چاره‌ای
رفتن: او
رفیق: خوب
روابط: آن
روز: انتقام بعد پیش روشن سیاه شنبه
روس: تزاری
ریختن: خون
رییس: قشون
زبان: فارسی کلاغها کنونی
زن: ماهیگیر نان‌پز پادشاه
زیر: سنگی عنوان
زیور: بلیت‌فروش
ساق: پای
سال: دوم بعد
ستاره‌شناسی: نو
ستایش: بی
سخن: کوتاهی
سر: رف آقای اژدها
سرگین: خیس
سنجد: کج
سنگ: آسیاب راه سیاهی
سپاه: عین
سگ: تازی
سیاهی: شب
سیل: خروشان
شاعر: خیلی همین
شاعران: دیگر
شاهکار: مسلم
شاگردان: آن‌ها خود دبستان من
شب: پیش پوروس
شخص: مفرد
شرط: اینکه
شعر: مصور
شهر: آدمیزادها کلاغها
شیرین: کودکی
شیک‌پوش: خوش
صبح: زود
طرز: فکر
طرف: زن
عروسک: سخنگو سخنگوی سخن‌گو گنده گنده‌ای گنده‌اش
عروسی: پسر
عزراییل: سرخ
عقد: دختر
علاج: درد
علت: این
عمر: جاودانی
عین: خیالش
غبار: غم
غلام: خودش
فارسی: آن
فساد: امتحانات
فکر: این نان
قاتی: غذای
قاطر: چموشی
قرائت: انگلیسی فارسی
قسمت: ما
قشون: دشمن من پادشاه
قصاب: سر
قصر: دختر پادشاه
قول: آقای معروف
لاف: مردی
لب: بام حوض
لباس: پسرها
لغات: این
مادر: دومرول صاحبعلی پسر پولاد فرزندانم
ماشین: سواری
ماندن: کودکان
مانع: این
ماه: شهریور بعد
ماهی: سرخ کوچولو
ماهیت: دستگاه
مبارک: خودکار
مبلغ: فوق
مجلس: شورا
محض: شنیدن
محمود: غزنوی
مدیر: دبستان
مرد: اذان‌گو خانه ریزه ماهیگیر
مردم: آذربایجان آن شهر عادی تبریز
مرگ: مادرش گاو
مضارع: استمراری
معلم: آگاه خوب دبستان‌های دل
مفرد: صیغه‌ی
ملخ: درشت
مملکت: پادشاه
مناسب: آن
مواد: منفجره
مورخان: ادبیات
مورد: نظر
میلیونر: آمریکایی
نارنج: حیدرعلی
نان: خالی خشک
نبودن: عریضه
نجوم: نو
نظر: اول
نظم: آقای
نمونه: این
نور: ماه فانوس
نوز: بلژیکی
نوک: بینیش سر
همقد: اولدوز
همه: جای
هوس: الک
ورد: مردک
وزنی: غیرعادی
وسط: راه
وضع: اجتماعی
وقت: خواب رفتن ناهار شب بیکار
پایین: اجتماع
پدر: بچه خویش دختر قاسم
پرورش: نوین
پسر: زیور وزیر وکیل پادشاه
پشت: خود سر قیرآت
پیش: آن‌ها ارباب حاجی حاجی‌قلی خود پادشاه یاشار
چرخ: ننه‌اش
چشم: دیدنشان بصیرت
چنگال: مشتی
چیز: بسیار بی گنده
کار: تعلیم مشکلی کسی
کتاب: آقای اول سرگذشت قرائت
کردن: همین گفتن آن‌ها تنبیه خاطره‌ی
کفش: پادشاه
کلاس: نهم چهارم
کلاغ: سیاهه
کمرگاه: او
کنونی: آذربایجان
گاو: زرد نر مشدی
گرم: صحبت
گرگ: خاکستری
گناه: زن
گوش: اولدوز
گوناگون: اجتماعی
نعل: اسب الاغ قاطر
نحوست: سیزده
طبق: این آن
دود: افیون
جزو: کار
سپهر: گردان
گول: چنان
خنک: دامنه‌های
سپید: قله‌های
آبی: تبریز
عادی: مردم باسواد
اطراف: یکی
سیرت: یکی
سوار: گاری
یوغ: کاسه‌لیسی
صورت: ظاهر
نمردن: گاوش
درختان: آنها
الاغ: مرده
انکار: مرگ
مسخ: انسان‌ها
برداشت: ویژه‌ی نویسنده
روستاییان: گرسنه
دیوار: روبه‌رو
روشنی: سیگار سیگارشان
یاد: چه
هق‌هق: گریه‌اش
وحشت‌انگیز: گرسنگی
مختلف: قصه
قصد: نویسنده
ره‌آورد: سفر
جمعیت: گرسنه
شهید: کربلا تشنه‌لب
گرماگرم: تعزیه
باد: گندیده
شاعری: خود
مال: دو
آمدن: من
خون‌بهای: یک
کارمند: فرهنگم
مثل: متل‌های
اسب: حسن‌بیگ کبود
هرزن: مرند
پیش: کیست
بار: اسب کدام
حمام: خرابه
دختر: شاه
کتاب: یادی
متل: شماره‌ی
گلیم: سنگین
پدربزرگ: پیرم
پری: شعر
زبان: حال
کتری: سیاه
مالیات: سرانه
تیر: خانه
درخت: زردآلو
ماه: روزه لطافت
وقت: دعواست چیدن
زن: ندار حاجی
گردن‌کلفت: نفهمی
تیغ: شریعت
اخلاق: فقیر
پابند: جهالت
سید: جوان پهلوان
شاه: مردان
غیرت: اسدالله
دست: خواهشت
عید: یک
آلت: تزویر
زور: ذکر
آدم: بیدار
آتش: سوزانت آه
روز: مرد
مسیح: زمانی
دل: مجروح
شوخ: ستمکاری پری‌چهره
امید: بهبود
ترک: راه ناله
قرار: ایستادن
دیدن: روی
نم: چشمم
کشور: سودا ملامت
دام: بلای
ذوق: کمال
جمال: لیلی
هجران: تو
جگر: هر
لب: لعلت
شراب: وصل لعل
ظلم: بی‌حساب
سرانجام: ظلم
عالم: معنا
چشم: مستت
وادی: طور
من: مهجور
برف: کدام
قربان: نام دست خالت
یاری: یک
بازی: ماهی‌ها
فراری: ایل‌ها
خرمن: گل
انار: شیرین
بار: خر
چاه: گودی
چنار: خال‌خالی
کشتی: سرنگون
فارسی: بخشی
جان: ناچارم
پهلوان: ندار
مجنون: دیوانه
یار: همه
چمن: مرند
فلک: نامرد
ترکی: آذربایجانی
حاجی: دیندار
عیب: دخترهای
";

/// Word: the next words it stands apart from («اولدوز خودش», «خوش اخلاق», «کتک کاری»)
const PART: &str = "
قنبر: کنارش
دهقانی: این
غاز: قدقدکنان
خیر: بابا آقا خانم جانم رفیق قربان
ممد: همه‌ش همه‌اش
ستم: بیزارم
خط: یاد بازی قولنامه
حق: دارد دارند دارم داری دارید داریم داشت داشتند ندارد ندارند ندارم نداری نداشت نداشتند
زندگی: مرا همه
جمالت: آذرستان
ماده: گوساله‌اش
آزادی: خواهان خواه خواهی
کتاب: خانه خانه‌ی خانه‌ها خانه‌های
صندوق: خانه
پدر: سگ بزرگ بزرگم بزرگش
مادر: بزرگ بزرگم بزرگش
دختر: عمو عمویم عمویش عموهای جان
پسر: عمو عمویم عمویش عموهای
پیر: مرد زن
زن: بابا بابام بابات بابای بابایش بابایم
زیر: زمین‌های
چشم: کوره غره‌ای غره
دور: دست
روز: افزون
رحیم: خان
حیدر: خان
بیوک: خان
ساری: خان
امیر: خیزی
عاشق: عباس
عزیز: علی
تیر: ماه
آذر: ماه شهر
مهر: ماه
ریش: سفید سفیدان سفیدها
مقدمه: چینی
زیارت: نامه نامه‌ی گاه
مرزبان: نامه
تقدیر: نامه نامه‌ها
دوره: گردی گرد
زور: پیسی
زجر: دیده دیده‌ی
نوع: دوستی دوست
آزاد: فکری
غصه: مرگ
دل: چسب
دست: نشانده نشانده‌ی خوش
یخ: بندان
وقت: گذرانی
برف: روبی
قالی: بافی باف
قمار: بازی باز
حقه: بازی باز
تاس: بازی
سخن: چینی رانی رانی‌ها چین
صابون: دزدی
دله: دزدی دزد
زباله: دانی دان
زبان: ریزی نفهم بسته بسته‌ی
کله: شقی شق
گردن: کلفت کلفتی
لقمه: نانی
نظر: گاه
شمشیر: ساز
زنگوله: منگوله
دلخوش: کنک کنکی
تن: پرور پروری
استخوان: دار
آتش: چرخانش چرخان
شاگرد: اول
نور: چشمی
امیدوار: کننده کننده‌ی
انشاء: نگاری
سوراخ: سنبه سنبه‌های
تکه: پاره پاره‌اش
پای: بند
پر: قیمتی اندوه
دده: کلاغه
دق: دلی
نیمه: جانی
تیله: بارانت
نا: امید امیدی
بخش: دکمه‌ی
دستگاه: پر رمزگذاری
دیگر: بی‌اجازه‌ی
سیستم: هیچ
سیم‌کارت: شما
صفحه‌کلیدی: شناخته‌شده
کانالی: شناخته‌شده
سیستمی: رایگان
سطحی: خنک
نشانه: خوانده
فایل: کلیک
اردک: ماهی
روز: به‌خیر بابا بیشتر کسی کلاغ کوراوغلو یاشار از
لحاف: گوش
کوکلس: کلان
یادی: از
آخر: تو من
آخرش: خود
آدم: خیال صلاحیت
آدمی: غریبم
آذر: قاضی
آزادی: خواه
آفتاب: غروب
آقا: تبریزی
آل: احمد
آماده: ایستاده
آینه: هائی هایی
آن‌طور: که
ابزار: ممکن
اجتماعی: اخلاقی
است: و که
استخوان: خرد لیس
اسماعیل: دیگ
اغلب: یک
الک: دولک
امتحانی: ۲۰
امر: کرد
انسان: دوست خود
اول: آخری بیان من
اکبر: خان
ایلخی: بان
اینور: آنور
اذان: شاد
ایستاده: آره
بابا: آتش‌چرخان تازه کلثوم
باغ: کشیک
باور: نکند
بخاری: پاک‌کن
بدنی: سخت
برج: پایین
برده: خوانده
برق: برق
بزرگ: این تو
بعد: سومی فانوس
بلند: بلند
بنابر: این
بنی: اسرائیل
به: هم
بهار: خودی
بهرام: کمی
بی: دینی
بیخ‌دیواری: بازی
بیش: بچه خاک
بیشتر: وقتها چاق
بیهوده: کاری
بیچاره: دختر روباه ماهیگیر
بینی: اش
بچه: بازی خرگوش دوست
تابستان: ایلان
تاجر: تلخون قد قوطی
تاری: وردی
تایی: داخل
تجربه: متکی
تخته: سنگ سنگی
ترا: صدراعظم
ترس: برت برش
ترکی: فارسی
تشنه: تشنه
تمام: نشدنی
تند: تند
توبیخ: نامه‌ها
توش: صورت
توله: سگ
تومانی: اضافه
تکه: نان پاره‌اش کاشی کاغذی گچ
جان: گذشته
جمع: کردن
جناب: سید
جور: چیزها
حاضر: شش
حرف: در هم
حق: با
حقیر: این
حلقه: فیلم
حیدر: بابای عمواوغلو
خاله: دیو
خانم: آهی ایمامزادا دستش دلش یک
خانه: قرق آب آن سیاه
خرده: ریز
خروار: خروار
خروس: بانگ
خزانه: دار
خواهر: دست
خورشید: خانم
خوش: آب اخلاق بین مشرب هیکل هیکلی
داد: خرابه
داداش: آب
داستان: از نویس
دانش: سرا سرای سرایی
دایه: او صبح
دختر: باز بیرون در دست‌بردار سر عروسی فهمیده لخت ناچار هر پشت این
دختری: آفتابه‌اش
دده: سیاه
درویش: رفیقی
درختی: میوه‌ای
دست: بر در دراز روی نگهدار کم کمی پیش میان
دسته: جمعی
دفعه: یادش
دل: خواه سرد سوز سوزی عاشق
دندان: گرفته
ده: خانه‌ای من
دور: دستی
دوری: از پلو
دوتایی: زیر
دومرول: خوشش
دیر: جواب
دیزی: فروش فروش‌ها
دیوانه: سر
دیگر: بس من شتر غلتید پسر گرگ چهارده
راست: راست راستکی
راستی: راستی مدرسه‌ها
راه: برادر
رد: خور
روباه: صلواتی مرا
رودخانه: یخ
روزی: درویشی روزگاری مادر پادشاه پسر دختر کچل
روشن: فکر فکری
ریشه: گسترد
زار: زار
زبان: باز
زحمت: قبول
زر: زرگر
زمان: در
زمین: فوقش مرکز یخ
زن: بابا بابات یک
زنی: تویش
زنده: باد
زود: زرگری
زودی: خودش
زیان: بخش
زیاد: پاپی‌اش پخته
زیادی: گرم
سابیله: میر
ساده: نویسی
سال: دوام با
سبز: رنگی
سخت: ابتدایی پیچیده ریاست
سخنگو: شما ما
سر: باز برید بلند خم دبیر در
سرد: سرد
سفید: سفید رنگی دیگر لندید
سلامت: باد
سله: انگور
سهل: انگاری
سو: ستم‌گری
سوراخ: سمبه‌های سنبه‌ها سوراخ
سوزن: سوراخ‌سوراخ
سوم: پسر
سیاهه: آن‌ها دفعه‌ی
سیب: زمینی زمینی‌ها
سینه: فشرد
شاه: اسماعیل عباس اسپرم
شاگرد: چه
شب: آدی تازه
شبی: دایی عنکبوت
شبانه: روز
شبانه‌روز: جشن
شلوغی: راه
شمع: روشن
شهر: خیلی پیش
شوخی: ات
شکار: باز برگشت
شیخ: محمد
شیرین: شیرین
شیشه: شکسته
صبح: پسر
صدا: درهشتی زودی
صدایی: از
صدی: نود
صمد: بهرنگی
طفلک: دختر
ظهر: در
عاقبت: روزی ننه‌اش
عروس: خانم
عصر: خسته دید
عقب: عقب
عمواوغلو: چراغ
غبار: روی
غزل: سرایان
فارسی: زبان
فاطمه: خانم خانمی شبانه
فرار: نکند
فرستاده: دیزی
فرسخ: راه
قایم: باشک
قدیم: کچلی
قربانت: اهل
قطار: در
قطره: آب خون
قهوه: خانه
قوچ: علی
قیز: خانم
لال: بازی
لحظه: مهلت
مادری: مهربان
ماهی: ریزه ریزه‌ها
مبارزه: جو
محکم: سر
محل: سگ
محمد: علی قلی
مختصر: این
مدرسه: دیواری
مرحله: پرت
مرحوم: دایی‌ام
مرد: خیلی
مرده: هرکی
مردم: آزاری مست
مردن: چه
مشت: مشت
مشق: عقب
ملک: علی
من: غریبه
مهدی: شریف
مهربان: از
می‌زد: فکری
نادر: شاه
نام: و
نامه: از
نامی: قیام
نجیب: زاده
نردبان: زودی
نظر: اغلب
نفر: زبان‌نفهم
نفس: زنان
نقطه: نظر
ننه: بزرگ بزرگم حیران خانوم
نوروز: دماغش
نوع: نامه‌ها
نویسنده: بی حقایق
نویسندگان: زنده
نگار: خانم
نیم: مشت
هم: مثل
همه: کاری
همه‌اش: تو
واقع: گذشته
ور: پلکید
ورجه: ورجه
وظیفه: اشتغال
وقت: لازم
پاپهن: خانم
پاک: ماتش
پر: آب
پری: خودش
پسر: باز برگشت سر عمو مالید
پسرجان: این
پشم: پاپیچ
پلو: مرغ
پول: جلو پرست
پولی: درباره‌ی
پی: در
پیش: از در کم
پینه: بسته‌شان
چارلی: چاپلین
چاه: بهار
چاپ: و
چایی: دم
چراغ: روشن
چشم: بسته
چیز: آرام یاد
کار: از برگشت بکند تمام رو
کارها: تنهایی
کارگر: دستمزد
کاری: بی
کاش: ماهیخوار
کبله: میرزا
کتاب: باز خواندن زیاد
کتک: کاری
کرد: شهر
کز: ما
کشک: سابی
کلاغه: اولدوز خنده‌ی خیلی
کلمه: حرف
کلید: دار
کم: تهران دو مورخان
کور: خوندی
کوچه: سربالا
کچل: باز حمزه مم‌سیاه کلاه یک
گذشته: گانشان
گران: بهای
گربه: دیگر
گرفتن: از
گرومب‌گرومب: صدا
گرگ: پا تاپ‌تاپ
گفته: گاو یک
گل: نازک‌تر نخواهد یک
گنده: گنده
گونه: هنری
گوش: خوابانید
گول: ممد
گویی: باز طویله
یواش: یواش
روشنفکر: بازی
دیوان: چاپ
بیل: استخری
حضرت: پنهان گرد دخیلتم
زیارتگاهی: نو
ضمن: دیگر
منتظر: بیرون
برد: طویله
حسن: خودش
قصه: وحشت‌آور این
جبار: هماغوش
تشنه‌لب: به
جماعت: دور
بامشاد: ۶۰
شله: گندم
نیمه: تاریک
قبل: از
کوه: از
بودن: انسانی
حق: قفل هم
سر: تا
میمون: مرا کلید
حسن‌بیگ: مرده نگه
رودی: سنگلاخ
کوچه‌باغ: دختری
کنج: کلاف
شیروان: عروس جوجه‌خروس‌ها
خلخال: سنگلاخ
سیاه: نردبانشان
جو: شیهه
کلوخ: نیندازند
هاپ: هاپان
دختر: قیزخاتون
کتان: تنگ
جنگل: سر
در: دره‌ی
دره: سر
کوچه: سر
رود: کبوتر
بیگ: فرش
تایش: شکسته
پسر: زایید آزاد
شاه: قالی زیاد
آب: شلپ
ده: سلیمان
کوه: خار پشته
شتر: کره‌شتر
جام: شکست
تخم‌مرغ: چهل
چاه: ماری
برگ: خاک
آسمان: هن‌هن‌کنان ستاره
سخنی: چند
گرگ: سرگرم
روز: کنار شعله‌ی
اوقات: تلخی
نفر: روستایی مستحق
دوغ: رویش
پلو: دنیا
مشت: کشمش
شهر: آتش
حاجی‌وکیل: نجاتمان
شبستر: وطن
غصه: پیاپی
قوری: زرد
نانوایی: آخر
آخر: مرا
بلبل: باز
بیهوده: بالای
سحر: چای
پناهت: فوری
فوری: تو
شریعت: خونش
وقاحت: کاری
نیاز: اخلاق
مردان: غیور
رحم: کن
شالاپ: شلوپ
پنجره: درز
حقوق: دشمنی
جهان: بیهوده
گردن: کج
دهقان: خوش
زمستان: برف
حیوان: عمر
احسان: شایسته‌ی
بدبخت: خودش
همه: شیوه‌ی حیران
شوهر: این
نازک: بند
خواندن: سهمی
آزادی: دشمنیم
شیطان: بی‌دین‌اند
ثروتمندان: مجلس
عشق: عالم بی‌قرارم
عاشق: دشوار ستم
ستم: کرده
خوبان: بدی
عمرم: فدای
صادق: منم
فلک: مرادم
سایه: پایمال
حیرت: مرا
فضیلت: مرا
دوران: گذشت
چشمم: دریایی
پری‌رویان: آدمی
مجنون: چشمه شوق
پروانه: ظلم
شمع: دل بی‌تابی
غم: زار
پایت: آب
سرو: آب
عقل: ملولم
جان: قربان
زحمت: کمال بسیار
نظر: روی
زیبایی: همتای
طاووس: خود
زیبایان: بی‌گمان
بودن: زحمت
فایده: نبر
زندگی: همه
عالم: تو
جلت: منگوله
دستم: علمی
باشد: غلط
بغداد: نخلستان‌ها
توت: قلاب
گل: چیدن
چپم: چشم
باده: قاتلم
مزه: قاتلم
غریبی: مرده
پرنده: قربان
بشقاب: سیب
نامرد: جوانمرد
عزرائیل: بدنام
شکارچی: مرا
مراددهنده: خداست
راه: دوختن
ابر: رقصید
خسته‌ام: رحم
ذکر: قصر
نخ: شکنجه‌اش
قاچ: خربزه خربزه‌ی هندوانه هندوانه‌ی
تاک: نگهدار
";

/// Names and words that never take the «-e»
const ALONE: &[&str] = &["اولدوز", "یاشار", "تلخون", "قیرآت", "پولاد", "انارخاتون", "کوراوغلو", "ممسیاه", "آلتین", "حلیمخان", "آنگاه", "لیکن", "باز", "ناچار"];
/// People of the tales, and the words that begin what they do («پادشاه باز امر کرد», «پیرزن دیگر چیزی نگفت»)
const PEOPLE: &[&str] = &["پادشاه", "پیرزن", "ماهیگیر", "درویش", "روباه", "دایه", "آسیابان", "کچل"];
const THEN: &[&str] = &["باز", "دیگر", "خود", "خودش", "فکری", "تا", "کسی", "هر", "تازه", "آخر", "اتاق", "اسبی", "اسلحه", "بگو", "بیهوش", "تیره", "داخل", "دختر", "دو", "دیگر", "راز", "زن", "غضبناک", "قشون",
    "مرا", "مو", "هیاهو", "پسری", "پهلویش", "پیشانی", "چهل", "چوب", "یادش", "یواشکی", "همهچیز", "خلق", "دخترش", "بچهای", "قوچ", "او", "ما"];

type Next = HashMap<&'static str, HashSet<&'static str>>;
fn table(t: &'static str) -> Next {
    // (a word may have several lines)
    let mut all = Next::new();
    for (w, n) in t.lines().filter_map(|l| l.split_once(": ")) {
        all.entry(w).or_default().extend(n.split(' '));
    }
    all
}
static JOINED: LazyLock<Next> = LazyLock::new(|| table(JOIN));
static APART: LazyLock<Next> = LazyLock::new(|| table(PART));
static GARBLED: LazyLock<HashMap<&str, Vec<(&str, &str)>>> = LazyLock::new(|| {
    let mut m: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
    for l in SLIPS.lines() {
        if let [w, wrong, right] = l.split(' ').collect::<Vec<_>>()[..] {
            m.entry(w).or_default().push((wrong, right));
        }
    }
    m
});

/// `cur` with the garbled beginning of `key` put right
fn slip(key: &str, cur: &str) -> Option<String> {
    let body = cur.strip_prefix('?').unwrap_or(cur);
    // («خواسته‌ای» is not «خواست‌های»)
    let (wrong, right) = GARBLED.get(key.replace('\u{200c}', "").as_str())?.iter().filter(|(_, r)| !(key.ends_with("ه\u{200c}ای") && r.ends_with("hAye"))).find(|(w, r)| {
        // («شاه سلیم» "SAhe1" has its «-e»; "SAhe" alone has a letter too many)
        if w.strip_suffix('e') == Some(r) && body.strip_suffix('1') == Some(w) {
            return false;
        }
        // (a listed sound that ends in 1 is a whole one)
        // («دسته دیگری» "daste1" lacks its «y»; «یک دسته گل» "daste" is right)
        if let Some(w) = w.strip_suffix('1') { body.trim_end_matches('1') == w && (body.ends_with('1') || key.ends_with('ی') || r.strip_suffix("ye1") != Some(w)) } else { body.starts_with(w) && !(r.starts_with(w) && body.starts_with(r)) }
    })?;
    let rest = if wrong.ends_with('1') { "" } else { &body[wrong.len()..] };
    // (a word that begins with a consonant has no «?» before it)
    let start = if cur.starts_with('?') && right.starts_with(['A', 'a', 'e', 'i', 'o', 'u']) { "?" } else { "" };
    let rest = if right.ends_with("eye") || right.ends_with("eye1") { rest.strip_prefix("ye").unwrap_or(rest) } else { rest };
    Some(format!("{start}{}{rest}", if wrong.ends_with('1') { *right } else { right.trim_end_matches('1') }))
}

/// Whether the word is joined to the next one: `Some(true)` it is, `Some(false)` it is not, `None` nothing is known
pub(super) fn joined_to(before: &str, key: &str, next: &str) -> Option<bool> {
    let flat = key.replace('\u{200c}', "");
    if next.is_empty() {
        return None;
    }
    // «دو روز بعد», «چند سال پیش ارباب…» counts; «روز بعد» is the next day
    let counted = NUMBERS.contains(&before) || matches!(before, "چند" | "چندین");
    if matches!(flat.as_str(), "روز" | "شب" | "هفته" | "ماه" | "سال" | "ساعت") && matches!(next, "بعد" | "پیش" | "تمام" | "بیشتر") && counted {
        return Some(false);
    }
    match flat.as_str() {
        "پیش" if matches!(before, "سال" | "ماه" | "روز" | "هفته" | "ساعت") => return Some(false),
        // «آن وقت من…», «هر وقت شاگرد…»
        "وقت" if matches!(before, "آن" | "هر" | "هیچ") => return Some(false),
        "خود" if before == "خودی" => return Some(false),
        // «آخر سر اژدها را کشت»: in the end
        "سر" if before == "آخر" => return Some(false),
        // «دور و بر خود»; «بر آتش»
        "پس" if next == "این" => return Some(before == "از"),
        // «کلاغ سیاهه گفت»: the black one, with no «-e» in speech
        "کلاغ" if next == "سیاهه" => return Some(false),
        // «نکند خود کوراوغلو باشد»: a verb is not joined
        "نکند" | "کند" => return Some(false),
        "منظور" if next == "این" => return Some(before == "به"),
        "درد" if next == "این" => return (before != "به").then_some(false),
        "در" if matches!(next, "نظر" | "نگاه" | "نگاهی" | "گوش" | "قابلمه" | "درس" | "زیر" | "کنیز" | "باره" | "باره\u{200c}ی") => return Some(false),
        "در" if before == "پشت" && next.starts_with("دانشگاه") || before == "از" && next == "خانه\u{200c}ای" => return Some(true),
        "گاه" if before == "هر" || matches!(next, "چنان" | "گداری" | "گاهی") => return Some(false),
        "بیراه" => return Some(false),
        // «یک دسته گل»: a bunch of flowers; «از ده درآمد یک جفت…»: came out
        "دسته" if before == "یک" && next == "گل" => return Some(false),
        "درآمد" if before == "ورجی" => return Some(false),
        // «در این صبر زرد شدم»; «صبر زرد» alone is the aloe
        "صبر" if next == "زرد" => return Some(before != "این"),
        // «صاد بهرنگی», «غین داود»: an initial, not «the S of …»
        "صاد" | "غین" | "سین" | "شین" | "جیم" | "کاف" | "قاف" | "میم" | "نون" | "عین" | "دال" | "لام" if before != "حرف" && !(flat == "عین" && next != "داود" && next != "دال") => return Some(false),
        // «همان دم تیغ شریعت خونش را می‌ریزد»: that very moment; «از دم تیغ گذراند»: the blade's edge
        "دم" if before == "همان" => return Some(false),
        // «سر تا سر جنگل فندق است»: from end to end
        "سر" if before == "تا" && matches!(next, "جنگل" | "درخت" | "میمون" | "دخترها") => return Some(false),
        _ => {}
    }
    // «تند تند خار می‌خورد»: a word said twice
    if key == next || key == before {
        return Some(false);
    }
    if ALONE.contains(&flat.as_str()) || PEOPLE.contains(&flat.as_str()) && THEN.contains(&next.replace('\u{200c}', "").as_str()) {
        return Some(false);
    }
    if APART.get(key).is_some_and(|n| n.contains(next)) {
        return Some(false);
    }
    JOINED.get(key).is_some_and(|n| n.contains(next)).then_some(true)
}

/// Two real readings that the word beside it decides
fn sense(before: &str, key: &str, next: &str, cur: &str) -> Option<String> {
    let bare = cur.trim_end_matches('1');
    let set = |p: &str| (bare != p).then(|| super::keep_ezafe(cur, p));
    match key {
        // «بگو والا می‌کشمت» (or else), «مقام والا» (high)
        // «مطلبی نوشت» (something, "matlabi"); «آقای مطلبی», «عباس مطلبی» is a name
        "مطلبی" if bare.starts_with("motallebi") && !matches!(before, "آقای" | "خانم" | "دکتر" | "مهندس" | "استاد" | "سرهنگ" | "مرحوم" | "حاج" | "حاجی" | "سید" | "جناب" | "سرکار"
            | "عباس" | "علی" | "رضا" | "محمد" | "احمد" | "حسن" | "حسین" | "مهدی" | "امیر" | "ابراهیم" | "اکبر" | "اصغر" | "محمود" | "مریم" | "زهرا" | "فاطمه") && !matches!(next, "گفت" | "افزود" | "گفته") => Some(cur.replacen("motalleb", "matlab", 1)),
        // «۳۰۰ گرم», «چند گرم»: the weight ("ram" and "garm" after a figure); «و...»: and so on
        "گرم" if matches!(bare, "garm" | "ram" | "germ" | "geram") && (NUMBERS.contains(&before) || before.ends_with(|c: char| c.is_numeric())) => (cur != "geram").then(|| "geram".into()),
        "و" if bare == "vA" => Some("va".into()),
        "والا" if bare.starts_with("vAlA") && !next.is_empty() && !matches!(before, "و" | "مقام" | "حضرت" | "جناب" | "ارزش" | "هدف" | "جایگاه" | "انسان" | "بسیار" | "شأن" | "ارزشی" | "مقامی" | "هدفی") && !matches!(next, "و" | "مقام" | "گهر" | "تبار" | "حضرت" | "است" | "بود" | "ترین") => set("va?ellA"),
        // «لباسش را کند», «از بر کند» (learn by heart)
        "کند" if bare == "kanad" => set(if before == "بر" { "konad" } else { "kand" }),
        "کند" if bare == "kand" && matches!(before, "پر" | "بر") => set("konad"),
        // «سیاره روی این مسیر»: on; «پیاده روی»: walking
        "روی" if bare == "ravi" && !matches!(before, "پیاده" | "پیش" | "زیاده" | "تند" | "کند" | "کج" | "دنباله" | "میانه" | "می" | "نمی") => Some("ruye1".into()),
        // «گوشه‌ای کز می‌کنیم», «بوی کز»; «کز ما» is «که از ما»
        // «مثل متل‌های فارسی»: like them, not a proverb
        "مثل" if bare == "masal" && next.starts_with("متل") => Some("mesle1".into()),
        "پهن" if bare == "pehen" && (next == key || before == key) => set("pahn"),
        // «نیزه به رانش فرو رفت»: his thigh; «به تنش»: his body, not a tension
        "رانش" if before == "به" && next == "فرو" => set("rAnaS"),
        "تنش" if bare == "taneS" && matches!(before, "به" | "باید") => set("tanaS"),
        // «عالم را از جا می‌کند», «جان عالمی»: the world, not the scholar
        "عالم" if bare == "?Alem" && (next == "معنا" || next == "را" && matches!(before, "" | "عشق")) => set("?Alam"),
        "عالمی" if before == "جان" => set("?Alami"),
        // «رویم را بگردان»: my face
        "رویم" if bare == "ravim" && !matches!(before, "که" | "تا" | "باید" | "می" | "نمی") => set("ruyam"),
        "پست" if bare == "post" && matches!(before, "آن" | "نظر") => set("past"),
        // «پدر مرد و دختر پریشان شد»: died; «مرد که چادر به سر نینداخته»: the man
        "مرد" if bare == "mard" && before == "پدر" && next == "و" => set("mord"),
        "مرد" if bare == "mord" && before.is_empty() && next == "که" => set("mard"),
        // «های و هوی شکم‌ها»
        "های" if next == "و" => (cur != "hAy").then(|| "hAy".into()),
        "هوی" if before == "و" => set("huy"),
        "بستان" if bare == "besetAn" && before == "و" => set("bostAn"),
        "بت" if bare == "bet" && before == "ای" => set("bot"),
        "مهر" if bare == "mohr" && matches!(next, "نداری" | "ندارد" | "ندارم") => set("mehr"),
        // «ترک راه», «ترک ناله», «فرمان ترک بده»: leaving it, not a crack nor a Turk
        "ترک" if matches!(bare, "tarak" | "tork" | "tarake" | "torke") && (matches!(next, "راه" | "ناله") || before == "فرمان") => Some(if before == "فرمان" { "tark" } else { "tarke1" }.into()),
        // «انتظارم نماند»: was not left
        "نماند" if bare == "namAnad" && next.is_empty() && matches!(before, "اعتبارم" | "انتظارم" | "اختیارم" | "دنیا") => set("namAnd"),
        // «در دم گاومیش را برد», «در یک دم مسلمان می‌کند»: in a moment
        "دم" if bare == "dome" && (before == "یک" || before == "در" && next == "گاومیش") => Some("dam".into()),
        // «به عاشقان کمتر جور کن»: be less cruel
        "جور" if bare == "jur" && before == "کمتر" && next == "کن" => set("jor"),
        // «تکلیف محال»: impossible; «محال هشترود»: a district
        "محال" if bare == "mahAl" && (matches!(before, "تکلیف" | "امر" | "کار" | "خیال" | "آرزوی") || matches!(next, "است" | "بود" | "می\u{200c}شود")) => set("mohAl"),
        "علمی" if before == "دستم" => (cur != "?alami").then(|| "?alami".into()),
        // (not «عکس مرا بکشند»: draw, nor «که بکشندش بیرون»: pull)
        "بکشند" if bare == "bekeSand" && before == "مرا" && next == "به" => set("bekoSand"),
        "بکشندش" if bare == "bekeSandaS" && before == "که" && next.is_empty() => set("bekoSandaS"),
        // «گل مو»: the vine's flower
        "مو" if bare == "mu" && before == "گل" => (cur != "mo").then(|| "mo".into()),
        "بره" if bare == "bere" && next == "قربان" => set("barre"),
        "مه" if bare == "mah" && next == "و" => set("meh"),
        "پر" if bare == "par" && before == "تویش" => set("por"),
        // («در سر کویت»: your lane; else the country)
        "کویت" => set(if before == "سر" { "kuyat" } else { "koveyt" }),
        "کز" if bare == "kaz" && (!before.is_empty() || next.starts_with("کرد") || next.starts_with("می")) => set("kez"),
        "برید" if bare == "berid" && matches!(before, "سرمو" | "سرم" | "سرش" | "را" | "رو" | "برف") => set("borid"),
        "دم" if bare == "dom" && (next.starts_with("گرفت") || next == "از" && matches!(before, "ستارخان" | "می") || before == "یک") => set("dam"),
        "نه" if bare == "noh" && matches!(next, "کاری" | "چیزی" | "کسی") => set("na"),
        // «بهت مهلت می‌دهم»: to you; «با بهت نگاه کرد»: astonishment
        "بهت" if bare == "boht" && (matches!(next, "مهلت" | "بگویم" | "بگم" | "گفتم" | "بدهم" | "بدم") || next.starts_with("می\u{200c}")) => set("behet"),
        // «دور تا دورش»: around it; «از دورش»: from afar
        "دورش" if bare == "dureS" && before == "تا" => set("doraS"),
        // «پا بدو گذاشت», «یکی بدو می‌کردند»; «بدو بیا»: run
        "بدو" if bare == "bodo" && matches!(before, "پا" | "یکی") => set("bedo"),
        // «دنیا به رویت بخندد»: your face; «رویت هلال»: the sighting
        "رویت" if matches!(bare, "ro?yat" | "ro?yate") && !matches!(before, "قابل" | "غیرقابل" | "حق" | "روز" | "مورد") && !matches!(next, "هلال" | "ماه" | "شد" | "شده" | "کرد" | "کردند" | "می\u{200c}شود" | "است") => Some("ruyat".into()),
        // «گاو ماده» (she-), «ماده سگ»; «ماده ۲۰», «ریشه یا ماده», «تکامل ماده»: matter, an article
        "ماده" | "ماده\u{200c}ی" if bare.starts_with("mAde") && !matches!(before, "گاو" | "شیر" | "سگ" | "خر" | "گرگ" | "آهو" | "نر" | "بز" | "گربه" | "اسب" | "شتر" | "حیوان" | "پرنده" | "ماهی" | "جنس" | "روباه" | "میمون" | "مرغ" | "کبوتر" | "پلنگ" | "ببر" | "خرس")
            && !matches!(next, "سگ" | "سگ\u{200c}ها" | "گاو" | "شیر" | "خر" | "گرگ" | "آهو" | "بز" | "ببر" | "پلنگ" | "خوک" | "الاغ" | "شتر" | "گربه" | "روباه") && !(before == "و" && next.is_empty()) => Some(cur.replacen("mAde", "mAdde", 1)),
        // «خم بشه صدام بریده»: my voice, not the name
        "صدام" if bare == "saddAm" && matches!(next, "بریده" | "گرفته" | "گرفت" | "می\u{200c}لرزید" | "رو" | "را" | "درنمیاد" | "کرد" | "کن" | "می\u{200c}کنی" | "می\u{200c}زنه" | "به") => set("sedAm"),
        // «نوبت تست»: it is your turn; «تست هوش»: a test
        "تست" if bare == "test" && matches!(before, "مال" | "نوبت" | "خانه\u{200c}ی" | "آن" | "برای" | "حق" | "کار") && next.is_empty() => set("tost"),
        // «دو تا کرۀ کوچک»: foals; «کرۀ زمین»: the globe
        "کرۀ" | "کره\u{200c}ی" if bare == "kareye" && matches!(next, "زمین" | "ماه" | "مریخ" | "خاکی" | "خاک" | "شمالی" | "جنوبی" | "آسمان") => Some("koreye1".into()),
        "کرۀ" if bare == "kareye" => Some("korreye1".into()),
        "شی" if bare == "Seye" && before == "گوربگور" => Some("Si".into()),
        "هاروی" => (cur != "hArvi").then(|| "hArvi".into()),
        // «مبلغ فوق»: the sum; «مبلغ محبت و نوع‌دوستی»: a preacher of it
        "مبلغ" if bare == "moballeq" && matches!(next, "فوق" | "را" | "پول") => set("mablaq"),
        "مبلغ" if next == "محبت" => set("moballeq"),
        // «خاتم مهر سلیمان»: Solomon's seal; «سعادت درش جمع شده»: in it, not a door
        "مهر" if before == "خاتم" => set("mohr"),
        // «محتوی کتاب‌های درسی»: the contents (محتوا), not «containing»
        "محتوی" if next.starts_with("کتاب") => (cur != "mohtavAye1").then(|| "mohtavAye1".into()),
        // «محتوی و شکل», «با محتوی مطابقت دارد»: the same word, spelled as in old books
        "محتوی" if next.is_empty() || matches!(next, "و" | "است" | "یا" | "را") || matches!(before, "با" | "به" | "در" | "از" | "بر") && matches!(next, "مطابقت" | "هماهنگ" | "تطابق" | "منطبق") => set("mohtavA"),
        // «سوسیال دموکرات»: nothing is joined to the first half
        "سوسیال" => (cur != "sosiyAl").then(|| "sosiyAl".into()),
        // «صرف خرید ماشین آلات می‌گردد»: spent on it, not merely it («به صرف خرید»)
        "صرف" if bare.starts_with("serf") && !matches!(before, "به" | "با" | "" | "بحث") && matches!(next, "خرید" | "تهیه" | "تهیه\u{200c}ی" | "ساخت" | "ساختن" | "پرداخت" | "هزینه\u{200c}ی" | "هزینه\u{200c}های" | "مخارج" | "نگهداری" | "تأمین" | "تامین" | "خواندن" | "نوشتن" | "آموزش" | "امور") => set("sarfe1"),
        "درش" if next == "جمع" => set("daraS"),
        "ته" if next == "و" && bare == "tahe" => Some("tah".into()),
        "کرد" if bare == "kord" && matches!(before, "بود" | "امر") => Some("kard".into()),
        "بش" if bare == "baS" => set("beS"),
        "مسلمی" if bare == "moslemi" && matches!(before, "حقایق" | "حقیقت" | "امر" | "اصول") => set("mosallami"),
        "شدید" if bare == "Sodid" && (matches!(before, "احتیاج" | "نیاز" | "علاقه\u{200c}ی" | "میل") || next == "علیه") => set("Sadid"),
        "گردی" if bare == "gerdi" && next == "به" => set("gardi"),
        "بیاد" if next.starts_with("می\u{200c}آور") || next.starts_with("آور") => set("beyAd"),
        "گری" if bare == "ger" || bare == "gery" => set("gari"),
        "پست" if bare == "post" && (next == "و" && !matches!(before, "اداره" | "اداره\u{200c}ی" | "صندوق" | "به") || next.starts_with("حقه") || before == "هدف") => set("past"),
        "جستند" if before == "بیرون" => set("jastand"),
        "جستند" if before == "سود" => set("jostand"),
        "رویش" if bare == "ruyeS" && !matches!(before, "وقت" | "قدرت" | "فصل" | "برای" | "از") && next != "و" => set("ruyaS"),
        "علم\u{200c}های" if bare.starts_with("elmhA") || bare.starts_with("?elmhA") => matches!(next, "افراشته\u{200c}اش" | "سیاه" | "عزا").then(|| "?alamhAye1".into()),
        "نمی\u{200c}کند" | "می\u{200c}کند" => None,
        // «توی زندگیش» tuy, «با صدای بلند» sedAy: the «-e» is part of the word here
        "توی" | "صدای" | "هوای" | "لای" | "بوی" | "آقای" | "تماشای" | "کوچولوی" | "دعای" | "دخترهای" if !next.is_empty() && cur.ends_with('y') && !(key == "لای" && (before == "و" || matches!(next, "و" | "را" | "شد" | "شده" | "است" | "بود" | "شود" | "می‌شود" | "کرد"))) && !(key == "بوی" && next == "و") => Some(format!("{cur}e1")),
        _ => None,
    }
}

/// An ending that is written with its half-space has one sound: «خانه‌ای» "xAneyi", «دسته‌ی» "dasteye", «سال‌ها» "sAlhA",
/// «روش‌های» "raveShAye". The model now and then says another («خانه‌ای» as «خانه‌های»).
fn ending(key: &str, cur: &str) -> Option<String> {
    let (bare, mark) = cur.strip_suffix('1').map_or((cur, ""), |b| (b, "1"));
    let cut = |ends: &[&str]| ends.iter().find_map(|e| bare.strip_suffix(e)).filter(|b| b.len() > 1).map(str::to_string);
    let new = if key.ends_with("ه\u{200c}ای") || key.ends_with("ه\u{200c}یی") {
        if let Some(b) = bare.strip_suffix("eei") {
            return Some(format!("{b}eyi"));
        }
        if ["eyi", "ei", "e?i", "hi"].iter().any(|e| bare.ends_with(e)) && !bare.ends_with("ehi") {
            // (one house, some house: nothing is joined to it)
            return (!mark.is_empty()).then(|| bare.to_string());
        }
        return Some(format!("{}eyi", cut(&["hAye", "ehi", "e?iye", "eiye", "eye", "ee", "e"])?));
    } else if key.ends_with("ه\u{200c}ی") {
        if let Some(b) = bare.strip_suffix("eyiye") {
            return Some(format!("{b}eye1"));
        }
        if bare.ends_with("hiye") {
            return cut(&["ye"]);
        }
        // (not «راه‌ی», «کوه‌ی»: their «ه» is said)
        if bare.ends_with("eye") || bare.ends_with("eyi") || !bare.ends_with('e') && !bare.ends_with("ey") || bare.ends_with("he") || bare.ends_with("hye") {
            return None;
        }
        return Some(format!("{}eye1", cut(&["ey", "e"])?));
    } else if key.ends_with("\u{200c}ها") {
        if bare.ends_with("hAye") { return cut(&["ye"]); }
        if bare.ends_with("hA") || !bare.ends_with('A') { return None; }
        format!("{}hA", cut(&["A"])?)
    } else if key.ends_with("\u{200c}های") {
        if bare.ends_with("hAye") || !bare.ends_with("Aye") { return None; }
        format!("{}hAye", cut(&["Aye"])?)
    } else if key.ends_with("ه\u{200c}ن") {
        // («زحمت کشیده‌ن», as it is spoken)
        format!("{}an", cut(&["en", "e"])?)
    } else if mark.is_empty() && (key.ends_with("اه") || key.ends_with("وه")) {
        // («پادشاه دید»: an «-e» the model says without joining anything)
        format!("{}h", cut(&["he"])?)
    } else {
        return None;
    };
    Some(new + mark)
}

/// The last word on a word's sound (`before`, `next`: its neighbours in the same clause)
pub(super) fn last(before: &str, key: &str, next: &str, cur: &str) -> Option<String> {
    let end = ending(key, cur);
    let cur = end.as_deref().unwrap_or(cur);
    let fixed = sense(before, key, next, cur).or_else(|| slip(key, cur)).or(end.clone());
    let cur = fixed.as_deref().unwrap_or(cur);
    let done = match joined_to(before, key, next) {
        Some(true) if !cur.ends_with('1') => {
            let p = listed(key, cur).unwrap_or_else(|| cur.to_string());
            // (a phrase of the list has the sound of its «-e» already, without the mark)
            let tail = if p.ends_with('e') && !key.ends_with('ه') || p.ends_with("he") && !key.ends_with("هه") { "1" } else if p.ends_with(['A', 'e', 'i', 'o', 'u']) { "ye1" } else { "e1" };
            Some(format!("{p}{tail}"))
        }
        Some(false) if cur.ends_with('1') => {
            let p = no_ezafe(key, cur);
            Some(listed(key, &p).unwrap_or(p))
        }
        _ => None,
    };
    done.or(fixed)
}

/// The words right before and after `i` in the same clause
pub(super) fn neighbours(words: &[String], i: usize) -> (String, String) {
    let stop = |k: usize| words[k].ends_with(['.', '،', '؛', ':', '!', '؟', '?', ',', '…', ')', '»']);
    // (a figure stands as it is written)
    let at = |k: usize| Some(core(&words[k]).trim_end_matches('\u{0650}').to_string()).filter(|w| !w.is_empty()).unwrap_or_else(|| words[k].trim_matches(|c: char| !c.is_alphanumeric()).to_string());
    (if i > 0 && !stop(i - 1) { at(i - 1) } else { String::new() }, if i + 1 < words.len() && !stop(i) { at(i + 1) } else { String::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_garbled_word_is_put_right_and_a_right_one_stays() {
        assert_eq!(slip("پنجره", "panjere1").as_deref(), Some("panjare1"));
        assert_eq!(slip("پنجره", "panjareye1"), None);
        assert_eq!(slip("آلتین", "?Alatin").as_deref(), Some("?Altin"));
        assert_eq!(slip("نشسته‌اند", "naSosteand").as_deref(), Some("neSasteand"));
        assert_eq!(slip("حس", "hess").as_deref(), Some("hes"));
        assert_eq!(slip("حس", "hes"), None);
        assert_eq!(slip("دسته", "daste1").as_deref(), Some("dasteye1"));
        assert_eq!(slip("دسته", "daste"), None);
        assert_eq!(slip("صفحه\u{200c}ی", "safhe").as_deref(), Some("safheye1"));
        // no line may undo another, nor touch the right sound of its own word
        for (w, list) in GARBLED.iter() {
            for (_, right) in list {
                assert_eq!(slip(w, right), None, "{w} {right}");
            }
        }
    }

    #[test]
    fn an_ending_with_its_half_space_has_one_sound() {
        for (word, heard, right) in [
            ("خانه~ای", "xAnhAye1", "xAneyi"),
            ("خانه~ای", "xAnhAye", "xAneyi"),
            ("گرفته~ای", "gerefteei", "gerefteyi"),
            ("چشمه~ای", "CeSmehi", "CeSmeyi"),
            ("برداشته~ای", "bardAStee", "bardASteyi"),
            ("صندوقخانه~ی", "sandoqxAneyiye1", "sandoqxAneye1"),
            ("دسته~ی", "daste", "dasteye1"),
            ("راه~ی", "rAhe1", "rAhe1"),
            ("راه~ی", "rAhiye1", "rAhi"),
            ("افسانه~ای", "?afsAne?iye1", "?afsAneyi"),
            ("سال~ها", "sAlhAye1", "sAlhA"),
            ("فروش~ها", "foruSA", "foruShA"),
            ("بعضی~ها", "ba?zi", "ba?zi"),
            ("روش~های", "raveSAye1", "raveShAye1"),
            ("سال~های", "sAlhAye1", "sAlhAye1"),
            ("چاره~یی", "CAre", "CAreyi"),
            ("کشیده~ن", "keSiden", "keSidan"),
            ("پادشاه", "pAdeSAhe", "pAdeSAh"),
            ("پادشاه", "pAdeSAhe1", "pAdeSAhe1"),
            ("راه", "rAh", "rAh"),
        ] {
            let word = word.replace('~', "\u{200c}");
            assert_eq!(ending(&word, heard).unwrap_or_else(|| heard.to_string()), right, "{word} {heard}");
        }
    }

    #[test]
    fn the_e_joins_only_what_belongs_together() {
        let say = |b: &str, w: &str, n: &str, p: &str| last(b, w, n, p).unwrap_or_else(|| p.to_string());
        assert_eq!(say("به", "دختر", "پادشاه", "doxtar"), "doxtare1");
        assert_eq!(say("", "پادشاه", "باز", "pAdSAhe1"), "pAdeSAh");
        assert_eq!(say("دو", "روز", "بعد", "ruze1"), "ruz");
        assert_eq!(say("", "روز", "بعد", "ruz"), "ruze1");
        assert_eq!(say("آخر", "سر", "اژدها", "sare1"), "sar");
        assert_eq!(say("از", "سر", "اژدها", "sar"), "sare1");
        assert_eq!(say("", "جلو", "دکان", "jelo"), "jeloye1");
        // («ه» that is said: «راه», «ته»)
        assert_eq!(say("با", "راه", "حل", "rAhe"), "rAhe1");
        assert_eq!(say("شن‌های", "ته", "آب", "tah"), "tahe1");
        assert_eq!(say("معلم", "خوش", "اخلاق", "xoSe1"), "xoS");
        for (w, n) in JOINED.iter() {
            assert!(APART.get(w).is_none_or(|a| a.is_disjoint(n)), "{w} in both lists");
        }
    }
}

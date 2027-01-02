package org.khana.reader.ui

import android.app.AlertDialog
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Typeface
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import java.io.File
import org.khana.reader.Server

/**
 * Pure native Kotlin dialogs for:
 *  - «راهنما» (Security, privacy, GrapheneOS, and full Ketab Khan usage guide with listen-aloud)
 *  - «درباره‌ی کتاب‌خوان» (Mission, contact, Telegram, offline updates & APK signing fingerprint)
 *  - «چند کلمه از اولدوز» (Blackboard excerpt from Samad Behrangi with zoom & listen-aloud)
 */
internal object GuideAndAboutDialogs {

    private const val SIGNING_FINGERPRINT =
        "EA5A BD6B BAAC 8DEB 50DF CAF1 4F71 0D02 7E50 0214 C384 9800 F122 7942 9074 950F"
    private const val CONTACT_EMAIL = "Resistance2026@protonmail.com"
    private const val TELEGRAM_CHANNEL = "https://t.me/ketabkhan2027"
    private const val RELEASES_URL = "https://github.com/Staysafe2022/ketabkhan/releases"

    private data class ExpandableNote(
        val summary: String,
        val paragraphs: List<String>,
        val copyLabel: String? = null,
        val copyValue: String? = null,
    )

    private data class GuideCard(
        val title: String,
        val paragraphs: List<String>,
        val extras: List<ExpandableNote> = emptyList(),
    ) {
        fun spokenText(): String = buildString {
            append(title).append(".\n")
            for (p in paragraphs) append(p).append("\n")
            for (ex in extras) {
                append(ex.summary).append("\n")
                for (ep in ex.paragraphs) append(ep).append("\n")
            }
        }.trim()
    }

    private val SAFETY_CARDS: List<GuideCard> = listOf(
        GuideCard(
            "پنج کار مهم",
            listOf(
                "۱. کتاب هیچ‌وقت برنامه نیست. فایلی را که آخر نامش apk یا exe است به جای کتاب باز نکنید.",
                "۲. گوشی و برنامه‌ها را زود به‌روز کنید. هر به‌روزرسانی راه‌های نفوذی را می‌بندد.",
                "۳. رمز بگذارید. هم برای گوشی، هم برای کتاب‌خوان (در تنظیمات، بخش «امنیت»).",
                "۴. کتاب‌خوان را از صفحه‌ی رسمی‌اش در GitHub بگیرید. فایلی که از جای دیگری آمده شاید دست‌کاری شده باشد.",
                "۵. حرف مهم را با تماس و پیامک معمولی نزنید. از Signal استفاده کنید و به جاهای حساس گوشی نبرید.",
            ),
        ),
        GuideCard(
            "فایل‌های جعلی",
            listOf(
                "برنامه‌ی جاسوسی را گاهی با نام کتاب، عکس یا سند می‌فرستند؛ مثل book.pdf.apk.",
                "• فایلی را که انتظارش را نداشتید باز نکنید، حتی اگر از طرف یک دوست آمده باشد.",
                "• اگر برای گرفتن کتاب از شما خواستند برنامه‌ای نصب کنید یا اجازه‌ای بدهید، قبول نکنید.",
                "• رمزتان را در صفحه‌ای که از یک پیوند باز شده است ننویسید.",
            ),
        ),
        GuideCard(
            "دانلودِ امنِ کتاب و کتاب‌خوان",
            listOf(
                "کتاب را از سایت یا کانالی شناخته‌شده بگیرید. فایل کتاب معمولاً PDF، EPUB، Word یا TXT است.",
                "اگر GitHub فیلتر است و کتاب‌خوان را از جای دیگری گرفته‌اید، پیش از نصب بررسی کنید که دست‌کاری نشده باشد.",
            ),
            listOf(
                ExpandableNote(
                    "چطور فایل کتاب‌خوان را بررسی کنم؟",
                    listOf(
                        "• اگر کتاب‌خوان را از قبل دارید، نسخه‌ی تازه را روی همان نصب کنید. اندروید فایلی را که با کلید دیگری امضا شده باشد نصب نمی‌کند («نصب نشد» یا «تداخل»)؛ آن فایل را پاک کنید.",
                        "• اثر انگشت امضای همه‌ی نسخه‌های اندروید همین است:\n$SIGNING_FINGERPRINT\nبا برنامه‌ای مثل App Manager (از F-Droid) می‌توانید امضای فایل را با آن مقایسه کنید.",
                        "• کد SHA-256: در صفحه‌ی دانلود، فایل SHA256SUMS.txt را باز کنید و با برنامه‌ای مثل Hash Checker کد فایل خودتان را ببینید. اگر با کدِ کنار نام همان فایل یکی نبود، نصبش نکنید.",
                        "• روی کامپیوتر (به جای FILE نام فایل را بنویسید): ویندوز: certutil -hashfile FILE SHA256 · مک: shasum -a 256 FILE · ترموکس: sha256sum FILE",
                    ),
                    copyLabel = "کپی اثر انگشت امضا",
                    copyValue = SIGNING_FINGERPRINT,
                ),
            ),
        ),
        GuideCard(
            "به‌روزرسانی و بازنشانی سالانه",
            listOf(
                "به‌روزرسانی را عقب نیندازید: پس از انتشارش، ایرادهای نسخه‌ی قبلی برای هکرها هم آشکار می‌شود.",
                "دست‌کم سالی یک بار، پس از گرفتن نسخه‌ی پشتیبان از عکس‌ها و فایل‌های مهم، گوشی را به حالت کارخانه برگردانید (Factory reset). این کار بیشتر برنامه‌های جاسوسیِ پنهان را پاک می‌کند.",
            ),
        ),
        GuideCard(
            "کتاب‌خوان از شما چه محافظتی می‌کند",
            listOf(
                "• اجازه‌ی اینترنت ندارد: کتاب و صدا به هیچ‌جا فرستاده نمی‌شود.",
                "• کد داخل PDF را اجرا نمی‌کند و نمای PDF در سندباکس مجزا باز می‌شود.",
                "• برنامه‌های دیگر بی‌اجازه‌ی شما از صفحه‌اش عکس یا فیلم نمی‌گیرند.",
                "• با «قفل برنامه»، تنظیمات، ویرایش‌ها و یادداشت‌ها رمزگذاری می‌شوند.",
                "• نام کتاب‌ها را نگه نمی‌دارد، مگر در «کتاب‌های اخیر»، «فهرست شنیدن»، نشانه و یادداشت.",
                "• میکروفون فقط با شروع ضبط یا تمرین به دست خودتان روشن می‌شود.",
                "این کار جلوی بسیاری از خطرها را می‌گیرد، ولی هیچ برنامه‌ای بی‌نقص نیست.",
            ),
        ),
        GuideCard(
            "آنچه از دست کتاب‌خوان برنمی‌آید",
            listOf(
                "• اگر خودِ گوشی آلوده باشد، هیچ برنامه‌ای نمی‌تواند کاملاً از شما محافظت کند.",
                "• صفحه‌کلید هر چه را می‌نویسید می‌بیند؛ از صفحه‌کلیدی شناخته‌شده استفاده کنید.",
                "• فایل‌های کتاب، PDF و MP3 در پوشه‌های دستگاه رمزگذاری نمی‌شوند و برنامه‌های دیگر می‌توانند آن‌ها را ببینند.",
            ),
            listOf(
                ExpandableNote(
                    "سایت، تلگرام و VPN چه می‌بینند؟",
                    listOf(
                        "• سایت می‌داند چه فایلی گرفته‌اید و نشانی اینترنتی شما (IP) را می‌بیند؛ از روی آن معمولاً شهر و شرکت اینترنت شما معلوم می‌شود.",
                        "• تلگرام، حساب و IP شما را می‌شناسد؛ صاحب کانال نمی‌بیند چه کسی فایل را گرفته است.",
                        "• VPN نشانی شما را از سایت پنهان می‌کند، ولی شرکتِ VPN آن را می‌بیند.",
                        "• متنی که کپی می‌کنید مدتی در حافظه‌ی کپی گوشی می‌ماند؛ کتاب‌خوان پس از یک دقیقه و نیم آن را پاک می‌کند.",
                    ),
                ),
            ),
        ),
        GuideCard(
            "سیم‌کارت و شرکت تلفن همراه چه می‌بینند",
            listOf(
                "تا وقتی گوشی به شبکه وصل است، شرکت سیم‌کارت این‌ها را می‌بیند:",
                "• به چه کسی، کی و چه مدت زنگ می‌زنید، و متن پیامک‌های معمولی.",
                "• جای تقریبی شما، حتی وقتی تماس نمی‌گیرید.",
                "• شناسه‌ی خودِ گوشی (IMEI)؛ پس عوض کردن سیم‌کارت شما را ناشناس نمی‌کند.",
                "متن پیام‌های برنامه‌ای با رمزگذاری سرتاسری، مثل Signal، را نمی‌بیند.",
            ),
            listOf(
                ExpandableNote(
                    "آیا حالت پرواز کافی است؟",
                    listOf(
                        "دکل‌ها در این مدت گوشی را نمی‌بینند، ولی شرکت می‌داند پیش از آن کجا بوده‌اید و کجا دوباره وصل شده‌اید. Wi-Fi و بلوتوث را جداگانه خاموش کنید.",
                        "برنامه‌ها ممکن است جای شما را با GPS ثبت کنند و بعداً بفرستند، و در گوشیِ آلوده، حالت پرواز شاید فقط روشن به نظر برسد. مطمئن‌ترین کار این است که گوشی را به جای حساس نبرید.",
                    ),
                ),
            ),
        ),
        GuideCard(
            "برنامه‌ها و حریم خصوصی شما",
            listOf(
                "بسیاری از برنامه‌ها اطلاعات شما را جمع می‌کنند: مخاطبان، موقعیت مکانی، عکس‌ها و آنچه می‌خوانید.",
                "برنامه‌ای را که لازم ندارید نصب نکنید. اجازه‌ای را که به کارِ برنامه ربطی ندارد ندهید، و برنامه‌های متن‌باز و بی‌تبلیغ را ترجیح دهید.",
            ),
        ),
        GuideCard(
            "هوش مصنوعی را امن‌تر به کار ببرید",
            listOf(
                "هر چه در چت‌باتِ آنلاین می‌نویسید به سرورهای سازنده‌اش می‌رود و ممکن است نگه داشته یا خوانده شود.",
                "• نام، نشانی، کد ملی، رمز، اطلاعات بانکی و عکس مدارک را وارد نکنید.",
                "• در تنظیماتش، استفاده از گفت‌وگوها برای آموزش را خاموش کنید.",
                "• پاسخ درباره‌ی سلامت، قانون و پول را از منبع معتبر بررسی کنید.",
                "• اگر صدایی آشنا پول یا رمز خواست، قطع کنید و خودتان زنگ بزنید؛ شاید ساختگی باشد.",
                "صدا و ترجمه‌ی کتاب‌خوان روی خودِ دستگاه شما ساخته می‌شوند.",
            ),
        ),
        GuideCard(
            "اگر گوشی قدیمی دارید",
            listOf(
                "گوشی‌ای که دیگر به‌روزرسانی امنیتی نمی‌گیرد امنیت کمتری دارد. این کارها کمک می‌کند:",
                "• برنامه‌هایی را که لازم ندارید پاک کنید و بقیه را، همراه با مرورگر، به‌روز نگه دارید.",
                "• رمز بگذارید، و بلوتوث، NFC و موقعیت مکانی را وقتی لازم ندارید خاموش کنید.",
                "• گوشی را روت نکنید و برنامه‌ی ناشناس نصب نکنید.",
                "• کارهای حساس، مثل بانک، را اگر می‌توانید روی دستگاه امن‌تری انجام دهید.",
            ),
        ),
        GuideCard(
            "کتاب‌هایی که دست‌کاری شده‌اند",
            listOf(
                "بعضی کتاب‌های اینترنتی نسخه‌ی اصلی نیستند: بخشی از آن‌ها حذف یا عمداً عوض شده است.",
                "اگر می‌توانید، کتاب را از ناشر، نویسنده یا کتابخانه‌ای معتبر بگیرید. اگر جایی عجیب بود، آن را با نسخه‌ی چاپی مقایسه کنید.",
            ),
        ),
        GuideCard(
            "فقط می‌خواهید کتاب بخوانید؟",
            listOf(
                "اگر در اندروید به خواندن با صدا نیازی ندارید، برنامه‌ی PDF Viewer ساخته‌ی GrapheneOS گزینه‌ی امنی است: رایگان و متن‌باز است، اجازه‌ی اینترنت ندارد و فایل را در محیطی محدود باز می‌کند. آن را از Play Store یا صفحه‌ی رسمی GrapheneOS بگیرید.",
            ),
        ),
        GuideCard(
            "GrapheneOS، سیستمی امن‌تر برای گوشی",
            listOf(
                "سازنده‌ی کتاب‌خوان پیشنهاد می‌کند که اگر می‌توانید، از GrapheneOS استفاده کنید: سیستمی رایگان و متن‌باز بر پایه‌ی اندروید، برای حریم خصوصی و امنیت. فعلاً گوشی‌های پیکسل گوگل پشتیبانی می‌شوند (فهرستِ به‌روز در grapheneos.org).",
            ),
            listOf(
                ExpandableNote(
                    "چه کارهایی می‌کند؟",
                    listOf(
                        "• نفوذ به گوشی از راه ایرادهای حافظه را بسیار دشوارتر می‌کند.",
                        "• می‌توانید اجازه‌ی شبکه و حسگرها را از هر برنامه بگیرید.",
                        "• برنامه فقط فایل‌ها یا مخاطبانی را می‌بیند که خودتان انتخاب می‌کنید (Storage Scopes و Contact Scopes).",
                        "• Google Play اختیاری است و دسترسی ویژه‌ای به سیستم ندارد.",
                        "• برنامه‌ها به IMEI و شماره‌ی سریال دسترسی ندارند، و سیستم هیچ گزارشی از استفاده‌ی شما نمی‌فرستد.",
                        "• گوشیِ قفل‌شده پس از مدتی (به‌طور پیش‌فرض ۱۸ ساعت) دوباره راه‌اندازی می‌شود تا اطلاعات کاملاً رمزگذاری‌شده بمانند، و درگاه USB هنگام قفل فقط شارژ می‌کند.",
                        "• رمز اضطراری (Duress PIN) دارد که با وارد کردنش همه‌ی اطلاعات گوشی پاک می‌شود.",
                    ),
                ),
                ExpandableNote(
                    "اگر GrapheneOS دارید",
                    listOf(
                        "• آن را فقط با نصب‌کننده‌ی رسمی (grapheneos.org/install) نصب کنید و گوشی آماده با GrapheneOS نخرید.",
                        "• Google Play را فقط اگر لازم دارید نصب کنید، و بهتر است در پروفایلی جداگانه.",
                        "• اجازه‌ی شبکه و حسگرها را از برنامه‌هایی که به آن‌ها نیاز ندارند بگیرید.",
                        "• با گزینه‌ی «فقط LTE»، شبکه‌های قدیمی ۲G و ۳G را خاموش کنید؛ دکل‌های جعلی بیشتر از آن‌ها استفاده می‌کنند.",
                        "• برای وب از Vanadium و برای پیام از Signal استفاده کنید.",
                        "• گزینه‌ی «per-connection randomized MAC» را نگه دارید و به شبکه‌های پنهان وصل نشوید.",
                        "• گزینه‌ی «Wi-Fi and Bluetooth scanning» را خاموش نگه دارید.",
                        "• اگر از VPN استفاده می‌کنید (WireGuard یا Mullvad)، گزینه‌ی Private DNS را خاموش کنید.",
                        "• با برنامه‌ی Auditor بررسی کنید که سیستم گوشی دست‌نخورده است.",
                    ),
                ),
            ),
        ),
    )

    private val USAGE_CARDS: List<GuideCard> = listOf(
        GuideCard(
            "بدون اینترنت",
            listOf("پس از نصب به اینترنت نیازی نیست. بار اول که برنامه را باز می‌کنید، آماده شدن صداها و مدل‌ها چند لحظه طول می‌کشد."),
        ),
        GuideCard(
            "نوشته‌ی تخته‌سیاه و شنیدن راهنما",
            listOf(
                "نوشته‌ی «چند کلمه از اولدوز» روی صفحه‌ی اول باز می‌شود، بزرگ‌نمایی دارد و می‌توانید آن را با صدای بلند بشنوید.",
                "همه‌ی بخش‌های همین راهنما هم دکمه‌ی «شنیدن» دارند تا با صدای کتاب‌خوان برایتان خوانده شوند.",
            ),
        ),
        GuideCard(
            "فهرست شنیدن و تکرار جمله",
            listOf(
                "در «فهرست شنیدن» چند کتاب یا قصه بگذارید تا پشت سر هم خوانده شوند. با فلش‌ها جایشان را عوض کنید.",
                "اگر فارسی یاد می‌گیرید، در تنظیمات، «تکرار هر جمله» را روشن کنید.",
            ),
        ),
        GuideCard(
            "تایمر خواب و کتاب‌های اخیر",
            listOf(
                "در صفحه‌ی مطالعه یا کتابخانه‌ی صوتی، دکمه‌ی «تایمر خواب» را بزنید و زمانی یا «تا پایان این فصل» را انتخاب کنید تا صدا کم‌کم قطع شود.",
                "«کتاب‌های اخیر» برای حفظ حریم خصوصی به صورت پیش‌فرض خاموش است؛ در تنظیمات می‌توانید روشنش کنید.",
            ),
        ),
        GuideCard(
            "نشانه‌ها و یادداشت‌ها",
            listOf("در صفحه‌ی مطالعه، روی یک بند بزنید و «نشانه‌گذاری» را انتخاب کنید. از «نشانه‌ها» می‌توانید دقیقاً به همان بند برگردید، یادداشت بگذارید یا نشانه را پاک کنید."),
        ),
        GuideCard(
            "ذخیره‌ی صدا برای بعد",
            listOf(
                "با «ذخیره‌ی صدا / خروجی» از کل متن یا چند صفحه فایل MP3، WAV، M4A، EPUB یا PDF ترجمه‌شده بسازید. اگر خواندن مکث دارد، فایل صوتی بدون وقفه پخش می‌شود.",
                "برای فایل طولانی در گوشی یا تبلت، دستگاه را به شارژر وصل کنید و روی سطحی خنک و سفت بگذارید.",
            ),
        ),
        GuideCard(
            "اگر کند است یا باز نمی‌شود",
            listOf(
                "شاید حافظه‌ی دستگاه پر باشد. نسخه‌ی سبک حدود ۱ گیگابایت و نسخه‌ی کامل حدود ۲ گیگابایت جای خالی می‌خواهد.",
                "پس از زدن «خواندن» یا عوض کردن صدا چند ثانیه صبر کنید؛ ساختن صدا کار سنگینی است.",
            ),
        ),
        GuideCard(
            "باز کردن کتاب از برنامه‌های دیگر",
            listOf(
                "در اندروید برای حفظ حریم خصوصی به صورت پیش‌فرض خاموش است. اگر می‌خواهید فایل‌ها را مستقیم از برنامه‌های دیگر به کتاب‌خوان بفرستید، در تنظیمات، بخش «امنیت»، گزینه‌ی «باز کردن فایل از برنامه‌های دیگر» را روشن کنید.",
            ),
        ),
        GuideCard(
            "کلمه‌ی سخت یا اصلاح تلفظ",
            listOf(
                "• معنی: در صفحه‌ی مطالعه، «واژه‌نامه» کلمه‌های دشوار و قدیمی صفحه را با معنی نشان می‌دهد.",
                "• اصلاح تلفظ: با لمس هر واژه یا از ابزارهای مطالعه، تلفظ درست آن را با حرکات فارسی (ـَ ـِ ـُ ـّ ـْ)، فینگلیش یا گفتن با میکروفون ذخیره کنید تا همیشه درست خوانده شود.",
                "• گزارش غلط خوانده‌شده: هنگام خواندن می‌توانید واژه‌ی غلط را علامت بزنید؛ فهرست فقط در همین دستگاه می‌ماند.",
            ),
        ),
        GuideCard(
            "تمرین گفتار: همخوانی، جفت‌واژه‌ها و سنجش صدا",
            listOf(
                "در صفحه‌ی اول دکمه‌ی «تمرین گفتار» سه ابزار دارد:",
                "• بازخورد شنیداری با تأخیر (DAF): برای تمرین روان‌خوانی با تأخیر قابل تنظیم.",
                "• سنجش بلندی صدا: بلندی و زیر و بمی صدایتان را همان لحظه نشان می‌دهد؛ چیزی ضبط یا ذخیره نمی‌شود.",
                "• جفت‌واژه‌ها: کلمه‌های نزدیک به هم (مثل «سیر» و «شیر») را بشنوید و با میکروفون تمرین کنید.",
                "این ابزارها برای تمرین‌اند و جای گفتاردرمانگر را نمی‌گیرند.",
            ),
        ),
        GuideCard(
            "اگر کتاب می‌نویسید یا منتشر می‌کنید",
            listOf(
                "برای این‌که کتابتان درست خوانده شود:",
                "• متن واقعی منتشر کنید، نه عکس: EPUB، Word یا PDF که مستقیم از Word ساخته شده باشد.",
                "• قلم یونیکد به کار ببرید، مثل وزیرمتن.",
                "• نیم‌فاصله را درست بگذارید: «می‌روم»، «کتاب‌ها»، «خانه‌ای».",
                "• برای کلمه‌ی دوپهلو حرکت بگذارید: «کُرد» و «کَرد».",
            ),
            listOf(
                ExpandableNote(
                    "نکته‌های بیشتر برای ناشران",
                    listOf(
                        "• آزمون قلم: یک بند را از PDF کپی کنید و در یک یادداشت بچسبانید. اگر حرف‌ها به‌هم ریخته‌اند، کتاب‌خوان هم همان را می‌بیند.",
                        "• کشیده: سطر را با تراز دوطرفه پر کنید، نه با کشیدن حرف‌ها (ـــ).",
                        "• «ی» و «ک» فارسی به کار ببرید، نه «ي» و «ك» عربی.",
                        "• نام‌های خارجی را با حروف فارسی بنویسید و صورت اصلی را یک بار در پرانتز بیاورید.",
                        "• پانویس را پایین صفحه با قلم کوچک‌تر و جدا از متن بگذارید؛ یک ستون ساده‌ترین است.",
                        "• اسکن را صاف، روشن و با وضوح دست‌کم ۳۰۰ dpi بگیرید.",
                    ),
                ),
            ),
        ),
    )

    private val OLDUZ_LINES: List<String> = listOf(
        "بچه‌ها، سلام!",
        "اسم من اولدوز است.",
        "فارسیش می‌شود: ستاره.",
        "امسال ده سالم را تمام کردم.",
        "قصه‌ای که می‌خوانید قسمتی از سرگذشت من است.",
        "آقای «بهرنگ» یک وقتی معلم ده ما بود.",
        "در خانه‌ی ما منزل داشت.",
        "روزی من سرگذشتم را برایش گفتم.",
        "آقای «بهرنگ» خوشش آمد و گفت: اگر اجازه بدهی، سرگذشت تو و کلاغها را قصه می‌کنم و تو کتاب می‌نویسم.",
        "من قبول کردم به چند شرط: اولش این که قصه‌ی مرا فقط برای بچه‌ها بنویسد، چون آدمهای بزرگ حواسشان آنقدر پرت است که قصه‌ی مرا نمی‌فهمند و لذت نمی‌برند.",
        "دومش این که قصه‌ی مرا برای بچه‌هایی بنویسد که یا فقیر باشند و یا خیلی هم نازپرورده نباشند.",
        "پس، این بچه‌ها حق ندارند قصه‌های مرا بخوانند:",
        "۱– بچه‌هایی که همراه نوکر به مدرسه می‌آیند.",
        "۲– بچه‌هایی که با ماشین سواری گرانقیمت به مدرسه می‌آیند.",
        "آقای «بهرنگ» می‌گفت که در شهرهای بزرگ بچه‌های ثروتمند این جوری می‌کنند و خیلی هم به خودشان می‌نازند.",
    )

    fun decodeSafeBitmap(file: File, maxWidthPx: Int): Bitmap? {
        if (!file.isFile) return null
        return try {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeFile(file.path, bounds)
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
            var sample = 1
            val target = maxWidthPx.coerceAtLeast(120)
            while (bounds.outWidth / (sample * 2) >= target) sample *= 2
            val opts = BitmapFactory.Options().apply { inSampleSize = sample }
            BitmapFactory.decodeFile(file.path, opts)
        } catch (_: OutOfMemoryError) {
            null
        } catch (_: Exception) {
            null
        }
    }

    fun showGuideDialog(
        ctx: Context,
        theme: Theme,
        onListenText: (title: String, text: String) -> Unit,
    ) {
        val outer = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(14), theme.dp(8), theme.dp(14), theme.dp(8))
        }

        // Top action row: Listen All + Section Jump tabs
        val topActions = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        var dialogRef: AlertDialog? = null
        val listenAllBtn = theme.button(ctx, "گوش دادن به همه", primary = true) {
            val fullText = buildString {
                append("راهنمای کتاب‌خوان.\n\n")
                append("بخش اول: اول، امنیت شما.\n\n")
                for (c in SAFETY_CARDS) append(c.spokenText()).append("\n\n")
                append("بخش دوم: کار با کتاب‌خوان.\n\n")
                for (c in USAGE_CARDS) append(c.spokenText()).append("\n\n")
            }.trim()
            dialogRef?.dismiss()
            onListenText("راهنمای کتاب‌خوان", fullText)
        }
        topActions.addView(listenAllBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        outer.addView(topActions, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(8)
        })

        val scroll = ScrollView(ctx).apply { theme.rtl(this) }
        val col = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(0, theme.dp(4), 0, theme.dp(12))
        }

        val safetyAnchor = theme.label(ctx, "اول، امنیت شما", 17f, boldText = true).apply {
            setTextColor(theme.accent)
            setPadding(0, theme.dp(4), 0, theme.dp(8))
        }
        val usageAnchor = theme.label(ctx, "کار با کتاب‌خوان", 17f, boldText = true).apply {
            setTextColor(theme.accent)
            setPadding(0, theme.dp(12), 0, theme.dp(8))
        }

        val tabRow = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
        }
        val tabSafety = theme.button(ctx, "اول، امنیت شما") { scroll.post { scroll.smoothScrollTo(0, safetyAnchor.top) } }
        val tabUsage = theme.button(ctx, "کار با کتاب‌خوان") { scroll.post { scroll.smoothScrollTo(0, usageAnchor.top) } }
        tabRow.addView(tabSafety, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
        tabRow.addView(tabUsage, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(4) })
        outer.addView(tabRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(8)
        })

        fun addGuideCard(cardData: GuideCard) {
            val card = theme.card(ctx)
            val head = LinearLayout(ctx).apply {
                theme.rtl(this)
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            head.addView(
                theme.label(ctx, cardData.title, 15f, boldText = true),
                LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f),
            )
            val listenOne = theme.button(ctx, "شنیدن") {
                dialogRef?.dismiss()
                onListenText(cardData.title, cardData.spokenText())
            }
            head.addView(listenOne, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                marginStart = theme.dp(6)
            })
            card.addView(head, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = theme.dp(6)
            })

            for (p in cardData.paragraphs) {
                card.addView(theme.label(ctx, p, 14f).apply {
                    setLineSpacing(0f, 1.38f)
                    setPadding(0, 0, 0, theme.dp(5))
                })
            }

            for (ex in cardData.extras) {
                val detailBox = LinearLayout(ctx).apply {
                    theme.rtl(this)
                    orientation = LinearLayout.VERTICAL
                    visibility = View.GONE
                    setPadding(theme.dp(8), theme.dp(6), theme.dp(8), theme.dp(4))
                    setBackgroundColor(theme.surfaceAlt)
                }
                for (ep in ex.paragraphs) {
                    detailBox.addView(theme.label(ctx, ep, 13f).apply {
                        setLineSpacing(0f, 1.36f)
                        setPadding(0, 0, 0, theme.dp(5))
                    })
                }
                if (ex.copyLabel != null && ex.copyValue != null) {
                    detailBox.addView(theme.button(ctx, ex.copyLabel) {
                        Server.copySensitive(ctx, ex.copyValue)
                        Toast.makeText(ctx, "کپی شد (تا ۹۰ ثانیه پاک می‌شود)", Toast.LENGTH_SHORT).show()
                    })
                }
                lateinit var toggleBtn: TextView
                toggleBtn = theme.button(ctx, "▾ ${ex.summary}") {
                    val open = detailBox.visibility != View.VISIBLE
                    detailBox.visibility = if (open) View.VISIBLE else View.GONE
                    toggleBtn.text = if (open) "▴ ${ex.summary}" else "▾ ${ex.summary}"
                }
                card.addView(toggleBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                    topMargin = theme.dp(4)
                })
                card.addView(detailBox, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                    topMargin = theme.dp(4)
                })
            }

            col.addView(card, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = theme.dp(10)
            })
        }

        col.addView(safetyAnchor)
        for (c in SAFETY_CARDS) addGuideCard(c)
        col.addView(theme.label(ctx, "سازنده تلاش کرده است کتاب‌خوان را امن و حافظِ حریم خصوصی بسازد، ولی نمی‌تواند تضمین کند که هیچ ایرادی ندارد.", 13f, muted = true).apply {
            setLineSpacing(0f, 1.35f)
            setPadding(theme.dp(4), theme.dp(2), theme.dp(4), theme.dp(8))
        })

        col.addView(usageAnchor)
        for (c in USAGE_CARDS) addGuideCard(c)
        col.addView(theme.label(ctx, "اصلاح‌هایی که برای درست خواندن کلمه‌ها انجام می‌دهید روی همین دستگاه می‌مانند و به‌روزرسانی پاکشان نمی‌کند؛ ولی با حذف برنامه پاک می‌شوند.", 13f, muted = true).apply {
            setLineSpacing(0f, 1.35f)
            setPadding(theme.dp(4), theme.dp(2), theme.dp(4), theme.dp(4))
        })

        scroll.addView(col)
        outer.addView(scroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, theme.dp(440)))

        dialogRef = DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("راهنما")
                .setView(outer)
                .setPositiveButton("بستن", null),
        )
    }

    fun showAboutDialog(
        ctx: Context,
        theme: Theme,
        core: CoreClient,
        version: String,
    ) {
        val scroll = ScrollView(ctx).apply { theme.rtl(this) }
        val col = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(14), theme.dp(10), theme.dp(14), theme.dp(14))
        }

        // Brand logo + header
        val header = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, 0, 0, theme.dp(10))
        }
        val logoView = ImageView(ctx).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            contentDescription = "نشان کتاب‌خوان"
        }
        val logoFile = File(ctx.filesDir, "app/web/brand-icon.png")
        var open = true
        var logoBmp: Bitmap? = null
        if (logoFile.isFile) {
            val ui = Handler(Looper.getMainLooper())
            core.runBg {
                val bmp = decodeSafeBitmap(logoFile, theme.dp(56))
                if (bmp != null) {
                    ui.post {
                        if (!open) bmp.recycle()
                        else {
                            logoBmp = bmp
                            logoView.setImageBitmap(bmp)
                        }
                    }
                }
            }
            header.addView(logoView, LinearLayout.LayoutParams(theme.dp(48), theme.dp(48)).apply { marginEnd = theme.dp(10) })
        }
        val headText = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
        }
        headText.addView(theme.label(ctx, "کتاب‌خوان", 19f, boldText = true))
        headText.addView(theme.label(ctx, "نسخه‌ی ${Theme.faDigits(version)} · کاملاً آفلاین و متن‌باز", 13f, muted = true))
        header.addView(headText, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        col.addView(header)

        // Card 1: Mission & respect
        val missionCard = theme.card(ctx)
        for (p in listOf(
            "کتاب‌خوان کاملاً رایگان است. اگر برایتان مفید بود، لطفاً آن را به دیگران هم معرفی کنید. این برنامه برای پشتیبانی از کسانی ساخته شده است که به دلایل مالی یا به هر دلیل دیگری به حاشیه رانده شده‌اند.",
            "لطفاً به کسانی که با شما متفاوت‌اند احترام بگذارید. تفاوت در زبان، گویش، لهجه، جنسیت، گرایش جنسی، رنگ پوست و نوع پوشش، جامعه را زیباتر و غنی‌تر می‌کند. البته این فقط پیشنهادی دوستانه است، نه دستور.",
            "اگر کسی از این برنامه استفاده‌ی نادرست یا مخرب کند، مسئولیتش بر عهده‌ی خود اوست.",
        )) {
            missionCard.addView(theme.label(ctx, p, 14f).apply {
                setLineSpacing(0f, 1.4f)
                setPadding(0, 0, 0, theme.dp(7))
            })
        }
        col.addView(missionCard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(10)
        })

        // Card 2: Contact & Telegram
        val contactCard = theme.card(ctx)
        contactCard.addView(theme.label(ctx, "به ما ایمیل بزنید", 15f, boldText = true).apply { setPadding(0, 0, 0, theme.dp(4)) })
        contactCard.addView(theme.label(ctx, "خوشحال می‌شویم برایمان بنویسید، اگر:", 14f))
        for (item in listOf(
            "• نامه، کتاب یا شعری از صمد بهرنگی دارید که در کتاب‌خوان نیست؛",
            "• می‌خواهید به بهتر شدن ترجمه‌ها کمک کنید؛",
            "• ایرادی در برنامه دیدید، یا غلطی در متن کتاب‌ها یا تلفظ کلمه‌ها پیدا کردید.",
        )) {
            contactCard.addView(theme.label(ctx, item, 13f).apply {
                setLineSpacing(0f, 1.35f)
                setPadding(0, theme.dp(2), 0, theme.dp(2))
            })
        }
        contactCard.addView(monoLine(ctx, theme, CONTACT_EMAIL))
        contactCard.addView(theme.button(ctx, "کپی نشانی ایمیل") {
            Server.copySensitive(ctx, CONTACT_EMAIL)
            Toast.makeText(ctx, "نشانی ایمیل کپی شد", Toast.LENGTH_SHORT).show()
        }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(10)
        })
        contactCard.addView(theme.label(ctx, "کانال تلگرام", 15f, boldText = true).apply { setPadding(0, theme.dp(2), 0, theme.dp(4)) })
        contactCard.addView(monoLine(ctx, theme, TELEGRAM_CHANNEL))
        contactCard.addView(theme.button(ctx, "کپی نشانی کانال") {
            Server.copySensitive(ctx, TELEGRAM_CHANNEL)
            Toast.makeText(ctx, "نشانی کانال کپی شد", Toast.LENGTH_SHORT).show()
        })
        col.addView(contactCard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(10)
        })

        // Card 3: Version, Offline updates & APK Signing Fingerprint
        val updateCard = theme.card(ctx)
        updateCard.addView(theme.label(ctx, "نسخه و به‌روزرسانی", 15f, boldText = true).apply { setPadding(0, 0, 0, theme.dp(4)) })
        updateCard.addView(theme.label(ctx, "نسخه‌ی نصب‌شده: $version", 14f, boldText = true).apply { setPadding(0, 0, 0, theme.dp(4)) })
        updateCard.addView(theme.label(ctx, "کتاب‌خوان به اینترنت وصل نمی‌شود و خودبه‌خود به‌روز نمی‌شود. نسخه‌ی تازه را از نشانی زیر بگیرید و روی نسخه‌ی فعلی نصب کنید؛ کتاب‌ها و تنظیماتتان حفظ می‌شوند. درستیِ فایل را با «SHA256SUMS.txt» در همان صفحه بررسی کنید.", 13f).apply {
            setLineSpacing(0f, 1.38f)
            setPadding(0, 0, 0, theme.dp(6))
        })
        updateCard.addView(monoLine(ctx, theme, RELEASES_URL))
        updateCard.addView(theme.button(ctx, "کپی نشانی صفحه‌ی نسخه‌ها") {
            Server.copySensitive(ctx, RELEASES_URL)
            Toast.makeText(ctx, "نشانی صفحه‌ی نسخه‌ها کپی شد", Toast.LENGTH_SHORT).show()
        }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(8)
        })
        updateCard.addView(theme.label(ctx, "اثر انگشت امضای اندروید (SHA-256):", 13f, boldText = true))
        updateCard.addView(monoLine(ctx, theme, SIGNING_FINGERPRINT))
        updateCard.addView(theme.button(ctx, "کپی اثر انگشت امضا") {
            Server.copySensitive(ctx, SIGNING_FINGERPRINT)
            Toast.makeText(ctx, "اثر انگشت امضا کپی شد", Toast.LENGTH_SHORT).show()
        })
        col.addView(updateCard)

        scroll.addView(col)
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("درباره‌ی کتاب‌خوان")
                .setView(scroll)
                .setPositiveButton("بستن", null),
            onDismiss = {
                open = false
                logoView.setImageBitmap(null)
                logoBmp?.recycle()
                logoBmp = null
            },
        )
    }

    fun showOlduzBioDialog(
        ctx: Context,
        theme: Theme,
        onListenText: (title: String, text: String) -> Unit,
    ) {
        var pct = 100
        val outer = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(14), theme.dp(8), theme.dp(14), theme.dp(8))
        }
        val lineViews = ArrayList<TextView>(OLDUZ_LINES.size)
        val pctLabel = theme.label(ctx, "${Theme.faDigits(pct)}٪", 14f, boldText = true).apply {
            gravity = Gravity.CENTER
            setPadding(theme.dp(10), 0, theme.dp(10), 0)
        }
        fun applyZoom() {
            val sp = (15f * pct / 100f).coerceIn(12f, 34f)
            for (tv in lineViews) tv.textSize = sp
            pctLabel.text = "${Theme.faDigits(pct)}٪"
        }

        var dialogRef: AlertDialog? = null
        val controls = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        controls.addView(theme.button(ctx, "شنیدن با صدای بلند", primary = true) {
            dialogRef?.dismiss()
            onListenText("چند کلمه از «اولدوز»", OLDUZ_LINES.joinToString("\n\n"))
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(6) })
        controls.addView(theme.button(ctx, "−") {
            pct = (pct - 15).coerceAtLeast(80)
            applyZoom()
        })
        controls.addView(pctLabel)
        controls.addView(theme.button(ctx, "+") {
            pct = (pct + 15).coerceAtMost(200)
            applyZoom()
        })
        outer.addView(controls, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(10)
        })

        val scroll = ScrollView(ctx).apply { theme.rtl(this) }
        val card = theme.card(ctx)
        for (line in OLDUZ_LINES) {
            val tv = theme.label(ctx, line, 15f).apply {
                setLineSpacing(0f, 1.5f)
                setPadding(0, 0, 0, theme.dp(8))
            }
            lineViews.add(tv)
            card.addView(tv)
        }
        scroll.addView(card)
        outer.addView(scroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, theme.dp(380)))

        dialogRef = DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("چند کلمه از «اولدوز»")
                .setView(outer)
                .setPositiveButton("بستن", null),
        )
    }

    private fun monoLine(ctx: Context, theme: Theme, value: String): TextView = TextView(ctx).apply {
        text = value
        textSize = 12.5f
        typeface = Typeface.MONOSPACE
        textDirection = View.TEXT_DIRECTION_LTR
        gravity = Gravity.START
        setTextColor(theme.ink)
        setBackgroundColor(theme.surfaceAlt)
        setPadding(theme.dp(8), theme.dp(6), theme.dp(8), theme.dp(6))
        layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = theme.dp(6)
            bottomMargin = theme.dp(6)
        }
    }
}

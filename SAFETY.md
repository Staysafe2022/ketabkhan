# Ketab Khan: safety guide

[Back to the main page](README.md) · [راهنمای فارسی](#راهنمای-فارسی)

## Staying safe with books and PDFs

**Where a book comes from matters more than the app that reads it.**

- A site or channel you download from can see **that you downloaded** a book, and when. The app cannot change that. Get books from
  sources you know and trust, and where it matters, over a connection you trust.
- A file called a "book" may be something else: a program (`.apk`, `.exe`, `.scr`, `.dmg`) or a PDF built to attack the program
  that opens it. **Never install an "app needed to read this book".** Ketab Khan opens books; it never asks you to install anything.
- Any reading app that asks for the internet, your contacts or all your files deserves suspicion. Ketab Khan asks for none of them.

**What Ketab Khan does when a PDF is bad, broken or full of junk:**

- **Nothing in a PDF is ever run.** Scripts, forms, attachments and "launch" actions inside a PDF are ignored. Links are not
  opened: the app cannot open a web address at all.
- **Nothing can be sent out.** The Android app has no internet permission; on every platform the app has no network code, and its
  reading screen refuses every outside address. A hostile PDF cannot "phone home" through the app.
- **The PDF is read in a locked room.** PDFs are opened by Mozilla's pdf.js, kept up to date, in a sandbox with no permissions. On
  macOS and Windows it runs in a separate isolated WebView process with its own origin, cut off from the reading screen and from
  your saved corrections. On Android the entire user interface is native Kotlin, and pdf.js runs inside a hidden isolated sandbox
  WebView with no JavaScript bridge (`WebMessagePort` only, `useWasm: false`, `disableFontFace: true`).
- **Limits protect the device:** a page that claims to be enormous is drawn smaller, huge pictures are refused, and a file over
  300 MB is not opened.
- **Advertising and junk text** (site addresses stamped on every page, "downloaded from…" lines) are left out of the reading where
  the app can tell; you can remove any paragraph yourself with «✎ ویرایش متن».
- **Honest limit:** no program can promise that a hostile file is harmless. Keep your system and (on Android) "Android System
  WebView" updated, and don't open files from people you have reason to fear.

**What stays on your device, and how to remove it:**

- The app keeps only: your settings, your own corrections to a book's text (they contain sentences of the book), your list of
  pronunciation fixes, your recorded voice if you made one, your place in a book (under a code, not its name), and the bookmarks and
  notes you make. Names and copies of books are kept only if you switch on «کتاب‌های اخیر» (recent books), or put a book in
  «فهرست شنیدن» (the listening list): its copy is deleted when you take it out of the list.
- **Settings → «پاک کردن همه‌ی اطلاعات» (delete all the data)** removes all of that at once. The app also clears its unfinished
  temporary sound files every time it starts.
- **MP3, WAV and PDF files you saved, and the books themselves, are your own files:** the app does not delete them. Delete them
  yourself if they should not be found.
- Use a screen lock and your device's encryption. On Android, [GrapheneOS](https://grapheneos.org) gives the strongest protection we know of.

**What another app on the phone (a store app, for example) can see of Ketab Khan.** It cannot see what you read: the open book, your
corrections, settings and recorded voice are in Ketab Khan's private folder; by default no app can photograph or record Ketab Khan's screen, and
none may record the sound it plays. On Android a sound file Ketab Khan makes **stays inside the app** ("🎧 فایل‌های من"), is played there, and no
other app can read it. Another app **can** see that Ketab Khan is installed, and it can read **a copy you export into shared storage, or a PDF
you save there** (name and contents) if it holds the storage or audio permission, more widely on Android 10 and older; the
suggested file name comes from the book's name, so rename it when saving. On Android 9 and older any app can read the clipboard, so
avoid "copy page text" for sensitive text there. What you type passes through the phone's keyboard app, and an app you gave the
Accessibility permission can read the screen. A phone that no longer gets security updates protects all of this less.

**Opening a file from another Android app ("Open with", "Share") is off as installed.** You can switch it on in Settings, «امنیت»,
«باز کردن فایل از برنامه‌های دیگر». Know this first: while it is on, any app that asks the phone which apps open such files is told
Ketab Khan's name, so it is easier to notice, and the app a file comes from can tell that you opened it with Ketab Khan. It adds no
permission. Ketab Khan takes only the one file the other app hands over, never a web address, and with the app lock on it shows
nothing of the file, not even its name, until you have unlocked. «پاک کردن همه‌ی اطلاعات» switches it off again.

**Cafe Bazaar and other Iranian app stores.** Ketab Khan is **not** published on Cafe Bazaar, Myket or any other store; this GitHub page
is its only official source, and a copy found elsewhere is not ours. We chose this because of what Bazaar's own documents say (read
November 2026): an account is tied to a phone number or email; its [privacy policy](https://cafebazaar.ir/privacy?l=en) lists the
device ID, advertising ID, **the list of installed apps**, searches and IP address among what it collects, and says information may be
shared where the law requires or permits, including under court orders; and apps must comply with the law of the Islamic Republic.
We found no independent, recent evidence that Bazaar has tampered with apps or handed over a particular user's data, and we do not
repeat claims we could not source. For automatic updates without a store account, [Obtainium](https://github.com/ImranR98/Obtainium)
can follow this repository's releases (we did not make or audit it; ready-to-import configs: [`packaging/obtainium-full.json`](packaging/obtainium-full.json) and [`packaging/obtainium-lite.json`](packaging/obtainium-lite.json)). The Farsi guide below says more.

## Privacy

- Your books stay on your device. There is no account, no analytics and no server, anywhere.
- The Android app has no internet or storage permission. Android asks for microphone access only when you choose voice editing or recording (a Lite build can also be made without it). Files are opened and saved through Android's own screens; another app can hand over a file only if you switch that on in Settings.
- The text of the open book is kept in memory while it is open and overwritten when the book is closed.
- **App lock** (Settings, «قفل برنامه»), like the screen lock of Signal and off unless you turn it on: the app asks for a password
  you chose when it starts and after the time you pick without being touched (1 minute to 1 hour, or only at start). While it is
  locked the app itself refuses every request, not just the page. The password is never kept: only a random salt and its
  Argon2id hash (64 MiB, 3 passes; passwords set in older versions with PBKDF2 remain compatible and upgrade when changed) are stored, in a file only your account can read. After five wrong tries you must wait
  (30 seconds, then longer, up to an hour), and the wait survives a restart. **It is a lock on using the app on a device that is
  switched on and open.** While it is on, the app's own data (settings, recorded voice, edits, bookmarks and notes, kept copies of
  recent books and of the listening list) is also encrypted with XChaCha20-Poly1305 using a key made from your password. Books, PDF and sound files in the device's other folders
  are not (use FileVault, or the phone's own encryption, for those). A
  forgotten password cannot be recovered: the lock screen offers «erase everything and start again», which removes the app's
  data (edits, your recorded voice, settings, sound files kept inside the app) and the lock itself, and leaves the books and
  files you keep elsewhere alone.
- On the Mac the app runs in Apple's App Sandbox, and scanned-page OCR runs in an even tighter zero-entitlement XPC sandbox (no network, no file access, no microphone). The main app holds Apple's "outgoing network" permission only because Apple's WebKit
  needs it to start its own helper processes (the app does not open without it); the program has no network code and its page
  refuses every outside address.
- The safety design follows [GrapheneOS's PDF Viewer](https://github.com/GrapheneOS/PdfViewer): a strict content policy, no
  JavaScript evaluation, no fonts loaded by the browser, a cap on the size of a drawn page, a minimum web view version, and
  reproducible Android builds. GrapheneOS does not endorse or support this app.
- Only the owner of this repository can change it. Others can only propose changes, and nothing enters without the owner's review.

<div dir="rtl">

## راهنمای فارسی

### کتاب و PDF را چطور امن‌تر بگیریم؟

**این‌که کتاب از کجا می‌آید از برنامه‌ای که آن را می‌خواند مهم‌تر است.**

- سایت یا کانالی که از آن دانلود می‌کنید می‌تواند ببیند **که شما چه کتابی را چه وقت گرفته‌اید.** برنامه این را نمی‌تواند عوض کند. کتاب را از منبعی بگیرید که می‌شناسید و به آن اعتماد دارید، و هر جا مهم است، با اتصالی که به آن اعتماد دارید.
- فایلی که اسمش «کتاب» است ممکن است چیز دیگری باشد: یک برنامه (`.apk`، `.exe`، `.scr`، `.dmg`) یا PDFی که برای حمله به برنامه‌ی خواننده ساخته شده است. **هرگز «برنامه‌ای که برای خواندن این کتاب لازم است» نصب نکنید.** کتاب‌خوان کتاب را باز می‌کند و هیچ‌وقت از شما نمی‌خواهد چیزی نصب کنید.
- هر برنامه‌ی کتاب‌خوانی که اینترنت، مخاطبان یا دسترسی به همه‌ی فایل‌های شما را می‌خواهد مشکوک است. کتاب‌خوان هیچ‌کدام را نمی‌خواهد.

**اگر یک PDF خراب، آلوده یا پر از تبلیغ باشد، کتاب‌خوان چه می‌کند؟**

- **هیچ چیزِ درون PDF اجرا نمی‌شود.** اسکریپت، فرم، پیوست و دستورهای «اجرا» در PDF نادیده گرفته می‌شوند. لینک‌ها باز نمی‌شوند: برنامه اصلاً نمی‌تواند نشانی اینترنتی باز کند.
- **هیچ چیز بیرون فرستاده نمی‌شود.** برنامه‌ی اندروید اجازه‌ی اینترنت ندارد؛ در همه‌ی دستگاه‌ها برنامه کد شبکه ندارد و صفحه‌ی آن هر نشانی بیرونی را رد می‌کند. یک PDF آلوده نمی‌تواند از راه این برنامه با جایی تماس بگیرد.
- **PDF در یک اتاق قفل‌شده خوانده می‌شود.** PDF را pdf.js (ساخت موزیلا، به‌روز) در محیطی جداشده و بدون هیچ مجوزی باز می‌کند. در مک و ویندوز، این بخش در پردازه‌ای جدا اجرا می‌شود و به صفحه‌ی خواندن و ویرایش‌های شما دسترسی ندارد. در اندروید، کل رابط کاربری با کاتلین بومی ساخته شده و pdf.js در یک محیط پنهان و جداشده بدون هیچ رابط جاوااسکریپت (`@JavascriptInterface`) اجرا می‌شود.
- **محدودیت‌ها از دستگاه محافظت می‌کنند:** صفحه‌ای که ادعا می‌کند بسیار بزرگ است کوچک‌تر کشیده می‌شود، تصویر خیلی بزرگ پذیرفته نمی‌شود و فایل بزرگ‌تر از ۳۰۰ مگابایت باز نمی‌شود.
- **تبلیغ و متن اضافه** (نشانی سایت روی هر صفحه، خط «دانلود شده از…») تا جایی که برنامه تشخیص دهد خوانده نمی‌شود؛ هر بند را هم خودتان می‌توانید با «✎ ویرایش متن» حذف کنید.
- **محدودیت، صادقانه:** هیچ برنامه‌ای نمی‌تواند قول بدهد که یک فایل دشمنانه بی‌خطر است. سیستم‌عامل و (در اندروید) «Android System WebView» را به‌روز نگه دارید و فایلِ کسی را که از او می‌ترسید باز نکنید.

**چه چیزی روی دستگاه می‌ماند و چطور پاک می‌شود؟**

- برنامه فقط این‌ها را نگه می‌دارد: تنظیمات، ویرایش‌های خود شما در متن کتاب (که جمله‌هایی از کتاب در آن‌هاست)، فهرست اصلاح تلفظ، صدای ضبط‌شده‌ی شما اگر ساخته باشید، جای خواندن شما (با یک کد، نه با نام کتاب)، و نشانه‌ها و یادداشت‌هایی که می‌گذارید. نام و نسخه‌ی کتاب‌ها فقط وقتی نگه داشته می‌شود که خودتان «کتاب‌های اخیر» را روشن کنید یا کتابی را در «فهرست شنیدن» بگذارید؛ با برداشتن کتاب از فهرست، نسخه‌اش هم پاک می‌شود.
- **تنظیمات ← «پاک کردن همه‌ی اطلاعات»** همه‌ی این‌ها را یک‌جا پاک می‌کند. برنامه هر بار که باز می‌شود فایل‌های صوتی نیمه‌کاره‌ی موقت خودش را هم پاک می‌کند.
- **فایل‌های MP3، WAV و PDF که ذخیره کرده‌اید، و خودِ کتاب‌ها، فایل‌های خود شما هستند:** برنامه آن‌ها را پاک نمی‌کند. اگر نباید پیدا شوند، خودتان پاکشان کنید.
- قفل صفحه و رمزگذاری دستگاه را روشن نگه دارید. در اندروید، [GrapheneOS](https://grapheneos.org) قوی‌ترین محافظتی است که می‌شناسیم. (GrapheneOS این برنامه را تأیید یا پشتیبانی نمی‌کند.)

### کافه‌بازار و فروشگاه‌های داخلی

**کتاب‌خوان در کافه‌بازار، مایکت یا هیچ فروشگاه دیگری منتشر نشده است.** تنها جای رسمی آن همین صفحه‌ی GitHub است. اگر جایی برنامه‌ای با این نام دیدید، از ما نیست؛ ممکن است دست‌کاری شده باشد. پیش از نصب، اثر انگشت امضا را که در [صفحه‌ی اصلی](README.md) آمده مقایسه کنید.

چرا کتاب‌خوان را در بازار نگذاشته‌ایم؟ این‌ها را از نوشته‌های خودِ بازار برداشته‌ایم (نوامبر ۲۰۲۶)، نه از شنیده‌ها:

- **ورود با شماره‌ی تلفن یا ایمیل است.** طبق [سیاست حریم خصوصی بازار](https://cafebazaar.ir/privacy?l=en) برای ساختن حساب شماره‌ی موبایل یا ایمیل لازم است و ورود با رمز یک‌بارمصرف انجام می‌شود. اگر سیم‌کارت به نام شما ثبت شده باشد، حسابی که با آن شماره ساخته می‌شود می‌تواند به هویت شما وصل شود.
- **بازار می‌داند چه برنامه‌هایی دارید.** همان سیاست می‌گوید این‌ها جمع‌آوری می‌شود: شناسه‌ی دستگاه، شناسه‌ی تبلیغاتی، **فهرست برنامه‌های نصب‌شده**، جستجوها، نشانی IP و زمان استفاده.
- **داده‌ها می‌تواند به مراجع قانونی داده شود.** همان سیاست می‌گوید بازار ممکن است اطلاعات را هر جا قانون لازم بداند یا اجازه دهد، از جمله با حکم دادگاه، در اختیار بگذارد. مدت نگهداری داده‌ها در آن نیامده است.
- **برنامه‌ها باید با قانون جمهوری اسلامی سازگار باشند** ([شرایط بازار](https://cafebazaar.ir/press/agreement?l=en)). برنامه‌ای که کتاب‌های هر کس را، هر چه باشد، می‌خواند و ترجمه می‌کند، ممکن است برداشته شود یا از ما بخواهند آن را محدود کنیم.
- **ما کنترلی بر فایل نخواهیم داشت.** در یک فروشگاه، فایل و به‌روزرسانی از سرور آن فروشگاه می‌آید. در GitHub می‌توانید کد SHA-256 و امضای فایل را خودتان با آنچه ما منتشر کرده‌ایم مقایسه کنید.

**آنچه نمی‌دانیم، صادقانه:** مدرک مستقل و تازه‌ای پیدا نکردیم که نشان دهد بازار برنامه‌ها را دست‌کاری کرده یا داده‌ی کاربری مشخصی را به کسی داده است. بعضی راهنماهای امنیت دیجیتال چنین چیزی می‌گویند اما منبعی برایش نیاورده‌اند، پس ما آن را تکرار نمی‌کنیم. نگرانی ما از چیزهایی است که خود بازار نوشته: شماره‌ی تلفن، فهرست برنامه‌ها، و تحویل داده به حکم قانون.

**توصیه برای کسی که امنیتش مهم است:**

- کتاب‌خوان را فقط از همین صفحه بگیرید و امضا و SHA-256 را بررسی کنید.
- اگر به‌روزرسانی خودکار می‌خواهید، برنامه‌ی آزاد [Obtainium](https://github.com/ImranR98/Obtainium) نسخه‌های تازه را مستقیم از GitHub می‌گیرد: نشانی `github.com/Staysafe2022/ketabkhan` را در آن وارد کنید یا فایل آماده‌ی [`packaging/obtainium-full.json`](packaging/obtainium-full.json) / [`packaging/obtainium-lite.json`](packaging/obtainium-lite.json) را در آن وارد نمایید (Obtainium را ما نساخته‌ایم و بررسی نکرده‌ایم). برای بررسی خودکار SHA-256 و امضای APKها روی کامپیوتر می‌توانید از [`tools/verify_release.sh`](tools/verify_release.sh) استفاده کنید.
- فهرست برنامه‌های گوشی می‌تواند درباره‌ی شما چیزهایی بگوید. هر فروشگاهی که روی گوشی نصب است، چه داخلی چه خارجی، معمولاً این فهرست را می‌بیند.

### برنامه‌های دیگرِ گوشی (مثلاً یک فروشگاه) چه چیزی از کتاب‌خوان می‌بینند؟

کوتاه: **آنچه می‌خوانید را نمی‌بینند؛ اما فایل‌هایی را که در حافظه‌ی مشترک گوشی ذخیره می‌کنید ممکن است ببینند.** به‌ویژه روی گوشی‌های قدیمی.

**آنچه برنامه‌ی دیگر نمی‌تواند ببیند** (مگر گوشی روت یا آلوده باشد):

- کتابی که باز کرده‌اید، متن آن، ویرایش‌ها، تنظیمات و صدای ضبط‌شده‌ی شما. این‌ها در پوشه‌ی خصوصی کتاب‌خوان هستند و اندروید دست برنامه‌های دیگر را از آن کوتاه می‌کند.
- صفحه‌ی کتاب‌خوان. به‌طور پیش‌فرض هیچ برنامه‌ای نمی‌تواند از آن عکس یا فیلم بگیرد و در فهرست برنامه‌های اخیر هم متن دیده نمی‌شود (در تنظیمات می‌شود این را برداشت).
- صدایی که کتاب‌خوان پخش می‌کند: برنامه‌های دیگر اجازه‌ی ضبط آن را ندارند.
- کتاب‌خوان اینترنت ندارد؛ پس خودش هم چیزی به جایی نمی‌فرستد.

**آنچه برنامه‌ی دیگر می‌تواند ببیند:**

- **این‌که کتاب‌خوان روی گوشی نصب است.** هر فروشگاه و بسیاری از برنامه‌ها فهرست برنامه‌های نصب‌شده را می‌بینند. این را نمی‌شود پنهان کرد.
- **اگر «باز کردن فایل از برنامه‌های دیگر» را روشن کنید، بیشتر.** این گزینه (تنظیمات ← «امنیت») از اول خاموش است. وقتی روشن است، هر برنامه‌ای که از گوشی بپرسد «چه برنامه‌هایی PDF باز می‌کنند؟» نام کتاب‌خوان را هم می‌شنود، پس آسان‌تر می‌فهمد که نصب است؛ و برنامه‌ای که فایل را از آن می‌فرستید می‌تواند بفهمد که آن را با کتاب‌خوان باز کرده‌اید. کتاب‌خوان برای این کار هیچ اجازه‌ی تازه‌ای نمی‌گیرد. فقط همان یک فایل را از برنامه‌ی دیگر می‌گیرد، نه نشانی اینترنتی، و اگر قفل برنامه روشن باشد، تا رمز را وارد نکنید هیچ چیز از فایل، حتی نامش را، نشان نمی‌دهد. «پاک کردن همه‌ی اطلاعات» آن را دوباره خاموش می‌کند. اگر لازمش ندارید، خاموش بگذارید.
- **رونوشتی که از فایل‌ها بیرون می‌برید.** در اندروید، فایل صدایی که کتاب‌خوان می‌سازد داخل خودِ برنامه می‌ماند («🎧 فایل‌های من») و همان‌جا پخش می‌شود؛ هیچ برنامه‌ی دیگری آن را نمی‌بیند. اما اگر با «ذخیره در گوشی…» رونوشتی در حافظه‌ی مشترک (مثل پوشه‌ی Download یا Music) بگذارید، یا یک PDF ذخیره کنید: هر برنامه‌ای که «اجازه‌ی حافظه» یا «دسترسی به موسیقی و صدا» دارد می‌تواند **نام و محتوای** آن‌ها را بخواند. نام پیشنهادی فایل از نام کتاب ساخته می‌شود. روی اندروید ۱۰ و قدیمی‌تر این دسترسی گسترده‌تر است.
- **متنی که با «کپی متن صفحه» کپی می‌کنید.** روی اندروید ۹ و قدیمی‌تر هر برنامه‌ای می‌تواند پنهانی حافظه‌ی کپی (کلیپ‌بورد) را بخواند.
- **آنچه تایپ می‌کنید** (متنی که می‌نویسید، رمز PDF) از صفحه‌کلید گوشی می‌گذرد. صفحه‌کلیدی که خودتان نصب کرده‌اید می‌تواند آن را ببیند.
- برنامه‌ای که به آن «دسترس‌پذیری» (Accessibility) داده‌اید می‌تواند هر چه روی صفحه است بخواند. این اجازه را به برنامه‌ای که نمی‌شناسید ندهید.

**توصیه:**

- فایل صدا را داخل کتاب‌خوان نگه دارید و همان‌جا گوش کنید. اگر رونوشتی بیرون می‌برید، **نام فایل را عوض کنید** تا نام کتاب در آن نباشد، و بعد از شنیدن پاکش کنید.
- اجازه‌ی حافظه، موسیقی و دسترس‌پذیری را از برنامه‌هایی که به آن‌ها اعتماد ندارید بگیرید (تنظیمات گوشی ← برنامه‌ها ← مجوزها).
- روی گوشی قدیمی (اندروید ۹ و پایین‌تر) از «کپی متن صفحه» برای متن حساس استفاده نکنید.
- گوشی‌ای که دیگر به‌روزرسانی امنیتی نمی‌گیرد در برابر برنامه‌ی بدخواه محافظت کمتری دارد. اگر امنیتتان در خطر است، گوشی به‌روز و، اگر می‌توانید، [GrapheneOS](https://grapheneos.org) بهتر است.

### قفل برنامه

- **قفل برنامه** (تنظیمات، «قفل برنامه»؛ مانند قفل صفحه‌ی سیگنال، و تا خودتان روشنش نکنید خاموش است): برنامه هنگام باز شدن و بعد از مدتی که انتخاب می‌کنید (از ۱ دقیقه تا ۱ ساعت، یا فقط هنگام باز شدن) رمزی را که خودتان گذاشته‌اید می‌پرسد. تا قفل است، خودِ برنامه همه‌ی درخواست‌ها را رد می‌کند، نه فقط صفحه. رمز هیچ‌جا نگه داشته نمی‌شود؛ فقط یک نمک تصادفی و چکیده‌ی Argon2id آن (۶۴ مگابایت، ۳ دور؛ رمزهای نسخه‌های قبلی با PBKDF2 همچنان کار می‌کنند و هنگام تغییر رمز ارتقا می‌یابند) در پرونده‌ای که فقط حساب خودتان می‌خواند. بعد از پنج رمز اشتباه باید صبر کنید (۳۰ ثانیه، و هر بار بیشتر تا یک ساعت)، و این صبر با بستن برنامه برنمی‌گردد. **این قفل جلوی استفاده‌ی دیگران از برنامه را روی دستگاهِ روشن و بازِ شما می‌گیرد.** تا روشن است، اطلاعات داخل خودِ برنامه (تنظیمات، صدای ضبط‌شده، ویرایش‌ها، نشانه‌ها و یادداشت‌ها، نسخه‌های «کتاب‌های اخیر» و «فهرست شنیدن») هم با XChaCha20-Poly1305 و کلیدی برگرفته از رمز شما رمزگذاری می‌شود؛ ولی کتاب‌ها و فایل‌های PDF و صدا که در پوشه‌های دیگر دستگاه‌اند نه (برای آن‌ها، FileVault یا رمزگذاری خودِ گوشی را روشن کنید). رمزِ فراموش‌شده را نمی‌شود بازیابی کرد: صفحه‌ی قفل «پاک کردن همه‌ی اطلاعات و شروع دوباره» را دارد که اطلاعات برنامه (ویرایش‌ها، صدای ضبط‌شده، تنظیمات، فایل‌های صدایی که داخل خودِ برنامه‌اند) و خودِ قفل را پاک می‌کند و به کتاب‌ها و فایل‌هایی که جای دیگر دارید دست نمی‌زند.

</div>

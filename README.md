# Ketab Khan (کتاب‌خوان)

Reads books aloud in Farsi and translates foreign books into Farsi, entirely on your own device. Free, with no account, no ads,
no tracking and no internet connection. For **Mac, Android and Windows** (Windows is experimental).

<div dir="rtl">

کتاب‌خوان کتاب‌ها را به فارسی با صدای بلند می‌خواند و کتاب‌های خارجی را به فارسی ترجمه می‌کند؛ همه‌چیز فقط روی دستگاه خود شما انجام می‌شود. رایگان است و حساب کاربری، تبلیغ، ردیابی و اتصال به اینترنت ندارد. برای **مک، اندروید و ویندوز** (نسخه‌ی ویندوز آزمایشی است).

**[راهنمای فارسی پایین همین صفحه است.](#راهنمای-فارسی)**

</div>

## Download

Get the files from the **[Releases page](../../releases/latest)**. Every platform has a small and a large download, because for
many readers every megabyte is expensive. **If your connection is slow or costly, take the Light one.**

| Device | File | Size | What it has |
|---|---|---|---|
| Android, Light (new app) | `KetabKhan-Android-lite.apk` | about 0.26 GB | Reads Farsi books, pictures and typed text aloud; saves sound. **No translation.** |
| Android, full (new app) | `KetabKhan-Android.apk` | about 0.86 GB | The same, and translates foreign books into Farsi. |
| Mac, Light | `KetabKhan-Mac-lite.dmg` | about 0.45 GB, one file | Reads Farsi aloud, saves sound, reads scanned pages. **No translation, no dictation.** |
| Mac, medium | `KetabKhan-Mac-medium.dmg` | about 1 GB, one file | The same, and translates with the smaller model (the one the phone uses). |
| Mac, full | `KetabKhan-Mac.dmg` **and** every `KetabKhan-Mac.00x.dmgpart` | about 5 GB, three files | The best translation model and dictation (speech to text). |
| Windows, Lite (experimental) | `KetabKhan-Windows-lite-experimental.zip` | about 0.2 GB | No translation. |
| Windows, full (experimental) | `KetabKhan-Windows-full-experimental.zip` | about 0.75 GB | With translation (the smaller model). |

**Mac:** an Apple Silicon Mac (M1 or newer) with macOS 13.4 or newer. For the full download put all three files in one folder, then
open the `.dmg`. Drag the app to Applications. The first time, macOS warns you, because this free app is not signed with a paid
Apple Developer ID: try to open the app, then go to **System Settings → Privacy & Security** and choose **Open Anyway**.
The full version needs about 7 GB of disk and 16 GB of memory is recommended; the Lite one runs on any Apple Silicon Mac.

**Android:** reading and MP3 export continue with the screen off. Reading has a private notification with pause, resume and stop;
it never shows the book's title or text. Scanned PDF pages are prepared with OCR before background reading starts, so keep the app visible
until preparation finishes. Keep Ketab Khan on screen when export speed matters: Android may give background work less processing time.
Cancelling audio export keeps completed audio as a playable file marked «ناقص»; nothing is saved if no audio is ready.
Text editing keeps your reading position, and «بازگرداندن آخرین ویرایش» reverses the last paragraph or word change while the book stays open.

**Android:** an arm64 phone with Android 8 or newer and Android System WebView 133 or newer. Open the file and allow installing
from this source when Android asks. Both new editions use the same new key and package name (`org.khana.reader.next`), so they can update each other. The earlier `org.khana.reader` app stays installed separately. Its books, settings, and corrections do not move automatically into the new app. Keep the old app until you have exported what you need.

**Windows:** Windows 10 or 11 (64-bit) with Microsoft's Edge WebView2 (Windows 11 has it). Unzip the whole folder and double-click
`KetabKhan.exe`. It saves WAV instead of MP3 and has no translated PDF yet.

> **Please note, honestly:** the Mac app is the only one used every day by a person. The Android app has not yet been tried on a
> real phone (it has been run and timed on one tablet), and the Windows app has only been run by GitHub's own build computers. If something goes wrong, please open an
> [issue](../../issues). Don't attach books you would not like to make public.

## Check that your download is the real one

1. **Download only from this GitHub page** (`github.com/Staysafe2022/ketabkhan`), not from channels, groups or other sites.
2. **Compare the file's SHA-256 with `SHA256SUMS.txt` of the same release.** On a Mac or Linux: `shasum -a 256 FILE`. On Windows
   (PowerShell): `Get-FileHash FILE`. The two codes must be exactly the same.
3. **Android:** the new `org.khana.reader.next` APKs share one key. Its certificate's SHA-256 fingerprint is
   `EA:5A:BD:6B:BA:AC:8D:EB:50:DF:CA:F1:4F:71:0D:02:7E:50:02:14:C3:84:98:00:F1:22:79:42:90:74:95:0F`
   (`apksigner verify --print-certs FILE.apk` shows it). The older `org.khana.reader` release has a different signing certificate. Android refuses to install an update signed with another key.
4. Or verify a downloaded folder / APK locally in one command: `bash tools/verify_release.sh dist/`.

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
  the Mac it runs in a separate process with its own address, cut off from the reading screen and from your saved corrections.
- **Limits protect the device:** a page that claims to be enormous is drawn smaller, huge pictures are refused, and a file over
  300 MB is not opened.
- **Advertising and junk text** (site addresses stamped on every page, "downloaded from…" lines) are left out of the reading where
  the app can tell; you can remove any paragraph yourself with «✎ ویرایش متن».
- **Honest limit:** no program can promise that a hostile file is harmless. Keep your system and (on Android) "Android System
  WebView" updated, and don't open files from people you have reason to fear.

**What stays on your device, and how to remove it:**

- The app keeps only: your settings, your own corrections to a book's text (they contain sentences of the book), your list of
  pronunciation fixes, your recorded voice if you made one, your place in a book (under a code, not its name), and the bookmarks and
  notes you make. Names and copies of books are kept only if you switch on «کتاب‌های اخیر» (recent books).
- **Settings → «پاک کردن همه‌ی اطلاعات» (delete all the data)** removes all of that at once. The app also clears its unfinished
  temporary sound files every time it starts.
- **MP3, WAV and PDF files you saved, and the books themselves, are your own files:** the app does not delete them. Delete them
  yourself if they should not be found.
- Use a screen lock and your device's encryption. On Android, [GrapheneOS](https://grapheneos.org) gives the strongest protection we know of.

**What another app on the phone (a store app, for example) can see of Khana.** It cannot see what you read: the open book, your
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

## What it does

- **Reads aloud** in Farsi with a natural-sounding voice (two to choose from: the app owner's own voice and a woman's voice donated to the public domain), and saves the reading as **MP3** or **WAV** (on the Mac also **M4A**).
- **Reads a text you type or paste** («✎ نوشتن متن»), and reads the text of **pictures** (a photo of a page, a screenshot) with OCR.
- **Lets you correct the text in the page itself:** «✎ ویرایش متن» makes every paragraph a box you can type in, select in and
  delete from; a word can be changed or removed in the whole book. Corrections reach the reading, the MP3 and the PDF.
- **Opens** PDF, EPUB, FB2, PowerPoint (`.pptx`), Word (`.docx`) and plain text. On the Mac also older Word files, RTF, ODT and HTML.
  A file can also be opened from another app: "Open With" in Finder or a drop on the Dock icon (Mac), "Open with" (Windows), and
  "Open with" or "Share" on Android, where it is [off until you switch it on](#staying-safe-with-books-and-pdfs).
- **Translates** from English, Dutch, German, French, Spanish, Italian, Portuguese, Turkish and Polish into Farsi, reads the
  translation, and can save it as a **Farsi PDF** (not in the Lite versions).
- **Reads scanned pages** with OCR, and **opens password-protected PDFs** (the password is used to open the file and is never
  written to storage or sent anywhere).
- **Leaves out what is not the book** as far as it can tell: page numbers, running heads, footnotes, indexes and the like.
- **Can read in your own voice** («صدای من»). Please use only your own voice: copying someone's voice without their consent is
  forbidden by the speech model's terms.

## Made to be usable without good eyesight

- One-tap low-vision mode with larger, bolder text and high-contrast colors; text size up to 72; fourteen looks to choose from (light and dark ones, one that follows the device, warm paper, a warm night light, black, black-and-yellow, glass and 3D); follows the system's
  "increase contrast" and "reduce motion" settings.
- Everything works from the keyboard: <kbd>Space</kbd> read or pause, <kbd>←</kbd> <kbd>→</kbd> pages, <kbd>⌘[</kbd> <kbd>⌘]</kbd> speed, <kbd>⌘,</kbd> settings.
- Built for screen readers (VoiceOver, TalkBack): buttons are named, messages and page changes are announced, and a window that
  opens takes the focus and gives it back when it closes. This has not yet been checked by a blind reader: please tell us what fails.
- The word being read is marked, and the reading can start from any sentence you click.

## How it works

Everything runs on your device; nothing is sent anywhere.

```mermaid
flowchart LR
  A["Book, PDF or scanned page"] --> B["Rust engine"]
  B --> C["Lines, paragraphs and word repair"]
  B --> D["Translation (Hy-MT3 with llama.cpp, NLLB with CTranslate2)"]
  B --> E["Speech (ONNX Runtime)"]
  B --> F["Scanned pages (PaddleOCR)"]
  C --> G["Reading page in the system web view"]
  D --> G
  E --> G
  F --> G
  H["pdf.js in a sandboxed frame"] --> G
  I["GrapheneOS PDF Viewer design"] -.-> H
  G --> J["Android shell (Kotlin)"]
  G --> K["Mac and Windows shells"]
```

| Language | Used for |
| --- | --- |
| Rust | The engine: text, translation, speech, OCR, and the core of the Mac and Windows apps |
| Kotlin | The Android app shell: the main screen, background services, and export |
| JavaScript, HTML and CSS | The reading page and the sandboxed PDF frame |
| Shell and PowerShell | Building the Android, Mac and Windows packages, and the Windows checks |

Python and Swift are used only in the developer tools and tests, not in the app.

GrapheneOS: the safety design of the PDF handling follows the [GrapheneOS PDF Viewer](https://github.com/GrapheneOS/PdfViewer) (MIT licence). See the [credits](THIRD_PARTY_NOTICES.md).

- **The engine is written in Rust.** It works out a page's lines and paragraphs, decides what is body text, repairs words the PDF
  broke, translates, and makes the speech. All of it is safe Rust except one folder, `src/ffi`, where each call into a native
  library is wrapped once; the compiler refuses `unsafe` anywhere else.
- **Translation:** on Android Tencent's Hy-MT3-1.8B, run with llama.cpp's core (no network code is compiled in), with a list of words it
  does not know well (`src/hy_words.tsv`). On the Mac and Windows Meta's NLLB-200, run with CTranslate2 (3.3 billion parameters in the
  full Mac app, 600 million elsewhere).
- **Speech:** a Farsi text-to-speech model (pocket-tts-farsi-v2), run with ONNX Runtime (a version without Microsoft's usage
  reporting; the build stops if an engine has such code), with rules for numbers, names and pauses.
- **Scanned pages:** a PaddleOCR recogniser, and on the Mac also Apple's Vision. **Dictation** (Mac, full): OpenAI's Whisper, on the device.
- **PDFs:** Mozilla's pdf.js. **MP3:** LAME.
- **The reading screen is a web page** shown in the system's web view (WebKit on the Mac, Android's WebView, WebView2 on Windows),
  with a strict content policy: no outside address, no inline script, no JavaScript evaluation.
- The models are data files (weights and tables), not programs. Every part and where it comes from is listed in the
  [credits](THIRD_PARTY_NOTICES.md). No part of the app is fetched from a server when it runs.

## Privacy

- Your books stay on your device. There is no account, no analytics and no server, anywhere.
- The Android app has no internet or storage permission. Android asks for microphone access only when you choose voice editing or recording (a Lite build can also be made without it). Files are opened and saved through Android's own screens; another app can hand over a file only if you switch that on in Settings.
- The text of the open book is kept in memory while it is open and overwritten when the book is closed.
- **App lock** (Settings, «قفل برنامه»), like the screen lock of Signal and off unless you turn it on: the app asks for a password
  you chose when it starts and after the time you pick without being touched (1 minute to 1 hour, or only at start). While it is
  locked the app itself refuses every request, not just the page. The password is never kept: only a random salt and its
  PBKDF2-HMAC-SHA256 hash (600,000 rounds; a password set in an older version keeps its 300,000 until you change it) are stored, in a file only your account can read. After five wrong tries you must wait
  (30 seconds, then longer, up to an hour), and the wait survives a restart. **It is a lock on using the app on a device that is
  switched on and open.** While it is on, the app's own data (settings, recorded voice, edits, bookmarks and notes, kept copies of
  recent books) is also encrypted with a key made from your password. Books, PDF and sound files in the device's other folders
  are not (use FileVault, or the phone's own encryption, for those). A
  forgotten password cannot be recovered: the lock screen offers «erase everything and start again», which removes the app's
  data (edits, your recorded voice, settings, sound files kept inside the app) and the lock itself, and leaves the books and
  files you keep elsewhere alone.
- On the Mac the app runs in Apple's App Sandbox. It holds Apple's "outgoing network" permission only because Apple's WebKit
  needs it to start its own helper processes (the app does not open without it); the program has no network code and its page
  refuses every outside address.
- The safety design follows [GrapheneOS's PDF Viewer](https://github.com/GrapheneOS/PdfViewer): a strict content policy, no
  JavaScript evaluation, no fonts loaded by the browser, a cap on the size of a drawn page, a minimum web view version, and
  reproducible Android builds. GrapheneOS does not endorse or support this app.
- Only the owner of this repository can change it. Others can only propose changes, and nothing enters without the owner's review.

## Limits

- **Translation is done by a machine and makes mistakes,** especially with names, old spelling, poetry and technical terms.
- **The voice speaks Farsi only.** Farsi writing leaves out short vowels, so the app has to guess how a rare word or a name
  sounds, and sometimes guesses wrong. A foreign name in Latin letters is read by the English dictionary, by Dutch rules in a
  Dutch book, and otherwise by plain letter rules. You can fix any word for good: select it, choose «اصلاح تلفظ».
- **How well a book reads depends on the file.** PDFs with broken fonts, bad scans or unusual layouts can come out wrong.
- **Dictation and voice editing** (Mac) hear clear, slow speech best and make mistakes with names and in noise. Check what was written.
- One document at a time, up to 300 MB. The app never updates itself: download a new release to update.
- The translation and speech models are for **non-commercial use only**, so the apps may not be sold.

<div dir="rtl">

## راهنمای فارسی

### چه چیزی را دانلود کنم؟

فایل‌ها در صفحه‌ی **[Releases](../../releases/latest)** هستند. برای هر دستگاه یک نسخه‌ی کوچک و یک نسخه‌ی بزرگ هست، چون اینترنت برای خیلی‌ها گران است. **اگر اینترنت شما کند یا گران است، نسخه‌ی سبک را بگیرید.**

| دستگاه | فایل | حجم | چه دارد |
|---|---|---|---|
| اندروید، سبک (برنامهٔ جدید) | `KetabKhan-Android-lite.apk` | حدود ۰٫۲۶ گیگابایت | کتاب فارسی، عکس و متن تایپ‌شده را می‌خواند و صدا ذخیره می‌کند. **بدون ترجمه.** |
| اندروید، کامل (برنامهٔ جدید) | `KetabKhan-Android.apk` | حدود ۰٫۸۶ گیگابایت | همان، به‌اضافه‌ی ترجمه‌ی کتاب‌های خارجی به فارسی. |
| مک، سبک | `KetabKhan-Mac-lite.dmg` | حدود ۰٫۴۵ گیگابایت، یک فایل | فارسی را می‌خواند، صدا ذخیره می‌کند، صفحه‌ی اسکن‌شده را می‌خواند. **بدون ترجمه و بدون تبدیل گفتار به نوشته.** |
| مک، متوسط | `KetabKhan-Mac-medium.dmg` | حدود ۱ گیگابایت، یک فایل | همان، به‌اضافه‌ی ترجمه با مدل کوچک‌تر (همان مدل گوشی). |
| مک، کامل | `KetabKhan-Mac.dmg` **و** همه‌ی فایل‌های `KetabKhan-Mac.00x.dmgpart` | حدود ۵ گیگابایت، سه فایل | بهترین مدل ترجمه و تبدیل گفتار به نوشته. |
| ویندوز، سبک (آزمایشی) | `KetabKhan-Windows-lite-experimental.zip` | حدود ۰٫۲ گیگابایت | بدون ترجمه. |
| ویندوز، کامل (آزمایشی) | `KetabKhan-Windows-full-experimental.zip` | حدود ۰٫۷۵ گیگابایت | با ترجمه (مدل کوچک‌تر). |

- **مک:** مک با تراشه‌ی اپل (M1 یا جدیدتر) و macOS 13.4 یا جدیدتر. برای نسخه‌ی کامل هر سه فایل را در یک پوشه بگذارید و بعد `.dmg` را باز کنید. بار اول macOS هشدار می‌دهد، چون این برنامه‌ی رایگان امضای پولی اپل ندارد: برنامه را باز کنید، بعد در **System Settings → Privacy & Security** گزینه‌ی **Open Anyway** را بزنید.
- **اندروید:** خواندن و ساخت MP3 با صفحه‌ی خاموش ادامه دارد. برای فایل اسکن‌شده، تا آماده‌شدن متن صفحه‌ها برنامه را باز نگه دارید. ساخت صدا با صفحه‌ی روشن ممکن است سریع‌تر باشد. اگر ساخت صدا را لغو کنید، بخش آماده‌شده در یک فایل قابل‌پخش با نام «ناقص» می‌ماند؛ اگر هنوز صدایی آماده نشده باشد، فایلی ذخیره نمی‌شود.
- **اندروید:** گوشی ۶۴ بیتی (arm64) با اندروید ۸ یا بالاتر و «Android System WebView» نسخه‌ی ۱۳۳ یا جدیدتر. هنگام نصب، اندروید اجازه‌ی «نصب از این منبع» را می‌خواهد.
- **برنامهٔ جدید اندروید:** شناسهٔ `org.khana.reader.next` دارد و کنار برنامهٔ قدیمی نصب می‌شود. کتاب‌ها، تنظیمات و اصلاح‌ها خودکار منتقل نمی‌شوند. تا زمانی که داده‌های موردنیازتان را خروجی نگرفته‌اید، برنامهٔ قدیمی را پاک نکنید.
- **ویندوز:** ویندوز ۱۰ یا ۱۱ (۶۴ بیتی). پوشه را کامل از حالت فشرده درآورید و `KetabKhan.exe` را باز کنید.

> **صادقانه:** فقط نسخه‌ی مک هر روز به دست یک انسان استفاده می‌شود. نسخه‌ی اندروید هنوز روی گوشی واقعی آزمایش نشده و نسخه‌ی ویندوز فقط روی رایانه‌های ساخت GitHub اجرا شده است. اگر مشکلی دیدید در بخش [Issues](../../issues) بنویسید؛ کتابی را که نمی‌خواهید همه ببینند پیوست نکنید.

### چطور مطمئن شوم فایل دست‌کاری نشده است؟

۱. **فقط از همین صفحه‌ی GitHub دانلود کنید** (نشانی `github.com/Staysafe2022/ketabkhan`)، نه از کانال، گروه یا سایت دیگر.

۲. **کد SHA-256 فایل را با فایل `SHA256SUMS.txt` همان نسخه مقایسه کنید.** در مک یا لینوکس: `shasum -a 256 نام‌فایل` · در ویندوز (PowerShell): `Get-FileHash نام‌فایل`. دو کد باید کاملاً یکی باشند.

۳. **اندروید:** دو نسخهٔ جدید با شناسهٔ `org.khana.reader.next` با یک کلید تازه امضا شده‌اند. اثر انگشت (SHA-256) گواهی آن:

`EA:5A:BD:6B:BA:AC:8D:EB:50:DF:CA:F1:4F:71:0D:02:7E:50:02:14:C3:84:98:00:F1:22:79:42:90:74:95:0F`

اگر این کد فرق داشت، فایل از ما نیست. اندروید هم اجازه نمی‌دهد نسخه‌ای با کلید دیگر روی این برنامه نصب شود.

### کتاب و PDF را چطور امن‌تر بگیریم؟

**این‌که کتاب از کجا می‌آید از برنامه‌ای که آن را می‌خواند مهم‌تر است.**

- سایت یا کانالی که از آن دانلود می‌کنید می‌تواند ببیند **که شما چه کتابی را چه وقت گرفته‌اید.** برنامه این را نمی‌تواند عوض کند. کتاب را از منبعی بگیرید که می‌شناسید و به آن اعتماد دارید، و هر جا مهم است، با اتصالی که به آن اعتماد دارید.
- فایلی که اسمش «کتاب» است ممکن است چیز دیگری باشد: یک برنامه (`.apk`، `.exe`، `.scr`، `.dmg`) یا PDFی که برای حمله به برنامه‌ی خواننده ساخته شده است. **هرگز «برنامه‌ای که برای خواندن این کتاب لازم است» نصب نکنید.** کتاب‌خوان کتاب را باز می‌کند و هیچ‌وقت از شما نمی‌خواهد چیزی نصب کنید.
- هر برنامه‌ی کتاب‌خوانی که اینترنت، مخاطبان یا دسترسی به همه‌ی فایل‌های شما را می‌خواهد مشکوک است. کتاب‌خوان هیچ‌کدام را نمی‌خواهد.

**اگر یک PDF خراب، آلوده یا پر از تبلیغ باشد، کتاب‌خوان چه می‌کند؟**

- **هیچ چیزِ درون PDF اجرا نمی‌شود.** اسکریپت، فرم، پیوست و دستورهای «اجرا» در PDF نادیده گرفته می‌شوند. لینک‌ها باز نمی‌شوند: برنامه اصلاً نمی‌تواند نشانی اینترنتی باز کند.
- **هیچ چیز بیرون فرستاده نمی‌شود.** برنامه‌ی اندروید اجازه‌ی اینترنت ندارد؛ در همه‌ی دستگاه‌ها برنامه کد شبکه ندارد و صفحه‌ی آن هر نشانی بیرونی را رد می‌کند. یک PDF آلوده نمی‌تواند از راه این برنامه با جایی تماس بگیرد.
- **PDF در یک اتاق قفل‌شده خوانده می‌شود.** PDF را pdf.js (ساخت موزیلا، به‌روز) در محیطی جداشده و بدون هیچ مجوزی باز می‌کند. در مک، این بخش در پردازه‌ای جدا اجرا می‌شود و به صفحه‌ی خواندن و ویرایش‌های شما دسترسی ندارد.
- **محدودیت‌ها از دستگاه محافظت می‌کنند:** صفحه‌ای که ادعا می‌کند بسیار بزرگ است کوچک‌تر کشیده می‌شود، تصویر خیلی بزرگ پذیرفته نمی‌شود و فایل بزرگ‌تر از ۳۰۰ مگابایت باز نمی‌شود.
- **تبلیغ و متن اضافه** (نشانی سایت روی هر صفحه، خط «دانلود شده از…») تا جایی که برنامه تشخیص دهد خوانده نمی‌شود؛ هر بند را هم خودتان می‌توانید با «✎ ویرایش متن» حذف کنید.
- **محدودیت، صادقانه:** هیچ برنامه‌ای نمی‌تواند قول بدهد که یک فایل دشمنانه بی‌خطر است. سیستم‌عامل و (در اندروید) «Android System WebView» را به‌روز نگه دارید و فایلِ کسی را که از او می‌ترسید باز نکنید.

**چه چیزی روی دستگاه می‌ماند و چطور پاک می‌شود؟**

- برنامه فقط این‌ها را نگه می‌دارد: تنظیمات، ویرایش‌های خود شما در متن کتاب (که جمله‌هایی از کتاب در آن‌هاست)، فهرست اصلاح تلفظ، صدای ضبط‌شده‌ی شما اگر ساخته باشید، جای خواندن شما (با یک کد، نه با نام کتاب)، و نشانه‌ها و یادداشت‌هایی که می‌گذارید. نام و نسخه‌ی کتاب‌ها فقط وقتی نگه داشته می‌شود که خودتان «کتاب‌های اخیر» را روشن کنید.
- **تنظیمات ← «پاک کردن همه‌ی اطلاعات»** همه‌ی این‌ها را یک‌جا پاک می‌کند. برنامه هر بار که باز می‌شود فایل‌های صوتی نیمه‌کاره‌ی موقت خودش را هم پاک می‌کند.
- **فایل‌های MP3، WAV و PDF که ذخیره کرده‌اید، و خودِ کتاب‌ها، فایل‌های خود شما هستند:** برنامه آن‌ها را پاک نمی‌کند. اگر نباید پیدا شوند، خودتان پاکشان کنید.
- قفل صفحه و رمزگذاری دستگاه را روشن نگه دارید. در اندروید، [GrapheneOS](https://grapheneos.org) قوی‌ترین محافظتی است که می‌شناسیم. (GrapheneOS این برنامه را تأیید یا پشتیبانی نمی‌کند.)

### کافه‌بازار و فروشگاه‌های داخلی

**کتاب‌خوان در کافه‌بازار، مایکت یا هیچ فروشگاه دیگری منتشر نشده است.** تنها جای رسمی آن همین صفحه‌ی GitHub است. اگر جایی برنامه‌ای با این نام دیدید، از ما نیست؛ ممکن است دست‌کاری شده باشد. پیش از نصب، اثر انگشت امضا را که بالاتر آمده مقایسه کنید.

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

### برنامه چه می‌کند؟

- متن فارسی را با صدای طبیعی **می‌خواند** (سه مدل صدا؛ دو تا را صاحبانشان به مالکیت عمومی بخشیده‌اند) و خواندن را به صورت **MP3** یا **WAV** ذخیره می‌کند.
- **متنی که خودتان می‌نویسید** («✎ نوشتن متن») و متن **عکس‌ها** را هم می‌خواند.
- **ویرایش در خودِ صفحه:** با «✎ ویرایش متن» هر بند جایی برای نوشتن می‌شود: انتخاب کنید، بنویسید، با کلید Delete پاک کنید. یک کلمه را می‌شود در همه‌ی کتاب عوض یا حذف کرد. ویرایش‌ها در خواندن، MP3 و PDF هم اثر می‌کنند.
- PDF، EPUB، FB2، پاورپوینت، ورد و متن ساده را **باز می‌کند**؛ صفحه‌ی اسکن‌شده و PDF رمزدار را هم. فایل را از برنامه‌های دیگر هم می‌شود به آن داد: با «Open With» در Finder یا انداختن روی نشان برنامه در Dock (مک)، با «Open with» (ویندوز)، و با «باز کردن با» یا «هم‌رسانی» (اندروید؛ از اول خاموش است و در تنظیمات، بخش «امنیت»، روشن می‌شود).
- از انگلیسی، هلندی، آلمانی، فرانسوی، اسپانیایی، ایتالیایی، پرتغالی، ترکی و لهستانی به فارسی **ترجمه می‌کند** و ترجمه را به صورت **PDF فارسی** ذخیره می‌کند (در نسخه‌های سبک نیست).
- می‌تواند با **صدای خود شما** بخواند («صدای من»). فقط صدای خودتان را به کار ببرید.
- **قفل برنامه** (تنظیمات، «قفل برنامه»؛ مانند قفل صفحه‌ی سیگنال، و تا خودتان روشنش نکنید خاموش است): برنامه هنگام باز شدن و بعد از مدتی که انتخاب می‌کنید (از ۱ دقیقه تا ۱ ساعت، یا فقط هنگام باز شدن) رمزی را که خودتان گذاشته‌اید می‌پرسد. تا قفل است، خودِ برنامه همه‌ی درخواست‌ها را رد می‌کند، نه فقط صفحه. رمز هیچ‌جا نگه داشته نمی‌شود؛ فقط یک نمک تصادفی و چکیده‌ی PBKDF2-HMAC-SHA256 آن (۶۰۰٬۰۰۰ دور؛ رمزی که در نسخه‌های قدیمی گذاشته‌اید تا عوضش نکنید همان ۳۰۰٬۰۰۰ دور را دارد) در پرونده‌ای که فقط حساب خودتان می‌خواند. بعد از پنج رمز اشتباه باید صبر کنید (۳۰ ثانیه، و هر بار بیشتر تا یک ساعت)، و این صبر با بستن برنامه برنمی‌گردد. **این قفل جلوی استفاده‌ی دیگران از برنامه را روی دستگاهِ روشن و بازِ شما می‌گیرد.** تا روشن است، اطلاعات داخل خودِ برنامه (تنظیمات، صدای ضبط‌شده، ویرایش‌ها، نشانه‌ها و یادداشت‌ها، نسخه‌های «کتاب‌های اخیر») هم با رمز شما رمزگذاری می‌شود؛ ولی کتاب‌ها و فایل‌های PDF و صدا که در پوشه‌های دیگر دستگاه‌اند نه (برای آن‌ها، FileVault یا رمزگذاری خودِ گوشی را روشن کنید). رمزِ فراموش‌شده را نمی‌شود بازیابی کرد: صفحه‌ی قفل «پاک کردن همه‌ی اطلاعات و شروع دوباره» را دارد که اطلاعات برنامه (ویرایش‌ها، صدای ضبط‌شده، تنظیمات، فایل‌های صدایی که داخل خودِ برنامه‌اند) و خودِ قفل را پاک می‌کند و به کتاب‌ها و فایل‌هایی که جای دیگر دارید دست نمی‌زند.

### برای کسانی که خوب نمی‌بینند

- دکمه‌ها و نوشته‌های بزرگ؛ اندازه‌ی قلم تا ۷۲؛ چهارده پوسته: روشن و تیره، خودکار (هماهنگ با دستگاه)، سپیا (کاغذ گرم)، «نور شب» (گرم، برای شب)، سیاه، سیاه‌وزرد، شیشه‌ای و سه‌بعدی؛ از تنظیم «تضاد بیشتر» و «حرکت کمتر» سیستم پیروی می‌کند.
- همه‌چیز با صفحه‌کلید کار می‌کند: <kbd>Space</kbd> خواندن یا مکث، <kbd>←</kbd> <kbd>→</kbd> صفحه‌ی بعد و قبل.
- برای صفحه‌خوان‌ها (VoiceOver، TalkBack) ساخته شده: دکمه‌ها نام دارند، پیام‌ها و عوض شدن صفحه گفته می‌شود. هنوز یک کاربر نابینا آن را نیازموده است؛ اگر جایی کار نکرد به ما بگویید.
- کلمه‌ای که خوانده می‌شود نشان‌دار است و می‌شود خواندن را از هر جمله شروع کرد.

### محدودیت‌ها

- **ترجمه ماشینی است و اشتباه دارد،** به‌ویژه در نام‌ها، املای قدیمی، شعر و واژه‌های تخصصی.
- **صدا فقط فارسی است.** خط فارسی مصوت‌های کوتاه را نمی‌نویسد؛ پس برنامه باید تلفظ واژه‌ی کم‌کاربرد یا نام را حدس بزند و گاهی اشتباه می‌کند. نام خارجی با حروف لاتین با واژه‌نامه‌ی انگلیسی، در کتاب هلندی با قاعده‌های هلندی، و وگرنه با قاعده‌ی ساده‌ی حروف خوانده می‌شود. هر کلمه را می‌توانید برای همیشه درست کنید: آن را انتخاب کنید و «اصلاح تلفظ» را بزنید.
- **کیفیت خواندن به خود فایل بستگی دارد.** PDF با فونت خراب، اسکن بد یا صفحه‌آرایی غیرمعمول ممکن است درست خوانده نشود.
- **تبدیل گفتار به نوشته و ویرایش با صدا** (مک) گفتار روشن و آرام را بهتر می‌شنود و در نام‌ها و جای پرسروصدا اشتباه می‌کند. نوشته را بازبینی کنید.
- هر بار یک سند، تا ۳۰۰ مگابایت. برنامه خودش را به‌روز نمی‌کند: برای به‌روزرسانی نسخه‌ی تازه را دانلود کنید.
- مدل‌های ترجمه و گفتار فقط برای استفاده‌ی غیرتجاری‌اند؛ پس برنامه را نمی‌توان فروخت.

### مشکل یا پرسش؟

در بخش [Issues](../../issues) بنویسید. مشکل امنیتی را طبق [SECURITY.md](SECURITY.md) گزارش کنید.

</div>

## Licence

**In plain words:** Ketab Khan is free to use, copy and share, and it is **not for sale and never will be**. Please do not sell it or
put it in a paid product.

- **Our own code** is under the [MIT licence](LICENSE).
- **The translation and speech models are for non-commercial use only** (CC BY-NC 4.0). This is the reason the complete apps may not
  be sold.
- **One pronunciation word list inside the program is under the GNU GPL** (Kaamel-Dict). If you copy or change the complete
  apps, keep that file under its GPL terms and pass the source on, as the GPL asks.
- Every model, word list and library, with its author and licence, is in [credits and licences](THIRD_PARTY_NOTICES.md), including our
  thanks to GrapheneOS.

Using the app, reading with it and giving it to a friend are all fine. If you plan to do anything else with it, read the credits
first; this page is a plain summary and not legal advice.

**به زبان ساده:** کتاب‌خوان رایگان است؛ می‌توانید آن را استفاده کنید، نسخه بردارید و به دیگران بدهید. **برای فروش نیست و هیچ‌وقت نخواهد بود.**
لطفاً آن را نفروشید و در محصول پولی نگذارید.

- **کد خودِ ما** با پروانه‌ی [MIT](LICENSE) است.
- **مدل‌های ترجمه و گفتار فقط برای کار غیرتجاری‌اند** (CC BY-NC 4.0)؛ به همین دلیل نسخه‌ی کامل برنامه را نباید فروخت.
- **یک فهرست تلفظ در دل برنامه با پروانه‌ی GNU GPL است** (Kaamel-Dict). اگر نسخه‌ی کامل را کپی یا تغییر می‌دهید، آن فایل باید با همان شرط‌های GPL بماند و متن برنامه را هم بدهید.
- نام و پروانه‌ی همه‌ی مدل‌ها، فهرست‌ها و کتابخانه‌ها در [منابع و پروانه‌ها](THIRD_PARTY_NOTICES.md) آمده است.

استفاده، خواندن با برنامه و دادنش به دوستتان کاملاً آزاد است. اگر کار دیگری می‌خواهید بکنید، اول آن صفحه را بخوانید؛ این خلاصه راهنمای حقوقی نیست.

## Building from source

The models and prebuilt libraries are too large for this repository; the credits list where each comes from.
`tools/make_app.sh` builds the Mac app, `tools/make_release.sh` the three Mac downloads, and `android/build.sh` the Android app
(`KHANA_LITE=1` for the Lite one). The Windows app is built by GitHub (`.github/workflows/windows.yml`), with every outside step
pinned to an exact commit. A release of your own needs your own Android signing key.

**Tests.** `cargo test --release` tries the engine; `tests/screens/mac.sh` tries the screens (the real page with the real engine, at the
size of a window, a phone, and a phone held sideways); GitHub runs both on every change (`.github/workflows/tests.yml`).
`tests/screens/android.py` does the same inside the Android app on an emulator, and tries what only a phone can show: reading with the
screen off, the headphone's buttons, "open with", saving files, Back, the lock, and an update over the version before it.

## Making Ketab Khan for another language

Ketab Khan is open source, and you are welcome to make a reader for your own language from it. Please give it another name and icon,
so that people can tell the two apps apart, and keep the credits and the non-commercial rule of the models. What is Persian-specific:

| Part | Where | What to change |
|---|---|---|
| Words on the screen | `web/index.html`, `web/app.js` | Translate the text; set `lang` and `dir` (`ltr` for left-to-right scripts) on `<html>`. |
| Cleaning the text | `src/normfa.rs`, `src/text.rs` | Letter forms, digits and spacing rules of your script. |
| Pronunciation | `src/g2p.rs`, `src/lexicon.rs`, `src/phon.rs` | The rules and word list that turn written words into sounds. A language whose spelling shows all vowels needs far less here than Persian. |
| Voice | `models/voices`, `src/tts.rs`, `src/voice.rs` | A text-to-speech model trained on your language, and its voice samples. |
| Listening check | `models/asr`, `src/asr.rs` | A [Vosk](https://alphacephei.com/vosk/models) model for your language, used to catch a misread sentence. |
| Translation | `models/translate`, `src/translate.rs` | NLLB-200 already covers about 200 languages; set your language's code. Hy-MT3 is asked in words (`hy_words`), and needs its own word list (`src/hy_words.tsv`). |
| Scanned pages | `models/ocr`, `src/ocr.rs` | A PaddleOCR recogniser for your script. |

### A developer build

1. Install Rust (`rustup`), and for Android the toolchain that `android/build.sh` names (Android SDK, NDK, JDK, the Kotlin compiler).
2. Put the models in `models/` as listed in `MODELS.sha256`, and check them with `shasum -a 256 -c MODELS.sha256`.
3. Run the tests: `cargo test --release`, then `cargo build --release` and `tests/screens/mac.sh`.
4. Build: `tools/make_app.sh` (Mac), `KHANA_LITE=1 android/build.sh` (Android, Lite version), or the Windows workflow.
5. Make your **own** Android signing key; never use or ask for someone else's.

The app must stay fully offline: it opens no network connection, and `unsafe` code is kept in `src/ffi` only. Please keep it so.

## Is the code here the real code?

Only this repository and its Releases page are the source. Before installing, compare your download with `SHA256SUMS.txt` of the
release, and on Android check that the signing certificate matches the one in this README. A copy elsewhere (Telegram, other sites)
is safe only if its SHA-256 matches. Every change to the code is visible in the history of this repository.

## Donate

Ketab Khan is free and asks for nothing. If you want to give, please **donate to the [GrapheneOS](https://grapheneos.org/donate) team**:
their free, private and secure Android protects people far more than any single app can, and much of Ketab Khan's care for safety comes
from their work.

<div dir="rtl" lang="fa">

### ساختن کتاب‌خوان برای زبانی دیگر

کد کتاب‌خوان آزاد است و می‌توانید از آن برنامه‌ای برای زبان خودتان بسازید؛ لطفاً نام و نشانه‌ی دیگری به آن بدهید و قدردانی‌ها و شرط غیرتجاری مدل‌ها را نگه دارید. جدول بالا نشان می‌دهد کدام بخش‌ها مخصوص فارسی‌اند. برنامه باید کاملاً بدون اینترنت بماند.

### کمک مالی

کتاب‌خوان رایگان است و چیزی نمی‌خواهد. اگر می‌خواهید کمک کنید، لطفاً به [تیم GrapheneOS](https://grapheneos.org/donate) کمک کنید.

</div>

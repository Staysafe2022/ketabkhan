# Ketab Khan (کتاب‌خوان)

Reads books aloud in Farsi and translates foreign books into Farsi, entirely on your own device. Free: no account, no ads, no
tracking and no internet connection. For **Mac, Android and Windows** (Windows is experimental). Current version: **2.05**
(December 2026).

<div dir="rtl">

کتاب‌خوان کتاب‌ها را به فارسی با صدای بلند می‌خواند و کتاب‌های خارجی را به فارسی ترجمه می‌کند، همه روی دستگاه خود شما. رایگان است؛ بدون حساب، تبلیغ، ردیابی و اینترنت. **[راهنمای فارسی پایین همین صفحه است.](#راهنمای-فارسی)**

</div>

## What it does

- **Reads aloud** in natural Farsi, with four voices (one man, three women), and saves the reading as MP3 or WAV (also M4A on the Mac).
- **Opens** PDF, EPUB, FB2, Word, PowerPoint and text files, and reads photos and scanned pages. A file can also be opened from another app.
- **Translates** English, Dutch, German, French, Spanish, Italian, Portuguese, Turkish, Azerbaijani and Polish into Farsi (not in the Light downloads), and can save the translation as a Farsi PDF (not yet on Windows).
- **You can correct it:** edit the text on the page, fix how a word is said, write your own text, or read with your own voice.
- **Speech practice:** read together with a quiet guiding voice, hear yourself with a short delay, practise sound pairs, watch loudness and pitch.
- **Easy to see and use:** large buttons and text (up to 72), fourteen looks, keyboard, screen readers (VoiceOver, TalkBack).
- **A bookshelf comes with it:** 47 Persian stories and writings.

## Download

From the **[Releases page](../../releases/latest)**. If your connection is slow or costly, take a Light one.

| Device | File | Size | |
|---|---|---|---|
| Android, Light | `KetabKhan-Android-lite.apk` | ~0.3 GB | No translation |
| Android, full | `KetabKhan-Android.apk` | ~1.7 GB | With translation |
| Mac, Light | `KetabKhan-Mac-lite.dmg` | ~0.2 GB | No translation, no dictation |
| Mac, full | `KetabKhan-Mac-full.dmg` | ~1.6 GB | With translation |
| Windows, Light (experimental) | `KetabKhan-Windows-lite.zip` | ~0.3 GB | No translation |
| Windows, full (experimental) | `KetabKhan-Windows-full.zip` | ~1.6 GB | With translation |

- **Mac:** Apple chip (M1 or newer), macOS 13.4 or newer. For the full download keep both files in one folder and open the `.dmg`.
  The first time, open the app, then **System Settings → Privacy & Security → Open Anyway** (it is not signed with a paid Apple ID).
- **Android:** an arm64 phone with Android 8 or newer and Android System WebView 133 or newer. Allow installing when Android asks.
  Reading and saving sound go on with the screen off.
  This app (`org.khana.reader.next`) does not take over books or settings from the older `org.khana.reader`.
- **"File might be harmful" on Android?** This is Chrome's general warning for app files (APK). It does not mean a virus was found.
  On 25 December 2026 none of 63 virus scanners flagged the Light file of 2.03: [see the scan](https://www.virustotal.com/gui/file/5e161dbaa55a93e99071faff33371859e6b28a49ea6096f4f8d7b689f44274c1).
  Google may also say that Play Protect "hasn't seen this app before". Download the app only from this GitHub page. If a message
  names a virus or calls the file dangerous, do not install it, and tell us in [Issues](../../issues).
- **Windows:** 10 or 11, 64-bit. Unzip the whole folder and start `KetabKhan.exe`. It saves WAV, not MP3.

> **Honestly:** only the Mac app is used every day by a person. The Android app has been tried on one tablet, not yet on a phone;
> the Windows app has only run on GitHub's computers. Please report problems in [Issues](../../issues).

## Check your download

Download **only from this page**: it is not on Cafe Bazaar, Myket or any other store ([why](SAFETY.md)). Compare the file's
SHA-256 with `SHA256SUMS.txt` of the same release (`shasum -a 256 FILE`, or `Get-FileHash FILE` on Windows). The Android app is
signed with the certificate
`EA:5A:BD:6B:BA:AC:8D:EB:50:DF:CA:F1:4F:71:0D:02:7E:50:02:14:C3:84:98:00:F1:22:79:42:90:74:95:0F`
(`apksigner verify --print-certs FILE.apk`).

## Privacy and safety

- **Nothing leaves your device:** no account, no server, no analytics, no network code. The Android app has no internet or storage permission.
- **PDFs are opened by Mozilla's pdf.js in a sandbox**, and nothing inside them runs. The design follows
  [GrapheneOS's PDF Viewer](https://github.com/GrapheneOS/PdfViewer) (GrapheneOS does not endorse this app).
- **App lock** (off until you turn it on): a password, and the app's own data is then encrypted.
- **[Safety guide](SAFETY.md):** safer downloads, what other apps can see, what stays on your device. Security problems: [SECURITY.md](SECURITY.md).

## How it works

```mermaid
flowchart TB
  A["Book, PDF, photo or text"] --> B["Rust engine:<br>lines, paragraphs, word repair"]
  B --> C["Pronunciation<br>(Homo-GE2PE + word lists)"]
  C --> D["Voice<br>(pocket-tts-farsi, ONNX Runtime)"]
  B --> E["Translation<br>(Hy-MT3, llama.cpp)"]
  E --> C
  F["pdf.js in a sandbox"] --> B
  G["Scanned page<br>(ParisaOCR)"] --> B
  D --> H["Screen: Native Kotlin UI (Android)<br>or isolated WebView in Rust (Mac, Windows)"]
  B --> H
```

| Built with | For |
|---|---|
| **Rust** | The entire core engine (text, pronunciation, speech, translation, scanned pages, crypto, vault), pure-Rust macOS/Windows system FFI, desktop apps, and `khana-tools` build verifier. `unsafe` code isolated in `src/ffi`. |
| **Kotlin** | The Android app: 100% native Android SDK UI, background reading/audio/export services, GrapheneOS security guards, and isolated `pdf.js` sandbox bridge. Zero main-UI WebView. |
| **Sandboxed `pdf.js` & Desktop UI** | Untrusted PDF rendering in an isolated no-WASM/no-eval/no-font sandbox process on all platforms; desktop UI served locally with strict CSP. |
| **C++ (minimal shims)** | Thin `extern "C"` wrappers only for upstream C++ libraries (`llama.cpp`, `CTranslate2`). |
| Shell | Reproducible packaging and release verification scripts. |

The models are data, not programs. Also inside: Vosk (checks the reading), Apple Vision (scans, Mac), Whisper (dictation, full
Mac), LAME (MP3). Every part, its author and licence: [credits](THIRD_PARTY_NOTICES.md).

## Limits

- Machine translation makes mistakes, especially with names, old spelling and poetry.
- Farsi writing leaves out short vowels, so a rare word or a name can be read wrong. Fix it for good with «اصلاح تلفظ».
- One book at a time, up to 300 MB. The app never updates itself.

## Licence and support

Free to use and share, **not for sale**. Our code is [MIT](LICENSE). Some models are for non-commercial use only and one word
list is GPL, so the apps may not be sold ([credits and licences](THIRD_PARTY_NOTICES.md)). Ketab Khan asks for nothing; if you want
to give, give to [GrapheneOS](https://grapheneos.org/donate).

**Build it yourself, run the tests, or make a reader for another language:** [BUILDING.md](BUILDING.md).

<div dir="rtl">

## راهنمای فارسی

**نسخه‌ی کنونی: ۲٫۰۵** (دسامبر ۲۰۲۶)

### برنامه چه می‌کند؟

- **بلند می‌خواند،** با فارسی طبیعی و چهار صدا (یک مرد و سه زن)، و خواندن را MP3 یا WAV ذخیره می‌کند (در مک M4A هم).
- **باز می‌کند:** PDF، EPUB، FB2، ورد، پاورپوینت و متن ساده؛ عکس و صفحه‌ی اسکن‌شده را هم می‌خواند.
- **ترجمه می‌کند** از انگلیسی، هلندی، آلمانی، فرانسوی، اسپانیایی، ایتالیایی، پرتغالی، ترکی، ترکی آذربایجانی و لهستانی (نه در نسخه‌های سبک)، و ترجمه را به صورت PDF فارسی ذخیره می‌کند (هنوز نه در ویندوز).
- **می‌شود درستش کرد:** متن را در همان صفحه ویرایش کنید، تلفظ واژه را اصلاح کنید، متن خودتان را بنویسید، یا با صدای خودتان بخوانید.
- **تمرین گفتار:** همخوانی با صدای آرام راهنما، شنیدن صدای خودتان با کمی تأخیر، جفت‌واژه‌ها، و دیدن بلندی و زیر و بمی صدا.
- **برای کسانی که خوب نمی‌بینند:** دکمه و نوشته‌ی بزرگ (تا ۷۲)، چهارده پوسته، صفحه‌کلید و صفحه‌خوان.
- **طاقچه‌ی کتاب:** ۴۷ قصه و نوشته‌ی فارسی.

### چه چیزی را دانلود کنم؟

فایل‌ها در صفحه‌ی **[Releases](../../releases/latest)** هستند. اگر اینترنت شما کند یا گران است، نسخه‌ی سبک را بگیرید.

| دستگاه | فایل | حجم | |
|---|---|---|---|
| اندروید، سبک | `KetabKhan-Android-lite.apk` | ~۰٫۳ گیگابایت | بدون ترجمه |
| اندروید، کامل | `KetabKhan-Android.apk` | ~۱٫۷ گیگابایت | با ترجمه |
| مک، سبک | `KetabKhan-Mac-lite.dmg` | ~۰٫۲ گیگابایت | بدون ترجمه و تبدیل گفتار به نوشته |
| مک، کامل | `KetabKhan-Mac-full.dmg` | ~۱٫۶ گیگابایت | با ترجمه |
| ویندوز، سبک (آزمایشی) | `KetabKhan-Windows-lite.zip` | ~۰٫۳ گیگابایت | بدون ترجمه |
| ویندوز، کامل (آزمایشی) | `KetabKhan-Windows-full.zip` | ~۱٫۶ گیگابایت | با ترجمه |

- **مک:** تراشه‌ی اپل (M1 یا جدیدتر) و macOS 13.4 یا جدیدتر. در نسخه‌ی کامل هر دو فایل را در یک پوشه بگذارید و `.dmg` را باز کنید. بار اول برنامه را باز کنید، بعد **System Settings → Privacy & Security → Open Anyway**.
- **اندروید:** گوشی arm64 با اندروید ۸ یا بالاتر و Android System WebView نسخه‌ی ۱۳۳ یا جدیدتر. خواندن و ساخت صدا با صفحه‌ی خاموش هم ادامه دارد. کتاب‌ها و تنظیمات برنامه‌ی قدیمی (`org.khana.reader`) خودکار منتقل نمی‌شوند.
- **اگر هنگام دانلود در اندروید پیام «این فایل ممکن است مضر باشد» را دیدید:** این هشدار عمومی کروم برای فایل‌های برنامه (APK) است و به معنای پیدا شدن ویروس نیست. در ۲۵ دسامبر ۲۰۲۶ هیچ‌یک از ۶۳ ویروس‌یاب در فایل سبک نسخه‌ی ۲٫۰۳ مشکلی پیدا نکرد: [نتیجه‌ی بررسی](https://www.virustotal.com/gui/file/5e161dbaa55a93e99071faff33371859e6b28a49ea6096f4f8d7b689f44274c1). شاید گوگل هم بگوید که Play Protect این برنامه را پیش از این ندیده است. برنامه را فقط از همین صفحه‌ی گیت‌هاب بگیرید. اگر پیامی نام یک ویروس را آورد یا فایل را خطرناک خواند، آن را نصب نکنید و در [Issues](../../issues) به ما خبر دهید.
- **ویندوز:** ۱۰ یا ۱۱ (۶۴ بیتی). پوشه را کامل از حالت فشرده درآورید و `KetabKhan.exe` را باز کنید.

> **صادقانه:** فقط نسخه‌ی مک هر روز به دست یک انسان استفاده می‌شود. اندروید روی یک تبلت آزموده شده و نه هنوز روی گوشی؛ ویندوز فقط روی رایانه‌های GitHub اجرا شده است.

### امنیت

- **فقط از همین صفحه دانلود کنید.** کتاب‌خوان در کافه‌بازار، مایکت یا هیچ فروشگاه دیگری نیست.
- کد SHA-256 فایل را با `SHA256SUMS.txt` همان نسخه مقایسه کنید. اثر انگشت گواهی امضای اندروید بالاتر، زیر «Check your download» آمده است.
- **هیچ چیز از دستگاه شما بیرون نمی‌رود:** نه حساب، نه سرور، نه کد شبکه. برنامه‌ی اندروید اجازه‌ی اینترنت و حافظه ندارد.
- **[راهنمای امنیت](SAFETY.md):** دانلود امن‌تر، آنچه برنامه‌های دیگر می‌بینند، آنچه روی دستگاه می‌ماند، و قفل برنامه.

### محدودیت‌ها

- ترجمه ماشینی است و اشتباه دارد، به‌ویژه در نام‌ها، املای قدیمی و شعر.
- خط فارسی مصوت کوتاه را نمی‌نویسد؛ پس واژه‌ی کم‌کاربرد یا نام ممکن است اشتباه خوانده شود. آن را با «اصلاح تلفظ» درست کنید.
- هر بار یک کتاب، تا ۳۰۰ مگابایت. برنامه خودش را به‌روز نمی‌کند.

### آزاد و رایگان

کد ما با پروانه‌ی [MIT](LICENSE) است؛ بعضی مدل‌ها فقط برای کار غیرتجاری‌اند. **کتاب‌خوان فروشی نیست.** اگر می‌خواهید کمک کنید، به [تیم GrapheneOS](https://grapheneos.org/donate) کمک کنید. پرسش‌ها در [Issues](../../issues)؛ مشکل امنیتی طبق [SECURITY.md](SECURITY.md).

</div>

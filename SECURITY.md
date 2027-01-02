# Security / امنیت

## English

**Download safely.** Only download the app from this repository's [Releases](../../releases) page. Each release has a `SHA256SUMS.txt`; compare the file's SHA-256 with it
(`shasum -a 256 file` on Mac/Linux, `Get-FileHash file` in Windows PowerShell).

The Android app (`org.khana.reader.next`) is signed with one release key. Its SHA-256 certificate fingerprint is
`EA:5A:BD:6B:BA:AC:8D:EB:50:DF:CA:F1:4F:71:0D:02:7E:50:02:14:C3:84:98:00:F1:22:79:42:90:74:95:0F`
(`apksigner verify --print-certs file.apk`). A file with another fingerprint is not from this project.
It cannot update the older `org.khana.reader` app in place. Keep the old app until you have exported any data you need.

**What the app does.** It works fully offline. The Android app has no internet permission. Nothing you open is sent anywhere. The newest ONNX Runtime builds (the engine that runs the voice) report usage to Microsoft; Ketab Khan uses versions without that code, and `tools/check_engines.sh` stops the build if an engine has it. (The Android apps up to 1.95 held a version with that code, switched off. It could not send anything: the app has no internet permission.)

**Opening files from other apps (Android).** Off until you turn it on in Settings. While it is off, Ketab Khan is not offered in other apps' «Open with» list.

**App lock.** Optional (Settings, «قفل برنامه»). It protects the app while the device is switched on and encrypts saved settings, your recorded voice sample, and edits with **XChaCha20-Poly1305** AEAD while enabled. It does not encrypt the original books you open or files you export. New and changed passwords must be at least eight characters; existing shorter passwords continue to work until changed. The password itself is never stored: a random salt and an **Argon2id** (RFC 9106: 64 MiB, 3 passes, 1 lane) verifier are kept in `lock.json`, readable only by your account (passwords created in earlier versions using PBKDF2-HMAC-SHA256 remain compatible and automatically upgrade to Argon2id when changed). Wrong tries are slowed down (from the fifth, 30 seconds, then longer, up to an hour) and the count survives a restart. While locked, the app refuses requests except unlock, status, lock, and «erase everything». A forgotten password cannot be recovered; erasing the app's data is the way out.

**Reporting a problem.** Please use GitHub's *Report a vulnerability* button on the Security tab (private), or open an issue for a problem that is not sensitive.
Do not attach books you would not like to make public.

**Who can change the code.** Only the owner can push to this repository. Proposals from other people arrive as pull requests and are reviewed before anything is merged.

<div dir="rtl">

## فارسی

**امن دانلود کنید.** برنامه را فقط از بخش [Releases](../../releases) همین مخزن بگیرید. هر نسخه فایل `SHA256SUMS.txt` دارد؛ کد SHA-256 فایل خود را با آن مقایسه کنید.
فایل‌های APK اندروید همگی با یک کلید امضا شده‌اند و اثر انگشت گواهی آن در بالا آمده است. فایلی با اثر انگشت دیگر از این پروژه نیست.

**برنامه چه می‌کند؟** کاملاً آفلاین کار می‌کند؛ برنامه‌ی اندروید اجازه‌ی اینترنت ندارد و هیچ‌چیز از آنچه باز می‌کنید جایی فرستاده نمی‌شود. نسخه‌های تازه‌ی ONNX Runtime (موتوری که صدا را می‌سازد) به مایکروسافت گزارش استفاده می‌فرستند؛ کتاب‌خوان نسخه‌ی بدون این کد را به کار می‌برد و اگر موتوری این کد را داشته باشد، ساخت برنامه متوقف می‌شود. (برنامه‌ی اندروید تا نسخه‌ی ۱٫۹۵ این کد را به شکل خاموش داشت و چون اجازه‌ی اینترنت ندارد نمی‌توانست چیزی بفرستد.)

**باز کردن فایل از برنامه‌های دیگر (اندروید).** تا خودتان در تنظیمات روشنش نکنید خاموش است.

**گزارش مشکل.** از دکمه‌ی «Report a vulnerability» در زبانه‌ی Security (خصوصی) استفاده کنید، یا برای مشکل غیرحساس یک Issue باز کنید. کتاب‌هایی را که نمی‌خواهید همه ببینند پیوست نکنید.

**قفل برنامه.** اختیاری است (تنظیمات، «قفل برنامه»). هنگام روشن بودن قفل، تنظیمات ذخیره‌شده، نمونه‌ی صدای ضبط‌شده و ویرایش‌ها را با **XChaCha20-Poly1305** رمزگذاری می‌کند؛ کتاب اصلی و فایل‌های خروجی را رمزگذاری نمی‌کند. رمز تازه یا عوض‌شده باید دست‌کم ۸ نویسه داشته باشد؛ رمزهای کوتاه قبلی تا وقتی عوض نشوند کار می‌کنند. خود رمز نگه داشته نمی‌شود؛ نمک تصادفی و چکیده‌ی **Argon2id** آن (۶۴ مگابایت، ۳ دور) در پرونده‌ی `lock.json` ذخیره می‌شود (رمزهای ساخته‌شده در نسخه‌های قبلی با PBKDF2 همچنان کار می‌کنند و هنگام تغییر رمز به Argon2id ارتقا می‌یابند). تلاش‌های اشتباه کند می‌شوند و شمارنده پس از راه‌اندازی دوباره هم باقی می‌ماند. تا وقتی قفل است، برنامه درخواست‌ها را به‌جز بازکردن قفل، دیدن وضعیت، قفل‌کردن و «پاک‌کردن همه‌چیز» رد می‌کند. رمز فراموش‌شده بازیابی نمی‌شود؛ راه، پاک‌کردن اطلاعات برنامه است.

**چه کسی کد را تغییر می‌دهد؟** فقط صاحب مخزن می‌تواند در آن بنویسد. پیشنهاد دیگران به صورت Pull request می‌آید و پیش از پذیرفته شدن بررسی می‌شود.

</div>

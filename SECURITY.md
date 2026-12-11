# Security / امنیت

## English

**Download safely.** Only download the app from this repository's [Releases](../../releases) page. Each release has a `SHA256SUMS.txt`; compare the file's SHA-256 with it
(`shasum -a 256 file` on Mac/Linux, `Get-FileHash file` in Windows PowerShell).

The Android app (`org.khana.reader.next`) is signed with one release key. Its SHA-256 certificate fingerprint is
`EA:5A:BD:6B:BA:AC:8D:EB:50:DF:CA:F1:4F:71:0D:02:7E:50:02:14:C3:84:98:00:F1:22:79:42:90:74:95:0F`
(`apksigner verify --print-certs file.apk`). A file with another fingerprint is not from this project.
It cannot update the older `org.khana.reader` app in place. Keep the old app until you have exported any data you need.

**What the app does.** It works fully offline. The Android app has no internet permission. Nothing you open is sent anywhere.

**App lock.** Optional (Settings, «قفل برنامه»). It protects the app while the device is switched on and encrypts saved settings, your recorded voice sample, and edits while enabled. It does not encrypt the original books you open or files you export. New and changed passwords must be at least eight characters; existing shorter passwords continue to work until changed. The password itself is never stored: a random salt and a PBKDF2-HMAC-SHA256 verifier (300,000 rounds) are kept in `lock.json`, readable only by your account. Wrong tries are slowed down (from the fifth, 30 seconds, then longer, up to an hour) and the count survives a restart. While locked, the app refuses requests except unlock, status, lock, and «erase everything». A forgotten password cannot be recovered; erasing the app's data is the way out.

**Reporting a problem.** Please use GitHub's *Report a vulnerability* button on the Security tab (private), or open an issue for a problem that is not sensitive.
Do not attach books you would not like to make public.

**Who can change the code.** Only the owner can push to this repository. Proposals from other people arrive as pull requests and are reviewed before anything is merged.

## فارسی

**امن دانلود کنید.** برنامه را فقط از بخش [Releases](../../releases) همین مخزن بگیرید. هر نسخه فایل `SHA256SUMS.txt` دارد؛ کد SHA-256 فایل خود را با آن مقایسه کنید.
فایل‌های APK اندروید همگی با یک کلید امضا شده‌اند و اثر انگشت گواهی آن در بالا آمده است. فایلی با اثر انگشت دیگر از این پروژه نیست.

**برنامه چه می‌کند؟** کاملاً آفلاین کار می‌کند؛ برنامه‌ی اندروید اجازه‌ی اینترنت ندارد و هیچ‌چیز از آنچه باز می‌کنید جایی فرستاده نمی‌شود.

**گزارش مشکل.** از دکمه‌ی «Report a vulnerability» در زبانه‌ی Security (خصوصی) استفاده کنید، یا برای مشکل غیرحساس یک Issue باز کنید. کتاب‌هایی را که نمی‌خواهید همه ببینند پیوست نکنید.

**قفل برنامه.** اختیاری است (تنظیمات، «قفل برنامه»). هنگام روشن بودن قفل، تنظیمات ذخیره‌شده، نمونه‌ی صدای ضبط‌شده و ویرایش‌ها را رمزگذاری می‌کند؛ کتاب اصلی و فایل‌های خروجی را رمزگذاری نمی‌کند. رمز تازه یا عوض‌شده باید دست‌کم ۸ نویسه داشته باشد؛ رمزهای کوتاه قبلی تا وقتی عوض نشوند کار می‌کنند. خود رمز نگه داشته نمی‌شود؛ نمک تصادفی و چکیده‌ی PBKDF2 آن در پرونده‌ی `lock.json` ذخیره می‌شود. تلاش‌های اشتباه کند می‌شوند و شمارنده پس از راه‌اندازی دوباره هم باقی می‌ماند. تا وقتی قفل است، برنامه درخواست‌ها را به‌جز بازکردن قفل، دیدن وضعیت، قفل‌کردن و «پاک‌کردن همه‌چیز» رد می‌کند. رمز فراموش‌شده بازیابی نمی‌شود؛ راه، پاک‌کردن اطلاعات برنامه است.

**چه کسی کد را تغییر می‌دهد؟** فقط صاحب مخزن می‌تواند در آن بنویسد. پیشنهاد دیگران به صورت Pull request می‌آید و پیش از پذیرفته شدن بررسی می‌شود.

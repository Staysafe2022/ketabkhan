# Ketab Khan: building it yourself

[Back to the main page](README.md)

## Building from source

The models and prebuilt libraries are too large for this repository; the [credits](THIRD_PARTY_NOTICES.md) list where each comes from.
`tools/make_app.sh` builds the Mac app, `tools/make_release.sh` the three Mac downloads, and `android/build.sh` the Android app
(`KHANA_LITE=1` for the Lite one); `tools/build_all.sh` runs all of them. The Windows app is built by GitHub (`.github/workflows/windows.yml`), with every outside step
pinned to an exact commit. A release of your own needs your own Android signing key.

**How the voice models were changed.** The voice in the apps is made from its maker's files with `tools/quant_voice.py` (the 8-bit copy),
`tools/optimize_parsigo_cache.py` (no needless copies of its memory) and `tools/build_decoder_k16.py` (sound in longer pieces). They need
Python with `onnx` and `onnxruntime`; a build does not run them.

**Tests.** `cargo test --release` tries the engine; `tests/screens/mac.sh` tries the screens (the real page with the real engine, at the
size of a window, a phone, and a phone held sideways); GitHub runs both on every change (`.github/workflows/tests.yml`).
`tests/screens/android.py` does the same inside the Android app on an emulator, and tries what only a phone can show: reading with the
screen off, the headphone's buttons, "open with", saving files, Back, the lock, and an update over the version before it.

## Making Ketab Khan for another language

Ketab Khan is open source, and you are welcome to make a reader for your own language from it. Please give it another name and icon,
so that people can tell the two apps apart, and keep the credits and the non-commercial rule of the models. What is Persian-specific:

| Part | Where | What to change |
|---|---|---|
| Words on the screen | `android/kotlin/org/khana/reader/ui/` (Android), `web/index.html` & `web/app.js` (Desktop) | Translate the text; set `lang` and `dir` (`ltr` for left-to-right scripts) on `<html>`. |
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
release, and on Android check that the signing certificate matches the one on the [main page](README.md). A copy elsewhere (Telegram, other sites)
is safe only if its SHA-256 matches. Every change to the code is visible in the history of this repository.

<div dir="rtl" lang="fa">

### ساختن کتاب‌خوان برای زبانی دیگر

کد کتاب‌خوان آزاد است و می‌توانید از آن برنامه‌ای برای زبان خودتان بسازید؛ لطفاً نام و نشانه‌ی دیگری به آن بدهید و قدردانی‌ها و شرط غیرتجاری مدل‌ها را نگه دارید. جدول بالا نشان می‌دهد کدام بخش‌ها مخصوص فارسی‌اند. برنامه باید کاملاً بدون اینترنت بماند.

</div>

# Credits and licences

Ketab Khan stands on the work of many people. Thank you to all of them.

**Licences in one place.** Ketab Khan is free to use and share and is not for sale. Our own code is MIT. The translation and speech models
are CC BY-NC 4.0 (non-commercial), and one pronunciation word list compiled into the program is GNU GPL; the tables below name each
one. Together these mean the complete apps can be used and passed on for free, with the source and these notices, but not sold.

## Special thanks: GrapheneOS

The way this app protects its users follows the [GrapheneOS PDF Viewer](https://github.com/GrapheneOS/PdfViewer). Its source
was read closely and its design followed: pdf.js in a locked-down, sandboxed frame, a strict content security policy, a
WebView with network and file access turned off, no internet permission on Android, and reproducible Android builds.
Specifically, taken from its source (release 33): `targetSandboxVersion` 2 and memory tagging in the Android manifest; a web view with
network loads, file access and content access off, no cache and no cookies; every request answered inside the app; a strict
Content-Security-Policy on the page and one on the script that pdf.js runs in the background; the same list of 29 browser powers,
all switched off; no JavaScript evaluation; no system fonts; a limit of 8,388,608 pixels on a drawn page; a minimum web view
version of 133; no internet and no storage permission; and reproducible Android builds. Where this app differs, the README says so.
Any mistakes in this app are our own, and GrapheneOS does not endorse or support it.

The Android native build also adapts two small MIT-licensed patterns from [RuneVox](https://github.com/thestinger/runevox) and [GrapheneOS Speech Services](https://github.com/GrapheneOS/SpeechServices): 16 KB ELF `PT_LOAD` alignment verification (`llvm-readelf`) in the Android build script, Android Scudo / GrapheneOS `hardened_malloc` `mallopt(M_PURGE_ALL / M_PURGE)` allocator purging, and `onTrimMemory(TRIM_MEMORY_BACKGROUND)` cache trimming.

The GrapheneOS PDF Viewer is under the MIT licence:

> Copyright © 2017-2025 GrapheneOS
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation
> files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy,
> modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
> Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES
> OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE
> LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
> CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

## Models carried by the apps

| Component | Used for | By | Licence |
|---|---|---|---|
| [NLLB-200](https://huggingface.co/facebook/nllb-200-3.3B) (of it the apps have only the list of word pieces, `sentencepiece.bpe.model`; the Mac apps up to 1.98 had the 3.3B or the 600M model) | Telling word pieces apart when text is repaired | Meta AI | CC BY-NC 4.0, **non-commercial** |
| [Hy-MT3-1.8B](https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF), Tencent's own 4-bit file (`Q4_K_M`, commit `0296962`) | Translation | Tencent, Copyright (C) 2026 | Apache 2.0, "does not impose any additional restrictions" |
| [CTranslate2 conversion of NLLB 3.3B](https://huggingface.co/OpenNMT/nllb-200-3.3B-ct2-int8) | Not in the apps any more (the full Mac app up to 1.98) | OpenNMT | CC BY-NC 4.0, **non-commercial** |
| [pocket-tts-farsi-v2](https://huggingface.co/mehdi-hf/pocket-tts-farsi-v2) | Farsi speech | mehdi-hf | CC BY-NC 4.0, **non-commercial** |
| One voice sample of the app owner's own voice (`seda14.wav`: 5 seconds, recorded and cleaned by the owner) | The voice «صدای ۱» | The app owner's own voice, dedicated to the public domain by the owner (see `voices/LICENCE.txt`); it is read by the speech model above, so the non-commercial terms of that model still apply to the app's speech | CC0 (public domain) |
| One voice sample, `Andrea`, from [kyutai/tts-voices](https://huggingface.co/kyutai/tts-voices) (`voice-donations/`); prepared by the app as clean 24 kHz PCM WAV (5 s of active speech, loudness evened, metadata stripped) | The voice «صدای ۲» | A volunteer of the Unmute Voice Donation Project, collected by Kyutai | CC0 (public domain) |
| One voice sample, `Lara` (`donated_lara.wav`), from [kyutai/tts-voices](https://huggingface.co/kyutai/tts-voices) (`voice-donations/Lara_enhanced.wav`); prepared as clean 24 kHz mono 16-bit PCM WAV (9.1 s, loudness evened, metadata stripped) | The voice «صدای ۳» | A volunteer of the Unmute Voice Donation Project, collected by Kyutai | CC0 (public domain) |
| One voice sample, `Andrea (Spanish)` (`andrea_fa.wav`), from [kyutai/tts-voices](https://huggingface.co/kyutai/tts-voices) (`voice-donations/Andrea_(Spanish)_enhanced.wav`); the app reads from `andrea_fa.wav`, a Persian sentence that the speech model above said in this voice | The voice «صدای ۴» (زن) | A volunteer of the Unmute Voice Donation Project, collected by Kyutai | CC0 (public domain) |
| One voice sample, `Louis` (`louis_fa.wav`), from [kyutai/tts-voices](https://huggingface.co/kyutai/tts-voices) (`voice-donations/Louis_enhanced.wav`); the app reads from `louis_fa.wav`, a Persian sentence that the speech model above said in this voice (warm ~100 Hz male baritone) | The voice «صدای ۵» (مرد) | A volunteer of the Unmute Voice Donation Project, collected by Kyutai | CC0 (public domain) |
| [Pocket TTS](https://huggingface.co/kyutai/pocket-tts) | The speech model's design and its Mimi codec | Kyutai | CC BY 4.0 |
| [Vosk small Farsi model](https://alphacephei.com/vosk/models) | Language data and listening checks | Alpha Cephei | Apache 2.0 |
| [Whisper large-v3-turbo](https://huggingface.co/openai/whisper-large-v3-turbo), CTranslate2 format by [deepdml](https://huggingface.co/deepdml/faster-whisper-large-v3-turbo-ct2) | Speech to text (Mac) | OpenAI; conversion by deepdml | MIT |
| [ParisaOCR](https://pypi.org/project/parisaocr/) 0.8.0, its Persian line recogniser (`ocr-models/parisaocr-fa/parisaocr-fa-0.2.onnx`) | Reading scanned pages and pictures of pages | Ali Javadi | Apache 2.0 (`ocr-models/parisaocr-fa/LICENSE` and `NOTICE`); its author says it was trained partly on lines made from Wikipedia text (CC BY-SA 4.0) |
| [PP-OCRv6 small text detector](https://github.com/PaddlePaddle/PaddleOCR), as ParisaOCR ships it (ONNX conversion by [RapidOCR](https://github.com/RapidAI/RapidOCR)) | Finding the lines of a scanned page (Android and Windows; the Mac uses Apple Vision) | PaddlePaddle | Apache 2.0 |
| [PP-OCRv5 Arabic-script recogniser](https://github.com/PaddlePaddle/PaddleOCR) | Reading scanned pages if ParisaOCR's files are missing | PaddlePaddle | Apache 2.0 |
| [CMUdict](http://www.speech.cs.cmu.edu/cgi-bin/cmudict) | English pronunciation | Carnegie Mellon University | BSD-style, Copyright (C) 1993-2015 Carnegie Mellon University |
| [Homo-GE2PE-Persian-HF](https://huggingface.co/mehdi-hf/Homo-GE2PE-Persian-HF) (a repackaging of [Homo-GE2PE-Persian](https://huggingface.co/MahtaFetrat/Homo-GE2PE-Persian)) | Turning Persian text into sounds, including the ezafe and words spelled alike (the pronunciation step before the voice) | Elnaz Rahmati et al.; repackaged by mehdi-hf | MIT (both cards). Trained on [HomoRich](https://huggingface.co/datasets/MahtaFetrat/HomoRich-G2P-Persian), CC0 |
| [Kaamel-Dict](https://huggingface.co/datasets/MahtaFetrat/KaamelDict) (`src/kaamel_dict.zip`, compiled into the program) | A word list of pronunciations, used when the model has no answer | Mahta Fetrat et al. | **GNU GPL**: the dataset's card says «released under the GNU license» and tags it `gpl` without a version. The file we carry has about 111,000 words, the same pronunciation symbols and roughly the same size as that dataset; we have not compared it byte for byte. The dataset itself is built from other sources (ipa-dict, Tihu dictionary, Wiktionary and others), listed on its card. **Keep it under the GPL when passing the app on**: see the note below |
| `src/ipa_dict.tsv` (compiled into the program) | A small word list of 3,777 pronunciations, tried before the larger list | Source not recorded | Unknown. 3,154 of its entries are identical to Kaamel-Dict's, so it is probably taken from it or from its sources, and is treated here like Kaamel-Dict until its origin is found |

These models were changed only by converting them to run on a device. Their authors do not endorse this app.

**A licence question we have not settled.** Kaamel-Dict is released under the GNU GPL, and the app carries a copy inside the program
(`src/kaamel_dict.zip`, and possibly `src/ipa_dict.tsv`). Whether GPL terms reach a program that merely contains a word list is
a legal question we cannot answer; the safe reading is that they may. Because the apps are free and their source is
published, the simple way to stay on the right side is to keep that file under its GPL terms and pass the source on with the app,
as the README says. The apps are not sold, so the non-commercial terms above are met. If the app were ever to be sold or closed, the
list would have to be dropped or replaced with one under a permissive licence, or its authors asked for other terms.

### How the model files were checked

Each file was compared with its publisher's own copy (November 2026):

- **The translators of older versions (NLLB 600M, 1.3B, 3.3B) and dictation (Whisper):** the same SHA-256 as Hugging Face lists; the 600M file was also
  converted again from Meta's original and came out byte for byte the same.
- **Translation (Hy-MT3):** the same SHA-256 as Hugging Face lists (December 2026).
- **Listening model (Vosk):** every file identical to the publisher's zip.
- **OCR model:** the same SHA-256 as PaddlePaddle's file on Hugging Face.
- **ParisaOCR's two models:** taken unchanged from `parisaocr-0.8.0-py3-none-any.whl`, whose SHA-256 matched the one PyPI
  lists (December 2026). Only the models and their licence files were taken, none of the package's program.
- **Voice and pronunciation models:** these are our own conversions to ONNX, so no published checksum exists for them. Their
  weights were compared number by number with the published originals (`mehdi-hf/pocket-tts-farsi-v2`,
  `mehdi-hf/Homo-GE2PE-Persian-HF`) and are equal; the files contain only standard ONNX operations, no custom code.
- **The voice model in the apps** is an 8-bit copy of the same file (its weight matrices stored as 8-bit numbers, made with
  ONNX Runtime's own quantization tool): a quarter of the size and faster.
- **ONNX Runtime and Vosk libraries (Mac):** the program body is identical to the publisher's download (only the code signature differs).
  ONNX Runtime is 1.23.2 on the Mac (the last that runs on macOS 13) and 1.28.0 on Android and Windows (the last checked Android
  build without usage reporting to Microsoft), each from Microsoft's own release and checked against its published checksum.
- **CTranslate2 4.9.4** (Mac only): the library of the publisher's PyPI package (only its own name and the signature are changed).
  The Android and Windows apps carry none: they translate with llama.cpp.

[`MODELS.sha256`](MODELS.sha256) lists the SHA-256 of every model file and ready-made library in the apps, so anyone can check that a
download carries exactly these files. Model files are data (numbers and tables); the app does not run code from them.

## Software

| Component | Used for | By | Licence |
|---|---|---|---|
| [pdf.js](https://github.com/mozilla/pdf.js) 6.5.438 | Opening PDFs. Two functions in `pdf.worker.mjs` were changed: `runBidiTransform`, to keep right-to-left letters in order, and `buildPaintImageXObject`, so that a page's pictures are not decoded only to learn that it has some | Mozilla | Apache 2.0, see `web/pdfjs/PDFJS_LICENSE` |
| [CTranslate2](https://github.com/OpenNMT/CTranslate2) | Runs the dictation model (Mac), and an older translation model a reader has added | OpenNMT | MIT, see `vendor/ct2include/LICENSE.ctranslate2` |
| [llama.cpp](https://github.com/ggml-org/llama.cpp) v1.2.0, its core and processor code only (no server, no network code; `tools/build_llm.sh`) | Runs the Hy-MT3 translation model | The ggml authors | MIT, see `native/LICENSE.llama.cpp` |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) | Runs the speech and OCR models | Microsoft | MIT |
| [Vosk](https://github.com/alphacep/vosk-api) | Language data and listening checks | Alpha Cephei | Apache 2.0 |
| [LAME](https://lame.sourceforge.io/) | Saving MP3s | The LAME project | LGPL, source and licence in `vendor/lame` |
| [Vazirmatn](https://github.com/rastikerdar/vazirmatn) | The Farsi font | Saber Rastikerdar | SIL Open Font License 1.1 |
| [Kotlin standard library](https://github.com/JetBrains/kotlin) 2.4.0 | The parts of it that the Android app's Kotlin code uses | JetBrains and contributors | Apache 2.0 |
| Rust libraries | See `Cargo.lock` for the full list and versions | Their authors | Mainly MIT and Apache 2.0, some Zlib, Unicode-3.0 and MPL-2.0 |

## Using a voice

The speech model's makers forbid copying anyone's voice without their explicit, lawful consent, and any use meant to deceive.
«صدای من» is for your own voice only.

## Samad Behrangi's books (web/books)

Samad Behrangi (1939–1968). The typed texts come from Persian Wikisource (https://fa.wikisource.org), whose editors' work is under
CC BY-SA; obvious typing mistakes were corrected and the pages set anew for this app.
That is samad-01 to samad-21 and samad-23. samad-30 is a scan from Wikimedia Commons. samad-22, 24 and 25 to 29 are the PDFs of the
former site samadbehrangi.com (25 to 29 from its copy in the Internet Archive).
samad-31 and 32 are free editions of Nashr-e Kargari-ye Sosialisti, and samad-33 is its edition from samadbehrangi.com.
In samad-22, 24 to 29 and 31 to 33 only misprinted words were corrected, against the first printings, and the text layer behind the
pages mended; the pages are otherwise as they were. The one exception is samad-33: the edition's unsigned foreword (four pages) and the
lines naming its typist were taken out at the wish of the app's maker; the source, the publisher's address and the date still stand.
samad-34 is a scan of the first printing (Shams, Tabriz).
The text of these two scans (samad-30.json and samad-34.json beside them) was recognised from the pages and corrected against them page by
page, with the help of the typed editions of the same essays; the pages themselves are as they were scanned.
samad-35 and 36 (with Behruz Dehqani) were recognised from scans of the Nil printings of 1348 and samad-37 from the Amir Kabir printing of
1357; the texts were corrected against the scans and the pages set anew for this app.
samad-38 (with Behruz Dehqani) is from a typed volume of Behruz Dehqani's works put together by «فعالین جنبش نوین کمونیستی ایران».
samad-39 is Behrangi's letter to the Azarshahr education office (15 Esfand 1340), as printed on siahkal.com from the complete
works compiled by Asad Behrangi, volume 1, page 354. samad-40 is his letter to Iraj Afshar, the letter alone, as typed out in
Younes Leysi-Derilou, «A Forgotten Letter from Samad Behrangi to Iraj Afshar», Studies on Azerbaijan and Turk's History,
issue 7, spring 2025.
samad-41 («کلاغ سیاهه», four tales by Dmitry Mamin-Sibiryak, 1852–1912, translated with Behruz Dehqani in 1341) and samad-42
(«رنگین‌کمان», six short children's tales written in Persian by Samad Behrangi from Turkish books in 1343–1344) were transcribed
from photographs of the printed pages and proofread against them. The pages of samad-38 to 42 were set anew for this app.
samad-43 («متل‌ها و چیستان‌ها») and samad-44 («پاره‌پاره») are Persian translations of two books that came out in Azerbaijani Turkish:
«قوشماجالار، تاپماجالار», nursery rhymes and riddles collected with Behruz Dehqani (1345), and «پاره‌پاره», poems and folk quatrains
(bayatis) chosen by Samad Behrangi under the name Qaranqush (Tabriz, 1342). The originals were read from the scans at
https://turuz.com/book/title/Qoshmacalar-Tapmacalar-S.Behrengi-Behruz+Dehqani-Ebced-1344-34s and
https://turuz.com/book/title/para-para . The translations are new, made with the help of AI for this app, in plain prose; only Samad's own
preface to samad-44 is his Persian, as he wrote it. Both books hold a part of the originals, and say so on their second page: of samad-43 only
some of the pages were at hand (16 rhymes and 69 riddles); in samad-44 the poets whose work may still be protected, a few poems and
couplets that could not be read with certainty or do not suit every reader, and the word list were left out.

## Books by Samad Behrangi's friends (web/books)

friend-01 and friend-02: stories, essays and reviews by Behruz Dehqani (died 1971), from the same typed volume as samad-38.
Only his own writing is included; the pages were set anew for this app.
friend-03: «سالشمار صمد بهرنگی», a chronology of Samad Behrangi's life compiled by Dariush Azadi and typed by Yashar Azari (1385), from the
library of Nashr-e Kargari-ye Sosialisti, http://www.nashr.de/3/smad/slsh.pdf . The file names no licence or terms. The pages were set anew for
this app; only obvious misprints (the year of his birth, printed 1813 for 1318), spacing and punctuation were corrected.

## Photographs on the shelf (web/photo-1.jpg to web/photo-8.jpg)

Eight photographs given for the shelf by the maker of this app; who took them and who holds the rights is not known. The data inside
photo-4.jpg names the BBC as its creator. photo-3.jpg has handwriting on it: a gift of the pupils of Akhirjan to Gohar Morad, signed
«معلم مربوطه، صمد», dated 44 (1344). photo-6.jpg is a scanned page of a book, with the line «صمد با بچه‌های آخیرجان، آذر ۴۴» printed under the picture and the
address of the site it comes from, www.ocaq.ir. They are unchanged except for the file format of photo-1, photo-3 and photo-8.

## Noto Naskh Arabic (web/NotoNaskhArabic-Regular.ttf, web/NotoNaskhArabic-Bold.ttf)

Used for the start page, the guide and the name in the top bar. Copyright 2014 Google Inc.; 2022 The Noto Project Authors (https://github.com/notofonts/arabic).
Licensed under the SIL Open Font License, Version 1.1 (https://openfontlicense.org). The font may be used, copied and
distributed with the app; it may not be sold by itself.

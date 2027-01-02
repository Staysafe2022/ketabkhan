#!/bin/bash
# Builds the new Android app (arm64 phones, Android 8 or newer).
# No Gradle: the Rust core (libkhana.so) with cargo and the NDK, the Kotlin shell with kotlinc and R8,
# the APK with aapt2, zipalign and apksigner. Everything it uses is in android/toolchain (JDK 17, Kotlin 2.4.0,
# Android SDK platform 37 and build-tools 35, NDK r27c); nothing is fetched while building.
# Reproducible, as GrapheneOS builds its apps: the same sources and toolchain give the same APK, byte
# for byte (fixed times, a sorted order of the added files, no build paths in the Rust code; R8,
# aapt2 and the v2/v3 signature are deterministic). The signing key stays outside the APK.
#   android/build.sh
set -euo pipefail
export SOURCE_DATE_EPOCH=1762128000 # (2025-11-03 00:00 UTC: the time stamped on the APK's files)
export TZ=UTC LC_ALL=C
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(dirname "$HERE")"
T="$HERE/toolchain"
OUT="$HERE/build"
export JAVA_HOME="$T/jdk/jdk-17.0.13+11/Contents/Home"
export PATH="$JAVA_HOME/bin:$HOME/.cargo/bin:$PATH"
SDK="$T/sdk"
BT="$SDK/build-tools/35.0.0"
JAR="$SDK/platforms/android-37.0/android.jar"
NDKB="$T/ndk-x/android-ndk-r27c/toolchains/llvm/prebuilt/darwin-x86_64/bin"
API=26

# Keep signing material out of Git. Prefer the current release key when this
# checkout contains the private local keystore; otherwise use android/keystore
# or the explicit KHANA_ANDROID_SIGNING_DIR supplied by the builder.
DEFAULT_SIGNING_DIR="$HERE/keystore"
if [ -r "$ROOT/keystore/new-release/khana.jks" ] && [ -r "$ROOT/keystore/new-release/password.txt" ]; then
  DEFAULT_SIGNING_DIR="$ROOT/keystore/new-release"
fi
K="${KHANA_ANDROID_SIGNING_DIR:-$DEFAULT_SIGNING_DIR}"
if [ ! -r "$K/khana.jks" ] || [ ! -r "$K/password.txt" ]; then
  echo "Set KHANA_ANDROID_SIGNING_DIR to the directory containing khana.jks and password.txt." >&2
  exit 1
fi
if [ -n "${KHANA_PUBLIC:-}" ]; then
  expected=$(cat "$HERE/RELEASE_CERT_SHA256")
  actual=$("$JAVA_HOME/bin/keytool" -list -v -keystore "$K/khana.jks" -storepass:file "$K/password.txt" -alias khana | awk '$1 == "SHA256:" { print $2 }' || true)
  if [ "$actual" != "$expected" ]; then
    echo "The Android signing key does not match the published release certificate." >&2
    exit 1
  fi
fi

# 1. the engine of the Hy-MT3 translator (compiled again only where its source changed); the Lite app has no translator
rm -f "$OUT/jniLibs/arm64-v8a/"libkhana_llm_*.so
if [ -z "${KHANA_LITE:-}" ]; then
  bash "$ROOT/tools/build_llm.sh" android
  mkdir -p "$OUT/jniLibs/arm64-v8a"
  cp "$OUT/llm/"libkhana_llm_*.so "$OUT/jniLibs/arm64-v8a/"
fi

# 2. the Rust core
export CC_aarch64_linux_android="$NDKB/aarch64-linux-android$API-clang"
export CXX_aarch64_linux_android="$NDKB/aarch64-linux-android$API-clang++"
export AR_aarch64_linux_android="$NDKB/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDKB/aarch64-linux-android$API-clang"
mkdir -p "$OUT/jniLibs/arm64-v8a"
bash "$ROOT/tools/check_engines.sh" "$HERE/prebuilt/arm64-v8a/"libonnxruntime.so "$HERE/prebuilt/arm64-v8a/"libvosk.so
cp "$HERE/prebuilt/arm64-v8a/libonnxruntime.so" "$HERE/prebuilt/arm64-v8a/libvosk.so" "$OUT/jniLibs/arm64-v8a/"
# (paths of this Mac left out of the library: $HOME first, then more specific source/cargo/rustup prefixes; full RELRO + immediate binding + 16 KB ELF page alignment)
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/build"$'\x1f'"--remap-path-prefix=$ROOT=/khana"$'\x1f'"--remap-path-prefix=$HOME/.cargo=/cargo"$'\x1f'"--remap-path-prefix=$HOME/.rustup=/rustup"$'\x1f'"-C"$'\x1f'"link-arg=-Wl,-z,relro"$'\x1f'"-C"$'\x1f'"link-arg=-Wl,-z,now"$'\x1f'"-C"$'\x1f'"link-arg=-Wl,-z,max-page-size=16384"$'\x1f'"-C"$'\x1f'"link-arg=-Wl,-z,common-page-size=16384"
VENDOR_ARGS=()
if [ -d "$ROOT/vendor/crates" ]; then
  VENDOR_ARGS=(--offline --config "source.crates-io.replace-with='vendored-sources'" --config "source.vendored-sources.directory='$ROOT/vendor/crates'")
fi
(cd "$ROOT" && cargo rustc --locked --release --lib --target aarch64-linux-android --crate-type cdylib "${VENDOR_ARGS[@]+"${VENDOR_ARGS[@]}"}")
"$NDKB/llvm-strip" --strip-unneeded -o "$OUT/jniLibs/arm64-v8a/libkhana.so" "$ROOT/target/aarch64-linux-android/release/libkhana.so"
# Verify 16 KB (0x4000) ELF LOAD segment alignment required for Android 15+ 16 KB page-size devices
BAD_ALIGN=$("$NDKB/llvm-readelf" -lW "$OUT/jniLibs/arm64-v8a/libkhana.so" | awk '$1 == "LOAD" && $NF != "0x4000" { print }')
if [ -n "$BAD_ALIGN" ]; then
  echo "error: libkhana.so does not have 16 KB (0x4000) LOAD alignment:" >&2
  echo "$BAD_ALIGN" >&2
  exit 1
fi

# 3. the Kotlin shell
rm -rf "$OUT/classes" "$OUT/dex"
mkdir -p "$OUT/classes" "$OUT/dex"
KT="$T/kotlinc/lib"
KT_SRC="$HERE/kotlin"
if [ -n "${KHANA_DEV:-}" ] && [ -z "${KHANA_PUBLIC:-}" ]; then
  # (KHANA_DEV=1: a developer's build whose page can be driven over USB, for tests/screens; never for distribution: its APK is named KetabKhan-dev.apk)
  KT_SRC="$OUT/kotlin-dev"
  rm -rf "$KT_SRC"; cp -R "$HERE/kotlin" "$KT_SRC"
  sed -i '' 's/const val DEV_TOOLS = false$/const val DEV_TOOLS = true/' "$KT_SRC/org/khana/reader/MainActivity.kt"
  grep -q 'const val DEV_TOOLS = true$' "$KT_SRC/org/khana/reader/MainActivity.kt" || { echo "DEV_TOOLS switch not found"; exit 1; }
else
  # (any other build: that door is shut in the source itself, and the compiler leaves its code out)
  grep -q 'const val DEV_TOOLS = false$' "$KT_SRC/org/khana/reader/MainActivity.kt" || { echo "DEV_TOOLS IS ON IN THE SOURCE"; exit 1; }
fi
# (no checks of what the system hands over: they would put the names of our parameters into the app; the sources take null where it can come)
java -cp "$KT/kotlin-compiler.jar:$KT/kotlin-stdlib.jar:$KT/kotlin-script-runtime.jar:$KT/kotlin-reflect.jar:$KT/kotlinx-coroutines-core-jvm.jar:$KT/annotations-13.0.jar" \
  org.jetbrains.kotlin.cli.jvm.K2JVMCompiler -no-stdlib -no-reflect -Werror -jvm-target 11 \
  -Xno-param-assertions -Xno-call-assertions -Xno-receiver-assertions \
  -cp "$KT/kotlin-stdlib.jar:$JAR" -d "$OUT/classes" "$KT_SRC"
jar cf "$OUT/classes.jar" -C "$OUT/classes" .

# 4. the assets: ONLY the isolated pdf.js sandbox, built-in books & photos (NO web UI JS/HTML/CSS!), the models, and the PDF/UI font
A="$OUT/assets"
rm -rf "$A"
mkdir -p "$A/app/web" "$A/fonts"
cp -Rc "$ROOT/web/pdfjs" "$A/app/web/pdfjs"
cp -Rc "$ROOT/web/books" "$A/app/web/books"
for img in "$ROOT"/web/photo-*.jpg "$ROOT"/web/welcome-illustrated-clean.jpg "$ROOT"/web/samad-photo.jpg "$ROOT"/web/brand-icon.png "$ROOT"/web/voice-icon.png; do
  [ -f "$img" ] && cp "$img" "$A/app/web/"
done
# (the project's own voice samples are kept in voices/ because they are small: put them where the models are, if missing)
mkdir -p "$ROOT/models/parsigo/voices"
for f in "$ROOT"/voices/*.wav; do
  if [ -f "$f" ] && [ ! -e "$ROOT/models/parsigo/voices/$(basename "$f")" ]; then cp "$f" "$ROOT/models/parsigo/voices/"; fi
done
# (ParisaOCR, which reads scanned pages, is small and kept in ocr-models/)
mkdir -p "$ROOT/models/ocr/parisaocr-fa"
cp "$ROOT"/ocr-models/parisaocr-fa/* "$ROOT/models/ocr/parisaocr-fa/"
# (the pronunciation model's decoder with a memory: only its wiring, the weights are g2p_decoder.onnx.data; tools/build_g2p_memory.py)
cp "$ROOT/g2p-model/g2p_decoder_memory.onnx" "$ROOT/models/parsigo/model/onnx/"
cp -RcL "$ROOT/models" "$A/app/models"
find "$A" -name '.DS_Store' -delete
# (as tools/make_app.sh: not the model's Python helper nor Vosk's own example)
rm -f "$A/app/models/parsigo/model/normalize_fa.py"
rm -rf "$A/app/models/translate/nllb-200-3.3B"
# (Hy-MT3 in place of the small NLLB, whose list of word pieces it keeps: the reading of scanned pages asks it how words are built)
if [ -f "$A/app/models/translate/hy-mt3-1.8b/model.gguf" ]; then
  rm -rf "$A/app/models/translate/nllb-200-600M"
  # (it is read inside the installed app, never copied out: Assets.kt. Named .so because zipalign puts only such files on a page of memory)
  mv "$A/app/models/translate/hy-mt3-1.8b/model.gguf" "$A/app/models/translate/hy-mt3-1.8b/model.gguf.so"
fi
# (KHANA_PUBLIC=1: the public download, without the voices whose source is unknown)
if [ -n "${KHANA_PUBLIC:-}" ]; then rm -rf "$A/app/models/voices"; fi
rm -rf "$A/app/models/translate/nllb-200-1.3B"  # (the Mac's larger model: too heavy for a phone, 3.4 GB at its peak)
# (KHANA_LITE=1: the Lite download, without the translator: about half the size; foreign-language books are not translated)
if [ -n "${KHANA_LITE:-}" ]; then rm -rf "$A/app/models/translate"; fi
rm -rf "$A/app/models/asr/vosk-model-small-fa-0.5/test"
rm -rf "$A/app/models/whisper"  # (speech to text is on the Mac only: 1.6 GB)
# The voice model's 8-bit copy (android/prebuilt/voice8, made from the 32-bit one by dynamic quantization of its matrices) in
# place of the 32-bit one: a quarter of its size (341 MB -> 86 MB of download) and, measured on one tablet, speech made
# about half again as fast. Two listeners heard no difference in what is said. KHANA_LM32=1 keeps the 32-bit model.
LM8="$HERE/prebuilt/voice8/flow_lm_step.onnx"
if [ -z "${KHANA_LM32:-}" ] && [ -f "$LM8" ]; then cp "$LM8" "$A/app/models/parsigo/model/onnx/flow_lm_step.onnx"; rm -f "$A/app/models/parsigo/model/onnx/flow_lm_step.onnx.data"; fi
# Refuse to package books, exports, credentials, or test data mixed into the asset folders.
unexpected_asset=$(find "$A/app" \
  \( -type d \( -name .git -o -name keystore -o -name backups -o -name tests -o -name fixtures \) \) -o \
  \( -type f ! -path "$A/app/web/books/samad-*.pdf" ! -path "$A/app/web/books/friend-*.pdf" \( -iname '*.jks' -o -iname '*.keystore' -o -iname '*.p12' -o -iname '*.pem' \
      -o -name '.env*' -o -iname password.txt -o -iname '*.pdf' -o -iname '*.epub' \
      -o -iname '*.docx' -o -iname '*.mp3' \) \))
if [ -n "$unexpected_asset" ]; then
  echo "Unexpected private or test asset in the APK staging directory: ${unexpected_asset#"$A/app/"}" >&2
  exit 1
fi
# Pure-Rust build helpers (woff2-to-ttf, check-calls, verify-apk): compiled once for the host Mac
(cd "$ROOT" && cargo build --locked --release --bin khana-tools "${VENDOR_ARGS[@]+"${VENDOR_ARGS[@]}"}")
KHANA_TOOLS="$ROOT/target/release/khana-tools"
[ -f "$OUT/fonts/Vazirmatn.ttf" ] || { mkdir -p "$OUT/fonts"; "$KHANA_TOOLS" woff2-to-ttf "$ROOT/web/Vazirmatn.woff2" "$OUT/fonts/Vazirmatn.ttf"; }
cp "$OUT/fonts/Vazirmatn.ttf" "$ROOT/web/NotoNaskhArabic-Regular.ttf" "$ROOT/web/NotoNaskhArabic-Bold.ttf" "$A/fonts/"
(cd "$A/app" && find . -type f | sed 's|^\./||' | LC_ALL=C sort | while IFS= read -r f; do printf '%s\t%s\n' "$f" "$(stat -f %z "$f")"; done) > "$A/app.files"

# 5. the APK
rm -f "$OUT/res.zip" "$OUT/unsigned.apk" "$OUT/aligned.apk"
"$BT/aapt2" compile --dir "$HERE/res" -o "$OUT/res.zip"
MANIFEST="$HERE/AndroidManifest.xml"
if [ -n "${KHANA_PUBLIC:-}" ] && [ -n "${KHANA_LITE:-}" ] && [ -n "${KHANA_NO_MIC:-}" ]; then
  # (KHANA_NO_MIC=1: a Lite download that asks for no microphone at all: a voice sample is chosen as a file instead, and the page hides recording)
  MANIFEST="$OUT/AndroidManifest.public.xml"
  grep -v -E 'android.permission.(RECORD_AUDIO|MODIFY_AUDIO_SETTINGS)' "$HERE/AndroidManifest.xml" > "$MANIFEST"
fi
# (the models are compressed inside the APK: about a quarter less to download, where every megabyte costs; the app unpacks them
# on its first start as before. resources.arsc stays uncompressed, as Android 11 and newer require)
"$BT/aapt2" link -o "$OUT/unsigned.apk" --manifest "$MANIFEST" -I "$JAR" -A "$A" -0 .arsc -0 .so \
  --proguard "$OUT/aapt-rules.pro" "$OUT/res.zip"
# R8: the shell shrunk and its names shortened (release), keeping what the manifest and JNI name; non-dev builds
# also strip every log call (proguard-public.pro) so default production builds never leak logs.
PG_PUBLIC=()
if [ -z "${KHANA_DEV:-}" ] || [ -n "${KHANA_PUBLIC:-}" ]; then
  PG_PUBLIC=(--pg-conf "$HERE/proguard-public.pro")
fi
java -cp "$BT/lib/d8.jar" com.android.tools.r8.R8 --release --min-api "$API" --lib "$JAR" --lib "$KT/annotations-13.0.jar" \
  --pg-conf "$OUT/aapt-rules.pro" --pg-conf "$HERE/proguard-rules.pro" "${PG_PUBLIC[@]+"${PG_PUBLIC[@]}"}" --pg-map-output "$OUT/mapping.txt" \
  --output "$OUT/dex" "$OUT/classes.jar" "$KT/kotlin-stdlib.jar"
# (only classes.dex is packed below: a second one would be missing from the app)
[ ! -e "$OUT/dex/classes2.dex" ] || { echo "MORE THAN ONE classes.dex"; exit 1; }
"$KHANA_TOOLS" check-calls "$BT/dexdump" "$SDK/platforms/android-37.0/data/api-versions.xml" "$OUT/dex/classes.dex" "$API"
if [ -z "${KHANA_DEV:-}" ] || [ -n "${KHANA_PUBLIC:-}" ]; then
  # (checked, not hoped: no reference to Android's log, nor to the developer's door into the page, is left in non-dev code)
  if LC_ALL=C grep -q -a 'Landroid/util/Log;' "$OUT/dex/classes.dex"; then echo "RELEASE BUILD STILL CALLS android.util.Log"; exit 1; fi
  if LC_ALL=C grep -q -a 'setWebContentsDebuggingEnabled' "$OUT/dex/classes.dex"; then echo "RELEASE BUILD CAN STILL BE DRIVEN OVER USB"; exit 1; fi
fi
mkdir -p "$OUT/extra/lib"
rm -rf "$OUT/extra/lib/arm64-v8a"
cp -R "$OUT/jniLibs/arm64-v8a" "$OUT/extra/lib/"
cp "$OUT/dex/classes.dex" "$OUT/extra/"
# (fixed times and a sorted order, no extra attributes: the same bytes each build)
(cd "$OUT/extra" && find classes.dex lib -exec touch -h -t 202511030000 {} + && \
  find classes.dex lib -type f | sort | zip -q -X -0 "$OUT/unsigned.apk" -@)
"$BT/zipalign" -P 16 -f 4 "$OUT/unsigned.apk" "$OUT/aligned.apk"

# 6. Sign with the new app's key. Back up this key and its password separately;
# future updates of org.khana.reader.next require the same signing identity.
APK=KetabKhan-Android.apk; [ -n "${KHANA_LITE:-}" ] && APK=KetabKhan-Android-lite.apk
if [ -n "${KHANA_DEV:-}" ] && [ -z "${KHANA_PUBLIC:-}" ]; then APK=KetabKhan-dev.apk; fi
"$BT/apksigner" sign --v1-signing-enabled false --v2-signing-enabled true --v3-signing-enabled true --ks "$K/khana.jks" --ks-pass "file:$K/password.txt" --ks-key-alias khana --out "$OUT/$APK" "$OUT/aligned.apk"
"$BT/apksigner" verify -v --print-certs "$OUT/$APK" | grep -E "Verified using v[23] |Signer #1 certificate SHA-256"
# (never a debuggable APK: any app could then be attached to it over USB and its memory, the open book, read)
if "$BT/aapt2" dump badging "$OUT/$APK" 2>/dev/null | grep -q "application-debuggable"; then echo "APK IS DEBUGGABLE"; rm -f "$OUT/$APK"; exit 1; fi
# (and no folder name of this computer inside the program: the user's own name is in it)
if LC_ALL=C grep -q -a "$HOME" "$OUT/jniLibs/arm64-v8a/libkhana.so" "$OUT/dex/classes.dex"; then echo "A PATH OF THIS COMPUTER IS IN THE APP"; rm -f "$OUT/$APK"; exit 1; fi
# (the translation model, as the phone will read it: uncompressed, on a page of memory, whole; plus required PDF.js assets)
"$KHANA_TOOLS" verify-apk "$OUT/$APK"
rm -f "$OUT/unsigned.apk" "$OUT/aligned.apk"
ls -la "$OUT/$APK"

#!/bin/bash
# Builds "Ketab Khan.app" in this folder. Local builds default to ad hoc signing;
# set MACOS_SIGN_IDENTITY to a Developer ID Application identity for distribution builds.
set -e
cd "$(dirname "$0")/.."
source tools/macos_signing.sh
export PATH="$HOME/.cargo/bin:$PATH"
# (no folder names of this computer inside the program)
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/build"$'\x1f'"--remap-path-prefix=$PWD=/khana"$'\x1f'"--remap-path-prefix=$HOME/.cargo=/cargo"$'\x1f'"--remap-path-prefix=$HOME/.rustup=/rustup"
VENDOR_ARGS=()
if [ -d "$PWD/vendor/crates" ]; then
  VENDOR_ARGS=(--offline --config "source.crates-io.replace-with='vendored-sources'" --config "source.vendored-sources.directory='$PWD/vendor/crates'")
fi
cargo build --locked --release --bin khana --bin khana-ocr "${VENDOR_ARGS[@]}"
APP="Ketab Khan.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$APP/Contents/Frameworks"
cp target/release/khana "$APP/Contents/MacOS/KhanaReaderRust"
# only the app's own Frameworks folder: never the build folder's libraries
install_name_tool -delete_rpath "$PWD/vendor/lib" "$APP/Contents/MacOS/KhanaReaderRust" 2>/dev/null || true
install_name_tool -delete_rpath "@executable_path/../../../../Frameworks" "$APP/Contents/MacOS/KhanaReaderRust" 2>/dev/null || true
# (checked: no folder name of this computer, which holds the user's name, is left inside the program)
if LC_ALL=C grep -q -a "$HOME" "$APP/Contents/MacOS/KhanaReaderRust"; then echo "A PATH OF THIS COMPUTER IS IN THE PROGRAM"; exit 1; fi
# Zero-entitlement sandboxed XPC service for isolated OCR execution
XPC="$APP/Contents/XPCServices/local.khana.reader.rust.ocr.xpc"
mkdir -p "$XPC/Contents/MacOS"
cp target/release/khana-ocr "$XPC/Contents/MacOS/khana-ocr"
cp packaging/OcrXpc-Info.plist "$XPC/Contents/Info.plist"
install_name_tool -delete_rpath "$PWD/vendor/lib" "$XPC/Contents/MacOS/khana-ocr" 2>/dev/null || true
install_name_tool -delete_rpath "@executable_path/../Frameworks" "$XPC/Contents/MacOS/khana-ocr" 2>/dev/null || true
if LC_ALL=C grep -q -a "$HOME" "$XPC/Contents/MacOS/khana-ocr"; then echo "A PATH OF THIS COMPUTER IS IN THE OCR XPC HELPER"; exit 1; fi
cp packaging/Info.plist "$APP/Contents/"
cp packaging/AppIcon.icns "$APP/Contents/Resources/"
cp -R web "$APP/Contents/Resources/web"
if [ -f MODELS.sha256 ]; then
  # Verify every bundled model and native library listed in MODELS.sha256 that exists in this tree.
  grep -v '^#' MODELS.sha256 | while IFS= read -r line; do
    [ -z "$line" ] && continue
    f="${line#*  }"
    if [ -f "$f" ]; then printf '%s\n' "$line" | shasum -a 256 -c - >/dev/null || { echo "CHECKSUM MISMATCH: $f"; exit 1; }; fi
  done
fi
# (the project's own voice samples are kept in voices/ because they are small: put them where the models are, if missing)
mkdir -p models/parsigo/voices
for f in voices/*.wav; do
  if [ -f "$f" ] && [ ! -e "models/parsigo/voices/$(basename "$f")" ]; then cp "$f" models/parsigo/voices/; fi
done
# (ParisaOCR, which reads scanned pages, is small and kept in ocr-models/)
mkdir -p models/ocr/parisaocr-fa
cp ocr-models/parisaocr-fa/* models/ocr/parisaocr-fa/
# (the pronunciation model's decoder with a memory: only its wiring, the weights are g2p_decoder.onnx.data; tools/build_g2p_memory.py)
cp g2p-model/g2p_decoder_memory.onnx models/parsigo/model/onnx/
cp -cRL models "$APP/Contents/Resources/models"
# The voice model's 8-bit copy, as on phones and Windows (android/build.sh says how it is made): on an M2 Pro sound was made
# about 1.8 times faster with about 0.6 GB less memory, and a listener heard no difference. KHANA_LM32=1 keeps the 32-bit model.
LM8=android/prebuilt/voice8/flow_lm_step.onnx
if [ -z "${KHANA_LM32:-}" ] && [ -f "$LM8" ]; then
  cp "$LM8" "$APP/Contents/Resources/models/parsigo/model/onnx/flow_lm_step.onnx"
  rm -f "$APP/Contents/Resources/models/parsigo/model/onnx/flow_lm_step.onnx.data"
fi
rm -f "$APP/Contents/Resources/models/parsigo/model/normalize_fa.py"
rm -rf "$APP/Contents/Resources/models/translate"/nllb-200-*  # (the translator is Hy-MT3; the older ones are kept here to compare with)
rm -rf "$APP/Contents/Resources/models/asr/vosk-model-small-fa-0.5/test"  # (the model's own Python example)
[ -f vendor/lib/libkhana_llm.dylib ] || bash tools/build_llm.sh mac
bash tools/check_engines.sh vendor/lib/*.dylib
for l in libvosk libctranslate2 libonnxruntime libkhana_llm; do
  cp vendor/lib/$l.dylib "$APP/Contents/Frameworks/"
done
macos_sign_bundle "$APP"
if [[ "$MACOS_SIGN_IDENTITY" == "-" ]]; then
  echo "Built with ad hoc signing for local use. Downloadable releases need Developer ID signing and notarization."
fi
echo "built $APP"

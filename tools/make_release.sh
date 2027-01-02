#!/bin/bash
# The public Mac downloads, in dist/: the built app without the voices whose source is unknown, as disk images. Three sizes,
# because many readers pay dearly for every megabyte:
#   KetabKhan-Mac-lite.dmg    about 0.2 GB, one file: reads Farsi aloud, MP3, scanned pages; no translator, no dictation
#   KetabKhan-Mac-medium.dmg  about 1.6 GB, one file: the same with the translator (Hy-MT3, as on Android)
#   KetabKhan-Mac.dmg + parts about 3.1 GB, split under GitHub's 2 GiB limit per file: the translator and dictation
# Run tools/make_app.sh first. The app in this folder is not changed.
set -e
cd "$(dirname "$0")/.."
source tools/macos_signing.sh
macos_require_release_signing
SRC="Ketab Khan.app"
STAGE="dist/stage"
rm -rf dist
mkdir -p "$STAGE"
cp -cR "$SRC" "$STAGE/"
APP="$STAGE/$SRC"
M="$APP/Contents/Resources/models"
rm -rf "$M/voices"
cp LICENSE THIRD_PARTY_NOTICES.md "$STAGE/"
find "$STAGE" -name .DS_Store -delete

[ -f "$M/translate/hy-mt3-1.8b/model.gguf" ] || { echo "the app has no translator (models/translate/hy-mt3-1.8b)" >&2; exit 1; }

# full: with the dictation model
macos_sign_bundle "$APP"
hdiutil create -quiet -volname "Ketab Khan" -srcfolder "$STAGE" -format UDZO -ov dist/whole.dmg
macos_sign_dmg dist/whole.dmg
macos_notarize_dmg dist/whole.dmg
hdiutil segment -quiet -segmentSize 1900m -o dist/KetabKhan-Mac dist/whole.dmg
rm -f dist/whole.dmg

# medium: without the dictation model
rm -rf "$M/whisper"
macos_sign_bundle "$APP"
hdiutil create -quiet -volname "Ketab Khan" -srcfolder "$STAGE" -format ULMO -ov dist/KetabKhan-Mac-medium.dmg
macos_sign_dmg dist/KetabKhan-Mac-medium.dmg
macos_notarize_dmg dist/KetabKhan-Mac-medium.dmg

# light: no translator at all
rm -rf "$M/translate" "$APP/Contents/Frameworks/libkhana_llm.dylib"
macos_sign_bundle "$APP"
hdiutil create -quiet -volname "Ketab Khan" -srcfolder "$STAGE" -format ULMO -ov dist/KetabKhan-Mac-lite.dmg
macos_sign_dmg dist/KetabKhan-Mac-lite.dmg
macos_notarize_dmg dist/KetabKhan-Mac-lite.dmg

rm -rf "$STAGE"
ls -la dist
(cd dist && shasum -a 256 * > SHA256SUMS.txt)
cat dist/SHA256SUMS.txt

# Reproducible Builds & Verification

## 1. Verify Official Downloads in One Command

After downloading release files into `dist/` (together with `SHA256SUMS.txt`), run:

```bash
bash tools/verify_release.sh dist/
```

This verifies:
- Every present file's SHA-256 checksum matches `SHA256SUMS.txt`.
- Every Android APK is signed with APK Signature Scheme v2 & v3 by the published release certificate:
  `EA:5A:BD:6B:BA:AC:8D:EB:50:DF:CA:F1:4F:71:0D:02:7E:50:02:14:C3:84:98:00:F1:22:79:42:90:74:95:0F`
- The APK does not carry `application-debuggable`.

## 2. Verify Bundled AI Models & Native Libraries

Check every file in `models/`, `vendor/lib/`, `android/prebuilt/`, and `voices/` against `MODELS.sha256`:

```bash
grep -v '^#' MODELS.sha256 | shasum -a 256 -c | grep -vc ': OK$'   # 0 = all files valid
```

## 3. Reproducibly Build & Compare Android APKs

`android/build.sh` pins timestamps (`SOURCE_DATE_EPOCH=1762128000`, `TZ=UTC`, `LC_ALL=C`), sorts archive entries, strips local `$HOME` paths (`--remap-path-prefix`), uses vendored Rust crates (`vendor/crates`), compiles the Kotlin shell with one fixed compiler (Kotlin 2.4.0, in `android/toolchain/kotlinc`), and uses deterministic R8/aapt2/zipalign settings:

```bash
export KHANA_ANDROID_SIGNING_DIR="/path/to/test-or-release-keystore"
KHANA_PUBLIC=1 bash android/build.sh
```

The full apps translate with Hy-MT3, whose engine is built from [llama.cpp](https://github.com/ggml-org/llama.cpp) v1.2.0 (commit
`7b923e60af99239b876f33c192b736623ab573cf`): unpack its source as `vendor/llama.cpp`. `tools/build_llm.sh`, started by `android/build.sh`,
`tools/make_app.sh` and the Windows build, compiles only the parts named in it.

Because only the release maintainer holds the private release signing key (`khana.jks`), third-party verifiers building with their own test keystore can compare the unsigned payload (`classes.dex`, `lib/arm64-v8a/libkhana.so`, `assets/`, `resources.arsc`) byte-for-byte against the published APK using `unzip -l` / `apksigner` / `diff`.

## 4. Shared Desktop Model Pack (Smaller App Updates)

On macOS and Windows, Ketab Khan checks these folders in order when locating `models/`:
1. `KHANA_MODELS` environment variable (if set)
2. `models/` beside the executable (or `Contents/Resources/models/` inside `Ketab Khan.app`)
3. Shared user data folder (`~/Library/Application Support/Khana Reader Rust/models` on macOS, `%LOCALAPPDATA%\Khana Reader Rust\models` on Windows)

Desktop users can also drop a translation model (on the Mac `nllb-200-600M` or `nllb-200-3.3B`) into `shared_models_dir/translate/`, so that a Lite build gains offline translation without downloading the full bundle. When the app has Hy-MT3 as well, it uses that one.

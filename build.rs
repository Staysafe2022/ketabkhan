// Builds the small native layers (CoreText, Apple Vision, CTranslate2, LAME) and links the libraries
// copied from the Python app (vendor/lib: the same Vosk and CTranslate2 builds it uses).
// CTranslate2 is for the Mac only (dictation, and an older translator a reader may add). For Android (android/build.sh)
// only LAME is built here, with the NDK; Vosk and ONNX Runtime are the libraries in android/build/jniLibs.
fn main() {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let android = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android");
    // Windows: no native layer (no MP3 maker yet; the translator's engine and onnxruntime.dll are loaded at run time)
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        return;
    }
    // `shell`: a phone, whose Java or Swift shell gives the folders, the models and the ONNX Runtime library at start
    println!("cargo:rustc-check-cfg=cfg(shell)");
    if android {
        println!("cargo:rustc-cfg=shell");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // The per-WebView proxy API is available only on macOS 14+. Apply a WebKit
        // content blocker on every supported macOS version before either view loads.
        cc::Build::new()
            .file("native/network_guard.m")
            .flag("-fobjc-arc")
            .warnings(false)
            .opt_level(2)
            .compile("network_guard");
        println!("cargo:rustc-link-lib=framework=WebKit");
        println!("cargo:rustc-link-lib=framework=AppKit");
        println!("cargo:rerun-if-changed=native/network_guard.m");
        // the Mac's media keys and headphone buttons («Now Playing»)
        cc::Build::new().file("native/nowplaying.m").flag("-fobjc-arc").warnings(false).opt_level(2).compile("nowplaying");
        println!("cargo:rustc-link-lib=framework=MediaPlayer");
        println!("cargo:rerun-if-changed=native/nowplaying.m");
    }
    if android {
        println!("cargo:rustc-link-lib=dylib=log");
        println!("cargo:rustc-link-search=native={}", root.join("android/build/jniLibs/arm64-v8a").display());
        // (16 KB pages: phones with Android 15 and newer may use them, and then load only libraries
        // aligned for them, as Vosk's and ONNX Runtime's are)
        println!("cargo:rustc-link-arg=-Wl,-z,max-page-size=16384");
        lame(&root, true);
        return;
    }
    let lib = root.join("vendor/lib");
    // the translated PDF, laid out by CoreText
    cc::Build::new().file("native/typeset.c").opt_level(2).compile("typeset");
    println!("cargo:rustc-link-lib=framework=CoreText");
    println!("cargo:rerun-if-changed=native/typeset.c");
    // Apple Vision text recognition
    cc::Build::new().file("native/vision.m").flag("-fobjc-arc").opt_level(2).compile("vision_shim");
    for f in ["Vision", "Foundation", "CoreGraphics"] {
        println!("cargo:rustc-link-lib=framework={f}");
    }
    println!("cargo:rerun-if-changed=native/vision.m");
    // CTranslate2 4.9.4 (translation), through a small C++ layer
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .file("native/ct2_shim.cpp")
        .include(root.join("vendor/ct2include"))
        .warnings(false)
        .opt_level(2)
        .compile("ct2_shim");
    println!("cargo:rustc-link-lib=dylib=ctranslate2");
    println!("cargo:rustc-link-lib=dylib=c++");
    println!("cargo:rerun-if-changed=native/ct2_shim.cpp");
    // (the layer must be built again with the headers of the library it is linked to)
    println!("cargo:rerun-if-changed=vendor/ct2include");
    println!("cargo:rerun-if-changed=vendor/lib/libctranslate2.dylib");
    lame(&root, false);
    println!("cargo:rustc-link-search=native={}", lib.display());
    // Search the app bundle's Frameworks folder first; only add vendor/lib rpath in debug builds.
    println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
    if std::env::var("PROFILE").as_deref() != Ok("release") {
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib.display());
    }
}

/// LAME 3.100, the MP3 encoder inside the Python app's lameenc (library part only)
fn lame(root: &std::path::Path, android: bool) {
    let mut lame = cc::Build::new();
    if android {
        harden_android_cc(&mut lame, root);
    }
    for e in std::fs::read_dir(root.join("vendor/lame/libmp3lame")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "c") {
            lame.file(p);
        }
    }
    lame.include(root.join("vendor/lame"))
        .include(root.join("vendor/lame/include"))
        .include(root.join("vendor/lame/libmp3lame"))
        .define("HAVE_CONFIG_H", None)
        .warnings(false)
        .opt_level(3)
        .compile("mp3lame");
    println!("cargo:rerun-if-changed=vendor/lame");
}

fn harden_android_cc(cc: &mut cc::Build, root: &std::path::Path) {
    cc.flag(prefix_map(root))
        .flag("-fstack-protector-strong")
        .define("_FORTIFY_SOURCE", Some("2"))
        .flag("-ftrivial-auto-var-init=zero")
        .flag("-mbranch-protection=standard");
}

/// (Android: this Mac's folder names left out of the library's file names, e.g. in assert messages,
/// so the build is the same wherever it is made)
fn prefix_map(root: &std::path::Path) -> String {
    format!("-ffile-prefix-map={}=/khana", root.display())
}

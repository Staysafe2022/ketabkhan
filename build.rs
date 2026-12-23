// Builds the small native layers (CoreText, Apple Vision, CTranslate2, LAME) and links the libraries
// copied from the Python app (vendor/lib: the same Vosk and CTranslate2 builds it uses).
// For Android (android/build.sh) only CTranslate2's layer and LAME are built here, with the NDK;
// CTranslate2 itself is android/build/ct2 (android/build_ct2.sh), Vosk and ONNX Runtime the
// libraries in android/build/jniLibs.
fn main() {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let android = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android");
    let ios = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("ios");
    // Windows: no native layer (no translator, no MP3 maker yet): ONNX Runtime's onnxruntime.dll is loaded at run time
    println!("cargo:rustc-check-cfg=cfg(ct2_native)");
    println!("cargo:rerun-if-env-changed=KHANA_CT2_DIR");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // the full Windows app: CTranslate2 (built as ctranslate2.dll by the GitHub build) and its small C layer; without KHANA_CT2_DIR the
        // light app, which has no translator
        if let Ok(dir) = std::env::var("KHANA_CT2_DIR") {
            cc::Build::new()
                .cpp(true)
                .std("c++17")
                .file("native/ct2_shim.cpp")
                .include(root.join("vendor/ct2include"))
                .define("_CRT_SECURE_NO_WARNINGS", None)
                .warnings(false)
                .compile("ct2_shim");
            println!("cargo:rustc-link-search=native={dir}");
            println!("cargo:rustc-link-lib=ctranslate2");
            println!("cargo:rustc-cfg=ct2_native");
        }
        return;
    }
    // `shell`: a phone, whose Java or Swift shell gives the folders, the models and the ONNX Runtime library at start
    println!("cargo:rustc-check-cfg=cfg(shell)");
    if android || ios {
        println!("cargo:rustc-cfg=shell");
    }
    if ios {
        // The iPhone: the small native layers are built here; CTranslate2 and ONNX Runtime are linked by the shell's build
        // (ios/build.sh), so nothing is asked for here that does not exist yet.
        cc::Build::new().file("native/typeset.c").opt_level(2).compile("typeset");
        cc::Build::new().file("native/vision.m").flag("-fobjc-arc").warnings(false).opt_level(2).compile("vision_shim");
        cc::Build::new()
            .cpp(true)
            .std("c++17")
            .file("native/ct2_shim.cpp")
            .include(root.join("vendor/ct2include"))
            .warnings(false)
            .opt_level(2)
            .compile("ct2_shim");
        lame(&root, false);
        for f in ["CoreText", "Vision", "Foundation", "CoreGraphics"] {
            println!("cargo:rustc-link-lib=framework={f}");
        }
        println!("cargo:rerun-if-changed=native");
        return;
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
        let ct2 = root.join("android/build/ct2");
        let mut shim = cc::Build::new();
        shim.cpp(true)
            .std("c++17")
            .file("native/ct2_shim.cpp")
            .include(root.join("android/toolchain/ct2-src/include"))
            .cpp_link_stdlib(None)
            .warnings(false)
            .opt_level(2);
        harden_android_cc(&mut shim, &root);
        shim.compile("ct2_shim");
        println!("cargo:rustc-link-search=native={}", ct2.display());
        println!("cargo:rustc-link-lib=static=ctranslate2");
        println!("cargo:rustc-link-lib=static=omp");
        // (the NDK's C++ library inside libkhana.so: Vosk and ONNX Runtime carry their own)
        println!("cargo:rustc-link-lib=static=c++_static");
        println!("cargo:rustc-link-lib=static=c++abi");
        println!("cargo:rustc-link-lib=dylib=log");
        println!("cargo:rustc-link-search=native={}", root.join("android/build/jniLibs/arm64-v8a").display());
        // (16 KB pages: phones with Android 15 and newer may use them, and then load only libraries
        // aligned for them, as Vosk's and ONNX Runtime's are)
        println!("cargo:rustc-link-arg=-Wl,-z,max-page-size=16384");
        println!("cargo:rerun-if-changed=native/ct2_shim.cpp");
        println!("cargo:rerun-if-changed=android/build/ct2/libctranslate2.a");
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

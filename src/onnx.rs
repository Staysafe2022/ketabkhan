
use ort::{GraphOptimizationLevel, Session};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[cfg(windows)]
fn dylib() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.parent().map(|d| d.join("onnxruntime.dll")).unwrap_or_default()
}

#[cfg(all(not(shell), not(windows)))]
fn dylib() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    for anc in exe.ancestors().skip(1).take(6) {
        let f = anc.join("Frameworks/libonnxruntime.dylib");
        if f.is_file() {
            return f;
        }
    }
    if exe.ancestors().any(|a| a.file_name().is_some_and(|n| n == "target")) {
        return crate::vocab::dev_root().join("vendor/lib/libonnxruntime.dylib");
    }
    exe.parent().map(|d| d.join("libonnxruntime.dylib")).unwrap_or_default()
}

#[cfg(shell)]
fn dylib() -> PathBuf {
    crate::platform::ort_library()
}

pub fn init() {
    static I: OnceLock<()> = OnceLock::new();
    I.get_or_init(|| {
        let _ = ort::init_from(dylib().to_string_lossy()).with_name("khana").with_telemetry(false).commit();
    });
}

pub fn session(path: &Path, intra: Option<usize>) -> ort::Result<Session> {
    init();
    let mut b = Session::builder()?
        .with_optimization_level(GraphOptimizationLevel::Level3)?
        // Disable ORT busy-spinning so concurrent TTS, G2P, translation, and AudioTrack threads
        // never fight over spinlocks or waste CPU/thermal headroom on mobile big.LITTLE SoCs.
        .with_config_entry("session.intra_op.allow_spinning", "0")?
        .with_config_entry("session.inter_op.allow_spinning", "0")?;
    // On the phone/tablet ONNX Runtime's memory arena only ever grows. A shared arena that grows only by what is
    // asked (1.71-1.80) still never gave memory back: a 13-hour export on the tablet held 4.9 GB after 7 hours
    // of audio, filled the swap and ran about five times slower. With no arena at all (and no memory-pattern
    // plan) every buffer is given back after its step.
    if cfg!(shell) {
        b = b.with_memory_pattern(false)?
            .with_execution_providers([ort::CPUExecutionProvider::default().build()])?;
    }
    if let Some(n) = intra {
        b = b.with_intra_threads(n)?.with_inter_threads(1)?;
    }
    b.commit_from_file(path)
}

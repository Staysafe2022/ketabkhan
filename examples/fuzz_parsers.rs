//! Feeds damaged files to everything in the engine that reads a file, and reports what stops it: a panic, a case that is slow, or
//! one that never ends. It starts from the small files of tests/samples and from any files given, changes them at random (the
//! same way for the same --seed), opens the result as the app does, reads its first pages and prepares them for the voice.
//!
//!     cargo run --release --example fuzz_parsers -- [--seconds 60] [--seed 1] [--threads 6] [--only docx,epub] [--no-large]
//!                                                   [--seeds DIR] [--found DIR]
//!     ... -- --write-seeds DIR      the samples as files
//!     ... -- --case FILE            one file, with its time
//!
//! First come the large and the hostile files (each once), then the random ones until the time is up. What stopped the engine is
//! kept in --found, ready for --case. The exit code is 1 after a panic or a case that never ended.

#![forbid(unsafe_code)]

use khana::doc::Engines;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[path = "../tests/samples/mod.rs"]
mod samples;

use samples::app::{engines, run};
use samples::damage::{damage, large, Rng};

/// A small damaged file should be refused or opened in a moment
const SLOW: Duration = Duration::from_millis(1000);
const NEVER: Duration = Duration::from_secs(20);
/// (a file of some megabytes may take longer)
const SLOW_LARGE: Duration = Duration::from_secs(5);
const NEVER_LARGE: Duration = Duration::from_secs(60);
/// The threads of an Android app have a stack of about a megabyte
const STACK: usize = 1 << 20;

// --------------------------------------------------------------------------------------------------------------- the workers

struct Case {
    name: String,
    data: Vec<u8>,
    since: Instant,
    large: bool,
}

#[derive(Default)]
struct Kind {
    cases: u64,
    longest: Duration,
}

struct State {
    now: Vec<Mutex<Option<Case>>>,
    kinds: Mutex<BTreeMap<String, Kind>>,
    /// where a panic came from -> how often, and the first file
    panics: Mutex<BTreeMap<String, (u64, PathBuf)>>,
    slow: Mutex<Vec<(Duration, String, usize, PathBuf)>>,
    never: Mutex<Vec<(String, usize, PathBuf)>>,
    cases: AtomicU64,
    next_large: AtomicUsize,
    found: PathBuf,
}

thread_local! {
    static WHERE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

impl State {
    fn keep(&self, why: &str, name: &str, data: &[u8]) -> PathBuf {
        let sum = data.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
        let p = self.found.join(format!("{why}-{sum:016x}-{name}"));
        let _ = std::fs::write(&p, data);
        p
    }

    fn one(&self, slot: usize, name: &str, data: Vec<u8>, large: bool, engines: &[Arc<Engines>; 2], tmp: &Path) {
        let since = Instant::now();
        *self.now[slot].lock().unwrap() = Some(Case { name: name.to_string(), data: data.clone(), since, large });
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(name, &data, engines, tmp)));
        let took = since.elapsed();
        *self.now[slot].lock().unwrap() = None;
        self.cases.fetch_add(1, Ordering::Relaxed);
        {
            let kind = if large { "large files".to_string() } else { name.to_string() };
            let mut k = self.kinds.lock().unwrap();
            let k = k.entry(kind).or_default();
            k.cases += 1;
            k.longest = k.longest.max(took);
        }
        if res.is_err() {
            let at = WHERE.with(|w| w.borrow().clone());
            let mut p = self.panics.lock().unwrap();
            let n = p.get(&at).map_or(0, |x| x.0);
            if n == 0 {
                let file = self.keep("panic", name, &data);
                println!("PANIC {at}\n      {}", file.display());
                p.insert(at, (1, file));
            } else if let Some(x) = p.get_mut(&at) {
                x.0 += 1;
            }
        }
        if took > if large { SLOW_LARGE } else { SLOW } {
            let file = self.keep("slow", name, &data);
            println!("SLOW  {:.1} s for {} KB: {}", took.as_secs_f64(), data.len() / 1024, file.display());
            self.slow.lock().unwrap().push((took, name.to_string(), data.len(), file));
        }
    }
}

fn work(st: Arc<State>, slot: usize, seed: u64, until: Instant, seeds: Arc<Vec<(String, Vec<u8>)>>, large: Arc<Vec<(String, Vec<u8>)>>, engines: [Arc<Engines>; 2]) {
    let tmp = std::env::temp_dir().join(format!("fuzz-{}-{slot}-{seed}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    loop {
        let i = st.next_large.fetch_add(1, Ordering::Relaxed);
        let Some((name, data)) = large.get(i) else { break };
        st.one(slot, name, data.clone(), true, &engines, &tmp);
    }
    let mut n = 0u64;
    while Instant::now() < until && !seeds.is_empty() {
        n += 1;
        // (every case has its own start, so it does not hang on the ones before it)
        let mut r = Rng::new(seed ^ (slot as u64) << 48 ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let (name, data) = r.one(&seeds);
        let (name, mut data) = (name.clone(), data.clone());
        for _ in 0..1 + r.below(2) {
            data = damage(&mut r, &name, &data);
        }
        st.one(slot, &name, data, false, &engines, &tmp);
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    // (the engine keeps a book's corrections in the user's folder: here in an empty one)
    if std::env::var_os("KHANA_FUZZ_HOME").is_none() {
        let home = std::env::temp_dir().join(format!("fuzz-home-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let st = std::process::Command::new(std::env::current_exe().unwrap())
            .args(&args).env("HOME", &home).env("LOCALAPPDATA", &home).env("KHANA_FUZZ_HOME", &home).status().unwrap();
        let _ = std::fs::remove_dir_all(&home);
        if st.code().is_none() {
            println!("THE ENGINE DIED (no panic: a stack that ran over, or the like): {st}. Run again with the same --seed and --threads 1");
        }
        std::process::exit(st.code().unwrap_or(2));
    }
    if let Some(dir) = value("--write-seeds") {
        std::fs::create_dir_all(&dir).unwrap();
        for (name, data) in samples::all() {
            std::fs::write(Path::new(&dir).join(name), data).unwrap();
        }
        return;
    }
    std::panic::set_hook(Box::new(|info| {
        let at = info.location().map_or(String::new(), |l| format!("{}:{}", l.file(), l.line()));
        let what = info.payload().downcast_ref::<String>().cloned().or(info.payload().downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
        WHERE.with(|w| *w.borrow_mut() = format!("{at}: {}", what.chars().take(160).collect::<String>()));
    }));
    let engines = engines();
    if let Some(f) = value("--case") {
        let name = Path::new(&f).file_name().unwrap().to_string_lossy().into_owned();
        // (a file kept by an earlier run has the reason and a sum before its name)
        let name = name.splitn(3, '-').nth(2).filter(|_| name.starts_with("panic-") || name.starts_with("slow-") || name.starts_with("never-")).map_or(name.clone(), str::to_string);
        let data = std::fs::read(&f).unwrap();
        let t = Instant::now();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&name, &data, &engines, &std::env::temp_dir())));
        // (the first reading also loads the word lists, which happens once in the app's life: the second is the file's own time)
        let first = t.elapsed().as_secs_f64();
        let t = Instant::now();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&name, &data, &engines, &std::env::temp_dir())));
        println!("{name}: {first:.2} s, again {:.2} s, {}", t.elapsed().as_secs_f64(), if r.is_ok() { "no panic".into() } else { WHERE.with(|w| format!("PANIC {}", w.borrow())) });
        std::process::exit(i32::from(r.is_err()));
    }
    let seconds: u64 = value("--seconds").and_then(|s| s.parse().ok()).unwrap_or(60);
    let seed: u64 = value("--seed").and_then(|s| s.parse().ok()).unwrap_or(1);
    let threads: usize = value("--threads").and_then(|s| s.parse().ok()).unwrap_or(6);
    let found = PathBuf::from(value("--found").unwrap_or_else(|| std::env::temp_dir().join("fuzz-found").to_string_lossy().into_owned()));
    std::fs::create_dir_all(&found).unwrap();
    let mut seeds: Vec<(String, Vec<u8>)> = samples::all().into_iter().map(|(n, d)| (n.to_string(), d)).collect();
    if let Some(dir) = value("--seeds") {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if let Ok(d) = std::fs::read(e.path())
                && d.len() <= 2_000_000 && !name.starts_with('.') && !seeds.iter().any(|s| s.0 == name && s.1 == d) {
                seeds.push((name, d));
            }
        }
    }
    let mut hostile = if args.iter().any(|a| a == "--no-large") { Vec::new() } else { large() };
    if let Some(only) = value("--only") {
        let only: Vec<&str> = only.split(',').collect();
        let wanted = |n: &str| only.iter().any(|o| n.contains(o));
        seeds.retain(|s| wanted(&s.0));
        hostile.retain(|s| wanted(&s.0));
    }
    println!("{} samples, {} large files, {threads} threads, seed {seed}, {seconds} s", seeds.len(), hostile.len());
    let started = Instant::now();
    let until = started + Duration::from_secs(seconds);
    let (seeds, hostile) = (Arc::new(seeds), Arc::new(hostile));
    let st = Arc::new(State {
        now: (0..threads + 64).map(|_| Mutex::new(None)).collect(),
        kinds: Mutex::default(), panics: Mutex::default(), slow: Mutex::default(), never: Mutex::default(),
        cases: AtomicU64::new(0), next_large: AtomicUsize::new(0), found,
    });
    let start = |slot: usize| {
        let (st, seeds, hostile, engines) = (st.clone(), seeds.clone(), hostile.clone(), engines.clone());
        std::thread::Builder::new().stack_size(STACK).spawn(move || work(st, slot, seed, until, seeds, hostile, engines)).unwrap()
    };
    let mut at_work: Vec<(usize, std::thread::JoinHandle<()>)> = (0..threads).map(|s| (s, start(s))).collect();
    let mut slots = threads;
    while !at_work.is_empty() {
        std::thread::sleep(Duration::from_millis(100));
        at_work.retain(|w| !w.1.is_finished());
        let mut lost = Vec::new();
        for (k, (slot, _)) in at_work.iter().enumerate() {
            let now = st.now[*slot].lock().unwrap();
            if let Some(c) = now.as_ref().filter(|c| c.since.elapsed() > if c.large { NEVER_LARGE } else { NEVER }) {
                let file = st.keep("never", &c.name, &c.data);
                println!("NEVER ended: {} KB: {}", c.data.len() / 1024, file.display());
                st.never.lock().unwrap().push((c.name.clone(), c.data.len(), file));
                lost.push(k);
            }
        }
        // (a thread cannot be stopped: it is left behind, and another takes its place)
        for k in lost.into_iter().rev() {
            std::mem::forget(at_work.remove(k));
            if slots < st.now.len() {
                at_work.push((slots, start(slots)));
                slots += 1;
            }
        }
    }
    println!("\n{:<24}{:>10}{:>14}", "file", "cases", "longest");
    for (name, k) in st.kinds.lock().unwrap().iter() {
        println!("{name:<24}{:>10}{:>12.2} s", k.cases, k.longest.as_secs_f64());
    }
    let (panics, slow, never) = (st.panics.lock().unwrap(), st.slow.lock().unwrap(), st.never.lock().unwrap());
    println!("\n{} cases in {:.0} s: {} panics at {} places, {} slow, {} that never ended", st.cases.load(Ordering::Relaxed), started.elapsed().as_secs_f64(),
        panics.values().map(|p| p.0).sum::<u64>(), panics.len(), slow.len(), never.len());
    for (at, (n, file)) in panics.iter() {
        println!("  panic x{n} {at}\n        {}", file.display());
    }
    std::process::exit(i32::from(!panics.is_empty() || !never.is_empty()));
}

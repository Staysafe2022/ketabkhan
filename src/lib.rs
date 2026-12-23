
#![deny(unsafe_code)]

pub mod consts;
pub mod difflib;
pub mod doc;
pub mod chapters;
pub mod edits;
pub mod voice;
pub mod ebook;
pub mod phon;
pub mod pyre;
pub mod spm;
pub mod oldfont;
pub mod text;
pub mod vocab;
pub mod g2p;
pub mod normfa;
pub mod onnx;
pub mod audio;
pub mod prosody;
pub mod lexicon;
pub mod readings;
pub mod tense;
pub mod lock;
pub mod asr;
pub mod stt;
pub mod planner;
pub mod tts;
pub mod vowels;
pub mod mp3;
pub mod stretch;
pub mod app;
pub mod opened;
pub mod pdfview;
#[cfg(target_os = "macos")]
pub mod mac;
pub mod platform;
pub mod private_fs;
pub mod vault;
#[cfg(any(target_os = "android", target_os = "ios"))]
pub mod android;
pub mod engines;
#[allow(unsafe_code)]
pub mod ffi;
pub mod translate;
pub mod ocr;

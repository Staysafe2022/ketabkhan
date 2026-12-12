
use crate::pyre::*;

fn plain(text: &str) -> String {
    let t = text.replace('ي', "ی").replace('ك', "ک").replace('\u{200c}', " ");
    split_ws(&t).join(" ")
}

pub fn command_word(text: &str) -> Option<&'static str> {
    let t = plain(text);
    if search(r"بند", &t) && search(r"(?:عوض|تغییر|تبدیل|بنویس|بازنویسی|جایگزین|جدید|دوباره)", &t) {
        Some("rewrite")
    } else if search(r"(?:اضافه|کسره)", &t) {
        Some("ezafe")
    } else if search(r"جدا", &t) {
        Some("split")
    } else if search(r"(?:تلفظ|جور|جوری|بخوان|خوانده|اصلاح|درست)", &t) {
        Some("say")
    } else if search(r"بند", &t) && search(r"(?:حذف|پاک)", &t) {
        Some("paragraph")
    } else if search(r"(?:حذف|پاک)", &t) {
        Some("delete")
    } else if search(r"(?:عوض|تبدیل|تغییر|جایگزین)", &t) {
        Some("replace")
    } else {
        None
    }
}

pub fn is_yes(text: &str) -> bool {
    let t = plain(text);
    !search(r"(?:نه|خیر|نادرست|لغو|غلط)", &t) && search(r"(?:^|\s)(?:بله|آره|اره|آری|بلی|درست|تایید|تأیید|باشه|قبول|انجام\s+بده|انجام\s+بدهید)(?:\s|$)", &t)
}


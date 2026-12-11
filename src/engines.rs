
use crate::doc::Engines;

pub fn engines() -> Engines {
    Engines {
        ocr: Some(Box::new(crate::ocr::ocr_gray_traced)),
        translate: if crate::translate::ready() {
            Some(Box::new(|paras: &[String], lang: &str| crate::translate::translate_page(paras, lang)))
        } else {
            None
        },
    }
}


use crate::ffi::lame::Encoder;

pub struct Mp3(Encoder);

impl Mp3 {
    pub fn new(rate: u32, bitrate_kbps: u32) -> Result<Mp3, String> {
        Encoder::new(rate, bitrate_kbps, 5).map(Mp3)
    }

    pub fn encode(&mut self, pcm: &[i16]) -> Vec<u8> {
        self.0.encode(pcm)
    }

    pub fn flush(&mut self) -> Vec<u8> {
        self.0.flush()
    }
}

fn utf16_text(s: &str) -> Vec<u8> {
    // encoding 1: UTF-16 with a byte-order mark, which every ID3v2.3 reader takes for Persian
    let mut b = vec![1u8, 0xFF, 0xFE];
    for u in s.encode_utf16() { b.extend_from_slice(&u.to_le_bytes()); }
    b.extend_from_slice(&[0, 0]);
    b
}

fn frame(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(10 + body.len());
    f.extend_from_slice(id);
    f.extend_from_slice(&(body.len() as u32).to_be_bytes());
    f.extend_from_slice(&[0, 0]);
    f.extend_from_slice(body);
    f
}

/// An ID3v2.3 tag with the book's title and its chapters (CHAP frames and a CTOC table, the ID3 chapter addendum),
/// so audiobook and podcast players list the chapters and jump between them. `chapters` are (start ms, title);
/// each ends where the next begins, the last at `total_ms`. Goes before the first MP3 frame.
pub fn id3_chapters(title: &str, chapters: &[(u32, String)], total_ms: u32) -> Vec<u8> {
    let chapters = &chapters[..chapters.len().min(255)];
    let mut body = frame(b"TIT2", &utf16_text(title));
    body.extend(frame(b"TALB", &utf16_text(title)));
    let mut toc = b"toc\0".to_vec();
    toc.push(0x03); // top level, ordered
    toc.push(chapters.len() as u8);
    for i in 0..chapters.len() { toc.extend_from_slice(format!("ch{i}\0").as_bytes()); }
    body.extend(frame(b"CTOC", &toc));
    for (i, (start, name)) in chapters.iter().enumerate() {
        let end = chapters.get(i + 1).map(|c| c.0).unwrap_or(total_ms).max(*start);
        let mut c = format!("ch{i}\0").into_bytes();
        c.extend_from_slice(&start.to_be_bytes());
        c.extend_from_slice(&end.to_be_bytes());
        c.extend_from_slice(&[0xFF; 8]); // no byte offsets: players go by time
        c.extend(frame(b"TIT2", &utf16_text(name)));
        body.extend(frame(b"CHAP", &c));
    }
    let n = body.len() as u32;
    let mut tag = b"ID3\x03\x00\x00".to_vec();
    tag.extend_from_slice(&[(n >> 21 & 0x7F) as u8, (n >> 14 & 0x7F) as u8, (n >> 7 & 0x7F) as u8, (n & 0x7F) as u8]);
    tag.extend(body);
    tag
}

#[cfg(test)]
mod tests {
    use super::Mp3;

    #[test]
    fn encodes_valid_mp3_at_tts_rate() {
        let rate = 24_000u32;
        let mut enc = Mp3::new(rate, 64).expect("lame init at 24kHz 64kbps");
        let pcm: Vec<i16> = (0..rate as usize)
            .map(|i| {
                let t = i as f32 / rate as f32;
                ((t * 440.0 * std::f32::consts::TAU).sin() * 12_000.0) as i16
            })
            .collect();
        let mut out = enc.encode(&pcm);
        out.extend_from_slice(&enc.flush());
        assert!(out.len() >= 6_000 && out.len() <= 14_000, "unexpected mp3 size: {}", out.len());
        let has_sync = out.windows(2).any(|w| w[0] == 0xFF && (w[1] & 0xE0) == 0xE0);
        assert!(has_sync, "encoded output missing MPEG frame sync header");
    }

    #[test]
    fn chapter_tag_is_well_formed() {
        let t = super::id3_chapters("کتاب", &[(0, "آغاز کتاب".into()), (61_000, "فصل دوم".into())], 125_000);
        assert_eq!(&t[..5], b"ID3\x03\x00");
        let size = t[6..10].iter().fold(0usize, |n, b| n << 7 | *b as usize);
        assert_eq!(size + 10, t.len());
        assert_eq!(t.windows(4).filter(|w| w == b"CHAP").count(), 2);
        // the second chapter runs from 61 s to the end
        let at = t.windows(4).rposition(|w| w == b"CHAP").unwrap() + 10 + 4;
        assert_eq!(&t[at..at + 8], &[0, 0, 0xEE, 0x48, 0, 1, 0xE8, 0x48]);
    }
}

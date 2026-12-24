//! What crosses between a page and the program, on every platform: a text, with bytes after the [`SEPARATOR`] when it
//! carries any (the page side is `apps/dna-calc-preview/web/desktop-bridge.js`), and the names of the files it saves.
use std::path::Path;

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The text of `bytes` in standard base64 with padding.
pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(BASE64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The value of each base64 digit, 255 for a byte that is none.
const DIGITS: [u8; 256] = {
    let mut table = [255u8; 256];
    let mut i = 0;
    while i < 64 {
        table[BASE64[i] as usize] = i as u8;
        i += 1;
    }
    table
};

/// The bytes of base64 `text`, or `None` when it holds a byte that is no digit.
pub fn unbase64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut have) = (0u32, 0);
    for c in text.bytes().take_while(|&c| c != b'=') {
        let v = DIGITS[c as usize];
        if v == 255 {
            return None;
        }
        bits = (bits << 6) | u32::from(v);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
            bits &= (1 << have) - 1;
        }
    }
    Some(out)
}

/// The separator between a message's text and its base64 bytes (see desktop-bridge.js).
pub const SEPARATOR: char = '\u{1}';

/// A message from the page split into its text and its bytes, when it carries any.
pub fn split_message(message: &str) -> (&str, Option<Vec<u8>>) {
    match message.split_once(SEPARATOR) {
        Some((text, encoded)) => (text, unbase64(encoded)),
        None => (message, None),
    }
}

/// The name the page gave a download. WebView2 proposes a path that does not clash with a file in
/// the user's Downloads folder, so "Book1.xlsx" arrives as "Book1 (1).xlsx" when that exists: the
/// number is taken off again when the unnumbered name is a file beside it.
pub fn proposed_name(proposed: &Path) -> Option<std::ffi::OsString> {
    let name = proposed.file_name()?.to_string_lossy().into_owned();
    let (stem, extension) = match name.rfind('.') {
        Some(dot) => (&name[..dot], &name[dot..]),
        None => (name.as_str(), ""),
    };
    // Edge numbers a clash with a timestamp: "Book1 - 2026-11-09T011151.319.xlsx".
    if let Some(at) = stem.rfind(" - ") {
        if is_clash_stamp(&stem[at + 3..]) {
            return Some(format!("{}{extension}", &stem[..at]).into());
        }
    }
    if let Some(open) = stem.rfind(" (") {
        let number = &stem[open + 2..];
        if let Some(digits) = number.strip_suffix(')') {
            let plain = format!("{}{extension}", &stem[..open]);
            if !digits.is_empty()
                && digits.bytes().all(|b| b.is_ascii_digit())
                && proposed.with_file_name(&plain).exists()
            {
                return Some(plain.into());
            }
        }
    }
    Some(name.into())
}

/// Whether `text` is `YYYY-MM-DDThhmmss.mmm`, the stamp Edge appends to a name already taken.
fn is_clash_stamp(text: &str) -> bool {
    let shape = b"dddd-dd-ddTdddddd.ddd";
    text.len() == shape.len()
        && text.bytes().zip(shape).all(|(b, &p)| {
            if p == b'd' {
                b.is_ascii_digit()
            } else {
                b == p
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: a name WebView2 made unique is given back as the page named it.
    #[test]
    fn dc_0f1k_11_2__a_numbered_or_stamped_download_name_is_the_pages_own() {
        let name = |p: &str| {
            proposed_name(Path::new(p))
                .unwrap()
                .to_string_lossy()
                .into_owned()
        };
        assert_eq!(
            name(r"C:\d\Book1 - 2026-11-09T011151.319.xlsx"),
            "Book1.xlsx"
        );
        assert_eq!(name(r"C:\d\Book1.xlsx"), "Book1.xlsx");
        assert_eq!(name(r"C:\d\a - b.xlsx"), "a - b.xlsx");
        assert_eq!(name(r"C:\d\Book (1).xlsx"), "Book (1).xlsx");
    }

    /// Native-only: the carrier's base64 must agree with the page's atob/btoa framing.
    #[test]
    fn bytes_cross_the_bridge_exactly() {
        for length in [0usize, 1, 2, 3, 4, 5, 255, 256, 1000] {
            let bytes: Vec<u8> = (0..length).map(|i| (i * 7 + 3) as u8).collect();
            let text = base64(&bytes);
            assert_eq!(
                unbase64(&text).as_deref(),
                Some(bytes.as_slice()),
                "{length}"
            );
        }
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(unbase64("TWE="), Some(b"Ma".to_vec()));
        assert_eq!(unbase64("T*E="), None);
    }

    /// Native-only: a message splits at the first separator into its text and decoded bytes.
    #[test]
    fn messages_split_into_text_and_bytes() {
        assert_eq!(split_message("hello"), ("hello", None));
        let framed = format!("tiles{SEPARATOR}TWE=");
        assert_eq!(split_message(&framed), ("tiles", Some(b"Ma".to_vec())));
    }
}

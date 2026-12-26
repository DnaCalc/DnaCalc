//! The password a file holds for a protected sheet or for the workbook's structure: a hash, never the password.

/// The most rounds the format allows (MS-OFFCRYPTO 2.3.4.10, `ST_SpinCount`).
pub(crate) const MAX_SPIN: u32 = 10_000_000;

/// The hash attributes of `sheetProtection` (ECMA-376 18.3.1.85) and `workbookProtection` (18.2.29).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordHash {
    /// The algorithm's name (`SHA-512` for the modern hash); empty when absent.
    pub algorithm: String,
    /// The hash, base64.
    pub hash: String,
    /// The salt, base64.
    pub salt: String,
    /// How many times the hash was hashed again.
    pub spin_count: u32,
    /// The legacy 16-bit hash, hexadecimal text.
    pub legacy: String,
}

impl PasswordHash {
    /// The hash that `element` states in its attributes, as `sheetProtection` and `protectedRange` do.
    pub(crate) fn of(element: &crate::xml::XmlElement) -> Self {
        let text = |name: &str| element.attribute(name).unwrap_or_default().to_owned();
        Self {
            algorithm: text("algorithmName"),
            hash: text("hashValue"),
            salt: text("saltValue"),
            spin_count: element.attribute("spinCount").and_then(|v| v.parse().ok()).unwrap_or(0),
            legacy: text("password"),
        }
    }

    /// The same attributes in Excel's order, each after a space; nothing without a password.
    pub(crate) fn attributes(&self) -> String {
        let mut out = String::new();
        let mut attribute = |name: &str, value: &str| {
            let mut quoted = Vec::new();
            crate::save::text::attribute_value(value, &mut quoted);
            out += &format!(" {name}={}", String::from_utf8_lossy(&quoted));
        };
        if !self.legacy.is_empty() {
            attribute("password", &self.legacy);
        }
        if !self.hash.is_empty() {
            attribute("algorithmName", &self.algorithm);
            attribute("hashValue", &self.hash);
            attribute("saltValue", &self.salt);
            attribute("spinCount", &self.spin_count.to_string());
        }
        out
    }

    /// The hash Excel writes for `password`: SHA-512 spun 100,000 times over 16 bytes of `salt`.
    pub fn new(password: &str, salt: [u8; 16]) -> Self {
        let spin_count = 100_000;
        Self {
            algorithm: "SHA-512".to_owned(),
            hash: encode(&sha512(&salt, password, spin_count, false)),
            salt: encode(&salt),
            spin_count,
            legacy: String::new(),
        }
    }

    /// Whether the file holds no password.
    pub fn is_empty(&self) -> bool {
        self.hash.is_empty() && self.legacy.is_empty()
    }

    /// Whether `password` is the one hashed here, or the reason it cannot be told.
    pub fn matches(&self, password: &str) -> Result<bool, &'static str> {
        if self.is_empty() {
            return Ok(password.is_empty());
        }
        if self.hash.is_empty() {
            return self.matches_legacy(password).ok_or("a legacy password hash that is not four digits, or a password outside ASCII");
        }
        if self.algorithm != "SHA-512" {
            return Err("a password hash other than SHA-512");
        }
        if self.spin_count > MAX_SPIN {
            return Err("a password hashed more often than the file format allows");
        }
        let salt = decode(&self.salt).ok_or("a password salt that is not base64")?;
        Ok(encode(&sha512(&salt, password, self.spin_count, false)) == self.hash)
    }

    /// Compare a password to the legacy verifier (MS-XLS 2.2.9). `None` for a malformed verifier or a password outside
    /// the supported ASCII input.
    fn matches_legacy(&self, password: &str) -> Option<bool> {
        let verifier = self.legacy.as_bytes();
        if verifier.len() != 4
            || !verifier.iter().all(u8::is_ascii_hexdigit)
            || !password.is_ascii()
            || u8::try_from(password.len()).is_err()
        {
            return None;
        }
        let expected = u16::from_str_radix(&self.legacy, 16).ok()?;
        Some(crate::xls::password_verifier(password.as_bytes()) == expected)
    }
}

/// The protection of a workbook's structure and windows, as `workbookProtection` holds it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BookProtection {
    /// `lockStructure`: sheets cannot be added, removed, moved, renamed, hidden or shown.
    pub structure: bool,
    /// `lockWindows`, which Excel has not enforced since 2013.
    pub windows: bool,
    /// The password that removes the protection.
    pub password: PasswordHash,
}

/// The hash of ECMA-376 (agile): SHA-512 of the salt and the UTF-16LE password, then `spin_count` rounds of SHA-512 over
/// the previous hash and the round number (little-endian u32). Verified against Excel's own `sheetProtection` (ww22
/// protect/packages.json, password "abc"). `number_first` hashes the round number before the previous hash, as the
/// encryption of a whole file does (MS-OFFCRYPTO 2.3.4.11).
pub(crate) fn sha512(salt: &[u8], password: &str, spin_count: u32, number_first: bool) -> Vec<u8> {
    use sha2::{Digest, Sha512, compress512, digest::generic_array::GenericArray};
    let mut hasher = Sha512::new();
    hasher.update(salt);
    for unit in password.encode_utf16() {
        hasher.update(unit.to_le_bytes());
    }
    let mut hash: [u8; 64] = hasher.finalize().into();
    // Each round hashes 68 bytes, which with their padding are one block. The compression function alone keeps the
    // loop inside the optimised crate also in a test build.
    const START: [u64; 8] = [
        0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1, 0x510e527fade682d1,
        0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
    ];
    let mut block = GenericArray::from([0u8; 128]);
    block[68] = 0x80;
    block[126..].copy_from_slice(&(68u16 * 8).to_be_bytes());
    for round in 0..spin_count {
        let (number, before) = if number_first { (0, 4) } else { (64, 0) };
        block[before..before + 64].copy_from_slice(&hash);
        block[number..number + 4].copy_from_slice(&round.to_le_bytes());
        let mut state = START;
        compress512(&mut state, std::slice::from_ref(&block));
        for (bytes, word) in hash.chunks_exact_mut(8).zip(state) {
            bytes.copy_from_slice(&word.to_be_bytes());
        }
    }
    hash.to_vec()
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            out.push(if i <= chunk.len() { BASE64[((n >> (18 - 6 * i)) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

pub(crate) fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut n, mut bits) = (0u32, 0);
    for c in text.trim_end_matches('=').bytes() {
        n = (n << 6) | BASE64.iter().position(|&b| b == c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
            n &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{MAX_SPIN, PasswordHash};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_hash_of_any_text_stays_inside_its_attributes_and_too_many_rounds_are_refused() {
        let mut hash = PasswordHash::new("abc", [7; 16]);
        assert_eq!(hash.matches("abc"), Ok(true));
        hash.spin_count = MAX_SPIN + 1;
        assert!(hash.matches("abc").is_err());
        hash.legacy = "0000\" sheet=\"0".to_owned();
        hash.algorithm = "SHA-512\"><x/>".to_owned();
        let xml = format!("<sheetProtection{}/>", hash.attributes());
        let part = crate::xml::XmlPart::from_bytes("p", xml.into_bytes());
        let mut reader = part.reader();
        let Ok(Some(crate::xml::XmlEvent::Start(element))) = reader.next_event() else { panic!("an element") };
        assert_eq!(PasswordHash::of(&element), hash);
    }
}

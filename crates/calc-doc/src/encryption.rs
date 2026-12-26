//! Workbooks saved with a password to open: a compound file whose `EncryptedPackage` stream is the
//! encrypted `.xlsx` package and whose `EncryptionInfo` stream says how (MS-OFFCRYPTO 2.3.4).
//!
//! - Agile encryption (Excel 2010 and later): an XML description; AES in CBC mode over 4096-byte segments.
//! - Standard encryption (Excel 2007): binary records; AES in ECB mode, the key made with SHA-1.
//!
//! A save of such a workbook is encrypted again with the same password, always as agile
//! AES-256 with SHA-512, which is what Excel writes. The new key and salts must differ from save to save and be
//! known to nobody without the password. This crate has no source of random numbers, so they are HMAC-SHA-512
//! values, keyed by the opened file's own secret key, over the hash of the package that is saved.

use crate::password::{decode, encode, sha512 as spun_sha512};
use crate::policy::PackageLimits;
use crate::xls::{CompoundFile, Node, write_compound};
use crate::OpenPolicy;
use crate::password::MAX_SPIN;
use crate::xml::{XmlEvent, XmlPart};
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit, generic_array::GenericArray};
use sha2::{Digest, Sha256, Sha384, Sha512};

/// The password of a file that Excel saved as "read-only recommended" or with protected structure.
const DEFAULT_PASSWORD: &str = "VelvetSweatshop";
const INFO: &str = "EncryptionInfo";
const PACKAGE: &str = "EncryptedPackage";
const SEGMENT: usize = 4096;

const VERIFIER_INPUT: [u8; 8] = [0xfe, 0xa7, 0xd2, 0x76, 0x3b, 0x4b, 0x9e, 0x79];
const VERIFIER_VALUE: [u8; 8] = [0xd7, 0xaa, 0x0f, 0x6d, 0x30, 0x61, 0x34, 0x4e];
const KEY_VALUE: [u8; 8] = [0x14, 0x6e, 0x0b, 0xe7, 0xab, 0xac, 0xd0, 0xd6];
const HMAC_KEY: [u8; 8] = [0x5f, 0xb2, 0xad, 0x01, 0x0c, 0xb9, 0xe1, 0xf6];
const HMAC_VALUE: [u8; 8] = [0xa0, 0x67, 0x7f, 0x02, 0xb2, 0x2c, 0x84, 0x33];

/// What a save needs to encrypt the workbook again.
#[derive(Clone)]
pub(crate) struct Encryption {
    password: String,
    /// The key the opened package was encrypted with.
    secret: Vec<u8>,
}

impl Encryption {
    /// Whether the password is the one every Excel tries by itself.
    pub(crate) fn is_default(&self) -> bool {
        self.password == DEFAULT_PASSWORD
    }

    /// For a workbook that gets its first password. The keys of a save come from the password and the workbook's own
    /// bytes, so they are known to nobody without both.
    pub(crate) fn with_password(password: &str) -> Self {
        let secret = Hash::Sha512.of(&[b"workbook", password.as_bytes()]);
        Self { password: password.to_owned(), secret }
    }
}

/// The password and the key stay out of any debug output.
impl std::fmt::Debug for Encryption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Encryption")
    }
}

/// Why an encrypted package was not opened.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DecryptError {
    WrongPassword,
    TooLarge { length: u64, limit: u64 },
    Unsupported(String),
}

fn unsupported<T>(what: impl Into<String>) -> Result<T, DecryptError> {
    Err(DecryptError::Unsupported(what.into()))
}

fn malformed() -> DecryptError {
    DecryptError::Unsupported("an encryption description that is cut short or malformed".into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hash {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

impl Hash {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "SHA1" | "SHA-1" => Self::Sha1,
            "SHA256" | "SHA-256" => Self::Sha256,
            "SHA384" | "SHA-384" => Self::Sha384,
            "SHA512" | "SHA-512" => Self::Sha512,
            _ => return None,
        })
    }

    fn of(self, pieces: &[&[u8]]) -> Vec<u8> {
        fn all<D: Digest>(pieces: &[&[u8]]) -> Vec<u8> {
            let mut hasher = D::new();
            pieces.iter().for_each(|piece| hasher.update(piece));
            hasher.finalize().to_vec()
        }
        match self {
            Self::Sha1 => crate::xls::sha1(&pieces.concat()).to_vec(),
            Self::Sha256 => all::<Sha256>(pieces),
            Self::Sha384 => all::<Sha384>(pieces),
            Self::Sha512 => all::<Sha512>(pieces),
        }
    }

    /// The hash of the salt and the password, hashed `spin` times more with the round's number in front.
    fn spun(self, salt: &[u8], password: &str, spin: u32) -> Vec<u8> {
        if self == Self::Sha512 {
            return spun_sha512(salt, password, spin, true);
        }
        let password: Vec<u8> = password.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut hash = self.of(&[salt, &password]);
        for round in 0..spin {
            hash = self.of(&[&round.to_le_bytes(), &hash]);
        }
        hash
    }
}

/// `bytes` cut to `length`, or filled up to it with 0x36.
fn fit(mut bytes: Vec<u8>, length: usize) -> Vec<u8> {
    bytes.resize(length, 0x36);
    bytes
}

enum Aes {
    Of128(aes::Aes128),
    Of192(aes::Aes192),
    Of256(aes::Aes256),
}

impl Aes {
    fn new(key: &[u8]) -> Option<Self> {
        Some(match key.len() {
            16 => Self::Of128(aes::Aes128::new(GenericArray::from_slice(key))),
            24 => Self::Of192(aes::Aes192::new(GenericArray::from_slice(key))),
            32 => Self::Of256(aes::Aes256::new(GenericArray::from_slice(key))),
            _ => return None,
        })
    }

    fn decrypt_block(&self, block: &mut [u8]) {
        let block = GenericArray::from_mut_slice(block);
        match self {
            Self::Of128(aes) => aes.decrypt_block(block),
            Self::Of192(aes) => aes.decrypt_block(block),
            Self::Of256(aes) => aes.decrypt_block(block),
        }
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        let block = GenericArray::from_mut_slice(block);
        match self {
            Self::Of128(aes) => aes.encrypt_block(block),
            Self::Of192(aes) => aes.encrypt_block(block),
            Self::Of256(aes) => aes.encrypt_block(block),
        }
    }

    /// Whole blocks in CBC mode, in place. `iv` is one block.
    fn cbc_decrypt(&self, iv: &[u8], data: &mut [u8]) {
        let mut before: [u8; 16] = iv.try_into().expect("a block");
        for block in data.chunks_exact_mut(16) {
            let sealed: [u8; 16] = (&*block).try_into().expect("a block");
            self.decrypt_block(block);
            block.iter_mut().zip(before).for_each(|(byte, other)| *byte ^= other);
            before = sealed;
        }
    }

    fn cbc_encrypt(&self, iv: &[u8], data: &mut [u8]) {
        let mut before: [u8; 16] = iv.try_into().expect("a block");
        for block in data.chunks_exact_mut(16) {
            block.iter_mut().zip(before).for_each(|(byte, other)| *byte ^= other);
            self.encrypt_block(block);
            before = (&*block).try_into().expect("a block");
        }
    }
}

/// The package inside the encrypted workbook `compound`, and what a save needs to encrypt it again. `None` when
/// the compound file holds no encrypted package.
pub(crate) fn decrypt(
    bytes: &[u8],
    password: Option<&str>,
    policy: &OpenPolicy,
) -> Result<Option<(Vec<u8>, Encryption)>, DecryptError> {
    let limits = &policy.package;
    let Ok(compound) = CompoundFile::open(bytes) else {
        return Ok(None);
    };
    if compound.find(INFO).is_none() || compound.find(PACKAGE).is_none() {
        return Ok(None);
    }
    let read = |name: &str| {
        compound
            .read(name)
            .map_err(|e| DecryptError::Unsupported(e.0))?
            .ok_or_else(malformed)
    };
    let (info, sealed) = (read(INFO)?, read(PACKAGE)?);
    let password = password.unwrap_or(DEFAULT_PASSWORD);
    let version = (u16_at(&info, 0)?, u16_at(&info, 2)?);
    let (plain, secret) = match version {
        (4, 4) => agile(info.get(8..).ok_or_else(malformed)?, &sealed, password, policy)?,
        (2..=4, 2) => standard(&info, &sealed, password, limits)?,
        (major, minor) => return unsupported(format!("encryption version {major}.{minor}")),
    };
    Ok(Some((plain, Encryption { password: password.to_owned(), secret })))
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16, DecryptError> {
    bytes
        .get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(malformed)
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, DecryptError> {
    bytes
        .get(at..at.saturating_add(4))
        .map(|b| u32::from_le_bytes(b.try_into().expect("four bytes")))
        .ok_or_else(malformed)
}

/// The encrypted package's stated length and its encrypted blocks.
fn payload<'a>(sealed: &'a [u8], limits: &PackageLimits) -> Result<(usize, &'a [u8]), DecryptError> {
    let length = u64::from(u32_at(sealed, 0)?) | (u64::from(u32_at(sealed, 4)?) << 32);
    if length > limits.max_package_bytes {
        return Err(DecryptError::TooLarge { length, limit: limits.max_package_bytes });
    }
    let blocks = &sealed[8..];
    let blocks = &blocks[..blocks.len() / 16 * 16];
    if length > blocks.len() as u64 {
        return unsupported("an encrypted package shorter than it says");
    }
    Ok((length as usize, blocks))
}

/// `EncryptionInfo` 2.3.4.5 (binary) and its password check, 2.3.4.7 to 2.3.4.9.
fn standard(
    info: &[u8],
    sealed: &[u8],
    password: &str,
    limits: &PackageLimits,
) -> Result<(Vec<u8>, Vec<u8>), DecryptError> {
    let header = 12;
    let header_size = u32_at(info, 8)? as usize;
    let (algorithm, hash, key_bits) = (u32_at(info, header + 8)?, u32_at(info, header + 12)?, u32_at(info, header + 16)?);
    // 0x660E, 0x660F and 0x6610 are AES-128, AES-192 and AES-256; 0 leaves the choice to the flags.
    if !matches!(algorithm, 0 | 0x660E..=0x6610) || !matches!(hash, 0 | 0x8004) {
        return unsupported(format!("standard encryption with algorithm {algorithm:#06x} and hash {hash:#06x}"));
    }
    let verifier = header.checked_add(header_size).ok_or_else(malformed)?;
    if u32_at(info, verifier)? != 16 {
        return Err(malformed());
    }
    let salt = info.get(verifier + 4..verifier + 20).ok_or_else(malformed)?;
    let mut check = info.get(verifier + 20..verifier + 36).ok_or_else(malformed)?.to_vec();
    let mut check_hash = info.get(verifier + 40..verifier + 72).ok_or_else(malformed)?.to_vec();
    let spun = Hash::Sha1.spun(salt, password, 50_000);
    let last = Hash::Sha1.of(&[&spun, &0u32.to_le_bytes()]);
    let half = |fill: u8| {
        let mut block = [fill; 64];
        block.iter_mut().zip(&last).for_each(|(byte, other)| *byte ^= other);
        Hash::Sha1.of(&[&block])
    };
    let mut key = half(0x36);
    key.extend(half(0x5c));
    if !matches!(key_bits, 128 | 192 | 256) {
        return unsupported(format!("standard encryption with a key of {key_bits} bits"));
    }
    key.truncate(key_bits as usize / 8);
    let aes = Aes::new(&key).expect("an AES key length");
    aes.decrypt_block(&mut check);
    check_hash.chunks_exact_mut(16).for_each(|block| aes.decrypt_block(block));
    if Hash::Sha1.of(&[&check])[..] != check_hash[..20] {
        return Err(DecryptError::WrongPassword);
    }
    let (length, blocks) = payload(sealed, limits)?;
    let mut plain = blocks.to_vec();
    plain.chunks_exact_mut(16).for_each(|block| aes.decrypt_block(block));
    plain.truncate(length);
    Ok((plain, key))
}

/// What `keyData` and `encryptedKey` state alike.
struct Cipher {
    hash: Hash,
    salt: Vec<u8>,
    key_length: usize,
}

impl Cipher {
    fn of(element: &crate::xml::XmlElement) -> Result<Self, DecryptError> {
        let text = |name: &str| element.attribute(name).ok_or_else(malformed);
        let number = |name: &str| text(name)?.parse::<usize>().map_err(|_| malformed());
        let (cipher, chaining) = (text("cipherAlgorithm")?, text("cipherChaining")?);
        if cipher != "AES" || chaining != "ChainingModeCBC" || number("blockSize")? != 16 {
            return unsupported(format!("agile encryption with {cipher} and {chaining}"));
        }
        let bits = number("keyBits")?;
        if !matches!(bits, 128 | 192 | 256) {
            return unsupported(format!("agile encryption with a key of {bits} bits"));
        }
        let name = text("hashAlgorithm")?;
        let Some(hash) = Hash::named(name) else {
            return unsupported(format!("agile encryption with the hash {name}"));
        };
        Ok(Self { hash, salt: decode(text("saltValue")?).ok_or_else(malformed)?, key_length: bits / 8 })
    }

    fn iv(&self, block_key: &[u8]) -> Vec<u8> {
        fit(self.hash.of(&[&self.salt, block_key]), 16)
    }
}

/// Agile encryption, 2.3.4.10 to 2.3.4.15. The integrity value (`dataIntegrity`) isn't checked: a damaged package
/// doesn't pass its own checksums.
fn agile(
    xml: &[u8],
    sealed: &[u8],
    password: &str,
    policy: &OpenPolicy,
) -> Result<(Vec<u8>, Vec<u8>), DecryptError> {
    let part = XmlPart::new(INFO.into(), xml.to_vec(), policy.xml);
    let mut reader = part.reader();
    let (mut data, mut key) = (None, None);
    while let Some(event) = reader.next_event().map_err(|_| malformed())? {
        let XmlEvent::Start(element) = event else { continue };
        match element.name.local.as_str() {
            "keyData" if data.is_none() => data = Some(Cipher::of(&element)?),
            // A certificate's `encryptedKey` has no spinCount.
            "encryptedKey" if key.is_none() && element.attribute("spinCount").is_some() => {
                let value = |name: &str| {
                    let value = element.attribute(name).and_then(decode).ok_or_else(malformed)?;
                    if value.is_empty() || value.len() % 16 != 0 { Err(malformed()) } else { Ok(value) }
                };
                let spin: u32 = element.attribute("spinCount").and_then(|v| v.parse().ok()).ok_or_else(malformed)?;
                if spin > MAX_SPIN {
                    return Err(malformed());
                }
                key = Some((
                    Cipher::of(&element)?,
                    spin,
                    value("encryptedVerifierHashInput")?,
                    value("encryptedVerifierHashValue")?,
                    value("encryptedKeyValue")?,
                ));
            }
            _ => {}
        }
    }
    let data = data.ok_or_else(malformed)?;
    let Some((lock, spin, mut input, mut value, mut secret)) = key else {
        return unsupported("encryption without a password");
    };
    let spun = lock.hash.spun(&lock.salt, password, spin);
    let iv = fit(lock.salt.clone(), 16);
    let open = |block_key: &[u8], bytes: &mut [u8]| {
        let key = fit(lock.hash.of(&[&spun, block_key]), lock.key_length);
        Aes::new(&key).expect("an AES key length").cbc_decrypt(&iv, bytes);
    };
    open(&VERIFIER_INPUT, &mut input);
    open(&VERIFIER_VALUE, &mut value);
    let expected = lock.hash.of(&[&input]);
    if value.len() < expected.len() || value[..expected.len()] != expected[..] {
        return Err(DecryptError::WrongPassword);
    }
    open(&KEY_VALUE, &mut secret);
    if secret.len() < data.key_length {
        return Err(malformed());
    }
    secret.truncate(data.key_length);
    let aes = Aes::new(&secret).expect("an AES key length");
    let (length, blocks) = payload(sealed, &policy.package)?;
    let mut plain = blocks.to_vec();
    for (index, segment) in plain.chunks_mut(SEGMENT).enumerate() {
        aes.cbc_decrypt(&data.iv(&(index as u32).to_le_bytes()), segment);
    }
    plain.truncate(length);
    Ok((plain, secret))
}

fn hmac_sha512(key: &[u8], pieces: &[&[u8]]) -> Vec<u8> {
    let mut block = if key.len() > 128 { Hash::Sha512.of(&[key]) } else { key.to_vec() };
    block.resize(128, 0);
    let pad = |with: u8| block.iter().map(|byte| byte ^ with).collect::<Vec<u8>>();
    let inner = pad(0x36);
    let all: Vec<&[u8]> = std::iter::once(&inner[..]).chain(pieces.iter().copied()).collect();
    Hash::Sha512.of(&[&pad(0x5c), &Hash::Sha512.of(&all)])
}

impl Encryption {
    /// The compound file Excel opens with the password: `package` encrypted, and the streams that say how.
    pub(crate) fn encrypt(&self, package: &[u8]) -> Option<Vec<u8>> {
        const SPIN: u32 = 100_000;
        let digest = Hash::Sha512.of(&[package]);
        let fresh = |label: &str, length: usize| {
            let mut value = hmac_sha512(&self.secret, &[label.as_bytes(), &digest]);
            value.truncate(length);
            value
        };
        let data = Cipher { hash: Hash::Sha512, salt: fresh("data salt", 16), key_length: 32 };
        let (secret, lock_salt) = (fresh("package key", 32), fresh("password salt", 16));
        let aes = Aes::new(&secret).expect("an AES key length");

        let mut sealed = (package.len() as u64).to_le_bytes().to_vec();
        sealed.reserve(package.len() + 16);
        sealed.extend_from_slice(package);
        sealed.resize(8 + package.len().div_ceil(16) * 16, 0);
        for (index, segment) in sealed[8..].chunks_mut(SEGMENT).enumerate() {
            aes.cbc_encrypt(&data.iv(&(index as u32).to_le_bytes()), segment);
        }

        let mut integrity_key = fresh("integrity key", 64);
        let mut integrity = hmac_sha512(&integrity_key, &[&sealed]);
        aes.cbc_encrypt(&data.iv(&HMAC_KEY), &mut integrity_key);
        aes.cbc_encrypt(&data.iv(&HMAC_VALUE), &mut integrity);

        let spun = Hash::Sha512.spun(&lock_salt, &self.password, SPIN);
        let lock = |block_key: &[u8], mut bytes: Vec<u8>| {
            let key = fit(Hash::Sha512.of(&[&spun, block_key]), 32);
            Aes::new(&key).expect("an AES key length").cbc_encrypt(&lock_salt, &mut bytes);
            encode(&bytes)
        };
        let input = fresh("verifier", 16);
        let value = Hash::Sha512.of(&[&input]);
        let cipher = r#"saltSize="16" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512""#;
        let xml = format!(
            concat!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n",
                r#"<encryption xmlns="http://schemas.microsoft.com/office/2006/encryption" "#,
                r#"xmlns:p="http://schemas.microsoft.com/office/2006/keyEncryptor/password" "#,
                r#"xmlns:c="http://schemas.microsoft.com/office/2006/keyEncryptor/certificate">"#,
                r#"<keyData {cipher} saltValue="{salt}"/>"#,
                r#"<dataIntegrity encryptedHmacKey="{integrity_key}" encryptedHmacValue="{integrity}"/>"#,
                r#"<keyEncryptors><keyEncryptor uri="http://schemas.microsoft.com/office/2006/keyEncryptor/password">"#,
                r#"<p:encryptedKey spinCount="{spin}" {cipher} saltValue="{lock_salt}" "#,
                r#"encryptedVerifierHashInput="{input}" encryptedVerifierHashValue="{value}" encryptedKeyValue="{key}"/>"#,
                "</keyEncryptor></keyEncryptors></encryption>",
            ),
            cipher = cipher,
            salt = encode(&data.salt),
            integrity_key = encode(&integrity_key),
            integrity = encode(&integrity),
            spin = SPIN,
            lock_salt = encode(&lock_salt),
            input = lock(&VERIFIER_INPUT, input.clone()),
            value = lock(&VERIFIER_VALUE, value),
            key = lock(&KEY_VALUE, secret),
        );
        let mut info = vec![4, 0, 4, 0, 0x40, 0, 0, 0];
        info.extend_from_slice(xml.as_bytes());
        write_compound(vec![
            ("\u{6}DataSpaces".into(), data_spaces()),
            (INFO.into(), Node::Stream(info)),
            (PACKAGE.into(), Node::Stream(sealed)),
        ])
    }
}

/// The `\x06DataSpaces` storage (2.1 and 2.3.4.1 to 2.3.4.3), the same in every encrypted workbook.
fn data_spaces() -> Node {
    let number = |out: &mut Vec<u8>, value: u32| out.extend(value.to_le_bytes());
    // The byte length, the UTF-16 text, and zeros up to a multiple of four.
    let text = |out: &mut Vec<u8>, value: &str| {
        let units: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
        out.extend((units.len() as u32).to_le_bytes());
        out.extend(&units);
        out.resize(out.len().next_multiple_of(4), 0);
    };
    let versions = |out: &mut Vec<u8>| (0..3).for_each(|_| out.extend(1u32.to_le_bytes()));

    let mut version = Vec::new();
    text(&mut version, "Microsoft.Container.DataSpaces");
    versions(&mut version);

    let mut map = Vec::new();
    [8, 1, 0x68, 1, 0].iter().for_each(|value| number(&mut map, *value));
    text(&mut map, PACKAGE);
    text(&mut map, "StrongEncryptionDataSpace");

    let mut space = Vec::new();
    [8, 1].iter().for_each(|value| number(&mut space, *value));
    text(&mut space, "StrongEncryptionTransform");

    let mut primary = Vec::new();
    [0x58, 1].iter().for_each(|value| number(&mut primary, *value));
    text(&mut primary, "{FF9A3F03-56EF-4613-BDD5-5A41C1D07246}");
    text(&mut primary, "Microsoft.Container.EncryptionTransform");
    versions(&mut primary);
    [0, 0, 0, 4].iter().for_each(|value| number(&mut primary, *value));

    Node::Storage(vec![
        ("Version".into(), Node::Stream(version)),
        ("DataSpaceMap".into(), Node::Stream(map)),
        (
            "DataSpaceInfo".into(),
            Node::Storage(vec![("StrongEncryptionDataSpace".into(), Node::Stream(space))]),
        ),
        (
            "TransformInfo".into(),
            Node::Storage(vec![(
                "StrongEncryptionTransform".into(),
                Node::Storage(vec![("\u{6}Primary".into(), Node::Stream(primary))]),
            )]),
        ),
    ])
}

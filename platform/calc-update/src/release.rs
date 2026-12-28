//! The list of a release: its number, what is new in it, and each of its files with its size and SHA-256. The list and its
//! signature are the only things that make a download trusted; a file that differs from the list is never used.
//!
//! The signature is minisign's (Ed25519, <https://jedisct1.github.io/minisign/>) in a file of its own. The program carries
//! the public keys: the one in use, and a spare whose secret half is kept apart, for the day that the first is lost.
use minisign_verify::{PublicKey, Signature};
use serde_json::Value;

pub const FORMAT: &str = "dna.update/1";
/// The most bytes of a list, of a file as it is sent, and of a file on disk.
pub const MOST_LIST: u64 = 1 << 20;
pub const MOST_SENT: u64 = 256 << 20;
const MOST_FILE: u64 = 2 << 30;
/// The most files that a DNA Calc of before 28 December 2026 takes. A release with more names the others under `more`, which
/// such a program passes over: it becomes the new DNA Calc without them, and fetches them itself (`Place::wants`).
pub const FIRST_FILES: usize = 100;
const MOST_FILES: usize = 4000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// The number of commits before it. A program takes only a higher one than its own.
    pub build: u64,
    /// What is new, a sentence each.
    pub notes: Vec<String>,
    pub files: Vec<NewFile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewFile {
    pub name: String,
    pub size: u64,
    pub sha256: String,
    /// The whole file, packed.
    pub whole: Sent,
    /// What makes it of an older file, by that file's SHA-256.
    pub patches: Vec<(String, Sent)>,
}

/// A file as the site has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
    pub file: String,
    pub size: u64,
    pub sha256: String,
}

/// Why a list that none of the keys has signed is not taken.
pub const UNSIGNED: &str = "the list of the update is not signed by DNA Calc's maker";

/// Reads a list that one of `keys` has signed for `product`.
pub fn read_signed(list: &[u8], signature: &[u8], keys: &[&str], product: &str) -> Result<Release, String> {
    let signature = std::str::from_utf8(signature).ok().and_then(|text| Signature::decode(text).ok());
    let signature = signature.ok_or("the signature cannot be read")?;
    let signed = keys.iter().filter_map(|key| PublicKey::from_base64(key).ok()).any(|key| key.verify(list, &signature, false).is_ok());
    if !signed {
        return Err(UNSIGNED.into());
    }
    read(list, product)
}

/// Reads a list whose signature was checked when it was stored.
pub(crate) fn read(list: &[u8], product: &str) -> Result<Release, String> {
    let list: Value = serde_json::from_slice(list).map_err(|why| format!("the list of the update cannot be read: {why}"))?;
    if text(&list, "format")? != FORMAT {
        return Err("the list of the update is of a newer kind".into());
    }
    // The signature says who made the list. That it is for this program the list says itself.
    if text(&list, "product")? != product {
        return Err("the update is for another program".into());
    }
    let more = if list["more"].is_null() { &[] } else { items(&list, "more", MOST_FILES)? };
    let files = items(&list, "files", MOST_FILES)?.iter().chain(more).map(new_file).collect::<Result<Vec<_>, String>>()?;
    let mut names: Vec<_> = files.iter().map(|file| file.name.to_ascii_lowercase()).collect();
    names.sort();
    names.dedup();
    if files.is_empty() || names.len() != files.len() {
        return Err("the list of the update names no file, or one twice".into());
    }
    let notes = list["notes"].as_array().into_iter().flatten().filter_map(Value::as_str);
    Ok(Release {
        version: text(&list, "version")?.chars().filter(|c| c.is_ascii_alphanumeric() || ".-+".contains(*c)).take(40).collect(),
        build: list["build"].as_u64().ok_or("the list of the update has no build number")?,
        notes: notes.take(12).map(|note| note.chars().filter(|c| !c.is_control()).take(400).collect()).collect(),
        files,
    })
}

fn new_file(file: &Value) -> Result<NewFile, String> {
    let patches = items(file, "patches", 100)?;
    Ok(NewFile {
        name: inner_name(text(file, "name")?)?,
        size: size(file, MOST_FILE)?,
        sha256: digest(file, "sha256")?,
        whole: sent(&file["whole"])?,
        patches: patches.iter().map(|patch| Ok((digest(patch, "from")?, sent(patch)?))).collect::<Result<_, String>>()?,
    })
}

fn sent(file: &Value) -> Result<Sent, String> {
    Ok(Sent { file: plain_name(text(file, "file")?)?, size: size(file, MOST_SENT)?, sha256: digest(file, "sha256")? })
}

fn text<'a>(value: &'a Value, name: &str) -> Result<&'a str, String> {
    value[name].as_str().ok_or_else(|| format!("the list of the update has no {name:?}"))
}

fn items<'a>(value: &'a Value, name: &str, most: usize) -> Result<&'a [Value], String> {
    let items = value[name].as_array().ok_or_else(|| format!("the list of the update has no {name:?}"))?;
    if items.len() > most { Err(format!("the list of the update has too many {name:?}")) } else { Ok(items) }
}

fn size(value: &Value, most: u64) -> Result<u64, String> {
    value["size"].as_u64().filter(|size| *size <= most).ok_or_else(|| "a file of the update has no size, or is too large".into())
}

fn digest(value: &Value, name: &str) -> Result<String, String> {
    let digest = text(value, name)?;
    let whole = digest.len() == 64 && digest.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    if whole { Ok(digest.to_owned()) } else { Err("a file of the update has no SHA-256".into()) }
}

/// A file of the program's folder or of one inside it, with `/` between them. It cannot lead anywhere else.
fn inner_name(name: &str) -> Result<String, String> {
    if name.split('/').count() > 8 {
        return Err(format!("the update names a file that cannot be one of the program: {name:?}"));
    }
    name.split('/').map(plain_name).collect::<Result<Vec<_>, _>>().map(|parts| parts.join("/"))
}

/// Whether an update can carry a file of this name.
pub fn can_be_a_file(name: &str) -> bool {
    inner_name(name).is_ok()
}

/// The name of one file: no path, and nothing that Windows takes for a device or another name.
fn plain_name(name: &str) -> Result<String, String> {
    let stem = name.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT"));
    let plain = !name.is_empty()
        && name.len() <= 120
        && !name.starts_with(['.', '-'])
        && !name.ends_with('.')
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte));
    if plain && !device { Ok(name.to_owned()) } else { Err(format!("the update names a file that cannot be one of the program: {name:?}")) }
}

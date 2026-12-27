//! The ZIP container under an OPC package: the end record, the central directory, each entry's
//! local header and payload.
//!
//! Every limit that the central directory alone can check is checked before any local header or
//! payload is read. Each entry's stored bytes (local header, payload and data descriptor) are then
//! located, checked against its central record and against every other entry's (no two overlap),
//! and their CRC-32 is recorded, so a save can copy them unchanged and check that what it copied
//! has the CRC-32 it had when it was opened. The bytes before the central directory that no entry
//! stores are counted, since a save does not write them.
//!
//! Real programs also write archives that say the same in another way: ZIP64 records and data
//! descriptors for sizes that fit in 32 bits, names with `\\` between their folders, and local
//! headers whose flags differ from the central record's in the UTF-8, compression level or data
//! descriptor bits. They are read under the same limits and marked [`Archive::irregular`], and the
//! package layer then rebuilds the archive in the usual form.
//!
//! A payload is read into memory only when its entry's content is read, and only when its
//! compressed size is within what its declared size allows ([`deflate_bound`] for a deflated
//! entry; a stored entry's compressed size equals its declared size, checked at open), so reading
//! an entry never allocates far past what its central record declares.

pub(crate) mod crc32;
mod name;

use crate::error::{OpenError, PartReadError};
use crate::policy::PackageLimits;
use crate::source::{PackageRead, SourceError};
use crc32::Crc32;
use miniz_oxide::inflate::TINFLStatus;
use miniz_oxide::inflate::core::{DecompressorOxide, decompress, inflate_flags};
use std::collections::BTreeSet;

const END_SIGNATURE: u32 = 0x0605_4b50;
const ZIP64_LOCATOR_SIGNATURE: u32 = 0x0706_4b50;
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
const LOCAL_SIGNATURE: u32 = 0x0403_4b50;
const DESCRIPTOR_SIGNATURE: u32 = 0x0807_4b50;
const END_LEN: usize = 22;
const ZIP64_LOCATOR_LEN: u64 = 20;
const ZIP64_END_SIGNATURE: u32 = 0x0606_4b50;
const ZIP64_END_LEN: usize = 56;
const ZIP64_EXTRA: u16 = 1;
const CENTRAL_LEN: usize = 46;
const LOCAL_LEN: usize = 30;
const MAX_COMMENT: usize = 0xFFFF;
const FLAG_ENCRYPTED: u16 = 1;
/// The two bits that tell how hard the compressor tried.
const FLAG_LEVEL: u16 = 0b110;
const FLAG_DESCRIPTOR: u16 = 1 << 3;
const FLAG_STRONG_ENCRYPTION: u16 = 1 << 6;
const FLAG_UTF8: u16 = 1 << 11;
const FLAG_MASKED_HEADER: u16 = 1 << 13;
/// The offset of the local header offset within a central record.
pub(crate) const CENTRAL_LOCAL_OFFSET_AT: usize = 42;
/// The unit in which stored bytes are read, hashed and copied.
pub(crate) const CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    Stored,
    Deflated,
}

/// One entry of the archive, as its central record declares it and its local header confirms.
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) method: Method,
    pub(crate) crc32: u32,
    pub(crate) compressed_size: u32,
    pub(crate) uncompressed_size: u32,
    pub(crate) local_offset: u32,
    pub(crate) payload_offset: u64,
    /// The end of the entry's stored bytes: its payload, and its data descriptor when it has one.
    pub(crate) span_end: u64,
    /// The CRC-32 of the stored bytes from `local_offset` to `span_end`, as opened.
    pub(crate) span_crc: u32,
    /// The central record's bytes, as opened.
    pub(crate) central_record: Vec<u8>,
}

impl Entry {
    pub(crate) fn is_directory(&self) -> bool {
        self.name.ends_with('/')
    }

    pub(crate) fn span_len(&self) -> u64 {
        self.span_end - u64::from(self.local_offset)
    }
}

/// The archive's entries in central directory order, and its comment.
pub(crate) struct Archive {
    pub(crate) entries: Vec<Entry>,
    pub(crate) comment: Vec<u8>,
    /// The bytes before the central directory that lie in no entry's stored bytes: before the
    /// first entry, between two entries or after the last one.
    pub(crate) unreferenced_bytes: u64,
    /// The archive holds a record a save cannot copy as it is (ZIP64, a name with `\\`, a local
    /// header whose flags differ from the central record's).
    pub(crate) irregular: bool,
}

fn le16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn le32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn le64(bytes: &[u8], at: usize) -> u64 {
    u64::from(le32(bytes, at)) | u64::from(le32(bytes, at + 4)) << 32
}

fn read(source: &dyn PackageRead, offset: u64, len: usize) -> Result<Vec<u8>, SourceError> {
    let mut bytes = vec![0; len];
    source.read_at(offset, &mut bytes)?;
    Ok(bytes)
}

fn malformed(offset: u64, detail: &'static str) -> OpenError {
    OpenError::MalformedArchive { offset, detail }
}

fn decode_name(raw: &[u8], flags: u16) -> Option<String> {
    if flags & FLAG_UTF8 != 0 {
        String::from_utf8(raw.to_vec()).ok()
    } else if raw.is_ascii() {
        Some(raw.iter().map(|&b| char::from(b)).collect())
    } else {
        None
    }
}

/// Reads the archive's structure from `source` under `limits`.
pub(crate) fn read_archive(
    source: &dyn PackageRead,
    limits: &PackageLimits,
) -> Result<Archive, OpenError> {
    let length = source.size();
    if length > limits.max_package_bytes {
        return Err(OpenError::PackageTooLarge {
            length,
            limit: limits.max_package_bytes,
        });
    }
    let (end_offset, end) = read_end_record(source, length)?;
    let mut place = Directory {
        disk: u32::from(le16(&end, 4)),
        directory_disk: u32::from(le16(&end, 6)),
        disk_entries: u64::from(le16(&end, 8)),
        total: u64::from(le16(&end, 10)),
        size: u64::from(le32(&end, 12)),
        offset: u64::from(le32(&end, 16)),
        end: end_offset,
    };
    let saturated = place.disk_entries == u64::from(u16::MAX)
        || place.total == u64::from(u16::MAX)
        || place.size == u64::from(u32::MAX)
        || place.offset == u64::from(u32::MAX);
    let zip64 = saturated || place.offset + place.size != end_offset;
    if zip64 && !read_zip64_end(source, &mut place)? && saturated {
        return Err(OpenError::Zip64Archive);
    }
    if place.disk != 0 || place.directory_disk != 0 || place.disk_entries != place.total {
        return Err(OpenError::SpannedArchive);
    }
    if place.total > u64::from(limits.max_entries) {
        return Err(OpenError::TooManyEntries {
            declared: place.total,
            limit: limits.max_entries,
        });
    }
    if place.offset.checked_add(place.size) != Some(place.end) {
        return Err(malformed(
            end_offset,
            "the central directory does not end where the end record starts",
        ));
    }
    let directory_offset = place.offset;
    let mut irregular = zip64;
    let directory =
        read(source, directory_offset, place.size as usize).map_err(OpenError::Source)?;
    let mut entries = read_central_directory(&directory, directory_offset, place.total, limits, &mut irregular)?;
    for entry in &mut entries {
        irregular |= read_local_header(source, entry, directory_offset)?;
    }
    check_overlaps(&entries)?;
    for entry in &mut entries {
        entry.span_crc = span_crc(source, entry).map_err(OpenError::Source)?;
    }
    // Every span ends at or before the central directory and no two overlap, so together they
    // cover at most the bytes before it.
    let stored: u64 = entries.iter().map(Entry::span_len).sum();
    Ok(Archive {
        entries,
        comment: end[END_LEN..].to_vec(),
        unreferenced_bytes: directory_offset - stored,
        irregular,
    })
}

/// Finds the end-of-central-directory record: the last one whose comment ends exactly at the end
/// of the source. Returns its offset and its bytes, comment included.
fn read_end_record(source: &dyn PackageRead, length: u64) -> Result<(u64, Vec<u8>), OpenError> {
    if length < END_LEN as u64 {
        return Err(OpenError::NotAZipArchive);
    }
    let tail_len = length.min((END_LEN + MAX_COMMENT) as u64) as usize;
    let tail_start = length - tail_len as u64;
    let tail = read(source, tail_start, tail_len).map_err(OpenError::Source)?;
    let at = (0..=tail_len - END_LEN)
        .rev()
        .find(|&at| {
            le32(&tail, at) == END_SIGNATURE
                && usize::from(le16(&tail, at + 20)) == tail_len - at - END_LEN
        })
        .ok_or(OpenError::NotAZipArchive)?;
    Ok((tail_start + at as u64, tail[at..].to_vec()))
}

/// Where the end record, and the ZIP64 one before it, put the central directory.
struct Directory {
    disk: u32,
    directory_disk: u32,
    disk_entries: u64,
    total: u64,
    size: u64,
    offset: u64,
    /// The offset of the first record after the central directory.
    end: u64,
}

/// Replaces `place` by what the ZIP64 end record says, when a ZIP64 locator stands before the end
/// record (APPNOTE 4.3.14 and 4.3.15); returns whether one does.
fn read_zip64_end(source: &dyn PackageRead, place: &mut Directory) -> Result<bool, OpenError> {
    let Some(locator_offset) = place.end.checked_sub(ZIP64_LOCATOR_LEN) else {
        return Ok(false);
    };
    let locator = read(source, locator_offset, ZIP64_LOCATOR_LEN as usize).map_err(OpenError::Source)?;
    if le32(&locator, 0) != ZIP64_LOCATOR_SIGNATURE {
        return Ok(false);
    }
    let offset = le64(&locator, 8);
    if le32(&locator, 4) != 0 || le32(&locator, 16) > 1 {
        return Err(OpenError::SpannedArchive);
    }
    if offset.checked_add(ZIP64_END_LEN as u64).is_none_or(|end| end > locator_offset) {
        return Err(OpenError::Zip64Archive);
    }
    let record = read(source, offset, ZIP64_END_LEN).map_err(OpenError::Source)?;
    let end = le64(&record, 4).checked_add(12).and_then(|size| offset.checked_add(size));
    if le32(&record, 0) != ZIP64_END_SIGNATURE || end != Some(locator_offset) {
        return Err(OpenError::Zip64Archive);
    }
    *place = Directory {
        disk: le32(&record, 16),
        directory_disk: le32(&record, 20),
        disk_entries: le64(&record, 24),
        total: le64(&record, 32),
        size: le64(&record, 40),
        offset: le64(&record, 48),
        end: offset,
    };
    Ok(true)
}

/// The sizes and local header offset of a central record or local header whose 32-bit fields are
/// `fields`: each field that is `u32::MAX` stands in the ZIP64 extra field of `extra`, in this
/// order (APPNOTE 4.5.3). `None` when it does not, or does not fit in 32 bits.
fn zip64_values<const N: usize>(mut fields: [u32; N], extra: &[u8]) -> Option<[u32; N]> {
    let mut at = 0;
    let values = loop {
        let header = extra.get(at..at + 4)?;
        let len = usize::from(le16(header, 2));
        let body = extra.get(at + 4..at + 4 + len)?;
        if le16(header, 0) == ZIP64_EXTRA {
            break body;
        }
        at += 4 + len;
    };
    let mut at = 0;
    for field in fields.iter_mut().filter(|field| **field == u32::MAX) {
        let value = values.get(at..at + 8)?;
        *field = u32::try_from(le64(value, 0)).ok().filter(|value| *value != u32::MAX)?;
        at += 8;
    }
    Some(fields)
}

fn read_central_directory(
    directory: &[u8],
    directory_offset: u64,
    total: u64,
    limits: &PackageLimits,
    irregular: &mut bool,
) -> Result<Vec<Entry>, OpenError> {
    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();
    let mut declared_total: u64 = 0;
    let mut at = 0usize;
    for _ in 0..total {
        let record_offset = directory_offset + at as u64;
        let header = directory.get(at..at + CENTRAL_LEN).ok_or_else(|| {
            malformed(record_offset, "the central directory ends inside a record")
        })?;
        if le32(header, 0) != CENTRAL_SIGNATURE {
            return Err(malformed(
                record_offset,
                "a central record lacks its signature",
            ));
        }
        let flags = le16(header, 8);
        let method = le16(header, 10);
        let crc32 = le32(header, 16);
        let mut compressed_size = le32(header, 20);
        let mut uncompressed_size = le32(header, 24);
        let name_len = usize::from(le16(header, 28));
        let record_len =
            CENTRAL_LEN + name_len + usize::from(le16(header, 30)) + usize::from(le16(header, 32));
        let disk_start = le16(header, 34);
        let mut local_offset = le32(header, CENTRAL_LOCAL_OFFSET_AT);
        let record = directory.get(at..at + record_len).ok_or_else(|| {
            malformed(record_offset, "the central directory ends inside a record")
        })?;
        let name = decode_name(&record[CENTRAL_LEN..CENTRAL_LEN + name_len], flags).ok_or(
            OpenError::EntryNameEncoding {
                offset: record_offset,
            },
        )?;
        let usual = name.replace('\\', "/");
        *irregular |= usual != name;
        name::check(&usual).map_err(|reason| OpenError::UnsafeEntryName { name, reason })?;
        let name = usual;
        if flags & (FLAG_ENCRYPTED | FLAG_STRONG_ENCRYPTION | FLAG_MASKED_HEADER) != 0 {
            return Err(OpenError::EncryptedEntry { name });
        }
        let method = match method {
            0 => Method::Stored,
            8 => Method::Deflated,
            method => return Err(OpenError::UnsupportedCompression { name, method }),
        };
        if compressed_size == u32::MAX || uncompressed_size == u32::MAX || local_offset == u32::MAX
        {
            let extra = &record[CENTRAL_LEN + name_len..][..usize::from(le16(header, 30))];
            let fields = [uncompressed_size, compressed_size, local_offset];
            [uncompressed_size, compressed_size, local_offset] =
                zip64_values(fields, extra).ok_or(OpenError::Zip64Archive)?;
            *irregular = true;
        }
        if disk_start != 0 {
            return Err(OpenError::SpannedArchive);
        }
        if method == Method::Stored && compressed_size != uncompressed_size {
            return Err(malformed(
                record_offset,
                "a stored entry's compressed and uncompressed sizes differ",
            ));
        }
        if name.ends_with('/') && uncompressed_size != 0 {
            return Err(malformed(record_offset, "a directory entry has content"));
        }
        if u64::from(uncompressed_size) > limits.max_part_bytes {
            return Err(OpenError::PartTooLarge {
                name,
                declared: u64::from(uncompressed_size),
                limit: limits.max_part_bytes,
            });
        }
        if u64::from(uncompressed_size) > limits.expansion_ratio_floor
            && u64::from(uncompressed_size)
                > u64::from(compressed_size).saturating_mul(limits.max_expansion_ratio)
        {
            return Err(OpenError::PartExpansionRatio {
                name,
                declared: u64::from(uncompressed_size),
                compressed: u64::from(compressed_size),
                limit: limits.max_expansion_ratio,
            });
        }
        declared_total += u64::from(uncompressed_size);
        if !seen.insert(name.to_ascii_lowercase()) {
            return Err(OpenError::DuplicateEntryName { name });
        }
        if u64::from(local_offset) + LOCAL_LEN as u64 > directory_offset {
            return Err(malformed(
                record_offset,
                "a local header offset reaches into the central directory",
            ));
        }
        entries.push(Entry {
            name,
            method,
            crc32,
            compressed_size,
            uncompressed_size,
            local_offset,
            payload_offset: 0,
            span_end: 0,
            span_crc: 0,
            central_record: record.to_vec(),
        });
        at += record_len;
    }
    if at != directory.len() {
        return Err(malformed(
            directory_offset + at as u64,
            "the central directory holds bytes past the records its end record counts",
        ));
    }
    // Many entries, each small enough to escape the check of its own ratio, are held to it together.
    let compressed_total: u64 = entries.iter().map(|entry| u64::from(entry.compressed_size)).sum();
    let limit = compressed_total
        .saturating_mul(limits.max_expansion_ratio)
        .saturating_add(limits.expansion_ratio_floor)
        .min(limits.max_expanded_bytes);
    if declared_total > limit {
        return Err(OpenError::PackageExpansionTooLarge {
            declared: declared_total,
            limit,
        });
    }
    Ok(entries)
}

/// Checks an entry's local header against its central record and locates its payload and data
/// descriptor, all before the central directory. Returns whether the header is one a save cannot
/// copy.
fn read_local_header(
    source: &dyn PackageRead,
    entry: &mut Entry,
    directory_offset: u64,
) -> Result<bool, OpenError> {
    let offset = u64::from(entry.local_offset);
    let header = read(source, offset, LOCAL_LEN).map_err(OpenError::Source)?;
    if le32(&header, 0) != LOCAL_SIGNATURE {
        return Err(malformed(
            offset,
            "a central record points at no local header",
        ));
    }
    let central = &entry.central_record;
    let flags = le16(&header, 6);
    let harmless = FLAG_DESCRIPTOR | FLAG_LEVEL | FLAG_UTF8;
    let mut irregular = flags != le16(central, 8);
    if (flags ^ le16(central, 8)) & !harmless != 0 || le16(&header, 8) != le16(central, 10) {
        return Err(malformed(
            offset,
            "a local header's flags or method differ from its central record's",
        ));
    }
    let name_len = usize::from(le16(&header, 26));
    let name_offset = offset + LOCAL_LEN as u64;
    let payload_offset = name_offset + name_len as u64 + u64::from(le16(&header, 28));
    let payload_end = payload_offset + u64::from(entry.compressed_size);
    if payload_end > directory_offset {
        return Err(malformed(
            offset,
            "an entry's payload runs into the central directory",
        ));
    }
    let central_name = &central[CENTRAL_LEN..CENTRAL_LEN + usize::from(le16(central, 28))];
    let local_name = read(source, name_offset, name_len).map_err(OpenError::Source)?;
    if local_name != central_name {
        return Err(malformed(
            offset,
            "a local header's name differs from its central record's",
        ));
    }
    // What follows the payload is the local header's to say.
    let descriptor = flags & FLAG_DESCRIPTOR != 0;
    let mut sizes = [le32(&header, 22), le32(&header, 18)];
    let wide = sizes.contains(&u32::MAX);
    if wide {
        let extra = read(source, name_offset + name_len as u64, usize::from(le16(&header, 28)))
            .map_err(OpenError::Source)?;
        sizes = zip64_values(sizes, &extra).ok_or(OpenError::Zip64Archive)?;
        irregular = true;
    }
    let agrees = |local: u32, declared: u32| local == declared || (descriptor && local == 0);
    if !agrees(le32(&header, 14), entry.crc32)
        || !agrees(sizes[1], entry.compressed_size)
        || !agrees(sizes[0], entry.uncompressed_size)
    {
        return Err(malformed(
            offset,
            "a local header's CRC or sizes differ from its central record's",
        ));
    }
    let mut span_end = payload_end;
    if descriptor {
        let available = (directory_offset - payload_end).min(24) as usize;
        let bytes = read(source, payload_end, available).map_err(OpenError::Source)?;
        let declares = |at: usize| {
            bytes.len() >= at + 12
                && le32(&bytes, at) == entry.crc32
                && le32(&bytes, at + 4) == entry.compressed_size
                && le32(&bytes, at + 8) == entry.uncompressed_size
        };
        // APPNOTE 4.3.9.2: a ZIP64 entry's descriptor gives its sizes in 8 bytes each. Some
        // programs write that form for an entry without a ZIP64 extra field.
        let declares_wide = |at: usize| {
            bytes.len() >= at + 20
                && le32(&bytes, at) == entry.crc32
                && le64(&bytes, at + 4) == u64::from(entry.compressed_size)
                && le64(&bytes, at + 12) == u64::from(entry.uncompressed_size)
        };
        let signed = bytes.len() >= 4 && le32(&bytes, 0) == DESCRIPTOR_SIGNATURE;
        // The wide form first: a narrow one reads as a wide one's start when a size is zero.
        if signed && declares_wide(4) {
            span_end += 24;
            irregular = true;
        } else if signed && declares(4) {
            span_end += 16;
        } else if declares_wide(0) {
            span_end += 20;
            irregular = true;
        } else if declares(0) {
            span_end += 12;
        } else {
            return Err(malformed(
                payload_end,
                "a data descriptor differs from its central record",
            ));
        }
    }
    entry.payload_offset = payload_offset;
    entry.span_end = span_end;
    Ok(irregular)
}

fn check_overlaps(entries: &[Entry]) -> Result<(), OpenError> {
    let mut order: Vec<&Entry> = entries.iter().collect();
    order.sort_by_key(|entry| entry.local_offset);
    for pair in order.windows(2) {
        if u64::from(pair[1].local_offset) < pair[0].span_end {
            return Err(OpenError::OverlappingEntries {
                first: pair[0].name.clone(),
                second: pair[1].name.clone(),
            });
        }
    }
    Ok(())
}

/// The CRC-32 of an entry's stored bytes, from its local header to the end of its span.
pub(crate) fn span_crc(source: &dyn PackageRead, entry: &Entry) -> Result<u32, SourceError> {
    let mut crc = Crc32::new();
    each_chunk(
        source,
        u64::from(entry.local_offset),
        entry.span_end,
        |chunk| {
            crc.update(chunk);
            Ok(())
        },
    )?;
    Ok(crc.finish())
}

/// Reads the source from `start` to `end` in chunks, handing each to `visit`.
pub(crate) fn each_chunk<E: From<SourceError>>(
    source: &dyn PackageRead,
    start: u64,
    end: u64,
    mut visit: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<(), E> {
    let mut buffer = vec![0; (end - start).min(CHUNK as u64) as usize];
    let mut offset = start;
    while offset < end {
        let len = (end - offset).min(CHUNK as u64) as usize;
        source.read_at(offset, &mut buffer[..len])?;
        visit(&buffer[..len])?;
        offset += len as u64;
    }
    Ok(())
}

/// Room in [`deflate_bound`] for framing that carries no content: sync-flush and full-flush
/// markers (an empty stored block, at most 5 bytes each) and an empty final block. A chosen
/// allowance, about 200 markers; it lets a tiny entry that ends with a flush marker and an empty
/// final block (7 bytes for 0 bytes of content) be read.
const FRAMING_BYTES: u64 = 1024;

/// The most compressed bytes a deflated entry of `size` uncompressed bytes may store:
/// `size + ceil(size / 8) + ceil(size / 64) + FRAMING_BYTES`. It admits fixed Huffman blocks of
/// 9-bit literals and stored blocks, so an encoder that falls back to either when it cannot
/// compress stays within it, and [`FRAMING_BYTES`] of markers and empty blocks besides; a
/// payload past it is refused whatever wrote it.
pub(crate) fn deflate_bound(size: u32) -> u64 {
    let size = u64::from(size);
    size + size.div_ceil(8) + size.div_ceil(64) + FRAMING_BYTES
}

/// Reads and decompresses an entry's content. Before any of its payload is read, a deflated
/// payload larger than [`deflate_bound`] of its declared size is refused; then a payload that
/// expands past or short of its declared size, holds bytes after its final DEFLATE block or whose
/// CRC-32 is not the declared one.
pub(crate) fn read_content(
    source: &dyn PackageRead,
    entry: &Entry,
) -> Result<Vec<u8>, PartReadError> {
    let declared = entry.uncompressed_size;
    if entry.method == Method::Deflated {
        let bound = deflate_bound(declared);
        if u64::from(entry.compressed_size) > bound {
            return Err(PartReadError::CompressedPayloadTooLarge {
                compressed: u64::from(entry.compressed_size),
                declared: u64::from(declared),
                bound,
            });
        }
    }
    let raw = read(source, entry.payload_offset, entry.compressed_size as usize)
        .map_err(PartReadError::Source)?;
    let content = match entry.method {
        Method::Stored => raw,
        Method::Deflated => inflate(&raw, declared)?,
    };
    if content.len() != declared as usize {
        return Err(PartReadError::ShorterThanDeclared {
            declared: u64::from(declared),
            actual: content.len() as u64,
        });
    }
    let actual = crc32::crc32(&content);
    if actual != entry.crc32 {
        return Err(PartReadError::CrcMismatch {
            declared: entry.crc32,
            actual,
        });
    }
    Ok(content)
}

/// Decodes a raw DEFLATE payload into at most `declared` bytes and refuses bytes after its final
/// block. The output buffer starts at twice the payload's size or at `declared`, whichever is
/// smaller, and doubles up to `declared`, never past it, its allocation reserved exactly so that
/// its capacity does not pass `declared` either: a stream that would produce more stops there
/// with `HasMoreOutput`, so a small payload cannot expand into memory the declared size (checked
/// against the limits at open) did not admit. The decoder counts the input bytes it
/// used and gives back whole bytes it had buffered but not decoded, so when the final block ends
/// the count reaches the byte that holds its last bit, and every byte after that is trailing.
fn inflate(raw: &[u8], declared: u32) -> Result<Vec<u8>, PartReadError> {
    let limit = declared as usize;
    let mut out = vec![0; raw.len().saturating_mul(2).min(limit)];
    let mut decoder = Box::<DecompressorOxide>::default();
    let (mut consumed, mut written) = (0usize, 0usize);
    loop {
        let input = raw.get(consumed..).unwrap_or_default();
        let (status, used, produced) = decompress(
            &mut decoder,
            input,
            &mut out,
            written,
            inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF,
        );
        consumed += used;
        written += produced;
        match status {
            TINFLStatus::Done if consumed == raw.len() => {
                out.truncate(written);
                return Ok(out);
            }
            TINFLStatus::Done => {
                return Err(PartReadError::BytesAfterFinalBlock {
                    compressed: raw.len() as u64,
                    consumed: consumed as u64,
                });
            }
            TINFLStatus::HasMoreOutput if out.len() < limit => {
                let grown = out.len().saturating_mul(2).clamp(1, limit);
                out.reserve_exact(grown - out.len());
                out.resize(grown, 0);
            }
            TINFLStatus::HasMoreOutput => {
                return Err(PartReadError::ExpandsPastDeclaredSize {
                    declared: u64::from(declared),
                });
            }
            TINFLStatus::FailedCannotMakeProgress => {
                return Err(PartReadError::CorruptDeflate {
                    detail: "the stream ends before its final block does",
                });
            }
            TINFLStatus::Failed => {
                return Err(PartReadError::CorruptDeflate {
                    detail: "the stream is not valid DEFLATE",
                });
            }
            // Raw DEFLATE given all of its input reports none of the other statuses; one that
            // did is still a refusal, never content.
            _ => {
                return Err(PartReadError::CorruptDeflate {
                    detail: "the decoder stopped with a status raw DEFLATE does not produce",
                });
            }
        }
    }
}

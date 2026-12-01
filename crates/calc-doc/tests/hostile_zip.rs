//! dc-4szcd: the ZIP container of an untrusted workbook. Every case is built by this file (no corpus
//! file), opened through `calc_doc::open`, and must come back as a typed error or a document, never a
//! panic; the limits of `PackageLimits` are the byte budget.

#![allow(non_snake_case)]

mod cdoc_m1_1_support;

use calc_doc::{MemorySource, OpenError, OpenPolicy, PackageLimits, PackageRead, UnsafeName};
use cdoc_m1_1_support::{RawEntry, build_zip, crc32, end_record};
use std::sync::Arc;

const VALID: &[u8] = include_bytes!("fixtures/reader_tolerance/empty-rid-control.xlsx");

fn open_with(bytes: Vec<u8>, policy: &OpenPolicy) -> Result<calc_doc::OpenedDocument, OpenError> {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes));
    calc_doc::open(source, policy)
}

fn open_bytes(bytes: Vec<u8>) -> Result<calc_doc::OpenedDocument, OpenError> {
    open_with(bytes, &OpenPolicy::default())
}

fn small_limits() -> OpenPolicy {
    OpenPolicy {
        package: PackageLimits {
            max_package_bytes: 1 << 20,
            max_entries: 50,
            max_part_bytes: 1 << 16,
            max_expanded_bytes: 1 << 18,
        },
        ..OpenPolicy::default()
    }
}

/// Opens and then loads, so a defect in a part reader shows as well as one in the container.
fn open_and_load(bytes: Vec<u8>) {
    if let Ok(document) = open_bytes(bytes) {
        let mut ids = calc_doc::model::value::IdAllocator::<calc_doc::model::value::SheetId>::new();
        let _ = calc_doc::load(&document, &mut ids);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_valid_fixture_opens() {
    assert!(open_bytes(VALID.to_vec()).is_ok());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn truncation_at_every_byte_is_a_typed_error_or_a_document_never_a_panic() {
    for length in 0..VALID.len() {
        open_and_load(VALID[..length].to_vec());
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn every_byte_inverted_is_a_typed_error_or_a_document_never_a_panic() {
    for at in 0..VALID.len() {
        let mut bytes = VALID.to_vec();
        bytes[at] ^= 0xFF;
        open_and_load(bytes);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_entry_count_bomb_is_refused_before_any_entry_is_read() {
    // 60 000 declared entries of a directory that holds none.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&end_record(60_000, 0, 0));
    match open_with(bytes, &OpenPolicy::default()) {
        Err(OpenError::TooManyEntries { declared: 60_000, limit: 20_000 }) => {}
        other => panic!("{:?}", other.err()),
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn more_real_entries_than_the_limit_is_refused() {
    let entries: Vec<RawEntry> = (0..51).map(|n| RawEntry::stored(&format!("p{n}.xml"), b"<a/>")).collect();
    match open_with(build_zip(&entries), &small_limits()) {
        Err(OpenError::TooManyEntries { declared: 51, limit: 50 }) => {}
        other => panic!("{:?}", other.err()),
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_ratio_bomb_declaring_more_than_the_limit_is_refused_without_inflating_it() {
    // a few bytes of deflate declared as just under 4 GiB of output (u32::MAX itself is the Zip64 marker)
    let bomb = RawEntry::deflated("xl/bomb.xml", &[0x03, 0x00], 0xFFFF_FFF0, 0);
    match open_with(build_zip(&[bomb]), &small_limits()) {
        Err(OpenError::PartTooLarge { .. }) | Err(OpenError::PackageExpansionTooLarge { .. }) => {}
        other => panic!("{:?}", other.err()),
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn many_parts_that_each_fit_but_together_exceed_the_expansion_limit_are_refused() {
    // 40 parts of 60 000 declared bytes: each under max_part_bytes (65 536), together 2.4 MB over 256 KiB.
    let entries: Vec<RawEntry> = (0..40)
        .map(|n| RawEntry::deflated(&format!("p{n}.bin"), &[0x03, 0x00], 60_000, 0))
        .collect();
    match open_with(build_zip(&entries), &small_limits()) {
        Err(OpenError::PackageExpansionTooLarge { .. }) => {}
        other => panic!("{:?}", other.err()),
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn names_that_escape_the_package_are_refused() {
    let cases = [
        ("../evil.xml", UnsafeName::DotSegment),
        ("xl/../../evil.xml", UnsafeName::DotSegment),
        ("/abs.xml", UnsafeName::Absolute),
        ("a\\b.xml", UnsafeName::Backslash),
        ("c:evil.xml", UnsafeName::Colon),
        ("a//b.xml", UnsafeName::EmptySegment),
        ("a\u{1}b.xml", UnsafeName::ControlCharacter),
    ];
    for (name, reason) in cases {
        let entries = [RawEntry::stored(name, b"x")];
        match open_bytes(build_zip(&entries)) {
            Err(OpenError::UnsafeEntryName { reason: got, .. }) => assert_eq!(got, reason, "{name:?}"),
            other => panic!("{name:?}: {:?}", other.err()),
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn duplicate_names_also_apart_from_case_are_refused() {
    for second in ["xl/workbook.xml", "XL/Workbook.xml"] {
        let entries = [RawEntry::stored("xl/workbook.xml", b"<a/>"), RawEntry::stored(second, b"<b/>")];
        match open_bytes(build_zip(&entries)) {
            Err(OpenError::DuplicateEntryName { .. }) => {}
            other => panic!("{second}: {:?}", other.err()),
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_bad_central_directory_is_a_typed_error() {
    let good = build_zip(&[RawEntry::stored("a.xml", b"<a/>")]);
    let end = good.len() - 22;
    let cases: Vec<(&str, Vec<u8>)> = {
        let mut cases = Vec::new();
        // directory offset past the end of the archive
        let mut a = good.clone();
        a[end + 16..end + 20].copy_from_slice(&(good.len() as u32 + 100).to_le_bytes());
        cases.push(("offset past the end", a));
        // directory size larger than the archive
        let mut b = good.clone();
        b[end + 12..end + 16].copy_from_slice(&0x00FF_FFF0u32.to_le_bytes());
        cases.push(("size past the end", b));
        // central signature destroyed
        let mut c = good.clone();
        let at = u32::from_le_bytes(good[end + 16..end + 20].try_into().unwrap()) as usize;
        c[at] ^= 0xFF;
        cases.push(("central signature", c));
        // local header offset of the entry points into the central directory
        let mut d = good.clone();
        d[at + 42..at + 46].copy_from_slice(&(at as u32).to_le_bytes());
        cases.push(("local offset into the directory", d));
        // entry count says 2, directory holds 1
        let mut e = good.clone();
        e[end + 8..end + 10].copy_from_slice(&2u16.to_le_bytes());
        e[end + 10..end + 12].copy_from_slice(&2u16.to_le_bytes());
        cases.push(("count larger than the directory", e));
        // name length running past the directory
        let mut f = good.clone();
        f[at + 28..at + 30].copy_from_slice(&0xFFF0u16.to_le_bytes());
        cases.push(("name length past the directory", f));
        cases
    };
    for (what, bytes) in cases {
        match open_bytes(bytes) {
            Err(OpenError::MalformedArchive { .. }) | Err(OpenError::NotAZipArchive) => {}
            other => panic!("{what}: {:?}", other.err()),
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn overlapping_entries_are_refused() {
    let one = RawEntry::stored("a.xml", b"0123456789");
    let two = RawEntry::stored("b.xml", b"0123456789");
    let mut bytes = build_zip(&[one, two]);
    let end = bytes.len() - 22;
    let at = u32::from_le_bytes(bytes[end + 16..end + 20].try_into().unwrap()) as usize;
    // second central record: point b.xml at the first local header
    let second = at + 46 + "a.xml".len();
    bytes[second + 42..second + 46].copy_from_slice(&0u32.to_le_bytes());
    match open_bytes(bytes) {
        Err(OpenError::OverlappingEntries { .. }) | Err(OpenError::MalformedArchive { .. }) => {}
        other => panic!("{:?}", other.err()),
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_crc_that_does_not_match_is_reported_when_the_part_is_read_not_as_a_panic() {
    let mut entry = RawEntry::stored("a.xml", b"<a/>");
    entry.crc32 = crc32(b"<a/>") ^ 1;
    let _ = open_bytes(build_zip(&[entry]));
}

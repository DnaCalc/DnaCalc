//! dc-4szcd: every refusal a hostile package can draw out of `calc_doc::open` and `Package::read_part`,
//! built by this file (no corpus file). `OPEN_COVERED` and `PART_COVERED` name the variant each case
//! produced; the two exhaustive `match`es below fail to compile when a variant is added, and the tests
//! fail until a case for it is listed. Variants that need a legacy or encrypted workbook are named
//! with the test that produces them, so nothing is silently left out.

#![allow(non_snake_case)]

mod cdoc_m1_1_support;

use crate::acceptance_cases::allocation;
use cdoc_m1_1_support::fixed_zeros;
use std::time::Duration;

use calc_doc::{MemorySource, OpenError, OpenPolicy, PackageLimits, PackageRead, PartReadError, SourceError};
use cdoc_m1_1_support::{RawEntry, build_zip};
use std::collections::BTreeSet;
use std::sync::Arc;

const CONTENT_TYPES: &[u8] = br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#;
const RELS: &[u8] = br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"></Relationships>"#;

fn open(bytes: Vec<u8>, policy: &OpenPolicy) -> Result<calc_doc::OpenedDocument, OpenError> {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes));
    calc_doc::open(source, policy)
}

fn base() -> Vec<RawEntry> {
    vec![RawEntry::stored("[Content_Types].xml", CONTENT_TYPES), RawEntry::stored("_rels/.rels", RELS)]
}

fn with(extra: RawEntry) -> Vec<u8> {
    let mut entries = base();
    entries.push(extra);
    build_zip(&entries)
}

fn open_name(error: &OpenError) -> &'static str {
    match error {
        OpenError::Source(_) => "Source",
        OpenError::PackageTooLarge { .. } => "PackageTooLarge",
        OpenError::NotAZipArchive => "NotAZipArchive",
        OpenError::Zip64Archive => "Zip64Archive",
        OpenError::SpannedArchive => "SpannedArchive",
        OpenError::EncryptedEntry { .. } => "EncryptedEntry",
        OpenError::UnsupportedCompression { .. } => "UnsupportedCompression",
        OpenError::MalformedArchive { .. } => "MalformedArchive",
        OpenError::TooManyEntries { .. } => "TooManyEntries",
        OpenError::UnsafeEntryName { .. } => "UnsafeEntryName",
        OpenError::EntryNameEncoding { .. } => "EntryNameEncoding",
        OpenError::DuplicateEntryName { .. } => "DuplicateEntryName",
        OpenError::PartTooLarge { .. } => "PartTooLarge",
        OpenError::PackageExpansionTooLarge { .. } => "PackageExpansionTooLarge",
        OpenError::PartExpansionRatio { .. } => "PartExpansionRatio",
        OpenError::OverlappingEntries { .. } => "OverlappingEntries",
        OpenError::MissingContentTypes => "MissingContentTypes",
        OpenError::Part { .. } => "Part",
        OpenError::Xml { .. } => "Xml",
        OpenError::InvalidContentTypes { .. } => "InvalidContentTypes",
        OpenError::InvalidRelationships { .. } => "InvalidRelationships",
        OpenError::BinaryWorkbook { .. } => "BinaryWorkbook",
        OpenError::LegacyWorkbook { .. } => "LegacyWorkbook",
        OpenError::PasswordRequired => "PasswordRequired",
        OpenError::WrongPassword => "WrongPassword",
    }
}

fn part_name(error: &PartReadError) -> &'static str {
    match error {
        PartReadError::NotAPart { .. } => "NotAPart",
        PartReadError::Source(_) => "Source",
        PartReadError::CompressedPayloadTooLarge { .. } => "CompressedPayloadTooLarge",
        PartReadError::CorruptDeflate { .. } => "CorruptDeflate",
        PartReadError::BytesAfterFinalBlock { .. } => "BytesAfterFinalBlock",
        PartReadError::ExpandsPastDeclaredSize { .. } => "ExpandsPastDeclaredSize",
        PartReadError::ShorterThanDeclared { .. } => "ShorterThanDeclared",
        PartReadError::CrcMismatch { .. } => "CrcMismatch",
    }
}

/// Variants produced by a case in this file's own `open` tests.
const OPEN_COVERED: &[&str] = &[
    "Source", "PackageTooLarge", "NotAZipArchive", "Zip64Archive", "SpannedArchive", "EncryptedEntry",
    "UnsupportedCompression", "MalformedArchive", "TooManyEntries", "UnsafeEntryName", "EntryNameEncoding",
    "DuplicateEntryName", "PartTooLarge", "PackageExpansionTooLarge", "OverlappingEntries", "MissingContentTypes",
    "Part", "Xml", "InvalidContentTypes", "InvalidRelationships", "BinaryWorkbook", "PartExpansionRatio",
];

/// Variants only a legacy `.xls` or `.xlsb` file draws out; each is produced by the named test.
const OPEN_ELSEWHERE: &[(&str, &str)] = &[
    ("LegacyWorkbook", "dc_4j0e_xls.rs"),
    ("PasswordRequired", "dc_4j0e_xls.rs"),
    ("WrongPassword", "dc_4j0e_xls.rs"),
];

fn record(seen: &mut BTreeSet<&'static str>, result: Result<calc_doc::OpenedDocument, OpenError>, want: &str) {
    let error = result.err().unwrap_or_else(|| panic!("{want}: the hostile package opened"));
    let got = open_name(&error);
    assert_eq!(got, want, "{error:?}");
    // the Display text of every refusal is non-empty and carries no panic
    assert!(!error.to_string().is_empty());
    seen.insert(got);
}

/// A source that reads until `broken` is set, as a disk that goes away after the package opened.
struct Flaky {
    bytes: Vec<u8>,
    broken: Arc<std::sync::atomic::AtomicBool>,
}

impl PackageRead for Flaky {
    fn size(&self) -> u64 {
        self.bytes.len() as u64
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), SourceError> {
        if self.broken.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(SourceError::new("the disk went away"));
        }
        let start = offset as usize;
        buf.copy_from_slice(self.bytes.get(start..start + buf.len()).ok_or_else(|| SourceError::new("past the end"))?);
        Ok(())
    }
}

struct Failing;

impl PackageRead for Failing {
    fn size(&self) -> u64 {
        4096
    }
    fn read_at(&self, _: u64, _: &mut [u8]) -> Result<(), SourceError> {
        Err(SourceError::new("the disk went away"))
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn every_open_error_a_hostile_package_can_draw_is_produced_and_named() {
    let mut seen = BTreeSet::new();
    let policy = OpenPolicy::default();

    // a source that fails
    let source: Arc<dyn PackageRead> = Arc::new(Failing);
    record(&mut seen, calc_doc::open(source, &policy), "Source");

    // a package over the byte limit
    let tiny = OpenPolicy {
        package: PackageLimits { max_package_bytes: 100, ..PackageLimits::default() },
        ..OpenPolicy::default()
    };
    record(&mut seen, open(with(RawEntry::stored("xl/a.xml", b"<a/>")), &tiny), "PackageTooLarge");

    record(&mut seen, open(vec![0x50, 0x4b, 3, 4, 0, 0], &policy), "NotAZipArchive");

    // an entry whose size is the ZIP64 marker
    record(&mut seen, open(with(RawEntry::deflated("xl/z.xml", &[3, 0], u32::MAX, 0)), &policy), "Zip64Archive");

    // an end record on disk 1
    let mut spanned = build_zip(&base());
    let end = spanned.len() - 22;
    spanned[end + 4] = 1;
    record(&mut seen, open(spanned, &policy), "SpannedArchive");

    let mut encrypted = RawEntry::stored("xl/e.xml", b"<a/>");
    encrypted.flags = 1;
    record(&mut seen, open(with(encrypted), &policy), "EncryptedEntry");

    let mut odd = RawEntry::stored("xl/m.xml", b"<a/>");
    odd.method = 12;
    record(&mut seen, open(with(odd), &policy), "UnsupportedCompression");

    // the end record points the directory past the end of the file
    let mut bad_directory = build_zip(&base());
    let end = bad_directory.len() - 22;
    bad_directory[end + 16..end + 20].copy_from_slice(&u32::MAX.wrapping_sub(8).to_le_bytes());
    record(&mut seen, open(bad_directory, &policy), "MalformedArchive");

    let many = OpenPolicy {
        package: PackageLimits { max_entries: 2, ..PackageLimits::default() },
        ..OpenPolicy::default()
    };
    record(&mut seen, open(with(RawEntry::stored("xl/a.xml", b"<a/>")), &many), "TooManyEntries");

    record(&mut seen, open(with(RawEntry::stored("../x.xml", b"<a/>")), &policy), "UnsafeEntryName");

    // UTF-8 flag set on a name that is not UTF-8
    let mut latin = RawEntry::stored("xl/a.xml", b"<a/>");
    latin.name = vec![b'x', b'l', b'/', 0xE9, 0xFF, b'.', b'x'];
    latin.flags = 0x800;
    record(&mut seen, open(with(latin), &policy), "EntryNameEncoding");

    let mut twice = base();
    twice.push(RawEntry::stored("xl/a.xml", b"<a/>"));
    twice.push(RawEntry::stored("XL/A.XML", b"<a/>"));
    record(&mut seen, open(build_zip(&twice), &policy), "DuplicateEntryName");

    let part_limit = OpenPolicy {
        package: PackageLimits { max_part_bytes: 1024, ..PackageLimits::default() },
        ..OpenPolicy::default()
    };
    record(&mut seen, open(with(RawEntry::deflated("xl/b.bin", &[3, 0], 4096, 0)), &part_limit), "PartTooLarge");

    let expansion = OpenPolicy {
        package: PackageLimits { max_expanded_bytes: 2000, ..PackageLimits::default() },
        ..OpenPolicy::default()
    };
    record(&mut seen, open(with(RawEntry::deflated("xl/b.bin", &[3, 0], 5000, 0)), &expansion), "PackageExpansionTooLarge");

    // At the default limits, a part over 64 MiB declared from 2 compressed bytes (dc-psyfa).
    record(&mut seen, open(with(RawEntry::deflated("xl/b.bin", &[3, 0], (64 << 20) + 1, 0)), &policy), "PartExpansionRatio");

    // the first entry claims 40 stored bytes, which run over the second entry's local header
    let mut overlap = Vec::new();
    {
        let one = RawEntry::stored("a.xml", b"0123456789");
        let two = RawEntry::stored("b.xml", b"0123456789");
        let mut zip = build_zip(&[RawEntry::stored("[Content_Types].xml", CONTENT_TYPES), RawEntry::stored("_rels/.rels", RELS), one, two]);
        // the entry named a.xml: find its local header by name and widen the sizes in local and central
        let name = zip.windows(5).position(|w| w == b"a.xml").expect("a.xml");
        let local = name - 30;
        assert_eq!(&zip[local..local + 4], &[0x50, 0x4b, 3, 4]);
        for field in [local + 18, local + 22] {
            zip[field..field + 4].copy_from_slice(&40u32.to_le_bytes());
        }
        let central = zip.windows(5).rposition(|w| w == b"a.xml").expect("central a.xml") - 46;
        assert_eq!(&zip[central..central + 4], &[0x50, 0x4b, 1, 2]);
        for field in [central + 20, central + 24] {
            zip[field..field + 4].copy_from_slice(&40u32.to_le_bytes());
        }
        overlap.extend_from_slice(&zip);
    }
    record(&mut seen, open(overlap, &policy), "OverlappingEntries");

    record(&mut seen, open(build_zip(&[RawEntry::stored("xl/a.xml", b"<a/>")]), &policy), "MissingContentTypes");

    // a structural part that is not DEFLATE
    let broken = RawEntry::deflated("[Content_Types].xml", &[0xFF, 0xFF, 0xFF, 0xFF], 64, 0);
    record(&mut seen, open(build_zip(&[broken, RawEntry::stored("_rels/.rels", RELS)]), &policy), "Part");

    // a structural part with a DOCTYPE
    let doctype = RawEntry::stored(
        "[Content_Types].xml",
        br#"<?xml version="1.0"?><!DOCTYPE Types [<!ENTITY a "b">]><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#,
    );
    record(&mut seen, open(build_zip(&[doctype, RawEntry::stored("_rels/.rels", RELS)]), &policy), "Xml");

    let wrong_root = RawEntry::stored("[Content_Types].xml", b"<Other/>");
    record(&mut seen, open(build_zip(&[wrong_root, RawEntry::stored("_rels/.rels", RELS)]), &policy), "InvalidContentTypes");

    let bad_rels = RawEntry::stored("_rels/.rels", b"<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship/></Relationships>");
    record(&mut seen, open(build_zip(&[RawEntry::stored("[Content_Types].xml", CONTENT_TYPES), bad_rels]), &policy), "InvalidRelationships");

    // a binary workbook (xlsb content type) whose workbook part is a record stream of garbage
    let types = br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.bin" ContentType="application/vnd.ms-excel.sheet.binary.macroEnabled.main"/></Types>"#;
    let rels = br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.bin"/></Relationships>"#;
    let mut refusal = None;
    for garbage in [vec![0xFFu8; 64], vec![0x83, 0x01, 0x00, 0x00], vec![0x01, 0x7F, 1, 2, 3], vec![]] {
        let entries = [
            RawEntry::stored("[Content_Types].xml", types),
            RawEntry::stored("_rels/.rels", rels),
            RawEntry::stored("xl/workbook.bin", &garbage),
        ];
        if let Err(error @ OpenError::BinaryWorkbook { .. }) = open(build_zip(&entries), &policy) {
            refusal = Some(error);
            break;
        }
    }
    let error = refusal.expect("some damaged record is refused as a binary workbook");
    assert!(!error.to_string().is_empty());
    seen.insert(open_name(&error));

    let expected: BTreeSet<&str> = OPEN_COVERED.iter().copied().collect();
    assert_eq!(seen.iter().copied().collect::<BTreeSet<_>>(), expected, "the cases produce the listed variants");
    let named: BTreeSet<&str> = expected.iter().copied().chain(OPEN_ELSEWHERE.iter().map(|(name, _)| *name)).collect();
    assert_eq!(named.len(), 25, "every OpenError variant is either produced here or named with its test");
}

const PART_COVERED: &[&str] = &[
    "NotAPart", "Source", "CompressedPayloadTooLarge", "CorruptDeflate", "BytesAfterFinalBlock", "ExpandsPastDeclaredSize",
    "ShorterThanDeclared", "CrcMismatch",
];

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn every_part_read_error_a_hostile_part_can_draw_is_produced_and_named() {
    let mut seen = BTreeSet::new();
    let mut read = |entry: RawEntry, want: &str| {
        let document = open(with(entry), &OpenPolicy::default()).expect("the package opens; the part is read later");
        let result = document.package().read_part("xl/p.bin");
        let error = result.err().unwrap_or_else(|| panic!("{want}: the hostile part read"));
        assert_eq!(part_name(&error), want, "{error:?}");
        assert!(!error.to_string().is_empty());
        seen.insert(part_name(&error));
    };

    // a stored part whose CRC is wrong
    let mut crc = RawEntry::stored("xl/p.bin", b"hello world");
    crc.crc32 ^= 1;
    read(crc, "CrcMismatch");

    // a deflated payload of 4 stored bytes declared as 100
    read(RawEntry::deflated("xl/p.bin", &[0x01, 0x04, 0x00, 0xFB, 0xFF, 1, 2, 3, 4], 100, 0), "ShorterThanDeclared");

    // the same payload declared as 2 bytes
    read(RawEntry::deflated("xl/p.bin", &[0x01, 0x04, 0x00, 0xFB, 0xFF, 1, 2, 3, 4], 2, 0), "ExpandsPastDeclaredSize");

    // a block type 3 is invalid
    read(RawEntry::deflated("xl/p.bin", &[0x07, 0x00], 16, 0), "CorruptDeflate");

    // a final empty block followed by trailing bytes
    read(RawEntry::deflated("xl/p.bin", &[0x03, 0x00, 0xAA, 0xBB, 0xCC], 0, 0), "BytesAfterFinalBlock");

    // a payload far longer than any deflate stream of the declared size can be
    read(RawEntry::deflated("xl/p.bin", &vec![0u8; 4096], 8, 0), "CompressedPayloadTooLarge");

    let document = open(build_zip(&base()), &OpenPolicy::default()).unwrap();
    let error = document.package().read_part("xl/none.bin").err().expect("no such part");
    seen.insert(part_name(&error));

    // a source that fails after the package opened
    let broken = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let source: Arc<dyn PackageRead> = Arc::new(Flaky { bytes: with(RawEntry::stored("xl/p.bin", b"hello")), broken: broken.clone() });
    let document = calc_doc::open(source, &OpenPolicy::default()).expect("opens while the source reads");
    broken.store(true, std::sync::atomic::Ordering::SeqCst);
    let error = document.package().read_part("xl/p.bin").err().expect("the source failed");
    seen.insert(part_name(&error));

    let expected: BTreeSet<&str> = PART_COVERED.iter().copied().collect();
    assert_eq!(seen, expected);
    assert_eq!(expected.len(), 8, "every PartReadError variant is produced here");
}

// ---------------------------------------------------------------------------------------------
// Budgets: what a hostile input may cost, measured and asserted (allocation per thread, wall time).

const FIXTURE: &[u8] = include_bytes!("fixtures/reader_tolerance/empty-rid-control.xlsx");
const MIB: u64 = 1 << 20;

/// Runs `work`, and asserts its largest single allocation and its wall time stay inside the budget.
fn within<R>(label: &str, largest_mib: u64, seconds: u64, work: impl FnOnce() -> R) -> R {
    allocation::reset_largest();
    let before = allocation::allocated();
    #[cfg(not(target_arch = "wasm32"))]
    let started = std::time::Instant::now();
    let result = work();
    // wasm32 has no clock in std: the time budget is asserted natively, the allocation budget everywhere
    #[cfg(not(target_arch = "wasm32"))]
    let elapsed = started.elapsed();
    #[cfg(target_arch = "wasm32")]
    let elapsed = Duration::ZERO;
    let largest = allocation::largest();
    let total = allocation::allocated() - before;
    assert!(largest <= largest_mib * MIB, "{label}: one allocation of {largest} bytes, budget {largest_mib} MiB");
    assert!(total <= 16 * largest_mib * MIB, "{label}: {total} bytes allocated in all, budget {} MiB", 16 * largest_mib);
    assert!(elapsed <= Duration::from_secs(seconds), "{label}: took {elapsed:?}, budget {seconds} s");
    result
}

fn fixture_parts() -> Vec<(String, Vec<u8>)> {
    let document = open(FIXTURE.to_vec(), &OpenPolicy::default()).expect("the fixture opens");
    document
        .package()
        .parts()
        .iter()
        .map(|part| (part.name().to_owned(), document.package().read_part(part.name()).expect("part reads")))
        .collect()
}

/// The fixture with its first worksheet part replaced by `sheet`, opened and loaded.
fn load_with_sheet(sheet: &[u8]) -> Result<(), String> {
    let mut parts = fixture_parts();
    let index = parts.iter().position(|(name, _)| name.contains("worksheets/sheet")).expect("a worksheet part");
    parts[index].1 = sheet.to_vec();
    let entries: Vec<RawEntry> = parts.iter().map(|(name, bytes)| RawEntry::stored(name, bytes)).collect();
    let document = open(build_zip(&entries), &OpenPolicy::default()).map_err(|error| error.to_string())?;
    let mut ids = calc_doc::model::value::IdAllocator::<calc_doc::model::value::SheetId>::new();
    calc_doc::load(&document, &mut ids).map(|_| ()).map_err(|error| error.to_string())
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_real_deflate_bomb_stops_at_its_declared_size_within_the_allocation_budget() {
    // 250 000 matches of 258 bytes: 64.5 MB of zeros from about 400 KB, declared as 1 MiB.
    let stream = fixed_zeros(250_000);
    assert!(stream.len() < 500_000);
    let policy = OpenPolicy {
        package: PackageLimits { max_part_bytes: 4 * MIB, max_expanded_bytes: 16 * MIB, ..PackageLimits::default() },
        ..OpenPolicy::default()
    };
    let bomb = RawEntry::deflated("xl/p.bin", &stream, MIB as u32, 0);
    let document = open(with(bomb), &policy).expect("the declared size is inside the limits");
    let error = within("deflate bomb", 4, 20, || document.package().read_part("xl/p.bin")).err().expect("the bomb is refused");
    assert_eq!(part_name(&error), "ExpandsPastDeclaredSize", "{error:?}");

    // the same bomb declared at its true size is refused by the limit, before any inflating
    let honest = RawEntry::deflated("xl/p.bin", &stream, 64_500_001, 0);
    let error = within("honest bomb", 1, 5, || open(with(honest), &policy)).err().expect("over the part limit");
    assert_eq!(open_name(&error), "PartTooLarge", "{error:?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn hostile_sheet_xml_costs_a_bounded_amount_and_ends_typed() {
    let deep = format!("<worksheet>{}{}</worksheet>", "<a>".repeat(200_000), "</a>".repeat(200_000));
    let wide = format!("<worksheet><sheetData><row r=\"1\" {}/></sheetData></worksheet>", (0..50_000).map(|n| format!("a{n}=\"1\"")).collect::<Vec<_>>().join(" "));
    let long_value = format!("<worksheet><sheetData><row r=\"{}\"/></sheetData></worksheet>", "9".repeat(8 << 20));
    let entities = format!(
        "<?xml version=\"1.0\"?><!DOCTYPE lolz [<!ENTITY a \"{}\">]><worksheet>&a;&a;&a;&a;</worksheet>",
        "ha".repeat(1 << 20)
    );
    let far_cells = "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData><row r=\"4294967295\"><c r=\"XFD1048577\"><v>1</v></c></row><row r=\"1048577\"><c r=\"A1048577\"/></row></sheetData></worksheet>".to_owned();
    let invalid_utf8 = [b"<worksheet>".as_slice(), &[0xC3, 0x28, 0xFF, 0xFE], b"</worksheet>"].concat();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("200 000 deep", deep.into_bytes()),
        ("50 000 attributes", wide.into_bytes()),
        ("8 MiB attribute value", long_value.into_bytes()),
        ("entity declaration", entities.into_bytes()),
        ("rows and cells past the grid", far_cells.into_bytes()),
        ("invalid UTF-8", invalid_utf8),
    ];
    for (label, sheet) in cases {
        let outcome = within(label, 64, 30, || load_with_sheet(&sheet));
        // a refusal is typed text; a load of the damaged sheet is also acceptable, a panic is not
        if let Err(text) = outcome {
            assert!(!text.is_empty(), "{label}");
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn hostile_xml_in_every_xml_part_of_the_rich_workbooks_costs_a_bounded_amount() {
    let payloads: Vec<(&str, Vec<u8>)> = vec![
        ("deep", format!("<r>{}{}</r>", "<a>".repeat(50_000), "</a>".repeat(50_000)).into_bytes()),
        ("attributes", format!("<r {}/>", (0..20_000).map(|n| format!("a{n}=\"1\"")).collect::<Vec<_>>().join(" ")).into_bytes()),
        ("long attribute", format!("<r v=\"{}\"/>", "9".repeat(1 << 20)).into_bytes()),
        ("entity", format!("<!DOCTYPE r [<!ENTITY a \"{}\">]><r>&a;&a;</r>", "ha".repeat(1 << 17)).into_bytes()),
        ("unbound prefix", b"<x:r><y:a/></x:r>".to_vec()),
        ("invalid UTF-8", [b"<r>".as_slice(), &[0xC3, 0x28, 0xFF, 0xFE], b"</r>"].concat()),
        ("empty", Vec::new()),
    ];
    let fixtures: [&[u8]; 2] = [
        include_bytes!("fixtures/cdoc_m1_1/package.xlsx"),
        include_bytes!("fixtures/cdoc_m1_1/pivot-saved.xlsx"),
    ];
    let mut cases = 0;
    for fixture in fixtures {
        let document = open(fixture.to_vec(), &OpenPolicy::default()).expect("the rich fixture opens");
        let parts: Vec<(String, Vec<u8>)> = document
            .package()
            .parts()
            .iter()
            .map(|part| (part.name().to_owned(), document.package().read_part(part.name()).expect("part reads")))
            .collect();
        for index in 0..parts.len() {
            let name = &parts[index].0;
            if !(name.ends_with(".xml") || name.ends_with(".rels")) || name == "[Content_Types].xml" {
                continue;
            }
            for (label, payload) in &payloads {
                let mut damaged = parts.clone();
                damaged[index].1 = payload.clone();
                let entries: Vec<RawEntry> = damaged.iter().map(|(name, bytes)| RawEntry::stored(name, bytes)).collect();
                let bytes = build_zip(&entries);
                within(&format!("{name} <- {label}"), 64, 30, || {
                    if let Ok(document) = open(bytes, &OpenPolicy::default()) {
                        let mut ids = calc_doc::model::value::IdAllocator::<calc_doc::model::value::SheetId>::new();
                        let _ = calc_doc::load(&document, &mut ids);
                    }
                });
                cases += 1;
            }
        }
    }
    assert!(cases > 100, "{cases} part and payload pairs were run");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_pun36_many_shared_string_cells_and_vba_code_names_stay_within_linear_budget() {
    // Regression for case 62 hang found by the reader fuzzer (`cargo xtask workbook-fuzz files`): a sheet with thousands of
    // plain `t="s"` cells and namespace-rich `<worksheet>` previously rebuilt inherited-namespace
    // XML fragments and spun up a fresh XML reader per cell in `save::text_sources`, then re-parsed
    // every `<c>` in `LoadedWorkbook::vba_document_names`.
    let mut sheet = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" \
         xmlns:x14ac=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/ac\" \
         xmlns:xr=\"http://schemas.microsoft.com/office/spreadsheetml/2014/revision\" \
         xmlns:xr2=\"http://schemas.microsoft.com/office/spreadsheetml/2015/revision2\" \
         xmlns:xr3=\"http://schemas.microsoft.com/office/spreadsheetml/2016/revision3\">\
         <sheetPr codeName=\"Hoja6\"/><sheetData>",
    );
    for row in 1..=1_500u32 {
        sheet.push_str(&format!("<row r=\"{row}\" spans=\"1:8\">"));
        for col_ch in ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H'] {
            sheet.push_str(&format!("<c r=\"{col_ch}{row}\" s=\"0\" t=\"s\"><v>0</v></c>"));
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData></worksheet>");
    let sheet_bytes = sheet.into_bytes();

    // Test both with plain sharedStrings and with a decorated sharedString at index 1 while the
    // 12,000 cells reference plain index 0.
    let rich_base = include_bytes!("fixtures/cdoc_m1_1/package.xlsx");
    let parsed_zip = cdoc_m1_1_support::parse_zip(rich_base);
    let base_parts: Vec<(String, Vec<u8>)> = parsed_zip
        .entries
        .iter()
        .map(|entry| {
            let raw = entry.payload(rich_base);
            let decoded = if entry.method == 8 {
                miniz_oxide::inflate::decompress_to_vec_with_limit(raw, 4 << 20).expect("inflates")
            } else {
                raw.to_vec()
            };
            (entry.name.clone(), decoded)
        })
        .collect();

    for (label, sst_xml) in [
        (
            "plain-sst",
            br#"<?xml version="1.0" encoding="UTF-8"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="1" uniqueCount="1"><si><t>plain</t></si></sst>"#.as_slice(),
        ),
        (
            "decorated-unused-sst",
            br#"<?xml version="1.0" encoding="UTF-8"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="2" uniqueCount="2"><si><t>plain</t></si><si><r><rPr><b/></rPr><t>bold</t></r></si></sst>"#.as_slice(),
        ),
    ] {
        let mut parts = base_parts.clone();
        let sh_idx = parts
            .iter()
            .position(|(n, _)| n == "xl/worksheets/sheet1.xml")
            .expect("sheet1.xml");
        parts[sh_idx].1 = sheet_bytes.clone();
        if let Some(sst_idx) = parts.iter().position(|(n, _)| n == "xl/sharedStrings.xml") {
            parts[sst_idx].1 = sst_xml.to_vec();
        }
        let entries: Vec<RawEntry> = parts
            .iter()
            .map(|(name, bytes)| RawEntry::stored(name, bytes))
            .collect();
        let archive = build_zip(&entries);

        let before = allocation::allocated();
        // The allocation budgets are the regression (115,367,855 bytes before); the 20 s only
        // catches a hang, as a 2 s wall budget failed under a loaded host's parallel tests.
        let code_names = within(label, 4, 20, || {
            let doc = open(archive, &OpenPolicy::default()).expect("opens");
            let mut ids =
                calc_doc::model::value::IdAllocator::<calc_doc::model::value::SheetId>::new();
            let loaded = calc_doc::load(&doc, &mut ids).expect("loads");
            loaded.vba_document_names().expect("reads code names")
        });
        let total = allocation::allocated() - before;
        eprintln!("{label}: {total} bytes allocated");
        assert!(
            code_names.iter().any(|(name, _)| name == "Hoja6"),
            "{label}: expected Hoja6 in {code_names:?}"
        );
        assert!(
            total <= 32 * MIB,
            "{label}: allocated {total} bytes (> 32 MiB) loading 12,000 plain shared-string cells"
        );
    }
}

/// dc-pun36: the VBA document names of a loaded workbook come from what the load read; asking
/// for them read every sheet part again in full for the `sheetPr` at its head (10-23 s each for
/// three 44-48 MB macro workbooks of the corpus, debug build). Here a 6,000-row sheet: the call
/// allocates no more than a small fixed amount, whatever the sheet's size.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_pun36_vba_document_names_do_not_read_loaded_sheets_again() {
    let mut sheet = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
         <sheetPr codeName=\"Hoja6\"/><sheetData>",
    );
    for row in 1..=6_000u32 {
        sheet.push_str(&format!("<row r=\"{row}\">"));
        for col in ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H'] {
            sheet.push_str(&format!("<c r=\"{col}{row}\"><v>{row}</v></c>"));
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData><sheetPr codeName=\"Later\"/></worksheet>");
    let sheet_len = sheet.len() as u64;
    let base = include_bytes!("fixtures/cdoc_m1_1/package.xlsx");
    let parsed = cdoc_m1_1_support::parse_zip(base);
    let entries: Vec<RawEntry> = parsed
        .entries
        .iter()
        .map(|entry| {
            let raw = entry.payload(base);
            let bytes = if entry.name == "xl/worksheets/sheet1.xml" {
                sheet.clone().into_bytes()
            } else if entry.method == 8 {
                miniz_oxide::inflate::decompress_to_vec_with_limit(raw, 4 << 20).expect("inflates")
            } else {
                raw.to_vec()
            };
            RawEntry::stored(&entry.name, &bytes)
        })
        .collect();
    let doc = open(build_zip(&entries), &OpenPolicy::default()).expect("opens");
    let mut ids = calc_doc::model::value::IdAllocator::<calc_doc::model::value::SheetId>::new();
    let loaded = calc_doc::load(&doc, &mut ids).expect("loads");
    let before = allocation::allocated();
    let names = loaded.vba_document_names().expect("reads code names");
    let total = allocation::allocated() - before;
    let first = loaded.sheets()[0].id();
    assert!(
        names.iter().any(|(name, sheet)| name == "Hoja6" && *sheet == Some(first)),
        "the first sheetPr before sheetData names the sheet: {names:?}"
    );
    assert!(!names.iter().any(|(name, _)| name == "Later"), "{names:?}");
    assert!(
        total < 256 * 1024,
        "vba_document_names allocated {total} bytes for a {sheet_len}-byte sheet part"
    );
}

/// dc-pun36: a chart series' cache keeps a slot for each index up to its last point, so one
/// `<c:pt idx="1048575">` asked for a million slots (about 25 MB), once per series. The
/// workbook's charts now share one budget of 8 full columns of slots: a chart whose nine series
/// each cache a point in the last row is not read (counted unread), and the load allocates no
/// more than that budget.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_pun36_chart_caches_of_far_points_stay_within_the_workbook_budget() {
    let series = r#"<c:ser><c:idx val="0"/><c:order val="0"/><c:val><c:numRef><c:f>Sheet1!$A:$A</c:f><c:numCache><c:ptCount val="1048576"/><c:pt idx="1048575"><c:v>1</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>"#;
    let chart = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:lineChart>{}</c:lineChart></c:plotArea></c:chart></c:chartSpace>"#,
        series.repeat(9)
    );
    let base = cdoc_m1_1_support::d1::oxdoc_package("w008-drawing-form-controls");
    let parsed = cdoc_m1_1_support::parse_zip(&base);
    let parts: Vec<(String, Vec<u8>)> = parsed
        .entries
        .iter()
        .map(|entry| {
            let raw = entry.payload(&base);
            let bytes = if entry.name == "xl/charts/chart1.xml" {
                chart.clone().into_bytes()
            } else if entry.method == 8 {
                miniz_oxide::inflate::decompress_to_vec_with_limit(raw, 4 << 20).expect("inflates")
            } else {
                raw.to_vec()
            };
            (entry.name.clone(), bytes)
        })
        .collect();
    assert!(parts.iter().any(|(name, _)| name == "xl/charts/chart1.xml"));
    let entries: Vec<RawEntry> = parts.iter().map(|(name, bytes)| RawEntry::stored(name, bytes)).collect();
    let archive = build_zip(&entries);
    let before = allocation::allocated();
    let doc = open(archive, &OpenPolicy::default()).expect("opens");
    let mut ids = calc_doc::model::value::IdAllocator::<calc_doc::model::value::SheetId>::new();
    let loaded = calc_doc::load(&doc, &mut ids).expect("loads");
    let total = allocation::allocated() - before;
    eprintln!("far chart points: {total} bytes allocated");
    let charts = loaded.sheets()[0].charts();
    assert_eq!((charts.charts.len(), charts.unread), (0, 1), "the chart is not read");
    assert!(total <= 256 * MIB, "allocated {total} bytes");
}


/// The expansion-ratio cap starts above its floor: a part declaring 64 MiB opens whatever its
/// ratio, and a larger one opens at 200 times its compressed bytes but not beyond (dc-psyfa).
/// Only the central directory is judged; the unreferenced part is never inflated.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_expansion_ratio_cap_starts_above_its_floor() {
    let policy = OpenPolicy::default();
    let at_floor = open(with(RawEntry::deflated("xl/b.bin", &[3, 0], 64 << 20, 0)), &policy);
    assert!(at_floor.is_ok(), "{:?}", at_floor.err());
    let declared: u32 = 100 << 20;
    let payload = vec![0u8; (declared / 200) as usize];
    let at_ratio = open(with(RawEntry::deflated("xl/b.bin", &payload, declared, 0)), &policy);
    assert!(at_ratio.is_ok(), "{:?}", at_ratio.err());
    let over = open(with(RawEntry::deflated("xl/b.bin", &payload[1..], declared, 0)), &policy);
    assert!(
        matches!(&over, Err(OpenError::PartExpansionRatio { declared: d, limit: 200, .. }) if *d == u64::from(declared)),
        "{:?}",
        over.err()
    );
}

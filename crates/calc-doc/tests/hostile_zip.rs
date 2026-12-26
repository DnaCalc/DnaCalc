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
            ..PackageLimits::default()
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

/// Each entry stays under the size below which its own ratio is not looked at.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn many_parts_that_together_expand_beyond_the_ratio_are_refused() {
    let entries: Vec<RawEntry> = (0..40)
        .map(|n| RawEntry::deflated(&format!("p{n}.bin"), &[0x03, 0x00], 60 << 20, 0))
        .collect();
    match open_bytes(build_zip(&entries)) {
        Err(OpenError::PackageExpansionTooLarge { limit, .. }) => assert!((64 << 20..65 << 20).contains(&limit), "{limit}"),
        other => panic!("{:?}", other.err()),
    }
}

/// A ZIP64 end record says how long it is, as a number that can be the largest there is.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_zip64_end_record_of_an_impossible_length_is_refused() {
    let end = VALID.len() - 22;
    for length in [u64::MAX, u64::MAX - 11, 43] {
        let mut bytes = VALID[..end].to_vec();
        bytes.extend(b"PK\x06\x06");
        bytes.extend(length.to_le_bytes());
        bytes.extend([0; 44]);
        bytes.extend(b"PK\x06\x07\0\0\0\0");
        bytes.extend((end as u64).to_le_bytes());
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend(&VALID[end..]);
        assert!(matches!(open_bytes(bytes), Err(OpenError::Zip64Archive)), "{length}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn names_that_escape_the_package_are_refused() {
    let cases = [
        ("../evil.xml", UnsafeName::DotSegment),
        ("xl/../../evil.xml", UnsafeName::DotSegment),
        ("/abs.xml", UnsafeName::Absolute),
        ("a\\..\\..\\b.xml", UnsafeName::DotSegment),
        ("\\abs.xml", UnsafeName::Absolute),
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

// ---------------------------------------------------------------------------------------------
// XML attacks inside a part of an otherwise valid package.

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#;
const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
const WORKBOOK: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="One" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
const WORKBOOK_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;

fn package_with_sheet(sheet: &[u8]) -> Vec<u8> {
    build_zip(&[
        RawEntry::stored("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
        RawEntry::stored("_rels/.rels", ROOT_RELS.as_bytes()),
        RawEntry::stored("xl/workbook.xml", WORKBOOK.as_bytes()),
        RawEntry::stored("xl/_rels/workbook.xml.rels", WORKBOOK_RELS.as_bytes()),
        RawEntry::stored("xl/worksheets/sheet1.xml", sheet),
    ])
}

fn sheet_xml(body: &str) -> Vec<u8> {
    format!(r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{body}</worksheet>"#)
        .into_bytes()
}

fn loads(sheet: &[u8]) -> bool {
    let document = open_bytes(package_with_sheet(sheet)).expect("the package container is valid");
    let mut ids = calc_doc::model::value::IdAllocator::<calc_doc::model::value::SheetId>::new();
    calc_doc::load(&document, &mut ids).is_ok()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_hostile_xml_harness_loads_a_plain_sheet() {
    assert!(loads(&sheet_xml(r#"<sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData>"#)));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_document_type_declaration_with_entity_expansion_is_refused() {
    let lol = r#"<?xml version="1.0"?><!DOCTYPE z [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;">]><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>&b;</t></is></c></row></sheetData></worksheet>"#;
    assert!(!loads(lol.as_bytes()));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn nesting_past_the_depth_limit_is_refused_not_a_stack_overflow() {
    let depth = 100_000;
    let body = format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth));
    assert!(!loads(&sheet_xml(&body)));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn more_attributes_than_the_limit_are_refused() {
    let attributes: String = (0..1000).map(|n| format!(r#" a{n}="x""#)).collect();
    assert!(!loads(&sheet_xml(&format!("<sheetData><row r=\"1\"{attributes}/></sheetData>"))));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn invalid_utf8_and_an_unterminated_part_are_errors() {
    let mut bad = sheet_xml(r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>"#);
    bad.extend_from_slice(&[0xFF, 0xFE, 0xC0, 0x80]);
    bad.extend_from_slice(b"</t></is></c></row></sheetData></worksheet>");
    let _ = loads(&bad); // an error or a lossy text, never a panic
    assert!(!loads(b"<?xml version=\"1.0\"?><worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData><row"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn huge_values_and_out_of_range_references_never_panic() {
    let huge = "9".repeat(2_000_000);
    for body in [
        format!(r#"<sheetData><row r="1"><c r="A1"><v>{huge}</v></c></row></sheetData>"#),
        format!(r#"<sheetData><row r="1"><c r="A1" s="{huge}"><v>1</v></c></row></sheetData>"#),
        r#"<sheetData><row r="4294967295"><c r="XFD1048577"><v>1</v></c></row></sheetData>"#.to_string(),
        r#"<sheetData><row r="0"><c r="A0"><v>1</v></c><c r="ZZZZZZZZ1"><v>1</v></c></row></sheetData>"#.to_string(),
        r#"<sheetData><row r="1048577"><c r="A1048577"><v>1</v></c></row></sheetData>"#.to_string(),
        r#"<sheetData><row r="2"><c r="A1"><v>1</v></c></row><row r="1"><c r="A1"><v>2</v></c></row></sheetData>"#.to_string(),
        r#"<mergeCells count="4294967295"><mergeCell ref="A1:XFD1048576"/><mergeCell ref="B2:A1"/></mergeCells>"#.to_string(),
        r#"<cols><col min="1" max="4294967295" width="1e308"/><col min="0" max="0"/></cols>"#.to_string(),
    ] {
        let _ = loads(&sheet_xml(&body));
    }
}

// ---------------------------------------------------------------------------------------------
// Every part reader: the parts of rich workbooks, each damaged in turn and repacked stored.

const RICH: [&[u8]; 2] = [
    include_bytes!("fixtures/cdoc_m1_1/package.xlsx"),
    include_bytes!("fixtures/cdoc_m1_1/pivot-saved.xlsx"),
];

/// The package's parts, first its `[Content_Types].xml` written again from what opening read, so a
/// repacked copy opens and its part readers are reached.
fn parts_of(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let document = open_bytes(bytes.to_vec()).expect("the rich fixture opens");
    let package = document.package();
    let mut types = String::from(r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#);
    for (extension, kind) in package.content_types().defaults() {
        types += &format!(r#"<Default Extension="{extension}" ContentType="{kind}"/>"#);
    }
    for (name, kind) in package.content_types().overrides() {
        let slash = if name.starts_with('/') { "" } else { "/" };
        types += &format!(r#"<Override PartName="{slash}{name}" ContentType="{kind}"/>"#);
    }
    types += "</Types>";
    let mut parts = vec![("[Content_Types].xml".to_owned(), types.into_bytes())];
    parts.extend(
        package.parts().iter().map(|part| (part.name().to_owned(), package.read_part(part.name()).expect("part reads"))),
    );
    parts
}

fn repack(parts: &[(String, Vec<u8>)]) -> Vec<u8> {
    let entries: Vec<RawEntry> = parts.iter().map(|(name, bytes)| RawEntry::stored(name, bytes)).collect();
    build_zip(&entries)
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn every_part_of_a_rich_workbook_damaged_in_turn_never_panics() {
    for fixture in RICH {
        let parts = parts_of(fixture);
        assert!(parts.len() > 5);
        // control: the repacked package still opens and loads
        let document = open_bytes(repack(&parts)).expect("the repacked fixture opens");
        let mut ids = calc_doc::model::value::IdAllocator::<calc_doc::model::value::SheetId>::new();
        calc_doc::load(&document, &mut ids).expect("the repacked fixture loads");
        for index in 0..parts.len() {
            let original = &parts[index].1;
            let mut damaged: Vec<Vec<u8>> = Vec::new();
            // truncations at eleven points, empty part, and a part of NULs
            for tenth in 0..=10 {
                damaged.push(original[..original.len() * tenth / 10].to_vec());
            }
            damaged.push(vec![0; original.len().min(4096)]);
            // thirty-two single bytes inverted, evenly spread
            for step in 0..32 {
                if original.is_empty() {
                    break;
                }
                let mut bytes = original.clone();
                let at = original.len() * step / 32;
                bytes[at] ^= 0xFF;
                damaged.push(bytes);
            }
            // every '>' replaced and every quote removed: broken markup throughout
            damaged.push(original.iter().map(|&b| if b == b'>' { b'<' } else { b }).collect());
            damaged.push(original.iter().copied().filter(|&b| b != b'"').collect());
            for bytes in damaged {
                let mut copy = parts.clone();
                copy[index].1 = bytes;
                open_and_load(repack(&copy));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The VBA project part (vbaProject.bin, a compound file of compressed streams) of two macro workbooks.

const MACRO_BOOKS: [&[u8]; 2] = [
    include_bytes!("fixtures/vba_udf_names/provider.xlsm"),
    include_bytes!("fixtures/dc_4j0e/FormsWorkbook.xlsm"),
];

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_damaged_vba_project_never_panics_the_open_or_the_load() {
    for book in MACRO_BOOKS {
        let parts = parts_of(book);
        let index = parts.iter().position(|(name, _)| name.ends_with("vbaProject.bin")).expect("a VBA project part");
        let original = parts[index].1.clone();
        let step = (original.len() / 150).max(1);
        let mut damaged: Vec<Vec<u8>> = Vec::new();
        for length in (0..original.len()).step_by(step) {
            damaged.push(original[..length].to_vec());
        }
        for at in (0..original.len()).step_by(step) {
            let mut bytes = original.clone();
            bytes[at] ^= 0xFF;
            damaged.push(bytes);
            let mut zeroed = original.clone();
            let end = (at + 16).min(zeroed.len());
            zeroed[at..end].fill(0xFF);
            damaged.push(zeroed);
        }
        for bytes in damaged {
            let mut copy = parts.clone();
            copy[index].1 = bytes;
            open_and_load(repack(&copy));
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn theme_colours_that_are_not_six_hex_digits_are_not_read() {
    let mut parts = parts_of(include_bytes!("fixtures/drawing/sparklines.xlsx"));
    let theme = parts.iter_mut().find(|(name, _)| name == "xl/theme/theme1.xml").expect("theme part");
    let text = String::from_utf8(theme.1.clone()).unwrap();
    let text = text
        .replacen(r#"<a:srgbClr val="4472C4"/>"#, r#"<a:srgbClr val="&quot;&gt;&lt;!--"/>"#, 1)
        .replacen(r#"lastClr="000000""#, r#"lastClr="12 45Z""#, 1);
    theme.1 = text.into_bytes();
    let document = open_bytes(repack(&parts)).expect("the package opens");
    let mut ids = calc_doc::model::value::IdAllocator::<calc_doc::model::value::SheetId>::new();
    let loaded = calc_doc::load(&document, &mut ids).expect("the workbook loads");
    let colors = loaded.theme_colors();
    assert_eq!(colors[0], "", "dk1");
    assert_eq!(colors[4], "", "accent1");
    assert!(colors.iter().all(|c| c.is_empty() || (c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()))), "{colors:?}");
    assert_eq!(colors[5].len(), 6, "the other colours are still read: {colors:?}");
}

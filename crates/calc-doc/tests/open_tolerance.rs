//! Workbooks that other programs write in ways Excel does not, but that say what they mean: ZIP64
//! records, wide data descriptors, `\` in entry names, date cells, cells without a value, rows and
//! cells without an address, formats given as alternatives. Each opens, and what is saved is the usual form.

mod cdoc_m1_1_support;

use calc_doc::model::value::{CellKey, IdAllocator, SheetId};
use calc_doc::{LoadedWorkbook, MemorySource, OpenError, OpenPolicy, OpenedDocument, SavePolicy};
use cdoc_m1_1_support::crc32;
use std::sync::Arc;

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const CONTENT_TYPES: &str = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>"#;
const ROOT: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
const RELATIONSHIPS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
const PLAIN: &str = r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="14" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>"#;

/// The parts of a workbook with one sheet of these rows and these cell formats.
fn parts(rows: &str, formats: &str) -> Vec<(&'static str, String)> {
    vec![
        ("[Content_Types].xml", CONTENT_TYPES.to_owned()),
        ("_rels/.rels", ROOT.to_owned()),
        ("xl/workbook.xml", format!(r#"<workbook xmlns="{MAIN}" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#)),
        ("xl/_rels/workbook.xml.rels", RELATIONSHIPS.to_owned()),
        ("xl/styles.xml", format!(r#"<styleSheet xmlns="{MAIN}"><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2">{formats}</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#)),
        ("xl/worksheets/sheet1.xml", format!(r#"<worksheet xmlns="{MAIN}"><sheetData>{rows}</sheetData></worksheet>"#)),
    ]
}

fn try_open(bytes: Vec<u8>) -> Result<OpenedDocument, OpenError> {
    calc_doc::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default())
}

fn load(document: &OpenedDocument) -> LoadedWorkbook {
    calc_doc::load(document, &mut IdAllocator::<SheetId>::new()).expect("loads")
}

fn workbook(rows: &str) -> Vec<u8> {
    archive(&parts(rows, PLAIN))
}

fn archive(parts: &[(&str, String)]) -> Vec<u8> {
    let parts: Vec<(&str, &[u8])> = parts.iter().map(|(name, content)| (*name, content.as_bytes())).collect();
    calc_doc::new_archive(&parts).unwrap()
}

fn cell(loaded: &LoadedWorkbook, row: u32, column: u32) -> String {
    let sheet = loaded.model().sheets()[0].id();
    format!("{:?}", loaded.model().cell(CellKey::new(sheet, row, column).unwrap()))
}

fn saved(document: &OpenedDocument) -> Vec<u8> {
    let plan = calc_doc::prepare_save(&document.snapshot(), &SavePolicy::default()).unwrap();
    let mut out: Vec<u8> = Vec::new();
    calc_doc::write(plan, &mut out).unwrap();
    out
}

/// How [`written`] departs from a plain archive.
#[derive(Clone, Copy, Default)]
struct Form {
    backslashes: bool,
    /// Sizes and offsets in ZIP64 extra fields, and a ZIP64 end record.
    zip64: bool,
    /// A data descriptor after each entry whose sizes have 8 bytes.
    wide_descriptor: bool,
    /// Flags only the local header has.
    local_flags: u16,
    /// Added to the CRC in the local header.
    local_crc: u32,
}

/// The parts stored one after another in the given form (APPNOTE.TXT 4.3 and 4.5.3).
fn written(parts: &[(&str, String)], form: Form) -> Vec<u8> {
    fn put(out: &mut Vec<u8>, fields: &[u64], width: usize) {
        for field in fields {
            out.extend_from_slice(&field.to_le_bytes()[..width]);
        }
    }
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, content) in parts {
        let name = if form.backslashes { name.replace('/', "\\") } else { (*name).to_owned() };
        let (name, content) = (name.as_bytes(), content.as_bytes());
        let (offset, size, crc) = (out.len() as u64, content.len() as u64, u64::from(crc32(content)));
        let flags = if form.wide_descriptor { 8 } else { 0 };
        let shown = if form.zip64 { u64::from(u32::MAX) } else { size };
        let extra = |values: &[u64]| {
            let mut extra = Vec::new();
            if form.zip64 {
                put(&mut extra, &[1, values.len() as u64 * 8], 2);
                put(&mut extra, values, 8);
            }
            extra
        };
        let local = extra(&[size, size]);
        put(&mut out, &[0x0403_4b50], 4);
        put(&mut out, &[45, flags | u64::from(form.local_flags), 0, 0, 0x21], 2);
        let of_local = if form.wide_descriptor { [0; 3] } else { [crc + u64::from(form.local_crc), shown, shown] };
        put(&mut out, &of_local, 4);
        put(&mut out, &[name.len() as u64, local.len() as u64], 2);
        out.extend_from_slice(name);
        out.extend_from_slice(&local);
        out.extend_from_slice(content);
        if form.wide_descriptor {
            put(&mut out, &[0x0807_4b50, crc], 4);
            put(&mut out, &[size, size], 8);
        }
        let central = extra(&[size, size, offset]);
        put(&mut directory, &[0x0201_4b50], 4);
        put(&mut directory, &[45, 45, flags, 0, 0, 0x21], 2);
        put(&mut directory, &[crc, shown, shown], 4);
        put(&mut directory, &[name.len() as u64, central.len() as u64, 0, 0, 0], 2);
        put(&mut directory, &[0, if form.zip64 { u64::from(u32::MAX) } else { offset }], 4);
        directory.extend_from_slice(name);
        directory.extend_from_slice(&central);
    }
    let (start, size, count) = (out.len() as u64, directory.len() as u64, parts.len() as u64);
    out.extend_from_slice(&directory);
    if form.zip64 {
        let end = out.len() as u64;
        put(&mut out, &[0x0606_4b50], 4);
        put(&mut out, &[44], 8);
        put(&mut out, &[45, 45], 2);
        put(&mut out, &[0, 0], 4);
        put(&mut out, &[count, count, size, start], 8);
        put(&mut out, &[0x0706_4b50, 0], 4);
        put(&mut out, &[end], 8);
        put(&mut out, &[1], 4);
    }
    put(&mut out, &[0x0605_4b50], 4);
    if form.zip64 {
        put(&mut out, &[0, 0, 0xFFFF, 0xFFFF], 2);
        put(&mut out, &[u64::from(u32::MAX); 2], 4);
    } else {
        put(&mut out, &[0, 0, count, count], 2);
        put(&mut out, &[size, start], 4);
    }
    put(&mut out, &[0], 2);
    out
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn archives_in_other_forms_open_and_are_saved_in_the_usual_one() {
    let mut parts = parts(r#"<row r="1"><c r="A1"><v>42.5</v></c></row>"#, PLAIN);
    // Names are the same in any case; a writer of `\` spelled these so.
    parts[0].0 = "[content_types].xml";
    parts[4].0 = "xl/STYLES.xml";
    let plain = Form::default();
    for (what, form) in [
        ("a plain one", plain),
        ("backslashes", Form { backslashes: true, ..plain }),
        ("ZIP64", Form { zip64: true, ..plain }),
        ("a wide data descriptor", Form { wide_descriptor: true, ..plain }),
        ("ZIP64 with a data descriptor", Form { zip64: true, wide_descriptor: true, ..plain }),
        ("the UTF-8 flag and a compression level in the local header only", Form { local_flags: 0x806, ..plain }),
    ] {
        let document = try_open(written(&parts, form)).unwrap_or_else(|why| panic!("{what}: {why}"));
        assert!(cell(&load(&document), 1, 1).contains("42.5"), "{what}");
        let names: Vec<&str> = document.package().parts().iter().map(|part| part.name()).collect();
        assert!(names.contains(&"xl/worksheets/sheet1.xml") && names.contains(&"xl/styles.xml"), "{what}: {names:?}");
        let out = saved(&document);
        let has = |signature: u32| out.windows(4).any(|bytes| bytes == signature.to_le_bytes());
        assert!(!has(0x0606_4b50) && !has(0x0706_4b50) && !has(0x0807_4b50), "{what}: a usual archive");
        assert!(cell(&load(&try_open(out).unwrap()), 1, 1).contains("42.5"), "{what}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn archives_that_contradict_themselves_stay_refused() {
    let parts = parts("", PLAIN);
    let plain = Form::default();
    for form in [
        // An encrypted entry, and a CRC, that only the local header claims.
        Form { local_flags: 1, ..plain },
        Form { local_crc: 1, ..plain },
    ] {
        assert!(matches!(try_open(written(&parts, form)), Err(OpenError::MalformedArchive { .. })));
    }
    let mut zip64 = written(&parts, Form { zip64: true, ..plain });
    let locator = zip64.len() - 22 - 20;
    zip64[locator + 8] ^= 1;
    assert_eq!(try_open(zip64).err(), Some(OpenError::Zip64Archive));
    let mut twice = parts;
    twice.push(("xl\\Workbook.xml", String::new()));
    assert!(matches!(try_open(written(&twice, plain)), Err(OpenError::DuplicateEntryName { .. })));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cells_other_programs_write_are_read_and_kept() {
    let row = concat!(
        r#"<row r="1"><c r="A1" t="str"><v>text</v></c><c r="B1" s="1" t="d"><v>2012-03-04T12:00:00</v></c>"#,
        r#"<c r="C1" t="s"/><c r="D1" t="b"/><c r="E1" t="e"/><c r="F1" t="str"/><c r="G1" t="n"><v></v></c><c r="H1" t="s"><v/></c>"#,
        r#"<c r="I1" s="1" t="d"><f>B1+1</f><v>2012-03-05</v></c><c r="J1"><v>9</v></c></row>"#
    );
    let document = try_open(workbook(row)).unwrap();
    let loaded = load(&document);
    assert!(cell(&loaded, 1, 1).contains("[116, 101, 120, 116]"), "{}", cell(&loaded, 1, 1));
    assert!(cell(&loaded, 1, 2).contains("40972.5"), "{}", cell(&loaded, 1, 2));
    let blank = cell(&loaded, 1, 11);
    for column in 3..=8 {
        assert_eq!(cell(&loaded, 1, column), blank, "column {column}");
    }
    assert!(cell(&loaded, 1, 10).contains('9'));
    let sheet = try_open(saved(&document)).unwrap().package().read_part("xl/worksheets/sheet1.xml").unwrap();
    assert!(String::from_utf8(sheet).unwrap().contains(row), "cells no one changed are as they were");
    for text in ["2012-02-30", "yesterday"] {
        let document = try_open(workbook(&format!(r#"<row r="1"><c r="A1" t="d"><v>{text}</v></c></row>"#))).unwrap();
        assert!(calc_doc::load(&document, &mut IdAllocator::<SheetId>::new()).is_err(), "{text}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rich_text_in_rows_and_cells_without_an_address_is_kept() {
    let rich = |text: &str| format!(r#"<c t="inlineStr"><is><r><rPr><b/></rPr><t>{text}</t></r></is></c>"#);
    let rows = format!(r#"<row>{}<c r="D1"><v>1</v></c>{}</row><row r="4"/><row>{}</row>"#, rich("one"), rich("two"), rich("three"));
    let loaded = load(&try_open(workbook(&rows)).unwrap());
    for (row, column, letter) in [(1, 1, "111"), (1, 5, "116"), (5, 1, "116")] {
        let shown = cell(&loaded, row, column);
        assert!(shown.contains(&format!("[{letter}, ")), "row {row} column {column}: {shown}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_format_given_as_an_alternative_is_the_fallback_one() {
    let formats = r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice xmlns:own="http://example.com/own" Requires="own"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0" own:a="1"/></mc:Choice><mc:Fallback><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></mc:Fallback></mc:AlternateContent><xf numFmtId="14" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>"#;
    let rows = r#"<row r="1"><c r="A1" s="1"><v>5</v></c></row>"#;
    let document = try_open(archive(&parts(rows, formats))).unwrap();
    assert!(cell(&load(&document), 1, 1).contains('5'));
    let styles = try_open(saved(&document)).unwrap().package().read_part("xl/styles.xml").unwrap();
    assert!(String::from_utf8(styles).unwrap().contains(PLAIN));
}

/// Excel 16.0.20729.20116 opens each of these without a word (26 Dec 2026, files of other libraries' tests), and the
/// workbook is loaded, and saved after a change, as the one Excel reads in it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forms_excel_opens_are_read_as_it_reads_them() {
    let rows = concat!(
        r#"<row r="1"><c r="1_1"><v>7</v></c><c r="4_1" t="str"><v>two</v></c></row>"#,
        r#"<row r="2"><c r="A" t="e"><f aca="false"></f><v>#N/A</v></c><c r="B"><f>A1+1</f><v>8</v></c></row>"#,
        r#"<row r="3"><c r="A3" t="inlineStr"><v>1.0</v><is><t>1.</t></is></c></row>"#,
    );
    let mut files = parts(rows, PLAIN);
    files.retain(|(name, _)| *name != "xl/styles.xml");
    for (name, content) in &mut files {
        match *name {
            "[Content_Types].xml" => {
                *content = content.replace(r#"<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#, "");
            }
            "xl/workbook.xml" => *content = content.replace(r#"name="Sheet1""#, r#"name="Sheet1" state="show""#),
            _ => {}
        }
    }
    let loaded = load(&try_open(archive(&files)).unwrap());
    let shown: Vec<String> = [(1, 1), (1, 2), (2, 1), (2, 2), (3, 1)].map(|(row, column)| cell(&loaded, row, column)).into();
    for (shown, expected) in shown.iter().zip(["7", "[116, 119, 111]", "NA", "Formula", "[49, 46]"]) {
        assert!(shown.contains(expected), "{expected}: {shown}");
    }
    let sheet = loaded.model().sheets()[0].id();
    let model = loaded.model().clone();
    let plan = calc_doc::prepare_save(&loaded.snapshot_with_results(&model, Default::default(), Default::default()), &SavePolicy::default()).unwrap();
    let mut bytes: Vec<u8> = Vec::new();
    calc_doc::write(plan, &mut bytes).unwrap();
    let again = try_open(bytes).unwrap();
    assert!(again.package().part("xl/styles.xml").is_none());
    let xml = String::from_utf8(again.package().read_part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    for expected in [r#"r="A1""#, r#"r="B1""#, r#"<c r="A2" t="e"><v>#N/A</v></c>"#, r#"r="B2""#, r#"<c r="A3" t="inlineStr"><is><t>1.</t></is></c>"#] {
        assert!(xml.contains(expected), "{expected}: {xml}");
    }
    assert_eq!(loaded.model().sheets()[0].id(), sheet);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forms_excel_repairs_or_refuses_stay_refused() {
    for cells in [
        r#"<c r="XFE1"><v>7</v></c>"#,
        r#"<c r="A1" s=""><v>7</v></c>"#,
        r#"<c r="A1" s="9"><v>7</v></c>"#,
        r#"<c r="A1" t="b"><v>FALSE</v></c>"#,
        r##"<c r="A1" t="e"><v>#FOO!</v></c>"##,
        r#"<c r="A1"><v>1</v></c><c r="A1"><v>1</v></c>"#,
        r#"<c r="A1" t="inlineStr"><f>1+1</f><v>2</v></c>"#,
        r#"<c r="A1"><f t="shared" ref="A1:A2" si="4294967296">1+1</f><v>2</v></c>"#,
    ] {
        let document = try_open(workbook(&format!(r#"<row r="1">{cells}</row>"#))).unwrap();
        assert!(calc_doc::load(&document, &mut IdAllocator::<SheetId>::new()).is_err(), "{cells}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_part_in_latin_1_and_a_relationship_without_an_id_are_read() {
    let mut files: Vec<(&str, Vec<u8>)> = parts("", PLAIN).into_iter().map(|(name, content)| (name, content.into_bytes())).collect();
    for (name, content) in &mut files {
        match *name {
            "xl/worksheets/sheet1.xml" => {
                *content = format!(r#"<?xml version="1.0" encoding="ISO-8859-1"?><worksheet xmlns="{MAIN}"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>S"#).into_bytes();
                content.push(0xE9);
                content.extend_from_slice(b"rie</t></is></c></row></sheetData></worksheet>");
            }
            "xl/_rels/workbook.xml.rels" => {
                let text = String::from_utf8(content.clone()).unwrap();
                *content = text.replace("</Relationships>", r#"<Relationship Type="urn:nothing" TargetMode="External"/></Relationships>"#).into_bytes();
            }
            _ => {}
        }
    }
    let files: Vec<(&str, &[u8])> = files.iter().map(|(name, content)| (*name, content.as_slice())).collect();
    let loaded = load(&try_open(calc_doc::new_archive(&files).unwrap()).unwrap());
    assert!(cell(&loaded, 1, 1).contains("[83, 233, 114, 105, 101]"), "{}", cell(&loaded, 1, 1));
}

//! Change source streams in an existing test project. This creates synthetic
//! source-ingestion controls, never a new Excel observation or a captured answer.
use super::support;
use std::{
    io::{Cursor, Read, Write},
    sync::Arc,
};

pub fn replace_sources(bytes: &[u8], sources: &[(&str, &str)]) -> Vec<u8> {
    replace_project(bytes, sources, None, &[])
}

/// The class module `module` made a UserForm (designer) with the code `source` and the designer
/// stream `f` (its storage `/<module>/f`, as the VBE writes it).
#[allow(dead_code)]
pub fn replace_with_designer(bytes: &[u8], module: &str, source: &str, f: &[u8]) -> Vec<u8> {
    replace_project(
        bytes,
        &[(module, source)],
        Some((&format!("Class={module}"), &format!("BaseClass={module}"))),
        &[(&format!("{module}/f"), f)],
    )
}

/// Other code, and other streams of the forms' designer storages (`UserForm1/f`).
#[allow(dead_code)]
pub fn replace_with_streams(bytes: &[u8], sources: &[(&str, &str)], streams: &[(&str, &[u8])]) -> Vec<u8> {
    replace_project(bytes, sources, None, streams)
}

/// A fresh namespace-edit control with the exact supplied project binary. The
/// original captured package has rich metadata whose sheet rename is refused.
/// This authors an empty sheet, without changing or filtering any VBA module.
#[allow(dead_code)]
pub fn minimal_control(bytes: &[u8]) -> Vec<u8> {
    let binary = support::d1::part(bytes, "xl/vbaProject.bin").unwrap();
    let parts: &[(&str, &[u8])] = &[
        ("[Content_Types].xml", br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.ms-excel.sheet.macroEnabled.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/vbaProject.bin" ContentType="application/vnd.ms-office.vbaProject"/></Types>"#),
        ("_rels/.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="book" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#),
        ("xl/workbook.xml", br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><workbookPr codeName="ThisWorkbook"/><sheets><sheet name="Cases" sheetId="1" r:id="sheet"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="sheet" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="vba" Type="http://schemas.microsoft.com/office/2006/relationships/vbaProject" Target="vbaProject.bin"/></Relationships>"#),
        ("xl/worksheets/sheet1.xml", br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetPr codeName="Sheet1"/><sheetData/></worksheet>"#),
        ("xl/vbaProject.bin", &binary),
    ];
    support::build_zip(
        &parts
            .iter()
            .map(|(name, data)| support::RawEntry::stored(name, data))
            .collect::<Vec<_>>(),
    )
}

#[allow(dead_code)]
pub fn replace_project_declaration(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
    replace_project(bytes, &[], Some((from, to)), &[])
}

fn replace_project(
    bytes: &[u8],
    sources: &[(&str, &str)],
    declaration: Option<(&str, &str)>,
    streams: &[(&str, &[u8])],
) -> Vec<u8> {
    let source = Arc::new(calc_doc::MemorySource::new(bytes.to_vec()));
    let document = calc_doc::open(source, &Default::default()).unwrap();
    let loaded = calc_doc::load(&document, &mut Default::default()).unwrap();
    // calc-doc hands over the part; CalcVBA's reader names each module's stream and offset.
    let part = loaded.vba_project(&Default::default()).unwrap().unwrap();
    let project = calc_vba::read_office_project(&part.bytes).unwrap();
    let mut compound = cfb::CompoundFile::open(Cursor::new(part.bytes.clone())).unwrap();
    for (name, text) in sources {
        let module = project
            .modules()
            .iter()
            .find(|module| module.name == *name)
            .unwrap();
        let path = format!("/VBA/{}", module.stream_name);
        let mut bytes = Vec::new();
        compound
            .open_stream(&path)
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        bytes.truncate(module.source_offset);
        // A replacement that names no VB_Name keeps the module's own Attribute lines, as the
        // VBE saves every module with them (CalcVBA's reader requires VB_Name to match the
        // directory); one that names a VB_Name is written as given, to test identity checks.
        let text = if text.contains("Attribute VB_Name") {
            (*text).to_owned()
        } else {
            let attributes: String = module
                .source
                .lines()
                .filter(|line| {
                    line.trim_start()
                        .to_ascii_lowercase()
                        .starts_with("attribute ")
                })
                .map(|line| format!("{line}\r\n"))
                .collect();
            attributes + text
        };
        bytes.extend(calc_doc::compress_vba_stream(text.as_bytes()).expect("compressible"));
        compound
            .create_stream(&path)
            .unwrap()
            .write_all(&bytes)
            .unwrap();
    }
    if let Some((from, to)) = declaration {
        let mut text = String::new();
        compound
            .open_stream("/PROJECT")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert!(text.contains(from), "test declaration is present");
        compound
            .create_stream("/PROJECT")
            .unwrap()
            .write_all(text.replace(from, to).as_bytes())
            .unwrap();
    }
    for (path, data) in streams {
        let storage = format!("/{}", path.rsplit_once('/').unwrap().0);
        if !compound.is_storage(&storage) {
            compound.create_storage(&storage).unwrap();
        }
        compound
            .create_stream(format!("/{path}"))
            .unwrap()
            .write_all(data)
            .unwrap();
    }
    let binary = compound.into_inner().into_inner();
    let entries = support::parse_zip(bytes)
        .entries
        .iter()
        .map(|entry| {
            let content = if entry.name == part.part {
                binary.clone()
            } else {
                match entry.method {
                    0 => entry.payload(bytes).to_vec(),
                    8 => miniz_oxide::inflate::decompress_to_vec(entry.payload(bytes)).unwrap(),
                    _ => panic!("unsupported test package compression"), // ubs:ignore[rust.ownership.panic-macro] An unknown authored fixture encoding must fail its test.
                }
            };
            support::RawEntry::stored(&entry.name, &content)
        })
        .collect::<Vec<_>>();
    support::build_zip(&entries)
}

//! Strict Open XML workbooks (ISO/IEC 29500-1): they open, and a save writes the transitional
//! package they stand for.

use calc_doc::model::value::{CellKey, IdAllocator, SheetId};
use calc_doc::{LoadedWorkbook, MemorySource, OpenPolicy, OpenedDocument, SavePolicy, XmlEvent};
use std::sync::Arc;

const DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const CONTENT_TYPES: &str = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/xl/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/><Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/></Types>"#;
const ROOT: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument" Target="xl/workbook.xml"/><Relationship Id="rId2" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/extendedProperties" Target="docProps/app.xml"/></Relationships>"#;
const APP: &str = r#"<Properties xmlns="http://purl.oclc.org/ooxml/officeDocument/extendedProperties" xmlns:vt="http://purl.oclc.org/ooxml/officeDocument/docPropsVTypes"><Company>Strict and sons</Company></Properties>"#;
const RELATIONSHIPS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/styles" Target="styles.xml"/><Relationship Id="rId3" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/theme" Target="theme/theme1.xml"/><Relationship Id="rId4" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/customXml" Target="../customXml/item1.xml"/></Relationships>"#;
const STYLES: &str = r#"<styleSheet xmlns="http://purl.oclc.org/ooxml/spreadsheetml/main"><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="14" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#;
const SHEET: &str = r#"<worksheet xmlns="http://purl.oclc.org/ooxml/spreadsheetml/main"><sheetData><row r="1"><c r="A1" s="1" t="d"><v>2012-03-04T12:00:00</v></c><c r="B1" s="1" t="d"><f>A1+1</f><v>2012-03-05T12:00:00</v></c><c r="C1" t="inlineStr"><is><t>http://purl.oclc.org/ooxml/spreadsheetml/main</t></is></c></row></sheetData></worksheet>"#;
/// The user's own document, which only happens to use a strict vocabulary.
const ITEM: &str = r#"<own xmlns="http://purl.oclc.org/ooxml/spreadsheetml/main" share="50%"/>"#;

fn theme() -> String {
    let colors: String = ["dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"]
        .iter()
        .map(|name| format!(r#"<a:{name}><a:srgbClr val="102030"/></a:{name}>"#))
        .collect();
    let font = r#"<a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/>"#;
    let fill = r#"<a:solidFill><a:schemeClr val="phClr"><a:tint val="50%"/></a:schemeClr></a:solidFill>"#.repeat(3);
    let line = r#"<a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>"#.repeat(3);
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    format!(
        r#"<a:theme xmlns:a="http://purl.oclc.org/ooxml/drawingml/main" name="Own"><a:themeElements><a:clrScheme name="Own">{colors}</a:clrScheme><a:fontScheme name="Own"><a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme><a:fmtScheme name="Own"><a:fillStyleLst>{fill}</a:fillStyleLst><a:lnStyleLst>{line}</a:lnStyleLst><a:effectStyleLst>{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#
    )
}

fn strict(date1904: &str) -> Vec<u8> {
    let workbook = format!(
        r#"<workbook xmlns="http://purl.oclc.org/ooxml/spreadsheetml/main" xmlns:r="http://purl.oclc.org/ooxml/officeDocument/relationships" conformance="strict"><workbookPr{date1904}/><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#
    );
    let theme = theme();
    let parts: Vec<(&str, String)> = [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT),
        ("docProps/app.xml", APP),
        ("xl/workbook.xml", &workbook),
        ("xl/_rels/workbook.xml.rels", RELATIONSHIPS),
        ("xl/styles.xml", STYLES),
        ("xl/theme/theme1.xml", &theme),
        ("xl/worksheets/sheet1.xml", SHEET),
        ("customXml/item1.xml", ITEM),
    ]
    .iter()
    .map(|(name, content)| (*name, format!("{DECLARATION}{content}")))
    .collect();
    let parts: Vec<(&str, &[u8])> = parts.iter().map(|(name, content)| (*name, content.as_bytes())).collect();
    calc_doc::new_archive(&parts).unwrap()
}

fn open(bytes: Vec<u8>) -> OpenedDocument {
    let source = MemorySource::new(bytes).named("Strict.xlsx");
    calc_doc::open(Arc::new(source), &OpenPolicy::default()).expect("opens")
}

fn load(document: &OpenedDocument) -> LoadedWorkbook {
    calc_doc::load(document, &mut IdAllocator::<SheetId>::new()).expect("loads")
}

fn cell(loaded: &LoadedWorkbook, column: u32) -> String {
    let sheet = loaded.model().sheets()[0].id();
    format!("{:?}", loaded.model().cell(CellKey::new(sheet, 1, column).unwrap()))
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_strict_workbook_opens_with_its_dates_as_numbers() {
    for (date1904, expected) in [("", "40972.5"), (r#" date1904="0""#, "40972.5"), (r#" date1904="1""#, "39510.5")] {
        let document = open(strict(date1904));
        assert_eq!(document.package().source_name(), Some("Strict.xlsx"));
        let loaded = load(&document);
        assert!(cell(&loaded, 1).contains(expected), "{}", cell(&loaded, 1));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_saved_strict_workbook_is_transitional_throughout() {
    let plan = calc_doc::prepare_save(&open(strict("")).snapshot(), &SavePolicy::default()).unwrap();
    let mut out: Vec<u8> = Vec::new();
    calc_doc::write(plan, &mut out).unwrap();
    let again = open(out);
    let package = again.package();
    for relationships in package.relationships() {
        for item in relationships.items() {
            assert!(item.kind.starts_with("http://schemas.openxmlformats.org/"), "{}", item.kind);
        }
    }
    for part in package.parts() {
        if part.name() == "customXml/item1.xml" || part.name().ends_with(".rels") {
            continue;
        }
        let xml = package.read_xml(part.name()).unwrap();
        let mut reader = xml.reader();
        while let Some(event) = reader.next_event().unwrap() {
            let XmlEvent::Start(element) = event else { continue };
            let namespace = element.name.namespace.as_deref().unwrap_or_default();
            assert!(!namespace.contains("purl.oclc.org"), "{}: {}", part.name(), &*element.name.local);
            assert_eq!(element.attribute("conformance"), None);
            assert!(element.attributes.iter().all(|a| !a.value.ends_with('%')), "{}", part.name());
        }
    }
    let text = |name: &str| String::from_utf8(package.read_part(name).unwrap()).unwrap();
    assert!(text("customXml/item1.xml").ends_with(ITEM), "the user's own document is as it was");
    assert!(text("docProps/app.xml").contains(r#"xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties""#));
    let sheet = text("xl/worksheets/sheet1.xml");
    assert!(sheet.contains(r#"<c r="A1" s="1"><v>40972.5</v></c>"#), "{sheet}");
    assert!(sheet.contains("<f>A1+1</f><v>40973.5</v>"), "{sheet}");
    assert!(sheet.contains("<t>http://purl.oclc.org/ooxml/spreadsheetml/main</t>"), "a text is as it was");
    assert!(cell(&load(&again), 1).contains("40972.5"));
}

//! A new, empty workbook package: what Excel's New Workbook makes, one empty worksheet named
//! `Sheet1`, with an empty shared-string table and the default cell style, so a save of an edited
//! revision has the parts it extends. The archive is written by the save's own writer
//! (`save::new_archive`), each part deflated as a save adds one.
//!
//! [`blank_package`] returns the bytes; the caller opens them as it opens any package
//! ([`crate::open`] over a [`crate::MemorySource`]).

use std::fmt::Write;

const CONTENT_TYPES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
    r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
    r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
    r#"<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
    r#"<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>"#,
    r#"</Types>"#
);

const PACKAGE_RELATIONSHIPS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>"#,
    r#"</Relationships>"#
);

const WORKBOOK: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    r#"<DATEPR/><SHEETS/>"#,
    r#"<calcPr calcId="191029"/>"#,
    // Excel 16.0.20625 writes the compatibility version of a new workbook as 2 (dc-e0vif); a workbook
    // without this extension reads as version 1.
    r#"<extLst><ext uri="{D14903EA-33C4-47F7-8F05-3474C54BE107}" xmlns:xlwcv="http://schemas.microsoft.com/office/spreadsheetml/2024/workbookCompatibilityVersion"><xlwcv:version setVersion="2"/></ext></extLst>"#,
    r#"</workbook>"#
);

const WORKBOOK_RELATIONSHIPS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
    r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>"#,
    r#"</Relationships>"#
);

const WORKSHEET: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<sheetData/>"#,
    r#"</worksheet>"#
);

/// The new workbook's default font, fill, border and cell format.
/// This minimal package has no theme part, so its font colour is automatic.
const STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<fonts count="1"><font><sz val="11"/><color auto="1"/><name val="Calibri"/><family val="2"/><scheme val="minor"/></font></fonts>"#,
    r#"<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>"#,
    r#"<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#,
    r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
    r#"<cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs>"#,
    r#"<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>"#,
    r#"</styleSheet>"#
);

const SHARED_STRINGS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="0" uniqueCount="0"/>"#
);

/// The package of a new workbook with one empty worksheet, `Sheet1`.
pub fn blank_package() -> Vec<u8> {
    blank_package_named("Sheet1")
}

/// The package of a new workbook with one empty worksheet named `sheet`, which the caller has
/// checked is a sheet name Excel accepts (`calc_doc_model::SheetName`).
pub fn blank_package_named(sheet: &str) -> Vec<u8> {
    blank_package_named_in(sheet, false)
}

/// [`blank_package_named`] counting serial dates from 1904 (`workbookPr date1904="1"`) when
/// `date_1904`, as Excel's date system option writes it.
pub fn blank_package_named_in(sheet: &str, date_1904: bool) -> Vec<u8> {
    blank_package_with(sheet, date_1904, None)
}

/// A VBA project a new workbook carries: its `vbaProject.bin` part, and the code names the
/// workbook and its sheet are given so the project's document modules bind to them.
pub(crate) struct Project<'a> {
    pub part: &'a [u8],
    pub workbook_code_name: Option<&'a str>,
    pub sheet_code_name: Option<&'a str>,
    pub ribbon: crate::vba_write::SourceRibbon<'a>,
}

fn escaped(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// A blank Excel workbook with the named worksheets in the given order.
pub fn blank_package_for_sheets(names: &[&str]) -> Result<Vec<u8>, String> {
    blank_package_for_sheets_in(names, false)
}

/// [`blank_package_for_sheets`] counting serial dates from 1904 when `date_1904`.
pub fn blank_package_for_sheets_in(names: &[&str], date_1904: bool) -> Result<Vec<u8>, String> {
    use calc_doc_model::SheetName;
    use calc_doc_model::value::{ExcelText, fold_workbook_name};

    if names.is_empty() {
        return Err("A workbook needs at least one sheet".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for &name in names {
        SheetName::new(ExcelText::from_utf16_code_units(
            name.encode_utf16().collect(),
        ))
        .map_err(|error| format!("Worksheet {name:?}: {error}"))?;
        if !seen.insert(fold_workbook_name(name)) {
            return Err(format!("Duplicate worksheet {name:?}"));
        }
    }
    let sheets = names.iter().map(|&name| (name, None)).collect::<Vec<_>>();
    Ok(blank_package_with_sheets(&sheets, date_1904, None))
}

/// [`blank_package_named_in`], as an .xlsm carrying `project` when there is one: the macro-enabled
/// workbook content type, the project part with its content type and its relationship from the
/// workbook part, and the code names.
pub(crate) fn blank_package_with(
    sheet: &str,
    date_1904: bool,
    project: Option<Project<'_>>,
) -> Vec<u8> {
    let code_name = project.as_ref().and_then(|p| p.sheet_code_name);
    blank_package_with_sheets(&[(sheet, code_name)], date_1904, project)
}

/// The blank workbook with all requested tabs and their optional VBA code names.
pub(crate) fn blank_package_with_sheets(
    sheets: &[(&str, Option<&str>)],
    date_1904: bool,
    project: Option<Project<'_>>,
) -> Vec<u8> {
    let workbook_code_name = project
        .as_ref()
        .and_then(|p| p.workbook_code_name)
        .map(|n| format!(r#" codeName="{}""#, escaped(n)))
        .unwrap_or_default();
    let date = if date_1904 { r#" date1904="1""# } else { "" };
    let workbook_pr = if workbook_code_name.is_empty() && date.is_empty() {
        String::new()
    } else {
        format!("<workbookPr{date}{workbook_code_name}/>")
    };
    let mut content_types = CONTENT_TYPES.trim_end_matches("</Types>").to_owned();
    let mut relationships = WORKBOOK_RELATIONSHIPS
        .trim_end_matches("</Relationships>")
        .to_owned();
    let mut sheet_elements = "<sheets>".to_owned();
    let mut worksheets = Vec::with_capacity(sheets.len());
    for (index, (sheet, code_name)) in sheets.iter().enumerate() {
        let sheet_id = index + 1;
        let rel_id = if index == 0 { 1 } else { index + 4 };
        let path = format!("worksheets/sheet{sheet_id}.xml");
        let _ = write!(
            sheet_elements,
            r#"<sheet name="{}" sheetId="{sheet_id}" r:id="rId{rel_id}"/>"#,
            escaped(sheet),
        );
        if index > 0 {
            let _ = write!(
                content_types,
                r#"<Override PartName="/xl/{path}" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
            );
            let _ = write!(
                relationships,
                r#"<Relationship Id="rId{rel_id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="{path}"/>"#,
            );
        }
        let xml = match code_name {
            Some(code_name) => WORKSHEET.replace(
                "<sheetData/>",
                &format!(
                    r#"<sheetPr codeName="{}"/><sheetData/>"#,
                    escaped(code_name)
                ),
            ),
            None => WORKSHEET.to_owned(),
        };
        worksheets.push((format!("xl/{path}"), xml));
    }
    sheet_elements.push_str("</sheets>");
    let workbook = WORKBOOK
        .replace("<DATEPR/>", &workbook_pr)
        .replace("<SHEETS/>", &sheet_elements);
    if project.is_some() {
        content_types = content_types.replace(
            crate::SpreadsheetFormat::Xlsx.content_type(),
            crate::SpreadsheetFormat::Xlsm.content_type(),
        );
        let _ = write!(
            content_types,
            r#"<Override PartName="/xl/vbaProject.bin" ContentType="{}"/>"#,
            crate::VBA_PROJECT_CONTENT_TYPE,
        );
        let _ = write!(
            relationships,
            r#"<Relationship Id="rId4" Type="{}" Target="vbaProject.bin"/>"#,
            crate::vba::VBA_PROJECT,
        );
    }
    content_types.push_str("</Types>");
    relationships.push_str("</Relationships>");

    let mut package_relationships = std::borrow::Cow::Borrowed(PACKAGE_RELATIONSHIPS);
    let mut ribbon_parts = Vec::new();
    if let Some(project) = &project {
        let definitions = [
            (project.ribbon.office_2007, crate::ribbon::REL_2006, "customUI/customUI.xml"),
            (project.ribbon.office_2010, crate::ribbon::REL_2007, "customUI/customUI14.xml"),
            (project.ribbon.saved_toolbar, crate::ribbon::REL_QUICK_ACCESS, "userCustomization/customUI.xml"),
        ];
        for (index, (bytes, relationship, path)) in definitions.into_iter().enumerate() {
            if let Some(bytes) = bytes {
                let xml = package_relationships.to_mut();
                let end = xml.len() - "</Relationships>".len();
                let id = index + 10;
                xml.insert_str(end, &format!(
                    r#"<Relationship Id="rId{id}" Type="{relationship}" Target="{path}"/>"#
                ));
                ribbon_parts.push((path, bytes));
            }
        }
    }
    let mut parts = vec![
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", package_relationships.as_bytes()),
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/_rels/workbook.xml.rels", relationships.as_bytes()),
    ];
    parts.extend(
        worksheets
            .iter()
            .map(|(path, xml)| (path.as_str(), xml.as_bytes())),
    );
    parts.push(("xl/styles.xml", STYLES.as_bytes()));
    parts.push(("xl/sharedStrings.xml", SHARED_STRINGS.as_bytes()));
    parts.extend(ribbon_parts);
    if let Some(project) = project {
        parts.push(("xl/vbaProject.bin", project.part));
    }
    crate::save::new_archive(&parts).expect("blank workbook parts fit in a ZIP archive")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MemorySource, OpenPolicy, load, open};
    use calc_doc_model::value::{IdAllocator, SheetId};
    use std::sync::Arc;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_blank_package_opens_with_one_empty_sheet() {
        let source = Arc::new(MemorySource::new(blank_package()));
        let document = open(source, &OpenPolicy::default()).expect("the blank package opens");
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let loaded = load(&document, &mut ids).expect("its workbook loads");
        assert!(loaded.styles().fonts[0].color.as_ref().unwrap().auto);
        assert!(loaded.theme_colors().is_empty());
        let sheets = loaded.model().sheets();
        assert_eq!(sheets.len(), 1);
        assert_eq!(sheets[0].name().text().to_string_lossy(), "Sheet1");
        let cells = loaded
            .model()
            .sheet_cells(sheets[0].id())
            .expect("the sheet is in the model");
        assert_eq!(cells.count(), 0);
    }

    /// Excel 16.0.20625 (Workbooks.Add reports CompatibilityVersion 2; dc-e0vif): a new workbook is version 2, so
    /// LEN, MID, FIND, SEARCH and REPLACE count a surrogate pair once. A package with no setVersion extension is 1.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_new_workbook_is_compatibility_version_2_dc_e0vif() {
        for bytes in [
            blank_package(),
            blank_package_named_in("Data", true),
            blank_package_for_sheets(&["One", "Two"]).unwrap(),
        ] {
            let document =
                open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default()).unwrap();
            let mut ids: IdAllocator<SheetId> = IdAllocator::new();
            let loaded = load(&document, &mut ids).unwrap();
            assert_eq!(loaded.compatibility_version(), 2);
        }
    }
}

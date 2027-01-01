//! What a save has to keep, and what it once lost: names of sheets that carry other programs' attributes, namespace
//! prefixes, protection in binary workbooks, chart ranges after two changes, strict dates, shared pictures, links.
#![allow(non_snake_case)]

use super::round_trip::{package_with_part_from, package_with_parts_from, part_text};
use calc_host::value::{CellKey, GridArea, SheetId};
use calc_host::{
    Axis, AxisChange, AxisEdit, CellEdit, CellInput, CustomProperty, EditRangeTo, FiniteNumber, HostOptions, HostSession, MemorySource, OpenPolicy, PropertyKind, ProtectSheet,
    RangePassword, SaveFormat, SavePolicy, SheetChange, SkinIntent, WorkbookCommand,
};
use std::sync::Arc;

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const SHEET: &str = "xl/worksheets/sheet1.xml";
const WORKBOOK: &str = "xl/workbook.xml";
const BINARY: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsb");

fn try_open(bytes: &[u8]) -> Result<HostSession, String> {
    HostSession::open(Arc::new(MemorySource::new(bytes.to_vec())), &OpenPolicy::default(), HostOptions::default())
        .map_err(|error| format!("{error:?}"))
}

fn open(bytes: &[u8]) -> HostSession {
    try_open(bytes).expect("it opens")
}

fn three_sheets() -> Vec<u8> {
    calc_doc::blank_package_for_sheets(&["First", "Second", "Third"]).unwrap()
}

/// `package` with `from` in `part` replaced by `to`.
fn with(package: &[u8], part: &str, from: &str, to: &str) -> Vec<u8> {
    package_with_part_from(package, part, |xml| {
        assert!(xml.contains(from), "{part} has no {from}: {xml}");
        xml.replacen(from, to, 1)
    })
}

fn with_rows(package: &[u8], rows: &str) -> Vec<u8> {
    with(package, SHEET, "<sheetData/>", &format!("<sheetData>{rows}</sheetData>"))
}

fn sheet(book: &HostSession, index: usize) -> SheetId {
    book.host().sheets()[index].id()
}

fn cell(book: &HostSession, index: usize, row: u32, column: u32) -> String {
    match book.host().model().cell(CellKey::new(sheet(book, index), row, column).unwrap()) {
        Some(CellInput::Text(text)) => text.text().to_string_lossy().to_string(),
        Some(CellInput::Number(number)) => number.get().to_string(),
        other => format!("{other:?}"),
    }
}

fn act(book: &mut HostSession, intent: SkinIntent) {
    let receipt = book.dispatch(intent);
    assert!(receipt.accepted(), "{:?}", receipt.error);
}

fn enter(book: &mut HostSession, row: u32, column: u32, text: &str) {
    let at = CellKey::new(sheet(book, 0), row, column).unwrap();
    act(book, SkinIntent::EnterCell { at, text: text.into() });
}

fn change_sheet(book: &mut HostSession, index: usize, change: SheetChange) {
    let sheet = Some(sheet(book, index));
    act(book, SkinIntent::Command(WorkbookCommand::Sheet { sheet, change }));
}

fn insert_row(book: &mut HostSession) {
    let sheet = sheet(book, 0);
    act(book, SkinIntent::EditAxis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Insert, 1, 1).unwrap()));
}

fn move_first_sheet(book: &mut HostSession) {
    let edit = calc_doc_model::SheetEdit::Move { sheet: sheet(book, 0), position: 2.try_into().unwrap() };
    act(book, SkinIntent::Edit { edits: vec![CellEdit::Sheet(edit)] });
}

fn saved_as(book: &mut HostSession, policy: &SavePolicy) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    book.save(policy, &mut bytes).map_err(|error| format!("{error:?}"))?;
    Ok(bytes)
}

fn saved(book: &mut HostSession) -> Vec<u8> {
    saved_as(book, &SavePolicy::default()).expect("it saves")
}

/// Another program's attribute called `id` is not the sheet's relationship.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_renamed_sheet_keeps_its_own_cells() {
    let bytes = with_rows(&three_sheets(), r#"<row r="1"><c r="A1"><v>10</v></c></row>"#);
    let bytes = with(&bytes, "xl/worksheets/sheet2.xml", "<sheetData/>", r#"<sheetData><row r="1"><c r="A1"><v>20</v></c></row></sheetData>"#);
    let bytes = with(
        &bytes,
        WORKBOOK,
        r#"<sheet name="Second""#,
        r#"<sheet xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:z="urn:extra" mc:Ignorable="z" z:id="rId1" name="Second""#,
    );
    let mut book = open(&bytes);
    let before = [cell(&book, 0, 1, 1), cell(&book, 1, 1, 1)];
    change_sheet(&mut book, 0, SheetChange::Rename { name: "Input data".into() });
    let again = open(&saved(&mut book));
    assert_eq!([cell(&again, 0, 1, 1), cell(&again, 1, 1, 1)], before);
    assert_eq!(before, ["10", "20"]);
}

/// The prefix of a formula may be declared on the formula alone, so its value can't use it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_new_value_beside_a_formula_with_a_prefix_of_its_own_can_be_read() {
    let bytes = with_rows(
        &three_sheets(),
        &format!(r#"<row r="1"><c r="A1"><v>3</v></c><c r="B1"><ss:f xmlns:ss="{MAIN}">A1+1</ss:f><v>4</v></c></row>"#),
    );
    let mut book = open(&bytes);
    enter(&mut book, 1, 1, "25");
    let bytes = saved(&mut book);
    assert!(part_text(&bytes, SHEET).contains("A1+1</ss:f><v>26</v></c>"), "{}", part_text(&bytes, SHEET));
}

/// Protection of a sheet, of ranges and of the workbook, and the document properties, beside a changed cell and without
/// one. A password's hash passes unchanged, also when the file is then saved as an XML one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_keeps_protection_and_properties() {
    let binary = SavePolicy { format: SaveFormat::Xlsb, ..SavePolicy::default() };
    for with_cell in [false, true] {
        let mut book = open(BINARY);
        let first = sheet(&book, 0);
        if with_cell {
            enter(&mut book, 50, 4, "7");
        }
        for (name, password) in [("Open", None), ("Locked range", Some("two".to_owned()))] {
            let area = |row, column| GridArea::cell(CellKey::new(first, row, column).unwrap());
            let to = EditRangeTo { name: name.into(), areas: vec![area(3, 2), area(5, 1)], password: RangePassword::Set(password) };
            book.change_edit_range(first, None, Some(to)).unwrap();
        }
        let mut protect = ProtectSheet { password: Some("one".into()), contents: true, objects: true, ..ProtectSheet::default() };
        (protect.allow[0], protect.allow[5], protect.allow[9], protect.no_select[0]) = (true, true, true, true);
        book.protect_sheet(first, &protect).unwrap();
        book.protect_workbook(Some("three"), Some(true)).unwrap();
        let mut properties = book.host().document_properties().unwrap();
        properties.title = Some("Quarterly results".into());
        properties.company = Some("A company".into());
        properties.custom.push(CustomProperty { name: "Region".into(), kind: PropertyKind::Text, value: "North".into() });
        book.set_document_properties(properties.clone());

        let saved = saved_as(&mut book, &binary).unwrap();
        let mut again = open(&saved);
        // The same once more as XML, and from a binary save of the opened file, which changes no protection.
        let xml = open(&saved_as(&mut again, &SavePolicy::default()).unwrap());
        // The range that everybody may edit: no other cell takes an entry.
        enter(&mut again, 3, 2, "8");
        let twice = open(&saved_as(&mut again, &binary).unwrap_or_else(|why| panic!("{with_cell}: {why}")));
        for kept in [&again, &xml, &twice] {
            let id = sheet(kept, 0);
            assert_eq!(kept.host().book_protection(), book.host().book_protection());
            let loaded = kept.host().loaded().sheet(id).unwrap();
            let own = loaded.protection().unwrap();
            assert_eq!((own.allow, own.no_select), (protect.allow, protect.no_select));
            assert_eq!((own.objects, own.scenarios), (true, false));
            assert!(own.password.matches("one").unwrap() && !own.password.matches("two").unwrap());
            assert_eq!(kept.host().edit_ranges(id), book.host().edit_ranges(first));
            assert_eq!(kept.host().document_properties().unwrap(), properties);
            assert_eq!(cell(kept, 0, 50, 4) == "7", with_cell);
        }
        again.unprotect_sheet(first, Some("one")).unwrap();
        again.unprotect_workbook(Some("three")).unwrap();
        let open_again = open(&saved_as(&mut again, &binary).unwrap());
        assert!(open_again.host().loaded().sheet(sheet(&open_again, 0)).unwrap().protection().is_none());
        assert_eq!(open_again.host().book_protection(), None);
    }
}

/// Protected objects on a sheet whose cells are not protected come back.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_keeps_the_protection_of_objects_alone() {
    let mut book = open(BINARY);
    let first = sheet(&book, 0);
    book.protect_sheet(first, &ProtectSheet { objects: true, ..ProtectSheet::default() }).unwrap();
    let again = open(&saved_as(&mut book, &SavePolicy { format: SaveFormat::Xlsb, ..SavePolicy::default() }).unwrap());
    let loaded = again.host().loaded().sheet(sheet(&again, 0)).unwrap();
    assert!(loaded.protection().is_some_and(|own| own.objects && !own.scenarios));
    assert!(!again.host().sheet_contents_protected(sheet(&again, 0)));
}

/// A binary save writes a sheet's new name and its protection together.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_a_new_name_beside_protection() {
    let mut book = open(BINARY);
    change_sheet(&mut book, 0, SheetChange::Rename { name: "Renamed".into() });
    let first = sheet(&book, 0);
    book.protect_sheet(first, &ProtectSheet { contents: true, ..ProtectSheet::default() }).unwrap();
    let again = open(&saved_as(&mut book, &SavePolicy { format: SaveFormat::Xlsb, ..SavePolicy::default() }).unwrap());
    assert_eq!(again.host().sheets()[0].name().text().to_string_lossy(), "Renamed");
    assert!(again.host().sheet_contents_protected(sheet(&again, 0)));
}

/// Excel's binary files hold no subnormal result: it is zero there.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_save_writes_a_subnormal_result_as_zero() {
    let mut book = open(BINARY);
    let first = sheet(&book, 0);
    let edits = [0x0010_0000_0000_0001_u64, 0x0010_0000_0000_0000]
        .into_iter()
        .zip(2..)
        .map(|(bits, row)| CellEdit::Set {
            at: CellKey::new(first, row, 8).unwrap(),
            input: CellInput::Number(FiniteNumber::from_bits(bits).unwrap()),
        })
        .collect();
    act(&mut book, SkinIntent::Edit { edits });
    enter(&mut book, 1, 8, "=H2-H3");
    act(&mut book, SkinIntent::Recalculate);
    let bytes = saved_as(&mut book, &SavePolicy { format: SaveFormat::Xlsb, ..SavePolicy::default() }).unwrap();
    let again = open(&bytes);
    let kept = again.host().loaded().sheet(sheet(&again, 0)).unwrap().formula(1, 8).unwrap().cache().unwrap().value().to_value();
    assert_eq!(kept.as_number().unwrap().to_bits(), 0);
}

/// A row inserted and a sheet renamed, in either order, move a chart's ranges and rename them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_chart_follows_an_inserted_row_and_a_new_sheet_name_together() {
    for rename_first in [true, false] {
        let mut book = open(include_bytes!("fixtures/dc_6yw/charts.xlsx"));
        if !rename_first {
            insert_row(&mut book);
        }
        change_sheet(&mut book, 0, SheetChange::Rename { name: "Input data".into() });
        if rename_first {
            insert_row(&mut book);
        }
        let xml = part_text(&saved(&mut book), "xl/charts/chart1.xml");
        for range in ["$B$2<", "$A$3:$A$8<", "$B$3:$B$8<"] {
            assert!(xml.contains(&format!("<c:f>'Input data'!{range}")), "{rename_first} {range}: {xml}");
        }
    }
}

/// A part's name and a link to it may differ in case.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_picture_two_sheets_share_stays_when_one_goes() {
    let link = |target: &str| {
        format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="bg" Type="{OFFICE}/image" Target="../media/{target}"/></Relationships>"#)
    };
    let picture = format!(r#"<picture xmlns:r="{OFFICE}" r:id="bg"/></worksheet>"#);
    let bytes = with(&three_sheets(), SHEET, "</worksheet>", &picture);
    let bytes = with(&bytes, "xl/worksheets/sheet2.xml", "</worksheet>", &picture);
    let (first, second) = (link("Spot.png"), link("spot.png"));
    let bytes = package_with_parts_from(
        &bytes,
        "[Content_Types].xml",
        |xml| xml.replacen("</Types>", r#"<Default Extension="png" ContentType="image/png"/></Types>"#, 1),
        &[
            ("xl/media/spot.png", b"not looked at"),
            ("xl/worksheets/_rels/sheet1.xml.rels", first.as_bytes()),
            ("xl/worksheets/_rels/sheet2.xml.rels", second.as_bytes()),
        ],
    );
    let mut book = open(&bytes);
    change_sheet(&mut book, 0, SheetChange::Remove);
    assert_eq!(part_text(&saved(&mut book), "xl/media/spot.png"), "not looked at");
}

/// The spaces around `localSheetId` are allowed. The view stays on its sheets when others move or go.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sheet_names_and_the_view_follow_their_sheets() {
    let bytes = with(&three_sheets(), WORKBOOK, "<sheets>", r#"<bookViews><workbookView activeTab="2" firstSheet="1"/></bookViews><sheets>"#);
    let bytes = with(
        &bytes,
        WORKBOOK,
        "</sheets>",
        r#"</sheets><definedNames><definedName name="Local" localSheetId=" 1 ">Second!$A$2</definedName></definedNames>"#,
    );
    for (change, tabs, first, active) in [("rename", "1", "1", "2"), ("move", "0", "0", "2"), ("remove", "0", "0", "1")] {
        let mut book = open(&bytes);
        match change {
            "rename" => change_sheet(&mut book, 0, SheetChange::Rename { name: "Other".into() }),
            "move" => move_first_sheet(&mut book),
            _ => change_sheet(&mut book, 0, SheetChange::Remove),
        }
        let xml = part_text(&saved(&mut book), WORKBOOK);
        assert_eq!(xml.split("localSheetId=\"").nth(1).unwrap().split('"').next().unwrap().trim(), tabs, "{change}: {xml}");
        assert!(xml.contains(&format!("activeTab=\"{active}\"")), "{change}: {xml}");
        assert!(xml.contains(&format!("firstSheet=\"{first}\"")), "{change}: {xml}");
    }
}

/// Text that looks like an escape comes back as it was, also just before a character that needs one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_that_looks_like_an_escape_comes_back() {
    let texts = ["_x0041_", "_x0041\rZ", "_x000D\rZ", "_x0041\u{7f}Z", "_x0041\u{1}", "_x0041_x000D_", "_x0041\tZ", "_x004\rZ"];
    let mut book = open(&calc_host::blank_package());
    for (text, row) in texts.iter().zip(1..) {
        enter(&mut book, row, 1, text);
    }
    let again = open(&saved(&mut book));
    for (text, row) in texts.iter().zip(1..) {
        assert_eq!((&cell(&book, 0, row, 1), &cell(&again, 0, row, 1)), (&text.to_string(), &text.to_string()));
    }
    let names: Vec<_> = open(&calc_doc::blank_package_for_sheets(&["_x0041_", "A"]).unwrap())
        .host().sheets().iter().map(|sheet| sheet.name().text().to_string_lossy().to_string()).collect();
    assert_eq!(names, ["_x0041_", "A"]);
}

/// XML reads the line ends of a CDATA section as those of other text.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn line_ends_are_the_same_in_a_cdata_section() {
    let bytes = with_rows(
        &three_sheets(),
        "<row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t><![CDATA[A\r\nB\rC]]></t></is></c><c r=\"B1\" t=\"inlineStr\"><is><t>A\r\nB\rC</t></is></c></row>",
    );
    let book = open(&bytes);
    assert_eq!((cell(&book, 0, 1, 1), cell(&book, 0, 1, 2)), ("A\nB\nC".into(), "A\nB\nC".into()));
}

/// A link to a file is relative to the workbook's folder. The opened file's links stay relative to the folder it was
/// opened from, however often the workbook moves; one made later belongs to the folder it was made in.
#[cfg(unix)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn links_lead_to_the_same_files_after_every_save() {
    let bytes = with(
        &three_sheets(),
        SHEET,
        "<sheetData/>",
        &format!(r#"<sheetData/><hyperlinks xmlns:r="{OFFICE}"><hyperlink ref="A1" r:id="doc"/></hyperlinks>"#),
    );
    let links = format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="doc" Type="{OFFICE}/hyperlink" Target="notes.html" TargetMode="External"/></Relationships>"#);
    let bytes = package_with_parts_from(&bytes, WORKBOOK, str::to_owned, &[("xl/worksheets/_rels/sheet1.xml.rels", links.as_bytes())]);
    let mut book = open(&bytes);
    assert!(book.relocation_to("/work/old/report.xlsx").is_none());
    book.set_file_location("/work/old/report.xlsx".into());
    let mut save_in = |path: &str| {
        let policy = SavePolicy { relocation: book.relocation_to(path), ..SavePolicy::default() };
        let bytes = saved_as(&mut book, &policy).unwrap();
        book.set_file_identity(path.rsplit('/').next().unwrap(), false);
        book.set_file_location(path.into());
        let xml = part_text(&bytes, "xl/worksheets/_rels/sheet1.xml.rels");
        xml.split("Target=\"").nth(1).unwrap().split('"').next().unwrap().to_owned()
    };
    assert_eq!(save_in("/work/old/report.xlsx"), "notes.html");
    assert_eq!(save_in("/work/new/report.xlsx"), "../old/notes.html");
    assert_eq!(save_in("/work/new/report.xlsx"), "../old/notes.html");
    assert_eq!(save_in("/work/new/deep/other.xlsx"), "../../old/notes.html");
    assert_eq!(save_in("/work/old/back.xlsx"), "notes.html");
    // The place in the file goes with it, as in Excel; a place in the workbook itself has no file.
    for (target, moved) in [("notes.html#cost", "../old/notes.html#cost"), ("#Second!A1", "#Second!A1")] {
        let bytes = with(&bytes, "xl/worksheets/_rels/sheet1.xml.rels", "notes.html", target);
        let mut book = open(&bytes);
        book.set_file_location("/work/old/report.xlsx".into());
        let policy = SavePolicy { relocation: book.relocation_to("/work/new/report.xlsx"), ..SavePolicy::default() };
        let xml = part_text(&saved_as(&mut book, &policy).unwrap(), "xl/worksheets/_rels/sheet1.xml.rels");
        assert!(xml.contains(&format!("Target=\"{moved}\"")), "{xml}");
    }
}

/// Deleted rows leave a selection of several areas on its addresses, the active one included (Excel
/// 16.0.20729.20116, 26 Dec 2026).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_selection_of_two_areas_stays_where_a_row_goes() {
    const SELECTION: &str = r#"<selection activeCell="A2" activeCellId="1" sqref="A1 A2"/>"#;
    let bytes = with_part_from_sheet(|xml| {
        let views = format!(r#"<sheetViews><sheetView tabSelected="1" workbookViewId="0">{SELECTION}</sheetView></sheetViews>"#);
        let at = xml.find("<sheetData").unwrap();
        let head = match xml.find("<sheetViews") {
            Some(from) => format!("{}{}", &xml[..from], &xml[xml.find("</sheetViews>").unwrap() + 13..at]),
            None => xml[..at].to_owned(),
        };
        let (before, format) = head.split_at(head.find("<sheetFormatPr").unwrap_or(head.len()));
        format!("{before}{views}{format}{}", &xml[at..])
    });
    let mut book = open(&bytes);
    let sheet = sheet(&book, 0);
    act(&mut book, SkinIntent::EditAxis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Delete, 1, 1).unwrap()));
    let xml = part_text(&saved(&mut book), SHEET);
    assert!(xml.contains(SELECTION), "{xml}");
}

fn with_part_from_sheet(rewrite: impl Fn(&str) -> String) -> Vec<u8> {
    package_with_part_from(&with_rows(&three_sheets(), r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="2"><c r="A2"><v>2</v></c></row>"#), SHEET, rewrite)
}

/// Changing one custom property leaves the others as the file has them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_changed_custom_property_leaves_the_others_alone() {
    const JOB: &str = r#"<property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="9" name="Job" linkTarget="JobCell"><vt:lpwstr>  001  </vt:lpwstr></property>"#;
    let part = format!(
        r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes">{JOB} <property fmtid="{{D5CDD505-2E9C-101B-9397-08002B2CF9AE}}" pid="12" name="Count"><vt:ui2>3</vt:ui2></property><property fmtid="{{D5CDD505-2E9C-101B-9397-08002B2CF9AE}}" pid="10" name="Tag"><vt:lpwstr>old</vt:lpwstr></property></Properties>"#
    );
    let bytes = with(&three_sheets(), "_rels/.rels", "</Relationships>", &format!(r#"<Relationship Id="props" Type="{OFFICE}/custom-properties" Target="docProps/custom.xml"/></Relationships>"#));
    let bytes = package_with_parts_from(
        &bytes,
        "[Content_Types].xml",
        |xml| xml.replacen("</Types>", r#"<Override PartName="/docProps/custom.xml" ContentType="application/vnd.openxmlformats-officedocument.custom-properties+xml"/></Types>"#, 1),
        &[("docProps/custom.xml", part.as_bytes())],
    );
    let mut book = open(&bytes);
    let mut properties = book.host().document_properties().unwrap();
    assert_eq!(properties.custom[0].value, "  001  ");
    properties.custom[1].value = "4".into();
    let mut added = properties.custom[2].clone();
    added.name = "New & \"more\"".into();
    properties.custom.remove(2);
    properties.custom.push(added);
    properties.custom.push(calc_doc::CustomProperty { name: "Last".into(), kind: calc_doc::PropertyKind::Number, value: "2.5".into() });
    book.set_document_properties(properties.clone());
    let bytes = saved(&mut book);
    let xml = part_text(&bytes, "docProps/custom.xml");
    assert!(xml.contains(JOB), "{xml}");
    assert!(xml.contains(r#"pid="12" name="Count"><vt:ui2>4</vt:ui2>"#), "{xml}");
    assert!(xml.contains(r#"pid="13" name="New &amp; &quot;more&quot;""#), "{xml}");
    assert!(xml.contains(r#"pid="14" name="Last"><vt:r8 "#), "{xml}");
    assert_eq!(open(&bytes).host().document_properties().unwrap().custom, properties.custom);
    assert!(!xml.contains("Tag"), "{xml}");
    // A property with another name alone keeps its place and number.
    properties = book.host().loaded().document_properties().unwrap();
    properties.custom[2].name = "Label".into();
    book.set_document_properties(properties);
    let xml = part_text(&saved(&mut book), "docProps/custom.xml");
    assert_eq!(xml, part.replace("\"Tag\"", "\"Label\""));
}

/// What another program keeps with a cell stays when the cell gets another value.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_new_value_keeps_the_extensions_of_its_cell() {
    const KEPT: &str = r#"<extLst><ext uri="urn:data"><d:label xmlns:d="urn:data">OWNER</d:label></ext></extLst></c>"#;
    let bytes = with_rows(&three_sheets(), &format!(r#"<row r="1"><c r="A1"><v>10</v>{KEPT}</row>"#));
    for text in ["25", "words", "=1+1"] {
        let mut book = open(&bytes);
        enter(&mut book, 1, 1, text);
        let bytes = saved(&mut book);
        let xml = part_text(&bytes, SHEET);
        assert!(xml.contains(KEPT) && !xml.contains("<v>10</v>"), "{text}: {xml}");
        assert_ne!(cell(&open(&bytes), 0, 1, 1), "10");
    }
}

/// A form control's cell moves in both parts that name it, whatever prefix the drawing gives Excel's names.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_linked_cell_moves_in_a_drawing_with_other_prefixes() {
    let drawing = "xl/drawings/vmlDrawing1.vml";
    let bytes = package_with_part_from(include_bytes!("../../calc-doc/tests/fixtures/drawing/form-controls.xlsx"), drawing, |xml| {
        xml.replace("xmlns:x=", "xmlns:xx=").replace("<x:", "<xx:").replace("</x:", "</xx:")
            .replace("xmlns:v=", "xmlns:w=").replace("<v:", "<w:").replace("</v:", "</w:")
    });
    let mut book = open(&bytes);
    insert_row(&mut book);
    let after = part_text(&saved(&mut book), drawing);
    assert!(part_text(&bytes, drawing).contains("<xx:FmlaLink>$B$2<"));
    assert!(after.contains("<xx:FmlaLink>$B$3<") && !after.contains("<xx:FmlaLink>$B$2<"), "{after}");
}

/// A slicer cache names its PivotTables, with either kind of quotes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_sheet_with_a_filtered_pivot_table_stays() {
    for name in ["name=\"pvt_m5\"", "name='pvt_m5'", "name = 'pvt&#95;m5'"] {
        let cache = format!("<slicerCacheDefinition xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" name=\"Slicer_Region\" sourceName=\"Region\"><pivotTables><pivotTable tabId=\"2\" {name}/></pivotTables></slicerCacheDefinition>");
        let bytes = with(
            include_bytes!("fixtures/pivot/m5-structure/base-range.xlsx"),
            "xl/_rels/workbook.xml.rels",
            "</Relationships>",
            r#"<Relationship Id="rSl" Type="http://schemas.microsoft.com/office/2007/relationships/slicerCache" Target="slicerCaches/slicerCache1.xml"/></Relationships>"#,
        );
        let bytes = package_with_parts_from(
            &bytes,
            "[Content_Types].xml",
            |xml| xml.replacen("</Types>", r#"<Override PartName="/xl/slicerCaches/slicerCache1.xml" ContentType="application/vnd.ms-excel.slicerCache+xml"/></Types>"#, 1),
            &[("xl/slicerCaches/slicerCache1.xml", cache.as_bytes())],
        );
        let mut book = open(&bytes);
        let out = Some(sheet(&book, 1));
        let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::Sheet { sheet: out, change: SheetChange::Remove }));
        assert!(!receipt.accepted(), "{name}");
    }
}

/// Protection goes into the file, so changing it is a change of the workbook. Asking for what is there is not.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn changed_protection_is_a_change_of_the_workbook() {
    type Change = fn(&mut HostSession);
    let steps: [(&str, Change, bool); 6] = [
        ("protect the sheet", |book| book.protect_sheet(sheet(book, 0), &ProtectSheet { contents: true, ..ProtectSheet::default() }).unwrap(), true),
        ("unprotect it", |book| book.unprotect_sheet(sheet(book, 0), None).unwrap(), true),
        ("unprotect it again", |book| book.unprotect_sheet(sheet(book, 0), None).unwrap(), false),
        ("protect the workbook", |book| book.protect_workbook(None, Some(true)).unwrap(), true),
        ("protect it again", |book| book.protect_workbook(None, Some(true)).unwrap(), false),
        ("unprotect the workbook", |book| book.unprotect_workbook(None).unwrap(), true),
    ];
    let mut book = open(&three_sheets());
    for (step, change, changes) in steps {
        book.set_saved(true);
        change(&mut book);
        assert_eq!(book.is_saved(), !changes, "{step}");
    }
}

/// Excel leaves a selection on the addresses it has when a row above or in it is inserted or deleted (asked on 25 December 2026).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_inserted_or_deleted_row_leaves_the_selection_where_it_is() {
    let selection = r#"<selection activeCell="A2" activeCellId="1" sqref="A1 A2"/>"#;
    let views = format!(r#"<sheetViews><sheetView workbookViewId="0">{selection}</sheetView></sheetViews><sheetData>"#);
    let bytes = with_rows(&three_sheets(), r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="2"><c r="A2"><v>2</v></c></row>"#);
    let bytes = package_with_part_from(&bytes, SHEET, |xml| {
        let start = xml.find("<sheetViews>").unwrap_or_else(|| xml.find("<sheetData>").unwrap());
        format!("{}{views}{}", &xml[..start], &xml[xml.find("<sheetData>").unwrap() + "<sheetData>".len()..])
    });
    for change in [AxisChange::Insert, AxisChange::Delete] {
        let mut book = open(&bytes);
        let sheet = sheet(&book, 0);
        act(&mut book, SkinIntent::EditAxis(AxisEdit::new(sheet, Axis::Rows, change, 1, 1).unwrap()));
        let text = part_text(&saved(&mut book), SHEET);
        assert!(text.contains(selection), "{text}");
    }
}

/// A formula over a table of a workbook that isn't at hand can't be calculated and keeps the file's value. A save marks
/// it to be calculated again only when something it reads has changed: Excel calculates a marked cell as it opens the
/// file and shows an error there, where the original showed the value (16.0.20729.20116, 26 Dec 2026, dc-pk2h0).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_formula_over_an_absent_table_is_marked_only_when_an_input_changes() {
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let link = format!(r#"<externalLink xmlns="{MAIN}" xmlns:r="{R}"><externalBook r:id="rId1"><sheetNames><sheetName val="Sheet1"/></sheetNames></externalBook></externalLink>"#);
    let link_rels = format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{R}/externalLinkPath" Target="Prices.xlsx" TargetMode="External"/></Relationships>"#);
    let bytes = with_rows(&calc_host::blank_package(), concat!(
        r#"<row r="1"><c r="A1"><v>5</v></c><c r="B1"><f>ROW()-ROW([1]!T[[#Headers],[No]])</f><v>1</v></c>"#,
        r#"<c r="C1"><f>B1+1</f><v>2</v></c><c r="D1"><f>A1+ROW([1]!T[[#Headers],[No]])</f><v>6</v></c>"#,
        r#"<c r="E1"><f ca="1">SUM([1]!T[No])</f><v>7</v></c><c r="F1"><f t="array" ref="F1:F2">A3+[1]!T[No]</f><v>1</v></c>"#,
        r#"<c r="G1"><f>D1+1</f><v>7</v></c><c r="H1"><v>8</v></c></row><row r="2"><c r="F2"><v>2</v></c></row>"#,
        r#"<row r="3"><c r="A3"><v>1</v></c></row>"#,
    ));
    let bytes = package_with_parts_from(&bytes, "xl/_rels/workbook.xml.rels", |xml| {
        xml.replace("</Relationships>", &format!(r#"<Relationship Id="rId77" Type="{R}/externalLink" Target="externalLinks/externalLink1.xml"/></Relationships>"#))
    }, &[("xl/externalLinks/externalLink1.xml", link.as_bytes()), ("xl/externalLinks/_rels/externalLink1.xml.rels", link_rels.as_bytes())]);
    let bytes = with(&bytes, "[Content_Types].xml", "</Types>", r#"<Override PartName="/xl/externalLinks/externalLink1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.externalLink+xml"/></Types>"#);
    let bytes = with(&bytes, "xl/workbook.xml", "</sheets>", &format!(r#"</sheets><externalReferences><externalReference xmlns:r="{R}" r:id="rId77"/></externalReferences>"#));
    let manual = with(&bytes, "xl/workbook.xml", "<calcPr ", r#"<calcPr calcMode="manual" "#);
    type Edit = fn(&mut HostSession);
    let edits: [(&str, Edit, &[&str]); 5] = [
        ("nothing", |_| (), &["E1"]),
        ("another cell", |book| enter(book, 1, 8, "9"), &["E1"]),
        ("an input", |book| enter(book, 1, 1, "6"), &["D1", "E1", "G1"]),
        ("an array's input", |book| enter(book, 3, 1, "6"), &["E1", "F1"]),
        ("a row above", |book| insert_row(book), &["E2"]),
    ];
    for bytes in [&bytes, &manual] {
        for (what, edit, expected) in edits {
            let mut book = open(bytes);
            while book.has_pending_calculation() {
                book.advance_calculation();
            }
            edit(&mut book);
            while book.has_pending_calculation() {
                book.advance_calculation();
            }
            let xml = part_text(&saved(&mut book), "xl/worksheets/sheet1.xml");
            let cells = xml.split("<c ").skip(1).filter(|cell| cell.contains(" ca=\"1\""));
            let marked: Vec<&str> = cells.map(|cell| cell.split("r=\"").nth(1).unwrap().split('"').next().unwrap()).collect();
            assert_eq!(marked, expected, "{what}: {xml}");
            assert!(xml.contains("<v>1</v>") && xml.contains("<v>7</v>"), "{what}: {xml}");
        }
    }
}

/// A link to a file beside the workbook leads there from another folder too, in a binary workbook as in the others.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_1nzde__a_binary_workbook_saved_to_another_folder_keeps_its_links() {
    let rels = "xl/worksheets/_rels/sheet1.bin.rels";
    let features = include_bytes!("../../calc-doc/tests/fixtures/dc_5sr/features.xlsb");
    let bytes = with(features, rels, "https://example.com/", "notes.txt");
    // Relocation requires absolute paths on both sides of the save.
    let root = if cfg!(windows) { "C:/work" } else { "/work" };
    for changed in [false, true] {
        let mut book = open(&bytes);
        book.set_file_location(format!("{root}/plans/Book.xlsb"));
        if changed {
            enter(&mut book, 40, 1, "7");
        }
        let relocation = book.relocation_to(&format!("{root}/Book.xlsb")).expect("distinct absolute folders");
        let policy = SavePolicy { format: SaveFormat::Xlsb, relocation: Some(relocation), ..SavePolicy::default() };
        let saved = saved_as(&mut book, &policy).unwrap();
        let again = open(&saved);
        let links = &again.host().loaded().sheets()[0].review().links;
        assert!(links.iter().any(|link| link.target.as_deref() == Some("plans/notes.txt")), "changed: {changed}: {links:?}");
    }
}

/// A project that was edited in this session is left out as the file's own is.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_1nzde__an_edited_project_is_left_out_of_a_file_without_macros() {
    let bytes = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm");
    let mut book = open(bytes);
    let project = book.host().vba_project(&Default::default()).unwrap().unwrap().bytes.to_vec();
    book.set_vba_project(project);
    let mut policy = SavePolicy { format: SaveFormat::of_file("/a.b/Book.XLSX").unwrap(), ..SavePolicy::default() };
    assert!(saved_as(&mut book, &policy).unwrap_err().contains("MacroLoss"), "not without a word");
    policy.drop_macros = true;
    let saved = open(&saved_as(&mut book, &policy).unwrap());
    assert!(!saved.host().loaded().has_vba_project());
}

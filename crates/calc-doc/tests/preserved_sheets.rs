//! A workbook with a chart sheet and a dialog sheet opens, calculates its worksheets and saves.
//!
//! `tests/fixtures/preserved_sheets/chart-and-dialog-sheets.xlsx` is our own small package
//! (`make-fixture.py`): the worksheet Data, the chart sheet Chart1 (a column chart over
//! Data!A1:B1), the dialog sheet Dialog1 and the worksheet After. Both kinds open as empty
//! sheets of the model, so sheet positions, `SHEETS()` and sheet-scoped names count them; a save
//! that leaves them alone keeps their parts byte for byte, one that would change a cell of one is
//! refused, and one can be removed.

#![allow(non_snake_case)]

mod cdoc_m1_1_support;

use calc_doc::model::value::{CellKey, ExcelText, IdAllocator, SheetId};
use calc_doc::model::{
    CellInput, FormulaRewriter, FormulaText, ModelRoot, NameScope, OpBatch, SheetEdit, SheetName,
    StructuralChange, StyleColor, WorkbookOp,
};
use calc_doc::{SavePolicy, SaveRefusal, prepare_save, prepare_sheet_edit};
use cdoc_m1_1_support::d1::{at, edited, load, number, part, part_text, replace_part, save_model, save_untouched, sheet};
use std::sync::Arc;

const XLSX: &[u8] = include_bytes!("fixtures/preserved_sheets/chart-and-dialog-sheets.xlsx");
const CHART_PART: &str = "xl/chartsheets/sheet1.xml";
const DIALOG_PART: &str = "xl/dialogsheets/sheet1.xml";

/// Leaves every formula as it is: these edits change no reference the test reads.
struct Unchanged;

impl FormulaRewriter for Unchanged {
    fn relocate(&self, _: &ModelRoot, f: &FormulaText, _: CellKey, _: CellKey) -> Option<FormulaText> {
        Some(f.clone())
    }
    fn formula(&self, _: &ModelRoot, _: &FormulaText, _: CellKey, _: &StructuralChange) -> Option<FormulaText> {
        None
    }
    fn name(&self, _: &ModelRoot, _: &str, _: NameScope, _: &StructuralChange) -> Option<String> {
        None
    }
}

/// The revision a sheet edit makes of the loaded one.
fn sheet_edited(loaded: &calc_doc::LoadedWorkbook, edit: SheetEdit) -> Arc<ModelRoot> {
    let model = loaded.model();
    let batch = OpBatch {
        base: model.revision(),
        operations: vec![WorkbookOp::EditSheet(edit)],
    };
    let mut ids: IdAllocator<SheetId> = IdAllocator::new();
    prepare_sheet_edit(model, &batch, &Unchanged, &mut || ids.issue().expect("an ID"))
        .expect("the sheet edit is admitted")
        .into_model()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn preserved_sheets__a_workbook_with_chart_and_dialog_sheets_opens() {
    let loaded = load(XLSX);
    let model = loaded.model();
    let names: Vec<String> = model
        .sheets()
        .iter()
        .map(|entry| String::from_utf16_lossy(entry.name().text().utf16_code_units()))
        .collect();
    assert_eq!(names, ["Data", "Chart1", "Dialog1", "After"]);
    let kinds: Vec<_> = loaded.sheets().iter().map(|s| s.preserved_kind()).collect();
    assert_eq!(
        kinds,
        [None, Some("chart sheet"), Some("dialog sheet"), None]
    );
    // The worksheets load as ever.
    let (data, after) = (sheet(&loaded, "Data"), sheet(&loaded, "After"));
    assert_eq!(model.cell(at(data, "A1")), Some(&number(2.0)));
    assert!(matches!(model.cell(at(data, "B2")), Some(CellInput::Formula(_))));
    assert!(matches!(model.cell(at(after, "B1")), Some(CellInput::Formula(_))));
    // The sheet-scoped name on After keeps the position it has with the two sheets before it.
    let rate = model
        .definitions()
        .names()
        .iter()
        .find(|name| name.name == "Rate")
        .expect("the name Rate");
    assert_eq!(rate.scope, NameScope::Sheet(after));
    // The chart sheet and the dialog sheet hold no cell.
    for name in ["Chart1", "Dialog1"] {
        let id = sheet(&loaded, name);
        assert_eq!(model.sheet_cells(id).into_iter().flatten().count(), 0, "{name}");
    }
    // The chart sheet's chart is read from its drawing (dc-zjsg.6): one column chart over Data, anchored absolutely.
    let charts = model.definitions().charts(sheet(&loaded, "Chart1"));
    assert_eq!(charts.len(), 1);
    assert_eq!((charts[0].part.as_str(), charts[0].plots[0].kind.as_str()), ("xl/charts/chart1.xml", "barChart"));
    assert!(matches!(charts[0].anchor, calc_doc_model::ChartAnchor::Absolute { x: 0, y: 0, width: 9293678, height: 6000000 }));
    assert!(model.definitions().charts(sheet(&loaded, "Dialog1")).is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn preserved_sheets__a_save_keeps_both_parts_byte_for_byte() {
    assert_eq!(save_untouched(XLSX), XLSX);
    let loaded = load(XLSX);
    let after = sheet(&loaded, "After");
    let model = edited(
        &loaded,
        vec![WorkbookOp::SetCell {
            at: at(after, "A1"),
            input: number(9.0),
        }],
    );
    let (saved, _) = save_model(&loaded, &model);
    for name in [
        CHART_PART,
        DIALOG_PART,
        "xl/drawings/drawing1.xml",
        "xl/charts/chart1.xml",
        "xl/chartsheets/_rels/sheet1.xml.rels",
    ] {
        assert_eq!(part(&saved, name), part(XLSX, name), "{name}");
    }
    let again = load(&saved);
    assert_eq!(again.model().sheets().len(), 4);
    assert_eq!(
        again.model().cell(at(sheet(&again, "After"), "A1")),
        Some(&number(9.0))
    );
    assert!(again.sheets()[1].preserved_kind().is_some());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn preserved_sheets__a_save_refuses_to_change_them_and_lets_them_go() {
    let loaded = load(XLSX);
    let refused = |model: Arc<ModelRoot>, expected: (&str, &str)| {
        match prepare_save(&loaded.snapshot(&model), &SavePolicy::default()) {
            Err(SaveRefusal::PreservedSheetChanged { part, kind }) => {
                assert_eq!((part.as_str(), kind), expected)
            }
            other => panic!("not refused: {:?}", other.err()),
        }
    };
    let (chart, dialog) = (sheet(&loaded, "Chart1"), sheet(&loaded, "Dialog1"));
    refused(
        edited(
            &loaded,
            vec![WorkbookOp::SetCell {
                at: at(chart, "B1"),
                input: number(5.0),
            }],
        ),
        (CHART_PART, "chart sheet"),
    );
    refused(
        edited(
            &loaded,
            vec![WorkbookOp::SetCell {
                at: at(dialog, "A1"),
                input: number(5.0),
            }],
        ),
        (DIALOG_PART, "dialog sheet"),
    );
    // A chart sheet can go (dc-oxh8w.48), and the dialog sheet stays as it was.
    let (saved, _) = save_model(&loaded, &sheet_edited(&loaded, SheetEdit::Remove { sheet: chart }));
    assert_eq!(part(&saved, CHART_PART), None);
    assert_eq!(part(&saved, DIALOG_PART), part(XLSX, DIALOG_PART));
    assert_eq!(load(&saved).model().sheets().len(), 3);
    // Even another sheet's rename can invalidate references in preserved parts.
    let after = sheet(&loaded, "After");
    let name = SheetName::new(ExcelText::from_utf16_code_units(
        "Later".encode_utf16().collect(),
    ))
    .expect("a name");
    let model = sheet_edited(&loaded, SheetEdit::Rename { sheet: after, name });
    refused(model, (CHART_PART, "chart sheet"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_hnb1m__a_dialog_sheets_controls_stay_unless_one_names_a_sheet() {
    const CONTROLS: &[u8] = include_bytes!("fixtures/preserved_sheets/dialog-controls.xlsx");
    const VML: &str = "xl/drawings/vmlDrawing1.vml";
    const PROPERTY: &str = "xl/ctrlProps/ctrlProp1.xml";
    let supported = |bytes: &[u8]| {
        let loaded = load(bytes);
        loaded
            .unread_sheet_reference(sheet(&loaded, "Dialog1"), &["Dialog1".to_owned(), "Data".to_owned(), "My data".to_owned()])
            .is_none()
    };
    // The controls link a cell of the dialog itself and run a macro of the workbook.
    assert!(supported(CONTROLS));
    let vml = part_text(CONTROLS, VML);
    let property = part_text(CONTROLS, PROPERTY);
    for (name, changed) in [
        (VML, vml.replace(">$A$1<", ">Data!$A$1<")),
        (VML, vml.replace("<x:FmlaLink>$A$1</x:FmlaLink>", "<x:FmlaRange> 'My data'!$A$1:$A$9</x:FmlaRange>")),
        (PROPERTY, property.replace("\"$A$1\"", "\"Data!$A$1\"")),
        (PROPERTY, property.replace("fmlaLink=\"$A$1\"", "fmlaRange = 'Data!$A$1:$A$2'")),
    ] {
        assert!(!supported(&replace_part(CONTROLS, name, changed.as_bytes())), "{changed}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn preserved_sheets__renaming_or_removing_a_chart_precedent_refuses_save() {
    let loaded = load(XLSX);
    assert!(
        String::from_utf8(part(XLSX, "xl/charts/chart1.xml").expect("the chart part"))
            .unwrap()
            .contains("Data!")
    );
    let data = sheet(&loaded, "Data");
    for edit in [
        SheetEdit::Rename {
            sheet: data,
            name: SheetName::new(ExcelText::from_utf16_code_units(
                "Renamed".encode_utf16().collect(),
            ))
            .unwrap(),
        },
        SheetEdit::Remove { sheet: data },
    ] {
        let model = sheet_edited(&loaded, edit);
        assert!(matches!(
            prepare_save(&loaded.snapshot(&model), &SavePolicy::default()),
            Err(SaveRefusal::PreservedSheetChanged {
                kind: "chart sheet",
                ..
            })
        ));
    }
}

/// dc-e0v7r.2: a chart sheet's and a dialog sheet's tab take a color as a worksheet's does, and the rest of the
/// part keeps its bytes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_e0v7r_2__every_kind_of_tab_takes_a_color_and_gives_it_back() {
    let loaded = load(XLSX);
    let theme = StyleColor { theme: Some("5".into()), tint: Some("-0.25".into()), ..Default::default() };
    let names = ["Data", "Chart1", "Dialog1"];
    let paint = |loaded: &calc_doc::LoadedWorkbook, color: Option<StyleColor>| {
        edited(loaded, names.map(|name| WorkbookOp::SetTabColor { sheet: sheet(loaded, name), color: color.clone() }).into())
    };
    let bytes = save_model(&loaded, &paint(&loaded, Some(theme.clone()))).0;
    let data = loaded.sheet(sheet(&loaded, "Data")).unwrap().part().name().to_owned();
    for part_name in [data.as_str(), CHART_PART, DIALOG_PART] {
        let text = part_text(&bytes, part_name);
        assert!(text.contains(r#"<sheetPr><tabColor theme="5" tint="-0.25"/></sheetPr>"#), "{text}");
        assert_eq!(text.replace(r#"<sheetPr><tabColor theme="5" tint="-0.25"/></sheetPr>"#, ""), part_text(XLSX, part_name));
    }
    let colored = load(&bytes);
    for name in names {
        assert_eq!(colored.model().definitions().tab_color(sheet(&colored, name)), Some(&theme), "{name}");
    }
    assert_eq!(colored.model().definitions().tab_color(sheet(&colored, "After")), None);

    // Another color takes the place of every attribute of the old one, and No Color takes the element out.
    let red = StyleColor { rgb: Some("FFFF0000".into()), ..Default::default() };
    let again = save_model(&colored, &paint(&colored, Some(red))).0;
    assert!(part_text(&again, CHART_PART).contains(r#"<tabColor rgb="FFFF0000"/>"#), "{}", part_text(&again, CHART_PART));
    let bare = save_model(&colored, &paint(&colored, None)).0;
    for part_name in [data.as_str(), CHART_PART, DIALOG_PART] {
        assert!(!part_text(&bare, part_name).contains("tabColor"), "{part_name}");
    }
    assert_eq!(load(&bare).model().definitions().tab_colors().count(), 0);
}

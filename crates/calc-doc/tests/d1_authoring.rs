//! dc-ndi (D1): authored formulas and values saved in Excel's file form: function prefixes,
//! LET/LAMBDA parameters, the spill and intersection operators, dynamic arrays with their cell
//! metadata (found, appended to a metadata part, or added with a new part), and error constants
//! as Excel holds them.

mod cdoc_m1_1_support;

use calc_doc::model::value::WorksheetErrorCode;
use calc_doc::model::{ArrayKind, CellInput, WorkbookOp};
use cdoc_m1_1_support::d1::*;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn macro_enabled_addin_round_trips_as_an_addin() {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package};

    let workbook = source_vba_package(&[SourceModule {
        name: "AddinFunctions",
        kind: SourceModuleKind::Standard,
        source: "Public Function Twice(ByVal n As Long) As Long\nTwice = n * 2\nEnd Function\n",
    }])
    .unwrap();
    let zip = cdoc_m1_1_support::parse_zip(&workbook);
    let types = zip.entry("[Content_Types].xml");
    let types_xml = miniz_oxide::inflate::decompress_to_vec(types.payload(&workbook)).unwrap();
    let content_types = std::str::from_utf8(&types_xml).unwrap().replace(
        "application/vnd.ms-excel.sheet.macroEnabled.main+xml",
        "application/vnd.ms-excel.addin.macroEnabled.main+xml",
    );
    let addin = replace_part(&workbook, "[Content_Types].xml", content_types.as_bytes());

    let loaded = load(&addin);
    assert_eq!(loaded.spreadsheet_format().extension(), "xlam");
    assert!(loaded.spreadsheet_format().macro_enabled());
    assert_eq!(loaded.model().sheets().len(), 1);
    let (saved, _) = save_model(&loaded, loaded.model());
    assert_eq!(load(&saved).spreadsheet_format(), loaded.spreadsheet_format());
    assert_eq!(part(&saved, "xl/vbaProject.bin"), part(&addin, "xl/vbaProject.bin"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_authoring__formulas_are_written_in_file_form() {
    let bytes = fixture("../cdoc_m1_2/d1.saved.xlsx");
    let loaded = load(&bytes);
    let calc = sheet(&loaded, "Calc");
    let set = |address: &str, text: &str| WorkbookOp::SetCell {
        at: at(calc, address),
        input: formula(text),
    };
    // A formula Excel stores as a dynamic array is authored as one over its cell (dc-35p: the
    // model, not the file form, says whether a formula is an array formula).
    let dynamic = |address: &str, text: &str| WorkbookOp::SetArray {
        array: calc_doc::model::ArrayFormula::new(
            calc_doc::model::value::GridArea::cell(at(calc, address)),
            ArrayKind::Dynamic { collapsed: false },
        ),
        input: formula(text),
    };
    let model = edited(
        &loaded,
        vec![
            dynamic("Y1", "SEQUENCE(2,2)"),
            set("Y4", "XLOOKUP(3,Data!A1:A5,Data!B1:B5)"),
            set("Y5", "LET(x,2,x*3)"),
            set("Y6", "SUM(A1#)"),
            dynamic("Y7", "Data!A1:A3*2"),
            set("Y10", "@Data!A1:A3"),
            set("Y11", "STDEV.P(Data!A1:A5)"),
        ],
    );
    let (saved, _) = save_model(&loaded, &model);
    keep_for_excel("d1_authored_formulas.xlsx", &saved);
    let xml = part_text(&saved, "xl/worksheets/sheet2.xml");
    for expected in [
        r#"<c r="Y1" cm="1"><f t="array" ref="Y1">_xlfn.SEQUENCE(2,2)</f></c>"#,
        r#"<c r="Y4"><f>_xlfn.XLOOKUP(3,Data!A1:A5,Data!B1:B5)</f></c>"#,
        r#"<c r="Y5"><f>_xlfn.LET(_xlpm.x,2,_xlpm.x*3)</f></c>"#,
        r#"<c r="Y6"><f>SUM(_xlfn.ANCHORARRAY(A1))</f></c>"#,
        r#"<c r="Y7" cm="1"><f t="array" ref="Y7">Data!A1:A3*2</f></c>"#,
        r#"<c r="Y10"><f>Data!A1:A3</f></c>"#,
        r#"<c r="Y11"><f>_xlfn.STDEV.P(Data!A1:A5)</f></c>"#,
    ] {
        assert!(xml.contains(expected), "{expected} in {xml}");
    }
    // The workbook's metadata part already holds the dynamic-array record (cm 1): it is kept.
    assert_eq!(
        part(&saved, "xl/metadata.xml"),
        part(&bytes, "xl/metadata.xml")
    );
    let reloaded = load(&saved);
    let calc = sheet(&reloaded, "Calc");
    for (address, kind) in [("Y1", true), ("Y7", true), ("Y4", false)] {
        assert_eq!(
            reloaded
                .model()
                .definitions()
                .array(at(calc, address))
                .map(|array| array.kind()),
            kind.then_some(ArrayKind::Dynamic { collapsed: false }),
            "{address}"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_authoring__a_metadata_part_without_the_record_gains_it() {
    // OxDoc's rich-error fixture: a metadata part with only XLRICHVALUE value metadata.
    let bytes = oxdoc_package("w010-rich-error-cell-edit");
    let loaded = load(&bytes);
    let first = loaded.model().sheets()[0].id();
    let model = edited(
        &loaded,
        vec![
            WorkbookOp::SetArray {
                array: calc_doc::model::ArrayFormula::new(
                    calc_doc::model::value::GridArea::cell(at(first, "H1")),
                    ArrayKind::Dynamic { collapsed: false },
                ),
                input: formula("SEQUENCE(3)"),
            },
            // D1 calls IMAGE, which the capture adapter's isolation refuses to open, so the
            // saved package's Excel reopen goes through `cargo xtask capture` without it.
            WorkbookOp::Clear {
                area: calc_doc::model::value::GridArea::cell(at(first, "D1")),
            },
        ],
    );
    let (saved, _) = save_model(&loaded, &model);
    keep_for_excel("d1_authored_metadata_appended.xlsx", &saved);
    let metadata = part_text(&saved, "xl/metadata.xml");
    assert!(
        metadata.contains(r#"<metadataTypes count="2">"#)
            && metadata.contains(r#"<metadataType name="XLDAPR""#)
            && metadata.contains(
                r#"<cellMetadata count="1"><bk><rc t="2" v="0"/></bk></cellMetadata><valueMetadata"#
            ),
        "{metadata}"
    );
    let xml = part_text(&saved, "xl/worksheets/sheet1.xml");
    assert!(
        xml.contains(r#"<c r="H1" cm="1"><f t="array" ref="H1">_xlfn.SEQUENCE(3)</f></c>"#),
        "{xml}"
    );
    // The appended record resolves, and the rich errors' records still do.
    let reloaded = load(&saved);
    let first = reloaded.model().sheets()[0].id();
    assert_eq!(
        reloaded
            .model()
            .definitions()
            .array(at(first, "H1"))
            .map(|array| array.kind()),
        Some(ArrayKind::Dynamic { collapsed: false })
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_authoring__error_constants_are_written_as_excel_holds_them() {
    let loaded = load(&fixture("../cdoc_m1_2/d1.saved.xlsx"));
    let calc = sheet(&loaded, "Calc");
    let set = |code| WorkbookOp::SetCell {
        at: at(calc, "Z9"),
        input: CellInput::Error(code),
    };
    // A pasted value can be a newer error (Excel 16.0.20625, dc-v3ikr.56).
    for code in [
        WorksheetErrorCode::Spill,
        WorksheetErrorCode::Calc,
        WorksheetErrorCode::Field,
        WorksheetErrorCode::Blocked,
        WorksheetErrorCode::Connect,
        WorksheetErrorCode::GettingData,
        WorksheetErrorCode::Busy,
    ] {
        let (saved, _) = save_model(&loaded, &edited(&loaded, vec![set(code)]));
        let again = load(&saved);
        let read = again.model().cell(at(sheet(&again, "Calc"), "Z9"));
        assert_eq!(read, Some(&CellInput::Error(code)));
    }
    // #BUSY! has the error type that Excel for Mac 16.118 writes for one typed in a cell.
    let (saved, _) = save_model(&loaded, &edited(&loaded, vec![set(WorksheetErrorCode::Busy)]));
    let values = part_text(&saved, "xl/richData/rdrichvalue.xml");
    assert!(values.contains("<v>15</v>"), "{values}");
    // A formula whose value is #BUSY! may still wait for it, and is written without one, as before.
    let input = formula("1+1");
    let model = edited(&loaded, vec![WorkbookOp::SetCell { at: at(calc, "Z9"), input }]);
    let values = std::collections::BTreeMap::from([(at(calc, "Z9"), calc_doc::model::CachedValue::Error(WorksheetErrorCode::Busy))]);
    let mut saved = Vec::new();
    let prepared = calc_doc::prepare_save(&loaded.snapshot_with_values(&model, values), &calc_doc::SavePolicy::default()).unwrap();
    calc_doc::write(prepared, &mut saved).unwrap();
    let sheet_part = part_text(&saved, "xl/worksheets/sheet2.xml");
    assert!(sheet_part.contains(r#"<c r="Z9"><f>1+1</f></c>"#), "{sheet_part}");
    assert!(!part_text(&saved, "xl/richData/rdrichvalue.xml").contains("<v>15</v>"));
    // The classic errors are written as their literals.
    let model = edited(
        &loaded,
        vec![WorkbookOp::SetCell {
            at: at(calc, "Z9"),
            input: CellInput::Error(WorksheetErrorCode::NA),
        }],
    );
    let (saved, _) = save_model(&loaded, &model);
    assert!(
        part_text(&saved, "xl/worksheets/sheet2.xml")
            .contains(r#"<c r="Z9" t="e"><v>#N/A</v></c>"#)
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_authoring__a_value_for_a_cell_without_a_formula_is_refused() {
    let loaded = load(&fixture("../cdoc_m1_2/d1.saved.xlsx"));
    let calc = sheet(&loaded, "Calc");
    let model = edited(
        &loaded,
        vec![WorkbookOp::SetCell {
            at: at(calc, "U2"),
            input: number(8.0),
        }],
    );
    let values = std::collections::BTreeMap::from([(
        at(calc, "U2"),
        calc_doc::model::CachedValue::Number(calc_doc::model::FiniteNumber::new(8.0).unwrap()),
    )]);
    let refused = calc_doc::prepare_save(
        &loaded.snapshot_with_values(&model, values),
        &calc_doc::SavePolicy::default(),
    )
    .map(|_| ());
    assert_eq!(
        refused,
        Err(calc_doc::SaveRefusal::ValueWithoutFormula {
            part: "xl/worksheets/sheet2.xml".to_owned(),
            row: 2,
            column: 21,
        })
    );
}

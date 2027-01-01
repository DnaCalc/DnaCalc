//! dc-ndi (D1): OxDoc's conformance fixtures (OxDoc c103183, crates/oxdoc-conformance/fixtures,
//! copied under tests/fixtures/d1/oxdoc/), each zipped from its parts in memory as OxDoc's
//! conformance harness does, loaded and saved through calc_doc.
//!
//! - w010-rich-error-cell-edit: rich errors behind `vm` (#FIELD!, #CALC!, a rich #VALUE!), as
//!   OxDoc's value_metadata_edit cases resolve them;
//! - w010-styled-cell-edit: styled cells and a dynamic-array anchor (cm) through a value edit, as
//!   OxDoc's styled_cell_edit cases keep them;
//!   this hand-written fixture does not open in Excel 16.0.20430 even as it is (a normal load
//!   fails; its metadata type carries `copyCell` where Excel writes `copy`), so it shows
//!   calc-doc's behaviour, not an Excel round trip;
//! - w010-cell-add: cells added into gaps, new rows and a property-only row;
//! - c1-preservation: a defined name, a table, a style table, a calculation chain and parts no
//!   save touches (VBA, pivot, drawing, custom XML).

mod cdoc_m1_1_support;

use calc_doc::model::value::{GridArea, WorksheetErrorCode};
use calc_doc::model::{ArrayKind, CachedValue, CellInput, NameScope, WorkbookOp};
use cdoc_m1_1_support::d1::*;

fn cache(
    loaded: &calc_doc::LoadedWorkbook,
    sheet_name: &str,
    address: &str,
) -> Option<CachedValue> {
    let key = at(sheet(loaded, sheet_name), address);
    loaded
        .sheet(key.sheet())
        .unwrap()
        .formula(key.row(), key.column())
        .and_then(|record| record.cache())
        .map(|cache| cache.value().clone())
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_oxdoc__rich_errors_resolve_through_value_metadata() {
    let bytes = oxdoc_package("w010-rich-error-cell-edit");
    let loaded = load(&bytes);
    let name =
        String::from_utf16_lossy(loaded.model().sheets()[0].name().text().utf16_code_units());
    let error = |code| Some(CachedValue::Error(code));
    // B1 FIELDVALUE: errorType 12; C1 BYCOL: 13; D1 IMAGE: a rich #VALUE! (2); E1 LAMBDA: 13.
    assert_eq!(
        cache(&loaded, &name, "B1"),
        error(WorksheetErrorCode::Field)
    );
    assert_eq!(cache(&loaded, &name, "C1"), error(WorksheetErrorCode::Calc));
    assert_eq!(
        cache(&loaded, &name, "D1"),
        error(WorksheetErrorCode::Value)
    );
    assert_eq!(cache(&loaded, &name, "E1"), error(WorksheetErrorCode::Calc));
    // F1 is a classic error constant without vm.
    let f1 = at(sheet(&loaded, &name), "F1");
    assert_eq!(
        loaded.model().cell(f1),
        Some(&CellInput::Error(WorksheetErrorCode::Div0))
    );
    assert_eq!(save_untouched(&bytes), bytes);
    // A value edit: the formula cells lose vm with their cached values; E1 keeps its style.
    let model = edited(
        &loaded,
        vec![WorkbookOp::SetCell {
            at: at(sheet(&loaded, &name), "A1"),
            input: number(4.0),
        }],
    );
    let (saved, _) = save_model(&loaded, &model);
    keep_for_excel("d1_oxdoc_rich_error_edit.xlsx", &saved);
    let xml = part_text(&saved, "xl/worksheets/sheet1.xml");
    assert!(xml.contains(r#"<c r="A1"><v>4</v></c>"#), "{xml}");
    assert!(
        xml.contains(r#"<c r="B1"><f>_xlfn.FIELDVALUE(A1,"Price")</f></c>"#),
        "{xml}"
    );
    assert!(
        xml.contains(r#"<c r="E1" s="1"><f>_xlfn.LAMBDA(1)</f></c>"#),
        "{xml}"
    );
    assert!(!xml.contains("vm="), "{xml}");
    assert_eq!(
        part(&saved, "xl/metadata.xml"),
        part(&bytes, "xl/metadata.xml")
    );
}

/// The errors that a save with values finds as the file had them keep their reasons: which field, which kind of #CALC!.
/// One that is another error now has none.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_edit_elsewhere_leaves_the_reasons_of_errors() {
    let bytes = oxdoc_package("w010-rich-error-cell-edit");
    let loaded = load(&bytes);
    let name = String::from_utf16_lossy(loaded.model().sheets()[0].name().text().utf16_code_units());
    let id = sheet(&loaded, &name);
    let model = edited(&loaded, vec![WorkbookOp::SetCell { at: at(id, "H10"), input: number(12.0) }]);
    let mut values: std::collections::BTreeMap<_, _> = [(1, 2), (1, 3), (1, 4), (1, 5)]
        .map(|(row, column)| (calc_doc::model::value::CellKey::new(id, row, column).unwrap(), loaded.sheet(id).unwrap().formula(row, column).unwrap().cache().unwrap().value().clone()))
        .into();
    values.insert(at(id, "E1"), CachedValue::Error(WorksheetErrorCode::Div0));
    let plan = calc_doc::prepare_save(&loaded.snapshot_with_values(&model, values), &calc_doc::SavePolicy::default()).unwrap();
    let mut saved = Vec::new();
    calc_doc::write(plan, &mut saved).unwrap();
    let source = part_text(&bytes, "xl/worksheets/sheet1.xml");
    let xml = part_text(&saved, "xl/worksheets/sheet1.xml");
    let reason = |xml: &str, cell: &str| {
        let tag = xml.split(&format!("<c r=\"{cell}\"")).nth(1).unwrap().split('>').next().unwrap();
        tag.split("vm=\"").nth(1).map(|rest| rest.split('"').next().unwrap().to_owned())
    };
    for cell in ["B1", "C1", "D1"] {
        assert!(reason(&source, cell).is_some() && reason(&xml, cell) == reason(&source, cell), "{cell}: {xml}");
    }
    assert_eq!(reason(&xml, "E1"), None, "{xml}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_oxdoc__styled_cells_and_an_anchor_survive_a_value_edit() {
    let bytes = oxdoc_package("w010-styled-cell-edit");
    keep_for_excel("d1_oxdoc_styled_source.xlsx", &bytes);
    let loaded = load(&bytes);
    let name =
        String::from_utf16_lossy(loaded.model().sheets()[0].name().text().utf16_code_units());
    let id = sheet(&loaded, &name);
    let array = loaded.model().definitions().array(at(id, "E1")).copied();
    assert_eq!(
        array.map(|array| (array.area(), array.kind())),
        Some((
            GridArea::cell(at(id, "E1")),
            ArrayKind::Dynamic { collapsed: false }
        ))
    );
    let records = loaded.sheet(id).unwrap();
    assert_eq!(
        [(1, 1), (1, 2), (1, 3), (1, 4), (1, 5), (1, 7), (2, 1)].map(|(r, c)| records.style(r, c)),
        [1, 2, 1, 3, 1, 2, 1]
    );
    let model = edited(
        &loaded,
        vec![WorkbookOp::SetCell {
            at: at(id, "A1"),
            input: number(13.0),
        }],
    );
    let (saved, _) = save_model(&loaded, &model);
    keep_for_excel("d1_oxdoc_styled_edit.xlsx", &saved);
    let xml = part_text(&saved, "xl/worksheets/sheet1.xml");
    assert!(xml.contains(r#"<c r="A1" s="1"><v>13</v></c>"#), "{xml}");
    assert!(
        xml.contains(r#"<c r="E1" s="1" cm="1"><f t="array" ref="E1">_xlfn.SEQUENCE(1)</f></c>"#),
        "{xml}"
    );
    assert!(xml.contains(r#"<c r="G1" s="2"/>"#), "{xml}");
    for name in ["xl/metadata.xml", "xl/styles.xml", "xl/sharedStrings.xml"] {
        assert_eq!(part(&saved, name), part(&bytes, name), "{name}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_oxdoc__cells_are_added_into_gaps_and_new_rows() {
    let bytes = oxdoc_package("w010-cell-add");
    let loaded = load(&bytes);
    let name =
        String::from_utf16_lossy(loaded.model().sheets()[0].name().text().utf16_code_units());
    let id = sheet(&loaded, &name);
    let model = edited(
        &loaded,
        vec![
            WorkbookOp::SetCell {
                at: at(id, "B1"),
                input: number(5.0),
            },
            WorkbookOp::SetCell {
                at: at(id, "A3"),
                input: formula("A1+B1"),
            },
            WorkbookOp::SetCell {
                at: at(id, "B4"),
                input: number(6.0),
            },
            WorkbookOp::SetArray {
                array: calc_doc::model::ArrayFormula::new(
                    calc_doc::model::value::GridArea::cell(at(id, "C6")),
                    ArrayKind::Dynamic { collapsed: false },
                ),
                input: formula("SEQUENCE(2)"),
            },
        ],
    );
    let (saved, _) = save_model(&loaded, &model);
    keep_for_excel("d1_oxdoc_cell_add.xlsx", &saved);
    let reloaded = load(&saved);
    let id = sheet(&reloaded, &name);
    assert_eq!(reloaded.model().cell(at(id, "B1")), Some(&number(5.0)));
    assert_eq!(
        formula_text(reloaded.model().cell(at(id, "A3"))).as_deref(),
        Some("A1+B1")
    );
    assert_eq!(reloaded.model().cell(at(id, "B4")), Some(&number(6.0)));
    // An authored SEQUENCE is written as Excel writes it: a dynamic array with its prefix, over a
    // metadata part this package did not have.
    assert_eq!(
        formula_text(reloaded.model().cell(at(id, "C6"))).as_deref(),
        Some("_xlfn.SEQUENCE(2)")
    );
    assert_eq!(
        reloaded
            .model()
            .definitions()
            .array(at(id, "C6"))
            .map(|array| array.kind()),
        Some(ArrayKind::Dynamic { collapsed: false })
    );
    let xml = part_text(&saved, "xl/worksheets/sheet1.xml");
    assert!(xml.contains(r#"<dimension ref="A1:C6"/>"#), "{xml}");
    // The formula set changed, so the chain is gone.
    assert!(part(&saved, "xl/calcChain.xml").is_none());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_oxdoc__names_tables_styles_and_untouched_parts() {
    let bytes = oxdoc_package("c1-preservation");
    let loaded = load(&bytes);
    let model = loaded.model();
    let names = model.definitions().names();
    assert_eq!(names.len(), 1);
    assert_eq!(
        (
            names[0].name.as_str(),
            names[0].scope,
            names[0].formula.as_str()
        ),
        ("DataRange", NameScope::Workbook, "C1!$A$1:$B$1")
    );
    let id = sheet(&loaded, "C1");
    let tables = model.definitions().tables();
    assert_eq!(tables.len(), 1);
    assert_eq!(
        (
            tables[0].name.as_str(),
            tables[0].display_name.as_str(),
            tables[0].area,
            tables[0].header_rows,
            tables[0].totals_rows
        ),
        (
            "C1Table",
            "C1Table",
            GridArea::new(at(id, "A1"), at(id, "B1")).unwrap(),
            1,
            0
        )
    );
    let styles = loaded.styles();
    assert_eq!(styles.cell_formats.len(), 2);
    assert_eq!(styles.number_format_code(1), Some("#,##0.000"));
    assert_eq!(styles.number_format_code(0), Some("General"));
    assert_eq!(loaded.sheet(id).unwrap().style(1, 1), 1);
    assert_eq!(save_untouched(&bytes), bytes);
    // An edit outside the table keeps every part the edit does not touch byte for byte.
    let model = edited(
        &loaded,
        vec![WorkbookOp::SetCell {
            at: at(id, "E5"),
            input: number(1.0),
        }],
    );
    let (saved, _) = save_model(&loaded, &model);
    for name in [
        "xl/vbaProject.bin",
        "xl/tables/table1.xml",
        "xl/styles.xml",
        "xl/drawings/drawing1.xml",
        "xl/pivotTables/pivotTable1.xml",
        "xl/pivotCache/pivotCacheDefinition1.xml",
        "customXml/item1.xml",
        "xl/calcChain.xml",
    ] {
        assert_eq!(part(&saved, name), part(&bytes, name), "{name}");
    }
    let xml = part_text(&saved, "xl/worksheets/sheet1.xml");
    assert!(
        xml.contains(r#"<conditionalFormatting sqref="A1:B1">"#),
        "{xml}"
    );
    assert!(
        part_text(&saved, "xl/workbook.xml")
            .contains(r#"<definedName name="DataRange">C1!$A$1:$B$1</definedName>"#)
    );
}

/// The embedded copy of the OxDoc fixtures holds every file under each fixture's `parts`
/// directory, and no other.
///
/// Native-only: it lists the fixture directories on disk, which a browser cannot read.
#[test]
fn d1_oxdoc__every_fixture_part_is_embedded() {
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).expect("a fixture directory") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let name = path.strip_prefix(root).expect("under the root");
                out.push(name.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let oxdoc = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/d1/oxdoc");
    let mut on_disk: Vec<(String, Vec<String>)> = Vec::new();
    for entry in std::fs::read_dir(&oxdoc).expect("the OxDoc fixtures") {
        let fixture = entry.expect("an entry").path();
        if !fixture.is_dir() {
            continue;
        }
        let parts_dir = fixture.join("parts");
        let mut parts = Vec::new();
        walk(&parts_dir, &parts_dir, &mut parts);
        parts.sort();
        let name = fixture
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        on_disk.push((name, parts));
    }
    on_disk.sort();
    let mut embedded: Vec<(String, Vec<String>)> = oxdoc_contents()
        .into_iter()
        .map(|(name, parts)| {
            let mut parts: Vec<String> = parts.into_iter().map(str::to_owned).collect();
            parts.sort();
            (name.to_owned(), parts)
        })
        .collect();
    embedded.sort();
    assert_eq!(embedded, on_disk);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_bctq__template_conversion_preserves_every_package_part_and_declares_kind() {
    use calc_doc::{SaveFormat, SavePolicy, SpreadsheetFormat as F};
    // Existing fixtures cover themes, CF/DV, tables, print/protection, names and VBA.
    for original in [
        include_bytes!("fixtures/dc_5sr/features.xlsx").as_slice(),
        include_bytes!("../../calc-host/tests/fixtures/dc_6yw/conditional-formats.xlsx").as_slice(),
        include_bytes!("../../calc-host/tests/fixtures/dc_6yw/data-validation.xlsx").as_slice(),
        oxdoc_package("c1-preservation").as_slice(),
    ] {
        let source = open(original);
        let mut current = original.to_vec();
        for kind in [F::Xltm, F::Xlsm, F::Xltm] {
            let document = open(&current);
            let policy = SavePolicy {
                format: SaveFormat::Spreadsheet(kind),
                ..Default::default()
            };
            let plan = calc_doc::prepare_save(&document.snapshot(), &policy).unwrap();
            let mut output = Vec::new();
            calc_doc::write(plan, &mut output).unwrap();
            let saved = open(&output);
            assert_eq!(load(&output).spreadsheet_format(), kind);
            assert_eq!(
                saved.package().parts().len(),
                source.package().parts().len()
            );
            for p in source.package().parts() {
                if p.name() != "[Content_Types].xml" {
                    assert_eq!(
                        saved.package().read_part(p.name()).unwrap(),
                        source.package().read_part(p.name()).unwrap(),
                        "{:?}: {}",
                        kind,
                        p.name()
                    );
                }
            }
            current = output;
        }
    }
    let mut current = calc_doc::blank_package();
    for kind in [F::Xltx, F::Xlsx, F::Xltx, F::Xltm, F::Xltx] {
        let document = open(&current);
        let mut output = Vec::new();
        calc_doc::write(
            calc_doc::prepare_save(
                &document.snapshot(),
                &SavePolicy {
                    format: SaveFormat::Spreadsheet(kind),
                    ..Default::default()
                },
            )
            .unwrap(),
            &mut output,
        )
        .unwrap();
        let loaded = load(&output);
        assert_eq!(loaded.spreadsheet_format(), kind);
        assert_eq!(
            loaded.spreadsheet_format().is_template(),
            matches!(kind, F::Xltx | F::Xltm)
        );
        assert_eq!(
            loaded.model().definitions().macro_enabled(),
            kind.macro_enabled()
        );
        current = output;
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_bctq__macro_free_save_refuses_before_writing() {
    use calc_doc::{SaveFormat, SavePolicy, SpreadsheetFormat as F};
    let bytes = oxdoc_package("c1-preservation");
    let document = open(&bytes);
    for kind in [F::Xlsx, F::Xltx] {
        assert!(matches!(
            calc_doc::prepare_save(
                &document.snapshot(),
                &SavePolicy {
                    format: SaveFormat::Spreadsheet(kind),
                    ..Default::default()
                }
            ),
            Err(calc_doc::SaveRefusal::MacroLoss { owner: "dc-bctq" })
        ));
    }
    assert_eq!(save_untouched(&bytes), bytes);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn oxdoc_package_relationships_and_feature_parts_survive_a_cell_edit() {
    for fixture in [
        "w005-structure-customxml",
        "w008-drawing-form-controls",
        "w009-review-metadata",
    ] {
        let bytes = oxdoc_package(fixture);
        let loaded = load(&bytes);
        let source = open(&bytes);
        let sheet = &loaded.sheets()[0];
        let key = at(sheet.id(), "A1");
        let model = edited(
            &loaded,
            vec![WorkbookOp::SetCell {
                at: key,
                input: number(17.0),
            }],
        );
        let (saved, _) = save_model(&loaded, &model);
        assert_eq!(
            load(&saved).model().cell(key),
            Some(&number(17.0)),
            "{fixture}"
        );
        let reopened = open(&saved);
        for original in source.package().parts() {
            let name = original.name();
            if name == sheet.part().name() {
                continue;
            }
            assert_eq!(
                reopened.package().read_part(name).unwrap(),
                source.package().read_part(name).unwrap(),
                "{fixture} part {name}"
            );
        }
        if fixture == "w005-structure-customxml" {
            let sheet_xml = part_text(&saved, sheet.part().name());
            for fragment in [
                "<pane ",
                "<selection ",
                "<mergeCell ",
                "<hyperlink ",
                "<dataValidation ",
                "<autoFilter ",
                "<sortState ",
            ] {
                assert!(sheet_xml.contains(fragment), "{fixture} lost {fragment}");
            }
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn oxdoc_shared_string_edit_preserves_rich_and_phonetic_entries() {
    let bytes = oxdoc_package("w010-shared-strings-edit");
    let loaded = load(&bytes);
    let id = loaded.sheets()[0].id();
    let cell = at(id, "A1");
    let replacement = calc_doc::model::CellInput::Text(
        calc_doc::model::CellText::new(calc_doc::model::value::ExcelText::from_interop_assignment(
            "edited",
        ))
        .unwrap(),
    );
    let model = edited(
        &loaded,
        vec![WorkbookOp::SetCell {
            at: cell,
            input: replacement.clone(),
        }],
    );
    let (saved, _) = save_model(&loaded, &model);
    let reloaded = load(&saved);
    assert_eq!(reloaded.model().cell(cell), Some(&replacement));
    for address in ["B1", "C1", "D1"] {
        let key = at(id, address);
        assert!(matches!(loaded.model().cell(key), Some(CellInput::Text(_))));
        assert_eq!(
            reloaded.model().cell(key),
            loaded.model().cell(key),
            "{address}"
        );
    }
    let original = part_text(&bytes, "xl/sharedStrings.xml");
    let saved = part_text(&saved, "xl/sharedStrings.xml");
    assert_eq!(original.matches("</si>").count(), 4);
    assert_eq!(saved.matches("</si>").count(), 5);
    // The text that only the edited cell had is gone from the file; the others stay as they were.
    for entry in original.match_indices("<si>").skip(1).map(|(start, _)| {
        let end = original[start..].find("</si>").unwrap();
        &original[start..start + end + "</si>".len()]
    }) {
        assert!(saved.contains(entry), "shared string changed: {entry}");
    }
}

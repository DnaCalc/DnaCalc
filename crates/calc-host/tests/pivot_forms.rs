//! A PivotTable that starts empty and is filled one field at a time (dc-2y7n7).

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

use super::pivot_filters::{cell, open};
use super::pivot_m5::{commit, refresh, saved};
use calc_host::value::{CellKey, GridArea, SheetId};
use calc_host::value::CoreRef;
use calc_host::{HostSession, PivotFields, PivotValueField, ProjectedValue, ProjectionRequest, SkinIntent, WorkbookCommand, project};

const PLAIN: &[u8] = include_bytes!("fixtures/pivot/filters/plain.xlsx");
const SOURCE: &str = "Region,Product,Quarter,Amount,Qty/North,Pen,Q1,10,1/North,Ink,Q2,20,2/South,Pen,Q1,30,3/\
    South,Ink,Q2,40,4/West,Pen,Q2,50,5/North,Pen,Q2,60,6/West,Ink,Q1,70,7/South,Pen,Q2,80,8";

/// A workbook with the source, and an empty PivotTable on a worksheet of its own.
fn started(fields: &PivotFields) -> HostSession {
    let mut book = open(PLAIN);
    let first = book.host().model().definitions().pivots().tables().next().unwrap().area;
    assert!(book.dispatch(SkinIntent::Edit { edits: vec![calc_host::CellEdit::Clear { area: first }] }).accepted());
    let sheet = first.first().sheet();
    let mut last = CellKey::new(sheet, 60, 1).unwrap();
    for (row, line) in SOURCE.split('/').enumerate() {
        for (column, text) in line.split(',').enumerate() {
            last = CellKey::new(sheet, 60 + row as u32, 1 + column as u32).unwrap();
            assert!(book.dispatch(SkinIntent::EnterCell { at: last, text: text.into() }).accepted());
        }
    }
    let source = GridArea::new(CellKey::new(sheet, 60, 1).unwrap(), last).unwrap();
    let made = book.prepare_pivot_on_new_sheet(source, sheet, fields).unwrap();
    commit(&mut book, made.edits);
    let model = book.host().model();
    let place = |id: SheetId| model.sheets().iter().position(|sheet| sheet.id() == id);
    assert_eq!(place(made.sheet).map(|place| place + 1), place(sheet), "left of the source");
    assert_eq!(model.definitions().pivots().tables().next().unwrap().area.first(), made.at);
    book
}

/// The PivotTable with its report filters: its range, then each row's cells.
fn shown(book: &HostSession) -> String {
    let table = book.host().model().definitions().pivots().tables().next().unwrap();
    let (first, last) = (table.area.first(), table.area.last());
    let name = |at: CellKey| format!("{}{}", char::from(b'A' + (at.column() - 1) as u8), at.row());
    let top = if table.page_fields.is_empty() { first.row() } else { first.row() - 1 - table.page_fields.len() as u32 };
    let rows: Vec<String> = (top..=last.row()).map(|row| {
        (first.column()..=last.column().max(2)).map(|column| cell(book, CellKey::new(first.sheet(), row, column).unwrap()))
            .collect::<Vec<_>>().join("|")
    }).collect();
    format!("{}:{}: {}", name(first), name(last), rows.join(" / "))
}

fn lay(book: &mut HostSession, rows: &[i32], columns: &[i32], values: &[(Option<u32>, u32)], pages: &[u32]) {
    let table = book.host().model().definitions().pivots().tables().next().unwrap().clone();
    let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotSetLayout {
        sheet: table.area.sheet(),
        revision: book.host().revision().get(),
        part: table.part,
        rows: rows.to_vec(),
        columns: columns.to_vec(),
        pages: pages.to_vec(),
        values: Some(values.iter().map(|&(existing, field)| PivotValueField {
            existing, field, subtotal: "sum".into(), caption: String::new(),
        }).collect()),
    }));
    assert!(receipt.accepted(), "{receipt:?}");
}

/// What shows after saving and opening again is what showed before, also after a refresh.
fn reopens(book: &mut HostSession) {
    let before = shown(book);
    let mut again = open(&saved(book));
    let table = |book: &HostSession| book.host().model().definitions().pivots().tables().next().unwrap().clone();
    let corners = |area: GridArea| [area.first(), area.last()].map(|at| (at.row(), at.column()));
    let (now, then) = (table(&again), table(book));
    assert_eq!(now.unsupported, Vec::<String>::new());
    assert_eq!((corners(now.area), &now.row_fields, &now.column_fields, &now.page_fields), (corners(then.area), &then.row_fields, &then.column_fields, &then.page_fields));
    assert_eq!((&now.row_items, &now.col_items), (&then.row_items, &then.col_items));
    assert_eq!(shown(&again), before);
    refresh(&mut again).unwrap();
    assert_eq!(shown(&again), before);
}

#[test]
/// Native-only: opens a workbook file of the fixture set.
fn dc_2y7n7__a_pivot_table_starts_empty_and_is_filled_one_field_at_a_time() {
    let mut book = started(&PivotFields::default());
    assert!(shown(&book).starts_with("A3:C20: || / || /"), "{}", shown(&book));
    reopens(&mut book);
    for (rows, columns, values, pages, want) in STEPS {
        lay(&mut book, rows, columns, values, pages);
        assert_eq!(shown(&book).trim_end_matches([' ', '/', '|']), want);
        reopens(&mut book);
    }
}

type Step = (&'static [i32], &'static [i32], &'static [(Option<u32>, u32)], &'static [u32], &'static str);
const STEPS: [Step; 9] = [
    (&[0], &[], &[], &[], "A3:A7: Row Labels| / North| / South| / West| / Grand Total"),
    (&[0, 1], &[], &[], &[], "A3:A13: Row Labels| / North| / Ink| / Pen| / South| / Ink| / Pen| / West| / Ink| / Pen| / Grand Total"),
    (&[0, 1], &[2], &[], &[], "A3:D14: |Column Labels|| / Row Labels|Q1|Q2|Grand Total / North||| / Ink||| / Pen||| / South||| / Ink||| / Pen||| / West||| / Ink||| / Pen||| / Grand Total"),
    (&[0, 1], &[2], &[(None, 3)], &[], "A3:D14: Sum of Amount|Column Labels|| / Row Labels|Q1|Q2|Grand Total / North|10|80|90 / Ink||20|20 / Pen|10|60|70 / South|30|120|150 / Ink||40|40 / Pen|30|80|110 / West|70|50|120 / Ink|70||70 / Pen||50|50 / Grand Total|110|250|360"),
    (&[0, 1], &[2, -2], &[(Some(0), 3), (None, 4)], &[], "A3:G15: |Column Labels||||| / |Q1||Q2||Total Sum of Amount|Total Sum of Qty / Row Labels|Sum of Amount|Sum of Qty|Sum of Amount|Sum of Qty|| / North|10|1|80|8|90|9 / Ink|||20|2|20|2 / Pen|10|1|60|6|70|7 / South|30|3|120|12|150|15 / Ink|||40|4|40|4 / Pen|30|3|80|8|110|11 / West|70|7|50|5|120|12 / Ink|70|7|||70|7 / Pen|||50|5|50|5 / Grand Total|110|11|250|25|360|36"),
    (&[0, -2], &[], &[(Some(0), 3), (Some(1), 4)], &[1, 2], "A4:B15: Product|(All) / Quarter|(All) / | / Row Labels| / North| / Sum of Amount|90 / Sum of Qty|9 / South| / Sum of Amount|150 / Sum of Qty|15 / West| / Sum of Amount|120 / Sum of Qty|12 / Total Sum of Amount|360 / Total Sum of Qty|36"),
    (&[], &[], &[(Some(0), 3)], &[1, 2], "A4:A5: Product|(All) / Quarter|(All) / | / Sum of Amount| / 360"),
    (&[], &[], &[], &[1], "A4:A4: Product|(All)"),
    (&[], &[], &[], &[], "A4:C21:"),
];

#[test]
/// Native-only: opens a workbook file of the fixture set.
fn dc_2y7n7__report_filters_find_room_above_a_new_pivot_table_and_keep_the_item_chosen() {
    let mut book = started(&PivotFields { rows: vec![1], values: vec![(3, "sum".into()), (3, "sum".into())], pages: vec![0, 2], ..Default::default() });
    assert_eq!(shown(&book), "A4:C7: Region|(All)| / Quarter|(All)| / || / Row Labels|Sum of Amount|Sum of Amount2 / Ink|130|130 / Pen|230|230 / Grand Total|360|360");
    let sheet = book.host().model().definitions().pivots().tables().next().unwrap().area.first().sheet();
    let filter = CellKey::new(sheet, 1, 2).unwrap();
    let choices = calc_host::pivot_field_choices(book.host(), filter, Some(0)).unwrap();
    let south = choices.items.iter().find(|item| item.1 == "South").unwrap().0;
    let edits = calc_host::prepare_pivot_filter(book.host(), filter, 0, &[south]).unwrap().unwrap();
    commit(&mut book, edits);
    reopens(&mut book);
    // Quarter goes to the columns, and the item chosen for Region stays.
    lay(&mut book, &[1], &[2], &[(Some(0), 3)], &[0]);
    assert_eq!(shown(&book), "A4:D8: Region|South|| / ||| / Sum of Amount|Column Labels|| / Row Labels|Q1|Q2|Grand Total / Ink||40|40 / Pen|30|80|110 / Grand Total|30|120|150");
    reopens(&mut book);
}

#[test]
/// Native-only: opens a workbook file of the fixture set.
fn dc_2y7n7__a_report_filter_without_room_leaves_one_cell_until_there_is_room() {
    let mut book = started(&PivotFields { rows: vec![0], values: vec![(3, "sum".into())], ..Default::default() });
    let laid = "Row Labels|Sum of Amount / North|90 / South|150 / West|120 / Grand Total|360";
    assert_eq!(shown(&book), format!("A3:B7: {laid}"));
    let sheet = book.host().model().definitions().pivots().tables().next().unwrap().area.first().sheet();
    let [above, corner] = [1, 3].map(|row| CellKey::new(sheet, row, 1).unwrap());
    assert!(book.dispatch(SkinIntent::EnterCell { at: above, text: "Mine".into() }).accepted());
    let table = |book: &HostSession| book.host().model().definitions().pivots().tables().next().unwrap().clone();
    let one_cell = |book: &HostSession| {
        let table = table(book);
        assert!(table.collapsed && table.area == GridArea::cell(corner), "{:?}", table.area);
        assert_eq!((table.page_fields.len(), cell(book, above).as_str()), (1, "Mine"));
        assert_eq!(cell(book, CellKey::new(sheet, 4, 1).unwrap()), "");
    };
    // Excel 16.0.20625 shows #SPILL! at once and leaves the text above alone.
    lay(&mut book, &[0], &[], &[(Some(0), 3)], &[1]);
    one_cell(&book);
    // Another layout has no room either, and the text stays.
    lay(&mut book, &[0, 2], &[], &[(Some(0), 3)], &[1]);
    one_cell(&book);
    lay(&mut book, &[0], &[], &[(Some(0), 3)], &[1]);
    // With room again the next change brings the table back with its filter.
    assert!(book.dispatch(SkinIntent::Edit { edits: vec![calc_host::CellEdit::Clear { area: GridArea::cell(above) }] }).accepted());
    refresh(&mut book).unwrap();
    assert_eq!(shown(&book), format!("A3:B7: Product|(All) / | / {laid}"));
    reopens(&mut book);
    // Without the filter there is room beside any text.
    lay(&mut book, &[0], &[], &[(Some(0), 3)], &[]);
    assert!(book.dispatch(SkinIntent::EnterCell { at: above, text: "Mine".into() }).accepted());
    lay(&mut book, &[0], &[], &[(Some(0), 3)], &[1]);
    one_cell(&book);
    lay(&mut book, &[0], &[], &[(Some(0), 3)], &[]);
    assert_eq!(shown(&book), format!("A3:B7: {laid}"));
}

const FORMS: [&[u8]; 5] = [include_bytes!("fixtures/pivot/forms/forms.xlsx"), include_bytes!("fixtures/pivot/forms/forms2.xlsx"),
    include_bytes!("fixtures/pivot/forms/forms3.xlsx"), include_bytes!("fixtures/pivot/forms/subtotals.xlsx"),
    include_bytes!("fixtures/pivot/forms/options.xlsx")];

/// What the file says of the table's place. The range is the area; the file writes it anew.
fn place(table: &calc_doc_model::pivot::PivotTable) -> std::collections::BTreeMap<String, String> {
    let mut place = table.location.clone();
    place.remove("ref");
    place
}

/// Every nonempty cell around the PivotTable with its number format, the table's place, and its rows and columns.
fn drawn(book: &HostSession, name: &str) -> (Vec<String>, calc_doc_model::pivot::PivotTable) {
    let table = book.host().model().definitions().pivots().tables().find(|table| table.name == name).unwrap().clone();
    let sheet = table.area.first().sheet();
    let mut cells = Vec::new();
    for row in 1..=45 {
        for column in 1..=16 {
            let at = CellKey::new(sheet, row, column).unwrap();
            let value = cell(book, at);
            if !value.is_empty() {
                cells.push(format!("{}{row}={value} [{}]", char::from(b'A' + column as u8 - 1), book.host().number_format(at).unwrap_or("General")));
            }
        }
    }
    (cells, table)
}

#[test]
/// Native-only: opens Excel-saved workbook files of the fixture set.
fn dc_2y7n7__every_form_of_a_pivot_table_is_laid_out_as_excel_does() {
    let mut wrong = Vec::new();
    for bytes in FORMS {
        let names: Vec<String> = open(bytes).host().model().definitions().pivots().tables().map(|table| table.name.clone()).collect();
        let mut book = open(bytes);
        // One of the records in options.xlsx is a formula.
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        for name in names {
            let (cells, saved) = drawn(&book, &name);
            let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotRefresh {
                sheet: saved.area.first().sheet(), revision: book.host().revision().get(), part: saved.part.clone(),
            }));
            if !receipt.accepted() {
                wrong.push(format!("{name}: {:?}", receipt.error));
                continue;
            }
            let (now, table) = drawn(&book, &name);
            if now != cells {
                let lost: Vec<_> = cells.iter().filter(|cell| !now.contains(cell)).collect();
                let new: Vec<_> = now.iter().filter(|cell| !cells.contains(cell)).collect();
                wrong.push(format!("{name}: cells: Excel {lost:?}, DNA Calc {new:?}"));
            }
            for (what, was, is) in [
                ("area", format!("{:?}", saved.area), format!("{:?}", table.area)),
                ("location", format!("{:?}", place(&saved)), format!("{:?}", place(&table))),
                ("rows", format!("{:?}", saved.row_items), format!("{:?}", table.row_items)),
                ("columns", format!("{:?}", saved.col_items), format!("{:?}", table.col_items)),
                ("fields", format!("{:?}", saved.fields), format!("{:?}", table.fields)),
            ] {
                if was != is {
                    wrong.push(format!("{name}: {what}: Excel {was}, DNA Calc {is}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} differences\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
/// Native-only: opens Excel-saved workbook files of the fixture set.
fn dc_2y7n7__the_design_and_analyze_commands_make_what_excel_makes() {
    use calc_host::{PivotBaseItem, PivotDesign as Design, PivotForm, PivotShowAs as Show, PivotSubtotals, PivotValueChange};
    let form = |form| vec![Design::Form(form)];
    let (outline, tabular) = (form(PivotForm::Outline), form(PivotForm::Tabular));
    let with = |first: &[Design], more: &[Design]| [first, more].concat();
    let bottom = [Design::Subtotals(PivotSubtotals::Bottom)];
    let designs = [
        ("P_compactbottom", "P_compact", bottom.to_vec()),
        ("P_outline", "P_compact", outline.clone()),
        ("P_outlinebottom", "P_compact", with(&outline, &bottom)),
        ("P_outlinerepeat", "P_compact", with(&outline, &[Design::RepeatLabels(true)])),
        ("P_tabular", "P_compact", tabular.clone()),
        ("P_tabularrepeat", "P_compact", with(&tabular, &[Design::RepeatLabels(true)])),
        ("P_compact", "P_tabular", form(PivotForm::Compact)),
        ("P_grandnone", "P_noheadersnobuttons", vec![Design::FieldHeaders(true), Design::GrandTotals { rows: false, columns: false }]),
        ("P_grandrows", "P_grandnone", vec![Design::GrandTotals { rows: true, columns: false }]),
        ("P_grandcolumns", "P_grandnone", vec![Design::GrandTotals { rows: false, columns: true }]),
        ("P_noheadersnobuttons", "P_grandrows", vec![Design::GrandTotals { rows: true, columns: true }, Design::FieldHeaders(false)]),
    ];
    let place = |book: &HostSession, name: &str| book.host().model().definitions().pivots().tables().find(|table| table.name == name).unwrap().area.first();
    // Nothing but the settings says how a table looks, so the two tables agree in all that the file says of them.
    let same = |book: &HostSession, wanted: &str, name: &str| {
        let ((want, saved), (now, table)) = (drawn(book, wanted), drawn(book, name));
        assert_eq!(now, want, "{wanted} from {name}");
        assert_eq!((&table.fields, &table.row_items, &table.col_items), (&saved.fields, &saved.row_items, &saved.col_items), "{wanted}");
        for setting in ["compact", "compactData", "outline", "outlineData", "rowGrandTotals", "colGrandTotals", "showHeaders"] {
            assert_eq!(table.attributes.get(setting), saved.attributes.get(setting), "{wanted}: {setting}");
        }
        assert_eq!(table.data_fields, saved.data_fields, "{wanted}");
        assert_eq!(table.style, saved.style, "{wanted}");
    };
    let again = |book: &mut HostSession| {
        let bytes = saved(book);
        open(&bytes)
    };
    for (wanted, name, designs) in designs {
        let mut book = open(FORMS[0]);
        let at = place(&book, name);
        for design in designs {
            let edits = calc_host::prepare_pivot_design(book.host(), at, &design).unwrap();
            commit(&mut book, edits);
        }
        same(&book, wanted, name);
        same(&again(&mut book), wanted, name);
    }
    // Off, and a blank row, for both row fields; Excel's samples set them for the fields one by one.
    let mut book = open(FORMS[0]);
    let at = place(&book, "P_tabularrepeat");
    for design in [Design::Subtotals(PivotSubtotals::Off), Design::BlankRows(true)] {
        let edits = calc_host::prepare_pivot_design(book.host(), at, &design).unwrap();
        commit(&mut book, edits);
    }
    let book = again(&mut book);
    assert_eq!(drawn(&book, "P_tabularrepeat").0, drawn(&book, "P_tabularrepeatnosubblank").0);
    let look = calc_host::pivot_look(book.host(), at).unwrap();
    assert_eq!((look.form, look.repeats_labels, look.blank_rows, look.subtotals), (PivotForm::Tabular, true, true, PivotSubtotals::Off));

    let mut book = open(FORMS[1]);
    let at = place(&book, "P_nostyle");
    for design in [
        Design::Style(Some("PivotStyleMedium9".into())),
        Design::StyleOptions { row_headers: false, column_headers: false, banded_rows: true, banded_columns: true },
    ] {
        let edits = calc_host::prepare_pivot_design(book.host(), at, &design).unwrap();
        commit(&mut book, edits);
    }
    same(&book, "P_styled", "P_nostyle");
    same(&again(&mut book), "P_styled", "P_nostyle");

    // Every calculation from each other one, back to none, with the number format that Excel gives it.
    let (region, product, quarter) = (Some(0), Some(1), Some(2));
    let shows = [
        ("P_astotal", Show::PercentOfTotal, None, None),
        ("P_asrow", Show::PercentOfRow, None, None),
        ("P_ascolumn", Show::PercentOfColumn, None, None),
        ("P_asparentrow", Show::PercentOfParentRow, None, None),
        ("P_asparentcolumn", Show::PercentOfParentColumn, None, None),
        ("P_asparent", Show::PercentOfParent, region, None),
        ("P_asdifference", Show::Difference, quarter, Some(PivotBaseItem::Item(0))),
        ("P_aspercentof", Show::PercentOf, quarter, Some(PivotBaseItem::Item(0))),
        ("P_aspercentdifference", Show::PercentDifference, quarter, Some(PivotBaseItem::Item(0))),
        ("P_asrunning", Show::RunningTotal, region, None),
        ("P_asrunninginner", Show::RunningTotal, product, None),
        ("P_asrunningpercent", Show::PercentOfRunningTotal, region, None),
        ("P_asranksmall", Show::RankAscending, region, None),
        ("P_asranklarge", Show::RankDescending, product, None),
        ("P_asindex", Show::Index, None, None),
        ("P_asdifferenceprevious", Show::Difference, region, Some(PivotBaseItem::Previous)),
        ("P_aspercentnext", Show::PercentOf, region, Some(PivotBaseItem::Next)),
        ("P_aspercentofregion", Show::PercentOf, region, Some(PivotBaseItem::Item(1))),
    ];
    let names: Vec<&str> = shows.iter().map(|show| show.0).collect();
    let samples = open(FORMS[1]);
    let mut book = open(FORMS[1]);
    let name = "P_twocols";
    let at = place(&book, name);
    lay_named(&mut book, name, &[0, 1], &[2]);
    for (index, (wanted, show, field, item)) in shows.into_iter().enumerate() {
        let change = PivotValueChange { show: Some((show, field, item)), ..Default::default() };
        let edits = calc_host::prepare_pivot_value(book.host(), at, 0, &change).unwrap();
        commit(&mut book, edits);
        let look = calc_host::pivot_value_look(book.host(), at, 0).unwrap();
        assert_eq!(look.show, (show, field, item), "{}", names[index]);
        assert_eq!(drawn(&book, name).0, drawn(&samples, wanted).0, "{wanted}");
        assert_eq!(drawn(&book, name).1.data_fields, drawn(&samples, wanted).1.data_fields, "{wanted}");
        if index % 5 == 0 {
            book = again(&mut book);
            assert_eq!(drawn(&book, name).0, drawn(&samples, wanted).0, "{wanted} opened again");
        }
    }
}

#[test]
/// Native-only: opens Excel-saved workbook files of the fixture set.
fn dc_2y7n7__a_value_field_the_name_and_the_source_change_as_in_excel() {
    let samples = open(FORMS[1]);
    let start = |book: &HostSession, name: &str| {
        book.host().model().definitions().pivots().tables().find(|table| table.name == name).unwrap().area.first()
    };
    // Region by the mean amount, with a caption and a number format.
    let mut book = open(FORMS[1]);
    let name = "P_samevaluetwice";
    let at = start(&book, name);
    let format = calc_host::pivot_value_look(samples.host(), start(&samples, "P_valueformat"), 0).unwrap().number_format;
    let table = drawn(&book, name).1;
    let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotSetLayout {
        sheet: at.sheet(), revision: book.host().revision().get(), part: table.part, rows: vec![0], columns: vec![], pages: vec![],
        values: Some(vec![PivotValueField { existing: Some(0), field: 3, subtotal: "sum".into(), caption: String::new() }]),
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    let change = |change: &mut dyn FnMut(&mut calc_host::PivotValueChange)| {
        let mut made = calc_host::PivotValueChange::default();
        change(&mut made);
        made
    };
    let value = |book: &mut HostSession, wanted: &calc_host::PivotValueChange| -> Result<(), String> {
        let edits = calc_host::prepare_pivot_value(book.host(), at, 0, wanted)?;
        commit(book, edits);
        Ok(())
    };
    value(&mut book, &change(&mut |made| made.subtotal = Some("average".into()))).unwrap();
    assert_eq!(calc_host::pivot_value_look(book.host(), at, 0).unwrap().caption, "Average of Amount");
    for taken in ["Amount", "region"] {
        assert_eq!(value(&mut book, &change(&mut |made| made.caption = Some(taken.into()))).unwrap_err(), "PivotTable field name already exists.");
    }
    value(&mut book, &change(&mut |made| {
        made.caption = Some("Mean amount".into());
        made.number_format = Some(format.clone());
    })).unwrap();
    assert_eq!(drawn(&book, name).0, drawn(&samples, "P_valueformat").0);
    // The caption of the person stays with another summary.
    value(&mut book, &change(&mut |made| made.subtotal = Some("max".into()))).unwrap();
    assert_eq!(calc_host::pivot_value_look(book.host(), at, 0).unwrap().caption, "Mean amount");
    value(&mut book, &change(&mut |made| made.subtotal = Some("average".into()))).unwrap();

    let edits = calc_host::prepare_pivot_rename(book.host(), at, "My Table").unwrap();
    commit(&mut book, edits);
    assert!(calc_host::prepare_pivot_rename(book.host(), at, "").is_err());
    let book = open(&saved(&mut book));
    assert_eq!(drawn(&book, "My Table").0, drawn(&samples, "P_valueformat").0);

    // Other sources: fewer rows, a column less, the columns in another order, and other headers.
    for (wanted, first, last) in [
        ("P_sourcerows", (1, 1), (5, 5)), ("P_sourcelesscolumn", (1, 1), (9, 4)), ("P_sourceorder", (20, 1), (28, 5)), ("P_sourceother", (40, 1), (42, 3)),
    ] {
        let mut book = open(FORMS[1]);
        let name = "P_nostyle";
        let at = start(&book, name);
        let sheet = book.host().sheets().iter().find(|sheet| sheet.name().text().to_string_lossy() == "Src").unwrap().id();
        let corner = |(row, column)| CellKey::new(sheet, row, column).unwrap();
        let edits = calc_host::prepare_pivot_source(book.host(), at, GridArea::new(corner(first), corner(last)).unwrap()).unwrap();
        commit(&mut book, edits);
        assert_eq!(drawn(&book, name).0, drawn(&samples, wanted).0, "{wanted}");
        let mut book = open(&saved(&mut book));
        assert_eq!(drawn(&book, name).0, drawn(&samples, wanted).0, "{wanted} opened again");
        let part = drawn(&book, name).1.part;
        let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotRefresh {
            sheet: at.sheet(), revision: book.host().revision().get(), part,
        }));
        assert!(receipt.accepted(), "{receipt:?}");
        assert_eq!(drawn(&book, name).0, drawn(&samples, wanted).0, "{wanted} refreshed");
    }
}

#[test]
/// Native-only: opens an Excel-saved workbook file of the fixture set.
fn dc_2y7n7__a_pivot_table_that_shares_its_source_takes_another_alone() {
    // In Excel's workbook P_sharedcache has its new source already. Here it shares the source of P_second again.
    let samples = open(FORMS[2]);
    let (_, second) = drawn(&samples, "P_second");
    let (wanted, table) = drawn(&samples, "P_sharedcache");
    let caches = &samples.host().model().definitions().pivots().caches.caches;
    let [old, shared] = [table.cache_id, second.cache_id].map(|id| caches[&id].part.rsplit('/').next().unwrap().to_owned());
    let rels = table.part.replace("pivotTables/", "pivotTables/_rels/") + ".rels";
    let bytes = super::round_trip::package_with_part_from(FORMS[2], &rels, |xml| {
        assert!(xml.contains(&old));
        xml.replace(&old, &shared)
    });
    let bytes = super::round_trip::package_with_part_from(&bytes, &table.part, |xml| {
        xml.replacen(&format!("cacheId=\"{}\"", table.cache_id), &format!("cacheId=\"{}\"", second.cache_id), 1)
    });
    let mut book = open(&bytes);
    let at = table.area.first();
    let id = |book: &HostSession, name: &str| drawn(book, name).1.cache_id;
    assert_eq!(id(&book, "P_sharedcache"), id(&book, "P_second"));
    let source = book.host().sheets().iter().find(|sheet| sheet.name().text().to_string_lossy() == "Src").unwrap().id();
    let area = GridArea::new(CellKey::new(source, 1, 1).unwrap(), CellKey::new(source, 5, 5).unwrap()).unwrap();
    let edits = calc_host::prepare_pivot_source(book.host(), at, area).unwrap();
    commit(&mut book, edits);
    // The two stand beside each other on one worksheet, so this compares both.
    assert_eq!(drawn(&book, "P_sharedcache").0, wanted);
    assert_eq!(drawn(&book, "P_second").1.cache_id, second.cache_id);
    let mut book = open(&saved(&mut book));
    assert_ne!(id(&book, "P_sharedcache"), id(&book, "P_second"));
    for name in ["P_sharedcache", "P_second"] {
        let table = drawn(&book, name).1;
        assert_eq!(table.unsupported, Vec::<String>::new());
        let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotRefresh {
            sheet: table.area.sheet(), revision: book.host().revision().get(), part: table.part,
        }));
        assert!(receipt.accepted(), "{receipt:?}");
        assert_eq!(drawn(&book, name).0, wanted, "{name} refreshed");
    }
}

#[test]
/// Native-only: opens an Excel-saved workbook file of the fixture set.
fn dc_2y7n7__today_moves_with_a_refresh_of_the_other_table_on_the_same_data() {
    // Saved on 23 December 2026 with P1 filtered on Today, and opened the next day (Excel 16.0.20625).
    let mut book = open(include_bytes!("fixtures/pivot/filters/dates/5-two-tables.xlsx"));
    book.set_clock(Some(46380.003));
    let id = |name: &str| drawn(&book, name).1.cache_id;
    assert_eq!(id("P1"), id("P2"));
    let today = |book: &HostSession| {
        let area = drawn(book, "P1").1.area;
        cell(book, CellKey::new(area.first().sheet(), area.last().row() - 1, area.first().column()).unwrap())
    };
    assert_eq!(today(&book), "46379", "opening the file changes nothing");
    // A sort of the other table.
    let second = drawn(&book, "P2").1;
    let sheet = second.area.first().sheet();
    let own = |arrow: &calc_host::PivotArrow| second.area.contains(arrow.at);
    let arrow = calc_host::pivot_arrows(book.host(), sheet).into_iter().find(own).unwrap();
    let sort = calc_host::PivotSort::Sorted { descending: true, by: None };
    let edits = calc_host::prepare_pivot_sort(book.host(), arrow.at, arrow.fields[0], sort).unwrap().unwrap();
    commit(&mut book, edits);
    assert_eq!(today(&book), "46379", "a sort of the other table leaves it");
    let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotRefresh {
        sheet, revision: book.host().revision().get(), part: second.part,
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    assert_eq!(today(&book), "46380", "a refresh of the other table brings it to the new day");
}

#[test]
/// Native-only: opens an Excel-saved workbook file of the fixture set.
fn dc_2y7n7__report_filters_stand_across_and_in_columns_as_excel_lays_them() {
    for (name, all, two) in [
        ("P_page3over", ["B6", "E6", "H6"], ["B6", "E6"]),
        ("P_page3wrap2", ["B5", "B6", "E5"], ["B5", "B6"]),
        ("P_page3overwrap2", ["B5", "E5", "B6"], ["B6", "E6"]),
        ("P_page3full", ["B4", "B5", "B6"], ["B5", "B6"]),
    ] {
        let mut book = open(FORMS[0]);
        let (cells, table) = drawn(&book, name);
        let sheet = table.area.first().sheet();
        let pages: Vec<u32> = table.page_fields.iter().map(|page| page.field).collect();
        let arrows = |book: &HostSession| -> Vec<(String, usize)> {
            calc_host::pivot_arrows(book.host(), sheet).into_iter().filter(|arrow| arrow.at.row() < table.area.first().row())
                .map(|arrow| (format!("{}{}", char::from(b'A' + arrow.at.column() as u8 - 1), arrow.at.row()), arrow.fields[0])).collect()
        };
        let stand = |places: &[&str]| places.iter().zip(&pages).map(|(at, &field)| (at.to_string(), field as usize)).collect::<Vec<_>>();
        assert_eq!(arrows(&book), stand(&all), "{name}");
        let lay = |book: &mut HostSession, pages: &[u32]| {
            let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotSetLayout {
                sheet, revision: book.host().revision().get(), part: table.part.clone(),
                rows: Vec::new(), columns: Vec::new(), pages: pages.to_vec(), values: None,
            }));
            assert!(receipt.accepted(), "{name}: {receipt:?}");
        };
        lay(&mut book, &pages[..2]);
        assert_eq!(arrows(&book), stand(&two), "{name} with two");
        assert_eq!(drawn(&book, name).0.iter().filter(|cell| cell.contains("(All)")).count(), 2, "{name}");
        lay(&mut book, &pages);
        for book in [&open(&saved(&mut book)), &book] {
            let (now, again) = drawn(book, name);
            assert_eq!(now, cells, "{name}");
            assert_eq!((again.location, arrows(book)), (table.location.clone(), stand(&all)), "{name}");
        }
    }
}

#[test]
/// Native-only: opens Excel-saved workbook files of the fixture set.
fn dc_2y7n7__pivottable_options_make_what_excel_makes() {
    use calc_host::PivotSettings;
    let on = |text: &str| Some(text.to_owned());
    let look = |book: &HostSession, name: &str| {
        let (mut cells, table) = drawn(book, name);
        // Beside the table stand formulas on some sheets.
        cells.retain(|cell| !cell.starts_with('H'));
        let indents: Vec<_> = (table.area.first().row()..=table.area.last().row()).map(|row| {
            let at = CellKey::new(table.area.sheet(), row, table.area.first().column()).unwrap();
            let format = book.host().cell_style(at) as usize;
            book.host().styles().cell_formats[format].alignment.clone().map(|alignment| (alignment.horizontal, alignment.indent))
        }).collect();
        let merges: std::collections::BTreeSet<_> = book.host().merged_areas(table.area.sheet()).iter()
            .map(|area| (area.first().row(), area.first().column(), area.last().row(), area.last().column())).collect();
        (cells, table, (indents, merges))
    };
    type Change<'a> = &'a dyn Fn(&mut PivotSettings);
    let cases: [(&str, &str, Change); 20] = [
        ("P_plain", "P_dash", &|made| made.empty = on("-")),
        ("P_plain", "P_emptytext", &|made| made.empty = on("none yet")),
        ("P_plain", "P_emptynumber", &|made| made.empty = on("0")),
        ("P_dash", "P_emptynothing", &|made| made.empty = on("")),
        ("P_plain", "P_emptyoff", &|made| made.empty = None),
        ("P_emptytext", "P_plain", &|made| made.empty = on("")),
        ("P_dashcount", "P_emptyoffcount", &|made| made.empty = None),
        ("P_dashaverage", "P_emptyoffaverage", &|made| made.empty = None),
        ("P_emptyoffaverage", "P_dashaverage", &|made| made.empty = on("-")),
        ("P_errorplain", "P_errortext", &|made| made.error = on("n/a")),
        ("P_errorplain", "P_errornothing", &|made| made.error = on("")),
        ("P_errortext", "P_errordash", &|made| made.empty = on("-")),
        ("P_errordash", "P_errorplain", &|made| (made.empty, made.error) = (on(""), None)),
        ("P_indent1", "P_indent0", &|made| made.indent = 0),
        ("P_indent0", "P_indent3", &|made| made.indent = 3),
        ("P_indent3", "P_indent1", &|made| made.indent = 1),
        ("P_plain", "P_merge", &|made| made.merge_labels = true),
        ("P_merge", "P_plain", &|made| made.merge_labels = false),
        ("P_classic", "P_mergetabular", &|made| made.merge_labels = true),
        ("P_plain", "P_plain", &|made| made.several_filters = !made.several_filters),
    ];
    let excel = open(FORMS[4]);
    for (from, wanted, change) in cases {
        let mut book = open(FORMS[4]);
        let table = drawn(&book, from).1;
        let mut settings = calc_host::pivot_settings(&table);
        change(&mut settings);
        let edits = calc_host::prepare_pivot_settings(book.host(), table.area.first(), &settings).unwrap();
        commit(&mut book, edits);
        let (cells, saved, indents) = look(&excel, wanted);
        for book in [&open(&super::pivot_m5::saved(&mut book)), &book] {
            let (now, table, now_indents) = look(book, from);
            assert_eq!(now, cells, "{wanted} from {from}");
            assert_eq!(now_indents, indents, "{wanted} from {from}");
            assert_eq!(calc_host::pivot_settings(&table), settings, "{wanted} from {from}");
            assert_eq!((table.area.row_count(), table.area.column_count(), place(&table)), (saved.area.row_count(), saved.area.column_count(), place(&saved)), "{wanted} from {from}");
        }
    }
    // Totals, field captions and the place of the report filters.
    let cases: [(&str, &str, Change); 6] = [
        ("P_grandnone", "P_grandrows", &|made| made.row_totals = true),
        ("P_grandnone", "P_grandcolumns", &|made| made.column_totals = true),
        ("P_page3full", "P_page3over", &|made| made.filters_across = true),
        ("P_page3full", "P_page3wrap2", &|made| made.filters_per_line = 2),
        ("P_page3over", "P_page3overwrap2", &|made| made.filters_per_line = 2),
        ("P_page3overwrap2", "P_page3full", &|made| (made.filters_across, made.filters_per_line) = (false, 0)),
    ];
    for (from, wanted, change) in cases {
        let mut book = open(FORMS[0]);
        let table = drawn(&book, from).1;
        let (cells, saved) = drawn(&book, wanted);
        let mut settings = calc_host::pivot_settings(&table);
        change(&mut settings);
        let edits = calc_host::prepare_pivot_settings(book.host(), table.area.first(), &settings).unwrap();
        commit(&mut book, edits);
        for book in [&open(&super::pivot_m5::saved(&mut book)), &book] {
            let (now, table) = drawn(book, from);
            assert_eq!(now, cells, "{wanted} from {from}");
            let size = |table: &calc_doc_model::pivot::PivotTable| (table.area.row_count(), table.area.column_count());
            assert_eq!((size(&table), place(&table)), (size(&saved), place(&saved)), "{wanted} from {from}");
        }
    }
    // A name that is taken, and nothing to change.
    let book = open(FORMS[4]);
    let table = drawn(&book, "P_plain").1;
    let settings = calc_host::pivot_settings(&table);
    let prepare = |settings: &PivotSettings| calc_host::prepare_pivot_settings(book.host(), table.area.first(), settings);
    assert!(prepare(&settings).unwrap().is_empty());
    assert!(prepare(&PivotSettings { name: String::new(), ..settings }).is_err());
}

fn lay_named(book: &mut HostSession, name: &str, rows: &[i32], columns: &[i32]) {
    let table = book.host().model().definitions().pivots().tables().find(|table| table.name == name).unwrap().clone();
    let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotSetLayout {
        sheet: table.area.sheet(), revision: book.host().revision().get(), part: table.part,
        rows: rows.to_vec(), columns: columns.to_vec(), pages: Vec::new(), values: None,
    }));
    assert!(receipt.accepted(), "{receipt:?}");
}

const MOVED: [&[u8]; 2] = [include_bytes!("fixtures/pivot/move/dc-2y7n7-pivot-location.xlsx"),
    include_bytes!("fixtures/pivot/move/dc-2y7n7-pivot-move.xlsx")];

/// The texts of A1:H24 on the sheet of the PivotTable called `name`, as dc-2y7n7-pivot-move.tsv writes them, after the
/// table's own range.
fn measured(book: &HostSession, name: &str) -> String {
    let table = book.host().model().definitions().pivots().tables().find(|table| table.name == name).unwrap();
    let name = |at: CellKey| format!("{}{}", char::from(b'A' + (at.column() - 1) as u8), at.row());
    let (first, last) = (table.area.first(), table.area.last());
    let text = |at| match project(book.host(), &ProjectionRequest { cells: vec![at] }).unwrap().cells()[0].value() {
        ProjectedValue::Calculated { value, .. } | ProjectedValue::Literal(value) => match value.core_ref() {
            CoreRef::Error(error) => error.excel_spelling().to_string(),
            _ => cell(book, at),
        },
        _ => cell(book, at),
    };
    let texts: Vec<String> = (1..=24).flat_map(|row| (1..=8).map(move |column| CellKey::new(first.sheet(), row, column).unwrap()))
        .filter_map(|at| Some(text(at)).filter(|text| !text.is_empty()).map(|text| format!("{}={text}", name(at)))).collect();
    let range = if first == last { name(first) } else { format!("{}:{}", name(first), name(last)) };
    format!("{range}\t{}", texts.join(" | "))
}

/// Excel's line of dc-2y7n7-pivot-move.tsv, without TableRange2.
fn excel_measured(case: &str, step: &str) -> String {
    let line = include_str!("fixtures/pivot/move/dc-2y7n7-pivot-move.tsv").lines()
        .map(|line| line.split('\t').collect::<Vec<_>>()).find(|line| line[0] == case && line[1] == step).unwrap();
    format!("{}\t{}", line[3], line[5])
}

#[test]
/// Native-only: opens the workbook that Excel saved.
fn dc_2y7n7__a_pivot_table_moves_with_its_report_filters() {
    for (case, to) in [("A1D10", "D10"), ("absD10", "$D$10"), ("absD1", "$D$1"), ("absD3", "$D$3")] {
        let mut book = open(MOVED[0]);
        let table = book.host().model().definitions().pivots().tables().find(|table| table.name == "P_read").unwrap().clone();
        let sheet = table.area.sheet();
        assert_eq!(measured(&book, "P_read"), excel_measured(case, "before"));
        let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotMove {
            sheet, revision: book.host().revision().get(), part: table.part, destination: to.into(),
        }));
        assert!(receipt.accepted(), "{case}: {receipt:?}");
        for book in [&open(&saved(&mut book)), &book] {
            assert_eq!(measured(book, "P_read"), excel_measured(case, "after"), "{case}");
        }
        assert!(book.dispatch(SkinIntent::Undo).accepted());
        assert_eq!(measured(&book, "P_read"), excel_measured(case, "before"), "{case} undone");
    }
}

#[test]
/// Native-only: opens the workbook that Excel saved.
fn dc_2y7n7__a_pivot_table_without_room_comes_back_when_the_cells_are_cleared() {
    let mut book = open(MOVED[1]);
    let sheet = book.host().model().definitions().pivots().tables().find(|table| table.name == "P_growkept").unwrap().area.sheet();
    let at = |row| CellKey::new(sheet, row, 1).unwrap();
    assert_eq!(measured(&book, "P_growkept"), excel_measured("grow", "keptInFile"));
    // A cell that is not in the way changes nothing.
    assert!(book.dispatch(SkinIntent::EnterCell { at: at(20), text: "Mine".into() }).accepted());
    assert!(book.dispatch(SkinIntent::Edit { edits: vec![calc_host::CellEdit::Clear { area: GridArea::cell(at(20)) }] }).accepted());
    assert_eq!(measured(&book, "P_growkept"), excel_measured("grow", "keptInFile"));
    assert!(book.dispatch(SkinIntent::Edit { edits: vec![calc_host::CellEdit::Clear { area: GridArea::cell(at(12)) }] }).accepted());
    for book in [&open(&saved(&mut book)), &book] {
        assert_eq!(measured(book, "P_growkept"), excel_measured("grow", "textCleared"));
    }
    let undone = book.dispatch(SkinIntent::Undo);
    assert!(undone.accepted(), "{undone:?}");
    for book in [&open(&saved(&mut book)), &book] {
        assert_eq!(measured(book, "P_growkept"), excel_measured("grow", "keptInFile"));
    }
}

#[test]
/// Native-only: opens the workbook that Excel saved.
fn dc_2y7n7__a_pivot_table_that_grows_over_a_text_takes_its_report_filters_along() {
    let mut book = open(MOVED[0]);
    let table = book.host().model().definitions().pivots().tables().find(|table| table.name == "P_read").unwrap().clone();
    let at = CellKey::new(table.area.sheet(), 12, 1).unwrap();
    assert!(book.dispatch(SkinIntent::EnterCell { at, text: "text in A12".into() }).accepted());
    let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotSetLayout {
        sheet: at.sheet(), revision: book.host().revision().get(), part: table.part,
        rows: vec![0, 3], columns: Vec::new(), pages: table.page_fields.iter().map(|page| page.field).collect(), values: None,
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    assert_eq!(measured(&book, "P_read"), excel_measured("grow", "after"));
    // Emptied by typing, too.
    assert!(book.dispatch(SkinIntent::EnterCell { at, text: String::new() }).accepted());
    assert_eq!(measured(&book, "P_read"), excel_measured("grow", "textCleared"));
    refresh(&mut book).unwrap();
    assert_eq!(measured(&book, "P_read"), excel_measured("grow", "afterRefresh"));
}

#[test]
/// Native-only: opens the workbook that Excel saved.
fn dc_2y7n7__a_pivot_table_is_cut_and_pasted_whole() {
    let area = |sheet, [top, left, bottom, right]: [u32; 4]| {
        GridArea::new(CellKey::new(sheet, top, left).unwrap(), CellKey::new(sheet, bottom, right).unwrap()).unwrap()
    };
    for (case, to, formula) in [("cutD10", 10, "E17"), ("cutD1", 1, "E8")] {
        let mut book = open(MOVED[0]);
        let sheet = book.host().model().definitions().pivots().tables().find(|table| table.name == "P_read").unwrap().area.sheet();
        let reads = CellKey::new(sheet, 30, 1).unwrap();
        assert!(book.dispatch(SkinIntent::EnterCell { at: reads, text: "=B9".into() }).accepted());
        // The table without its filters does not move.
        let part = book.dispatch(SkinIntent::Copy { from: area(sheet, [5, 1, 9, 2]), to: area(sheet, [to, 4, to, 4]), cut: true });
        assert!(part.error.as_ref().unwrap().to_string().contains("We can't make this change for the selected cells because it will affect a PivotTable."), "{part:?}");
        assert_eq!(measured(&book, "P_read"), excel_measured("cut1D10", "after"));
        let moved = book.dispatch(SkinIntent::Copy { from: area(sheet, [2, 1, 9, 2]), to: area(sheet, [to, 4, to, 4]), cut: true });
        assert!(moved.accepted(), "{case}: {moved:?}");
        for book in [&open(&saved(&mut book)), &book] {
            assert_eq!(measured(book, "P_read"), excel_measured(case, "after"), "{case}");
            // The formula that read the grand total follows it.
            let table = book.host().model().definitions().pivots().tables().find(|table| table.name == "P_read").unwrap();
            let reads = CellKey::new(table.area.sheet(), 30, 1).unwrap();
            let Some(calc_host::CellInput::Formula(read)) = book.host().model().cell(reads) else { panic!("{case}: no formula") };
            assert_eq!(read.text().to_string_lossy().trim_start_matches('='), formula, "{case}");
        }
        assert_eq!(cell(&book, reads), "150");
        assert!(book.dispatch(SkinIntent::Undo).accepted());
        assert_eq!(measured(&book, "P_read"), excel_measured(case, "before"), "{case} undone");
        assert_eq!(cell(&book, reads), "150");
    }
}

#[test]
/// Native-only: opens a workbook saved by Excel.
fn dc_2y7n7__a_pivot_table_is_made_after_rows_and_columns_were_inserted() {
    use calc_host::{Axis, AxisChange, AxisEdit};
    let fields = PivotFields { rows: vec![1], values: vec![(3, "sum".into())], pages: vec![0], ..Default::default() };
    let want = shown(&started(&fields));
    let mut book = started(&fields);
    let source_sheet = book.host().model().definitions().tables().first().map(|table| table.area.sheet());
    assert_eq!(source_sheet, None, "the source is a plain range");
    let first = book.host().model().definitions().pivots().tables().next().unwrap().clone();
    let source = book.host().model().sheets().iter().map(|sheet| sheet.id())
        .find(|&sheet| cell(&book, CellKey::new(sheet, 60, 1).unwrap()) == "Region").unwrap();
    for (axis, change, at, count) in [(Axis::Rows, AxisChange::Insert, 50, 3), (Axis::Rows, AxisChange::Delete, 40, 1), (Axis::Columns, AxisChange::Insert, 1, 2)] {
        let receipt = book.dispatch(SkinIntent::EditAxis(AxisEdit::new(source, axis, change, at, count).unwrap()));
        assert!(receipt.accepted(), "{receipt:?}");
    }
    let at = |row, column| CellKey::new(source, row, column).unwrap();
    assert_eq!(cell(&book, at(62, 3)), "Region");
    let made = book.prepare_pivot_on_new_sheet(GridArea::new(at(62, 3), at(70, 7)).unwrap(), source, &fields).unwrap();
    commit(&mut book, made.edits);
    let second = |book: &HostSession| {
        let table = book.host().model().definitions().pivots().tables().find(|table| table.name != first.name).unwrap().clone();
        (measured(book, &table.name), table.name)
    };
    let (cells, name) = second(&book);
    assert_eq!(cells, measured(&book, &first.name), "as the one made before");
    assert!(want.contains("Ink|130"), "{want}");
    // A changed source cell shows after a refresh, also in the saved workbook.
    assert!(book.dispatch(SkinIntent::EnterCell { at: at(63, 6), text: "1010".into() }).accepted());
    let mut again = open(&saved(&mut book));
    assert_eq!(second(&again), (cells, name));
    for book in [&mut again, &mut book] {
        let table = book.host().model().definitions().pivots().tables().find(|table| table.name != first.name).unwrap().clone();
        let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotRefresh {
            sheet: table.area.sheet(), revision: book.host().revision().get(), part: table.part,
        }));
        assert!(receipt.accepted(), "{receipt:?}");
        assert!(second(book).0.contains("=1230"), "{}", second(book).0);
    }
}

#[test]
/// Native-only: opens a workbook file of the fixture set.
fn dc_2y7n7__field_settings_give_a_row_field_chosen_subtotals_a_name_and_a_layout() {
    use calc_host::{PivotFieldLook, PivotFieldSubtotals, PivotForm};
    let mut book = started(&PivotFields { rows: vec![0, 1], values: vec![(3, "sum".into())], ..Default::default() });
    let table = |book: &HostSession| book.host().model().definitions().pivots().tables().next().unwrap().clone();
    let look = |book: &HostSession, field| calc_host::pivot_field_look(&table(book), field).unwrap();
    let ask = |book: &HostSession, field, look: &PivotFieldLook| calc_host::prepare_pivot_field(book.host(), table(book).area.first(), field, look);
    let set = |book: &mut HostSession, field, look: &PivotFieldLook| {
        let edits = ask(book, field, look).unwrap();
        commit(book, edits);
        assert_eq!(calc_host::pivot_field_look(&table(book), field as usize).as_ref(), Some(look));
        reopens(book);
    };
    let automatic = look(&book, 0);
    let before = shown(&book);
    // Chosen subtotals stand below the items, one line for each function, whatever the place of the automatic one.
    let chosen = |functions: &[&'static str]| PivotFieldLook { subtotals: PivotFieldSubtotals::Chosen(functions.to_vec()), ..automatic.clone() };
    set(&mut book, 0, &chosen(&["sum", "max"]));
    assert_eq!(shown(&book), "A3:B19: Row Labels|Sum of Amount / North| / Ink|20 / Pen|70 / North Sum|90 / North Max|60 / \
        South| / Ink|40 / Pen|110 / South Sum|150 / South Max|80 / West| / Ink|70 / Pen|50 / West Sum|120 / West Max|70 / Grand Total|360");
    // The field's own name stands in the header.
    let design = |book: &mut HostSession, form| {
        let edits = calc_host::prepare_pivot_design(book.host(), table(book).area.first(), &calc_host::PivotDesign::Form(form)).unwrap();
        commit(book, edits);
    };
    design(&mut book, PivotForm::Tabular);
    set(&mut book, 0, &PivotFieldLook { caption: Some("Area".into()), form: PivotForm::Tabular, repeats_labels: true, ..chosen(&["count"]) });
    assert_eq!(shown(&book), "A3:C13: Area|Product|Sum of Amount / North|Ink|20 / North|Pen|70 / North Count||3 / South|Ink|40 / \
        South|Pen|110 / South Count||3 / West|Ink|70 / West|Pen|50 / West Count||2 / Grand Total||360");
    design(&mut book, PivotForm::Compact);
    // Alone in tabular form, it shares the header with the others (Excel's P15).
    set(&mut book, 0, &PivotFieldLook { caption: Some("Area".into()), form: PivotForm::Tabular, ..automatic.clone() });
    assert!(shown(&book).starts_with("A3:C13: Row Labels|Product|Sum of Amount / North|Ink|20 / |Pen|70 / North Total||90 / "), "{}", shown(&book));
    // With the values' names inside the rows, each function has a line for each value field.
    set(&mut book, 0, &chosen(&["sum", "average"]));
    lay(&mut book, &[0, 1, -2], &[], &[(Some(0), 3), (None, 4)], &[]);
    let laid = shown(&book);
    let north = "North Sum of Amount|90 / North Sum of Qty|9 / North Average of Amount|30 / North Average of Qty|3 / South|";
    assert!(laid.contains(north), "{laid}");
    reopens(&mut book);
    // Across a column field each function counts the column's own records.
    lay(&mut book, &[0, 1], &[2], &[(Some(0), 3)], &[]);
    let laid = shown(&book);
    assert!(laid.contains("North Sum|10|80|90 / North Average|10|40|30 / South|"), "{laid}");
    // What Excel wasn't asked about yet is refused, and leaves the table as it is.
    assert!(ask(&book, 2, &chosen(&["max"])).is_err());
    let taken = PivotFieldLook { caption: Some("product".into()), ..automatic.clone() };
    assert_eq!(ask(&book, 0, &taken).unwrap_err(), "PivotTable field name already exists.");
    assert_eq!(shown(&book), laid);
    lay(&mut book, &[0, 1], &[], &[(Some(0), 3)], &[]);
    let off = PivotFieldLook { subtotals: PivotFieldSubtotals::Off, blank_rows: true, ..automatic.clone() };
    set(&mut book, 0, &off);
    assert!(shown(&book).contains("Row Labels|Sum of Amount / North| / Ink|20 / Pen|70 / | / South|"), "{}", shown(&book));
    set(&mut book, 0, &automatic);
    assert_eq!(shown(&book), before);
}

#[test]
/// Native-only: opens a workbook file of the fixture set.
fn dc_2y7n7__a_pivot_table_moves_to_a_new_worksheet_with_its_filters_and_its_readers() {
    let mut book = started(&PivotFields { rows: vec![0], values: vec![(3, "sum".into())], pages: vec![2], ..Default::default() });
    let table = |book: &HostSession| book.host().model().definitions().pivots().tables().next().unwrap().clone();
    let (was, cells) = (table(&book), shown(&book));
    let from = was.area.first();
    let reader = CellKey::new(from.sheet(), 1, 9).unwrap();
    let total = was.area.last();
    assert!(book.dispatch(SkinIntent::EnterCell { at: reader, text: format!("=B{}*2", total.row()) }).accepted());
    assert_eq!(cell(&book, reader), "720");
    let sheets = book.host().model().sheets().len();
    let plan = book.prepare_pivot_move_to_new_sheet(from).unwrap();
    commit(&mut book, plan.edits);
    let now = table(&book);
    assert_eq!((now.area.first(), now.area.first().sheet(), book.host().model().sheets().len()), (plan.at, plan.sheet, sheets + 1));
    // Its first cell is A3, one filter stands in A1, and all of it is selected (Excel 16.0.20625).
    let corners = |area: GridArea| [area.first(), area.last()].map(|at| (at.row(), at.column()));
    assert_eq!((corners(now.area)[0], corners(plan.selected)), ((3, 1), [(1, 1), corners(now.area)[1]]));
    assert_eq!(shown(&book), cells);
    assert_eq!(cell(&book, from), "");
    assert_eq!(cell(&book, reader), "720");
    let formula = calc_host::shown_formula(book.host().model(), reader).unwrap();
    assert!(formula.ends_with(&format!("!B{}*2", now.area.last().row())) && formula.contains(&plan.name), "{formula}");
    // The reader goes on reading it, and one step takes the move back.
    let source = CellKey::new(from.sheet(), 61, 4).unwrap();
    let old = cell(&book, source);
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!((table(&book).area, book.host().model().sheets().len()), (was.area, sheets));
    assert_eq!((shown(&book), cell(&book, reader).as_str(), cell(&book, source)), (cells.clone(), "720", old));
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    assert_eq!((shown(&book), cell(&book, reader).as_str()), (cells, "720"));
    reopens(&mut book);
}

#[test]
/// Native-only: opens a workbook file of the fixture set.
fn dc_2y7n7__a_deleted_pivot_table_leaves_the_cells_beside_its_filters() {
    let mut book = started(&PivotFields { rows: vec![0], values: vec![(3, "sum".into())], pages: vec![2], ..Default::default() });
    let tables = |book: &HostSession| book.host().model().definitions().pivots().tables().count();
    let (cells, table) = (shown(&book), book.host().model().definitions().pivots().tables().next().unwrap().clone());
    let first = table.area.first();
    let at = |row: u32, column: u32| CellKey::new(first.sheet(), row, column).unwrap();
    let (filter, beside) = (at(first.row() - 2, 1), at(first.row() - 2, 5));
    assert_ne!(cell(&book, filter), "");
    assert!(book.dispatch(SkinIntent::EnterCell { at: beside, text: "mine".into() }).accepted());
    let edits = calc_host::prepare_pivot_delete(book.host(), first).unwrap();
    commit(&mut book, edits);
    assert_eq!((tables(&book), cell(&book, filter), cell(&book, first), cell(&book, beside)), (0, String::new(), String::new(), "mine".into()));
    assert_eq!(book.host().number_format(table.area.last()), book.host().number_format(at(40, 20)));
    assert_eq!(calc_host::prepare_pivot_delete(book.host(), first).unwrap_err(), "Choose a cell inside the PivotTable");
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!((tables(&book), shown(&book), cell(&book, beside).as_str()), (1, cells, "mine"));
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    assert_eq!(cell(&book, beside), "mine");
    let place = book.host().sheets().iter().position(|sheet| sheet.id() == first.sheet()).unwrap();
    {
        let book = open(&saved(&mut book));
        let sheet = book.host().sheets()[place].id();
        let again = |at: CellKey| cell(&book, CellKey::new(sheet, at.row(), at.column()).unwrap());
        assert_eq!((tables(&book), again(first), again(beside)), (0, String::new(), "mine".into()));
    }
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(tables(&open(&saved(&mut book))), 1);
}

#[test]
/// Native-only: opens a workbook file of the fixture set.
fn dc_2y7n7__the_data_of_a_pivot_table_leaves_the_file_with_the_last_table_that_reads_it() {
    let fixture = open(&saved(&mut started(&PivotFields { rows: vec![0], values: vec![(3, "sum".into())], ..Default::default() })));
    let mut book = fixture;
    let caches = |book: &HostSession| book.host().model().definitions().pivots().caches.caches.len();
    let held = caches(&book);
    assert!(held > 0);
    let first = book.host().model().definitions().pivots().tables().next().unwrap().area.first();
    let edits = calc_host::prepare_pivot_delete(book.host(), first).unwrap();
    commit(&mut book, edits);
    let mut without = open(&saved(&mut book));
    assert_eq!(caches(&without), held - 1);
    assert!(!String::from_utf8_lossy(&saved(&mut without)).contains("pivotCacheRecords"));
    // Undo after the save brings back the table with its data.
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    let back = open(&saved(&mut book));
    assert_eq!((caches(&back), back.host().model().definitions().pivots().tables().count()), (held, 1));
}

#[test]
/// Native-only: opens a workbook file of the fixture set.
fn dc_2y7n7__a_pivot_table_reads_a_table_or_a_defined_name_by_its_name() {
    use calc_host::PivotRecords;
    let mut book = started(&PivotFields { rows: vec![0], values: vec![(3, "sum".into())], ..Default::default() });
    let table = |book: &HostSession| book.host().model().definitions().pivots().tables().next().unwrap().clone();
    let source = |book: &HostSession| {
        let held = table(book);
        let cache = book.host().model().definitions().pivots().caches.caches.get(&held.cache_id).unwrap().clone();
        (cache.source_sheet.clone(), cache.source_range.clone(), cache.source_name.clone())
    };
    let (sheet, range, _) = source(&book);
    let sheet = sheet.unwrap();
    let id = book.host().model().sheets().iter().find(|entry| entry.name().text().to_string_lossy() == sheet).unwrap().id();
    commit(&mut book, vec![calc_host::CellEdit::SetName {
        name: "Records".into(), scope: calc_doc_model::NameScope::Workbook, formula: Some(format!("'{sheet}'!$A$60:$E$64")),
    }]);
    let ask = |book: &HostSession, text: &str| calc_host::prepare_pivot_source(book.host(), table(book).area.first(), PivotRecords::Named { text: text.into(), at: table(book).area.first() });
    let edits = ask(&book, "records").unwrap();
    commit(&mut book, edits);
    assert_eq!(source(&book), (None, None, Some("Records".into())));
    assert!(shown(&book).ends_with("Row Labels|Sum of Amount / North|30 / South|70 / Grand Total|100"), "{}", shown(&book));
    reopens(&mut book);
    assert_eq!(ask(&book, "Nowhere").unwrap_err(), "Data source reference is not valid.");
    let edits = ask(&book, &format!("'{sheet}'!{}", range.as_ref().unwrap())).unwrap();
    commit(&mut book, edits);
    assert_eq!(source(&book), (Some(sheet.clone()), range, None));
    let area = GridArea::new(CellKey::new(id, 60, 1).unwrap(), CellKey::new(id, 68, 5).unwrap()).unwrap();
    let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::Table {
        revision: book.host().revision().get(), change: calc_host::TableChange::Create { area, name: "Sales".into() },
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    let edits = ask(&book, "sales").unwrap();
    commit(&mut book, edits);
    assert_eq!(source(&book), (None, None, Some("Sales".into())));
    assert!(shown(&book).ends_with("Grand Total|360"), "{}", shown(&book));
    reopens(&mut book);
}

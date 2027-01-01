//! The findings of the December 2026 engine review
//! (`docs/architecture/review-2026-12-engine/DNA-Calc-Engine-Review.md`), one test each, named
//! after the review's own identifiers. Each test states the right answer. A finding that is still
//! open is `#[ignore]`d with its bead, and the fix removes the attribute.
#![allow(non_snake_case)]

use calc_doc_model::value::{
    CalcValue, CellKey, ExcelText, GridArea, IdAllocator, NumericMode, SheetId,
};
use calc_doc_model::{
    ArrayFormula, ArrayKind, AuthoredRevision, CellInput, CellText, Definitions, FiniteNumber,
    FormulaText, IterationSettings, ModelRoot, OpBatch, SheetEntry, SheetKey, SheetName,
    SheetVisibility, SkinLayout, Table, WorkbookOp,
};
use calc_engine::contract::CommandId;
use calc_engine::{
    CalcScope, EngineState, EvalSelection, FormulaResult, PinnedCalculation, RecalcProgress,
    Unobserved, WorkBudget, begin_recalc, begin_recalc_scoped, commit_edit, finish, prepare_edit_showing,
    relocate_formula, relocate_formula_losslessly, step,
};
use calc_fml::reference::{ReferenceNotation, ReferenceTracker};
use calc_fml::rtd::RtdLedger;
use calc_fml::{
    ApplicationFacts, CalcEnvironment, CalculationMode, CallableTable, CellFormatFacts,
    ColumnWidth, DateSystem, HorizontalAlignment, UserView, WorkbookFacts, WorkbookFile,
};
use std::rc::Rc;
use std::sync::Arc;

type Cells = Vec<(CellKey, CellInput)>;

fn sheets(names: &[&str]) -> (Vec<SheetId>, Vec<SheetEntry>) {
    let mut ids: IdAllocator<SheetId> = IdAllocator::new();
    let mut entries = Vec::new();
    let mut issued = Vec::new();
    for (name, key) in names.iter().zip(1u32..) {
        let id = ids.issue().unwrap();
        issued.push(id);
        entries.push(SheetEntry::new(
            id,
            SheetKey::new(key),
            SheetName::new(ExcelText::from_interop_assignment(name)).unwrap(),
            SheetVisibility::Visible,
        ));
    }
    (issued, entries)
}

fn root(entries: Vec<SheetEntry>, cells: Cells, definitions: Definitions) -> Arc<ModelRoot> {
    ModelRoot::with_definitions(
        AuthoredRevision::new(0),
        entries,
        cells,
        SkinLayout::default(),
        definitions,
    )
    .unwrap()
}

fn at(sheet: SheetId, row: u32, column: u32) -> CellKey {
    CellKey::new(sheet, row, column).unwrap()
}

fn area(sheet: SheetId, top: u32, left: u32, bottom: u32, right: u32) -> GridArea {
    GridArea::new(at(sheet, top, left), at(sheet, bottom, right)).unwrap()
}

fn formula_text(text: &str) -> FormulaText {
    FormulaText::new(ExcelText::from_interop_assignment(text)).unwrap()
}

fn formula(text: &str) -> CellInput {
    CellInput::Formula(formula_text(text))
}

fn number(value: f64) -> CellInput {
    CellInput::Number(FiniteNumber::new(value).unwrap())
}

fn text(value: &str) -> CellInput {
    CellInput::Text(CellText::new(ExcelText::from_interop_assignment(value)).unwrap())
}

fn none() -> Definitions {
    Definitions::new(vec![], vec![], vec![], [])
}

fn dynamic(cell: CellKey) -> Definitions {
    let array = ArrayFormula::new(
        GridArea::cell(cell),
        ArrayKind::Dynamic { collapsed: false },
    );
    Definitions::new(vec![array], vec![], vec![], [])
}

fn edit(
    state: &mut EngineState,
    root: &Arc<ModelRoot>,
    operations: Vec<WorkbookOp>,
) -> Arc<ModelRoot> {
    let change = OpBatch {
        base: root.revision(),
        operations,
    };
    let next = root.apply(&change).unwrap();
    // The host tells which cells show another number format.
    let format = |root: &ModelRoot, at| root.definitions().cell_format(at);
    let prepared = prepare_edit_showing(state, root, &change, &|at| format(root, at) != format(&next, at)).unwrap();
    commit_edit(prepared);
    next
}

fn set(cell: CellKey, input: CellInput) -> WorkbookOp {
    WorkbookOp::SetCell { at: cell, input }
}

fn calculate(state: &mut EngineState, root: &ModelRoot, budget: WorkBudget) {
    let mut work = begin_recalc(state, root, NumericMode::Fast).unwrap();
    for _ in 0..100_000 {
        match step(state, root, &mut work, budget, &mut Unobserved) {
            RecalcProgress::Complete => {
                finish(state, root, work).unwrap();
                return;
            }
            RecalcProgress::Failed => panic!("the calculation failed"),
            _ => {}
        }
    }
    panic!("the calculation did not complete");
}

fn recalc(state: &mut EngineState, root: &ModelRoot) {
    calculate(state, root, WorkBudget::UNLIMITED);
}

fn value(state: &EngineState, cell: CellKey) -> CalcValue {
    match state.result(cell) {
        Some(FormulaResult::Calculated { value, .. }) => value.clone(),
        other => panic!("{cell:?}: {other:?}"),
    }
}

const fn budget_of_one() -> WorkBudget {
    WorkBudget::evaluations(1)
}

fn n(value: f64) -> CalcValue {
    CalcValue::number(value)
}

fn table(id: u32, name: &str, area: GridArea, columns: &[&str]) -> Table {
    Table {
        insert_row: false,
        id,
        style: Default::default(),
        filter: None,
        totals_functions: vec![],
        totals_labels: vec![],
        opaque: false,
        axis_opaque: false,
        column_formats: vec![],
        column_ids: vec![],
        words: Default::default(),
        last_column_id: 0,
        source: None,
        totals_formulas: vec![],
        sorted: vec![],
        column_formulas: vec![],
        name: name.to_owned(),
        display_name: name.to_owned(),
        part: format!("xl/tables/table{id}.xml"),
        sheet: area.sheet(),
        area,
        header_rows: 1,
        totals_rows: 0,
        columns: columns.iter().map(|name| (*name).to_owned()).collect(),
    }
}

/// F1: an operation lifted over a range must survive a wait for one of the range's cells.
fn f1(operation: &str, late: bool, budget: WorkBudget) -> CalcValue {
    let (ids, entries) = sheets(&["S"]);
    let s = ids[0];
    let mut cells = vec![
        (
            at(s, 1, 1),
            formula(&format!("SUM(INDIRECT(\"B2:B3\"){operation})")),
        ),
        (at(s, 2, 2), number(5.0)),
    ];
    if late {
        cells.push((at(s, 3, 2), formula("C3+0")));
        cells.push((at(s, 3, 3), formula("D3+0")));
        cells.push((at(s, 3, 4), number(5.0)));
    } else {
        cells.push((at(s, 3, 2), number(5.0)));
    }
    let root = root(entries, cells, dynamic(at(s, 1, 1)));
    let mut state = EngineState::new(&root);
    calculate(&mut state, &root, budget);
    value(&state, at(s, 1, 1))
}

#[test]
fn f1__a_lifted_operation_survives_a_wait() {
    for (operation, expected) in [("*10", 100.0), ("+1", 12.0)] {
        assert_eq!(
            f1(operation, false, WorkBudget::UNLIMITED),
            n(expected),
            "ready"
        );
        for budget in [WorkBudget::UNLIMITED, budget_of_one()] {
            assert_eq!(f1(operation, true, budget), n(expected), "late {operation}");
        }
    }
}

/// F1 over what the late cell can hold: the operation works on the cell's value, whatever its kind,
/// and a WEEKNUM element reads the week start the element before it left.
#[test]
fn f1__a_late_cell_of_any_kind_is_worked_on() {
    let run = |formula_a1: &str, producer: &str, late: bool, budget: WorkBudget| {
        let (ids, entries) = sheets(&["S"]);
        let s = ids[0];
        let mut cells = vec![
            (at(s, 1, 1), formula(formula_a1)),
            (at(s, 2, 2), number(1.0)),
            (at(s, 4, 2), number(99.0)),
            (at(s, 3, 3), formula("D3+0")),
            (at(s, 3, 4), number(2.0)),
        ];
        let producer = format!("IF(C3=2,{producer},0)");
        if late {
            cells.push((at(s, 3, 2), formula(&producer)));
        } else {
            // A static reference orders the producer first.
            cells[0].1 = formula(&format!("IF(COUNTA(B3)>0,{formula_a1},0)"));
            cells.push((at(s, 3, 2), formula(&producer)));
        }
        let root = root(entries, cells, dynamic(at(s, 1, 1)));
        let mut state = EngineState::new(&root);
        state.set_environment(Some(CalcEnvironment::dates(DateSystem::System1900)));
        calculate(&mut state, &root, budget);
        value(&state, at(s, 1, 1))
    };
    for formula in [
        "SUM(INDIRECT(\"B2:B4\")*10)",
        "SUM(IFERROR(INDIRECT(\"B2:B4\")*10,7))",
        "SUM(N(INDIRECT(\"B2:B4\")))",
        "SUM(LEN(INDIRECT(\"B2:B4\")&\"x\"))",
        "SUM(IFERROR(WEEKNUM(45000,INDIRECT(\"B2:B4\")),1000))",
    ] {
        for producer in ["2", "1/0", "\"\"", "\"3\"", "TRUE", "Z9"] {
            let ready = run(formula, producer, false, WorkBudget::UNLIMITED);
            for budget in [WorkBudget::UNLIMITED, budget_of_one()] {
                assert_eq!(run(formula, producer, true, budget), ready, "{formula} over {producer}");
            }
        }
    }
}

/// F3: WEEKNUM's element history must not depend on where a slice ends.
#[test]
fn f3__lifted_weeknum_ignores_the_budget() {
    let source = "0*SUM(WEEKNUM(45000,{1;1}))+0*SUM(_xlfn.SEQUENCE(2048))+WEEKNUM(45000,{99;99})";
    let run = |budget| {
        let (ids, entries) = sheets(&["S"]);
        let a1 = at(ids[0], 1, 1);
        let root = root(entries, vec![(a1, formula(source))], dynamic(a1));
        let mut state = EngineState::new(&root);
        state.set_environment(Some(CalcEnvironment::dates(DateSystem::System1900)));
        calculate(&mut state, &root, budget);
        value(&state, a1)
    };
    assert_eq!(run(WorkBudget::UNLIMITED), run(budget_of_one()));
}

/// B1: two 3-D spans at the same offset from their formulas are different references.
fn b1(names: [&str; 3], tracing: bool) -> (CalcValue, CalcValue) {
    let (ids, entries) = sheets(&[names[0], names[1], names[2], "F"]);
    let f = ids[3];
    let mut cells: Cells = (0..3)
        .map(|sheet| (at(ids[sheet], 1, 1), number(sheet as f64 + 1.0)))
        .collect();
    let (first, second) = (at(f, 5, 5), at(f, 5, 6));
    cells.push((
        first,
        formula(&format!("SUM({}:{}!$A$1)", names[0], names[2])),
    ));
    cells.push((
        second,
        formula(&format!("SUM({}:{}!$A$1)", names[1], names[2])),
    ));
    let root = root(entries, cells, none());
    let mut state = EngineState::new(&root);
    state.set_node_tracing(tracing);
    recalc(&mut state, &root);
    (value(&state, first), value(&state, second))
}

#[test]
fn b1__two_spans_do_not_share_a_binding() {
    let expected = (n(6.0), n(5.0));
    assert_eq!(b1(["Ja", "Fe", "Ma"], false), expected, "control names");
    assert_eq!(b1(["A", "B", "C"], true), expected, "traced");
    assert_eq!(b1(["A", "B", "C"], false), expected);
}

/// B2: an unqualified structured reference belongs to the table that holds its formula.
#[test]
fn b2__each_table_reads_its_own_column() {
    let (ids, entries) = sheets(&["F"]);
    let f = ids[0];
    let cells = vec![
        (at(f, 1, 1), text("Qty")),
        (at(f, 1, 2), text("Total")),
        (at(f, 1, 4), text("Qty")),
        (at(f, 1, 5), text("Total")),
        (at(f, 2, 1), number(7.0)),
        (at(f, 2, 4), number(19.0)),
        (at(f, 2, 2), formula("SUM([Qty])")),
        (at(f, 2, 5), formula("SUM([Qty])")),
    ];
    let tables = vec![
        table(1, "Sales", area(f, 1, 1, 2, 2), &["Qty", "Total"]),
        table(2, "Returns", area(f, 1, 4, 2, 5), &["Qty", "Total"]),
    ];
    let root = root(entries, cells, Definitions::new(vec![], vec![], tables, []));
    let mut state = EngineState::new(&root);
    recalc(&mut state, &root);
    assert_eq!(
        (value(&state, at(f, 2, 2)), value(&state, at(f, 2, 5))),
        (n(7.0), n(19.0))
    );
    assert_eq!(state.dependents_at(&root, at(f, 2, 4)), [at(f, 2, 5)]);
}

/// B1: an edit reaches only the span that holds its sheet.
#[test]
fn b1__an_edit_reaches_only_its_own_span() {
    let (ids, entries) = sheets(&["A", "B", "C", "F"]);
    let f = ids[3];
    let (first, second) = (at(f, 5, 5), at(f, 5, 6));
    let mut cells: Cells = (0..3)
        .map(|sheet| (at(ids[sheet], 1, 1), number(sheet as f64 + 1.0)))
        .collect();
    cells.push((first, formula("SUM(A:C!$A$1)")));
    cells.push((second, formula("SUM(B:C!$A$1)")));
    let root = root(entries, cells, none());
    let mut state = EngineState::new(&root);
    recalc(&mut state, &root);
    assert_eq!(state.dependents_at(&root, at(ids[0], 1, 1)), [first]);
    assert_eq!(
        state.dependents_at(&root, at(ids[1], 1, 1)),
        [first, second]
    );
    let root = edit(&mut state, &root, vec![set(at(ids[0], 1, 1), number(10.0))]);
    recalc(&mut state, &root);
    assert_eq!(
        (value(&state, first), value(&state, second)),
        (n(15.0), n(5.0))
    );
}

/// B1, the same fault in a trimmed range: `A.:.A` moves with its formula, and the same text in
/// the next column still reads column A.
#[test]
fn b1__a_trimmed_column_is_read_from_its_own_formula() {
    let (ids, entries) = sheets(&["S"]);
    let s = ids[0];
    let (first, second) = (at(s, 1, 4), at(s, 1, 5));
    let cells = vec![
        (at(s, 1, 1), number(7.0)),
        (at(s, 1, 2), number(19.0)),
        (first, formula("SUM(A.:.A)")),
        (second, formula("SUM(A.:.A)")),
    ];
    let root = root(entries, cells, none());
    let mut state = EngineState::new(&root);
    recalc(&mut state, &root);
    assert_eq!(
        (value(&state, first), value(&state, second)),
        (n(7.0), n(7.0))
    );
}

/// A running balance: a row opens with the total of the row above, and its total sums the
/// row's cells from Opening to In. No row waits for itself, and an entry moves the rows below it.
#[test]
fn a_range_of_this_row_reads_only_this_row() {
    let (ids, entries) = sheets(&["F"]);
    let f = ids[0];
    let mut cells: Cells = vec![
        (at(f, 1, 1), text("Opening")),
        (at(f, 1, 2), text("In")),
        (at(f, 1, 3), text("Total")),
        (at(f, 2, 1), number(100.0)),
        (at(f, 3, 1), formula("C2")),
        (at(f, 4, 1), formula("C3")),
    ];
    for row in 2..5 {
        cells.push((at(f, row, 2), number(f64::from(row))));
        cells.push((at(f, row, 3), formula("SUM(Book[[#This Row],[Opening]:[In]])")));
    }
    let tables = vec![table(1, "Book", area(f, 1, 1, 4, 3), &["Opening", "In", "Total"])];
    let root = root(entries, cells, Definitions::new(vec![], vec![], tables, []));
    let mut state = EngineState::new(&root);
    recalc(&mut state, &root);
    assert_eq!([2, 3, 4].map(|row| value(&state, at(f, row, 3))), [n(102.0), n(105.0), n(109.0)]);
}

/// B2: this-row selectors down two tables, and an edit in the second one.
#[test]
fn b2__this_row_selectors_stay_in_their_table() {
    for sales_first in [true, false] {
        let (ids, entries) = sheets(&["F"]);
        let f = ids[0];
        let (sales, returns) = if sales_first { (1, 4) } else { (4, 1) };
        let mut cells: Cells = Vec::new();
        for (left, base) in [(sales, 7.0), (returns, 19.0)] {
            cells.push((at(f, 1, left), text("Qty")));
            cells.push((at(f, 1, left + 1), text("Total")));
            for row in 2..4 {
                cells.push((at(f, row, left), number(base + f64::from(row))));
                cells.push((at(f, row, left + 1), formula("[@Qty]*2")));
            }
        }
        let tables = vec![
            table(
                1,
                "Sales",
                area(f, 1, sales, 3, sales + 1),
                &["Qty", "Total"],
            ),
            table(
                2,
                "Returns",
                area(f, 1, returns, 3, returns + 1),
                &["Qty", "Total"],
            ),
        ];
        let root = root(entries, cells, Definitions::new(vec![], vec![], tables, []));
        let mut state = EngineState::new(&root);
        recalc(&mut state, &root);
        let totals = |state: &EngineState| {
            [
                (2, sales + 1),
                (3, sales + 1),
                (2, returns + 1),
                (3, returns + 1),
            ]
            .map(|(row, column)| value(state, at(f, row, column)))
        };
        assert_eq!(totals(&state), [n(18.0), n(20.0), n(42.0), n(44.0)]);
        let root = edit(
            &mut state,
            &root,
            vec![set(at(f, 3, returns), number(100.0))],
        );
        recalc(&mut state, &root);
        assert_eq!(totals(&state), [n(18.0), n(20.0), n(42.0), n(200.0)]);
    }
}

/// R1: a copied formula keeps its sheet span and its trim markers.
#[test]
fn r1__a_copy_keeps_the_span_and_the_trim_markers() {
    let (ids, entries) = sheets(&["Ja", "Fe", "Ma", "F"]);
    let f = ids[3];
    let root = root(entries, vec![], none());
    let mut wrong = Vec::new();
    for (source, copied) in [
        ("SUM(Ja!$A$1)", "SUM(Ja!$A$1)"),
        ("SUM('Ja:Ma'!$A$1)", "SUM('Ja:Ma'!$A$1)"),
        ("SUM(Ja:Ma!$A$1)", "SUM(Ja:Ma!$A$1)"),
        ("ROWS(A1.:.A4)", "ROWS(A2.:.A5)"),
        ("SUM(Ja:Ma!A1:B$2)", "SUM(Ja:Ma!A2:B$2)"),
        ("SUM(Ja:Ma!A:B)", "SUM(Ja:Ma!A:B)"),
        ("SUM(Ja:Ma!1:2)", "SUM(Ja:Ma!2:3)"),
        ("SUM('Ja':Ma!A1)", "SUM('Ja':Ma!A2)"),
        ("SUM(Ja!A1:Ja!B2)", "SUM(Ja!A2:Ja!B3)"),
        ("ROWS(A1.:A4)", "ROWS(A2.:A5)"),
        ("ROWS(Ja!A1:.$A$4)", "ROWS(Ja!A2:.$A$4)"),
        ("ROWS(A1.:.A1)", "ROWS(A2.:.A2)"),
        ("COLUMNS(A.:.C)", "COLUMNS(A.:.C)"),
        ("ROWS(A.:.A)", "ROWS(A.:.A)"),
        ("ROWS(1.:.3)", "ROWS(2.:.4)"),
        // In R1C1 notation the parameters r and c would be a row and a column.
        ("SUM(MAKEARRAY(2,3,LAMBDA(r,c,r*c+A1)))", "SUM(MAKEARRAY(2,3,LAMBDA(r,c,r*c+A2)))"),
        ("BYROW(A1:B3,LAMBDA(r,SUM(r)))", "BYROW(A2:B4,LAMBDA(r,SUM(r)))"),
        ("LET(c,A1,c+C1)", "LET(c,A2,c+C2)"),
    ] {
        let source_text = formula_text(source);
        for (route, got) in [
            (
                "copy",
                relocate_formula(&root, &source_text, at(f, 5, 3), at(f, 6, 3)),
            ),
            (
                "lossless",
                relocate_formula_losslessly(&root, &source_text, at(f, 5, 3), at(f, 6, 3)),
            ),
        ] {
            if got != Some(formula_text(copied)) {
                wrong.push(format!("{route} {source}: {got:?}"));
            }
        }
    }
    // A range written last corner first is copied first corner first, as Excel writes it (dc-v3ikr.6), so its
    // text does not survive the lossless route.
    let source = formula_text("ROWS(A4.:.B1)");
    let (from, to) = (at(f, 5, 3), at(f, 6, 3));
    assert_eq!(relocate_formula(&root, &source, from, to), Some(formula_text("ROWS(A2.:.B5)")));
    assert_eq!(relocate_formula_losslessly(&root, &source, from, to), None);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// R1: the R1C1 spelling and the way back keep the reference as written, and a sheet name after
/// the colon that qualifies only a range's second end is no span.
#[test]
fn r1__the_r1c1_spelling_keeps_the_reference() {
    let (ids, entries) = sheets(&["Ja", "Fe", "Ma", "Q2 Data"]);
    let here = at(ids[0], 5, 3);
    let root = root(entries, vec![], none());
    let (a1, r1c1) = (ReferenceNotation::A1, ReferenceNotation::R1C1);
    for (source, spelled) in [
        ("SUM(Ja:Ma!$A$1)", "SUM(Ja:Ma!R1C1)"),
        ("SUM(Ja:Ma!A1:B$2)", "SUM(Ja:Ma!R[-4]C[-2]:R2C[-1])"),
        ("SUM('Ja:Q2 Data'!A1)", "SUM('Ja:Q2 Data'!R[-4]C[-2])"),
        ("ROWS(A1.:.A4)", "ROWS(R[-4]C[-2].:.R[-1]C[-2])"),
        ("ROWS(Ma!$A.:$A)", "ROWS(Ma!C1.:C1)"),
        ("ROWS($1:.$3)", "ROWS(R1:.R3)"),
        ("ROWS($A$1.:.$A$1)", "ROWS(R1C1.:.R1C1)"),
    ] {
        let to = calc_engine::convert_formula_notation(&root, source, here, a1, r1c1);
        assert_eq!(to.as_deref(), Some(spelled), "{source}");
        let back = calc_engine::convert_formula_notation(&root, spelled, here, r1c1, a1);
        assert_eq!(back.as_deref(), Some(source), "{spelled}");
    }
    for (source, copied) in [
        // Read as a span from a sheet A1, which this workbook has not: left as written.
        ("SUM(A1:Ja!B2)", "SUM(A1:Ja!B2)"),
        // Before a quoted name A1 is a cell, and both ends move.
        ("SUM(A1:'Q2 Data'!B2)", "SUM(A2:'Q2 Data'!B3)"),
        ("SUM(Ja!A1:Ja!B2)", "SUM(Ja!A2:Ja!B3)"),
    ] {
        let copy = relocate_formula(&root, &formula_text(source), here, at(ids[0], 6, 3));
        let copy = copy.unwrap().text().utf16_code_units().to_vec();
        assert_eq!(String::from_utf16(&copy).unwrap(), copied);
    }
}

/// R1, the same fault in a structural edit: a row inserted above moves a trimmed range and keeps
/// its markers, and a sheet span keeps its text.
#[test]
fn r1__an_inserted_row_keeps_the_trim_markers() {
    use calc_doc_model::{Axis, AxisChange, AxisEdit, FormulaRewriter, StructuralChange};
    let (ids, entries) = sheets(&["S"]);
    let s = ids[0];
    let root = root(entries, vec![], none());
    let insert = StructuralChange::Axis(AxisEdit::new(s, Axis::Rows, AxisChange::Insert, 1, 1).unwrap());
    for (source, moved) in [
        ("ROWS(A1.:.A4)", "ROWS(A2.:.A5)"),
        ("ROWS(A1:.A4)", "ROWS(A2:.A5)"),
        ("ROWS(1.:3)", "ROWS(2.:4)"),
    ] {
        let got = calc_engine::ReferenceRewriter.formula(
            &root,
            &formula_text(source),
            at(s, 9, 9),
            &insert,
        );
        assert_eq!(got, Some(formula_text(moved)), "{source}");
    }
    let moved = calc_engine::move_references(
        &root,
        &formula_text("ROWS(A1.:.A4)"),
        at(s, 9, 9),
        &calc_engine::move_edit(&root, area(s, 1, 1, 4, 1), at(s, 11, 1)).unwrap(),
    );
    assert_eq!(moved, Some(formula_text("ROWS(A11.:.A14)")));
}

/// R2: `Data!C:C` is a column, as `C:C` is.
#[test]
fn r2__a_qualified_column_reads_as_a1() {
    for source in [
        "=SUM(C:C)",
        "=SUM(Data!A:A)",
        "=SUM(Data!C:C)",
        "=SUM(Data!R:R)",
        "=SUM('My Data'!C:C)",
        "=SUM(Data!$C:$C)",
        "=SUM(Ja:Ma!C:C)",
        "=SUM(E:E:Data!E:E)",
        "=SUM(Data!E:E:Data!7:7)",
        "=SUM(Data!A:Data!B)",
        "=SUM(C.:.C)",
        "=SUM(Data!C:.C)",
        "=LET(x,Data!C:C,SUM(x))",
    ] {
        let tree = calc_fml::parse_formula(source);
        assert_eq!(
            calc_fml::entry_notation(&tree),
            Ok(ReferenceNotation::A1),
            "{source}"
        );
    }
    // A name that is a reference in R1C1 alone still takes the formula there.
    for source in ["=SUM(Data!C)", "=Data!R1C1", "=SUM(Data!C:C)+R1C1"] {
        let tree = calc_fml::parse_formula(source);
        assert_eq!(
            calc_fml::entry_notation(&tree),
            Ok(ReferenceNotation::R1C1),
            "{source}"
        );
    }
}

/// dc-qm205: a column with a sheet of its own is no second end of a range. Excel 16.0.20625 in E7 of
/// Data, through `Range.Formula2`.
#[test]
fn dc_qm205__a_second_column_with_a_sheet_is_read_alone() {
    for source in ["=SUM(Data!C:Data!C)", "=SUM(C:Data!C)", "=SUM(Data!C:Data!R)"] {
        let tree = calc_fml::parse_formula(source);
        assert_eq!(calc_fml::entry_notation(&tree), Ok(ReferenceNotation::R1C1), "{source}");
    }
    for source in [
        "=SUM(Data!C:.Data!C)",
        "=SUM(Data!A:.Data!B)",
        "=SUM(Data!R1C1:.Data!R2C3)",
        "=SUM(Data!$C:Data!$C)",
        "=SUM(Data!$A:Data!B)",
    ] {
        let tree = calc_fml::parse_formula(source);
        assert!(calc_fml::entry_notation(&tree).is_err(), "{source} is refused");
    }
}

/// R3: the prefix of a forced call goes at the call, whatever the text before it holds.
#[test]
fn r3__text_before_a_forced_call_does_not_move_its_prefix() {
    use calc_fml::eval::{literal_forced_calls as entered, saved_forced_calls as saved};
    for before in ["e", "\u{e9}", "\u{1f600}"] {
        let one = format!("=\"{before}\"&_xludf.SUM(2)");
        let two = format!("=\"{before}\"&_xludf._xludf.SUM(2)");
        assert_eq!(entered(&one).as_deref(), Some(two.as_str()), "entry");
        assert_eq!(saved(&two).as_deref(), Some(one.as_str()), "save");
        // Two calls, the first inside the second's arguments, with text between and after them.
        let one = format!("=\"{before}\"&_XLUDF.F(\"{before}\",_xludf.G(1))&\"{before}\"");
        let two = format!(
            "=\"{before}\"&_xludf._XLUDF.F(\"{before}\",_xludf._xludf.G(1))&\"{before}\""
        );
        assert_eq!(entered(&one).as_deref(), Some(two.as_str()), "entry, two calls");
        let back = two.replace("_xludf._XLUDF.", "_XLUDF.");
        assert_eq!(
            saved(&two).as_deref(),
            Some(back.replace("_xludf._xludf.", "_xludf.").as_str()),
            "save, two calls"
        );
    }
}

/// G1: dropping the dynamic reason for a dependency leaves the static one.
#[test]
fn g1__a_static_dependency_outlives_the_dynamic_one() {
    let (ids, entries) = sheets(&["S"]);
    let s = ids[0];
    let a1 = at(s, 1, 1);
    let cells = vec![
        (a1, formula("IF(D1,{1;2;3},SUM(A2:A3))")),
        (at(s, 2, 1), number(5.0)),
        (at(s, 3, 1), number(6.0)),
        (at(s, 1, 4), number(1.0)),
    ];
    let root = root(entries, cells, dynamic(a1));
    let mut state = EngineState::new(&root);
    recalc(&mut state, &root);
    let root = edit(&mut state, &root, vec![set(at(s, 1, 4), number(0.0))]);
    recalc(&mut state, &root);
    assert_eq!(value(&state, a1), n(11.0));
    assert_eq!(
        state.dependents_at(&root, at(s, 2, 1)),
        [a1],
        "readers of A2"
    );
    let root = edit(&mut state, &root, vec![set(at(s, 2, 1), number(8.0))]);
    recalc(&mut state, &root);
    assert_eq!(value(&state, a1), n(14.0));
}

/// G2: a sheet calculation that leaves another sheet stale leaves work for the workbook.
#[test]
fn g2__a_sheet_calculation_leaves_the_workbook_demand_visible() {
    let (ids, entries) = sheets(&["F", "Data"]);
    let (f, data) = (ids[0], ids[1]);
    let cells = vec![
        (at(f, 1, 1), number(1.0)),
        (at(f, 1, 2), formula("A1+1")),
        (at(data, 1, 1), formula("F!B1+1")),
    ];
    let root = root(entries, cells, none());
    let mut state = EngineState::new(&root);
    recalc(&mut state, &root);
    let root = edit(&mut state, &root, vec![set(at(f, 1, 1), number(5.0))]);
    let mut work = begin_recalc_scoped(
        &mut state,
        &root,
        NumericMode::Fast,
        CalcScope::Sheet(f),
        EvalSelection::DirtyAndVolatile,
    )
    .unwrap();
    assert_eq!(
        step(
            &state,
            &root,
            &mut work,
            WorkBudget::UNLIMITED,
            &mut Unobserved
        ),
        RecalcProgress::Complete
    );
    finish(&mut state, &root, work).unwrap();
    assert_eq!(value(&state, at(data, 1, 1)), n(3.0), "outside the scope");
    assert_eq!(state.stale(&root), Some(vec![at(data, 1, 1)]));
    assert!(
        state.needs_recalc(&root),
        "Data!A1 is stale and no work is reported"
    );
}

/// G2: whatever a partial calculation leaves out is work for the workbook, however far from the
/// edit, and the workbook's calculation leaves none.
#[test]
fn g2__work_left_outside_the_scope_is_reported_until_it_is_done() {
    let (ids, entries) = sheets(&["F", "Data"]);
    let (f, data) = (ids[0], ids[1]);
    let cells = vec![
        (at(f, 1, 1), number(1.0)),
        (at(f, 1, 2), formula("A1+1")),
        (at(f, 1, 3), formula("B1+1")),
        (at(data, 1, 1), formula("F!C1+1")),
        (at(data, 1, 2), formula("A1+1")),
    ];
    let mut root = root(entries, cells, none());
    let mut state = EngineState::new(&root);
    recalc(&mut state, &root);
    assert!(!state.needs_recalc(&root), "all calculated");
    for (input, scope, left) in [
        (5.0, CalcScope::Range(vec![area(f, 1, 2, 1, 2)]), 3),
        (6.0, CalcScope::Range(vec![area(f, 1, 2, 1, 3)]), 2),
        (7.0, CalcScope::Sheet(f), 2),
    ] {
        root = edit(&mut state, &root, vec![set(at(f, 1, 1), number(input))]);
        assert!(state.needs_recalc(&root), "edited to {input}");
        let mut work = begin_recalc_scoped(
            &mut state,
            &root,
            NumericMode::Fast,
            scope,
            EvalSelection::DirtyAndVolatile,
        )
        .unwrap();
        let done = step(&state, &root, &mut work, WorkBudget::UNLIMITED, &mut Unobserved);
        assert_eq!(done, RecalcProgress::Complete);
        finish(&mut state, &root, work).unwrap();
        assert_eq!(value(&state, at(f, 1, 2)), n(input + 1.0), "in the scope");
        assert_eq!(state.stale(&root).map(|cells| cells.len()), Some(left));
        assert!(state.needs_recalc(&root), "{left} cells left at {input}");
        recalc(&mut state, &root);
        assert_eq!(value(&state, at(data, 1, 2)), n(input + 4.0));
        assert_eq!(state.stale(&root), Some(vec![]));
        assert!(!state.needs_recalc(&root), "all calculated at {input}");
    }
}

/// G3: a table's new size reaches the formulas that read it.
#[test]
fn g3__a_table_resize_reaches_its_readers() {
    let (ids, entries) = sheets(&["S"]);
    let s = ids[0];
    let sales = |rows| table(1, "Sales", area(s, 1, 1, rows, 2), &["Name", "Qty"]);
    let cells = vec![
        (at(s, 1, 1), text("Name")),
        (at(s, 1, 2), text("Qty")),
        (at(s, 1, 4), formula("ROWS(Sales)")),
    ];
    let root = root(
        entries,
        cells,
        Definitions::new(vec![], vec![], vec![sales(3)], []),
    );
    let mut state = EngineState::new(&root);
    recalc(&mut state, &root);
    assert_eq!(value(&state, at(s, 1, 4)), n(2.0));
    let root = edit(
        &mut state,
        &root,
        vec![WorkbookOp::SetTables(vec![sales(4)])],
    );
    recalc(&mut state, &root);
    assert_eq!(value(&state, at(s, 1, 4)), n(3.0));
}

/// dc-p1ef1.9: a range that begins or ends in the formula's own row of a table reads the cells in between: a
/// change of any of them reaches it, and a formula among them is calculated first, whatever the order and budget.
#[test]
fn dc_p1ef1_9__a_running_total_in_a_table_reads_every_cell_of_its_range() {
    let (ids, entries) = sheets(&["S"]);
    let s = ids[0];
    let sales = || table(1, "Sales", area(s, 1, 2, 9, 2), &["Qty"]);
    // Each with the other end of its range; the last takes a whole range beside its own row.
    for (expression, end) in [
        ("SUM(B$2:Sales[@Qty])", 2),
        ("SUM(Sales[@Qty]:B$2)", 2),
        ("SUM(Sales[@Qty]:B$9)", 9),
        ("SUM(B$9:(Sales[@Qty]))", 9),
        ("SUM(B$2:Sales[[#This Row],[Qty]])", 2),
        ("SUM(B$9:(@B$2:B$9))", 9),
        ("SUM(INDEX(Sales[@Qty],1):B$9)", 9),
        ("SUM(B$4:Sales[@Qty])", 4),
        ("Sales[@Qty]-B9+SUM(B$2:INDEX(B$9,1))", 0),
    ] {
        // Rows 2 and 3 are calculated before the cells below them that they read; row 9 is the table's last.
        let readers = [2u32, 3, 6, 9].map(|row| (at(s, row, 3), row));
        for between in ["", "B9*0+D5", "D4+0"] {
            for budget in [WorkBudget::UNLIMITED, budget_of_one()] {
                let mut cells = vec![(at(s, 1, 2), text("Qty")), (at(s, 5, 4), number(5.0)), (at(s, 4, 4), formula("D5+0"))];
                let mut held = [0.0; 10];
                for row in 2..=9u32 {
                    held[row as usize] = f64::from(row);
                    cells.push((at(s, row, 2), number(f64::from(row))));
                }
                if !between.is_empty() {
                    cells.retain(|(cell, _)| *cell != at(s, 5, 2));
                    cells.push((at(s, 5, 2), formula(between)));
                }
                cells.extend(readers.map(|(cell, _)| (cell, formula(expression))));
                cells.push((at(s, 1, 5), formula("C9*2")));
                let mut root = root(entries.clone(), cells, Definitions::new(vec![], vec![], vec![sales()], []));
                let mut state = EngineState::new(&root);
                let check = |state: &EngineState, held: &[f64; 10], when: &str| {
                    for (cell, row) in readers {
                        let expected = match end {
                            0 => held[row as usize] - held[9] + held.iter().sum::<f64>(),
                            end => held[end.min(row) as usize..=end.max(row) as usize].iter().sum(),
                        };
                        assert_eq!(value(state, cell), n(expected), "{expression} in row {row}, {between:?}, {when}");
                    }
                    assert_eq!(Some(value(state, at(s, 1, 5))), value(state, at(s, 9, 3)).as_number().map(|total| n(total * 2.0)));
                };
                calculate(&mut state, &root, budget);
                check(&state, &held, "first");
                for (row, column, changed) in [(3u32, 2, 30.0), (5, if between.is_empty() { 2 } else { 4 }, 50.0), (9, 2, 90.0), (4, 2, 40.0)] {
                    root = edit(&mut state, &root, vec![WorkbookOp::SetCell { at: at(s, row, column), input: number(changed) }]);
                    held[row as usize] = changed;
                    calculate(&mut state, &root, budget);
                    check(&state, &held, &format!("after a change in row {row}"));
                }
            }
        }
    }
}

/// G3: renaming, moving, narrowing and removing a table reach a name, a selector and an
/// unqualified selector inside the table; a new style alone calculates nothing.
#[test]
fn g3__every_table_change_reaches_its_readers() {
    let (ids, entries) = sheets(&["S"]);
    let s = ids[0];
    let (rows, sum, own) = (at(s, 1, 6), at(s, 2, 6), at(s, 2, 2));
    let cells = vec![
        (at(s, 1, 1), text("Qty")),
        (at(s, 1, 2), text("Twice")),
        (at(s, 2, 1), number(5.0)),
        (at(s, 3, 1), number(6.0)),
        (at(s, 4, 1), number(7.0)),
        (at(s, 1, 3), text("Other")),
        (at(s, 2, 3), number(50.0)),
        (at(s, 3, 3), number(60.0)),
        (own, formula("SUM([Qty])")),
        (rows, formula("ROWS(Sales)")),
        (sum, formula("SUM(Sales[Qty])")),
    ];
    let sales = |last| table(1, "Sales", area(s, 1, 1, last, 3), &["Qty", "Twice", "Other"]);
    let mut root = root(
        entries,
        cells,
        Definitions::new(vec![], vec![], vec![sales(3)], []),
    );
    let mut state = EngineState::new(&root);
    recalc(&mut state, &root);
    let mut styled = sales(3);
    styled.style.name = Some("TableStyleLight1".to_owned());
    root = edit(&mut state, &root, vec![WorkbookOp::SetTables(vec![styled])]);
    assert!(!state.needs_recalc(&root), "a style");
    let mut renamed = sales(4);
    renamed.name = "Orders".to_owned();
    renamed.display_name = "Orders".to_owned();
    let mut columns = sales(4);
    columns.columns = ["Other", "Twice", "Qty"].map(str::to_owned).to_vec();
    for tables in [vec![sales(4)], vec![sales(2)], vec![renamed], vec![columns], vec![], vec![sales(3)]] {
        root = edit(&mut state, &root, vec![WorkbookOp::SetTables(tables.clone())]);
        recalc(&mut state, &root);
        let mut fresh = EngineState::new(&root);
        recalc(&mut fresh, &root);
        for at in [rows, sum, own] {
            let shown = |state: &EngineState| format!("{:?}", state.result(at).map(|r| match r {
                FormulaResult::Calculated { value, .. } => Ok(value.clone()),
                FormulaResult::NotModeled { refusal, .. } => Err(refusal.clone()),
                other => panic!("{other:?}"),
            }));
            assert_eq!(shown(&state), shown(&fresh), "{at:?} with {tables:?}");
        }
    }
    assert_eq!((value(&state, rows), value(&state, sum), value(&state, own)), (n(2.0), n(11.0), n(11.0)));
}

/// G4: a merged region blocks a spill even when its cells are blank.
#[test]
fn g4__a_blank_merge_blocks_a_spill() {
    let (ids, entries) = sheets(&["S"]);
    let s = ids[0];
    let a1 = at(s, 1, 1);
    let root = root(
        entries,
        vec![(a1, formula("{1;2}"))],
        dynamic(a1).with_merges(s, vec![area(s, 2, 1, 2, 2)]),
    );
    let mut state = EngineState::new(&root);
    recalc(&mut state, &root);
    assert!(state.spill(a1).is_none(), "A1 is {:?}", value(&state, a1));
}

/// G4: merging, moving and removing a merge places the spill again, and its readers follow. A
/// merge beside the spill does not block it; one over the anchor alone does (dc-7f5dt).
#[test]
fn g4__an_edit_of_the_merges_places_the_spill_again() {
    let (ids, entries) = sheets(&["S"]);
    let s = ids[0];
    let (a1, d1) = (at(s, 1, 1), at(s, 1, 4));
    let cells = vec![(a1, formula("{1;2;3}")), (d1, formula("SUM(A1:A3)"))];
    let mut root = root(entries, cells, dynamic(a1));
    let mut state = EngineState::new(&root);
    recalc(&mut state, &root);
    assert_eq!(value(&state, d1), n(6.0));
    let blocked = CalcValue::error(calc_doc_model::value::WorksheetErrorCode::Spill);
    for (merges, spills) in [
        (vec![area(s, 2, 1, 2, 2)], false),
        (vec![area(s, 3, 1, 3, 2)], false),
        (vec![area(s, 4, 1, 4, 2)], true),
        (vec![area(s, 1, 2, 3, 2)], true),
        (vec![area(s, 1, 1, 1, 2)], false),
        (vec![area(s, 4, 1, 4, 2), area(s, 1, 1, 2, 1)], false),
        (vec![], true),
    ] {
        root = edit(
            &mut state,
            &root,
            vec![WorkbookOp::SetMerges {
                sheet: s,
                areas: merges.clone(),
            }],
        );
        recalc(&mut state, &root);
        let expected = if spills { n(1.0) } else { blocked.clone() };
        assert_eq!(value(&state, a1), expected, "{merges:?}");
        assert_eq!(state.spill(a1).is_some(), spills, "{merges:?}");
        let sum = if spills { n(6.0) } else { blocked.clone() };
        assert_eq!(value(&state, d1), sum, "{merges:?}");
        let mut fresh = EngineState::new(&root);
        recalc(&mut fresh, &root);
        assert_eq!(value(&fresh, a1), value(&state, a1), "opened with {merges:?}");
    }
}

/// A merge over the anchor blocks an array that would spill, in either direction and merged first or
/// last, and leaves one of a single cell alone (dc-7f5dt; Excel 16.0.20625, 2026-12-23).
#[test]
fn g4__a_merge_over_the_anchor_blocks_what_would_spill() {
    let blocked = CalcValue::error(calc_doc_model::value::WorksheetErrorCode::Spill);
    for (text, merge, expected) in [
        ("{1;2;3}", (1, 2), blocked.clone()),
        ("{1,2,3}", (2, 1), blocked.clone()),
        ("_xlfn.SEQUENCE(1)", (1, 2), n(1.0)),
    ] {
        let (ids, entries) = sheets(&["S"]);
        let s = ids[0];
        let a1 = at(s, 1, 1);
        let mut root = root(entries, vec![(a1, formula(text))], dynamic(a1));
        let mut state = EngineState::new(&root);
        recalc(&mut state, &root);
        assert_eq!(value(&state, a1), n(1.0), "{text}");
        let areas = vec![area(s, 1, 1, merge.0, merge.1)];
        root = edit(&mut state, &root, vec![WorkbookOp::SetMerges { sheet: s, areas }]);
        recalc(&mut state, &root);
        assert_eq!(value(&state, a1), expected, "{text} merged last");
        let mut fresh = EngineState::new(&root);
        recalc(&mut fresh, &root);
        assert_eq!(value(&fresh, a1), expected, "{text} merged first");
    }
}

/// G5 is a question for Excel, so this prints what the engine does and asserts nothing.
#[test]
fn g5__what_a_reader_of_a_cycle_changes() {
    for reader in [false, true] {
        let (ids, entries) = sheets(&["S"]);
        let s = ids[0];
        let mut cells = vec![
            (at(s, 1, 1), formula("A1+C1")),
            (at(s, 1, 3), formula("C1+1")),
        ];
        if reader {
            cells.push((at(s, 1, 2), formula("A1")));
        }
        let iteration = IterationSettings::new(true, 1, 0.001);
        let root = root(entries, cells, none().with_iteration(iteration));
        let mut state = EngineState::new(&root);
        recalc(&mut state, &root);
        println!(
            "G5 reader={reader}: A1 {:?}, C1 {:?}",
            value(&state, at(s, 1, 1)),
            value(&state, at(s, 1, 3))
        );
    }
}

/// The formats a host would supply, for the precision-as-displayed tests: B1 as `code`, the rest
/// General.
#[derive(Debug)]
struct Formats {
    b1: CellKey,
    code: &'static str,
}

impl WorkbookFacts for Formats {
    fn cell_format(&self, cell: CellKey) -> Option<CellFormatFacts> {
        Some(CellFormatFacts {
            number_format: if cell == self.b1 {
                self.code
            } else {
                "General"
            }
            .to_owned(),
            builtin: None,
            horizontal: HorizontalAlignment::General,
            locked: true,
        })
    }
    fn column_width(&self, _: SheetId, _: u32) -> Option<ColumnWidth> {
        None
    }
    fn file(&self) -> Option<WorkbookFile> {
        None
    }
    fn active_cell(&self) -> Option<CellKey> {
        None
    }
    fn top_left_cell(&self, _: SheetId) -> Option<CellKey> {
        None
    }
    fn calculation_mode(&self) -> Option<CalculationMode> {
        None
    }
    fn application(&self) -> Option<ApplicationFacts> {
        None
    }
}

fn as_displayed(sheet: SheetId) -> UserView {
    UserView {
        active_sheet: sheet,
        selection: at(sheet, 1, 1),
        areas: Arc::from([]),
        settings: Some(calc_fml::AppSettings {
            calculation: -4105,
            calculate_before_save: true,
            iteration: false,
            max_iterations: 100,
            max_change_bits: 0.001f64.to_bits(),
            date1904: false,
            precision_as_displayed: true,
        }),
    }
}

fn precision_book() -> (SheetId, Arc<ModelRoot>) {
    let (ids, entries) = sheets(&["S"]);
    let s = ids[0];
    let cells = vec![
        (at(s, 1, 2), formula("1/3")),
        (at(s, 1, 3), formula("B1*100")),
    ];
    (s, root(entries, cells, none()))
}

fn recalc_as_displayed(state: &mut EngineState, root: &ModelRoot, sheet: SheetId) {
    let mut work = begin_recalc(state, root, NumericMode::Fast)
        .unwrap()
        .with_user_view(Some(as_displayed(sheet)));
    assert_eq!(
        step(
            state,
            root,
            &mut work,
            WorkBudget::UNLIMITED,
            &mut Unobserved
        ),
        RecalcProgress::Complete
    );
    finish(state, root, work).unwrap();
}

/// N1: a calculation pinned for a save rounds as the live one does.
#[test]
fn n1__a_pinned_calculation_keeps_displayed_precision() {
    let (s, root) = precision_book();
    let (b1, c1) = (at(s, 1, 2), at(s, 1, 3));
    let facts = || Arc::new(Formats { b1, code: "0.0" });
    let mut state = EngineState::new(&root);
    state.set_workbook_facts(Some(facts()));
    let mut pinned = PinnedCalculation::begin(
        &state,
        root.clone(),
        NumericMode::Fast,
        CommandId {
            client_session: 1,
            sequence: 1,
        },
        &CallableTable::new(),
        Rc::new(RtdLedger::default()),
        ReferenceTracker::new().pin(),
        facts(),
        Some(as_displayed(s)),
    )
    .unwrap();
    assert_eq!(
        pinned.advance(WorkBudget::UNLIMITED, &mut Unobserved),
        RecalcProgress::Complete
    );
    recalc_as_displayed(&mut state, &root, s);
    assert_eq!(
        (value(&state, b1), value(&state, c1)),
        (n(0.3), n(30.0)),
        "live"
    );
    assert_eq!(
        (value(pinned.results(), b1), value(pinned.results(), c1)),
        (n(0.3), n(30.0)),
        "pinned"
    );
}

/// N2: under precision as displayed, a new number format changes the number.
#[test]
fn n2__a_format_change_rounds_again() {
    let (s, root) = precision_book();
    let (b1, c1) = (at(s, 1, 2), at(s, 1, 3));
    let mut state = EngineState::new(&root);
    state.set_workbook_facts(Some(Arc::new(Formats { b1, code: "0.0" })));
    recalc_as_displayed(&mut state, &root, s);
    let root = edit(
        &mut state,
        &root,
        vec![WorkbookOp::SetFormat {
            at: b1,
            format: Some(2),
        }],
    );
    state.set_workbook_facts(Some(Arc::new(Formats { b1, code: "0.00" })));
    recalc_as_displayed(&mut state, &root, s);
    assert_eq!((value(&state, b1), value(&state, c1)), (n(0.33), n(33.0)));
}

/// N2: only the reformatted formula is calculated again with its readers, the format taken back
/// gives the first number back, and at full precision a format calculates nothing.
#[test]
fn n2__a_format_change_calculates_only_what_it_rounds() {
    let (s, root) = precision_book();
    let (b1, c1) = (at(s, 1, 2), at(s, 1, 3));
    let format = |at, format| vec![WorkbookOp::SetFormat { at, format }];
    let mut state = EngineState::new(&root);
    state.set_workbook_facts(Some(Arc::new(Formats { b1, code: "0.0" })));
    recalc(&mut state, &root);
    assert_eq!(value(&state, b1), n(1.0 / 3.0), "full precision");
    let root = edit(&mut state, &root, format(b1, Some(2)));
    assert!(!state.needs_recalc(&root), "a format at full precision");
    state.mark_all_pending();
    recalc_as_displayed(&mut state, &root, s);
    let root = edit(&mut state, &root, format(c1, Some(2)));
    assert_eq!(state.stale(&root), Some(vec![c1]), "only C1's format changed");
    recalc_as_displayed(&mut state, &root, s);
    let root = edit(&mut state, &root, format(c1, Some(2)));
    assert!(!state.needs_recalc(&root), "the same format again");
    let root = edit(&mut state, &root, format(b1, None));
    assert_eq!(state.stale(&root), Some(vec![b1, c1]));
    recalc_as_displayed(&mut state, &root, s);
    assert_eq!((value(&state, b1), value(&state, c1)), (n(0.3), n(30.0)));
}

/// A3: rebuilding the state keeps the host's settings.
#[test]
fn a3__a_rebuilt_state_keeps_its_threads() {
    let (_, root) = precision_book();
    let mut state = EngineState::new(&root);
    state.set_threads(4);
    assert_eq!(state.rebuilt(&root).threads(), 4);
}

/// A cell of `sheet` by its A1 name (one column letter).
fn named_cell(sheet: SheetId, name: &str) -> CellKey {
    let column = u32::from(name.as_bytes()[0] - b'A') + 1;
    at(sheet, name[1..].parse().unwrap(), column)
}

/// A workbook of formulas, `(sheet, cell, formula, whether it is a dynamic array)`.
fn formulas(names: &[&str], cells: &[(usize, &str, &str, bool)]) -> (Vec<SheetId>, Arc<ModelRoot>) {
    let (ids, entries) = sheets(names);
    let arrays: Vec<_> = cells
        .iter()
        .filter(|cell| cell.3)
        .map(|&(sheet, cell, ..)| {
            ArrayFormula::new(
                GridArea::cell(named_cell(ids[sheet], cell)),
                ArrayKind::Dynamic { collapsed: false },
            )
        })
        .collect();
    let inputs = cells
        .iter()
        .map(|&(sheet, cell, entered, _)| (named_cell(ids[sheet], cell), formula(entered)))
        .collect();
    let root = root(entries, inputs, Definitions::new(arrays, vec![], vec![], []));
    (ids, root)
}

/// Runs a recalculation of `scope` to its end and publishes it.
fn completes(state: &mut EngineState, root: &ModelRoot, scope: CalcScope, budget: WorkBudget) {
    let mut work = begin_recalc_scoped(
        state,
        root,
        NumericMode::Fast,
        scope,
        EvalSelection::ForceAll,
    )
    .unwrap();
    for _ in 0..100_000 {
        match step(state, root, &mut work, budget, &mut Unobserved) {
            RecalcProgress::Complete => {
                finish(state, root, work).unwrap_or_else(|why| panic!("{why}"));
                return;
            }
            RecalcProgress::Failed => panic!("{}", finish(state, root, work).unwrap_err()),
            _ => {}
        }
    }
    panic!("the calculation did not complete");
}

/// dc-v3ikr.2: B3 reads a blank that a spill no one can calculate might fill, so B3 is refused.
/// Its readers, and theirs, are refused with it; the recalculation itself does not fail.
#[test]
fn certificates__a_refusal_reaches_every_reader() {
    let (ids, root) = formulas(
        &["Data", "My Sheet"],
        &[
            (0, "C2", "LAMBDA(p,p+'My Sheet'!C5)(1)", false),
            (0, "D2", "C2+1", false),
            (0, "E2", "D2+1", false),
            (0, "F2", "1+1", false),
            (1, "A3", "Stock[Qty]", true),
            (1, "B10", "$A2:B3", true),
            (1, "B3", "$B12", false),
            (1, "C5", "COUNT('My Sheet:My Sheet'!B2:B4)", false),
        ],
    );
    for budget in [WorkBudget::UNLIMITED, budget_of_one()] {
        let mut state = EngineState::new(&root);
        completes(&mut state, &root, CalcScope::Workbook, budget);
        for (sheet, cell) in [(1, "B3"), (1, "C5"), (0, "C2"), (0, "D2"), (0, "E2")] {
            let result = state.result(named_cell(ids[sheet], cell));
            assert!(
                matches!(result, Some(FormulaResult::NotModeled { .. })),
                "{cell}: {result:?}"
            );
        }
        assert_eq!(value(&state, named_cell(ids[0], "F2")), n(2.0));
    }
}

/// dc-v3ikr.2: other workbooks whose spills reach what their own cells read. What each formula
/// shows does not depend on how often the calculation stopped on the way.
#[test]
fn certificates__a_spill_over_what_it_reads_ends() {
    let cases: [(&[&str], &[(usize, &str, &str, bool)]); 2] = [
        (
            &["T-2"],
            &[
                (0, "B1", "COUNTIF($C2:C7,1)", false),
                (0, "B4", "B1", false),
                (0, "C1", "$B$4:$D$6", true),
            ],
        ),
        (
            &["S", "Data"],
            &[
                (0, "C1", "D5", false),
                (0, "C5", "VSTACK($C1:C5,B4:$D$8)", true),
                (1, "A9", "$G11:G16", true),
                (1, "E1", "C4:C9", true),
                (1, "G9", "WRAPROWS(S!H4:$J8,2)", true),
            ],
        ),
    ];
    for (names, cells) in cases {
        let (ids, root) = formulas(names, cells);
        let shown = |budget| {
            let mut state = EngineState::new(&root);
            completes(&mut state, &root, CalcScope::Workbook, budget);
            cells
                .iter()
                .map(|&(sheet, cell, ..)| {
                    let at = named_cell(ids[sheet], cell);
                    let result = state.result(at).expect("every formula has a result");
                    (cell, result.calculated().map(|(value, _)| value.clone()))
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(WorkBudget::UNLIMITED), shown(budget_of_one()));
    }
}

/// dc-v3ikr.21: C6 lies outside the range and may spill over what A3 reads; so may A5, which is
/// inside it and runs after A3. Calculate Range gives what calculating everything gave.
#[test]
fn certificates__calculate_range_ends_beside_a_spill_outside_it() {
    let (ids, root) = formulas(
        &["T-2"],
        &[
            (0, "A3", "SUMIF(D$11:$E15,1,F3:F8)", false),
            (0, "A5", "A1:$A$4", true),
            (0, "C6", "C3:C7", true),
        ],
    );
    let s = ids[0];
    for budget in [WorkBudget::UNLIMITED, budget_of_one()] {
        let mut state = EngineState::new(&root);
        for scope in [
            CalcScope::Workbook,
            CalcScope::Range(vec![area(s, 2, 1, 5, 1)]),
        ] {
            completes(&mut state, &root, scope, budget);
            assert_eq!(value(&state, at(s, 3, 1)), n(0.0));
            assert_eq!(value(&state, at(s, 5, 1)), n(0.0));
            assert!(state.spill(at(s, 5, 1)).is_some());
        }
    }
}

/// dc-ccur7: a spill an entry blocks is settled beside a volatile formula that may spill towards it, and
/// spills once the entry goes.
#[test]
fn dc_ccur7__a_blocked_spill_beside_a_volatile_formula_is_settled() {
    // Data in column B below B1, and what B1's INDIRECT gives.
    for (blocks, volatile) in [
        (vec![2, 3], "INDIRECT(\"D1\")"),
        (vec![2], "INDIRECT(\"D1\")"),
        (vec![3], "INDIRECT(\"D1\")"),
        (vec![3], "INDIRECT(\"D1:D2\")"),
    ] {
        let label = format!("{blocks:?} {volatile}");
        let (ids, entries) = sheets(&["S", "Other"]);
        let (s, other) = (ids[0], ids[1]);
        let (spill, beside) = (at(s, 2, 1), at(s, 1, 2));
        let mut cells = vec![(spill, formula("_xlfn.SEQUENCE(2,2)")), (beside, formula(volatile))];
        cells.extend(blocks.iter().map(|&row| (at(s, row, 2), number(1.0))));
        let arrays = [spill, beside].map(|cell| {
            ArrayFormula::new(GridArea::cell(cell), ArrayKind::Dynamic { collapsed: false })
        });
        let root = root(entries, cells, Definitions::new(arrays.to_vec(), vec![], vec![], []));
        let mut state = EngineState::new(&root);
        recalc(&mut state, &root);
        let blocked = value(&state, spill);
        assert!(blocked.as_error().is_some(), "{label}: {blocked:?}");
        assert_eq!(state.stale(&root), Some(vec![]), "{label}: opened");
        let mut root = edit(&mut state, &root, vec![set(at(other, 9, 1), number(1.0))]);
        for _ in 0..2 {
            recalc(&mut state, &root);
            assert_eq!(value(&state, spill), blocked, "{label}");
            assert_eq!(state.stale(&root), Some(vec![]), "{label}: after an entry elsewhere");
        }
        if volatile.ends_with("D1\")") {
            let clear = blocks.iter().map(|&row| WorkbookOp::Clear { area: area(s, row, 2, row, 2) }).collect();
            root = edit(&mut state, &root, clear);
            recalc(&mut state, &root);
            assert_eq!(value(&state, spill), n(1.0), "{label}: unblocked");
            assert_eq!(state.stale(&root), Some(vec![]), "{label}: unblocked");
        }
    }
}

/// With iteration on, formulas that are circular only by what they name are calculated in the order of what they read,
/// in one pass (Excel 16.0.20729, engine cases ms-rollgrid-*): here B1 reads B2 and so on, and the last names B1 in the
/// branch that IF leaves out. A formula that does read itself goes on with every calculation, also with nothing edited.
#[test]
fn a_circle_only_by_names_is_calculated_in_its_order() {
    const ROWS: u32 = 20_000;
    let (ids, entries) = sheets(&["S"]);
    let s = ids[0];
    let mut cells: Cells = vec![(at(s, 1, 1), number(5.0)), (at(s, 1, 3), formula("N(C1)+1")), (at(s, 2, 3), formula("C1"))];
    cells.extend((1..ROWS).map(|row| (at(s, row, 2), formula(&format!("B{}", row + 1)))));
    cells.push((at(s, ROWS, 2), formula("IF(TRUE,A1,B1)")));
    let root = root(entries, cells, none().with_iteration(IterationSettings::new(true, 1, 0.001)));
    let mut state = EngineState::new(&root);
    recalc(&mut state, &root);
    assert_eq!(value(&state, at(s, 1, 2)), n(5.0));
    assert_eq!(value(&state, at(s, 1, 3)), n(1.0));
    let next = edit(&mut state, &root, vec![set(at(s, 1, 1), number(9.0))]);
    recalc(&mut state, &next);
    assert_eq!(value(&state, at(s, 1, 2)), n(9.0));
    assert_eq!(value(&state, at(s, 1, 3)), n(2.0));
    recalc(&mut state, &next);
    assert_eq!(value(&state, at(s, 1, 3)), n(3.0));
    assert_eq!(value(&state, at(s, 2, 3)), n(3.0));
}

/// With iteration on, formulas that are sure to wait for themselves are swept without being tried first. What holds
/// an error, or the branch of an IF that is not taken, changes nothing of that.
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn formulas_sure_to_be_circular_are_swept_at_once() {
    let (ids, entries) = sheets(&["S"]);
    let s = ids[0];
    let cells: Cells = vec![
        (at(s, 1, 1), number(8.0)),
        // A circle through the second operand, behind an error and behind a quotient by 0.
        (at(s, 1, 2), formula("A1+MAX(C1)*0.5")),
        (at(s, 1, 3), formula("MAX(B1)*0.5")),
        (at(s, 2, 1), formula("NA()")),
        (at(s, 2, 2), formula("A2+C2")),
        (at(s, 2, 3), formula("B2*1")),
        (at(s, 3, 2), formula("A1/0+C3")),
        (at(s, 3, 3), formula("1-B3")),
        // In the condition of an IF, and in the branch that is not taken: no circle.
        (at(s, 4, 2), formula("IF(C4>1,1,2)")),
        (at(s, 4, 3), formula("B4+1")),
        (at(s, 5, 2), formula("IF(A1>1,A1,C5)")),
        (at(s, 5, 3), formula("B5+1")),
        // Each reads the circle above: one surely, one only by name.
        (at(s, 6, 2), formula("B1+1")),
        (at(s, 6, 3), formula("IF(A1>1,A1,B1)")),
        (at(s, 7, 2), formula("MAX(B7)+1")),
        (at(s, 8, 2), formula("MAX(A2,C8)")),
        (at(s, 8, 3), formula("MAX(B8)+1")),
        (at(s, 9, 2), formula("POWER(A2,C9)")),
        (at(s, 9, 3), formula("B9=1")),
    ];
    let root = root(entries, cells, none().with_iteration(IterationSettings::new(true, 2, 0.001)));
    let mut state = EngineState::new(&root);
    recalc(&mut state, &root);
    for (row, column, expected) in [(1, 2, 10.0), (1, 3, 5.0), (4, 2, 1.0), (4, 3, 2.0), (5, 2, 8.0), (5, 3, 9.0), (6, 2, 11.0), (6, 3, 8.0), (7, 2, 2.0)] {
        assert_eq!(value(&state, at(s, row, column)), n(expected), "row {row}, column {column}");
    }
    recalc(&mut state, &root);
    assert_eq!(value(&state, at(s, 7, 2)), n(4.0));
    assert_eq!(value(&state, at(s, 5, 2)), n(8.0));
}

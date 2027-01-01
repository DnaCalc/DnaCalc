//! What the engine keeps or shares and would answer from: each of these gave an old value, or one of another
//! workbook, sheet or cell. The cases are Codex's, from its review of 25 December 2026.

use calc_doc_model::value::{
    CalcValue, CellKey, ExcelText, GridArea, IdAllocator, NumericMode, SheetId,
};
use calc_doc_model::{
    ArrayFormula, ArrayKind, AuthoredRevision, CellInput, CellText, Definitions, FiniteNumber,
    FormulaText, ModelRoot, OpBatch, SheetEntry, SheetKey, SheetName,
    SheetVisibility, SkinLayout, Table, WorkbookOp,
};

use calc_engine::{
    EngineState, FormulaResult, RecalcProgress,
    Unobserved, WorkBudget, begin_recalc, commit_edit, finish, prepare_edit,
    step,
};
use calc_fml::reference::ReferenceTracker;

use calc_fml::{
    ApplicationFacts, CalcEnvironment, CalculationMode, CellFormatFacts,
    ColumnWidth, DateSystem, HorizontalAlignment, UserView, WorkbookFacts, WorkbookFile,
};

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
    let prepared = prepare_edit(state, root, &change).unwrap();
    let next = root.apply(&change).unwrap();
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

use calc_doc_model::{CachedValue, ExternalBook, ExternalSheet};
fn linked(src: &EngineState, model: &Arc<ModelRoot>, expr: &str) -> (CalcValue, bool) {
    let (ids, entries) = sheets(&["Dest", "remote"]);
    let dest = at(ids[0], 1, 1);
    let book = ExternalBook {
        target: Some("Other.xlsx".into()),
        absolute_target: None,
        file_name: Some("Other.xlsx".into()),
        defined_names: vec![],
        sheets: vec![ExternalSheet {
            name: "Data".into(),
            id: Some(ids[1]),
            cached: true,
            refresh_error: false,
            blanks: Default::default(),
            unsupported: Default::default(),
            left_out: Default::default(),
            cells: (1..=5)
                .map(|i| ((1, i), CachedValue::Number(FiniteNumber::new(77.).unwrap())))
                .collect(),
        }],
        ..ExternalBook::default()
    };
    let r = root(
        vec![entries[0].clone()],
        vec![(dest, formula(expr))],
        none().with_external_books(vec![Some(book)]),
    );
    let mut st = EngineState::new(&r);
    st.set_linked_workbook(1, Some(src.linked_snapshot(model.clone()).unwrap()));
    recalc(&mut st, &r);
    (
        value(&st, dest),
        st.result(dest)
            .unwrap()
            .calculated()
            .unwrap()
            .1
            .reads_external_links(),
    )
}
#[test]
fn a_new_clock_makes_every_reader_of_it_unproven() {
    let (ids, entries) = sheets(&["Data"]);
    let k = |c| at(ids[0], 1, c);
    let r = root(
        entries,
        vec![
            (k(1), formula("NOW()")),
            (k(2), formula("A1+1")),
            (k(3), formula("B1+1")),
        ],
        none(),
    );
    let mut st = EngineState::new(&r);
    st.set_environment(Some(CalcEnvironment::dates(DateSystem::System1900)));
    st.set_clock(Some(40000.));
    recalc(&mut st, &r);
    st.set_clock(Some(40001.));
    assert_eq!(linked(&st, &r, "[1]Data!B1"), (n(77.), true));
    let validation = st.validation(&r);
    assert!([1, 2, 3].iter().all(|i| validation.result(k(*i)).is_none()));
    assert!(st.validated_result(&r, k(3)).is_none());
    assert_eq!(linked(&st, &r, "[1]Data!C1"), (n(77.), true));
    recalc(&mut st, &r);
    assert_eq!(linked(&st, &r, "[1]Data!C1"), (n(40003.), false));
}
#[test]
fn a_format_edit_drops_what_an_interrupted_calculation_rounded() {
    for evaluated in [1, 2] {
        let (s, r) = precision_book();
        let b1 = at(s, 1, 2);
        let c1 = at(s, 1, 3);
        let mut st = EngineState::new(&r);
        st.set_workbook_facts(Some(Arc::new(Formats { b1, code: "0.0" })));
        let mut work = begin_recalc(&mut st, &r, NumericMode::Fast)
            .unwrap()
            .with_user_view(Some(as_displayed(s)));
        step(&st, &r, &mut work, WorkBudget::evaluations(evaluated), &mut Unobserved);
        let r = edit(&mut st, &r, vec![WorkbookOp::SetFormat { at: b1, format: Some(2) }]);
        st.set_workbook_facts(Some(Arc::new(Formats { b1, code: "0.00" })));
        let mut work = calc_engine::supersede_recalc(&mut st, &r, work, NumericMode::Fast)
            .unwrap()
            .with_user_view(Some(as_displayed(s)));
        assert_eq!(
            step(&st, &r, &mut work, WorkBudget::UNLIMITED, &mut Unobserved),
            RecalcProgress::Complete
        );
        finish(&mut st, &r, work).unwrap();
        assert_eq!([b1, c1].map(|k| value(&st, k)), [n(0.33), n(33.)]);
    }
}
#[test]
fn a_pivot_without_room_shows_its_error_everywhere() {
    use calc_doc_model::pivot::*;
    let (ids, entries) = sheets(&["Data"]);
    let s = ids[0];
    let a = at(s, 1, 1);
    let b = at(s, 1, 2);
    let mut piv = PivotState::default();
    piv.caches.caches.insert(
        1,
        Arc::new(PivotCache {
            id: 1,
            part: "p".into(),
            records_part: None,
            record_count: None,
            source_type: "worksheet".into(),
            source_connection_id: None,
            source_sheet: None,
            source_range: None,
            source_name: None,
            source_part: None,
            fields: vec![],
            calculated_items: vec![],
            attributes: Default::default(),
            unsupported: vec![],
            slicer_id: None,
            snapshot: Some(Arc::new(PivotSnapshot {
                records: vec![],
                origin: PivotSnapshotOrigin::SourceRead,
                source_revision: 0,
                numeric: NumericMode::Fast,
            })),
        }),
    );
    piv.sheets.entry(s).or_default().tables.push(PivotTable {
        name: "P".into(),
        part: "p".into(),
        cache_id: 1,
        area: GridArea::cell(a),
        collapsed: true,
        row_fields: vec![],
        column_fields: vec![],
        page_fields: vec![],
        filters: vec![],
        data_fields: vec![],
        attributes: Default::default(),
        location: Default::default(),
        fields: vec![],
        row_items: vec![],
        col_items: vec![],
        style: None,
        formats: vec![],
        unsupported: vec![],
        slicers: Default::default(),
    });
    let mut bare = piv.clone();
    Arc::make_mut(bare.caches.caches.get_mut(&1).unwrap()).snapshot = None;
    let no = root(
        entries.clone(),
        vec![(b, formula("A1+1"))],
        none().with_pivots(Arc::new(bare)),
    );
    let mut st = EngineState::new(&no);
    recalc(&mut st, &no);
    assert_eq!(value(&st, b), CalcValue::error(calc_value::WorksheetErrorCode::Spill));
    let changed = edit(
        &mut st,
        &no,
        vec![WorkbookOp::SetPivots(no.definitions().pivots().clone())],
    );
    recalc(&mut st, &changed);
    assert_eq!(value(&st, b), CalcValue::error(calc_value::WorksheetErrorCode::Spill));
    let mut rebuilt = st.rebuilt(&changed);
    recalc(&mut rebuilt, &changed);
    assert_eq!(value(&rebuilt, b), CalcValue::error(calc_value::WorksheetErrorCode::Spill));
    let r = root(
        entries,
        vec![(b, formula("A1+1"))],
        none().with_pivots(Arc::new(piv)),
    );
    let mut st = EngineState::new(&r);
    recalc(&mut st, &r);
    assert_eq!(value(&st, b), CalcValue::error(calc_value::WorksheetErrorCode::Spill));
    assert_eq!(linked(&st, &r, "[1]Data!A1+1"), (CalcValue::error(calc_value::WorksheetErrorCode::Spill), false));
}

#[test]
fn holding_a_clean_result_makes_its_formula_due() {
    let (ids, entries) = sheets(&["Data"]);
    let a = at(ids[0], 1, 1);
    let b = at(ids[0], 1, 2);
    let r = root(
        entries,
        vec![(a, formula("1+1")), (b, formula("A1+1"))],
        none(),
    );
    let mut st = EngineState::new(&r);
    recalc(&mut st, &r);
    assert!(st.hold_value(a, n(7.)));
    assert!(st.needs_recalc(&r));
    assert_eq!(st.stale(&r), Some(vec![a, b]));
    recalc(&mut st, &r);
    assert_eq!([a, b].map(|k| value(&st, k)), [n(2.), n(3.)]);
}
#[test]
fn a_literal_entered_in_a_spill_reaches_a_linked_workbook_at_once() {
    let (ids, entries) = sheets(&["Data"]);
    let a = at(ids[0], 1, 1);
    let b = at(ids[0], 1, 2);
    let r = root(
        entries,
        vec![(a, formula("_xlfn.SEQUENCE(1,2)"))],
        dynamic(a),
    );
    let mut st = EngineState::new(&r);
    recalc(&mut st, &r);
    assert_eq!(linked(&st, &r, "[1]Data!B1"), (n(2.), false));
    let r = edit(&mut st, &r, vec![set(b, number(42.))]);
    assert_eq!(linked(&st, &r, "[1]Data!B1"), (n(42.), false));
    recalc(&mut st, &r);
    assert_eq!(linked(&st, &r, "[1]Data!B1"), (n(42.), false));
}

use calc_doc_model::{DataTable, DataTableInputs};
#[test]
fn a_data_table_says_that_it_read_a_cached_link() {
    let (ids, entries) = sheets(&["Data", "Other"]);
    let k = |r, c| at(ids[0], r, c);
    let book = |id| ExternalBook {
        target: Some("Other.xlsx".into()),
        absolute_target: None,
        file_name: Some("Other.xlsx".into()),
        defined_names: vec![],
        sheets: vec![ExternalSheet {
            name: "Ext".into(),
            id: Some(id),
            cached: true,
            refresh_error: false,
            blanks: Default::default(),
            unsupported: Default::default(),
            left_out: Default::default(),
            cells: [((1, 1), CachedValue::Number(FiniteNumber::new(77.).unwrap()))].into(),
        }],
        ..ExternalBook::default()
    };
    // Read by the formula itself, by one it reads and that the input changes, by one it reads and that the
    // input leaves alone, and by the cell the input is taken from.
    for (header, helper, from) in [
        ("A1+[1]Ext!A1", "0", "1"),
        ("B1", "A1+[1]Ext!A1", "1"),
        ("A1+B1", "[1]Ext!A1", "1"),
        ("A1+77", "0", "[1]Ext!A1-76"),
        ("SUM(A1:B1)", "[1]Ext!A1", "1"),
    ] {
        let r = root(
            vec![entries[0].clone()],
            vec![
                (k(1, 1), number(1.)),
                (k(1, 2), formula(helper)),
                (k(2, 4), formula(header)),
                (k(3, 3), formula(from)),
                (k(4, 3), number(3.)),
            ],
            none().with_external_books(vec![Some(book(ids[1]))]).with_data_tables(vec![
                DataTable::new(area(ids[0], 3, 4, 4, 4), DataTableInputs::Column(k(1, 1))).unwrap(),
            ]),
        );
        let mut st = EngineState::new(&r);
        recalc(&mut st, &r);
        let (value, calculation) = st.result(k(3, 4)).unwrap().calculated().unwrap();
        assert_eq!((value, calculation.reads_external_links()), (&n(78.), true), "{header} {helper} {from}");
        let context = Context::new(&st, &r, Policy::CurrentValues).unwrap();
        let read = DetachedFormula::compile(&r, "D3", k(1, 5)).unwrap();
        assert!(read.evaluate_in(&context, k(1, 5)).is_err());
    }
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

use calc_engine::{
    DetachedEvaluationContext as Context, DetachedFormula, DetachedReadPolicy as Policy,
};
#[test]
fn a_detached_formula_does_not_read_another_table() {
    let (ids, entries) = sheets(&["F"]);
    let f = ids[0];
    let b = at(f, 2, 2);
    let e = at(f, 2, 5);
    let sales = |rows| table(1, "Sales", area(f, 1, 1, rows, 2), &["Qty", "Total"]);
    let tables = vec![
        sales(2),
        table(2, "Returns", area(f, 1, 4, 2, 5), &["Qty", "Total"]),
    ];
    let r = root(
        entries,
        vec![
            (at(f, 1, 1), text("Qty")),
            (at(f, 1, 2), text("Total")),
            (at(f, 1, 4), text("Qty")),
            (at(f, 1, 5), text("Total")),
            (at(f, 2, 1), number(7.)),
            (at(f, 2, 4), number(19.)),
            (at(f, 3, 1), number(10.)),
        ],
        Definitions::new(vec![], vec![], tables, []),
    );
    let mut st = EngineState::new(&r);
    recalc(&mut st, &r);
    let ctx = Context::new(&st, &r, Policy::CurrentValues).unwrap();
    let p = |k| DetachedFormula::compile(&r, "SUM([Qty])", k).unwrap();
    assert!(p(b).evaluate_in(&ctx, e).is_err());
    assert_eq!(p(e).evaluate_in(&ctx, e), Ok(n(19.)));
    // Another cell of the same table, and a table by its name from anywhere, are the same cells.
    assert_eq!(p(b).evaluate_in(&ctx, at(f, 2, 1)), Ok(n(7.)));
    let named = DetachedFormula::compile(&r, "SUM(Sales[Qty])", b).unwrap();
    assert_eq!(named.evaluate_in(&ctx, e), Ok(n(7.)));
    let p = DetachedFormula::compile(&r, "SUM(Sales[Qty])", e).unwrap();
    let old = r.clone();
    let r = edit(
        &mut st,
        &r,
        vec![WorkbookOp::SetTables(vec![
            sales(3),
            table(2, "Returns", area(f, 1, 4, 2, 5), &["Qty", "Total"]),
        ])],
    );
    recalc(&mut st, &r);
    assert!(p.evaluate(&st, &r, e).is_err());
    let fresh = DetachedFormula::compile(&r, "SUM(Sales[Qty])", e).unwrap();
    assert_eq!(fresh.evaluate(&st, &r, e), Ok(n(17.)));
    let plain = DetachedFormula::compile(&old, "SUM(A2:A3)", e).unwrap();
    assert_eq!(plain.evaluate(&st, &r, e), Ok(n(17.)));
}
#[test]
fn a_cell_and_the_area_of_that_cell_are_two_handles() {
    use calc_fml::ReferenceHandles;
    use calc_value::ReferenceLike;
    let t = ReferenceTracker::new();
    let v = t.pin();
    let k = at(sheets(&["Sheet1"]).0[0], 2, 5);
    let x = v.retain(&ReferenceLike::cell(k)).unwrap();
    let cell = |v: &calc_fml::reference::ReferenceView, h| v.resolve(h).unwrap().is_cell();
    assert!(cell(&v, &x));
    let y = v.retain(&ReferenceLike::area(GridArea::cell(k))).unwrap();
    assert_ne!(x, y);
    assert_eq!([&x, &y].map(|h| cell(&v, h)), [true, false]);
    assert_eq!([&x, &y].map(|h| cell(&t.pin(), h)), [true, false]);
    t.apply(&calc_fml::reference::StructuralEdit::Insert {
        sheet: k.sheet(),
        axis: calc_fml::reference::EditAxis::Rows,
        first: 10,
        count: 1,
    });
    assert_eq!([&x, &y].map(|h| cell(&t.pin(), h)), [true, false]);
    let view = t.pin();
    assert_eq!(view.retain(&ReferenceLike::cell(k)).unwrap(), x);
    assert_eq!(view.retain(&ReferenceLike::area(GridArea::cell(k))).unwrap(), y);
}

#[test]
fn an_undone_link_change_does_not_keep_the_other_workbook() {
    let (ids, entries) = sheets(&["Dest", "remote"]);
    let dest = at(ids[0], 1, 1);
    let book = ExternalBook {
        target: Some("Old.xlsx".into()),
        absolute_target: None,
        file_name: Some("Old.xlsx".into()),
        defined_names: vec![],
        sheets: vec![ExternalSheet {
            name: "Data".into(),
            id: Some(ids[1]),
            cached: true,
            refresh_error: false,
            blanks: Default::default(),
            unsupported: Default::default(),
            left_out: Default::default(),
            cells: Default::default(),
        }],
        ..ExternalBook::default()
    };
    let old = root(
        vec![entries[0].clone()],
        vec![(dest, formula("[1]Data!A1"))],
        none().with_external_books(vec![Some(book)]),
    );
    let mut st = EngineState::new(&old);
    let next = edit(
        &mut st,
        &old,
        vec![WorkbookOp::RetargetExternalBook {
            number: 1,
            target: "New.xlsx".to_owned(),
        }],
    );
    let (ids, entries) = sheets(&["Data"]);
    let src = root(entries, vec![(at(ids[0], 1, 1), number(42.))], none());
    st.set_linked_workbook(1, EngineState::new(&src).linked_snapshot(src.clone()));
    recalc(&mut st, &next);
    assert_eq!(value(&st, dest), n(42.));
    // The same model again keeps the workbook its link names.
    let mut same = st.rebuilt(&next);
    recalc(&mut same, &next);
    assert_eq!(value(&same, dest), n(42.));
    let undo = next.restored(&old).unwrap();
    let mut restored = st.rebuilt_holding_results(&undo, &|k| Some(k));
    recalc(&mut restored, &undo);
    assert_eq!(value(&restored, dest), n(0.));
}
#[test]
fn rows_hidden_by_default_are_left_out() {
    use calc_doc_model::{Axis, AxisFormat, AxisFormatEdit};
    let (ids, entries) = sheets(&["Data", "Calc"]);
    let s = ids[0];
    let a = at(s, 1, 1);
    let c = |r| at(ids[1], r, 1);
    let r = root(
        entries,
        vec![
            (a, number(7.)),
            (at(s, 2, 1), formula("SUBTOTAL(9,A1)")),
            (c(1), formula("SUBTOTAL(9,Data!A1:A2)")),
            (c(2), formula("SUBTOTAL(109,Data!A1:A2)")),
            (c(3), formula("_xlfn.AGGREGATE(9,3,Data!A1:A2)")),
        ],
        none(),
    );
    let mut st = EngineState::new(&r);
    let run = |st: &mut EngineState, r: &ModelRoot, visible: bool, expected: [f64; 3]| {
        recalc(st, r);
        assert_eq!(r.definitions().axis_layouts().cell_visible(a), visible);
        assert_eq!([1, 2, 3].map(|i| value(st, c(i))), expected.map(n));
    };
    run(&mut st, &r, true, [7., 7., 7.]);
    let r = edit(
        &mut st,
        &r,
        vec![WorkbookOp::SetRowsHiddenByDefault {
            sheet: s,
            hidden: true,
        }],
    );
    run(&mut st, &r, false, [7., 0., 0.]);
    let r = edit(
        &mut st,
        &r,
        vec![WorkbookOp::SetAxisFormat(
            AxisFormatEdit::new(s, Axis::Rows, 1, AxisFormat::default().with_hidden(true)).unwrap(),
        )],
    );
    run(&mut st, &r, false, [7., 0., 0.]);
}
#[test]
fn a_calculation_refuses_the_root_of_another_edit() {
    let (ids, entries) = sheets(&["Data"]);
    let s = ids[0];
    let k = |i| at(s, 1, i);
    let r = root(
        entries,
        vec![
            (k(1), number(0.)),
            (k(2), formula("SUM(A1:A40)")),
            (k(3), formula("SUM(A1:A40)")),
            (k(4), formula("A1")),
        ],
        none(),
    );
    let mut st = EngineState::new(&r);
    let one = edit(&mut st, &r, vec![set(k(1), number(1.))]);
    let two = r
        .apply(&OpBatch {
            base: r.revision(),
            operations: vec![set(k(1), number(2.))],
        })
        .unwrap();
    assert_eq!(one.revision(), two.revision());
    assert!(one.same_lineage(&two));
    let mut work = begin_recalc(&mut st, &one, NumericMode::Fast).unwrap();
    step(&st, &one, &mut work, budget_of_one(), &mut Unobserved);
    // The root itself held elsewhere goes on; the other edit's root does not.
    step(&st, &one.pin(), &mut work, budget_of_one(), &mut Unobserved);
    assert_eq!(
        step(&st, &two, &mut work, WorkBudget::UNLIMITED, &mut Unobserved),
        RecalcProgress::Failed
    );
    assert!(finish(&mut st, &two, work).is_err());
    recalc(&mut st, &one);
    assert_eq!([2, 3, 4].map(|i| value(&st, k(i))), [n(1.), n(1.), n(1.)]);
}
#[test]
fn conditional_inspection_counts_as_a_lotus_sheet_does() {
    let (ids, mut entries) = sheets(&["Data"]);
    entries[0] = entries[0].clone().with_lotus_evaluation(true);
    let k = |r, c| at(ids[0], r, c);
    let f = k(1, 3);
    let r = root(
        entries,
        vec![
            (k(1, 1), number(1.)),
            (k(2, 1), CellInput::Logical(true)),
            (k(1, 2), number(1.)),
            (k(2, 2), number(2.)),
            (k(3, 2), number(2.)),
            (f, formula("COUNTIF(B1:B3,SUM(A1:A20))")),
        ],
        none(),
    );
    let mut st = EngineState::new(&r);
    recalc(&mut st, &r);
    struct Seen;
    impl calc_fml::ConditionalObserver for Seen {
        fn begin(&mut self, _: calc_catalogue::FunctionId, _: &[GridArea], _: Option<GridArea>) -> bool {
            true
        }
        fn observe(&mut self, _: u64, _: &[calc_fml::CriterionVerdict]) -> bool {
            true
        }
    }
    assert_eq!(value(&st, f), n(2.));
    assert_eq!(
        DetachedFormula::observe_conditional(&st, &r, f, &NumericMode::Fast, &mut Seen),
        Ok(n(2.))
    );
}
#[test]
fn a_table_filter_makes_subtotals_due() {
    use calc_doc_model::{AutoFilter, FilterCriteria};
    let (ids, entries) = sheets(&["Data"]);
    let s = ids[0];
    let a = |r| at(s, r, 1);
    let d = |r| at(s, r, 4);
    let mut tbl = table(1, "Sales", area(s, 1, 1, 3, 1), &["Qty"]);
    tbl.filter = Some(AutoFilter::new(tbl.area));
    let r = root(
        entries,
        vec![
            (a(1), text("Qty")),
            (a(2), number(7.)),
            (a(3), number(5.)),
            (d(1), formula("SUBTOTAL(9,A2:A3)")),
            (d(2), formula("SUBTOTAL(109,A2:A3)")),
            (d(3), formula("_xlfn.AGGREGATE(9,3,A2:A3)")),
            (d(4), formula("D1*2")),
        ],
        Definitions::new(vec![], vec![], vec![tbl.clone()], []),
    );
    let mut st = EngineState::new(&r);
    let vals = |st: &EngineState| [1, 2, 3, 4].map(|i| value(st, d(i)).as_number().unwrap());
    recalc(&mut st, &r);
    assert_eq!(vals(&st), [12., 12., 12., 24.]);
    let mut filtered = tbl.clone();
    let f = filtered.filter.as_mut().unwrap();
    f.columns.insert(
        1,
        FilterCriteria::Values {
            values: vec!["7".into()],
            blank: false,
        },
    );
    f.filtered_rows.insert(3);
    assert!(f.valid());
    let r = edit(&mut st, &r, vec![WorkbookOp::SetTables(vec![filtered])]);
    assert!(st.needs_recalc(&r));
    assert!(st.validated_result(&r, d(1)).is_none());
    recalc(&mut st, &r);
    assert_eq!(vals(&st), [7., 7., 7., 14.]);
    let r = edit(&mut st, &r, vec![WorkbookOp::SetTables(vec![tbl])]);
    recalc(&mut st, &r);
    assert_eq!(vals(&st), [12., 12., 12., 24.]);
}
/// A spill reaching rows the sheet hides because it does not list them.
#[test]
fn a_spill_into_rows_hidden_by_default_is_hidden() {
    let (ids, entries) = sheets(&["Data", "Calc"]);
    let a = at(ids[0], 1, 1);
    let c = |r| at(ids[1], r, 1);
    let r = root(
        entries,
        vec![
            (a, formula("_xlfn.SEQUENCE(3)")),
            (c(1), formula("SUBTOTAL(9,Data!A1:A9)")),
            (c(2), formula("SUBTOTAL(109,Data!A1:A9)")),
        ],
        dynamic(a),
    );
    let mut st = EngineState::new(&r);
    let r = edit(
        &mut st,
        &r,
        vec![
            WorkbookOp::SetRowsHiddenByDefault { sheet: ids[0], hidden: true },
            WorkbookOp::SetAxisFormat(
                calc_doc_model::AxisFormatEdit::new(
                    ids[0],
                    calc_doc_model::Axis::Rows,
                    1,
                    calc_doc_model::AxisFormat::default(),
                )
                .unwrap(),
            ),
        ],
    );
    recalc(&mut st, &r);
    assert_eq!([1, 2].map(|i| value(&st, c(i))), [n(6.), n(1.)]);
    assert_eq!(st.rows_hidden_by_default(&r, area(ids[0], 1, 1, 9, 1)), [2, 3]);
}

use calc_fml::{
    CallableTable, UserFunction, UserFunctionContext, UserFunctionInvocation, UserFunctionStep,
    UserInvocationFrame,
};
use std::cell::RefCell;
use std::rc::Rc;

/// SLOW gives its argument back when an answer comes; it notes each argument it was called with.
#[derive(Debug)]
struct Slow(Rc<RefCell<Vec<CalcValue>>>);
#[derive(Debug)]
struct Waiting(u64);
impl UserFunction for Slow {
    fn allows_concurrent_async(&self) -> bool {
        true
    }
    fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
        unreachable!()
    }
    fn begin_call(
        &self,
        arguments: &[CalcValue],
        _: UserInvocationFrame,
        _: &mut dyn UserFunctionContext,
    ) -> Result<Option<Box<dyn UserFunctionInvocation>>, String> {
        self.0.borrow_mut().push(arguments[0].clone());
        Ok(Some(Box::new(Waiting(self.0.borrow().len() as u64))))
    }
}
impl UserFunctionInvocation for Waiting {
    fn resume(&mut self, context: &mut dyn UserFunctionContext, _: u64) -> Result<UserFunctionStep, String> {
        Ok(match context.take_async_result(self.0) {
            Some(value) => UserFunctionStep::Complete(value),
            None => UserFunctionStep::Awaiting { request: self.0 },
        })
    }
}
/// QUIET takes the formula that calls it from the volatile ones.
#[derive(Debug)]
struct Quiet;
impl UserFunction for Quiet {
    fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
        unreachable!()
    }
    fn call_with_context(
        &self,
        _: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        context.set_volatile(false);
        Ok(n(0.))
    }
}

/// Calculates; `replace` runs once, when a call first waits, and gives the calculation that takes over.
fn with_calls(
    state: &mut EngineState,
    root: &ModelRoot,
    mode: NumericMode,
    calls: &CallableTable,
    seen: &RefCell<Vec<CalcValue>>,
    mut replace: Option<&mut dyn FnMut(&mut EngineState, calc_engine::RecalcWork) -> calc_engine::RecalcWork>,
) {
    let mut work = begin_recalc(state, root, mode).unwrap().with_functions(calls);
    for _ in 0..9 {
        if step(state, root, &mut work, WorkBudget::UNLIMITED, &mut Unobserved) == RecalcProgress::Complete {
            finish(state, root, work).unwrap();
            return;
        }
        if let Some(replace) = replace.take() {
            work = replace(state, work).with_functions(calls);
        }
        let token = work.pending_async().next().cloned();
        if let Some(token) = token {
            let answer = seen.borrow()[token.request as usize - 1].clone();
            work.accept_async(state, root, &token, answer).unwrap();
        }
    }
    panic!("the calculation did not complete");
}

#[test]
fn a_waiting_call_does_not_keep_an_earlier_time() {
    let (ids, entries) = sheets(&["Data"]);
    let (a, b) = (at(ids[0], 1, 1), at(ids[0], 1, 2));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let mut calls = CallableTable::new();
    calls.register("SLOW", Rc::new(Slow(seen.clone()))).unwrap();
    calls.register("QUIET", Rc::new(Quiet)).unwrap();
    // The second formula asks for no time, so its call goes on.
    let c = at(ids[0], 1, 3);
    let r = root(
        entries,
        vec![
            (a, number(0.)),
            (b, formula("IF(A1,SLOW(NOW()+A1),QUIET())")),
            (c, formula("IF(A1,SLOW(A1+0),0)")),
        ],
        none().with_macro_enabled(true),
    );
    let mut st = EngineState::new(&r);
    st.set_callable_bindings(&r, calls.bindings());
    st.set_environment(Some(CalcEnvironment::dates(DateSystem::System1900)));
    st.set_clock(Some(45000.));
    with_calls(&mut st, &r, NumericMode::Fast, &calls, &seen, None);
    let r = edit(&mut st, &r, vec![set(a, number(1.))]);
    st.set_clock(Some(45001.));
    let mut later = |st: &mut EngineState, work| {
        st.set_clock(Some(45002.));
        calc_engine::supersede_recalc(st, &r, work, NumericMode::Fast).unwrap()
    };
    with_calls(&mut st, &r, NumericMode::Fast, &calls, &seen, Some(&mut later));
    assert_eq!([b, c].map(|k| value(&st, k)), [n(45003.), n(1.)]);
    let mut asked: Vec<_> = seen.borrow().iter().map(|value| value.as_number().unwrap()).collect();
    asked.sort_by(f64::total_cmp);
    assert_eq!(asked, [1., 45002., 45003.]);
}

#[test]
fn a_waiting_formula_does_not_keep_another_processors_bits() {
    use calc_value::ProcessorModel::{Amd, Intel};
    for expression in ["SLOW(LN(A1))", "LN(A1)+SLOW(0)"] {
        let (ids, entries) = sheets(&["Data"]);
        let b = at(ids[0], 1, 2);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut calls = CallableTable::new();
        calls.register("SLOW", Rc::new(Slow(seen.clone()))).unwrap();
        let r = root(
            entries,
            vec![
                (at(ids[0], 1, 1), number(f64::from_bits(0x420be30a078fed72))),
                (b, formula(expression)),
            ],
            none().with_macro_enabled(true),
        );
        let mut st = EngineState::new(&r);
        st.set_callable_bindings(&r, calls.bindings());
        let mut amd = |st: &mut EngineState, work| {
            calc_engine::supersede_recalc(st, &r, work, NumericMode::Model(Amd)).unwrap()
        };
        with_calls(&mut st, &r, NumericMode::Model(Intel), &calls, &seen, Some(&mut amd));
        // The processor's own answer (crates/calc-host/tests/processor.rs).
        assert_eq!(value(&st, b).as_number().unwrap().to_bits(), 0x40376deebfb7f46e, "{expression}");
    }
}

/// What the change of a cell reaches is kept from one change to the next, and found again once a formula has come,
/// gone or become a number.
#[test]
fn what_a_change_reaches_is_kept_only_while_the_formulas_stay() {
    let (ids, entries) = sheets(&["Data"]);
    let cell = |row, column| at(ids[0], row, column);
    let mut cells = vec![(cell(1, 1), number(1.)), (cell(1, 5), number(1.)), (cell(1, 2), formula("A1+1")), (cell(1, 3), formula("SUM(B1:B80)+E1"))];
    cells.extend((2..=80).map(|row| (cell(row, 2), formula(&format!("B{}+1", row - 1)))));
    let mut r = root(entries, cells, none());
    let mut st = EngineState::new(&r);
    recalc(&mut st, &r);
    let changes = [
        vec![set(cell(1, 1), number(2.))],
        vec![set(cell(1, 5), number(2.))],
        vec![set(cell(1, 1), number(3.))],
        vec![set(cell(1, 4), formula("A1*2"))],
        vec![set(cell(1, 1), number(4.))],
        vec![set(cell(1, 1), number(5.)), set(cell(1, 5), number(5.))],
        vec![set(cell(40, 2), number(7.))],
        vec![set(cell(1, 1), number(6.))],
        vec![set(cell(40, 2), formula("B39+1"))],
        vec![WorkbookOp::Clear { area: GridArea::cell(cell(1, 4)) }],
        vec![set(cell(1, 1), number(7.))],
        vec![set(cell(1, 1), number(8.)), set(cell(1, 5), number(8.))],
    ];
    for (step, change) in changes.into_iter().enumerate() {
        // Some are calculated one by one, some together.
        for operation in change {
            r = edit(&mut st, &r, vec![operation]);
            if step % 3 == 0 {
                recalc(&mut st, &r);
            }
        }
        recalc(&mut st, &r);
        let mut anew = EngineState::new(&r);
        recalc(&mut anew, &r);
        for held in [cell(1, 2), cell(39, 2), cell(80, 2), cell(1, 3), cell(1, 4)] {
            if matches!(r.cell(held), Some(CellInput::Formula(_))) {
                assert_eq!(value(&st, held), value(&anew, held), "{held:?} after change {step}");
            }
        }
    }
}

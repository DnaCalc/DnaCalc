//! Exact lookups over one range share an index (dc-69lqt), and sums of one range its total (dc-flmmy). Neither changes anything a workbook
//! shows: here every workbook is calculated twice, once as the application does and once under an
//! observer that is shown every run read, which the engine serves by the ordinary search alone. The
//! values, and the cells each result is certified as having read, must be the same, over random tables of
//! mixed values, on one thread and on several, in one step and in many, with edits in between.

use calc_doc_model::value::{
    CellKey, ExcelText, GridArea, IdAllocator, NumericMode, SheetId, WorksheetErrorCode,
};
use calc_doc_model::{
    ArrayFormula, ArrayKind, AuthoredRevision, CachedValue, CellInput, CellText, DataTable,
    DataTableInputs, Definitions, ExternalBook, ExternalSheet, FiniteNumber, FormulaText,
    ModelRoot, OpBatch, SheetEntry, SheetKey, SheetName, SheetVisibility, SkinLayout, WorkbookOp,
};
use calc_engine::contract::AbsenceKind;
use calc_engine::{
    CalcScope, EngineState, EvalSelection, FormulaResult, ReadObserver, RecalcProgress, RecalcWork,
    Unobserved, WorkBudget, begin_recalc, begin_recalc_scoped, commit_edit, finish, prepare_edit,
    step, take_spill_work,
};
use calc_fml::reference::CellRun;
use std::collections::BTreeSet;
use std::ops::ControlFlow;
use std::sync::Arc;

/// Shown every read, so the engine keeps to the ordinary search.
struct Watching;

impl ReadObserver for Watching {
    fn observe(&mut self, _: CellKey, _: GridArea, _: u64, _: CellRun<'_>) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }
}

/// A small generator of the same numbers on every run.
struct Draw(u64);

impl Draw {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 20) % n as u64) as usize
    }

    fn of<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

fn formula(text: &str) -> CellInput {
    CellInput::Formula(FormulaText::new(ExcelText::from_interop_assignment(text)).unwrap())
}

fn number(value: f64) -> CellInput {
    CellInput::Number(FiniteNumber::new(value).unwrap())
}

fn text(value: &str) -> CellInput {
    CellInput::Text(CellText::new(ExcelText::from_interop_assignment(value)).unwrap())
}

/// Texts equal and unequal to one another in case, length, marks, specials and pattern characters.
const TEXTS: [&str; 22] = [
    "ab",
    "AB",
    "aB",
    "a-b",
    "a'b",
    "ab ",
    "abc",
    "",
    "1",
    "TRUE",
    "a*",
    "a?",
    "~",
    "a~",
    "\u{e9}",
    "\u{c9}",
    "e\u{301}",
    "\u{e6}",
    "ae",
    "ab\u{ad}",
    "a\u{30fc}",
    "{ab}",
];

/// Lookup values as a formula writes them.
const KEYS: [&str; 34] = [
    "1",
    "2",
    "0",
    "-1",
    "0.1+0.2",
    "0.3",
    "TRUE",
    "FALSE",
    "Z99",
    "\"ab\"",
    "\"Ab\"",
    "\"a-b\"",
    "\"a'b\"",
    "\"ab \"",
    "\"\"",
    "\"1\"",
    "\"a*\"",
    "\"a?\"",
    "\"a~*\"",
    "\"a~?\"",
    "\"*\"",
    "\"~~\"",
    "\"\u{e9}\"",
    "\"E\u{301}\"",
    "\"\u{e6}\"",
    "\"AE\"",
    "\"ab\u{ad}\"",
    "\"aa\"",
    "\"{AB}\"",
    "REPT(\"a\",256)",
    "REPT(\"a\",255)",
    "H1",
    "H2",
    "NA()",
];

const COLUMNS: [&str; 7] = [
    "$A$1:$A$40",
    "$A$3:$A$35",
    "$B$1:$B$40",
    "$A:$A",
    "$B$20:$B$60",
    "INDIRECT(\"A1:A40\")",
    "OFFSET($B$1,0,0,40,1)",
];

/// What a cell of a table holds; `None` for blank.
fn held(draw: &mut Draw) -> Option<CellInput> {
    Some(match draw.below(20) {
        0..=3 => return None,
        4..=6 => number(draw.below(5) as f64 - 1.0),
        7 => number([-0.0, 0.3, 0.1 + 0.2, 1e300][draw.below(4)]),
        8..=11 => text(TEXTS[draw.below(TEXTS.len())]),
        12 => text(&"a".repeat(255 + draw.below(2))),
        13 => CellInput::Logical(draw.below(2) == 0),
        14 => CellInput::Error(WorksheetErrorCode::NA),
        // Formulas of the inputs H1 to H4, some calculated only when a lookup asks for them.
        _ => formula(draw.of(&[
            "H1+0",
            "H2-1",
            "H1&\"\"",
            "IF(H1>1,\"ab\",\"a-b\")",
            "IF(H2>1,1/0,2)",
            "H1=H2",
            "-H3*0",
            "Z99",
            "I1+0",
            "IF(H4>1,\"\u{e9}\",1)",
            "_xlfn.UNICHAR(233)",
            "1E+300*10*H1",
        ])),
    })
}

fn lookup(draw: &mut Draw) -> String {
    let key = draw.of(&KEYS);
    let line = draw.of(&COLUMNS);
    match draw.below(9) {
        0 => format!("VLOOKUP({key},$A$1:$C$40,{},FALSE)", 1 + draw.below(3)),
        1 => format!("VLOOKUP({key},$A$3:$B$35,2,0)"),
        2 => format!("HLOOKUP({key},$A$50:$Z$51,2,FALSE)"),
        3 | 4 => format!("MATCH({key},{line},0)"),
        5 => format!("_xlfn.XMATCH({key},{line},0,{})", draw.of(&["1", "-1"])),
        6 => format!("_xlfn.XMATCH({key},{line},2,{})", draw.of(&["1", "-1"])),
        7 => format!(
            "_xlfn.XLOOKUP({key},$A$1:$A$40,$B$1:$B$40,\"none\",0,{})",
            draw.of(&["1", "-1"])
        ),
        _ => format!("SUM(IFERROR(MATCH(H1:H4,{line},0),0))"),
    }
}

/// A SUM of a range that others sum too, beside other functions and in parts not always calculated.
/// In every third formula one is an AVERAGE.
fn sum(draw: &mut Draw) -> String {
    let range = draw.of(&[
        "$A$1:$A$40",
        "$A$1:$B$40",
        "$B$1:$B$40",
        "$A$3:$C$35",
        "$A:$A",
        "$A$50:$Z$51",
        "$A$1:$F$30",
        "$I$1:$O$40",
        "INDIRECT(\"A1:A40\")",
        "OFFSET($B$1,0,0,40,1)",
        "$B$20:$B$60",
    ]);
    let text = match draw.below(15) {
        // The last addition nearly cancels, which SUM makes 0.
        11 => "SUM($S$1:$S$20)".into(),
        9 => format!("COUNT({range})+COUNT($B$1:$B$40)+SUM({range})"),
        10 => format!("SUM({range})-MAX($A$1:$A$40)*COUNTBLANK({range})"),
        0..=3 => format!("SUM({range})"),
        4 => format!("H1/SUM({range})"),
        5 => format!("SUM({range})+SUM({range})"),
        6 => format!("IF(H2>1,SUM({range}),H3)"),
        7 => format!("IFERROR(SUM({range}),-1)+SUM({range},1)"),
        12..=14 => return conditional(draw),
        _ => format!("SUM(H1:H4,{range})-SUM({range})"),
    };
    if draw.below(3) == 0 {
        text.replacen("SUM(", "AVERAGE(", 1)
    } else {
        text
    }
}

/// A conditional function over ranges that others read too, with criteria that a table's cells meet in every
/// way: numbers, texts equal but for case, patterns, blanks, errors and orderings.
fn conditional(draw: &mut Draw) -> String {
    let mut range = || {
        draw.of(&[
            "$A$1:$A$40",
            "$B$1:$B$40",
            "$C$1:$C$40",
            "INDIRECT(\"A1:A40\")",
            "OFFSET($B$1,0,0,40,1)",
        ])
    };
    let (target, one, two) = (range(), range(), range());
    let mut criterion = || {
        draw.of(&[
            "1",
            "0",
            "\">0\"",
            "\"<>1\"",
            "\"<=2\"",
            "H1",
            "\"ab\"",
            "\"a*\"",
            "\"=\"",
            "\"<>\"",
            "\"\"",
            "TRUE",
            "Z99",
            "NA()",
            "\">a\"",
            "\"=1\"",
            "H1:H4",
            "{1;\"ab\"}",
        ])
    };
    let (a, b) = (criterion(), criterion());
    let text = match draw.below(8) {
        0 => format!("COUNTIF({one},{a})"),
        1 => format!("SUMIF({one},{a},{target})"),
        2 => format!("SUMIF({one},{a})"),
        3 => format!("COUNTIFS({one},{a},{two},{b})"),
        4 => format!("AVERAGEIFS({target},{one},{a},{two},{b})"),
        5 => format!("_xlfn.MAXIFS({target},{one},{a})"),
        // Cut at the last column: its offsets are not the range's own.
        6 => format!("SUMIF($A$1:$C$40,{a},$XFC$1)"),
        _ => format!("SUMIFS({target},{one},{a},{two},{b})"),
    };
    if a.len() + b.len() > 2 && (text.contains("H1:H4") || text.contains('{')) {
        format!("SUM(IFERROR({text},-7))")
    } else {
        text
    }
}

struct Book {
    sheet: SheetId,
    root: Arc<ModelRoot>,
    /// The cells whose results are compared.
    watched: Vec<CellKey>,
}

impl Book {
    fn at(&self, row: u32, column: u32) -> CellKey {
        CellKey::new(self.sheet, row, column).unwrap()
    }
}

/// Tables in A1:C40 and A50:Z51, inputs in H1:H4 with I1 a formula of them, lookups in F and, when
/// `extras`, a spill down B whose length is H3 and a what-if table over H1.
fn book(draw: &mut Draw, extras: bool, sums: bool) -> Book {
    // Most sums meet an error in a table as mixed as a lookup's, and one that does shares nothing.
    let held = |draw: &mut Draw| loop {
        let input = held(draw);
        if !sums
            || draw.below(12) == 0
            || !matches!(input, Some(CellInput::Error(_) | CellInput::Formula(_)))
        {
            return input;
        }
    };
    let mut ids: IdAllocator<SheetId> = IdAllocator::new();
    let sheet = ids.issue().unwrap();
    let at = |row, column| CellKey::new(sheet, row, column).unwrap();
    let mut cells = Vec::new();
    let mut put = |row, column, input: Option<CellInput>| {
        if let Some(input) = input {
            cells.push((at(row, column), input));
        }
    };
    for row in 1..=40 {
        for column in 1..=3 {
            if extras && column == 2 && (30..=36).contains(&row) {
                continue;
            }
            put(row, column, held(draw));
        }
    }
    for column in 1..=26 {
        put(50, column, held(draw));
        put(51, column, held(draw));
    }
    for (row, value) in [(1, 0.1), (2, 0.2), (3, -0.3)] {
        put(row, 19, sums.then(|| number(value)));
    }
    for row in 1..=4 {
        put(row, 8, Some(number(draw.below(4) as f64)));
    }
    put(1, 9, Some(formula("J1*1")));
    put(1, 10, Some(formula("H1+H2")));
    for row in 1..=60 {
        let source = if sums && draw.below(4) > 0 {
            sum(draw)
        } else {
            lookup(draw)
        };
        put(row, 6, Some(formula(&source)));
    }
    let (mut arrays, mut tables) = (Vec::new(), Vec::new());
    if extras {
        // Cells of the tables that read the spill in B: calculated once before it has its length,
        // and again after, with lookups on either side.
        for row in [4, 9, 17, 26] {
            put(
                row,
                1,
                Some(formula(draw.of(&[
                    "B32+0",
                    "COUNT(B30:B36)",
                    "SUM(B31:B36)",
                    "B33&\"\"",
                ]))),
            );
        }
        // A spill that searches the cells it fills, which it reads otherwise than others do. The
        // reference is known only once evaluated, or the formula would be circular from the start.
        put(
            1,
            15,
            Some(formula(
                "_xlfn.SEQUENCE(H4+1)+0*IFERROR(MATCH(H1,INDIRECT(\"O1:O40\"),0)+MATCH(H2,INDIRECT(\"O1:O40\"),0),0)",
            )),
        );
        arrays.push(ArrayFormula::new(
            GridArea::cell(at(1, 15)),
            ArrayKind::Dynamic { collapsed: false },
        ));
        for row in 1..=4 {
            put(
                row,
                17,
                Some(formula(&format!("MATCH({row},$O$1:$O$40,0)"))),
            );
        }
        if sums {
            // The same for a spill that sums the cells it fills, among sums of them.
            put(
                1,
                21,
                Some(formula("_xlfn.SEQUENCE(H4+2)+SUM(INDIRECT(\"U2:U40\"))")),
            );
            arrays.push(ArrayFormula::new(
                GridArea::cell(at(1, 21)),
                ArrayKind::Dynamic { collapsed: false },
            ));
            for row in 1..=8 {
                put(row, 23, Some(formula("SUM($U$2:$U$40)")));
            }
        }
        put(30, 2, Some(formula("_xlfn.SEQUENCE(H3+1)")));
        arrays.push(ArrayFormula::new(
            GridArea::cell(at(30, 2)),
            ArrayKind::Dynamic { collapsed: false },
        ));
        put(
            1,
            13,
            Some(formula(
                "SUM(IFERROR(MATCH(H1,$A$1:$A$40,0),0),IFERROR(MATCH(\"ab\",$A$1:$A$40,0),0))",
            )),
        );
        for row in 2..=6 {
            put(row, 12, Some(number(f64::from(row) - 3.0)));
        }
        let area = GridArea::new(at(2, 13), at(6, 13)).unwrap();
        tables.push(DataTable::new(area, DataTableInputs::Column(at(1, 8))).unwrap());
    }
    // A formula over the lookups, some of which wait for it to be reached.
    put(61, 6, Some(formula("SUM(IFERROR(F1:F60,0))")));
    cells.sort_by_key(|(at, _)| (at.row(), at.column()));
    let watched = cells
        .iter()
        .filter(|(_, input)| matches!(input, CellInput::Formula(_)))
        .map(|(at, _)| *at);
    let watched = watched
        .chain((2..=6).filter(|_| extras).map(|row| at(row, 13)))
        .collect();
    let entry = SheetEntry::new(
        sheet,
        SheetKey::new(1),
        SheetName::new(ExcelText::from_interop_assignment("S")).unwrap(),
        SheetVisibility::Visible,
    );
    let root = ModelRoot::with_definitions(
        AuthoredRevision::new(0),
        vec![entry],
        cells,
        SkinLayout::default(),
        Definitions::new(arrays, vec![], vec![], []).with_data_tables(tables),
    )
    .unwrap();
    Book {
        sheet,
        root,
        watched,
    }
}

fn calculate(
    state: &mut EngineState,
    root: &ModelRoot,
    budget: WorkBudget,
    observer: &mut dyn ReadObserver,
) {
    let work = begin_recalc(state, root, NumericMode::Fast).unwrap();
    complete(state, root, work, budget, observer);
}

/// Calculates only the cells of `area`, as Range.Calculate does: what they read may be out of date.
fn calculate_area(
    state: &mut EngineState,
    root: &ModelRoot,
    area: GridArea,
    observer: &mut dyn ReadObserver,
) {
    let scope = CalcScope::Range(vec![area]);
    let work = begin_recalc_scoped(
        state,
        root,
        NumericMode::Fast,
        scope,
        EvalSelection::ForceAll,
    )
    .unwrap();
    complete(state, root, work, WorkBudget::UNLIMITED, observer);
}

fn complete(
    state: &mut EngineState,
    root: &ModelRoot,
    mut work: RecalcWork,
    budget: WorkBudget,
    observer: &mut dyn ReadObserver,
) {
    for _ in 0..100_000 {
        match step(state, root, &mut work, budget, observer) {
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

/// The cells a result is certified as having read, and those of them it found blank, by row and
/// column.
fn reads(result: Option<&FormulaResult>) -> [BTreeSet<(u32, u32)>; 2] {
    let Some(stamp) = result.and_then(FormulaResult::stamp) else {
        return Default::default();
    };
    let cells = |area: GridArea| {
        let (first, last) = (area.first(), area.last());
        (first.row()..=last.row().min(100))
            .flat_map(move |row| (first.column()..=last.column()).map(move |column| (row, column)))
    };
    let read = stamp
        .reads
        .dependencies
        .iter()
        .flat_map(|read| cells(read.region))
        .collect();
    let mut blank = BTreeSet::new();
    for absence in stamp
        .reads
        .absences
        .iter()
        .filter(|absence| absence.kind == AbsenceKind::ReadBlank)
    {
        let width = u64::from(absence.region.column_count());
        let first = absence.region.first();
        for at in absence
            .blanks
            .iter()
            .flat_map(|run| run.offset..run.offset + run.len)
        {
            if at / width < 100 {
                blank.insert((
                    first.row() + (at / width) as u32,
                    first.column() + (at % width) as u32,
                ));
            }
        }
    }
    [read, blank]
}

/// A result has the value of the ordinary search and has read what that search reads. A search
/// reads whole runs of cells, and where one ends also depends on which cells had a value when it
/// was read; so past the cell where a search ends the two may differ.
fn compare(book: &Book, indexed: &EngineState, plain: &EngineState, says: &str) {
    for &cell in &book.watched {
        let (a, b) = (indexed.result(cell), plain.result(cell));
        let formula = match book.root.cell(cell) {
            Some(CellInput::Formula(formula)) => {
                String::from_utf16_lossy(formula.rendered().utf16_code_units())
                    .replace("[1]Data!", "")
            }
            _ => String::new(),
        };
        let says = format!(
            "{says}, row {} column {} {formula}",
            cell.row(),
            cell.column()
        );
        let value = |result: Option<&FormulaResult>| match result {
            Some(FormulaResult::Calculated { value, .. }) => format!("{value:?}"),
            // The rest of a refusal names the workbook, and there are two.
            Some(FormulaResult::NotModeled { refusal, .. }) => format!("{refusal:?}"),
            other => format!("{other:?}"),
        };
        assert_eq!(value(a), value(b), "{says}");
        // Whether it used a value that a calculation of part of a sheet left out of date.
        let cached = |result: Option<&FormulaResult>| {
            result.and_then(FormulaResult::stamp).is_some_and(|stamp| {
                stamp
                    .reads
                    .dependencies
                    .iter()
                    .any(|read| !read.boundary_caches.is_empty())
            })
        };
        assert_eq!(
            cached(a),
            cached(b),
            "{says}: a cached value used by one alone"
        );
        // The cells it depends on beside those its text names.
        if !formula.contains("MATCH(") && !formula.contains("LOOKUP(") {
            let further = |state: &EngineState| {
                let node = state.nodes().find(|node| node.anchor() == cell);
                node.map(|node| format!("{:?}", node.dynamic_prerequisites()))
            };
            assert_eq!(
                further(indexed),
                further(plain),
                "{says}: depends on other cells"
            );
        }
        let ([read, blank], [plain_read, plain_blank]) = (reads(a), reads(b));
        let both: BTreeSet<_> = read.intersection(&plain_read).copied().collect();
        for only in read.symmetric_difference(&plain_read) {
            let later = both.iter().find(|at| {
                (at.1 == only.1 && at.0 > only.0)
                    || (only.0 >= 50 && at.0 == only.0 && at.1 > only.1)
            });
            assert_eq!(
                later, None,
                "{says}: {only:?} was read by one, and a cell after it by both"
            );
        }
        for at in &both {
            assert_eq!(
                blank.contains(at),
                plain_blank.contains(at),
                "{says}: blank {at:?}"
            );
        }
        // A search that finds nothing reads its line to the end, and one that does as far as there.
        let found = b
            .and_then(FormulaResult::calculated)
            .and_then(|(value, _)| value.as_number());
        let single = formula.starts_with("MATCH(")
            || formula.contains("XMATCH(") && !formula.starts_with("SUM");
        let missed = found.is_none() && !formula.starts_with("SUM");
        if missed && (single || formula.contains("LOOKUP(")) && value(b).contains("NA") {
            assert!(
                plain_read.is_subset(&read),
                "{says}: a miss that did not read every cell"
            );
        }
        if let Some(found) = found.filter(|_| single) {
            let line = COLUMNS
                .iter()
                .find(|line| formula.contains(&format!(",{line},")));
            let (top, column) = match *line.expect("a line of the test") {
                "$A$3:$A$35" => (3, 1),
                "$B$20:$B$60" => (20, 2),
                line if line.contains('B') => (1, 2),
                _ => (1, 1),
            };
            let at = (top + found as u32 - 1, column);
            assert!(
                at.0 > 100 || read.contains(&at),
                "{says}: found at {at:?}, which it did not read"
            );
        }
    }
}

fn edit(states: [&mut EngineState; 2], book: &mut Book, operations: Vec<WorkbookOp>) {
    let change = OpBatch {
        base: book.root.revision(),
        operations,
    };
    let next = book.root.apply(&change).unwrap();
    for state in states {
        commit_edit(prepare_edit(state, &book.root, &change).unwrap());
    }
    book.root = next;
}

fn run(seeds: std::ops::Range<u64>, extras: bool, threads: usize, budget: WorkBudget) -> u64 {
    run_with(seeds, extras, false, threads, budget)[0]
}

/// How many searches the index answered, and how many sums and how many ranges of conditional functions an
/// earlier read did.
fn run_with(
    seeds: std::ops::Range<u64>,
    extras: bool,
    sums: bool,
    threads: usize,
    budget: WorkBudget,
) -> [u64; 3] {
    let _ = take_spill_work();
    for seed in seeds {
        let draw = &mut Draw(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut book = book(draw, extras, sums);
        let mut indexed = EngineState::new(&book.root);
        indexed.set_threads(threads);
        indexed.set_parallel_minimum(1, 1);
        let mut plain = EngineState::new(&book.root);
        for round in 0..5 {
            calculate(&mut indexed, &book.root, budget, &mut Unobserved);
            calculate(&mut plain, &book.root, budget, &mut Watching);
            compare(
                &book,
                &indexed,
                &plain,
                &format!("seed {seed}, round {round}"),
            );
            // One edit or several before the next calculation, as in manual calculation.
            for _ in 0..1 + draw.below(3) {
                let (at, input) = if draw.below(2) == 0 {
                    (
                        book.at(1 + draw.below(4) as u32, 8),
                        Some(number(draw.below(4) as f64)),
                    )
                } else {
                    let row = 1 + draw.below(29) as u32;
                    (book.at(row, 1 + draw.below(2) as u32), held(draw))
                };
                let operation = match input {
                    Some(input) => WorkbookOp::SetCell { at, input },
                    None => WorkbookOp::Clear {
                        area: GridArea::cell(at),
                    },
                };
                edit([&mut indexed, &mut plain], &mut book, vec![operation]);
            }
            book.watched.retain(|&at| {
                matches!(book.root.cell(at), Some(CellInput::Formula(_))) || at.column() == 13
            });
            if draw.below(3) == 0 {
                let top = 1 + draw.below(40) as u32;
                let area = GridArea::new(book.at(top, 6), book.at(top + 19, 6)).unwrap();
                calculate_area(&mut indexed, &book.root, area, &mut Unobserved);
                calculate_area(&mut plain, &book.root, area, &mut Watching);
                compare(
                    &book,
                    &indexed,
                    &plain,
                    &format!("seed {seed}, round {round}, part"),
                );
            }
        }
    }
    let work = take_spill_work();
    [work.indexed_searches, work.shared_sums, work.shared_cells]
}

#[test]
fn a_shared_sum_is_the_sum() {
    let [_, shared, ranges] = run_with(200..260, false, true, 1, WorkBudget::UNLIMITED);
    assert!(shared > 1_000, "{shared} sums were shared");
    assert!(ranges > 1_000, "{ranges} ranges were shared");
}

#[test]
fn a_shared_sum_is_the_sum_step_by_step() {
    let [_, shared, ranges] = run_with(260..285, false, true, 1, WorkBudget::evaluations(1));
    assert!(shared > 300, "{shared} sums were shared");
    assert!(ranges > 300, "{ranges} ranges were shared");
}

#[test]
fn a_shared_sum_is_the_sum_on_several_threads() {
    run_with(285..320, false, true, 3, WorkBudget::UNLIMITED);
}

#[test]
fn a_shared_sum_is_the_sum_beside_spills_and_what_if_tables() {
    let [_, shared, ranges] = run_with(320..370, true, true, 1, WorkBudget::UNLIMITED);
    assert!(shared > 300, "{shared} sums were shared");
    assert!(ranges > 300, "{ranges} ranges were shared");
    run_with(370..390, true, true, 1, WorkBudget::evaluations(1));
}

#[test]
fn the_index_answers_as_the_search_does() {
    let indexed = run(1..40, false, 1, WorkBudget::UNLIMITED);
    assert!(indexed > 1_000, "the index answered {indexed} searches");
}

#[test]
fn the_index_answers_as_the_search_does_step_by_step() {
    let indexed = run(40..60, false, 1, WorkBudget::evaluations(1));
    assert!(indexed > 500, "the index answered {indexed} searches");
}

#[test]
fn the_index_answers_as_the_search_does_on_several_threads() {
    run(60..90, false, 3, WorkBudget::UNLIMITED);
}

#[test]
fn the_index_answers_as_the_search_does_beside_spills_and_what_if_tables() {
    let indexed = run(90..120, true, 1, WorkBudget::UNLIMITED);
    assert!(indexed > 500, "the index answered {indexed} searches");
    run(120..135, true, 1, WorkBudget::evaluations(1));
}

/// The values a link to another workbook caches are searched by the index too (dc-h25d7.6), and a
/// result found there is still marked as one read from a link's cache.
#[test]
fn the_index_answers_as_the_search_does_in_a_links_cache() {
    let _ = take_spill_work();
    let (mut live, mut mixed) = (0, 0);
    for seed in 300..345u64 {
        let draw = &mut Draw(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let (sheet, linked) = (ids.issue().unwrap(), ids.issue().unwrap());
        let (mut held_there, mut blanks) = (std::collections::BTreeMap::new(), BTreeSet::new());
        // In a third of the workbooks the other one is open, in half of those with its formulas not
        // calculated: their cells are then read from the link's cache, and the others are not.
        let open = seed % 3 == 1;
        let calculated = seed % 2 == 0;
        let mut there = Vec::new();
        for at in (1..=40)
            .flat_map(|row| (1..=3).map(move |column| (row, column)))
            .chain((1..=26).map(|column| (50, column)))
        {
            let input = held(draw);
            if let Some(input) = &input {
                there.push((CellKey::new(linked, at.0, at.1).unwrap(), input.clone()));
            }
            match input {
                Some(CellInput::Number(value)) => {
                    drop(held_there.insert(at, CachedValue::Number(value)))
                }
                Some(CellInput::Text(value)) => {
                    drop(held_there.insert(at, CachedValue::Text(value)))
                }
                Some(CellInput::Logical(value)) => {
                    drop(held_there.insert(at, CachedValue::Logical(value)))
                }
                Some(CellInput::Error(value)) => {
                    drop(held_there.insert(at, CachedValue::Error(value)))
                }
                Some(_) => drop(blanks.insert(at)),
                None => {}
            }
        }
        let external = ExternalBook {
            target: Some("Other.xlsx".into()),
            absolute_target: None,
            file_name: Some("Other.xlsx".into()),
            sheets: vec![ExternalSheet {
                name: "Data".into(),
                id: Some(linked),
                cached: seed % 10 != 0,
                refresh_error: seed % 3 == 0,
                cells: held_there,
                blanks,
            }],
            defined_names: vec![],
            ..ExternalBook::default()
        };
        let at = |row, column| CellKey::new(sheet, row, column).unwrap();
        let mut cells: Vec<_> = (1..=4)
            .map(|row| (at(row, 8), number(draw.below(4) as f64)))
            .collect();
        for row in 1..=60 {
            let text = loop {
                let text = lookup(draw);
                if !text.contains("INDIRECT") {
                    break text;
                }
            };
            let text = ["$A$", "$B$", "$A:$A"]
                .into_iter()
                .fold(text, |text, from| {
                    text.replace(&format!(",{from}"), &format!(",[1]Data!{from}"))
                        .replace(&format!("({from}"), &format!("([1]Data!{from}"))
                });
            cells.push((at(row, 6), formula(&text)));
        }
        cells.sort_by_key(|(at, _)| (at.row(), at.column()));
        let watched = (1..=60).map(|row| at(row, 6)).collect();
        let name = SheetName::new(ExcelText::from_interop_assignment("S")).unwrap();
        let entry = SheetEntry::new(sheet, SheetKey::new(1), name, SheetVisibility::Visible);
        let definitions =
            Definitions::new(vec![], vec![], vec![], []).with_external_books(vec![Some(external)]);
        let root = ModelRoot::with_definitions(
            AuthoredRevision::new(0),
            vec![entry],
            cells,
            SkinLayout::default(),
            definitions,
        );
        let mut book = Book {
            sheet,
            root: root.unwrap(),
            watched,
        };
        let (mut indexed, mut plain) = (EngineState::new(&book.root), EngineState::new(&book.root));
        if open {
            let name = SheetName::new(ExcelText::from_interop_assignment("Data")).unwrap();
            let entry = SheetEntry::new(linked, SheetKey::new(1), name, SheetVisibility::Visible);
            let source =
                ModelRoot::with_cells(AuthoredRevision::new(0), vec![entry], there).unwrap();
            let mut state = EngineState::new(&source);
            if calculated {
                calculate(&mut state, &source, WorkBudget::UNLIMITED, &mut Unobserved);
            }
            let snapshot = state.linked_snapshot(source).unwrap();
            indexed.set_linked_workbook(1, Some(snapshot.clone()));
            plain.set_linked_workbook(1, Some(snapshot));
        }
        for round in 0..3 {
            calculate(
                &mut indexed,
                &book.root,
                WorkBudget::UNLIMITED,
                &mut Unobserved,
            );
            calculate(&mut plain, &book.root, WorkBudget::UNLIMITED, &mut Watching);
            compare(
                &book,
                &indexed,
                &plain,
                &format!("seed {seed}, round {round}"),
            );
            for &cell in &book.watched {
                let marked = |state: &EngineState| match state.result(cell) {
                    Some(
                        FormulaResult::Calculated { calculation, .. }
                        | FormulaResult::NotModeled { calculation, .. },
                    ) => Some(calculation.reads_external_links()),
                    _ => None,
                };
                assert_eq!(
                    marked(&indexed),
                    marked(&plain),
                    "seed {seed}, round {round}, {cell:?}"
                );
                if open {
                    let marked = marked(&plain) == Some(true);
                    live += u32::from(!marked);
                    mixed += u32::from(marked);
                }
            }
            let input = number(draw.below(4) as f64);
            let operation = WorkbookOp::SetCell {
                at: book.at(1 + draw.below(4) as u32, 8),
                input,
            };
            edit([&mut indexed, &mut plain], &mut book, vec![operation]);
        }
    }
    let answered = take_spill_work().indexed_searches;
    assert!(answered > 500, "the index answered {answered} searches");
    assert!(
        live > 100 && mixed > 100,
        "{live} results not marked, {mixed} marked"
    );
}

/// SUM on a sheet with Lotus evaluation adds the logicals a range holds, and on any other sheet it does
/// not, so neither may take the other's total.
#[test]
fn a_sum_on_a_sheet_with_lotus_evaluation_is_not_shared() {
    let mut ids: IdAllocator<SheetId> = IdAllocator::new();
    let sheets = [ids.issue().unwrap(), ids.issue().unwrap()];
    let entries = [("Plain", false), ("Lotus", true)]
        .iter()
        .zip(sheets)
        .zip(1..)
        .map(|(((name, lotus), sheet), key)| {
            let name = SheetName::new(ExcelText::from_interop_assignment(name)).unwrap();
            SheetEntry::new(sheet, SheetKey::new(key), name, SheetVisibility::Visible)
                .with_lotus_evaluation(*lotus)
        });
    let at = |sheet: usize, row, column| CellKey::new(sheets[sheet], row, column).unwrap();
    let mut cells = vec![
        (at(0, 1, 1), number(5.0)),
        (at(0, 2, 1), CellInput::Logical(true)),
    ];
    // A short range is always read.
    cells.extend((3..=40).map(|row| (at(0, row, 1), number(0.0))));
    // Whichever sheet is calculated first, one of these waits for its first cell and comes last.
    for (sheet, first) in [(0, "Lotus!B1"), (1, "Plain!B1")] {
        cells.push((at(sheet, 1, 2), formula("SUM(Plain!$A$1:$A$40)")));
        cells.push((
            at(sheet, 2, 2),
            formula(&format!("IF({first}>0,SUM(Plain!$A$1:$A$40))")),
        ));
    }
    cells.sort_by_key(|(at, _)| (at.sheet() != sheets[0], at.row(), at.column()));
    let root = ModelRoot::with_definitions(
        AuthoredRevision::new(0),
        entries.collect(),
        cells,
        SkinLayout::default(),
        Definitions::new(vec![], vec![], vec![], []),
    )
    .unwrap();
    let mut state = EngineState::new(&root);
    calculate(&mut state, &root, WorkBudget::UNLIMITED, &mut Unobserved);
    for (sheet, sum) in [(0, 5.0), (1, 6.0)] {
        for row in [1, 2] {
            let found = state
                .result(at(sheet, row, 2))
                .and_then(FormulaResult::calculated)
                .and_then(|(value, _)| value.as_number());
            assert_eq!(found, Some(sum), "sheet {sheet}, row {row}");
        }
    }
}

//! What a formula reads is found without a look at everything else in the workbook (dc-h25d7.6): the
//! arrays that meet a range, the spills that could reach a blank, the cells of an array still to be
//! calculated and the values an array formula of a few cells shows. None of it changes a value: each
//! workbook here is calculated edit by edit and again from nothing, and a formula that finds its cells
//! only as it runs is beside one that names them.

use calc_doc_model::value::{
    CalcValue, CellKey, ExcelText, GridArea, IdAllocator, NumericMode, SheetId, WorksheetErrorCode,
};
use calc_doc_model::{
    ArrayFormula, ArrayKind, AuthoredRevision, CellInput, Definitions, FiniteNumber, FormulaText,
    ModelRoot, OpBatch, SheetEntry, SheetKey, SheetName, SheetVisibility, SkinLayout, WorkbookOp,
};
use calc_engine::{
    EngineState, RecalcProgress, Unobserved, WorkBudget, begin_recalc, commit_edit, finish,
    prepare_edit, step,
};
use std::sync::Arc;

struct Draw(u64);

impl Draw {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 20) % n as u64) as usize
    }
}

fn formula(text: &str) -> CellInput {
    CellInput::Formula(FormulaText::new(ExcelText::from_interop_assignment(text)).unwrap())
}

fn number(value: f64) -> CellInput {
    CellInput::Number(FiniteNumber::new(value).unwrap())
}

/// A cell of the table A1:C60: blank, a number, or a formula, many calculated after what reads them.
fn held(draw: &mut Draw) -> Option<CellInput> {
    Some(match draw.below(12) {
        0..=2 => return None,
        3..=5 => number(draw.below(9) as f64 - 4.0),
        6 if draw.below(4) == 0 => CellInput::Error(WorksheetErrorCode::NA),
        7 if draw.below(3) == 0 => formula("1/(D2-1)"),
        _ => formula(&format!("Z{}*2", 1 + draw.below(8))),
    })
}

/// Formulas over a range `$`, written with its name and with INDIRECT.
const OVER: [&str; 10] = [
    "SUM(IF(ISERROR($),1,0))",
    "SUM($*1)",
    "MAX($*1)",
    "LARGE($*1,D1)",
    "PERCENTILE(IFERROR($,0),0.5)",
    "SUM($+0,1/0)",
    "COUNT($*1)",
    "SUMPRODUCT($*1,$*1)",
    "SUM(IFERROR($*2,-1),D1)",
    "TEXTJOIN(\",\",TRUE,$&\"\")",
];

const RANGES: [&str; 3] = ["A1:A60", "A1:C20", "B5:C60"];

fn calculate(state: &mut EngineState, root: &ModelRoot) {
    let mut work = begin_recalc(state, root, NumericMode::Fast).unwrap();
    loop {
        match step(
            state,
            root,
            &mut work,
            WorkBudget::UNLIMITED,
            &mut Unobserved,
        ) {
            RecalcProgress::Complete => return drop(finish(state, root, work).unwrap()),
            RecalcProgress::Failed => panic!("the calculation failed"),
            _ => {}
        }
    }
}

fn shown(state: &EngineState, root: &ModelRoot, at: CellKey) -> Option<CalcValue> {
    if let Some(spill) = state.spill_covering(at) {
        return Some(spill.value_at(at).clone());
    }
    match root.cell(at) {
        Some(CellInput::Formula(_)) => {
            let result = state.result(at).expect("a calculated cell");
            Some(
                result
                    .calculated()
                    .unwrap_or_else(|| panic!("{at:?}: {result:?}"))
                    .0
                    .clone(),
            )
        }
        Some(CellInput::Number(value)) => Some(CalcValue::number(value.get())),
        Some(CellInput::Error(code)) => Some(CalcValue::error(*code)),
        _ => None,
    }
}

#[test]
fn what_a_formula_finds_nearby_is_what_a_look_at_everything_finds() {
    for seed in 1..=12u64 {
        let draw = &mut Draw(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = ids.issue().unwrap();
        let at = |row, column| CellKey::new(sheet, row, column).unwrap();
        let (mut cells, mut arrays) = (Vec::new(), Vec::new());
        for (row, column) in (1..=60).flat_map(|row| (1..=3).map(move |column| (row, column))) {
            cells.extend(held(draw).map(|input| (at(row, column), input)));
        }
        cells.push((at(1, 4), number(2.0)));
        cells.push((at(2, 4), number(3.0)));
        for row in 1..=8 {
            cells.push((at(row, 26), formula(&format!("Y{row}+D1"))));
            cells.push((at(row, 25), formula(&format!("D2*{row}"))));
        }
        // F by the range's name, G by INDIRECT.
        let mut pairs = Vec::new();
        for (index, (source, range)) in OVER.iter().flat_map(|s| RANGES.map(|r| (s, r))).enumerate()
        {
            let row = 1 + index as u32;
            for (column, name) in [
                (6, range.to_string()),
                (7, format!("INDIRECT(\"{range}\")")),
            ] {
                cells.push((at(row, column), formula(&source.replace("$", &name))));
                arrays.push(ArrayFormula::new(
                    GridArea::cell(at(row, column)),
                    ArrayKind::Legacy,
                ));
            }
            pairs.push((at(row, 6), at(row, 7)));
        }
        // Array formulas of one cell and of a few, whose result is more than they show.
        let fills = [
            (GridArea::cell(at(1, 9)), "INDEX(A:A,0)"),
            (GridArea::new(at(2, 9), at(4, 10)).unwrap(), "A1:C60"),
            (GridArea::new(at(5, 9), at(8, 10)).unwrap(), "INDEX(B:B,0)"),
            (
                GridArea::new(at(9, 9), at(9, 11)).unwrap(),
                "INDIRECT(\"A2:C2\")",
            ),
            (GridArea::new(at(10, 9), at(12, 13)).unwrap(), "A3:C4"),
        ];
        for (area, source) in fills {
            cells.push((area.first(), formula(source)));
            arrays.push(ArrayFormula::new(area, ArrayKind::Legacy));
        }
        // Spills one above another, each stopped by the next, with blanks read between and beside.
        for (row, column) in (1..=5).flat_map(|n| [(n * 6, 15), (n * 7, 16)]) {
            let length = if column == 15 { "D1+1" } else { "1,D2" };
            cells.push((
                at(row, column),
                formula(&format!("_xlfn.SEQUENCE({length})")),
            ));
            arrays.push(ArrayFormula::new(
                GridArea::cell(at(row, column)),
                ArrayKind::Dynamic { collapsed: false },
            ));
        }
        for row in 1..=40u32 {
            let read = [
                format!("COUNT(O{row}:R{})", row + 3),
                format!("ISBLANK(Q{row})"),
                format!("O{row}&\"\""),
            ];
            cells.push((at(row, 20), formula(&read[row as usize % 3])));
        }
        cells.sort_by_key(|(at, _)| (at.row(), at.column()));
        let entry = SheetEntry::new(
            sheet,
            SheetKey::new(1),
            SheetName::new(ExcelText::from_interop_assignment("S")).unwrap(),
            SheetVisibility::Visible,
        );
        let definitions = Definitions::new(arrays, vec![], vec![], []);
        let mut root: Arc<ModelRoot> = ModelRoot::with_definitions(
            AuthoredRevision::new(0),
            vec![entry],
            cells,
            SkinLayout::default(),
            definitions,
        )
        .unwrap();
        let mut state = EngineState::new(&root);
        for round in 0..6 {
            calculate(&mut state, &root);
            let mut fresh = EngineState::new(&root);
            calculate(&mut fresh, &root);
            for (row, column) in (1..=62).flat_map(|row| (1..=26).map(move |column| (row, column)))
            {
                let (kept, new) = (
                    shown(&state, &root, at(row, column)),
                    shown(&fresh, &root, at(row, column)),
                );
                assert_eq!(
                    kept, new,
                    "seed {seed}, round {round}, row {row}, column {column}"
                );
            }
            for &(named, found) in &pairs {
                let (named, found) = (shown(&state, &root, named), shown(&state, &root, found));
                assert_eq!(
                    named,
                    found,
                    "seed {seed}, round {round}, row {}",
                    named.is_some()
                );
            }
            // Each shows the first cells of its result; past a result of two rows or three columns, #N/A.
            let cell = |row, column| match shown(&state, &root, at(row, column)) {
                None => Some(CalcValue::number(0.0)),
                Some(value) if value.is_empty() => Some(CalcValue::number(0.0)),
                value => value,
            };
            let is = |row, column, value: Option<CalcValue>| {
                assert_eq!(
                    shown(&state, &root, at(row, column)),
                    value,
                    "seed {seed}, round {round}, R{row}C{column}"
                );
            };
            is(1, 9, cell(1, 1));
            for (row, column) in (0..3).flat_map(|row| (0..2).map(move |column| (row, column))) {
                is(2 + row, 9 + column, cell(1 + row, 1 + column));
            }
            for (row, column) in (0..4).flat_map(|row| (0..2).map(move |column| (row, column))) {
                is(5 + row, 9 + column, cell(1 + row, 2));
            }
            for column in 0..3 {
                is(9, 9 + column, cell(2, 1 + column));
            }
            for (row, column) in (0..3).flat_map(|row| (0..5).map(move |column| (row, column))) {
                let past = Some(CalcValue::error(WorksheetErrorCode::NA));
                is(
                    10 + row,
                    9 + column,
                    if row < 2 && column < 3 {
                        cell(3 + row, 1 + column)
                    } else {
                        past
                    },
                );
            }
            let operations = (0..1 + draw.below(3))
                .map(|_| {
                    if draw.below(3) == 0 {
                        let value = 1.0 + draw.below(5) as f64;
                        return WorkbookOp::SetCell {
                            at: at(1 + draw.below(2) as u32, 4),
                            input: number(value),
                        };
                    }
                    let place = at(1 + draw.below(8) as u32, 1 + draw.below(3) as u32);
                    match held(draw) {
                        Some(input) => WorkbookOp::SetCell { at: place, input },
                        None => WorkbookOp::Clear {
                            area: GridArea::cell(place),
                        },
                    }
                })
                .collect();
            let change = OpBatch {
                base: root.revision(),
                operations,
            };
            let next = root.apply(&change).unwrap();
            commit_edit(prepare_edit(&mut state, &root, &change).unwrap());
            root = next;
        }
    }
}

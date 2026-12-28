//! A formula that calculates only with single cells holding ordinary numbers has a direct route
//! (calc-fml's `numbers.rs`). It gives what the evaluator gives, whatever the cells hold: each formula here
//! is beside the same one that finds its cells with INDIRECT, which the evaluator calculates. A build
//! with checks also evaluates each formula of the direct route both ways and compares its reads.

use calc_doc_model::value::{CellKey, ExcelText, IdAllocator, NumericMode, SheetId, WorksheetErrorCode};
use calc_doc_model::{
    AuthoredRevision, CellInput, CellText, FiniteNumber, FormulaText, ModelRoot, SheetEntry, SheetKey, SheetName, SheetVisibility,
};
use calc_engine::{EngineState, RecalcProgress, Unobserved, WorkBudget, begin_recalc, finish, step};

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

/// What a cell of A1:C400 holds: mostly an ordinary number, near another one at times, and else anything.
fn held(draw: &mut Draw, row: usize) -> Option<CellInput> {
    let ordinary = (draw.below(200_001) as f64 - 100_000.0) / [1.0, 7.0, 100.0, 1e6][draw.below(4)];
    Some(match draw.below(24) {
        0 => return None,
        1 => CellInput::Error(WorksheetErrorCode::NA),
        2 => CellInput::Text(CellText::new(ExcelText::from_interop_assignment(["", "7", "x"][draw.below(3)])).unwrap()),
        3 => CellInput::Logical(draw.below(2) == 0),
        4 => number([0.0, 1e308, -1e308, 2.3e-308, 5e-324, 1e-200, 9_007_199_254_740_993.0][draw.below(7)]),
        5..=7 => number([0.5, 1.0, 2.0, 100.0, 2.5, 0.1][draw.below(6)]),
        8 if row > 1 => formula(&format!("A{}*(1+1E-15*{})", row - 1, draw.below(30))),
        9 if row > 1 => formula(&format!("B{}", row - 1)),
        10 => formula(&format!("{ordinary}/3")),
        _ => number(ordinary),
    })
}

/// Formulas over the cells `@`, `#` and `$` of their row.
const FORMULAS: [&str; 26] = [
    "@+#", "@-#", "@*#", "@/#", "-@", "@%", "@+#*$", "(@-#)-$", "@-#-$+@", "MAX(0,@-#)", "MIN(@,#,$)", "@", "@>#",
    "@=#", "IF(@>#,@-#,0)", "IF(@,#,$)", "IF(@>=#,IF(#<>$,1,@),$)*2", "ROUND(@*1.15,2)", "ROUND(@,#)", "ROUNDDOWN(@/7,1)",
    "INT(@)+ROUNDUP(#,0)", "EXP(@/1000)*#", "LN(@)+SQRT(#)", "@^2+#^-1", "_xlfn.NORM.S.DIST(@/100,TRUE)", "MOD(@,#)+ABS($)",
];

fn calculate(state: &mut EngineState, root: &ModelRoot) {
    let mut work = begin_recalc(state, root, NumericMode::Fast).unwrap();
    loop {
        match step(state, root, &mut work, WorkBudget::UNLIMITED, &mut Unobserved) {
            RecalcProgress::Complete => return drop(finish(state, root, work).unwrap()),
            RecalcProgress::Failed => panic!("the calculation failed"),
            _ => {}
        }
    }
}

#[test]
fn the_direct_route_gives_what_the_evaluator_gives() {
    let mut numbers = 0;
    for seed in 1..=6u64 {
        let draw = &mut Draw(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = ids.issue().unwrap();
        let at = |row, column| CellKey::new(sheet, row, column).unwrap();
        let mut cells = Vec::new();
        for row in 1..=400u32 {
            for column in 1..=3 {
                cells.extend(held(draw, row as usize).map(|input| (at(row, column), input)));
            }
            for (index, source) in FORMULAS.iter().enumerate() {
                for (beside, named) in [(0, true), (1, false)] {
                    let cell = |letter: char| if named { format!("{letter}{row}") } else { format!("INDIRECT(\"{letter}{row}\")") };
                    let text = source.replace('@', &cell('A')).replace('#', &cell('B')).replace('$', &cell('C'));
                    cells.push((at(row, 5 + 2 * index as u32 + beside), formula(&text)));
                }
            }
        }
        let entry = SheetEntry::new(
            sheet,
            SheetKey::new(1),
            SheetName::new(ExcelText::from_interop_assignment("S")).unwrap(),
            SheetVisibility::Visible,
        );
        let root = ModelRoot::with_cells(AuthoredRevision::new(0), vec![entry], cells).unwrap();
        let mut state = EngineState::new(&root);
        calculate(&mut state, &root);
        for (row, (index, source)) in (1..=400).flat_map(|row| FORMULAS.iter().enumerate().map(move |source| (row, source))) {
            let [direct, found] = [0, 1].map(|beside| {
                let result = state.result(at(row, 5 + 2 * index as u32 + beside)).expect("a calculated cell");
                result.calculated().unwrap_or_else(|| panic!("{source} in row {row}: {result:?}")).0.clone()
            });
            assert_eq!(direct, found, "seed {seed}: {source} in row {row}");
            assert_eq!(direct.as_number().map(f64::to_bits), found.as_number().map(f64::to_bits), "seed {seed}: {source} in row {row}");
            numbers += usize::from(direct.as_number().is_some());
        }
    }
    assert!(numbers > 40_000, "only {numbers} numbers");
}

//! Random small workbooks for the engine's property tests: three sheets of formulas that read one
//! another through cells, ranges, whole rows and columns, 3-D references, references made from text
//! and unknown functions, with constants, blanks, dynamic arrays that spill, and circles.

use crate::{
    EngineState, RecalcFailure, RecalcProgress, Unobserved, WorkBudget, begin_recalc, commit_edit,
    finish, prepare_edit, step,
};
use calc_doc_model::{
    ArrayFormula, ArrayKind, AuthoredRevision, Axis, AxisChange, AxisEdit, CellInput, FiniteNumber,
    FormulaText, IterationSettings, ModelRoot, OpBatch, SheetEntry, SheetKey, SheetName,
    SheetVisibility, WorkbookOp,
};
use calc_value::{CellKey, ExcelText, GridArea, IdAllocator, NumericMode, SheetId};
use std::sync::Arc;

/// The rows and columns of each sheet the workbooks use.
pub(crate) const ROWS: u32 = 12;
pub(crate) const COLUMNS: u32 = 5;
const NAMES: [&str; 3] = ["Zeta", "alpha", "Mid"];

/// A xorshift generator: the same seed gives the same workbook and the same edits.
pub(crate) struct Draw(u64);

impl Draw {
    pub(crate) fn new(seed: u64) -> Self {
        Draw(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    /// A number from 0 to `below` - 1.
    pub(crate) fn below(&mut self, below: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 32) % u64::from(below)) as u32
    }

    pub(crate) fn chance(&mut self, percent: u32) -> bool {
        self.below(100) < percent
    }

    /// Two positions from 1 to `size`, the smaller first.
    fn span(&mut self, size: u32) -> (u32, u32) {
        let (one, other) = (1 + self.below(size), 1 + self.below(size));
        (one.min(other), one.max(other))
    }

    /// A random area of `sheet`.
    pub(crate) fn area(&mut self, sheet: SheetId) -> GridArea {
        let ((top, bottom), (left, right)) = (self.span(ROWS + 2), self.span(COLUMNS + 1));
        GridArea::new(cell(sheet, top, left), cell(sheet, bottom, right)).unwrap()
    }
}

pub(crate) fn cell(sheet: SheetId, row: u32, column: u32) -> CellKey {
    CellKey::new(sheet, row, column).unwrap()
}

fn letter(column: u32) -> char {
    char::from(b'A' + u8::try_from(column - 1).unwrap())
}

/// A workbook under random edits, with the engine's state of it.
pub(crate) struct RandomWorkbook {
    pub(crate) draw: Draw,
    pub(crate) root: Arc<ModelRoot>,
    pub(crate) state: EngineState,
    pub(crate) sheets: Vec<SheetId>,
    /// Whether formulas may read cells after their own, which makes circles.
    circles: bool,
    /// Whether the workbook iterates its circles.
    iterating: bool,
}

impl RandomWorkbook {
    /// The workbook of `seed`, not yet calculated. Without `circles` a formula names only cells
    /// before it, by row and then by column, of its own sheet, and cells of earlier sheets.
    pub(crate) fn new(seed: u64, circles: bool, iterating: bool) -> Self {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let sheets: Vec<SheetId> = NAMES.iter().map(|_| ids.issue().unwrap()).collect();
        let entries = sheets
            .iter()
            .zip(NAMES)
            .zip(1u32..)
            .map(|((id, name), key)| {
                let name = SheetName::new(ExcelText::from_interop_assignment(name)).unwrap();
                SheetEntry::new(*id, SheetKey::new(key), name, SheetVisibility::Visible)
            });
        let root = ModelRoot::new(AuthoredRevision::new(0), entries.collect()).unwrap();
        let state = EngineState::new(&root);
        let mut workbook = RandomWorkbook {
            draw: Draw::new(seed),
            root,
            state,
            sheets,
            circles,
            iterating,
        };
        let mut operations = vec![WorkbookOp::SetIteration(IterationSettings::new(
            iterating, 4, 0.001,
        ))];
        for sheet in 0..NAMES.len() {
            for row in 1..=ROWS {
                for column in 1..=COLUMNS {
                    operations.extend(workbook.input(sheet, row, column));
                }
            }
        }
        workbook.apply(operations);
        workbook
    }

    /// A reference a formula at `row` and `column` of `sheet` may hold.
    fn reference(&mut self, sheet: usize, row: u32, column: u32) -> String {
        let draw = &mut self.draw;
        let circles = self.circles && draw.chance(12);
        let other = if circles {
            draw.below(3) as usize
        } else {
            draw.below(sheet as u32 + 1) as usize
        };
        // The rows the reference may name: all of another sheet's, or those above the formula.
        let rows = if other != sheet || circles {
            ROWS
        } else {
            row - 1
        };
        let prefix = if other == sheet {
            String::new()
        } else {
            format!("{}!", NAMES[other])
        };
        if rows == 0 {
            // The first row: the cells before the formula in it, or a number.
            return match column {
                1 => "1".to_owned(),
                _ => format!("{}1", letter(1 + draw.below(column - 1))),
            };
        }
        let one = |draw: &mut Draw| {
            format!(
                "{}{}",
                letter(1 + draw.below(COLUMNS)),
                1 + draw.below(rows)
            )
        };
        match draw.below(12) {
            0..=3 => format!("{prefix}{}", one(draw)),
            4..=7 => {
                let ((top, bottom), (left, right)) = (draw.span(rows), draw.span(COLUMNS));
                format!(
                    "SUM({prefix}{}{top}:{}{bottom})",
                    letter(left),
                    letter(right)
                )
            }
            8 if other != sheet || circles => {
                let (left, right) = draw.span(COLUMNS);
                format!("SUM({prefix}{}:{})", letter(left), letter(right))
            }
            8 => {
                let (top, bottom) = draw.span(rows);
                format!("SUM({top}:{bottom})")
            }
            9 => {
                let (top, bottom) = draw.span(rows);
                format!("SUM(INDIRECT(\"{prefix}B{top}:C{bottom}\"))")
            }
            10 => format!("NoSuchFunction({prefix}{})", one(draw)),
            _ if sheet == 2 || circles => {
                let (top, bottom) = draw.span(if circles { ROWS } else { row.max(2) - 1 });
                format!("SUM(Zeta:Mid!A{top}:B{bottom})")
            }
            _ => format!("IF({prefix}{}>3,{prefix}{},2)", one(draw), one(draw)),
        }
    }

    /// What the cell at `row` and `column` of `sheet` is to hold, as one operation.
    fn input(&mut self, sheet: usize, row: u32, column: u32) -> Option<WorkbookOp> {
        let at = cell(self.sheets[sheet], row, column);
        let formula = |text: String| {
            CellInput::Formula(FormulaText::new(ExcelText::from_interop_assignment(&text)).unwrap())
        };
        Some(match self.draw.below(20) {
            0..=2 => WorkbookOp::Clear {
                area: GridArea::cell(at),
            },
            3..=6 => WorkbookOp::SetCell {
                at,
                input: CellInput::Number(FiniteNumber::new(f64::from(self.draw.below(9))).unwrap()),
            },
            7 => {
                let held = self.reference(sheet, row, column);
                let (down, across) = (1 + self.draw.below(3), 1 + self.draw.below(2));
                // Now and then one that gives a single value, of either kind.
                let (kind, text) = match (down, across) {
                    (2, 1) => (ArrayKind::Legacy, format!("SUM({held}*{{1,2}})")),
                    (3, 2) => (
                        ArrayKind::Dynamic { collapsed: false },
                        format!("SUM({held}*{{1,2}})"),
                    ),
                    _ => (
                        ArrayKind::Dynamic { collapsed: false },
                        format!("_xlfn.SEQUENCE({down},{across})+{held}"),
                    ),
                };
                WorkbookOp::SetArray {
                    array: ArrayFormula::new(GridArea::cell(at), kind),
                    input: formula(text),
                }
            }
            8..=12 => {
                let held = self.reference(sheet, row, column);
                WorkbookOp::SetCell {
                    at,
                    input: formula(held),
                }
            }
            _ => {
                let (one, other) = (
                    self.reference(sheet, row, column),
                    self.reference(sheet, row, column),
                );
                WorkbookOp::SetCell {
                    at,
                    input: formula(format!("{one}+{other}*0.5")),
                }
            }
        })
    }

    fn apply(&mut self, operations: Vec<WorkbookOp>) {
        let change = OpBatch {
            base: self.root.revision(),
            operations,
        };
        let prepared = prepare_edit(&mut self.state, &self.root, &change).unwrap();
        let next = self
            .root
            .apply_structural(&change, &crate::ReferenceRewriter, &mut || {
                unreachable!("no edit adds a sheet")
            })
            .unwrap();
        commit_edit(prepared);
        self.root = next;
    }

    /// Enters `text` in the cell at `row` and `column` of the first sheet: a formula when it begins with `=`,
    /// an array formula of one cell in braces.
    pub(crate) fn enter(&mut self, row: u32, column: u32, text: &str) {
        let at = cell(self.sheets[0], row, column);
        let array = text.starts_with('{');
        let input = match text.trim_matches(['{', '}']).strip_prefix('=') {
            Some(formula) => CellInput::Formula(
                FormulaText::new(ExcelText::from_interop_assignment(formula)).unwrap(),
            ),
            None => CellInput::Number(FiniteNumber::new(text.parse().unwrap()).unwrap()),
        };
        self.apply(vec![if array {
            WorkbookOp::SetArray {
                array: ArrayFormula::new(GridArea::cell(at), ArrayKind::Legacy),
                input,
            }
        } else {
            WorkbookOp::SetCell { at, input }
        }]);
    }

    /// Empties sheet `sheet`.
    pub(crate) fn clear(&mut self, sheet: usize) {
        let id = self.sheets[sheet];
        let area = GridArea::new(cell(id, 1, 1), cell(id, ROWS, COLUMNS)).unwrap();
        self.apply(vec![WorkbookOp::Clear { area }]);
    }

    /// One random edit: some cells, or rows or columns inserted or deleted.
    pub(crate) fn edit(&mut self) {
        let sheet = self.draw.below(3) as usize;
        if self.draw.chance(25) {
            let rows = self.draw.chance(70);
            let (axis, size) = if rows {
                (Axis::Rows, ROWS)
            } else {
                (Axis::Columns, COLUMNS)
            };
            let change = if self.draw.chance(50) {
                AxisChange::Insert
            } else {
                AxisChange::Delete
            };
            let (first, count) = (1 + self.draw.below(size), 1 + self.draw.below(2));
            let edit = AxisEdit::new(self.sheets[sheet], axis, change, first, count).unwrap();
            self.apply(vec![WorkbookOp::EditAxis(edit)]);
        } else {
            for _ in 0..=self.draw.below(3) {
                let (row, column) = (1 + self.draw.below(ROWS), 1 + self.draw.below(COLUMNS));
                if let Some(operation) = self.input(sheet, row, column) {
                    self.apply(vec![operation]);
                }
            }
        }
    }

    /// Calculates what is out of date, in steps of `budget`, showing `each` the work after each
    /// step.
    pub(crate) fn calculate(
        &mut self,
        budget: WorkBudget,
        each: &mut dyn FnMut(&EngineState, &ModelRoot, &crate::RecalcWork),
    ) {
        let mut work = begin_recalc(&mut self.state, &self.root, NumericMode::Fast).unwrap();
        for _ in 0..1_000_000 {
            let progress = step(&self.state, &self.root, &mut work, budget, &mut Unobserved);
            each(&self.state, &self.root, &work);
            match progress {
                RecalcProgress::Complete => {
                    finish(&mut self.state, &self.root, work).unwrap();
                    return;
                }
                RecalcProgress::Failed => {
                    let failure = finish(&mut self.state, &self.root, work).unwrap_err();
                    panic!("the calculation failed: {failure}");
                }
                _ => {}
            }
        }
        panic!("the calculation did not complete");
    }
}

//! The evaluation of a formula that only calculates with single cells and numbers, where each of those
//! cells holds an ordinary number: `=B2*C2`, `=A1-B1*1.15`, `=MAX(0,D4+C5-B5)`,
//! `=IF(D3>500,D3-500,0)`. Most formulas of a large
//! sheet are such. They need no services, no operand stack of values and no call's preparation, only
//! the operations themselves, which are the ones every other evaluation uses
//! ([`calc_func::FunctionCallTarget::of_ordinary_numbers`]). Anything else met on the way, a text, a
//! blank, an error or a result out of the ordinary, gives no answer here, and the formula is evaluated
//! as any other.

use super::{CompiledPlan, FormulaInstance, Instruction, Literal};
use calc_catalogue::aggregate::{MAX, MIN};
use calc_catalogue::logical::IF;
use calc_func::value::{CalcValue, CellKey, NumericMode};

/// The most operands such a formula holds at once.
const OPERANDS: usize = 8;

/// The operands held, the last on top: each a number, or the cell to read it from when an operation
/// takes it, as the evaluation reads its references.
struct Operands {
    held: [f64; OPERANDS],
    cells: [Option<CellKey>; OPERANDS],
    count: usize,
}

impl Operands {
    fn push(&mut self, number: f64, cell: Option<CellKey>) {
        self.held[self.count] = number;
        self.cells[self.count] = cell;
        self.count += 1;
    }

    /// Replaces the last `count` operands by `number`.
    fn replace(&mut self, count: usize, number: f64) {
        self.count -= count;
        self.push(number, None);
    }

    /// The last `count` operands, those in cells read by `number`.
    fn last(&mut self, count: usize, number: &mut impl FnMut(CellKey) -> Option<f64>) -> Option<&[f64]> {
        let last = self.count - count..self.count;
        for (held, cell) in self.held[last.clone()].iter_mut().zip(&mut self.cells[last.clone()]) {
            if let Some(cell) = cell.take() {
                *held = number(cell)?;
            }
        }
        Some(&self.held[last])
    }
}

impl CompiledPlan {
    /// What [`CompiledPlan::over_numbers`] holds. A formula that is one number written is not among
    /// them: its value is held as written. Nor is one that looked up a name, which its result has to tell:
    /// `=MAX(Region)`, where Region is `=North:South!$B$2`, reads single cells through one.
    pub(super) fn is_over_numbers(&self) -> bool {
        self.name_bindings.is_empty() && self.blocks.first().is_some_and(|block| {
            !matches!(block[..], [Instruction::Literal(_)]) && self.block_over_numbers(0, 0, true)
        })
    }

    /// Whether `block`, begun with `held` operands held, needs only numbers and gives one; or, where
    /// `truth` is taken as well, a comparison's answer as its last step.
    fn block_over_numbers(&self, block: usize, mut held: usize, truth: bool) -> bool {
        let block = &self.blocks[block];
        let mut at = 0;
        while let Some(instruction) = block.get(at) {
            at += 1;
            match instruction {
                Instruction::Reference(_) | Instruction::Literal(Literal::Number(_)) => held += 1,
                Instruction::Literal(Literal::Logical(_))
                    if matches!(block.get(at), Some(Instruction::Call { target, argc: 2, .. })
                        if target.0.ends_with_a_logical()) =>
                {
                    held += 1;
                }
                Instruction::Call { target, argc, retain, .. } if target.0.takes_ordinary_numbers(*argc) => {
                    held += 1;
                    if !retain {
                        held -= argc;
                    }
                }
                Instruction::Call { target, argc: 2, retain: false, .. }
                    if target.0.is_comparison() && truth && at == block.len() =>
                {
                    held -= 1;
                }
                Instruction::LazyCall { target, first_block, argc: 3, .. }
                    if target.0.id() == IF
                        && self.block_over_numbers(*first_block, held, true)
                        && self.block_over_numbers(first_block + 1, held, false)
                        && self.block_over_numbers(first_block + 2, held, false) =>
                {
                    held += 1;
                }
                Instruction::NearZeroGuard { skip } => {
                    held -= 2;
                    at += skip;
                }
                _ => return false,
            }
            if held > OPERANDS {
                return false;
            }
        }
        true
    }

    /// Whether [`FormulaInstance::over_ordinary_numbers`] can answer.
    pub fn over_numbers(&self) -> bool {
        self.over_numbers
    }
}

impl FormulaInstance {
    /// The value [`super::evaluate`] gives when every cell the formula reads holds an ordinary number:
    /// `number` gives it, asked in the order the evaluation reads the cells, or `None` for a cell that
    /// holds anything else. `None` when the formula has to be evaluated, whatever `number` was asked.
    pub fn over_ordinary_numbers(
        &self,
        mode: &NumericMode,
        mut number: impl FnMut(CellKey) -> Option<f64>,
    ) -> Option<CalcValue> {
        if !self.plan.over_numbers {
            return None;
        }
        let mut operands = Operands { held: [0.0; OPERANDS], cells: [None; OPERANDS], count: 0 };
        self.block_of_numbers(0, mode, &mut operands, &mut number)?;
        let answer = operands.last(1, &mut number)?[0];
        let compared = matches!(self.plan.blocks[0].last(), Some(Instruction::Call { target, .. }) if target.0.is_comparison());
        Some(if compared { CalcValue::logical(answer != 0.0) } else { CalcValue::number(answer) })
    }

    /// Shows `visit` single cells that every evaluation of the formula in one cell reads, whatever they hold: those
    /// that operators, MAX, MIN (the first) and the functions of one or two numbers take outside an argument that may be
    /// left out. It may read others, and where `visit` is shown none that says nothing.
    pub fn surely_reads(&self, visit: &mut impl FnMut(CellKey)) {
        let mut operands = Vec::new();
        if self.sure_block(0, &mut operands, visit)
            && let Some(Some(cell)) = operands.pop()
        {
            visit(cell);
        }
    }

    /// Goes through `block` with the cells its operands stand for; `false` where it holds more than is known here.
    fn sure_block(&self, block: usize, operands: &mut Vec<Option<CellKey>>, visit: &mut impl FnMut(CellKey)) -> bool {
        let block = &self.plan.blocks[block];
        let mut at = 0;
        while let Some(instruction) = block.get(at) {
            at += 1;
            match instruction {
                Instruction::Reference(reference) => {
                    operands.push(self.areas[*reference].ok().filter(|area| area.first() == area.last()).map(|area| area.first()));
                }
                Instruction::Literal(_) => operands.push(None),
                Instruction::Call { target, argc, retain, .. }
                    if target.0.takes_ordinary_numbers(*argc) || *argc == 2 && target.0.is_comparison() =>
                {
                    let first = operands.len() - argc;
                    // MAX and MIN stop at an error.
                    let read = if [MAX, MIN].contains(&target.0.id()) { 1 } else { *argc };
                    operands[first..first + read].iter_mut().filter_map(Option::take).for_each(&mut *visit);
                    if !retain {
                        operands.truncate(first);
                    }
                    operands.push(None);
                }
                // IF reads its condition, and then one of the others.
                Instruction::LazyCall { target, first_block, .. } if target.0.id() == IF => {
                    if !self.sure_block(*first_block, operands, visit) {
                        return false;
                    }
                    if let Some(cell) = operands.last_mut().and_then(Option::take) {
                        visit(cell);
                    }
                }
                Instruction::NearZeroGuard { skip } => {
                    operands.truncate(operands.len() - 2);
                    at += skip;
                }
                _ => return false,
            }
        }
        true
    }

    /// Runs `block`, which leaves one operand more: a number, or 1 or 0 for a comparison's answer.
    fn block_of_numbers(
        &self,
        block: usize,
        mode: &NumericMode,
        operands: &mut Operands,
        number: &mut impl FnMut(CellKey) -> Option<f64>,
    ) -> Option<()> {
        let block = &self.plan.blocks[block];
        let mut at = 0;
        while let Some(instruction) = block.get(at) {
            at += 1;
            match instruction {
                Instruction::Reference(reference) => {
                    let area = self.areas[*reference].ok().filter(|area| area.first() == area.last())?;
                    operands.push(0.0, Some(area.first()));
                }
                Instruction::Literal(Literal::Number(bits)) => operands.push(f64::from_bits(*bits), None),
                Instruction::Literal(Literal::Logical(truth)) => operands.push(f64::from(u8::from(*truth)), None),
                Instruction::Call { target, argc, retain, .. } => {
                    let given = operands.last(*argc, number)?;
                    let answer = match (target.0.of_ordinary_numbers(given, mode), given) {
                        (Some(answer), _) => answer,
                        (None, &[a, b]) if target.0.is_comparison() => {
                            f64::from(u8::from(target.0.compares_ordinary_numbers(a, b, mode)?))
                        }
                        (None, given) => target.0.kernel_of_ordinary_numbers(given, mode)?,
                    };
                    operands.replace(if *retain { 0 } else { *argc }, answer);
                }
                // IF: its condition, then the branch it takes, whose cell is read where its value is used.
                Instruction::LazyCall { first_block, .. } => {
                    self.block_of_numbers(*first_block, mode, operands, number)?;
                    // The smallest numbers below the normal range count as 0 there.
                    let condition = Some(operands.last(1, number)?[0]).filter(|condition| !condition.is_subnormal())?;
                    let taken = if condition != 0.0 { 1 } else { 2 };
                    operands.count -= 1;
                    self.block_of_numbers(first_block + taken, mode, operands, number)?;
                }
                // The check of the formula's final sum: its two terms and the sum are held.
                Instruction::NearZeroGuard { skip } => {
                    let &[left, _, sum] = operands.last(3, number)? else { return None };
                    operands.replace(3, calc_func::adjust_final_sum(left, sum));
                    at += skip;
                }
                _ => return None,
            }
        }
        Some(())
    }
}

//! The evaluation of a formula whose functions work on single plain values: `=TRIM(LEFT(A1,3))`,
//! `=$H$1&"/"&UPPER(C1)`, `=IF(ISNUMBER(SEARCH("x",D1)),VALUE(RIGHT(E1,3)),0)`, `=YEAR(A1)`,
//! `=IFERROR(A1/B1,"")`. It is for texts, logicals, dates and errors what [`super::numbers`] is for
//! numbers: the operands are values, and each call is the one every other evaluation makes
//! ([`calc_func::invoke`]), without what only references, arrays, waits and services need. A blank
//! cell, and whatever else is not plain, gives no answer here, and the formula is evaluated as any other.

use super::run::Evaluated;
use super::{CompiledPlan, EvalScratch, FormulaInstance, Instruction, Literal};
use calc_catalogue::ParameterClass;
use calc_catalogue::error_fallback::{IFERROR, IFNA};
use calc_catalogue::logical::IF;
use calc_func::value::{CalcValue, CellKey, CoreRef, NumericMode, WorksheetErrorCode};
use crate::CalcEnvironment;
use calc_func::{EvalServices, FloatStatus, FunctionCallScratch, invoke};

impl CompiledPlan {
    /// What [`CompiledPlan::over_plain`] holds. A formula that is one literal is not among them, nor
    /// one that looked up a name or a registered function, which its result has to tell.
    pub(super) fn is_over_plain(&self) -> bool {
        self.name_bindings.is_empty()
            && self.callable_bindings.is_empty()
            && self.blocks.first().is_some_and(|block| {
                !matches!(block[..], [Instruction::Literal(_)]) && self.block_over_plain(0).is_some()
            })
    }

    /// Whether what `block` leaves may be a cell not read yet; `None` when it needs more than plain values.
    fn block_over_plain(&self, index: usize) -> Option<bool> {
        // Of each operand held, whether it may be a cell not read yet.
        let mut held = Vec::new();
        for instruction in &self.blocks[index] {
            match instruction {
                Instruction::Reference(_) => held.push(true),
                Instruction::Literal(Literal::Number(_) | Literal::Text(_) | Literal::Logical(_) | Literal::Error(_)) => {
                    held.push(false);
                }
                Instruction::Call { target, argc, retain: false, .. } if target.0.takes_plain_values(*argc) => {
                    let first = held.len().checked_sub(*argc)?;
                    // A cell for a parameter that may take the reference itself is not its value.
                    let read = held[first..].iter().enumerate().all(|(index, cell)| {
                        !cell || target.0.parameter_class(index) == Some(ParameterClass::Value)
                    });
                    if !read {
                        return None;
                    }
                    held.truncate(first);
                    held.push(false);
                }
                Instruction::LazyCall { target, first_block, argc, .. } => {
                    let first = self.block_over_plain(*first_block)?;
                    held.push(match (target.0.id(), argc) {
                        (IF, 3) => self.block_over_plain(first_block + 1)? | self.block_over_plain(first_block + 2)?,
                        (IFERROR | IFNA, 2) if !first => self.block_over_plain(first_block + 1)?,
                        _ => return None,
                    });
                }
                _ => return None,
            }
        }
        match held[..] {
            [cell] => Some(cell),
            _ => None,
        }
    }

    /// Whether [`FormulaInstance::over_plain_values`] can answer.
    pub fn over_plain(&self) -> bool {
        self.over_plain
    }
}

/// The operands held, the last on top.
struct Operands<'a, V> {
    values: &'a mut Vec<CalcValue>,
    calls: FunctionCallScratch,
    value: V,
    mode: &'a NumericMode,
    environment: Option<&'a CalcEnvironment>,
    status: FloatStatus,
}

impl<V: FnMut(CellKey) -> Option<CalcValue>> Operands<'_, V> {
    /// Reads the operand at `index` where it is a cell, as an operation does that takes it.
    fn read(&mut self, index: usize) -> Option<()> {
        if let CoreRef::Reference(reference) = self.values[index].core_ref() {
            let [area] = reference.areas() else { return None };
            self.values[index] = (self.value)(area.first())?;
        }
        Some(())
    }
}

impl FormulaInstance {
    /// The value [`super::evaluate`] gives when every cell the formula reads holds a plain value that is
    /// not blank: `value` gives it, asked in the order the evaluation reads the cells, or `None` for any
    /// other cell. `None` when the formula has to be evaluated, whatever `value` was asked. Not for a
    /// sheet with Lotus evaluation.
    pub fn over_plain_values(
        &self,
        mode: &NumericMode,
        environment: Option<&CalcEnvironment>,
        scratch: &mut EvalScratch,
        value: impl FnMut(CellKey) -> Option<CalcValue>,
    ) -> Option<CalcValue> {
        if !self.plan.over_plain {
            return None;
        }
        let calls = scratch.calls.pop().unwrap_or_default();
        scratch.stack.clear();
        let mut operands =
            Operands { values: &mut scratch.stack, calls, value, mode, environment, status: FloatStatus::default() };
        let answer = self
            .block_of_plain(0, &mut operands)
            .and_then(|()| operands.read(0))
            .and_then(|()| operands.values.pop())
            .map(CalcValue::worked_out)
            .filter(CalcValue::is_plain);
        let calls = operands.calls;
        scratch.calls.push(calls);
        scratch.stack.clear();
        answer
    }

    /// Runs `block`, which leaves one operand more.
    fn block_of_plain<V: FnMut(CellKey) -> Option<CalcValue>>(
        &self,
        block: usize,
        operands: &mut Operands<'_, V>,
    ) -> Option<()> {
        for instruction in &self.plan.blocks[block] {
            match instruction {
                Instruction::Reference(reference) => {
                    self.areas[*reference].ok().filter(|area| area.first() == area.last())?;
                    operands.values.push(self.reference(*reference));
                }
                Instruction::Literal(literal) => operands.values.push(literal.value()),
                Instruction::Call { target, argc, .. } => {
                    let first = operands.values.len() - argc;
                    for index in first..operands.values.len() {
                        operands.read(index)?;
                    }
                    let mut services = EvalServices::new(operands.mode).with_float_status(&operands.status);
                    if let Some(environment) = operands.environment {
                        services = services.with_environment(environment);
                    }
                    let given = &operands.values[first..];
                    let answer = invoke(target.0, &mut Evaluated(given), &mut services, &mut operands.calls).ok()?;
                    let answer = answer.worked_out();
                    if !answer.is_plain() || answer.is_empty() || operands.status.is_raised() {
                        return None;
                    }
                    operands.values.truncate(first);
                    operands.values.push(answer);
                }
                Instruction::LazyCall { target, first_block, .. } => {
                    self.block_of_plain(*first_block, operands)?;
                    let top = operands.values.len() - 1;
                    operands.read(top)?;
                    let next = match (target.0.id(), operands.values[top].core_ref()) {
                        (IF, CoreRef::Logical(true)) => 1,
                        (IF, CoreRef::Logical(false)) => 2,
                        // The smallest numbers below the normal range count as 0 there.
                        (IF, CoreRef::Number(number)) if !number.is_subnormal() => if number != 0.0 { 1 } else { 2 },
                        (IF, _) => return None,
                        (IFNA, CoreRef::Error(WorksheetErrorCode::NA)) | (IFERROR, CoreRef::Error(_)) => 1,
                        _ => continue,
                    };
                    operands.values.truncate(top);
                    self.block_of_plain(first_block + next, operands)?;
                }
                _ => return None,
            }
        }
        Some(())
    }
}

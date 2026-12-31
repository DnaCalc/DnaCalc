//! How one formula answers to one of the cells it reads: whether it goes up or down with it.

use crate::HostState;
use calc_value::{CalcValue, CellKey};
use std::cmp::Ordering;

/// How far the cell is moved each way, as a part of its value.
const MOVE: f64 = 1e-4;
/// A difference smaller than this part of the result is rounding.
const ROUNDING: f64 = 1e-12;

impl HostState {
    /// Whether the formula in `reader` gives more or less when the number in `input` goes up a little and every other
    /// cell keeps its value. `Equal` when it stays as it is. `None` where that is no question to ask: `input` or the
    /// result is no number, or the formula can't be evaluated a second time, as one that calls an add-in.
    pub fn response(&self, reader: CellKey, input: CellKey) -> Option<Ordering> {
        let formula = self.inspect_formula(reader).ok()?;
        let now = formula.read_cell(input).ok()?.as_number()?;
        let step = if now == 0.0 { MOVE } else { now.abs() * MOVE };
        let at = |value: f64| formula.value_with(input, CalcValue::number(value)).ok()??.as_number();
        at(now)?;
        let (below, above) = (at(now - step)?, at(now + step)?);
        let change = above - below;
        if change.abs() <= ROUNDING * below.abs().max(above.abs()) { Some(Ordering::Equal) } else { change.partial_cmp(&0.0) }
    }
}

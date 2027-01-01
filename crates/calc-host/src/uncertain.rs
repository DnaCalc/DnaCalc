//! `DNACALC.UNCERTAIN` for every workbook. DNA Calc has it built in, and Excel gets it from the add-in that shares
//! calc-uncertain, so a workbook that calls it shows the same in both. A function of that name from an add-in or from
//! the workbook's own macros comes first.

use calc_fml::{CallableDescriptor, CallableParameter, CallableTable};
use calc_func::UserFunction;
use calc_uncertain::{ARGUMENTS, Call, DESCRIPTION, FUNCTION, Fault, Given};
use calc_value::{CalcArray, CalcValue, CoreRef, WorksheetErrorCode as W};
use std::rc::Rc;

#[derive(Debug)]
struct Uncertain;

/// Adds the function, unless the name is taken.
pub(crate) fn register(functions: &mut CallableTable) {
    if functions.contains(FUNCTION) {
        return;
    }
    let mut own = CallableTable::new();
    let descriptor = CallableDescriptor {
        name: FUNCTION.into(),
        origin: "DNA Calc".into(),
        description: DESCRIPTION.into(),
        parameters: ARGUMENTS.map(|(name, what)| CallableParameter::named(name, what)).into(),
        thread_safe: true,
        ..CallableDescriptor::default()
    };
    own.register_described(None, FUNCTION, Rc::new(Uncertain), descriptor).expect("the only function of a new table");
    functions.add_unclaimed_from(&own);
}

impl UserFunction for Uncertain {
    fn permits_early_execution(&self) -> bool {
        true
    }

    fn uses_only_arguments(&self) -> bool {
        true
    }

    fn max_parallel_calls(&self) -> usize {
        64
    }

    fn call(&self, arguments: &[CalcValue]) -> Result<CalcValue, String> {
        let [name, low, middle, high, run] = arguments else { return Ok(CalcValue::error(W::Value)) };
        Ok(answer(name, [low, middle, high], run).unwrap_or_else(CalcValue::error))
    }
}

/// A list of runs gives a list of values, of the same shape.
fn answer(name: &CalcValue, [low, middle, high]: [&CalcValue; 3], run: &CalcValue) -> Result<CalcValue, W> {
    let fault = |fault| match fault { Fault::Value => W::Value, Fault::Number => W::Num, Fault::Given(code) => code };
    let call = Call::new(given(name), given(low), given(middle), given(high)).map_err(fault)?;
    let at = |run: &CalcValue| call.value(given(run)).map(CalcValue::number).map_err(fault);
    match run.as_array() {
        Some(runs) if runs.cell_count() > 1 => {
            let values = runs.iter_row_major().map(|run| at(run).unwrap_or_else(CalcValue::error)).collect();
            runs.with_cells(values).map(|array: CalcArray| CalcValue::array(array)).ok_or(W::Value)
        }
        _ => at(run),
    }
}

fn given(value: &CalcValue) -> Given<W> {
    let value = match value.as_array() {
        Some(array) if array.cell_count() == 1 => array.get(0, 0),
        Some(_) => None,
        None => Some(value),
    };
    match value.map(CalcValue::core_ref) {
        Some(CoreRef::Number(number)) => Given::Number(number),
        Some(CoreRef::Logical(yes)) => Given::Truth(yes),
        Some(CoreRef::Text(text)) => Given::Text(text.to_string_lossy()),
        Some(CoreRef::Empty | CoreRef::Missing) => Given::Empty,
        Some(CoreRef::Error(code)) => Given::Error(code),
        _ => Given::Other,
    }
}

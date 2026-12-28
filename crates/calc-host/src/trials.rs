//! What cells would show if others held other values: the question of a What-if view.

use crate::HostState;
use calc_engine::{DetachedEvaluationContext, DetachedReadPolicy, FormulaResult, TrialRefusal};
use calc_value::{CalcValue, CellKey};

impl HostState {
    /// For each state the values of `results` with those cells set to those values, and every other cell as it is.
    /// Nothing is written or published. `enough` is asked after each state: `false` ends the work, and the states
    /// after it have no answer.
    pub fn trials(
        &self,
        states: impl IntoIterator<Item = Vec<(CellKey, CalcValue)>>,
        results: &[CellKey],
        mut enough: impl FnMut() -> bool,
    ) -> Result<Vec<Vec<Result<CalcValue, TrialRefusal>>>, String> {
        let context = DetachedEvaluationContext::new(&self.engine, &self.model, DetachedReadPolicy::DisplayedValues)
            .map_err(|_| "The workbook changed. Try again.")?;
        let trials = context.trials(self.precision_as_displayed()).with_functions(&self.functions);
        let mut answers = Vec::new();
        for state in states {
            answers.push(trials.values(state.into_iter().collect(), results));
            if !enough() {
                break;
            }
        }
        Ok(answers)
    }

    /// Whether the formula at `at` gives a number.
    pub fn shows_number(&self, at: CellKey) -> bool {
        let number = |value: &CalcValue| matches!(value.core_ref(), calc_value::CoreRef::Number(_));
        match self.engine.result(at) {
            Some(FormulaResult::Calculated { value, .. }) => number(value),
            Some(FormulaResult::FileCached(cache)) => number(&cache.value().to_value()),
            _ => false,
        }
    }
}

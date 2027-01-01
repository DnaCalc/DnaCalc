//! What cells would show if others held other values, and whether that can be told without calculating the workbook
//! (docs/design/fast-calc/SPEC.md).

use crate::HostState;
use calc_engine::{DetachedEvaluationContext, DetachedReadPolicy, FastCalc, FormulaResult, Obstacle};
use calc_fml::Why;
use calc_value::{CalcValue, CellKey, GridArea, SheetId};

impl HostState {
    /// For each of `trials` the values of `results` with those cells set to those values, and every other cell as it
    /// is. Nothing is written or published. `enough` is asked after each: `false` ends the work, and the trials after
    /// it have no answer.
    pub fn fast_calc(
        &self,
        trials: impl IntoIterator<Item = Vec<(CellKey, CalcValue)>>,
        results: &[CellKey],
        mut enough: impl FnMut() -> bool,
    ) -> Result<Vec<Vec<Result<CalcValue, Obstacle>>>, String> {
        self.with_fast_calc(|fast| {
            let mut answers = Vec::new();
            for trial in trials {
                answers.push(fast.trial(trial.into_iter().collect(), results));
                if !enough() {
                    break;
                }
            }
            answers
        })
    }

    /// Many questions about the workbook as it stands, which is prepared for them once.
    pub fn with_fast_calc<T>(&self, search: impl FnOnce(&FastCalc<'_>) -> T) -> Result<T, String> {
        self.with_fast_calc_of(|fast| search(&fast))
    }

    /// The same, for a search that sets up fast-calc in its own way.
    pub fn with_fast_calc_of<T>(&self, search: impl FnOnce(FastCalc<'_>) -> T) -> Result<T, String> {
        let context = DetachedEvaluationContext::new(&self.engine, &self.model, DetachedReadPolicy::DisplayedValues)
            .map_err(|_| "The workbook changed. Try again.")?;
        Ok(search(context.fast_calc(self.precision_as_displayed()).with_functions(&self.functions)))
    }

    /// What a person reads for an obstacle or a remark. Cells of the sheet `on` go without its name.
    pub fn obstacle_sentence(&self, obstacle: &Obstacle, on: SheetId) -> String {
        let named = |area: GridArea| {
            let cells = crate::print_members::area_text(&area).replace('$', "");
            match self.sheets().iter().find(|sheet| sheet.id() == area.sheet() && sheet.id() != on) {
                Some(sheet) => format!("{}!{cells}", calc_session_types::address::quoted_sheet(&sheet.name().text().to_string_lossy())),
                None => cells,
            }
        };
        let at = named(GridArea::cell(obstacle.at));
        let function = obstacle.function.as_deref();
        let calls = format!("{at} calls {}", function.unwrap_or("a macro or an add-in function"));
        match &obstacle.why {
            Why::Volatile => format!("{calls}, which makes itself volatile"),
            Why::ReadsOtherCells(area) if area.cell_count() == 1 => {
                let read = named(*area);
                format!("{calls}, which reads {read}. {read} isn't one of its arguments")
            }
            Why::ReadsOtherCells(area) => {
                let read = named(*area);
                format!("{calls}, which reads {read}. These cells aren't among its arguments")
            }
            Why::AsksTheWorkbook => format!("{calls}, which uses the workbook in another way than through its arguments"),
            Why::Asynchronous => format!("{at} waits for {}, which answers later", function.unwrap_or("a function")),
            Why::NotCalled => format!("{calls}, which isn't called at the moment"),
            Why::HeldBack(reason) if reason.is_empty() => format!("{calls}, which asks not to be called now"),
            Why::HeldBack(reason) => format!("{calls}, which asks not to be called now: {reason}"),
            Why::LiveData => match function {
                Some(function) => format!("{at} gets live data with {function}"),
                None => format!("{at} gets live data"),
            },
            Why::DataTable => format!("{at} belongs to a data table that the inputs change"),
            Why::Circular => format!("{at} is part of a circular reference"),
            Why::Unavailable(why) => format!("{at} has no value here: {why}"),
            Why::NotCalculated => format!("{at} is not calculated yet"),
            Why::NotAnInput(what) => format!("{at} can't hold {what}"),
            Why::NoSlope(why) => format!("{at} {why}, so it has no slope"),
            Why::UnlikeTheSheet => format!(
                "{at} shows another value than {} gives here for the same cells. The function may answer differently while you \
                 explore, or follow from something that isn't in the workbook",
                function.unwrap_or("its function")
            ),
            Why::UserFunction => format!("{calls}, which is a macro or an add-in function"),
            Why::LinkedWorkbook => format!("{at} reads another workbook, whose values stay as they are"),
            Why::Random => format!("{at} draws random numbers, which stay the same while values are tried"),
            Why::WorkedOutAddress => format!("{at} works out which cells it reads"),
            Why::PrecisionAsDisplayed => "The workbook calculates with the precision that is displayed".to_owned(),
        }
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

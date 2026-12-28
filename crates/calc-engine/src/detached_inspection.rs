//! A look inside a cell's formula: the value each part of it gives. The formula runs once more over
//! the values the sheet shows, with the services its own calculation had, so its parts agree with
//! the result in the cell; nothing is calculated, published or filed in the graph.
//!
//! RAND, RANDBETWEEN and RANDARRAY draw the numbers the cell's calculation drew: the stream is
//! started from the same seed, tick, pass and cell ([`RandomStream`]). A function of a VBA project or
//! an add-in is not called again, since a call can have effects.

use super::{DetachedEvaluationContext, DetachedFormula, DetachedReadPolicy, Services};
use crate::contract::ComputationOrigin;
use crate::random::RandomStream;
use crate::read::SnapshotCatalog;
use crate::recalc::PassWeek;
use crate::result::{FormulaResult, NotModeled};
use crate::state::EngineState;
use calc_doc_model::{CellInput, ModelRoot};
use calc_fml::reference::{FormulaAnchor, ReferenceNotation};
use calc_fml::{FormulaForm, NodeRecorder, RecordedNodes, parse_formula};
use calc_value::{CalcValue, CellKey};

/// Why a part of a formula has no value of its own.
#[derive(Clone, Debug, PartialEq)]
pub enum InspectionRefusal {
    /// It calls a function of a VBA project or an add-in, which is not called again.
    UserFunction,
    /// The engine has no value for it.
    NotModeled(NotModeled),
}

/// One cell's formula, open for inspection over one snapshot of the workbook.
pub struct FormulaInspection<'a> {
    context: DetachedEvaluationContext<'a>,
    functions: calc_fml::CallableBindings,
    at: CellKey,
}

impl<'a> FormulaInspection<'a> {
    /// `functions` are the callables the workbook's formulas are bound against.
    pub fn new(
        state: &'a EngineState,
        inputs: &'a ModelRoot,
        functions: calc_fml::CallableBindings,
        at: CellKey,
    ) -> Result<Self, NotModeled> {
        let context =
            DetachedEvaluationContext::new(state, inputs, DetachedReadPolicy::DisplayedValues)?;
        Ok(Self { context, functions, at })
    }

    /// The cell's result as the sheet holds it, the whole array of a formula that fills several cells.
    pub fn published(&self) -> Option<CalcValue> {
        let state = self.context.state;
        if let Some(spill) = state.spills.get(self.at) {
            return Some(CalcValue::array(spill.values().clone()));
        }
        match state.result(self.at)? {
            FormulaResult::Calculated { value, .. } => Some(value.clone()),
            FormulaResult::FileCached(cache) => Some(cache.value().to_value()),
            FormulaResult::NotModeled { .. } => None,
        }
    }

    /// What the cell `at` shows.
    pub fn read_cell(&self, at: CellKey) -> Result<CalcValue, NotModeled> {
        self.context.read_cell(at)
    }

    /// The cell's value if the cell `input` held `value` and every other cell what it shows. Only this one formula is
    /// evaluated, so what `input` does to it through other formulas is left out. `None` when it reads a cell without
    /// a value.
    pub fn value_with(&self, input: CellKey, value: CalcValue) -> Result<Option<CalcValue>, NotModeled> {
        let context = &self.context;
        crate::data_table::value_with(
            context.state, context.inputs, context.view(), &context.numeric, self.at, [(input, value)].into(),
        )
    }

    /// The value of formula text as it is typed, with its `=`.
    pub fn evaluate(&self, formula: &str) -> Result<CalcValue, InspectionRefusal> {
        self.run(formula, FormulaForm::Dynamic, None, false)
    }

    /// As [`Self::evaluate`], with the reference itself where the formula gives one: `=OFFSET(A1,1,0)`, `=Parts[Qty]`.
    pub fn evaluate_reference(&self, formula: &str) -> Result<CalcValue, InspectionRefusal> {
        self.run(formula, FormulaForm::Dynamic, None, true)
    }

    /// The cell's own formula run once, `formula` being its text as the cell shows it: its value and
    /// each part of it as the evaluator ran it.
    pub fn trace(&self, formula: &str) -> Result<(CalcValue, RecordedNodes), InspectionRefusal> {
        let inputs = self.context.inputs;
        // An ordinary formula takes one value from a range where an array formula takes them all.
        let form = match inputs.cell(self.at) {
            Some(CellInput::Formula(formula))
                if formula.form() == calc_doc_model::FormulaForm::Legacy
                    && inputs.array_containing(self.at).is_none() =>
            {
                FormulaForm::Legacy
            }
            _ => FormulaForm::Dynamic,
        };
        let mut nodes = RecordedNodes::default();
        let value = self.run(formula, form, Some(&mut nodes), false)?;
        Ok((value, nodes))
    }

    fn run(
        &self,
        formula: &str,
        form: FormulaForm,
        trace: Option<&mut RecordedNodes>,
        reference_result: bool,
    ) -> Result<CalcValue, InspectionRefusal> {
        let (state, inputs) = (self.context.state, self.context.inputs);
        let catalog = SnapshotCatalog::new(inputs);
        let plan = calc_fml::compile_traced_with_bindings(
            &parse_formula(formula),
            ReferenceNotation::A1,
            FormulaAnchor::new(self.at),
            &catalog,
            form,
            &self.functions,
        )
        .map_err(|error| InspectionRefusal::NotModeled(NotModeled::Compile(error)))?;
        let formula = DetachedFormula {
            plan,
            reference_result,
            compiled_inputs: inputs.pin(),
            caller_sheet: self.at.sheet(),
            selected_name: None,
            tables: crate::detached::TablesUsed::of(&catalog, inputs, self.at),
        };
        let mut random = self.random();
        // As in a calculation: the week start is known only to the one formula that uses it.
        let mut week = state
            .node_at(self.at)
            .filter(|node| state.bindings.alone_with_week(node))
            .map(|_| PassWeek::default());
        let mut recorder = NodeRecorder::default();
        let whole = trace.is_some();
        let result = formula.evaluate_recording(
            &self.context,
            self.at,
            Services {
                random: Some(&mut random),
                week: week.as_mut().map(|week| week as &mut dyn calc_fml::WeekState),
                observer: whole.then_some(&mut recorder as &mut dyn calc_fml::EvaluationObserver),
                placed: whole,
                lotus: inputs
                    .sheets()
                    .iter()
                    .any(|sheet| sheet.id() == self.at.sheet() && sheet.lotus_evaluation()),
                ..Services::default()
            },
        );
        if let Some(nodes) = trace {
            *nodes = recorder.finish(&formula.plan);
        }
        result.map_err(|refusal| {
            if formula.plan.has_user_calls() {
                InspectionRefusal::UserFunction
            } else {
                InspectionRefusal::NotModeled(refusal)
            }
        })
    }

    /// The numbers the cell's last calculation drew, from the first; for a cell not calculated here,
    /// numbers that stay the same from one inspection to the next.
    fn random(&self) -> RandomStream {
        let state = self.context.state;
        let (mut seed, mut tick) = (state.random_seed, 0);
        if let Some(FormulaResult::Calculated { calculation, .. }) = state.result(self.at) {
            tick = calculation.tick().get();
            if let Some(stamp) = calculation.stamp()
                && let ComputationOrigin::Evaluated { root } = stamp.computed_by()
            {
                seed = crate::random::evaluation_seed(seed, root.pass.ordinal, root.evaluation);
            }
        }
        RandomStream::new(seed, tick, self.at)
    }
}

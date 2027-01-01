//! Fast-calc: what cells would show if others held other values, and whether that can be told without calculating the
//! workbook (docs/design/fast-calc/SPEC.md).

use super::*;
use calc_value::{CoreRef, CoreValue, EXCEL_TEXT_MAX_UTF16_CODE_UNITS};
use std::collections::HashSet;
use std::rc::Rc;

/// Why a cell has no value in fast-calc, or a remark about it ([`Why::prevents`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Obstacle {
    /// The cell whose formula is the reason, not the result that was asked for.
    pub at: CellKey,
    /// The function that is the reason, as the formula writes it.
    pub function: Option<String>,
    pub why: Why,
    /// Which of the results asked for follow from it, by their places.
    pub results: Vec<usize>,
}

/// Whether fast-calc can answer for some inputs and results, and what a trial works out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Survey {
    /// What prevents it, in the order of calculation; empty when nothing is known to. At most [`Survey::MOST`].
    pub obstacles: Vec<Obstacle>,
    /// How many obstacles are left out.
    pub more: usize,
    /// What doesn't prevent it but matters to some searches. At most [`Survey::MOST`].
    pub remarks: Vec<Obstacle>,
    pub work: Work,
}

impl Survey {
    /// The most obstacles and the most remarks that are listed.
    pub const MOST: usize = 100;
}

/// What one trial works out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Work {
    /// The formulas between the inputs and the results.
    pub formulas: usize,
    /// The cells their references name, down to the last row in use, a cell again for each reference to it.
    pub cells_read: u64,
    /// The formulas that read the most, with how much, the largest first.
    pub largest: Vec<(CellKey, u64)>,
    /// How many calls of macros and add-in functions the formulas write.
    pub calls: usize,
    /// How many formulas get their slopes in each way.
    pub slopes: SlopeSources,
}

/// The formulas after what a trial can't tell as a calculation would, and where that begins.
#[derive(Debug, Default)]
struct Behind {
    /// Data tables that the changed cells reach, circular references that they reach, and formulas that a user function
    /// made volatile and no changed cell reaches, each with the formulas after them.
    nodes: BTreeSet<NodeId>,
    volatile: BTreeSet<NodeId>,
    /// What stands in the way of a result, once it was looked for.
    found: RefCell<BTreeMap<CellKey, Found>>,
}

/// What cells would show if others held other values. Nothing is written, calculated or published.
///
/// Each trial is worked out as a data table works out one of its cells: the formulas that read a changed cell, directly
/// or through others, are evaluated again, and every other cell reads as the sheet shows it. A trial that changes
/// nothing gives what the cells show, and any other the bits an ordinary calculation gives after these values are
/// entered, where every formula is calculated. User functions are called and watched
/// ([`calc_fml::BeyondArguments`]).
pub struct FastCalc<'a> {
    state: &'a EngineState,
    inputs: &'a ModelRoot,
    view: RecalcView<'a>,
    mode: &'a NumericMode,
    precision_as_displayed: bool,
    functions: Option<calc_fml::CallableTable>,
    withheld: bool,
    purpose: calc_fml::CallPurpose,
    circular: BTreeSet<CellKey>,
    sets: AffectedSets,
    /// For the changed cells of a trial.
    behind: RefCell<Vec<(Vec<CellKey>, Rc<Behind>)>>,
}

/// The value of a cell that holds `value`: the one check of what a trial can put in a cell.
fn cell_value(value: &CalcValue) -> Result<CalcValue, Why> {
    if !value.is_plain() {
        return Err(Why::NotAnInput(match value.core_ref() {
            CoreRef::Array(_) => "an array",
            CoreRef::Reference(_) => "a reference",
            CoreRef::Missing => "an argument left out",
            _ if value.is_excel_overflow() => "a number that is too large",
            _ => "a value with more to it than its text or number",
        }));
    }
    match value.core_ref() {
        CoreRef::Number(number) if !number.is_finite() => Err(Why::NotAnInput("a number that is too large")),
        // Excel's cell writes make these 0 (NUM.SUBNORMAL.CELL-WRITE, NUM.NEGZERO.CELL, dc-0610x).
        CoreRef::Number(number) if number == 0.0 || number.is_subnormal() => Ok(CalcValue::number(0.0)),
        CoreRef::Text(text) if text.utf16_code_units().len() > EXCEL_TEXT_MAX_UTF16_CODE_UNITS => {
            Err(Why::NotAnInput("a text of more than 32,767 characters"))
        }
        CoreRef::Error(calc_value::WorksheetErrorCode::Busy) => Err(Why::NotAnInput("the error #BUSY! as a constant")),
        _ => Ok(value.clone()),
    }
}

/// What a program that reads the cell gets of its value.
fn told(at: CellKey, value: CalcValue) -> Result<CalcValue, Found> {
    if value.is_excel_overflow() {
        let why = Why::Unavailable("the result is larger than the largest number".to_owned());
        return Err(Found { at, function: None, why });
    }
    if value.is_plain() {
        return Ok(value);
    }
    let shown = crate::spill::shown(&value);
    Ok(match shown.core() {
        CoreValue::Array(_) | CoreValue::Reference(_) | CoreValue::Missing => shown,
        core => CalcValue::new(core.clone()),
    })
}

impl<'a> FastCalc<'a> {
    pub(crate) fn new(
        state: &'a EngineState,
        inputs: &'a ModelRoot,
        view: RecalcView<'a>,
        mode: &'a NumericMode,
        precision_as_displayed: bool,
    ) -> Self {
        Self {
            state,
            inputs,
            view,
            mode,
            precision_as_displayed,
            functions: None,
            withheld: false,
            purpose: calc_fml::CallPurpose::Search,
            circular: state.circular_cells().into_iter().collect(),
            sets: AffectedSets::default(),
            behind: RefCell::default(),
        }
    }

    /// With the workbook's user functions.
    pub fn with_functions(mut self, functions: &calc_fml::CallableTable) -> Self {
        self.functions = Some(functions.clone());
        self
    }

    /// Without calls of macros and add-in functions: a result that needs one has an obstacle, [`Why::NotCalled`]. For a
    /// moment at which nobody asked for them (docs/design/fast-calc/SPEC.md, 5.5).
    pub fn without_calls(mut self) -> Self {
        self.withheld = true;
        self
    }

    /// For a person who looks at what other values would give, where the functions are told so. Else they hear of a search.
    pub fn exploring(mut self) -> Self {
        self.purpose = calc_fml::CallPurpose::Exploring;
        self
    }

    /// The values of `results` with the cells of `changed` set to these values. An input that stays as it is is left
    /// out, so only what the others reach is evaluated.
    pub fn trial(&self, changed: BTreeMap<CellKey, CalcValue>, results: &[CellKey]) -> Vec<Result<CalcValue, Obstacle>> {
        self.trial_of(changed, results, None::<fn(&WhatIf<'_>, &Trial<'_>)>)
    }

    /// A trial that notes the order in which the formulas got their values, and what is done with it.
    pub(super) fn trial_with(
        &self,
        changed: BTreeMap<CellKey, CalcValue>,
        results: &[CellKey],
        after: impl FnOnce(&WhatIf<'_>, &Trial<'_>),
    ) -> Vec<Result<CalcValue, Obstacle>> {
        self.trial_of(changed, results, Some(after))
    }

    fn trial_of(
        &self,
        changed: BTreeMap<CellKey, CalcValue>,
        results: &[CellKey],
        after: Option<impl FnOnce(&WhatIf<'_>, &Trial<'_>)>,
    ) -> Vec<Result<CalcValue, Obstacle>> {
        let obstacle = |found: Found, results: Vec<usize>| Obstacle {
            at: found.at,
            function: found.function.map(|name| self.spelled(found.at, name)),
            why: found.why,
            results,
        };
        // A cell keeps of a number what it shows, also of one that is entered.
        let mut entered = BTreeMap::new();
        for (at, value) in changed {
            let value = cell_value(&value)
                .and_then(|value| self.rounded(at, value).map_err(|refused| Why::Unavailable(refused.to_string())));
            match value {
                Ok(value) => entered.insert(at, value),
                Err(why) => {
                    let refused = obstacle(Found { at, function: None, why }, (0..results.len()).collect());
                    return vec![Err(refused); results.len()];
                }
            };
        }
        let changed = entered;
        let affected =
            if changed.is_empty() { Arc::default() } else { self.sets.get(self.state, self.inputs, &changed, false) };
        let behind = self.behind(&changed, &affected);
        let round = |at: CellKey, value: CalcValue| self.rounded(at, value);
        let (uncomputed, external) = (Cell::new(None), Cell::new(false));
        let trial = Trial {
            circular: &self.circular,
            kept: RefCell::default(),
            first: RefCell::default(),
            of: RefCell::default(),
            order: RefCell::new(after.is_some().then(Vec::new)),
            moved: Cell::new(None),
            reads: RefCell::default(),
            sizes: RefCell::default(),
            withheld: self.withheld,
            purpose: self.purpose,
        };
        let what_if = WhatIf {
            trial: Some(&trial),
            placing: RefCell::default(),
            undecided: RefCell::default(),
            state: self.state,
            inputs: self.inputs,
            view: self.view,
            mode: self.mode,
            environment: self.state.environment(),
            affected,
            overrides: changed,
            round: &round,
            memo: RefCell::default(),
            depth: Cell::new(0),
            deeper: Cell::new(None),
            refused: RefCell::default(),
            uncomputed: &uncomputed,
            external: &external,
            observe: RefCell::default(),
            functions: self.functions.as_ref(),
            draws: Draws::Kept,
        };
        let one = |at: CellKey| -> Result<CalcValue, Found> {
            if let Some(node) = self.state.node_at(at).filter(|_| !what_if.overrides.contains_key(&at))
                && (behind.nodes.contains(&node) || what_if.affected.at(at).is_some() && self.circular.contains(&at))
            {
                // A search asks for the same results in each trial.
                let known = behind.found.borrow().get(&at).cloned();
                return Err(known.unwrap_or_else(|| {
                    let path = self.path(Some(&what_if.affected), at);
                    let found = self.stands(&path, &what_if.affected, &behind).unwrap_or(Found { at, function: None, why: Why::Circular });
                    behind.found.borrow_mut().insert(at, found.clone());
                    found
                }));
            }
            // One result without a value is no reason for the next to have none.
            uncomputed.set(None);
            what_if.refused.borrow_mut().take();
            trial.first.borrow_mut().take();
            let value = what_if.cell(at);
            if let Some(kept) = trial.kept.take() {
                // An address that is computed under these values leads there.
                what_if.memo.borrow_mut().clear();
                return Err(kept);
            }
            match (uncomputed.get(), value) {
                (Some((cell, _)), _) => {
                    // What was read without its value is not kept for the others.
                    what_if.memo.borrow_mut().clear();
                    Err(Found { at: cell, function: None, why: Why::NotCalculated })
                }
                (None, Ok(Some(value))) => told(at, value),
                (None, Ok(None)) => Err(Found { at, function: None, why: Why::NotCalculated }),
                (None, Err(refused)) => Err(trial.first.take().unwrap_or_else(|| Found {
                    at,
                    function: None,
                    why: Why::Unavailable(refused.to_string()),
                })),
            }
        };
        let values = results.iter().enumerate().map(|(place, &at)| one(at).map_err(|found| obstacle(found, vec![place]))).collect();
        if let Some(after) = after {
            after(&what_if, &trial);
        }
        values
    }

    /// The first formula between `inputs` and `results` that gives something else in a trial of the values that the cells
    /// hold than its cell shows, if it calls a user function: that function treats such a call differently, or follows
    /// from something hidden. The functions are called for it.
    pub fn unlike_the_sheet(&self, inputs: &[CellKey], results: &[CellKey]) -> Option<Obstacle> {
        let held = self.trial(BTreeMap::new(), inputs);
        let held = inputs.iter().zip(held).filter_map(|(at, value)| Some((*at, value.ok()?))).collect();
        let mut unlike = None;
        self.trial_with(held, results, |what_if, trial| {
            // In the order of calculation: what comes after the first can differ only because that one does.
            unlike = trial.order.take().unwrap_or_default().into_iter().find_map(|node| {
                let at = live_anchor(self.state, node);
                let (tried, shown) = (what_if.value(node).ok()?, what_if.base_value(at)?);
                let same = match (tried.as_number(), shown.as_number()) {
                    // Another program may have calculated the value that the file holds, to another last digit.
                    (Some(tried), Some(shown)) => (tried - shown).abs() <= 1e-9 * shown.abs().max(tried.abs()),
                    _ => tried.core() == shown.core(),
                };
                (!same).then_some(node)
            });
        });
        let node = unlike?;
        let at = live_anchor(self.state, node);
        let found = self.known(node).into_iter().find(|found| found.why == Why::UserFunction)?;
        let results = self.reached(node, results);
        Some(Obstacle { at, function: found.function.map(|name| self.spelled(at, name)), why: Why::UnlikeTheSheet, results })
    }

    /// The places of those `results` that follow from the formula `node`.
    fn reached(&self, node: NodeId, results: &[CellKey]) -> Vec<usize> {
        let follows = |at: &CellKey| self.path(None, *at).iter().any(|(met, _)| *met == node);
        results.iter().enumerate().filter(|(_, at)| follows(at)).map(|(place, _)| place).collect()
    }

    /// Whether fast-calc can answer for `results` when the values of `inputs` change, as far as the formulas, the
    /// registrations of their functions and the last calculation tell. Without inputs every formula that the results
    /// follow from counts. No user function is called.
    pub fn survey(&self, inputs: &[CellKey], results: &[CellKey]) -> Survey {
        let changed: BTreeMap<_, _> = inputs.iter().map(|at| (*at, CalcValue::empty())).collect();
        let affected = (!inputs.is_empty()).then(|| self.sets.get(self.state, self.inputs, &changed, false));
        let affected = affected.as_deref();
        let volatile = if inputs.is_empty() { BTreeSet::new() } else { self.behind(&changed, affected.unwrap()).volatile.clone() };
        let (mut survey, mut met) = (Survey::default(), HashSet::new());
        let mut add = |found: Found, result: usize| {
            let found = Found { function: found.function.map(|name| self.spelled(found.at, name)), ..found };
            let list = if found.why.prevents() { &mut survey.obstacles } else { &mut survey.remarks };
            let same = |old: &&mut Obstacle| old.at == found.at && old.function == found.function && old.why == found.why;
            if let Some(old) = list.iter_mut().find(same) {
                if !old.results.contains(&result) {
                    old.results.push(result);
                }
            } else if list.len() < Survey::MOST {
                list.push(Obstacle { at: found.at, function: found.function, why: found.why, results: vec![result] });
            } else if found.why.prevents() {
                survey.more += 1;
            }
        };
        let (mut work, mut rows) = (Work::default(), BTreeMap::new());
        for (place, &result) in results.iter().enumerate() {
            if changed.contains_key(&result) {
                continue;
            }
            let path = self.path(affected, result);
            // What no input reaches keeps its value, unless a volatile function gives it another each time.
            let beside: Vec<_> = path.iter().filter(|(_, step)| *step == Step::Beside).map(|(node, _)| *node).collect();
            for node in beside.into_iter().filter(|node| volatile.contains(node)) {
                add(self.beyond(node, &Why::Volatile), place);
            }
            for (node, step) in path {
                let at = live_anchor(self.state, node);
                match step {
                    Step::Beside => continue,
                    Step::Table => {
                        add(Found { at, function: None, why: Why::DataTable }, place);
                        continue;
                    }
                    Step::Circle => add(Found { at, function: None, why: Why::Circular }, place),
                    Step::Formula => {}
                }
                for found in self.known(node) {
                    add(found, place);
                }
                if met.insert(node) {
                    let read = self.cells_named(node, &mut rows);
                    work.formulas += 1;
                    work.cells_read += read;
                    work.largest.push((at, read));
                    if let Some(instance) = self.instance(node) {
                        work.slopes.count(instance.slope_source());
                    }
                    work.calls += self.instance(node).map_or(0, |instance| instance.plan().user_calls().count());
                }
            }
            if self.precision_as_displayed {
                add(Found { at: result, function: None, why: Why::PrecisionAsDisplayed }, place);
            }
        }
        work.largest.sort_by_key(|(at, read)| (std::cmp::Reverse(*read), *at));
        work.largest.truncate(5);
        survey.work = work;
        survey
    }

    /// The name of a function as the formula in `at` writes it.
    fn spelled(&self, at: CellKey, name: String) -> String {
        // What the file format puts before an add-in's function is not for people.
        let name = calc_catalogue::strip_ascii_prefix(&name, "_xll.").map(str::to_owned).unwrap_or(name);
        let Some(calc_doc_model::CellInput::Formula(formula)) = self.inputs.cell(at) else { return name };
        let text = formula.text().to_string_lossy();
        // Upper case in ASCII keeps every place.
        let place = text.to_ascii_uppercase().find(&name.to_ascii_uppercase());
        place.map(|from| text[from..from + name.len()].to_owned()).unwrap_or(name)
    }

    pub(super) fn precision_as_displayed(&self) -> bool {
        self.precision_as_displayed
    }

    fn instance(&self, node: NodeId) -> Option<&'a FormulaInstance> {
        match self.state.bindings.get(&node) {
            Some(Binding::Placed(instance, _)) => Some(instance),
            _ => None,
        }
    }

    /// What is known of the formula `node` without evaluating it.
    fn known(&self, node: NodeId) -> Vec<Found> {
        let at = live_anchor(self.state, node);
        let Some(instance) = self.instance(node) else {
            let why = match self.state.bindings.get(&node) {
                Some(Binding::Refused(refused)) => refused.to_string(),
                _ => "its formula could not be read".to_owned(),
            };
            return vec![Found { at, function: None, why: Why::Unavailable(why) }];
        };
        let mut found: Vec<Found> = (instance.plan().allows(self.functions.as_ref()).into_iter())
            .map(|(function, why)| Found { at, function, why })
            .collect();
        if let Some((function, what)) = self.did(node) {
            let why = Why::from(what.clone());
            found.retain(|known| known.why != Why::UserFunction || known.function.as_deref() != Some(&**function));
            if !found.iter().any(|known| known.why == why) {
                found.push(Found { at, function: Some(function.to_string()), why });
            }
        }
        found
    }

    /// What a user function of the formula did beside working on its arguments when it was last calculated.
    fn did(&self, node: NodeId) -> Option<&'a (Arc<str>, calc_fml::BeyondArguments)> {
        self.state.result_of(node, live_anchor(self.state, node))?.stamp()?.reads.beyond_arguments.as_ref()
    }

    /// `why` as something the user function of `node` does.
    fn beyond(&self, node: NodeId, why: &Why) -> Found {
        let at = live_anchor(self.state, node);
        self.known(node).into_iter().find(|found| found.why == *why).unwrap_or_else(|| {
            let function = self.instance(node).and_then(|instance| instance.plan().user_calls().next());
            Found { at, function: function.map(str::to_owned), why: why.clone() }
        })
    }

    /// The first formula of `path` whose value a trial can't tell as a calculation would.
    fn stands(&self, path: &[(NodeId, Step)], affected: &Affected, behind: &Behind) -> Option<Found> {
        let met = |circular: bool| path.iter().find_map(|(node, step)| {
            let at = live_anchor(self.state, *node);
            let why = match step {
                Step::Table => Why::DataTable,
                Step::Circle => Why::Circular,
                Step::Formula if circular && affected.at(at).is_some() && self.circular.contains(&at) => Why::Circular,
                Step::Beside if behind.volatile.contains(node) => return Some(self.beyond(*node, &Why::Volatile)),
                _ => return None,
            };
            Some(Found { at, function: None, why })
        });
        // The circle itself, before a formula that is only known to follow from one.
        met(false).or_else(|| met(true))
    }

    /// The formulas that `result` follows from, each after those it reads. With `affected` those among them, and beside
    /// them the ones that a volatile user function stands in.
    fn path(&self, affected: Option<&Affected>, result: CellKey) -> Vec<(NodeId, Step)> {
        let watched = affected.is_some_and(|_| !self.volatile_by_functions().is_empty());
        let mut steps: BTreeMap<NodeId, Option<Step>> = BTreeMap::new();
        let mut path = Vec::new();
        // A formula with those it reads that are still to be looked at.
        let mut open: Vec<(Option<NodeId>, Vec<NodeId>)> = vec![(None, self.formulas_in(affected, watched, Prerequisite::Cell(result)))];
        while let Some((node, reads)) = open.last_mut() {
            let node = *node;
            let Some(next) = reads.pop() else {
                open.pop();
                if let Some(node) = node {
                    let at = live_anchor(self.state, node);
                    let step = match steps[&node] {
                        Some(step) => step,
                        None if affected.is_some_and(|affected| affected.at(at).is_none()) => Step::Beside,
                        None => Step::Formula,
                    };
                    steps.insert(node, Some(step));
                    path.push((node, step));
                }
                continue;
            };
            match steps.get(&next) {
                None => {}
                Some(None) => {
                    // It is being looked at: it reads itself through others.
                    steps.insert(next, Some(Step::Circle));
                    continue;
                }
                Some(Some(_)) => continue,
            }
            let at = live_anchor(self.state, next);
            if is_table_cell(self.inputs, at) {
                if affected.is_none_or(|affected| affected.tables.iter().any(|(_, node)| *node == next)) {
                    steps.insert(next, Some(Step::Table));
                    path.push((next, Step::Table));
                }
                continue;
            }
            steps.insert(next, None);
            let record = self.state.node(next).expect("a formula that is read is live");
            let named = record.prerequisites().unwrap_or_default().iter().chain(record.dynamic_prerequisites());
            let mut reads: Vec<NodeId> = named.flat_map(|read| self.formulas_in(affected, watched, *read)).collect();
            // The one that comes first is looked at first, from the end.
            reads.sort_unstable_by(|a, b| b.cmp(a));
            reads.dedup();
            open.push((Some(next), reads));
        }
        path
    }

    /// The formulas whose values are in the cells that `read` names: all, or those of `affected`.
    fn formulas_in(&self, affected: Option<&Affected>, watched: bool, read: Prerequisite) -> Vec<NodeId> {
        let areas: Vec<GridArea> = match read {
            Prerequisite::Name(_) => return Vec::new(),
            Prerequisite::Cell(at) => vec![GridArea::cell(at)],
            Prerequisite::Area(area) => vec![area],
            Prerequisite::AxisValue(axis) => vec![axis.area()],
            Prerequisite::SheetSpan(span) => {
                let sheets = span.sheets(self.inputs).unwrap_or_default();
                let on = |sheet: calc_value::SheetId, at: CellKey| CellKey::new(sheet, at.row(), at.column()).expect("a cell of another sheet");
                let (first, last) = (span.target().first(), span.target().last());
                sheets.iter().filter_map(|sheet| GridArea::new(on(sheet.id(), first), on(sheet.id(), last)).ok()).collect()
            }
        };
        let mut found = Vec::new();
        for area in areas {
            if let Some(affected) = affected {
                found.extend(affected.within(area).map(|(_, node)| node));
                found.extend(affected.may_fill(self.inputs, area).map(|(node, _)| node));
                found.extend(affected.tables.iter().filter(|(at, _)| area.contains(*at)).map(|(_, node)| *node));
            }
            if affected.is_none() || watched {
                found.extend(self.state.nodes_anchored_in(area));
                found.extend(self.state.spills.meeting(area).into_iter().filter_map(|spill| self.state.node_at(spill.anchor())));
            }
        }
        found
    }

    /// The cells that the formula's references name, down to the last row in use.
    fn cells_named(&self, node: NodeId, rows: &mut BTreeMap<calc_value::SheetId, u32>) -> u64 {
        let mut last = |sheet| {
            *rows.entry(sheet).or_insert_with(|| {
                let uncomputed = Cell::new(None);
                calc_fml::HostFacts::last_used_row(&mut WorkbookReader::new(self.view, &uncomputed), sheet).unwrap_or(0)
            })
        };
        let mut used = |area: GridArea| {
            let rows = area.last().row().min(last(area.sheet())).saturating_sub(area.first().row() - 1);
            u64::from(rows.max(1)) * u64::from(area.column_count())
        };
        let record = self.state.node(node).expect("a formula on the path is live");
        let named = record.prerequisites().unwrap_or_default().iter().chain(record.dynamic_prerequisites());
        named.map(|read| match read {
            Prerequisite::Name(_) => 0,
            Prerequisite::Cell(_) => 1,
            Prerequisite::Area(area) => used(*area),
            Prerequisite::AxisValue(axis) => used(axis.area()),
            Prerequisite::SheetSpan(span) => used(span.target()) * span.sheets(self.inputs).map_or(1, |sheets| sheets.len() as u64),
        })
        .sum()
    }

    /// The formulas that a user function made volatile in the last calculation, or always does.
    fn volatile_by_functions(&self) -> Vec<NodeId> {
        let functions = |node: &NodeId| {
            self.instance(*node).is_some_and(|instance| instance.plan().has_user_calls())
                && self.known(*node).iter().any(|found| found.why == Why::Volatile)
        };
        self.state.volatile.iter().copied().filter(functions).collect()
    }

    fn behind(&self, changed: &BTreeMap<CellKey, CalcValue>, affected: &Affected) -> Rc<Behind> {
        if changed.is_empty() {
            return Rc::default();
        }
        if let Some((_, behind)) = self.behind.borrow().iter().find(|(cells, _)| cells.iter().eq(changed.keys())) {
            return Rc::clone(behind);
        }
        let areas = |node| crate::recalc::invalidation_areas(self.state, self.inputs, node);
        let volatile: BTreeSet<_> = (self.volatile_by_functions().into_iter())
            .filter(|node| affected.at(live_anchor(self.state, *node)).is_none())
            .collect();
        let mut roots: BTreeSet<_> = affected.tables.iter().map(|(_, node)| *node).collect();
        if !affected.cells.is_empty() {
            let cells = affected.cells.iter().map(|(_, node)| *node).collect();
            roots.extend(crate::recalc::cyclic(self.state, self.inputs, cells, &areas));
        }
        roots.extend(&volatile);
        let nodes = match roots.is_empty() {
            true => BTreeSet::new(),
            false => dirty_closure(self.state, self.inputs, roots, &areas).members().iter().copied().collect(),
        };
        let behind = Rc::new(Behind { nodes, volatile, found: RefCell::default() });
        self.behind.borrow_mut().push((changed.keys().copied().collect(), Rc::clone(&behind)));
        behind
    }

    /// What a cell holds of a value under precision as displayed, as a calculation publishes it.
    fn rounded(&self, at: CellKey, value: CalcValue) -> Result<CalcValue, NotModeled> {
        if self.precision_as_displayed
            && let CoreRef::Number(number) = value.core_ref()
            && number.is_finite()
        {
            return self.state.workbook_facts.as_ref()
                .and_then(|facts| facts.displayed_precision_number(at, number))
                .map(|rounded| if rounded.to_bits() == number.to_bits() { value } else { CalcValue::number(rounded) })
                .ok_or_else(|| refusal("precision as displayed for this cell's number format"));
        }
        Ok(value)
    }
}

/// What a formula on the way to a result is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Formula,
    /// It reads itself, through others or directly.
    Circle,
    /// The cell of a data table.
    Table,
    /// No input reaches it.
    Beside,
}

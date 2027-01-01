//! How results change with their inputs at one point: the slopes of numbers, forward and backward, and the results for
//! the neighbours of whole numbers and choices (docs/design/fast-calc/SPEC.md, 6).

use super::fast_calc::{FastCalc, Obstacle};
use super::*;
use calc_fml::{Part, SlopeSource, SumOf, Total, Warning};
use std::collections::{HashMap, HashSet};

/// The steps of a formula that is evaluated again, in parts of the number that moves: the cube root of 2^-52, and
/// larger ones where the slopes to both sides differ.
const STEP: f64 = 6.055_454_452_393_343e-6;
const LARGER: [f64; 3] = [1.0, 100.0, 10_000.0];
/// How far the slopes to both sides may differ, as a part of the larger one.
const AGREE: f64 = 1e-3;
/// The part of a step that tells a slope from a jump: a slope leaves about that part of the change, a jump all of it.
const CLOSER: f64 = 0.01;

/// An input of a search.
#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub cell: CellKey,
    pub may_be: Domain,
}

/// What an input may be.
#[derive(Clone, Debug, PartialEq)]
pub enum Domain {
    Number,
    /// A whole number between these, both included: 0 to 1 for yes or no.
    Whole { from: f64, to: f64 },
    /// One of these values, which can be of different types.
    Choice(Vec<CalcValue>),
}

/// Where a slope comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Rules and sums all the way: right to about the last digits.
    Rules,
    /// Somewhere on the way a formula was evaluated again with a small step: right to about five digits.
    Steps,
}

/// How much a result changes for a small change of an input.
#[derive(Clone, Debug, PartialEq)]
pub enum Slope {
    By { slope: f64, from: Source, warning: Option<Warning> },
    /// The formula in this cell has another slope to one side than to the other, or jumps. Two whole trials settle it.
    Doubtful { at: CellKey, slope: f64 },
    None(Obstacle),
}

/// The results with an input at another value.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub to: CalcValue,
    pub results: Vec<Result<CalcValue, Obstacle>>,
}

/// One read that a formula's value answers to.
#[derive(Clone, Copy, Debug)]
struct Entry {
    /// The formula's cell, or one that its array fills.
    to: CellKey,
    from: CellKey,
    slope: f64,
    stepped: bool,
    doubtful: bool,
    warning: Option<Warning>,
}

/// A trial with its tape: for each formula, in the order in which they finished, how it answers to each cell it read.
pub struct Point<'f, 'a> {
    fast: &'f FastCalc<'a>,
    inputs: Vec<Input>,
    at: Vec<CalcValue>,
    results: Vec<CellKey>,
    values: Vec<Result<CalcValue, Obstacle>>,
    tape: Vec<Entry>,
    /// The cells whose formulas aren't linear in the cells that they read.
    bent: HashSet<CellKey>,
}

/// What has come along the tape to a cell.
#[derive(Clone, Copy, Default)]
struct Sum {
    slope: f64,
    stepped: bool,
    doubtful: Option<CellKey>,
    warning: Option<Warning>,
}

impl Sum {
    fn add(&mut self, other: &Sum, entry: &Entry) {
        self.slope += other.slope * entry.slope;
        self.stepped |= other.stepped | entry.stepped;
        self.doubtful = self.doubtful.or(other.doubtful).or(entry.doubtful.then_some(entry.to));
        for warning in [other.warning, entry.warning] {
            // Of the two warnings a rounding says more about the slope itself.
            if warning == Some(Warning::Rounding) || self.warning.is_none() {
                self.warning = warning.or(self.warning);
            }
        }
    }

    fn told(self) -> Slope {
        match self.doubtful {
            Some(at) => Slope::Doubtful { at, slope: self.slope },
            None => Slope::By { slope: self.slope, from: if self.stepped { Source::Steps } else { Source::Rules }, warning: self.warning },
        }
    }
}

impl<'a> FastCalc<'a> {
    /// One trial with its slopes: the values of `results` with `inputs` at `at`.
    pub fn point<'f>(&'f self, inputs: &[Input], at: &[CalcValue], results: &[CellKey]) -> Point<'f, 'a> {
        assert_eq!(inputs.len(), at.len(), "a value for each input");
        let changed: BTreeMap<_, _> = inputs.iter().map(|input| input.cell).zip(at.iter().cloned()).collect();
        let (mut tape, mut bent) = (Vec::new(), HashSet::new());
        let values = self.trial_with(changed, results, |what_if, trial| {
            let order = trial.order.take().unwrap_or_default();
            if !self.precision_as_displayed() {
                Taping { what_if, trial, filled: Vec::new(), tape: &mut tape, bent: &mut bent }.formulas(order);
            }
        });
        Point { fast: self, inputs: inputs.to_vec(), at: at.to_vec(), results: results.to_vec(), values, tape, bent }
    }
}

impl Point<'_, '_> {
    pub fn value(&self, result: usize) -> &Result<CalcValue, Obstacle> {
        &self.values[result]
    }

    /// Why a result has no slopes.
    fn result_has_none(&self, result: usize) -> Option<Obstacle> {
        let none = |why| Obstacle { at: self.results[result], function: None, why, results: vec![result] };
        match &self.values[result] {
            Err(met) => Some(met.clone()),
            Ok(_) if self.fast.precision_as_displayed() => Some(none(Why::PrecisionAsDisplayed)),
            Ok(value) if value.as_number().is_none() => Some(none(Why::NoSlope("is not a number"))),
            Ok(_) => None,
        }
    }

    /// Why an input has no slopes.
    fn input_has_none(&self, input: usize) -> Option<Obstacle> {
        let why = match (&self.inputs[input].may_be, self.at[input].as_number()) {
            (Domain::Choice(_), _) => "is a choice between values",
            (_, None) => "is not a number",
            _ => return None,
        };
        let results = (0..self.results.len()).collect();
        Some(Obstacle { at: self.inputs[input].cell, function: None, why: Why::NoSlope(why), results })
    }

    /// How each result changes when the inputs move along `direction`, a number for each input.
    pub fn forward(&self, direction: &[f64]) -> Vec<Slope> {
        assert_eq!(direction.len(), self.inputs.len(), "a number for each input");
        let moving = || direction.iter().enumerate().filter(|(_, by)| **by != 0.0);
        let none = moving().find_map(|(input, _)| self.input_has_none(input));
        let mut sums: HashMap<CellKey, Sum> = moving().map(|(input, by)| (self.inputs[input].cell, Sum { slope: *by, ..Sum::default() })).collect();
        for entry in &self.tape {
            if let Some(from) = sums.get(&entry.from).copied() {
                sums.entry(entry.to).or_default().add(&from, entry);
            }
        }
        let told = |(result, cell): (usize, &CellKey)| match self.result_has_none(result).or_else(|| none.clone()) {
            Some(none) => Slope::None(none),
            None => sums.get(cell).copied().unwrap_or_default().told(),
        };
        self.results.iter().enumerate().map(told).collect()
    }

    /// How the results, each times its weight and added, change with each input.
    pub fn backward(&self, weights: &[f64]) -> Vec<Slope> {
        assert_eq!(weights.len(), self.results.len(), "a weight for each result");
        let weighing = || weights.iter().enumerate().filter(|(_, weight)| **weight != 0.0);
        let none = weighing().find_map(|(result, _)| self.result_has_none(result));
        let mut sums: HashMap<CellKey, Sum> = HashMap::new();
        for (result, weight) in weighing() {
            sums.entry(self.results[result]).or_default().slope += weight;
        }
        for entry in self.tape.iter().rev() {
            if let Some(to) = sums.get(&entry.to).copied() {
                sums.entry(entry.from).or_default().add(&to, entry);
            }
        }
        let told = |input: usize| match none.clone().or_else(|| self.input_has_none(input)) {
            Some(none) => Slope::None(none),
            None => sums.get(&self.inputs[input].cell).copied().unwrap_or_default().told(),
        };
        (0..self.inputs.len()).map(told).collect()
    }

    /// The results for each neighbouring value of an input: one less and one more of a whole number, inside its range,
    /// or each other value of a choice. Each is a trial.
    pub fn changes(&self, input: usize) -> Vec<Change> {
        let same = |a: &CalcValue, b: &CalcValue| match (a.as_number(), b.as_number()) {
            (Some(a), Some(b)) => a.to_bits() == b.to_bits(),
            _ => a.core() == b.core(),
        };
        let to: Vec<CalcValue> = match (&self.inputs[input].may_be, self.at[input].as_number()) {
            (Domain::Number, _) | (Domain::Whole { .. }, None) => Vec::new(),
            (Domain::Whole { from, to }, Some(now)) => {
                [now - 1.0, now + 1.0].into_iter().filter(|value| (*from..=*to).contains(value)).map(CalcValue::number).collect()
            }
            (Domain::Choice(values), _) => values.iter().filter(|value| !same(value, &self.at[input])).cloned().collect(),
        };
        to.into_iter().map(|to| {
            let mut changed: BTreeMap<_, _> = self.inputs.iter().map(|input| input.cell).zip(self.at.iter().cloned()).collect();
            changed.insert(self.inputs[input].cell, to.clone());
            Change { to, results: self.fast.trial(changed, &self.results) }
        }).collect()
    }

    /// Whether a result is a sum of the inputs, each times something that doesn't move, so that its slopes hold
    /// everywhere. A result that no input moves is one too.
    pub fn is_linear(&self, result: usize) -> bool {
        if self.result_has_none(result).is_some() {
            return false;
        }
        let mut reached = HashSet::from([self.results[result]]);
        for entry in self.tape.iter().rev() {
            if reached.contains(&entry.to) {
                reached.insert(entry.from);
            }
        }
        self.bent.is_disjoint(&reached)
    }
}

/// Writes the tape after a trial.
struct Taping<'w, 'p, 'a> {
    what_if: &'w WhatIf<'p>,
    trial: &'w Trial<'a>,
    /// What the arrays before this formula fill.
    filled: Vec<GridArea>,
    tape: &'w mut Vec<Entry>,
    bent: &'w mut HashSet<CellKey>,
}

impl Taping<'_, '_, '_> {
    /// Whether the cell's value can follow from an input.
    fn moves(&self, at: CellKey) -> bool {
        self.what_if.overrides.contains_key(&at) || self.what_if.affected.at(at).is_some() || self.filled.iter().any(|area| area.contains(at))
    }

    fn number(&self, at: CellKey) -> Option<f64> {
        self.what_if.cell(at).ok().flatten().filter(CalcValue::is_plain)?.as_number()
    }

    /// The tape of these formulas.
    fn formulas(mut self, order: Vec<NodeId>) {
        let mut seen = HashSet::new();
        let state = self.what_if.state;
        let arrays: Vec<CellKey> = order
            .iter()
            .filter(|node| matches!(state.bindings.get(node), Some(Binding::Placed(_, ArrayRole::Spill))))
            .map(|node| live_anchor(state, *node))
            .collect();
        for node in order.into_iter().filter(|node| seen.insert(*node)) {
            let state = self.what_if.state;
            let Some(Binding::Placed(instance, role)) = state.bindings.get(&node) else { continue };
            // A formula without a value stands in no result's way that has one, or was not on the way.
            let Ok(held) = self.what_if.outcome(node) else { continue };
            let at = live_anchor(state, node);
            if arrays.iter().any(|anchor| *anchor != at && self.can_grow_into(*anchor, node)) {
                self.bent.insert(at);
            }
            if !(*role == ArrayRole::Cell && matches!(held, SpillOutcome::Scalar(_)) && (self.by_rule(at, instance, &held) || self.by_sum(at, instance) || self.by_total(at, instance, &held))) {
                match &held {
                    SpillOutcome::Fills(array) => self.bent.extend(cells_of(array.area())),
                    _ => self.bent.extend([at]),
                }
                self.by_steps(node, at, instance, &held);
            }
            if let SpillOutcome::Fills(array) = &held {
                self.filled.push(array.area());
            }
        }
    }

    /// Whether the array at `anchor`, which an input moves, can fill cells that the formula `node` reads and that are
    /// blank now: `=SUM(B2:B3)` beside `=SEQUENCE(A1+1)` in B1 has no slope at 0 and one from 1 on.
    fn can_grow_into(&self, anchor: CellKey, node: NodeId) -> bool {
        let (state, inputs) = (self.what_if.state, self.what_if.inputs);
        let Some(reads) = state.node(node) else { return false };
        let placed = reads.prerequisites().unwrap_or_default();
        placed.iter().chain(reads.dynamic_prerequisites()).any(|read| {
            let area = match *read {
                crate::Prerequisite::Name(_) => return false,
                crate::Prerequisite::Cell(cell) => GridArea::cell(cell),
                crate::Prerequisite::Area(area) => area,
                crate::Prerequisite::AxisValue(interval) => interval.area(),
                crate::Prerequisite::SheetSpan(span) => span.target(),
            };
            // What the array needs free to reach its nearest cell of the area, it needs for every other.
            let Some(nearest) = crate::recalc::unknown_shape_reach(anchor).intersection(area).map(|both| both.first()) else {
                return false;
            };
            let way = GridArea::new(anchor, nearest).expect("one sheet");
            !self.filled.iter().any(|filled| filled.contains(nearest))
                && !inputs.cells(way).into_iter().flatten().any(|(at, _)| at != anchor)
        })
    }

    fn by_rule(&mut self, at: CellKey, instance: &FormulaInstance, held: &SpillOutcome) -> bool {
        let SpillOutcome::Scalar(value) = held else { return false };
        let Some(found) = instance.slopes_by_rule(self.what_if.mode, |cell| Some((self.number(cell)?, self.moves(cell)))) else {
            return false;
        };
        // The value of a comparison is a logical, whose answer the rule has as 1 or 0.
        let same = match (value.core_ref(), value.as_number()) {
            (_, Some(number)) => number.to_bits() == found.value.to_bits(),
            (calc_value::CoreRef::Logical(truth), _) => f64::from(u8::from(truth)) == found.value,
            _ => false,
        };
        if !same {
            return false;
        }
        if !found.linear {
            self.bent.insert(at);
        }
        for ((from, slope), reaches) in found.cells.into_iter().zip(found.reach) {
            self.write(Entry { to: at, from, slope, stepped: false, doubtful: found.doubtful, warning: found.warning }, reaches);
        }
        true
    }

    fn by_sum(&mut self, at: CellKey, instance: &FormulaInstance) -> bool {
        let Some((of, areas)) = instance.whole_sum() else { return false };
        let Some(parts) = self.parts_of(of, &areas) else { return false };
        for (part, reaches) in parts {
            if of == SumOf::Products && reaches {
                self.bent.insert(at);
            }
            self.write_part(at, part, reaches || of != SumOf::Products);
        }
        true
    }

    /// Sums over ranges with more around them.
    fn by_total(&mut self, at: CellKey, instance: &FormulaInstance, held: &SpillOutcome) -> bool {
        let SpillOutcome::Scalar(value) = held else { return false };
        let sum = |of, areas: &[GridArea]| {
            let parts = self.parts_of(of, areas)?;
            // Products of two cells that move are no sum.
            if of == SumOf::Products && parts.iter().any(|(_, both)| *both) {
                return None;
            }
            let (value, size) = self.worth(of, areas)?;
            Some(Total { value, size, parts: parts.into_iter().map(|(part, _)| part).collect() })
        };
        let Some(total) = instance.total(|cell| Some((self.number(cell)?, self.moves(cell))), sum) else { return false };
        // It is added up in another order than the evaluation does it, so the last digits can differ.
        if value.as_number().is_none_or(|value| (value - total.value).abs() > 1e-9 * total.size) {
            return false;
        }
        for part in total.parts {
            self.write_part(at, part, false);
        }
        true
    }

    fn write_part(&mut self, to: CellKey, part: Part, reaches: bool) {
        let warning = (!part.counts).then_some(Warning::Branch);
        let slope = if part.counts { part.slope } else { 0.0 };
        self.write(Entry { to, from: part.cell, slope, stepped: false, doubtful: false, warning }, reaches);
    }

    /// How a sum answers to each cell that moves, and whether that is multiplied with one that moves too.
    fn parts_of(&self, of: SumOf, areas: &[GridArea]) -> Option<Vec<(Part, bool)>> {
        // SUMPRODUCT multiplies cells at the same place, which ranges of one shape have.
        let shape = |area: &GridArea| (area.column_count(), area.cell_count());
        if areas.iter().any(|area| shape(area) != shape(&areas[0])) {
            return None;
        }
        let same = match of {
            SumOf::Mean => 1.0 / Some(self.numbers_in(areas[0]).count()).filter(|count| *count > 0)? as f64,
            _ => 1.0,
        };
        let mut parts = Vec::new();
        for (place, area) in areas.iter().enumerate() {
            for (row, column) in self.moving_in(*area) {
                let cell = |area: &GridArea| {
                    let first = area.first();
                    CellKey::new(area.sheet(), first.row() + row, first.column() + column).expect("a cell of the area")
                };
                let (slope, both) = match of {
                    SumOf::Products => {
                        let other = cell(&areas[1 - place]);
                        (self.number(other).unwrap_or(0.0), self.moves(other))
                    }
                    SumOf::Cells | SumOf::Mean => (same, false),
                };
                let cell = cell(area);
                parts.push((Part { cell, slope, counts: self.number(cell).is_some() }, both));
            }
        }
        Some(parts)
    }

    /// What a sum over ranges is worth, and the size of what it adds up.
    fn worth(&self, of: SumOf, areas: &[GridArea]) -> Option<(f64, f64)> {
        let (mut value, mut size, mut count) = (0.0, 0.0, 0);
        for (at, number) in self.numbers_in(areas[0]) {
            let first = [areas[0].first(), areas[areas.len() - 1].first()];
            let number = match of {
                SumOf::Products => {
                    let other = CellKey::new(areas[1].sheet(), at.row() - first[0].row() + first[1].row(), at.column() - first[0].column() + first[1].column());
                    number * self.number(other.ok()?).unwrap_or(0.0)
                }
                _ => number,
            };
            (value, size, count) = (value + number, size + number.abs(), count + 1);
        }
        let count = if of == SumOf::Mean { f64::from(count) } else { 1.0 };
        Some((value / count, size / count))
    }

    /// The cells of `area` that can follow from an input, by their row and column in it.
    fn moving_in(&self, area: GridArea) -> BTreeSet<(u32, u32)> {
        let what_if = self.what_if;
        let place = |at: CellKey| (at.row() - area.first().row(), at.column() - area.first().column());
        let mut cells: BTreeSet<_> = what_if.affected.within(area).map(|(at, _)| place(at)).collect();
        cells.extend(what_if.overrides.keys().filter(|at| area.contains(**at)).map(|at| place(*at)));
        for filled in &self.filled {
            if let Some(both) = filled.intersection(area) {
                cells.extend(cells_of(both).map(place));
            }
        }
        cells
    }

    /// The cells of `area` that hold a number.
    fn numbers_in(&self, area: GridArea) -> impl Iterator<Item = (CellKey, f64)> {
        let held = self.what_if.inputs.cells(area).into_iter().flatten().map(|(at, _)| at);
        let mut cells: BTreeSet<CellKey> = held.collect();
        cells.extend(self.what_if.state.spills.meeting(area).into_iter().filter_map(|spill| spill.area().intersection(area)).flat_map(cells_of));
        cells.extend(self.moving_in(area).into_iter().filter_map(|(row, column)| {
            CellKey::new(area.sheet(), area.first().row() + row, area.first().column() + column).ok()
        }));
        cells.into_iter().filter_map(|at| Some((at, self.number(at)?)))
    }

    /// Evaluates the formula alone again, with one cell that it reads moved a little up and down.
    fn by_steps(&mut self, node: NodeId, at: CellKey, instance: &FormulaInstance, held: &SpillOutcome) {
        let (what_if, trial) = (self.what_if, self.trial);
        let plan = instance.plan();
        let warning = plan.slope_warning();
        let steps = if plan.stops_when_near() { &LARGER[1..] } else { &LARGER[..] };
        let evaluate = |moved: Option<(CellKey, f64)>| {
            trial.moved.set(moved);
            let (depth, value) = (what_if.depth.replace(1), what_if.evaluate(node));
            what_if.depth.set(depth);
            trial.moved.set(None);
            value
        };
        *trial.reads.borrow_mut() = Some(BTreeMap::new());
        trial.sizes.borrow_mut().clear();
        let _ = evaluate(None);
        let reads = trial.reads.borrow_mut().take().unwrap_or_default();
        let cells: Vec<CellKey> = match held {
            SpillOutcome::Fills(array) => cells_of(array.area()).collect(),
            _ => vec![at],
        };
        let number = |outcome: &SpillOutcome, cell: CellKey| match (outcome, held) {
            (SpillOutcome::Scalar(value), SpillOutcome::Scalar(_)) => value.as_number(),
            (SpillOutcome::Fills(array), SpillOutcome::Fills(as_held)) if array.area() == as_held.area() => array.value_at(cell).as_number(),
            _ => None,
        };
        // What changes the size of an array jumps there, and that comes along to those that ask for its size.
        for from in trial.sizes.take() {
            let entry = |to| Entry { to, from, slope: 0.0, stepped: true, doubtful: false, warning: Some(Warning::Branch) };
            self.tape.extend(cells.iter().map(|cell| entry(*cell)));
        }
        for (from, value) in reads {
            let still = |to, doubtful| Entry { to, from, slope: 0.0, stepped: true, doubtful, warning: Some(warning.unwrap_or(Warning::Branch)) };
            let Some(x) = value.as_number() else {
                // A text, a logical or an error has no small move.
                self.tape.extend(cells.iter().map(|cell| still(*cell, false)));
                continue;
            };
            // Each cell for itself: the first step at which both sides agree.
            let mut open = Vec::new();
            // A text, a logical or an error stays as it is for a small move, or jumps.
            let mut fixed = Vec::new();
            for cell in &cells {
                match number(held, *cell) {
                    Some(value) => open.push((*cell, value, f64::NAN, 0.0)),
                    None => fixed.push(*cell),
                }
            }
            if !fixed.is_empty() {
                let by = STEP * if x == 0.0 { 1.0 } else { x.abs() };
                let (above, below) = (evaluate(Some((from, x + by))), evaluate(Some((from, x - by))));
                let stays = |cell: CellKey| [&above, &below].into_iter().all(|moved| moved.as_ref().is_ok_and(|moved| same_in(moved, held, cell)));
                self.tape.extend(fixed.into_iter().map(|cell| still(cell, !stays(cell))));
            }
            for part in steps {
                if open.is_empty() {
                    break;
                }
                let by = STEP * part * if x == 0.0 { 1.0 } else { x.abs() };
                let (up, down) = (x + by, x - by);
                let (Ok(above), Ok(below)) = (evaluate(Some((from, up))), evaluate(Some((from, down)))) else { continue };
                let mut closer = None;
                open.retain_mut(|(cell, value, gap, before)| {
                    let (Some(above), Some(below)) = (number(&above, *cell), number(&below, *cell)) else { return true };
                    let slope = (above - below) / (up - down);
                    let (right, left) = ((above - *value) / (up - x), (*value - below) / (x - down));
                    let apart = (right - left).abs();
                    // Where the gap grows with the step the formula is curved, and the smaller step has the better slope.
                    let curved = (30.0..=300.0).contains(&(apart / *gap));
                    if apart <= AGREE * right.abs().max(left.abs()) || curved {
                        // A jump that is as high to both sides agrees too.
                        let jumps = !curved && slope != 0.0 && {
                            let closer = closer.get_or_insert_with(|| evaluate(Some((from, x + CLOSER * by))));
                            let near = closer.as_ref().ok().and_then(|closer| number(closer, *cell));
                            near.is_none_or(|near| (near - *value).abs() > 0.1 * (above - *value).abs())
                        };
                        if jumps {
                            self.tape.push(Entry { to: *cell, from, slope, stepped: true, doubtful: true, warning });
                            return false;
                        }
                        let slope = if curved { *before } else { slope };
                        self.tape.push(Entry { to: *cell, from, slope, stepped: true, doubtful: false, warning });
                        return false;
                    }
                    (*gap, *before) = (apart, slope);
                    true
                });
            }
            self.tape.extend(open.into_iter().map(|(to, _, _, slope)| Entry { to, from, slope, stepped: true, doubtful: true, warning }));
        }
    }

    /// Writes how a cell answers to one that it reads. A slope of zero is written too where a jump of that cell
    /// `reaches` this one, as in a product whose other factor is zero and moves: so what is doubtful there comes along.
    fn write(&mut self, entry: Entry, reaches: bool) {
        if reaches || entry.slope != 0.0 || entry.doubtful || entry.warning.is_some() {
            self.tape.push(entry);
        }
    }
}

/// Whether two values of a formula are the same in one of the cells that it fills.
fn same_in(one: &SpillOutcome, other: &SpillOutcome, cell: CellKey) -> bool {
    match (one, other) {
        (SpillOutcome::Scalar(one), SpillOutcome::Scalar(other)) => one.core() == other.core(),
        (SpillOutcome::Fills(one), SpillOutcome::Fills(other)) => one.area() == other.area() && one.value_at(cell).core() == other.value_at(cell).core(),
        (SpillOutcome::Blocked { .. }, SpillOutcome::Blocked { .. }) => true,
        _ => false,
    }
}

/// How many formulas get their slopes in each way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlopeSources {
    pub rules: usize,
    pub sums: usize,
    /// Those that are evaluated again, two or three times for each cell that they read and that moves.
    pub steps: usize,
}

impl SlopeSources {
    pub(super) fn count(&mut self, source: SlopeSource) {
        *match source {
            SlopeSource::Rules => &mut self.rules,
            SlopeSource::Sum => &mut self.sums,
            SlopeSource::Steps => &mut self.steps,
        } += 1;
    }
}

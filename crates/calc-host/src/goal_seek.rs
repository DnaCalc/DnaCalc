//! The scalar search observed in Excel 16.0.20625 (mac1 cases 66–68 and 78).
//! It asks for the value of each trial through a closure: fast-calc works it out beside the workbook, and sheet-calc
//! writes the number in its cell and calculates (docs/design/fast-calc/SPEC.md, 7).

use crate::command::{CellEdit, dispatch_slice};
use crate::history::{Step, Way as HistoryWay, inverse};
use crate::project::{ProjectedValue, ProjectionRequest, project};
use crate::recalc::{HostProgress, calculate};
use crate::session::{DeltaCause, HostSession};
use calc_doc_model::value::{CalcValue, CellKey, GridArea};
use calc_doc_model::{CellInput, FiniteNumber};
use calc_engine::{FastCalc, Obstacle, Survey, Unobserved, WorkBudget};
use calc_fml::Why;
use calc_object_model::AutoError;
use std::collections::BTreeMap;

/// How a search got its values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Beside the workbook, by the formulas between the cells alone.
    FastCalc,
    /// By a calculation for each trial.
    SheetCalc,
    /// By fast-calc until a trial met an obstacle, then from the start by a calculation for each trial.
    BeganFastThenSheet,
}

/// How a search went.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchReport {
    /// How it got its values.
    pub way: Way,
    /// What kept it from fast-calc.
    pub because: Option<Obstacle>,
    /// How many values it tried.
    pub trials: usize,
    /// What was known before it began.
    pub survey: Survey,
}

/// A part of a search that a person can interrupt: as many trials as fit in a moment.
#[derive(Clone, Debug)]
pub struct SearchTurn {
    /// What the goal gave for each trial so far, those of the turns before first; `None` where it wasn't a number.
    pub gave: Vec<Option<f64>>,
    /// The number tried so far that came nearest, with what the goal gave for it.
    pub best: Option<(f64, f64)>,
    pub end: Option<TurnEnd>,
}

/// How a search in turns ended.
#[derive(Clone, Debug)]
pub enum TurnEnd {
    Found,
    NotFound,
    /// Fast-calc can't serve: this search calculates the workbook for each trial ([`HostSession::prepare_goal_seek`]).
    InTheSheet(Obstacle),
}

/// What is sought: the number for `changing` that brings `target` to `goal`.
#[derive(Clone, Copy)]
struct Sought {
    target: CellKey,
    changing: CellKey,
    goal: f64,
    /// The number in the changing cell; `None` where it is empty, which the first trial leaves so.
    start: Option<f64>,
    tolerance: f64,
    iterations: u32,
}

/// Where a search ended, and the value that its last trial had.
struct Ended {
    found: Result<Option<bool>, AutoError>,
    last: Option<f64>,
    /// What the target gave for it.
    gave: Option<f64>,
    trials: usize,
}

impl Sought {
    /// Runs the search with `value`, which gets the number to try, or `None` for the cell as it is.
    fn search<E>(&self, mut value: impl FnMut(Option<f64>) -> Result<Option<f64>, E>, too_large: impl Fn() -> E) -> (Result<Option<bool>, E>, Option<f64>, Option<f64>, usize) {
        let (mut last, mut gave, mut trials) = (self.start, None, 0);
        let found = search(self.start.unwrap_or(0.0), self.goal, self.tolerance, self.iterations, |trial| {
            let trial = if trials == 0 { self.start } else { Some(trial) };
            if trial.is_some_and(|trial| !trial.is_finite()) {
                return Err(too_large());
            }
            (last, trials) = (trial, trials + 1);
            gave = value(trial)?;
            Ok(gave)
        });
        (found, last, gave, trials)
    }

    fn edit(&self, value: Option<f64>) -> CellEdit {
        match value.and_then(FiniteNumber::new) {
            Some(number) => CellEdit::Set { at: self.changing, input: CellInput::Number(number) },
            None => CellEdit::Clear { area: GridArea::cell(self.changing) },
        }
    }
}

fn invalid() -> AutoError {
    AutoError::excel(1004, "Reference isn't valid.")
}

fn refused(why: &str) -> AutoError {
    AutoError::not_modelled(format!("Range.GoalSeek: {why}"), "dc-xki2a")
}

/// What a person reads of an error.
fn told(error: AutoError) -> String {
    match error {
        AutoError::Excel { description, .. } => description,
        AutoError::NotModelled { what, .. } => what,
        error => format!("{error:?}"),
    }
}

fn too_large() -> AutoError {
    refused("trial exceeds the finite number range")
}

/// Why fast-calc can't serve a search.
enum Leaves {
    /// The turn is over.
    Later,
    Obstacle(Obstacle),
    Refused(AutoError),
}

/// What makes a goal seek calculate the workbook for each trial, given what is known of fast-calc for the two cells.
pub fn slower_goal_seek(fast: &FastCalc<'_>, known: &Survey, target: CellKey) -> Option<Obstacle> {
    // Each calculation draws random numbers anew, also those that don't follow from the changing cell. And a goal that
    // reads another workbook is refused where the calculation finds that.
    let stands = |found: &Obstacle| matches!(found.why, Why::Random | Why::LinkedWorkbook);
    known.obstacles.first().cloned().or_else(|| fast.survey(&[], &[target]).remarks.into_iter().find(stands))
}

impl HostSession {
    fn sought(&self, target: CellKey, changing: CellKey, goal: f64) -> Result<Sought, AutoError> {
        let (host, model) = (self.host(), self.host().model());
        if !matches!(model.cell(target), Some(CellInput::Formula(_)))
            || model.definitions().unloaded(changing).is_some()
            || host.spill_owner(changing).is_some()
        {
            return Err(invalid());
        }
        let start = match model.cell(changing) {
            Some(CellInput::Number(number)) => Some(number.get()),
            None => None,
            _ => return Err(invalid()),
        };
        let settings = model.definitions().iteration();
        let (tolerance, iterations) = (settings.max_change(), settings.max_iterations().max(100));
        Ok(Sought { target, changing, goal, start, tolerance, iterations })
    }

    /// The search by fast-calc, or what keeps it from that, with what is known before it.
    fn seek_beside(&self, sought: &Sought) -> Result<(Result<Ended, Obstacle>, Survey), AutoError> {
        let results = [sought.target];
        self.host().with_fast_calc(|fast| {
            let survey = fast.survey(&[sought.changing], &results);
            if let Some(because) = slower_goal_seek(fast, &survey, sought.target) {
                return (Err(because), survey);
            }
            let value = |trial: Option<f64>| {
                let trial = BTreeMap::from([(sought.changing, trial.map_or_else(CalcValue::empty, CalcValue::number))]);
                match fast.trial(trial, &results).remove(0) {
                    Ok(value) => Ok(value.as_number()),
                    Err(met) => Err(Leaves::Obstacle(met)),
                }
            };
            let (found, last, gave, trials) = sought.search(value, || Leaves::Refused(too_large()));
            let found = match found {
                Ok(found) => Ok(found),
                Err(Leaves::Refused(why)) => Err(why),
                Err(Leaves::Obstacle(met)) => return (Err(met), survey),
                Err(Leaves::Later) => unreachable!("this search has no turns"),
            };
            (Ok(Ended { found, last, gave, trials }), survey)
        }).map_err(|why| refused(&why))
    }

    /// Enters a trial value and works out what waits, which is all that follows from the cell even where it held that
    /// value already. What the target gives.
    fn calculate_trial(&mut self, sought: &Sought, value: Option<f64>) -> Result<Option<f64>, AutoError> {
        let mut edits = [sought.edit(value)];
        crate::command::as_displayed(self.host(), &[], &mut edits);
        let host = &mut self.host;
        let base = host.revision();
        dispatch_slice(host, base, &edits).map_err(|why| refused(&why.to_string()))?;
        calculate(host);
        loop {
            match self.advance(WorkBudget::UNLIMITED, &mut Unobserved).0 {
                HostProgress::Failed(why) => return Err(refused(&why.to_string())),
                HostProgress::Waiting { .. } | HostProgress::Cancelled => return Err(refused("the trial calculation did not finish")),
                _ if !self.has_pending_calculation() => break,
                _ => {}
            }
        }
        let page = project(self.host(), &ProjectionRequest { cells: vec![sought.target] }).map_err(|why| refused(&why.to_string()))?;
        match page.cells()[0].value() {
            ProjectedValue::Calculated { value, calculation }
                if !calculation.reads_external_links() && !calculation.held_by_circular_rule() => Ok(value.as_number()),
            _ => Err(refused("the target has no current calculated value")),
        }
    }

    fn seek_in_sheet(&mut self, sought: &Sought) -> Ended {
        let (found, last, gave, trials) = sought.search(|trial| self.calculate_trial(sought, trial), too_large);
        Ended { found, last, gave, trials }
    }

    /// `Range.GoalSeek`. Only the final input belongs to the undo step, and Calculate handlers see the completed search.
    pub(crate) fn goal_seek(&mut self, target: CellKey, changing: CellKey, goal: f64) -> Result<(bool, SearchReport), AutoError> {
        let sought = self.sought(target, changing, goal)?;
        let model = self.host().model().clone();
        let selection = self.selection();
        self.with_deferred_calculation_events(|session| {
            let (beside, survey) = session.seek_beside(&sought)?;
            let (ended, way, because) = match beside {
                Ok(ended) => {
                    let last = session.calculate_trial(&sought, ended.last);
                    session.repeat_deferred_calculation(ended.trials);
                    let same = last.as_ref().is_ok_and(|last| last.map(f64::to_bits) == ended.gave.map(f64::to_bits));
                    debug_assert!(same, "fast-calc gave {:?} and a calculation {last:?}", ended.gave);
                    (Ended { found: last.and(ended.found), ..ended }, Way::FastCalc, None)
                }
                Err(because) => {
                    let way = if survey.obstacles.is_empty() && because.why.prevents() { Way::BeganFastThenSheet } else { Way::SheetCalc };
                    (session.seek_in_sheet(&sought), way, Some(because))
                }
            };
            let host = session.host();
            let (revision, input) = (host.revision(), host.model().cell(changing).cloned());
            let moved = input.as_ref() != model.cell(changing);
            if moved {
                let forward = vec![CellEdit::Set { at: changing, input: input.expect("a trial writes a number") }];
                let inverse = inverse(&model, &HistoryWay::of(host), &forward);
                session.history.record(Step {
                    skin: None,
                    inverse,
                    forward,
                    coordinates: Vec::new(),
                    imported: None,
                    before: selection.clone().into(),
                    after: selection.into(),
                    taken: Default::default(),
                    lost: Vec::new(),
                    rounded: false,
                    links: Vec::new(),
                });
            }
            if revision != model.revision() {
                session.deliver_changes(DeltaCause::Committed { revision }, false);
            }
            match ended.found {
                Ok(Some(found)) => Ok((found, SearchReport { way, because, trials: ended.trials, survey })),
                Ok(None) => Err(invalid()),
                Err(cause) if moved => Err(AutoError::AfterCommit { revision: revision.get(), cause: Box::new(cause) }),
                Err(error) => Err(error),
            }
        })
    }

    /// Plan Data > Goal Seek: the number for `changing` with which the formula in `target` gives `goal`, a number as a
    /// person types it. Nothing is entered until the edit is committed, and nothing at all when no such number was
    /// found. Where fast-calc can't serve, the search runs in a copy of the workbook, or, if macros or add-in functions
    /// stand between the cells, in the workbook itself, whose cell then gets its number back.
    pub fn prepare_goal_seek(&mut self, target: CellKey, goal: &str, changing: CellKey) -> Result<(Vec<CellEdit>, SearchReport), String> {
        let sought = self.sought_by_a_person(target, goal, changing)?;
        let (beside, survey) = self.seek_beside(&sought).map_err(told)?;
        let (ended, way, because) = match beside {
            Ok(ended) => (ended, Way::FastCalc, None),
            Err(because) => {
                let way = if survey.obstacles.is_empty() && because.why.prevents() { Way::BeganFastThenSheet } else { Way::SheetCalc };
                let calls = survey.work.calls > 0 || because.why.is_of_a_user_function();
                let ended = if calls {
                    let unheard = std::mem::replace(&mut self.workbook_events.unheard, crate::events::Unheard::All);
                    let ended = self.seek_in_sheet(&sought);
                    self.host.numbers_as_they_were = true;
                    let back = self.calculate_trial(&sought, sought.start);
                    self.host.numbers_as_they_were = false;
                    self.workbook_events.unheard = unheard;
                    let revision = self.host().revision();
                    self.deliver_changes(DeltaCause::Committed { revision }, false);
                    if ended.found.is_ok() {
                        back.map_err(told)?;
                    }
                    ended
                } else {
                    self.for_staged_edits(self.host().model().clone()).seek_in_sheet(&sought)
                };
                (ended, way, Some(because))
            }
        };
        match ended.found.map_err(told)? {
            Some(true) => {}
            Some(false) => {
                let cell = crate::chart::cell_a1(target);
                return Err(format!("Goal Seeking with Cell {cell} may not have found a solution."));
            }
            None => return Err("Reference isn't valid.".into()),
        }
        Ok((self.entered(&sought, ended.last), SearchReport { way, because, trials: ended.trials, survey }))
    }

    /// The edit that enters `found`, which a search in turns has found or a person was content with.
    pub fn prepare_found(&self, target: CellKey, goal: &str, changing: CellKey, found: f64) -> Result<Vec<CellEdit>, String> {
        let sought = self.sought_by_a_person(target, goal, changing)?;
        if !found.is_finite() {
            return Err("Enter a number for the value to reach.".into());
        }
        Ok(self.entered(&sought, Some(found)))
    }

    /// The edit that gives the changing cell the number `found`; none when it holds that already. With precision as
    /// displayed a trial is rounded as an entry is, so a cell that holds more than it shows gets what was tried.
    fn entered(&self, sought: &Sought, found: Option<f64>) -> Vec<CellEdit> {
        let mut edits = vec![sought.edit(found)];
        crate::command::as_displayed(self.host(), &[], &mut edits);
        let holds = match &edits[0] {
            CellEdit::Set { input: CellInput::Number(number), .. } => Some(number.get()),
            _ => None,
        };
        if holds == sought.start { Vec::new() } else { edits }
    }

    /// The same search as [`Self::prepare_goal_seek`], in turns: `gave` is what the turns before have returned, and this one
    /// goes on while `more` says so, with at least one trial. Nothing in the workbook changes, so a search is stopped
    /// by not asking again. The search is the same each time, because every next trial follows from the values before it.
    pub fn goal_seek_turn(
        &self,
        target: CellKey,
        goal: &str,
        changing: CellKey,
        mut gave: Vec<Option<f64>>,
        mut more: impl FnMut() -> bool,
    ) -> Result<SearchTurn, String> {
        let sought = self.sought_by_a_person(target, goal, changing)?;
        let known = gave.len();
        let results = [target];
        self.host().with_fast_calc(|fast| {
            if known == 0 && let Some(because) = slower_goal_seek(fast, &fast.survey(&[changing], &results), target) {
                return Ok(SearchTurn { gave, best: None, end: Some(TurnEnd::InTheSheet(because)) });
            }
            let (mut made, mut best) = (0, None::<(f64, f64)>);
            let value = |trial: Option<f64>| {
                let value = if made < known {
                    gave[made]
                } else {
                    if made > known && !more() {
                        return Err(Leaves::Later);
                    }
                    let changed = BTreeMap::from([(changing, trial.map_or_else(CalcValue::empty, CalcValue::number))]);
                    let value = fast.trial(changed, &results).remove(0).map_err(Leaves::Obstacle)?.as_number();
                    gave.push(value);
                    value
                };
                made += 1;
                if let (Some(trial), Some(value)) = (trial, value)
                    && best.is_none_or(|(_, before)| (value - sought.goal).abs() < (before - sought.goal).abs())
                {
                    best = Some((trial, value));
                }
                Ok(value)
            };
            let (found, ..) = sought.search(value, || Leaves::Refused(too_large()));
            let end = match found {
                Ok(Some(true)) => Some(TurnEnd::Found),
                Ok(Some(false)) => Some(TurnEnd::NotFound),
                Ok(None) => return Err("Reference isn't valid.".into()),
                Err(Leaves::Later) => None,
                Err(Leaves::Obstacle(met)) => Some(TurnEnd::InTheSheet(met)),
                Err(Leaves::Refused(why)) => return Err(told(why)),
            };
            Ok(SearchTurn { gave, best, end })
        })?
    }

    fn sought_by_a_person(&self, target: CellKey, goal: &str, changing: CellKey) -> Result<Sought, String> {
        let goal = match crate::entry::interpret_entry_in(goal, Some(&self.host().entry_environment())) {
            Ok(Some(CellInput::Number(goal))) => goal.get(),
            _ => return Err("Enter a number for the value to reach.".into()),
        };
        if !matches!(self.host().model().cell(target), Some(CellInput::Formula(_))) {
            return Err("Cell must contain a formula.".into());
        }
        if !matches!(self.host().model().cell(changing), None | Some(CellInput::Number(_))) {
            return Err("Cell must contain a value.".into());
        }
        self.sought(target, changing, goal).map_err(told)
    }
}

#[derive(Clone, Copy)]
struct Trial {
    input: f64,
    result: f64,
}

impl Trial {
    fn distance(self, goal: f64) -> f64 {
        (self.result - goal).abs()
    }

    fn improves(self, best: Self, goal: f64) -> bool {
        // Compare outputs directly on one side of the goal. The subtraction can otherwise
        // erase a representable improvement, as in the reciprocal traces near a plateau.
        if self.result >= goal && best.result >= goal {
            self.result < best.result
        } else if self.result <= goal && best.result <= goal {
            self.result > best.result
        } else {
            self.distance(goal) < best.distance(goal)
        }
    }

    fn secant(self, other: Self, goal: f64) -> f64 {
        -(self.result - goal) * (self.input - other.input) / (self.result - other.result)
    }
}

enum Offsets {
    FromStart,
    AfterWorseTrial,
    FromEqualCrossing,
}

struct Fallback {
    kind: Offsets,
    step: f64,
    next: i32,
}

impl Fallback {
    fn new(kind: Offsets, step: f64) -> Self {
        Self {
            kind,
            step,
            next: 0,
        }
    }

    fn advance(&mut self) -> f64 {
        let index = self.next;
        self.next += 1;
        let (exponent, sign) = match self.kind {
            Offsets::FromStart => {
                // Try opposite signs in pairs. Interleave longer and shorter steps, and
                // reverse which sign goes first after every two pairs.
                let pair = index / 2;
                let exponent = if pair % 2 == 1 {
                    (pair + 1) / 2
                } else {
                    -pair / 2
                };
                let positive_first = matches!(pair % 4, 0 | 1);
                (
                    exponent,
                    if positive_first == (index % 2 == 0) {
                        1.0
                    } else {
                        -1.0
                    },
                )
            }
            Offsets::AfterWorseTrial if index < 3 => (-index - 1, 1.0),
            Offsets::AfterWorseTrial => {
                // Test three shorter steps first. Then alternate four longer and four shorter.
                let run = (index - 3) / 8 * 4;
                let position = (index - 3) % 8;
                (
                    if position < 4 {
                        run + position + 1
                    } else {
                        -run - position
                    },
                    1.0,
                )
            }
            Offsets::FromEqualCrossing => {
                let run = index / 8 * 4;
                let position = index % 8;
                (
                    if position < 4 {
                        -run - position - 1
                    } else {
                        run + position - 4
                    },
                    1.0,
                )
            }
        };
        sign * self.step * 2.0_f64.powi(exponent)
    }
}

/// Try the starting point and then at most `iterations` more points. When the search fails,
/// the caller keeps the final trial, including its calculation.
pub(crate) fn search<E>(
    start: f64,
    goal: f64,
    tolerance: f64,
    iterations: u32,
    mut evaluate: impl FnMut(f64) -> Result<Option<f64>, E>,
) -> Result<Option<bool>, E> {
    let Some(result) = evaluate(start)? else {
        return Ok(None);
    };
    let mut best = Trial {
        input: start,
        result,
    };
    if best.distance(goal) < tolerance {
        return Ok(Some(true));
    }
    let first_step = if start == 0.0 { 0.01 } else { start * 0.01 };
    let mut fallback = Fallback::new(Offsets::FromStart, first_step);
    let mut offset = fallback.advance();
    let mut rejected = Some(fallback);
    let mut crossing = None;
    let mut first_improvement = true;
    for _ in 0..iterations {
        let input = best.input + offset;
        if let Some(result) = evaluate(input)? {
            let trial = Trial { input, result };
            if trial.distance(goal) < tolerance {
                return Ok(Some(true));
            }
            if trial.improves(best, goal) {
                let step = trial.input - best.input;
                let limit = if first_improvement {
                    10.0 * step
                } else {
                    2.0 * step
                };
                first_improvement = false;
                // Use the remote end of a crossing once, without the step cap.
                offset = if let Some(other) = crossing.take() {
                    trial.secant(other, goal)
                } else {
                    let secant = trial.secant(best, goal);
                    if !secant.is_finite() || secant.abs() > limit.abs() {
                        limit
                    } else {
                        secant
                    }
                };
                best = trial;
                rejected = None;
                continue;
            }
            let crosses = (trial.result > goal) != (best.result > goal);
            if crosses
                && !matches!(
                    rejected,
                    Some(Fallback {
                        kind: Offsets::FromEqualCrossing,
                        ..
                    })
                )
            {
                if matches!(
                    rejected,
                    Some(Fallback {
                        kind: Offsets::FromStart,
                        ..
                    })
                ) && trial.distance(goal) == best.distance(goal)
                {
                    let mut fallback =
                        Fallback::new(Offsets::FromEqualCrossing, best.input - input);
                    best = trial;
                    offset = fallback.advance();
                    rejected = Some(fallback);
                } else {
                    offset = best.secant(trial, goal);
                    crossing = Some(trial);
                    rejected = None;
                    first_improvement = false;
                }
                continue;
            }
        }
        offset = rejected
            .get_or_insert_with(|| Fallback::new(Offsets::AfterWorseTrial, offset))
            .advance();
        crossing = None;
    }
    Ok(Some(false))
}

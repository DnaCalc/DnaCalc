//! The workbook's side of the Solver (docs/design/fast-calc/SOLVER.md): the set-up that Excel keeps in hidden names of the
//! worksheet, and its solution by calc-solver with values and slopes from fast-calc. The library sees numbers only. What
//! they belong to, and why something can't be solved, is known here.

use crate::{HostState, chart};
use calc_doc_model::{DefinedName, NameScope};
use calc_engine::{Domain, FastCalc, Input, Slope};
use calc_fml::reference::TextReference;
use calc_solver::{Constraint, End, Linear, Model, Options, Problem, Term, Variable, solve};
use calc_value::{CalcValue, CellKey, SheetId};
use std::collections::BTreeMap;
use std::time::Duration;

pub use calc_solver::{Aim, Relation};

/// More cells than this in one reference are a mistake.
const MOST_CELLS: u64 = 20_000;
/// What Excel stores for an option without a limit.
const NO_LIMIT: f64 = 2_147_483_647.0;

/// A worksheet's set-up, as its names `solver_*` hold it.
#[derive(Clone, Debug, PartialEq)]
pub struct SolverSetUp {
    /// The worksheet that has it.
    pub sheet: SheetId,
    /// The cell that matters, and what it should become. `None` asks only for a point that meets the constraints.
    pub objective: Option<(CellKey, Aim)>,
    /// Row by row, one area after another.
    pub changing: Vec<CellKey>,
    /// Those that count, without deleted ones.
    pub constraints: Vec<SolverConstraint>,
    /// The method that the set-up names.
    pub method: SolverMethod,
    /// A changing cell without a lower limit of its own doesn't go below 0.
    pub not_negative: bool,
    /// By how much a constraint may be missed.
    pub precision: f64,
    /// How long a search may take, in seconds.
    pub seconds: Option<f64>,
}

/// What has to hold for some cells.
#[derive(Clone, Debug, PartialEq)]
pub struct SolverConstraint {
    /// The cells, row by row.
    pub left: Vec<CellKey>,
    /// What each of them must do.
    pub must: SolverMust,
}

/// What a constraint asks of the cells on its left.
#[derive(Clone, Debug, PartialEq)]
pub enum SolverMust {
    /// Compare so with the right side.
    Compare(Relation, SolverRight),
    /// Be a whole number.
    BeWhole,
    /// 0 or 1.
    BeYesOrNo,
    /// Be the whole numbers from 1 to their count, each once.
    BeAllDifferent,
}

/// The right side of a comparison.
#[derive(Clone, Debug, PartialEq)]
pub enum SolverRight {
    /// The same number for all.
    Number(f64),
    /// One cell for all, or as many as on the left.
    Cells(Vec<CellKey>),
    /// A formula, without its `=`.
    Formula(String),
}

/// Excel's three methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolverMethod {
    /// GRG, for smooth models.
    Smooth,
    /// The simplex method.
    Linear,
    /// A population of points, for everything else.
    Evolutionary,
}

/// What a search found. Nothing is written in the workbook.
#[derive(Clone, Debug, PartialEq)]
pub struct SolverAnswer {
    /// How the search ended.
    pub end: SolverEnd,
    /// Values for the changing cells, in their order. Empty if there is no point to show.
    pub values: Vec<f64>,
    /// What the objective's formula gives for them.
    pub objective: Option<f64>,
}

/// How a search ended.
#[derive(Clone, Debug, PartialEq)]
pub enum SolverEnd {
    /// There is no better point, and the workbook's formulas confirm this one.
    Solved,
    /// The best point misses a constraint by more than the precision.
    Missed,
    /// No point meets all constraints.
    Infeasible,
    /// The objective gets better without end.
    Unbounded,
    /// The time ran out.
    Limit,
    /// The search was stopped.
    Stopped,
    /// This cell's formula isn't linear, or the engine can't tell that it is. Other methods aren't built yet.
    NotLinear(CellKey),
    /// The arithmetic failed, with the method's own words for it.
    Failed(String),
}

impl HostState {
    /// The set-up of a worksheet. `None` if it has none, and a sentence if it can't be read.
    pub fn solver_set_up(&self, sheet: SheetId) -> Result<Option<SolverSetUp>, String> {
        let stored = Stored { host: self, sheet, names: names(self.defined_names(), sheet) };
        let Some(changing) = stored.text("adj") else { return Ok(None) };
        let changing = stored.cells(changing)?;
        let objective = match stored.text("opt") {
            Some(text) => {
                let [cell] = stored.cells(text)?[..] else { return Err("The objective must be a single cell.".into()) };
                let aim = match stored.number("typ") {
                    Some(1.0) => Aim::Maximize,
                    Some(2.0) => Aim::Minimize,
                    Some(3.0) => Aim::Reach(stored.number("val").ok_or("The value to reach isn't a number.")?),
                    _ => return Err("The set-up doesn't say whether its objective is to be largest, smallest or a value.".into()),
                };
                Some((cell, aim))
            }
            None => None,
        };
        // Excel leaves deleted constraints in the names after the last one that counts.
        let count = match stored.text("num") {
            Some(_) => stored.number("num").ok_or("The number of constraints in the set-up isn't a number.")?,
            None => 0.0,
        };
        let constraints = (1..=count as u32).map(|place| stored.constraint(place)).collect::<Result<_, _>>()?;
        let method = match stored.number("eng") {
            Some(2.0) => SolverMethod::Linear,
            Some(3.0) => SolverMethod::Evolutionary,
            // Before Excel 2010 there was no such name, and "Assume Linear Model" chose between the other two.
            None if stored.number("lin") == Some(1.0) => SolverMethod::Linear,
            _ => SolverMethod::Smooth,
        };
        Ok(Some(SolverSetUp {
            sheet,
            objective,
            changing,
            constraints,
            method,
            not_negative: stored.number("neg") == Some(1.0),
            precision: stored.number("pre").filter(|part| (0.0..1.0).contains(part)).unwrap_or(1e-6),
            seconds: stored.number("tim").filter(|seconds| *seconds > 0.0 && *seconds < NO_LIMIT),
        }))
    }

    /// Solves a set-up whose formulas are linear, whatever method it names: no method finds a better point. `goes_on` is
    /// asked several times a second, and `false` ends the search. An error is a sentence on what the set-up can't have.
    pub fn solve(&self, set_up: &SolverSetUp, goes_on: &mut dyn FnMut() -> bool) -> Result<SolverAnswer, String> {
        let asked = Asked::new(set_up)?;
        let options = Options { tolerance: set_up.precision, time: set_up.seconds.map(Duration::from_secs_f64), branches: None };
        let outcome = self.with_fast_calc(|fast| {
            let mut model = OnFastCalc { fast, changing: &set_up.changing, results: &asked.results, goes_on };
            solve(&asked.problem, &mut model, &options)
        })?;
        let (values, results) = outcome.best.map_or_else(Default::default, |best| (best.at, best.results));
        Ok(SolverAnswer {
            end: match outcome.end {
                End::Solved => SolverEnd::Solved,
                End::Missed => SolverEnd::Missed,
                End::Infeasible => SolverEnd::Infeasible,
                End::Unbounded => SolverEnd::Unbounded,
                End::NotLinear(result) => SolverEnd::NotLinear(asked.results[result]),
                End::Limit => SolverEnd::Limit,
                End::Stopped => SolverEnd::Stopped,
                End::Failed(words) => SolverEnd::Failed(words),
            },
            values,
            objective: set_up.objective.and_then(|_| results.first().copied().flatten()),
        })
    }
}

/// The names of one worksheet's set-up, without `solver_`.
fn names(all: &[DefinedName], sheet: SheetId) -> BTreeMap<String, &str> {
    (all.iter().filter(|name| name.scope == NameScope::Sheet(sheet)))
        .filter_map(|name| Some((name.name.to_ascii_lowercase().strip_prefix("solver_")?.to_owned(), name.formula.trim_start_matches('=').trim())))
        .collect()
}

struct Stored<'h> {
    host: &'h HostState,
    sheet: SheetId,
    names: BTreeMap<String, &'h str>,
}

impl Stored<'_> {
    fn text(&self, name: &str) -> Option<&str> {
        self.names.get(name).copied().filter(|text| !text.is_empty())
    }

    fn number(&self, name: &str) -> Option<f64> {
        self.text(name)?.parse().ok().filter(|number: &f64| number.is_finite())
    }

    /// The cells of a reference with one or more areas.
    fn cells(&self, text: &str) -> Result<Vec<CellKey>, String> {
        let at = CellKey::new(self.sheet, 1, 1).map_err(|error| error.to_string())?;
        let mut quoted = false;
        let areas = text.split(|letter| {
            quoted ^= letter == '\'';
            letter == ',' && !quoted
        });
        let mut cells = Vec::new();
        for area in areas {
            let TextReference::Area(area) = self.host.resolve_reference_text(at, area.trim()) else {
                return Err(if text.contains("#REF!") {
                    "The set-up refers to cells that were deleted.".into()
                } else {
                    format!("The set-up has {text} where cells are needed.")
                });
            };
            if area.cell_count() > MOST_CELLS {
                return Err(format!("The set-up refers to too many cells: {text}."));
            }
            let (first, last) = (area.first(), area.last());
            for row in first.row()..=last.row() {
                cells.extend((first.column()..=last.column()).filter_map(|column| CellKey::new(area.sheet(), row, column).ok()));
            }
        }
        Ok(cells)
    }

    fn constraint(&self, place: u32) -> Result<SolverConstraint, String> {
        let part = |name: &str| self.text(&format!("{name}{place}")).ok_or_else(|| format!("Constraint {place} of the set-up isn't complete."));
        let compare = |relation| {
            let text = part("rhs")?;
            // A share such as 20% is stored as it was typed.
            let number = text.parse().ok().or_else(|| Some(text.strip_suffix('%')?.parse::<f64>().ok()? / 100.0)).filter(|number| number.is_finite());
            Ok::<_, String>(SolverMust::Compare(
                relation,
                match number {
                    Some(number) => SolverRight::Number(number),
                    None => match self.cells(text) {
                        Ok(cells) => SolverRight::Cells(cells),
                        Err(words) if text.contains("#REF!") => return Err(words),
                        Err(_) => SolverRight::Formula(text.into()),
                    },
                },
            ))
        };
        let must = match part("rel")? {
            "1" => compare(Relation::AtMost)?,
            "2" => compare(Relation::Equal)?,
            "3" => compare(Relation::AtLeast)?,
            "4" => SolverMust::BeWhole,
            "5" => SolverMust::BeYesOrNo,
            "6" => SolverMust::BeAllDifferent,
            _ => return Err(format!("Constraint {place} of the set-up is of an unknown kind.")),
        };
        Ok(SolverConstraint { left: self.cells(part("lhs")?)?, must })
    }
}

/// A set-up in the library's terms, with the cells that its results stand for. The objective is the first.
struct Asked {
    problem: Problem,
    results: Vec<CellKey>,
}

impl Asked {
    fn new(set_up: &SolverSetUp) -> Result<Self, String> {
        let places: BTreeMap<_, _> = set_up.changing.iter().enumerate().map(|(place, cell)| (*cell, place)).collect();
        if places.len() != set_up.changing.len() {
            return Err("A changing cell is named twice.".into());
        }
        let mut results: Vec<_> = set_up.objective.iter().map(|(cell, _)| *cell).collect();
        let mut variables = vec![Variable { from: f64::NEG_INFINITY, to: f64::INFINITY, whole: false }; places.len()];
        let mut constraints = Vec::new();
        for SolverConstraint { left, must } in &set_up.constraints {
            let (relation, right) = match must {
                SolverMust::Compare(relation, right) => (*relation, right),
                SolverMust::BeAllDifferent => return Err("The Solver can't yet keep cells all different.".into()),
                SolverMust::BeWhole | SolverMust::BeYesOrNo => {
                    for cell in left {
                        let Some(place) = places.get(cell) else {
                            return Err(format!("{} must be a whole number, but it isn't a changing cell.", chart::cell_a1(*cell)));
                        };
                        let variable = &mut variables[*place];
                        variable.whole = true;
                        if *must == SolverMust::BeYesOrNo {
                            (variable.from, variable.to) = (variable.from.max(0.0), variable.to.min(1.0));
                        }
                    }
                    continue;
                }
            };
            let mut term = |cell: CellKey| match places.get(&cell) {
                Some(place) => Term::Variable(*place),
                None => Term::Result(results.iter().position(|known| *known == cell).unwrap_or_else(|| {
                    results.push(cell);
                    results.len() - 1
                })),
            };
            for (place, cell) in left.iter().enumerate() {
                let right = match right {
                    SolverRight::Number(number) => Term::Number(*number),
                    SolverRight::Cells(cells) if cells.len() == 1 => term(cells[0]),
                    SolverRight::Cells(cells) if cells.len() == left.len() => term(cells[place]),
                    SolverRight::Cells(_) => return Err("The two sides of a constraint have different numbers of cells.".into()),
                    SolverRight::Formula(text) => return Err(format!("The Solver can't yet use a formula as a limit: {text}. Put it in a cell.")),
                };
                constraints.push(Constraint { left: term(*cell), is: relation, right });
            }
        }
        if set_up.not_negative {
            // A lower limit is one that compares the changing cell itself. One on a formula with its value isn't (Excel).
            let limited = |place| constraints.iter().any(|one| one.left == Term::Variable(place) && one.is != Relation::AtMost);
            for (place, variable) in variables.iter_mut().enumerate() {
                if variable.from == f64::NEG_INFINITY && !limited(place) {
                    variable.from = 0.0;
                }
            }
        }
        let objective = set_up.objective.map(|(_, aim)| (0, aim));
        Ok(Self { problem: Problem { variables, objective, constraints }, results })
    }
}

struct OnFastCalc<'s, 'f> {
    fast: &'s FastCalc<'f>,
    changing: &'s [CellKey],
    results: &'s [CellKey],
    goes_on: &'s mut dyn FnMut() -> bool,
}

impl Model for OnFastCalc<'_, '_> {
    fn trial(&mut self, at: &[f64]) -> Vec<Option<f64>> {
        let changed = self.changing.iter().copied().zip(at.iter().map(|number| CalcValue::number(*number))).collect();
        self.fast.trial(changed, self.results).iter().map(|value| value.as_ref().ok()?.as_number()).collect()
    }

    /// The slopes at zero, where the value of a linear formula is its constant.
    fn linear(&mut self) -> Vec<Option<Linear>> {
        let inputs: Vec<_> = self.changing.iter().map(|cell| Input { cell: *cell, may_be: Domain::Number }).collect();
        let zero = vec![CalcValue::number(0.0); inputs.len()];
        let point = self.fast.point(&inputs, &zero, self.results);
        let line = |result: usize| {
            if !point.is_linear(result) {
                return None;
            }
            let constant = point.value(result).as_ref().ok()?.as_number()?;
            let slope = |slope| match slope {
                Slope::By { slope, .. } => Some(slope),
                _ => None,
            };
            let only: Vec<f64> = (0..self.results.len()).map(|other| if other == result { 1.0 } else { 0.0 }).collect();
            let by = point.backward(&only).into_iter().map(slope).collect::<Option<_>>()?;
            Some(Linear { by, constant })
        };
        (0..self.results.len()).map(line).collect()
    }

    fn goes_on(&mut self) -> bool {
        (self.goes_on)()
    }
}

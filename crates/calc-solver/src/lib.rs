//! Finds the numbers that make a result as small or as large as possible, or bring it to a value, within limits
//! (docs/design/fast-calc/SOLVER.md).
//!
//! The library knows no cell and no workbook. Variables and results are numbers with a place in a list, and [`Model`] is
//! all it asks of whoever has the formulas. A method that needs more from a model brings its own question to that trait.

mod linear;

use std::time::Duration;

/// What is sought.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub variables: Vec<Variable>,
    /// Which result matters, and how. `None` asks for any point that meets the constraints.
    pub objective: Option<(usize, Aim)>,
    pub constraints: Vec<Constraint>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    Minimize,
    Maximize,
    Reach(f64),
}

/// A number to be found. A side without a limit is infinite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Variable {
    pub from: f64,
    pub to: f64,
    pub whole: bool,
}

/// `left` compared with `right`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constraint {
    pub left: Term,
    pub is: Relation,
    pub right: Term,
}

/// One side of a constraint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Term {
    Variable(usize),
    Result(usize),
    Number(f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    AtMost,
    Equal,
    AtLeast,
}

/// What can be asked about the formulas.
pub trait Model {
    /// The results at one point. `None` for one that is an error or no number.
    fn trial(&mut self, at: &[f64]) -> Vec<Option<f64>>;

    /// For each result how it follows from the variables, or `None` if it isn't linear everywhere.
    fn linear(&mut self) -> Vec<Option<Linear>>;

    /// Asked several times a second. `false` ends the search with the best point so far.
    fn goes_on(&mut self) -> bool {
        true
    }
}

/// `constant` and the sum of `by` times the variables.
#[derive(Clone, Debug, PartialEq)]
pub struct Linear {
    pub by: Vec<f64>,
    pub constant: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// By how much a constraint may be missed, as a part of its right side, or of 1 if that is smaller.
    pub tolerance: f64,
    /// How long to search.
    pub time: Option<Duration>,
    /// How many branches to try for whole numbers.
    pub branches: Option<u64>,
}

impl Default for Options {
    fn default() -> Self {
        Self { tolerance: 1e-6, time: None, branches: None }
    }
}

/// How a search ended, and the best point it found.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub end: End,
    /// Given whenever there is a point, also if the search was stopped or the point misses a constraint.
    pub best: Option<Best>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum End {
    /// No better point exists, up to the tolerance, and the model's own results confirm it.
    Solved,
    /// The model's own results miss a constraint, or the value to reach, by more than the tolerance.
    Missed,
    /// No point meets all constraints.
    Infeasible,
    /// The objective gets better without end.
    Unbounded,
    /// This result doesn't follow from the variables in a linear way. No other method is built yet.
    NotLinear(usize),
    /// The time or the number of branches ran out.
    Limit,
    /// [`Model::goes_on`] said so.
    Stopped,
    /// The arithmetic failed, with the method's own words for it.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Best {
    pub at: Vec<f64>,
    /// The model's results there.
    pub results: Vec<Option<f64>>,
    /// By how much each constraint is missed there. 0 if it is met, infinite if a side is no number.
    pub misses: Vec<f64>,
}

/// Solves a problem whose results are all linear. Panics if the problem names a variable or result that isn't there.
pub fn solve(problem: &Problem, model: &mut dyn Model, options: &Options) -> Outcome {
    linear::solve(problem, model, options)
}

impl Problem {
    /// The point with the model's results, and whether it is within the tolerance everywhere.
    fn tried(&self, at: Vec<f64>, model: &mut dyn Model, tolerance: f64) -> (Best, bool) {
        let results = model.trial(&at);
        let value = |term| match term {
            Term::Variable(variable) => Some(at[variable]),
            Term::Result(result) => results[result],
            Term::Number(number) => Some(number),
        };
        let mut met = at.iter().zip(&self.variables).all(|(at, variable)| {
            let off = (variable.from - at).max(at - variable.to);
            off <= tolerance * at.abs().max(1.0) && (!variable.whole || at.fract() == 0.0)
        });
        let misses = (self.constraints.iter())
            .map(|constraint| {
                let (Some(left), Some(right)) = (value(constraint.left), value(constraint.right)) else {
                    met = false;
                    return f64::INFINITY;
                };
                let miss = match constraint.is {
                    Relation::AtMost => left - right,
                    Relation::Equal => (left - right).abs(),
                    Relation::AtLeast => right - left,
                }
                .max(0.0);
                met &= miss <= tolerance * right.abs().max(1.0);
                miss
            })
            .collect();
        if let Some((objective, aim)) = self.objective {
            met &= match (results[objective], aim) {
                (Some(value), Aim::Reach(goal)) => (value - goal).abs() <= tolerance * goal.abs().max(1.0),
                (value, _) => value.is_some(),
            };
        }
        (Best { at, results, misses }, met)
    }
}

//! Linear models, also with whole numbers. The simplex method and the branching are microlp's. The rows come from the
//! model, and the answer is tried in the model again.

use crate::{Aim, Constraint, End, Linear, Model, Options, Outcome, Problem, Relation, Term};
use microlp::{ComparisonOp, Error, OptimizationDirection, ResumeOptions, SolveOptions, SolveOutcome, TerminationReason};
use std::time::Duration;

/// From here on microlp takes a limit for none.
const AS_GOOD_AS_INFINITE: f64 = 4_503_599_627_370_496.0;
/// How long the search runs between two questions whether it goes on.
const TURN: Duration = Duration::from_millis(100);

pub(crate) fn solve(problem: &Problem, model: &mut dyn Model, options: &Options) -> Outcome {
    let without = |end| Outcome { end, best: None };
    let mut lines = Vec::new();
    for (result, line) in model.linear().into_iter().enumerate() {
        match line {
            Some(line) => lines.push(line),
            None => return without(End::NotLinear(result)),
        }
    }
    let rows = match Rows::new(problem, &lines, options.tolerance) {
        Some(rows) => rows,
        None => return without(End::Infeasible),
    };
    let found = match rows.search(model, options, true) {
        // Nothing can confirm these two answers, so they are asked for again in another way.
        Err(first @ (End::Infeasible | End::Unbounded)) => match rows.search(model, options, false) {
            Err(second) if first == second => return without(first),
            Ok(found) => Ok(found),
            Err(End::Infeasible | End::Unbounded) => return without(End::Failed("infeasible or unbounded".into())),
            Err(other) => return without(other),
        },
        other => other,
    };
    let (at, end) = match found {
        Ok(found) => found,
        Err(end) => return without(end),
    };
    let Some(at) = at else { return without(end) };
    let (best, met) = problem.tried(at, model, options.tolerance);
    Outcome { end: if end == End::Solved && !met { End::Missed } else { end }, best: Some(best) }
}

/// Terms by variable, the relation, and the number on the right.
type Row = (Vec<(usize, f64)>, ComparisonOp, f64);

/// A linear problem in the variables alone.
struct Rows {
    /// Lower limit, upper limit, whole.
    variables: Vec<(f64, f64, bool)>,
    direction: OptimizationDirection,
    objective: Vec<f64>,
    rows: Vec<Row>,
}

impl Rows {
    /// `None` if a constraint without a variable, or two limits of a variable, can't be met.
    fn new(problem: &Problem, lines: &[Linear], tolerance: f64) -> Option<Self> {
        let count = problem.variables.len();
        let mut limits: Vec<_> = problem.variables.iter().map(|one| (one.from, one.to, one.whole)).collect();
        let mut all = problem.constraints.clone();
        let (direction, objective) = match problem.objective {
            Some((result, Aim::Minimize)) => (OptimizationDirection::Minimize, lines[result].by.clone()),
            Some((result, Aim::Maximize)) => (OptimizationDirection::Maximize, lines[result].by.clone()),
            Some((result, Aim::Reach(goal))) => {
                all.push(Constraint { left: Term::Result(result), is: Relation::Equal, right: Term::Number(goal) });
                (OptimizationDirection::Minimize, vec![0.0; count])
            }
            None => (OptimizationDirection::Minimize, vec![0.0; count]),
        };
        let mut rows = Vec::new();
        for constraint in all {
            // All that moves goes to the left, the rest to the right.
            let (mut by, mut right) = (vec![0.0; count], 0.0);
            for (term, sign) in [(constraint.left, 1.0), (constraint.right, -1.0)] {
                match term {
                    Term::Variable(variable) => by[variable] += sign,
                    Term::Number(number) => right -= sign * number,
                    Term::Result(result) => {
                        by.iter_mut().zip(&lines[result].by).for_each(|(sum, by)| *sum += sign * by);
                        right -= sign * lines[result].constant;
                    }
                }
            }
            let by: Vec<_> = by.into_iter().enumerate().filter(|(_, by)| *by != 0.0).collect();
            let is = match constraint.is {
                Relation::AtMost => ComparisonOp::Le,
                Relation::Equal => ComparisonOp::Eq,
                Relation::AtLeast => ComparisonOp::Ge,
            };
            // A limit on one variable belongs to that variable: whole numbers are searched much faster between limits.
            if let [(variable, 1.0)] = by[..] {
                let limits = &mut limits[variable];
                if constraint.is != Relation::AtMost {
                    limits.0 = limits.0.max(right);
                }
                if constraint.is != Relation::AtLeast {
                    limits.1 = limits.1.min(right);
                }
            } else {
                rows.push((by, is, right));
            }
        }
        for (variable, limits) in limits.iter_mut().enumerate() {
            if limits.0 > limits.1 {
                if limits.0 - limits.1 > tolerance * limits.1.abs().max(1.0) {
                    return None;
                }
                limits.0 = limits.1;
            }
            for (limit, is, none) in [
                (&mut limits.0, ComparisonOp::Ge, f64::NEG_INFINITY),
                (&mut limits.1, ComparisonOp::Le, f64::INFINITY),
            ] {
                if limit.is_finite() && limit.abs() >= AS_GOOD_AS_INFINITE {
                    rows.push((vec![(variable, 1.0)], is, *limit));
                    *limit = none;
                }
            }
        }
        Some(Self { variables: limits, direction, objective, rows })
    }

    /// The best point, and how the search ended. In turns, so that the model can stop it.
    fn search(&self, model: &mut dyn Model, options: &Options, presolve: bool) -> Result<(Option<Vec<f64>>, End), End> {
        let mut problem = microlp::Problem::new(self.direction);
        let handles: Vec<_> = (self.variables.iter().zip(&self.objective))
            .map(|(&(from, to, whole), by)| match whole {
                true => problem.add_integer_var(*by, (from, to)),
                false => problem.add_var(*by, (from, to)),
            })
            .collect();
        for (by, is, right) in &self.rows {
            let by: Vec<_> = by.iter().map(|(variable, by)| (handles[*variable], *by)).collect();
            problem.add_constraint(by, *is, *right);
        }
        let failed = |error| match error {
            Error::Infeasible => End::Infeasible,
            Error::Unbounded => End::Unbounded,
            error => End::Failed(error.to_string()),
        };
        let (mut time, mut branches) = (options.time, options.branches);
        let turn = |time: Option<Duration>| time.map_or(TURN, |left| left.min(TURN));
        let mut first = SolveOptions::default();
        (first.presolve, first.int_tol) = (presolve, 0.0);
        (first.time_limit, first.node_limit) = (Some(turn(time)), branches);
        let mut found = problem.solve_with(first).map_err(failed)?;
        let end = loop {
            match found.termination_reason() {
                TerminationReason::ProvenOptimal => break End::Solved,
                TerminationReason::TimeLimit => {}
                TerminationReason::NodeLimit => break End::Limit,
                other => break End::Failed(format!("{other:?}")),
            }
            time = time.map(|left| left.saturating_sub(turn(time)));
            if time == Some(Duration::ZERO) {
                break End::Limit;
            }
            if !model.goes_on() {
                break End::Stopped;
            }
            branches = options.branches.map(|all| all.saturating_sub(found.stats().nodes_solved));
            let mut next = ResumeOptions::default();
            (next.time_limit, next.node_limit) = (Some(turn(time)), branches);
            found = found.resume_with(next).map_err(failed)?;
        };
        let at = match found {
            SolveOutcome::Solution(solution) => Some(
                (handles.iter().zip(&self.variables))
                    .map(|(handle, &(from, to, whole))| {
                        let value = solution.var_value(*handle);
                        // The method may pass a limit in the last digits.
                        (if whole { value.round() } else { value }).clamp(from, to)
                    })
                    .collect(),
            ),
            SolveOutcome::Interrupted(_) => None,
        };
        Ok((at, end))
    }
}

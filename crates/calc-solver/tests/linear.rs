//! Linear models: known answers, and many small ones against a judge that tries every corner or every whole number.

use calc_solver::{Aim, Best, Constraint, End, Linear, Model, Options, Outcome, Problem, Relation, Term, Variable, solve};
use std::time::Duration;
#[cfg(target_arch = "wasm32")]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = Date)]
    fn now() -> f64;
}

/// Results given by their lines. `bent` has a formula that isn't linear, and `off` one that gives more than its line says.
#[derive(Default)]
struct Lines {
    lines: Vec<Linear>,
    bent: Option<usize>,
    off: f64,
    turns_left: Option<usize>,
}

impl Model for Lines {
    fn trial(&mut self, at: &[f64]) -> Vec<Option<f64>> {
        let value = |line: &Linear| line.constant + self.off + line.by.iter().zip(at).map(|(by, at)| by * at).sum::<f64>();
        self.lines.iter().map(|line| Some(value(line))).collect()
    }

    fn linear(&mut self) -> Vec<Option<Linear>> {
        (self.lines.iter().enumerate()).map(|(place, line)| (self.bent != Some(place)).then(|| line.clone())).collect()
    }

    fn goes_on(&mut self) -> bool {
        match &mut self.turns_left {
            Some(0) => false,
            Some(left) => {
                *left -= 1;
                true
            }
            None => true,
        }
    }
}

fn line(by: &[f64], constant: f64) -> Linear {
    Linear { by: by.to_vec(), constant }
}

fn within(from: f64, to: f64) -> Variable {
    Variable { from, to, whole: false }
}

fn whole(from: f64, to: f64) -> Variable {
    Variable { from, to, whole: true }
}

fn limit(result: usize, is: Relation, number: f64) -> Constraint {
    Constraint { left: Term::Result(result), is, right: Term::Number(number) }
}

const NO: f64 = f64::INFINITY;

/// The first line is the objective.
fn run(aim: Aim, variables: &[Variable], lines: &[Linear], constraints: &[Constraint]) -> Outcome {
    let problem = Problem { variables: variables.to_vec(), objective: Some((0, aim)), constraints: constraints.to_vec() };
    solve(&problem, &mut Lines { lines: lines.to_vec(), ..Default::default() }, &Options::default())
}

fn solved(outcome: Outcome) -> Best {
    assert_eq!(outcome.end, End::Solved, "{outcome:?}");
    outcome.best.unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0)
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn known_answers() {
    // 3x + 2y + 1, with x + y at most 4 and x at most 3.
    let lines = [line(&[3.0, 2.0], 1.0), line(&[1.0, 1.0], 0.0)];
    let best = solved(run(Aim::Maximize, &[within(0.0, 3.0), within(0.0, NO)], &lines, &[limit(1, Relation::AtMost, 4.0)]));
    assert_eq!((best.at, best.results, best.misses), (vec![3.0, 1.0], vec![Some(12.0), Some(4.0)], vec![0.0]));
    // Both sides of a constraint move: y at most 2x - 1.
    let sides = Constraint { left: Term::Variable(1), is: Relation::AtMost, right: Term::Result(1) };
    let best = solved(run(Aim::Maximize, &[within(0.0, 3.0), within(-NO, NO)], &[line(&[0.0, 1.0], 0.0), line(&[2.0, 0.0], -1.0)], &[sides]));
    assert!(near(best.at[1], 5.0));
    // Badly scaled: 0.000001x + 1000000y, each part at most 1.
    let lines = [line(&[1e-6, 1e6], 0.0), line(&[1e-6, 0.0], 0.0), line(&[0.0, 1e6], 0.0)];
    let parts = [limit(1, Relation::AtMost, 1.0), limit(2, Relation::AtMost, 1.0)];
    assert!(near(solved(run(Aim::Maximize, &[within(0.0, NO); 2], &lines, &parts)).results[0].unwrap(), 2.0));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn whole_numbers() {
    let twice = [line(&[2.0], 1.0)];
    assert_eq!(solved(run(Aim::Maximize, &[whole(0.0, 2.5)], &twice, &[])).at, [2.0]);
    assert_eq!(solved(run(Aim::Maximize, &[whole(0.0, 0.75)], &twice, &[])).at, [0.0]);
    // Without limits of its own: the constraint gives it one.
    assert_eq!(solved(run(Aim::Maximize, &[whole(-NO, NO)], &twice, &[limit(0, Relation::AtMost, 12.9)])).at, [5.0]);
    assert_eq!(run(Aim::Maximize, &[whole(0.2, 0.8)], &twice, &[]).end, End::Infeasible);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_value_to_reach_and_no_objective() {
    let lines = [line(&[2.0, 1.0], 1.0)];
    let free = [within(-NO, NO), within(0.0, 4.0)];
    assert!(near(solved(run(Aim::Reach(10.0), &free, &lines, &[])).results[0].unwrap(), 10.0));
    assert_eq!(run(Aim::Reach(10.5), &[whole(0.0, 9.0), whole(0.0, 4.0)], &lines, &[]).end, End::Infeasible);
    let problem = Problem { variables: free.to_vec(), objective: None, constraints: vec![limit(0, Relation::AtLeast, 7.0)] };
    let best = solved(solve(&problem, &mut Lines { lines: lines.to_vec(), ..Default::default() }, &Options::default()));
    assert!(best.results[0].unwrap() >= 7.0 - 1e-6);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn no_answer_says_why() {
    let one = [line(&[1.0], 0.0)];
    assert_eq!(run(Aim::Maximize, &[within(0.0, NO)], &one, &[]).end, End::Unbounded);
    let both = [limit(0, Relation::AtLeast, 2.0), limit(0, Relation::AtMost, 1.0)];
    assert_eq!(run(Aim::Maximize, &[within(0.0, NO)], &one, &both).end, End::Infeasible);
    // A constraint that nothing can move.
    let still = [line(&[1.0], 0.0), line(&[0.0], 5.0)];
    assert_eq!(run(Aim::Minimize, &[within(0.0, 1.0)], &still, &[limit(1, Relation::AtMost, 4.0)]).end, End::Infeasible);
    assert_eq!(solved(run(Aim::Minimize, &[within(0.0, 1.0)], &still, &[limit(1, Relation::AtMost, 6.0)])).at, [0.0]);

    let problem = Problem { variables: vec![within(0.0, 3.0)], objective: Some((0, Aim::Maximize)), constraints: vec![limit(0, Relation::AtMost, 2.0)] };
    let bent = solve(&problem, &mut Lines { lines: one.to_vec(), bent: Some(0), ..Default::default() }, &Options::default());
    assert_eq!(bent, Outcome { end: End::NotLinear(0), best: None });
    // The model itself has the last word, and the point isn't lost.
    let off = solve(&problem, &mut Lines { lines: one.to_vec(), off: 0.5, ..Default::default() }, &Options::default());
    assert_eq!(off, Outcome { end: End::Missed, best: Some(Best { at: vec![2.0], results: vec![Some(2.5)], misses: vec![0.5] }) });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn limits_at_the_edges() {
    let one = [line(&[1.0], 0.0)];
    // A limit this large is still a limit.
    assert_eq!(solved(run(Aim::Maximize, &[within(0.0, 1e16)], &one, &[])).at, [1e16]);
    assert_eq!(solved(run(Aim::Maximize, &[within(3.0, 3.0)], &one, &[])).at, [3.0]);
    // 0.1 + 0.2 is a little more than 0.3.
    let same = [0.1 + 0.2, 0.3].map(|number| Constraint { left: Term::Variable(0), is: Relation::Equal, right: Term::Number(number) });
    assert_eq!(solved(run(Aim::Maximize, &[within(0.0, 1.0)], &one, &same)).at, [0.3]);
}

/// Numbers that are the same in every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }

    fn from(&mut self, low: i64, high: i64) -> f64 {
        (low + self.below((high - low + 1) as u64) as i64) as f64
    }
}

/// Solves the equations, or gives `None` if they have no single solution.
fn crossing(mut rows: Vec<(Vec<f64>, f64)>) -> Option<Vec<f64>> {
    let count = rows.len();
    for step in 0..count {
        let largest = (step..count).max_by(|a, b| rows[*a].0[step].abs().total_cmp(&rows[*b].0[step].abs()))?;
        rows.swap(step, largest);
        let (by, right) = rows[step].clone();
        if by[step].abs() < 1e-9 {
            return None;
        }
        for (_, row) in rows.iter_mut().enumerate().filter(|(place, _)| *place != step) {
            let part = row.0[step] / by[step];
            row.0.iter_mut().zip(&by).for_each(|(own, by)| *own -= part * by);
            row.1 -= part * right;
        }
    }
    Some(rows.iter().enumerate().map(|(step, (by, right))| right / by[step]).collect())
}

/// The best corner of a problem whose variables all have limits.
fn best_corner(variables: &[Variable], rows: &[(Vec<f64>, Relation, f64)], aim: &[f64]) -> Option<f64> {
    let count = variables.len();
    let mut edges: Vec<(Vec<f64>, f64)> = rows.iter().map(|(by, _, right)| (by.clone(), *right)).collect();
    for (place, variable) in variables.iter().enumerate() {
        let by: Vec<_> = (0..count).map(|other| f64::from(u8::from(other == place))).collect();
        edges.extend([(by.clone(), variable.from), (by, variable.to)]);
    }
    let value = |by: &[f64], at: &[f64]| by.iter().zip(at).map(|(by, at)| by * at).sum::<f64>();
    let meets = |at: &[f64]| {
        at.iter().zip(variables).all(|(at, one)| *at >= one.from - 1e-7 && *at <= one.to + 1e-7)
            && rows.iter().all(|(by, is, right)| match is {
                Relation::AtMost => value(by, at) <= right + 1e-7,
                Relation::Equal => (value(by, at) - right).abs() <= 1e-7,
                Relation::AtLeast => value(by, at) >= right - 1e-7,
            })
    };
    let mut best: Option<f64> = None;
    for chosen in (0u32..1 << edges.len()).filter(|chosen| chosen.count_ones() as usize == count) {
        let chosen = edges.iter().enumerate().filter(|(place, _)| chosen >> place & 1 == 1).map(|(_, edge)| edge.clone());
        if let Some(at) = crossing(chosen.collect()).filter(|at| meets(at)) {
            best = Some(best.map_or(value(aim, &at), |best| best.max(value(aim, &at))));
        }
    }
    best
}

/// The best of all whole points.
fn best_whole(variables: &[Variable], rows: &[(Vec<f64>, Relation, f64)], aim: &[f64]) -> Option<f64> {
    let mut points = vec![Vec::new()];
    for variable in variables {
        let numbers = || (variable.from as i64..=variable.to as i64).map(|number| number as f64);
        points = points.iter().flat_map(|point| numbers().map(move |number| [point.as_slice(), &[number]].concat())).collect();
    }
    let value = |by: &[f64], at: &[f64]| by.iter().zip(at).map(|(by, at)| by * at).sum::<f64>();
    let meets = |at: &Vec<f64>| {
        rows.iter().all(|(by, is, right)| match is {
            Relation::AtMost => value(by, at) <= *right,
            Relation::Equal => value(by, at) == *right,
            Relation::AtLeast => value(by, at) >= *right,
        })
    };
    points.iter().filter(|at| meets(at)).map(|at| value(aim, at)).max_by(f64::total_cmp)
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn small_models_match_trying_everything() {
    let mut dice = Dice(20_270_101);
    let (mut answers, mut none) = (0, 0);
    for case in 0..3000 {
        let in_whole_numbers = case % 2 == 0;
        let count = 1 + dice.below(3) as usize;
        let variables: Vec<_> = (0..count)
            .map(|_| {
                let from = dice.from(-4, 3);
                Variable { from, to: from + dice.from(0, 6), whole: in_whole_numbers }
            })
            .collect();
        // Every fifth model has coefficients a thousand times larger beside ordinary ones.
        let size = if case % 5 == 0 { 1000.0 } else { 1.0 };
        let mut by = |scale: f64| -> Vec<f64> { (0..count).map(|_| dice.from(-5, 5) * scale).collect() };
        let aim = by(1.0);
        let coefficients = [by(1.0), by(size), by(1.0)];
        let rows: Vec<_> = (coefficients.into_iter().take(1 + dice.below(3) as usize).enumerate())
            .map(|(place, by)| {
                let is = [Relation::AtMost, Relation::AtLeast, Relation::AtMost, Relation::Equal][dice.below(4) as usize];
                (by, is, dice.from(-8, 8) * if place == 1 { size } else { 1.0 })
            })
            .collect();
        let expected = if in_whole_numbers { best_whole(&variables, &rows, &aim) } else { best_corner(&variables, &rows, &aim) };
        // The constants go into the lines, so that they have to be taken out again.
        let lines: Vec<_> = (std::iter::once(line(&aim, 7.0))).chain(rows.iter().map(|(by, _, _)| line(by, 2.0))).collect();
        let constraints: Vec<_> = (rows.iter().enumerate()).map(|(place, (_, is, right))| limit(place + 1, *is, right + 2.0)).collect();
        let found = run(Aim::Maximize, &variables, &lines, &constraints);
        match expected {
            Some(expected) => {
                answers += 1;
                let best = solved(found);
                assert!(near(best.results[0].unwrap(), expected + 7.0), "{case}: {best:?} {expected} {variables:?} {rows:?} {aim:?}");
            }
            None => {
                none += 1;
                assert_eq!(found.end, End::Infeasible, "{case}: {variables:?} {rows:?}");
            }
        }
    }
    assert!(answers > 1000 && none > 300, "{answers} {none}");
}

/// Four sums of 30 numbers that are each to be split in equal halves. It takes far longer than any test.
fn hard_to_split() -> (Problem, Lines) {
    #[cfg(target_arch = "wasm32")]
    web_time::set_clock(|| now() / 1000.0);
    let mut dice = Dice(7);
    let lines: Vec<_> = (0..4).map(|_| line(&(0..30).map(|_| dice.from(0, 99)).collect::<Vec<_>>(), 0.0)).collect();
    let halves = lines.iter().enumerate().map(|(place, line)| limit(place, Relation::Equal, (line.by.iter().sum::<f64>() / 2.0).floor()));
    let problem = Problem { variables: vec![whole(0.0, 1.0); 30], objective: None, constraints: halves.collect() };
    (problem, Lines { lines, ..Default::default() })
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_search_can_be_stopped_and_limited() {
    let (problem, mut lines) = hard_to_split();
    lines.turns_left = Some(2);
    assert_eq!(solve(&problem, &mut lines, &Options::default()).end, End::Stopped);
    assert_eq!(lines.turns_left, Some(0));
    lines.turns_left = None;
    for options in [Options { branches: Some(5), ..Default::default() }, Options { time: Some(Duration::from_millis(150)), ..Default::default() }] {
        assert_eq!(solve(&problem, &mut lines, &options).end, End::Limit);
    }
}

/// The search goes on in turns. They must not change the answer.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_search_of_many_turns_finds_the_best() {
    let mut dice = Dice(11);
    // Plants to customers, the cheapest way: linear, with an answer that doesn't depend on the order of the work.
    let (plants, customers) = (40, 60);
    let costs: Vec<_> = (0..plants * customers).map(|_| dice.from(1, 99)).collect();
    let sum = |ours: &dyn Fn(usize) -> bool| line(&(0..plants * customers).map(|one| f64::from(u8::from(ours(one)))).collect::<Vec<_>>(), 0.0);
    let mut lines = vec![line(&costs, 0.0)];
    lines.extend((0..plants).map(|plant| sum(&|one| one / customers == plant)));
    lines.extend((0..customers).map(|customer| sum(&|one| one % customers == customer)));
    let constraints: Vec<_> = (1..=plants).map(|one| limit(one, Relation::AtMost, 30.0))
        .chain((plants + 1..=plants + customers).map(|one| limit(one, Relation::AtLeast, 20.0))).collect();
    // The supply, 1,200, is just what is asked for.
    let best = solved(run(Aim::Minimize, &vec![within(0.0, NO); plants * customers], &lines, &constraints));
    assert!(near(best.at.iter().sum(), 1200.0), "{}", best.at.iter().sum::<f64>());
    // HiGHS gives the same cost.
    assert!(near(best.results[0].unwrap(), 3940.0), "{:?}", best.results[0]);
}

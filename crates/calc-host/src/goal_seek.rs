//! The scalar search observed in Excel 16.0.20625 (mac1 cases 66–68 and 78).
//! The caller evaluates each trial through the workbook's own calculation.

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

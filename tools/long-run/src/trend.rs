//! Does a count grow with the work, or has it only found its level? One series is what one process or page counted after
//! so many rounds of the same work.

/// What a series does over the rounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Too few samples to say anything.
    Unknown,
    Steady,
    /// It went up, and nearly stopped: a cache or a pool that filled.
    LevelsOff,
    Grows,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trend {
    pub verdict: Verdict,
    /// What one round adds, over the samples that are judged.
    pub per_round: f64,
    /// What those rounds added together.
    pub rise: f64,
}

/// The first part of a run fills caches and loads libraries. It is left out.
const WARM_UP: f64 = 0.3;
const FEWEST: usize = 8;
/// How many more pairs of samples go up than down, of all pairs (Kendall's tau).
const ORDERLY: f64 = 0.5;
/// A second half that adds less than this share of what the first half added has nearly stopped.
const STOPPED: f64 = 0.25;

fn middle(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    match values.len() {
        0 => 0.0,
        n if n % 2 == 1 => values[n / 2],
        n => f64::midpoint(values[n / 2 - 1], values[n / 2]),
    }
}

/// The middle slope of all pairs (Theil and Sen): one sample in the middle of a garbage collection does not move it.
fn slope(samples: &[(f64, f64)]) -> f64 {
    let mut slopes = Vec::new();
    for (at, (x, y)) in samples.iter().enumerate() {
        slopes.extend(samples[at + 1..].iter().filter(|(later, _)| later > x).map(|(later, value)| (value - y) / (later - x)));
    }
    middle(slopes)
}

fn order(samples: &[(f64, f64)]) -> f64 {
    let (mut sum, mut pairs) = (0.0, 0.0);
    for (at, (_, y)) in samples.iter().enumerate() {
        for (_, later) in &samples[at + 1..] {
            pairs += 1.0;
            sum += match later.total_cmp(y) {
                std::cmp::Ordering::Greater => 1.0,
                std::cmp::Ordering::Equal => 0.0,
                std::cmp::Ordering::Less => -1.0,
            };
        }
    }
    if pairs == 0.0 { 0.0 } else { sum / pairs }
}

/// `samples` are rounds done and the count then, in order. Less than `floor` in all is not worth a word.
pub fn judge(samples: &[(f64, f64)], floor: f64) -> Trend {
    let judged = &samples[(samples.len() as f64 * WARM_UP).ceil() as usize..];
    if judged.len() < FEWEST {
        return Trend { verdict: Verdict::Unknown, per_round: 0.0, rise: 0.0 };
    }
    let span = |part: &[(f64, f64)]| part[part.len() - 1].0 - part[0].0;
    let per_round = slope(judged);
    let rise = per_round * span(judged);
    let (first, second) = judged.split_at(judged.len() / 2);
    let verdict = if rise < floor || order(judged) < ORDERLY {
        // A count that goes up in rare large steps has a middle slope of 0.
        let (low, high) = (middle(first.iter().map(|one| one.1).collect()), middle(second.iter().map(|one| one.1).collect()));
        match high - low >= floor && order(judged) >= ORDERLY {
            true => Verdict::Grows,
            false => Verdict::Steady,
        }
    } else if slope(second) < STOPPED * slope(first) {
        Verdict::LevelsOff
    } else {
        Verdict::Grows
    };
    Trend { verdict, per_round, rise }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(value: impl Fn(f64) -> f64) -> Vec<(f64, f64)> {
        (0..24).map(|at| (f64::from(at) * 10.0, value(f64::from(at)))).collect()
    }
    /// The same noise each time, between -1 and 1.
    fn noise(at: f64) -> f64 {
        (at * 12.9898).sin() * 0.7 + (at * 78.233).cos() * 0.3
    }

    #[test]
    fn a_leak_is_found_under_noise() {
        let found = judge(&series(|at| 500.0 + at * 10.0 + 12.0 * noise(at)), 8.0);
        assert_eq!(found.verdict, Verdict::Grows);
        assert!((found.per_round - 1.0).abs() < 0.2, "{found:?}");
    }

    #[test]
    fn noise_alone_is_steady() {
        assert_eq!(judge(&series(|at| 500.0 + 30.0 * noise(at)), 8.0).verdict, Verdict::Steady);
        assert_eq!(judge(&series(|_| 500.0), 8.0).verdict, Verdict::Steady);
    }

    #[test]
    fn a_warm_up_is_not_a_leak() {
        assert_eq!(judge(&series(|at| 500.0 + 40.0 * at.min(6.0)), 8.0).verdict, Verdict::Steady);
    }

    #[test]
    fn a_cache_that_fills_levels_off() {
        assert_eq!(judge(&series(|at| 1000.0 * (1.0 - (-at / 5.0).exp())), 8.0).verdict, Verdict::LevelsOff);
    }

    #[test]
    fn rare_steps_are_growth() {
        assert_eq!(judge(&series(|at| 500.0 + 50.0 * (at / 5.0).floor()), 8.0).verdict, Verdict::Grows);
    }

    #[test]
    fn one_peak_is_not_growth() {
        assert_eq!(judge(&series(|at| if at == 15.0 { 9000.0 } else { 500.0 }), 8.0).verdict, Verdict::Steady);
    }

    #[test]
    fn a_short_run_says_nothing() {
        assert_eq!(judge(&series(|at| at)[..9], 8.0).verdict, Verdict::Unknown);
    }
}

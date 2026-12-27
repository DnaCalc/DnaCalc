//! Conditional bounds. Change one stored coefficient at a time, keeping
//! the other coefficients and all rounding rules fixed. Along that axis
//! Horner evaluation and the subsequent operations are monotone (possibly
//! decreasing) in each of the paths we sample.
use super::{Args, Change, Count, MODES, Op, Rng, ask, probe, separate};

const LIMIT: i64 = 1 << 50;

struct Axis {
    group: &'static str,
    index: usize,
    remaining: [i64; 2],
}

impl Axis {
    fn change(&self, side: usize, delta: i64) -> Change {
        Change::Coefficient(
            self.group,
            self.index,
            if side == 0 { -delta } else { delta },
        )
    }
}

#[derive(Default)]
pub(super) struct Bounds {
    axes: Vec<Axis>,
    cursor: usize,
    pub count: Count,
}

impl Bounds {
    pub fn init(&mut self, groups: &[(&'static str, usize)]) {
        for &(group, len) in groups {
            if !self.axes.iter().any(|a| a.group == group) {
                for index in 0..len {
                    self.axes.push(Axis {
                        group,
                        index,
                        remaining: [LIMIT; 2],
                    });
                }
            }
        }
    }

    // Each correctly predicted answer rules out all changes further
    // than the first crossing on either side. An unchanged endpoint
    // provides no new constraint.
    pub fn learn(&mut self, op: Op, args: Args, base: &probe::Outcome) {
        for a in &mut self.axes {
            for side in 0..2 {
                let mut high = a.remaining[side];
                if high == 0 {
                    continue;
                }
                let agrees = |d| {
                    let v = probe::evaluate(op, args, crate::CW_RN, a.change(side, d), None);
                    v.bits == base.bits
                };
                if agrees(high) {
                    continue;
                }
                let mut low = 0;
                while high - low > 1 {
                    let mid = low + (high - low) / 2;
                    if agrees(mid) {
                        low = mid;
                    } else {
                        high = mid;
                    }
                }
                // Validate the exclusion with full images in all modes.
                if MODES.iter().any(|&cw| {
                    probe::evaluate(op, args, cw, a.change(side, high), None)
                        .bits
                        .value
                        != op.original(args, cw)
                }) {
                    a.remaining[side] = low;
                }
            }
        }
    }

    pub fn target(&mut self, op: Op, args: Args, base: &probe::Outcome, rng: &mut Rng) {
        let n = self.axes.len() * 2;
        for _ in 0..n {
            let k = self.cursor;
            self.cursor = (k + 1) % n;
            let a = &self.axes[k / 2];
            let side = k % 2;
            let delta = a.remaining[side];
            if delta == 0 {
                continue;
            }
            let fault = a.change(side, delta);
            let alt = probe::evaluate(op, args, crate::CW_RN, fault, None);
            if let Some(chosen) = separate(op, args, base, &alt, rng) {
                let id = format!("{}[{}]/{side}", a.group, a.index);
                if !ask(op, chosen, &id, fault, &mut self.count) {
                    let baseline = probe::evaluate(op, chosen, crate::CW_RN, Change::None, None);
                    self.learn(op, chosen, &baseline);
                }
            }
            break;
        }
    }

    pub fn report(&self, op: Op, path: &str) {
        for a in &self.axes {
            let [lo, hi] = a.remaining;
            let text = |n: i64| {
                if n == LIMIT {
                    "open".to_string()
                } else {
                    n.to_string()
                }
            };
            println!(
                "bound\t{}\t{path}\t{}\t{}\t{}\t{}",
                op.name,
                a.group,
                a.index,
                text(lo),
                text(hi)
            );
        }
        println!(
            "target\t{}\t{path}\t{}\t{}",
            op.name, self.count.asked, self.count.bad
        );
    }
}

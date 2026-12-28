//! Conditional bounds. Change one stored coefficient at a time, keeping
//! the other coefficients and all rounding rules fixed. Bisect only
//! where the result is monotone (possibly decreasing) along that axis.
use super::{Args, Change, Count, MODES, Op, Rng, ask, display, hex, probe, separate};

const LIMIT: i64 = 1 << 50;

struct Axis {
    group: &'static str,
    index: usize,
    remaining: [i64; 2],
    witness: [Option<String>; 2],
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
    controls: bool,
}

impl Bounds {
    pub fn controls() -> Self {
        Self {
            controls: true,
            ..Self::default()
        }
    }

    pub fn finished(&self) -> bool {
        !self.axes.is_empty() && self.axes.iter().all(|a| a.remaining == [0, 0])
    }

    pub fn init(&mut self, groups: &[(&'static str, usize)]) {
        for &(group, len) in groups {
            if !self.axes.iter().any(|a| a.group == group) {
                for index in 0..len {
                    self.axes.push(Axis {
                        group,
                        index,
                        // The same constant occurs in *both* polynomials.
                        // There is no monotonicity argument for that joint
                        // move. Only test its two immediate neighbours.
                        remaining: [if self.controls || group == "FPTAN_AMD_CONSTANT" {
                            1
                        } else {
                            LIMIT
                        }; 2],
                        witness: [None, None],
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
            // F2XM1 forms 2u / RN(Q - u). When u is negative the
            // magnitudes of numerator and denominator can both grow.
            // Keep those probes for faults, use positive x for P bounds.
            if !self.controls && a.group == "F2XM1_AMD_P" && super::parts(&args.1).0 >= 0x8000 {
                continue;
            }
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
                for cw in MODES {
                    let before = op.original(args, cw);
                    let after = probe::evaluate(op, args, cw, a.change(side, high), None)
                        .bits
                        .value;
                    if before != after {
                        if low == 0 {
                            let check = probe::evaluate(op, args, cw, Change::None, None);
                            assert_eq!(before, check.bits.value, "instrumentation drift");
                            a.witness[side] = Some(format!(
                                "{cw:04x}\t{}\t{}\t{}\t{}",
                                hex(&args.0),
                                hex(&args.1),
                                display(before),
                                display(after)
                            ));
                        }
                        a.remaining[side] = low;
                        break;
                    }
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
            for (side, witness) in a.witness.iter().enumerate() {
                let kind = if self.controls { "fault" } else { "witness" };
                let delta = if side == 0 { -1 } else { 1 };
                println!(
                    "{kind}\t{}\t{path}\t{}\t{}\t{delta:+}\t{}",
                    op.name,
                    a.group,
                    a.index,
                    witness.as_deref().unwrap_or("missed")
                );
            }
            if self.controls {
                continue;
            }
            let [lo, hi] = a.remaining;
            let text = |n: i64| {
                if n == LIMIT || (n != 0 && a.group == "FPTAN_AMD_CONSTANT") {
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
        if self.controls {
            return;
        }
        println!(
            "target\t{}\t{path}\t{}\t{}",
            op.name, self.count.asked, self.count.bad
        );
    }
}

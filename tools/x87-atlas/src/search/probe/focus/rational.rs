//! AMD rational approximations. A one-unit change to c[k] must cross
//! *each* rounding from c[k-1] + w c[k] outwards. Predict all these
//! phases on the same grid of representable operands, then check the
//! separately rounded products and additions on that grid.
use super::*;
use crate::{CW_RN, ext};

pub(crate) struct Search {
    op: Op,
    path: Path,
}

#[derive(Clone, Copy)]
enum Path {
    Exp,
    Log { near: bool },
    Tan { reciprocal: bool },
    Atan { quadrant: bool },
}

struct Polynomial {
    name: &'static str,
    c: [Fp68; 8],
    last: usize,
    // The tangent arrays start with the linear coefficient in w.
    first: usize,
}

impl Polynomial {
    fn new<const N: usize>(name: &'static str, terms: [Fp68; N], first: usize) -> Self {
        let mut c = [Fp68::ZERO; 8];
        if first == 1 {
            c[0] = FPTAN_AMD_CONSTANT;
        }
        c[first..first + N].copy_from_slice(&terms);
        Self {
            name,
            c,
            last: first + N - 1,
            first,
        }
    }

    fn for_path(path: Path, denominator: bool) -> Self {
        let signed = |(neg, e, m)| Fp68 { neg, e, m };
        let positive = |(e, m)| Fp68 { neg: false, e, m };
        match (path, denominator) {
            (Path::Exp, false) => Self::new("F2XM1_AMD_P", F2XM1_AMD_P, 0),
            (Path::Exp, true) => Self::new("F2XM1_AMD_Q", F2XM1_AMD_Q, 0),
            (Path::Log { .. }, false) => Self::new("FYL2X_AMD_P", FYL2X_AMD_P.map(signed), 0),
            (Path::Log { .. }, true) => Self::new("FYL2X_AMD_Q", FYL2X_AMD_Q.map(signed), 0),
            (Path::Atan { .. }, false) => Self::new("FPATAN_AMD_P", FPATAN_AMD_P.map(positive), 0),
            (Path::Atan { .. }, true) => Self::new("FPATAN_AMD_Q", FPATAN_AMD_Q.map(positive), 0),
            (Path::Tan { .. }, false) => Self::new("FPTAN_AMD_P", FPTAN_AMD_P.map(signed), 1),
            (Path::Tan { .. }, true) => Self::new("FPTAN_AMD_Q", FPTAN_AMD_Q.map(signed), 1),
        }
    }

    // A cheap rejection before division or quadrant reconstruction.
    // Include the actual tail above k when targeting a lower power.
    fn survives(&self, w: Fp68, k: usize, delta: i64) -> bool {
        let add = |v: Fp68, c| v.original_mul_rn(w).original_add_rn(c);
        let mut tail = Fp68::ZERO;
        for &c in self.c[k + 1..=self.last].iter().rev() {
            tail = add(tail, c);
        }
        let mut other = self.c[k];
        other.offset(delta);
        let mut a = add(tail, self.c[k]);
        let mut b = add(tail, other);
        for &c in self.c[..k].iter().rev() {
            a = add(a, c);
            b = add(b, c);
            if a == b {
                return false;
            }
        }
        true
    }
}

fn signed(x: Big) -> f64 {
    if x.neg { -magnitude(x) } else { magnitude(x) }
}

fn phases(poly: &Polynomial, t: Big, dt: f64) -> [Phase; 7] {
    let mut result = [Phase::default(); 7];
    let w = t.mul(t);
    let dw = 2. * signed(t) * dt;
    let mut h = poly.c[poly.last].wide();
    let mut grad = 0.;
    for i in (0..poly.last).rev() {
        // H_i = c_i + w H_(i+1), differentiated before any rounding.
        grad = signed(h) + magnitude(w) * grad;
        let sum = poly.c[i].wide().add(w.mul(h));
        let gain = magnitude(w) * 2f64.powi(h.e - sum.e);
        let speed = grad * dw * 2f64.powi(-sum.e);
        result[i] = Phase {
            error: ((sum.m << 4) as u64 ^ (1 << 63)) as i64 as f64 / (1u128 << 64) as f64,
            speed: if sum.neg { -speed } else { speed },
            width: (2.25 * gain).min(0.5),
        };
        h = sum;
    }
    result
}

impl Search {
    pub(super) fn new(op: Op, path: &str) -> Self {
        let path = match op.name {
            "F2XM1" => Path::Exp,
            "FYL2X" => Path::Log {
                near: path == "near",
            },
            "FPTAN" => Path::Tan {
                reciprocal: path == "reciprocal",
            },
            "FPATAN" => Path::Atan {
                quadrant: path == "quadrant",
            },
            _ => unreachable!(),
        };
        Self { op, path }
    }

    pub(super) fn draw(&self, rng: &mut Rng) -> Option<(Args, Change)> {
        let poly = Polynomial::for_path(self.path, rng.sign());
        let k = if rng.below(4) == 0 {
            1 + rng.below(poly.last as u64 - 1) as usize
        } else {
            poly.last
        };
        // High powers are most visible near the largest reduced argument.
        let top = 1 << 63;
        let one = Big::from_u64(1);
        let mut d = one;
        let mut e = -1;
        let mut k_log = 0;
        let m = match self.path {
            Path::Exp => rng.word() | 7 << 61,
            Path::Atan { .. } => {
                d = Big::from_u64(top | (rng.word() >> 7)).scale2(-63);
                // At large ratios the outer sums grow past a power
                // of two. Their coarser grid hides some moves of c[0].
                if k <= 2 {
                    e = -2 - rng.below(2) as i32;
                    rng.word() | top
                } else {
                    rng.word() | 15 << 60
                }
            }
            Path::Tan { reciprocal } => {
                let edge = (PI66 >> 2) as u64;
                let distance = (rng.word() >> 5) + 1;
                if reciprocal {
                    edge + distance
                } else {
                    edge - distance
                }
            }
            Path::Log { near } => {
                let low = rng.sign();
                e = -i32::from(low);
                if !near {
                    k_log = if low { 1 } else { -1 };
                }
                let split = (SQRT2_M >> 64) as u64;
                let distance = (rng.word() >> 7) + 1;
                if low {
                    split + distance
                } else {
                    split - distance
                }
            }
        };
        let u = Big::from_u64(m).scale2(e - 63);
        // dt is the derivative times 2^67 times one input step.
        let dx = 2f64.powi(e + 4);
        let (t, dt) = match self.path {
            Path::Log { .. } => (
                u.sub(one).div(u.add(one)),
                2. * dx / (1. + magnitude(u)).powi(2),
            ),
            Path::Atan { .. } => (u.div(d), dx / magnitude(d)),
            Path::Tan { reciprocal: true } => (Big::norm(false, 62, PI66).sub(u), -dx),
            _ => (u, dx),
        };
        let all = phases(&poly, t, dt);
        let sums = &all[..k];
        let anchor = sums.iter().min_by(|a, b| a.width.total_cmp(&b.width))?;
        // Solve error + n speed = 0 (mod 1) for integral n at the
        // narrowest crossing. Test the phases of all enclosing sums at
        // the same n before spending any 68-bit arithmetic on a candidate.
        let budget = if k == poly.last { 384 } else { 24 };
        let mut offsets = anchor.offsets().take(budget);
        let first = if rng.sign() { 1 } else { -1 };
        offsets.find_map(|n| {
            if sums.iter().rev().any(|s| {
                let p = s.error + n as f64 * s.speed;
                (p - p.round()).abs() > s.width
            }) {
                return None;
            }
            let m = m.checked_add(n)?;
            let v = Fp68 {
                neg: false,
                e,
                m: (m as u128) << 4,
            };
            let unit = Fp68 {
                neg: false,
                e: 0,
                m: 1 << 67,
            };
            let t = match self.path {
                Path::Log { .. } => v
                    .original_add_rn(Fp68 { neg: true, ..unit })
                    .original_div_rn(v.original_add_rn(unit)),
                Path::Atan { .. } => v.original_div_rn(Fp68 {
                    m: d.m >> 60,
                    ..unit
                }),
                Path::Tan { reciprocal: true } => Fp68 {
                    e: -1,
                    m: (PI66 - 2 * m as u128) << 3,
                    neg: false,
                },
                _ => v,
            };
            let w = t.original_mul_rn(t);
            for delta in [first, -first] {
                if !poly.survives(w, k, delta) {
                    continue;
                }
                let change = Change::Coefficient(poly.name, k - poly.first, delta);
                let arg = ext(false, e, m);
                let one = crate::soft87::ext_one();
                let args = match self.path {
                    Path::Log { .. } => (rng.normal(0), ext(false, e + k_log, m)),
                    Path::Atan { quadrant } => {
                        let den = ext(false, 0, (d.m >> 64) as u64);
                        if quadrant {
                            match rng.below(3) {
                                0 => (arg, ext(true, 0, (d.m >> 64) as u64)),
                                1 => (den, ext(true, e, m)),
                                _ => (den, arg),
                            }
                        } else {
                            (arg, den)
                        }
                    }
                    _ => (one, ext(rng.sign(), e, m)),
                };
                let base = evaluate(self.op, args, CW_RN, Change::None, None);
                let alt = evaluate(self.op, args, CW_RN, change, None);
                if let Some(chosen) = super::super::super::separate(self.op, args, &base, &alt, rng)
                {
                    return Some((chosen, change));
                }
            }
            None
        })
    }
}

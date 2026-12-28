//! Analytic prefilters for successive roundings that rarely affect
//! the final answer together. The main search measures each result
//! and checks visibility again through the unmodified model.
use super::super::{Rng, inputs};
use super::*;
// Pick a centre only after solving for the reduced argument. Its low
// bits decide which changes in the correction survive the last addition.
// The prefilter only selects inputs. Recheck through the traced model.
pub(crate) struct ExpTable([(Big, Big); 32]);

fn phase(x: Big) -> f64 {
    ((x.m as u64) ^ (1 << 63)) as i64 as f64 / (1u128 << 64) as f64
}

fn magnitude(x: Big) -> f64 {
    x.m as f64 * 2f64.powi(x.e - 127)
}

impl ExpTable {
    pub fn new() -> Self {
        Self(std::array::from_fn(|i| {
            let c = Big::from_u64(33 + 2 * (i % 16) as u64).scale2(-6);
            let v = original_big_round_nearest(
                big_expm1(Big { neg: i >= 16, ..c }.mul(Big::ln2())),
                67,
            );
            (v, original_near64(Big::from_u64(1).add(v)))
        }))
    }

    fn centre(&self, rng: &mut Rng, r: u64, low: Big, high: Big) -> Option<crate::Ext80> {
        if (low.e, low.m) == (high.e, high.m) {
            return None;
        }
        let first = rng.below(32) as usize;
        for j in 0..32 {
            let i = (first + j) % 32;
            let (table, p) = self.0[i];
            let cell = |b: Big| {
                let (v, exact) = big_add_exact(table, original_cut67(p.mul(b)));
                (v.e, v.m >> 63, exact && v.m << 65 == 0)
            };
            if cell(low) != cell(high) {
                let c = (33 + 2 * (i % 16) as u64) << 58;
                return Some(crate::ext(i >= 16, -1, if i >= 16 { c - r } else { c + r }));
            }
        }
        None
    }

    // t = r ln(2), z = t^2. The even series enters two rounded sums
    // H = a + zb and h = 1/2 + zH. In their respective 64-bit units
    // dh/dH = (a/b + 2z)/16, close to 15/8. Every eighth midpoint of
    // H therefore moves h by a small, predictable fraction of a unit
    // modulo one. Solve for that fraction and invert z to get r.
    pub fn even(&self, rng: &mut Rng) -> Option<crate::Ext80> {
        let mut r = (rng.word() >> 8) | (3 << 56);
        let reduced = |r: u64| Big::norm(false, -5, (r as u128) * (LN2_F2XM1_INTEL >> 60));
        let [a, b] = F2XM1_TABLE_EVEN;
        let half = Big::from_u64(1).scale2(-1);
        let t = reduced(r);
        let z = t.mul(t);
        let inner = a.add(z.mul(b));
        let h = half.add(z.mul(inner));
        let ln2 = std::f64::consts::LN_2;
        let (t, z) = (magnitude(t), magnitude(z));
        let delta = if rng.sign() {
            let speed = t * ln2 * 32. * magnitude(b);
            let ratio = (magnitude(a) / magnitude(b) + 2. * z) / 16.;
            let first = rng.below(8) as f64 - phase(inner);
            let residual = phase(h) + ratio * first;
            let periods = ((residual.round() - residual) / (8. * ratio - 15.)).round();
            let d = (first + 8. * periods) / speed;
            d - d * d / (2. * r as f64)
        } else {
            // Also aim at h alone. This is independent of the lower
            // coefficient's phase, including when its value is wrong.
            -phase(h) / (2. * t * ln2 * (magnitude(a) + 2. * z * magnitude(b)))
        };
        r = r.checked_add_signed(delta.round() as i64)?;
        if r >= 1 << 58 {
            return None;
        }
        let t = original_near64(reduced(r));
        let z = original_cut67(t.mul(t));
        let inner = original_near64(a.add(original_cut67(z.mul(b))));
        let h = half.add(original_cut67(z.mul(inner)));
        if (h.m as u64).abs_diff(1 << 63) > 1 << 52 {
            return None;
        }
        let low = Big {
            m: h.m >> 64 << 64,
            ..h
        };
        let early = |v| original_near64(t.add(original_cut67(z.mul(v))));
        let (u, v) = (early(low), early(next(low, 64, true)));
        if u.m == v.m {
            return None;
        }
        let odd = original_cut67(t.mul(original_cut67(z.mul(intel_poly(z, &F2XM1_TABLE_ODD)))));
        self.centre(
            rng,
            r,
            original_near64(u.add(odd)),
            original_near64(v.add(odd)),
        )
    }
}

mod atan;
mod log;
mod rational;
mod trig;

pub(crate) enum Focus {
    Rational(rational::Search),
    Exp(Box<ExpTable>),
    SmallExp,
    Atan { small: bool },
    Quadrant(Box<atan::Quadrant>),
    Trig { name: &'static str, small: bool },
    Log { plus: bool, near: bool },
}
impl Focus {
    pub fn new(op: Op, path: &str) -> Option<Self> {
        if op.amd {
            return Some(Self::Rational(rational::Search::new(op, path)));
        }
        match (op.name, path) {
            ("F2XM1", "table") => Some(Self::Exp(Box::new(ExpTable::new()))),
            ("F2XM1", "small") => Some(Self::SmallExp),
            ("FPTAN" | "FSIN" | "FCOS" | "FSINCOS", _) => Some(Self::Trig {
                name: op.name,
                small: path == "small",
            }),
            ("FPATAN", "small-quadrant" | "table-quadrant") => Some(Self::Quadrant(Box::new(
                atan::Quadrant::new(path == "small-quadrant"),
            ))),
            ("FPATAN", "small" | "table") => Some(Self::Atan {
                small: path == "small",
            }),
            _ if op.logarithm() => Some(Self::Log {
                plus: op.name == "FYL2XP1",
                near: path == "near",
            }),
            _ => None,
        }
    }

    pub fn draw(&self, rng: &mut Rng) -> Option<(Args, Change)> {
        let x = match self {
            Self::Rational(search) => return search.draw(rng),
            Self::Exp(t) => {
                if rng.below(4) == 0 {
                    t.odd(rng)
                } else {
                    t.even(rng)
                }
            }
            Self::SmallExp => small_exp(rng),
            Self::Quadrant(q) => return q.draw(rng),
            Self::Atan { small } => return atan::draw(rng, *small).map(|a| (a, Change::None)),
            Self::Trig { name, small } => trig::draw(rng, name, *small),
            Self::Log { plus, near } => {
                let x = if *near {
                    log::near(rng, *plus)
                } else {
                    log::table(rng, *plus)
                }?;
                return Some(((rng.normal(0), x), Change::None));
            }
        }?;
        Some(((crate::soft87::ext_one(), x), Change::None))
    }
}

// Consecutive half-unit crossings of a smooth intermediate are
// approximately equally spaced over a short interval. Predict the
// phase of a second term at each, keeping only promising crossings.
// Integer addition here is modulo one unit of the second term.
struct Crossings {
    first: f64,
    interval: f64,
    rotation: u64,
    increment: u64,
    acceleration: u64,
    window: u64,
    n: u32,
}

impl Crossings {
    fn new(outer: f64, speed: f64, other: f64, rate: f64, width: f64) -> Self {
        Self::quadratic(outer, speed, other, rate, 0., width)
    }

    fn quadratic(outer: f64, speed: f64, other: f64, rate: f64, drift: f64, width: f64) -> Self {
        let first = -outer / speed;
        let interval = 1. / speed;
        let fraction = |x: f64| (x.rem_euclid(1.) * (1u128 << 64) as f64) as u64;
        Self {
            first,
            interval,
            rotation: fraction(other + first * (rate + first * drift)),
            increment: fraction(interval * (rate + drift * (2. * first + interval))),
            acceleration: fraction(2. * drift * interval * interval),
            window: fraction(width.min(0.5)),
            n: 0,
        }
    }
}
impl Iterator for Crossings {
    type Item = (f64, f64);
    fn next(&mut self) -> Option<Self::Item> {
        while self.n < 1024 {
            let phase = self.rotation as i64;
            let n = self.n;
            self.n += 1;
            self.rotation = self.rotation.wrapping_add(self.increment);
            self.increment = self.increment.wrapping_add(self.acceleration);
            if phase.unsigned_abs() <= self.window {
                return Some((
                    self.first + n as f64 * self.interval,
                    phase as f64 / (1u128 << 64) as f64,
                ));
            }
        }
        None
    }
}

impl ExpTable {
    // At a midpoint of the odd polynomial G, look for a simultaneous
    // midpoint of t + even + t^3 G. The even sum has already rounded,
    // so only the residue of t^3 G in units of t is needed here.
    fn odd(&self, rng: &mut Rng) -> Option<crate::Ext80> {
        let r = (rng.word() >> 7) | (1 << 57);
        let reduced = |r: u64| Big::norm(false, -5, r as u128 * (LN2_F2XM1_INTEL >> 60));
        let t = reduced(r);
        let z = t.mul(t);
        let [a, b, c] = F2XM1_TABLE_ODD;
        let g = a.add(z.mul(b.add(z.mul(c))));
        let odd = t.mul(z.mul(g));
        let residue = phase(Big {
            m: odd.m >> (t.e - odd.e),
            ..odd
        });
        let (a, b, c) = (magnitude(a), magnitude(b), magnitude(c));
        let w = magnitude(z);
        let ln2 = std::f64::consts::LN_2;
        let speed = magnitude(t) * 8. * (b + 2. * c * w) * ln2;
        let rate = w * (3. * a + w * (5. * b + 7. * c * w)) * ln2 * 2f64.powi(-1 - t.e);
        for (d, p) in Crossings::new(phase(g), speed, residue, rate, 0.52 * rate + 0.00006) {
            // Invert the square and include the cubic term's curvature.
            let step = (d - d * d / (2. * r as f64)).round();
            if (p + rate * (step - d + step * step / r as f64)).abs() > 0.00007 {
                continue;
            }
            let Some(r) = r.checked_add_signed(step as i64) else {
                continue;
            };
            if r >= 1 << 58 {
                continue;
            }
            let t = original_near64(reduced(r));
            let z = original_cut67(t.mul(t));
            let h = intel_poly(z, &F2XM1_TABLE_EVEN);
            let half = Big::from_u64(1).scale2(-1);
            let even = original_near64(half.add(original_cut67(z.mul(h))));
            let u = original_near64(t.add(original_cut67(z.mul(even))));
            let [a, b, c] = F2XM1_TABLE_ODD;
            let g = a.add(original_cut67(
                z.mul(original_near64(b.add(original_cut67(z.mul(c))))),
            ));
            let low = Big {
                m: g.m >> 64 << 64,
                ..g
            };
            let add = |v| original_near64(u.add(original_cut67(t.mul(original_cut67(z.mul(v))))));
            if let Some(x) = self.centre(rng, r, add(low), add(next(low, 64, true))) {
                return Some(x);
            }
        }
        None
    }
}

fn small_exp(rng: &mut Rng) -> Option<crate::Ext80> {
    let x = crate::ext(false, -3, rng.word() | 1 << 63);
    let even = rng.sign();
    let c = if even {
        &F2XM1_INTEL_EVEN
    } else {
        &F2XM1_INTEL_ODD
    };
    let parts = |x: crate::Ext80| {
        let t = original_cut67(Big::from_unpacked(&unpack(&Ext80(x.0))).mul(Big {
            e: -1,
            m: LN2_F2XM1_INTEL,
            neg: false,
        }));
        let z = original_cut67(t.mul(original_away64(t)));
        (t, z)
    };
    let (t, z) = parts(x);
    let mut v = *c;
    let mut speed = [0.; 4];
    let mut grad = 0.;
    let dz = 2. * magnitude(t) * std::f64::consts::LN_2;
    for i in (0..4).rev() {
        grad = magnitude(v[i + 1]) + magnitude(z) * grad;
        speed[i] = dz * grad * 2f64.powi(-3 - c[i].e);
        let next = if i == 3 {
            v[i + 1]
        } else {
            original_near64(v[i + 1])
        };
        v[i] = c[i].add(original_cut67(z.mul(next)));
    }
    let depth = if rng.below(64) == 0 { 1 } else { 2 };
    // The leading factorial ratios give slopes close to 7/4 and
    // 21/8 in the two sums' own units. Step through whole cycles of
    // the slow drift. Look at a third phase before evaluating the
    // rounded polynomial at each of these crossings.
    let (p, q) = if even { (7., 4) } else { (21., 8) };
    let ratio = speed[0] / speed[1];
    let drift = q as f64 * ratio - p;
    let first = rng.below(q) as f64 - phase(v[1]);
    let f = phase(v[0]) + first * ratio;
    for n in 0..192 {
        let cycles = ((f.round() - f + n as f64) / drift).round();
        let step = ((first + q as f64 * cycles) / speed[1]).round();
        if depth == 2 {
            let residue = phase(v[2]) + speed[2] * step;
            if (residue - residue.round()).abs() > 0.00155 {
                continue;
            }
        }
        let x = inputs::step(x, step as i64);
        if crate::parts(&x).0 != 16380 {
            continue;
        }
        let (t, z) = parts(x);
        let raw = c[depth].add(original_cut67(z.mul(intel_poly(z, &c[depth + 1..]))));
        let mut lo = Big {
            m: raw.m >> 64 << 64,
            ..raw
        };
        let mut hi = next(lo, 64, true);
        for i in (0..depth).rev() {
            let add = |v| original_near64(c[i].add(original_cut67(z.mul(v))));
            lo = add(lo);
            hi = add(hi);
            if lo.m == hi.m {
                break;
            }
        }
        if lo.m == hi.m {
            continue;
        }
        // Select the sign whose tail can move the quadratic term.
        let other = intel_poly(
            z,
            if even {
                &F2XM1_INTEL_ODD
            } else {
                &F2XM1_INTEL_EVEN
            },
        );
        let first = rng.sign();
        for neg in [first, !first] {
            let t = Big { neg, ..t };
            let sum = |v| {
                let (e, o) = if even { (v, other) } else { (other, v) };
                let term = |a: Big, b: Big| original_cut67(a.mul(original_near64(z.mul(b))));
                let tail = original_near64(term(z, e).add(term(t, o)));
                original_near64(z.scale2(-1).add(tail)).m
            };
            if sum(lo) != sum(hi) {
                return Some(crate::ext(neg, -3, crate::parts(&x).1));
            }
        }
    }
    None
}

// Signed distance from a rounding boundary, change per integral step
// and search radius, in units of the sum being rounded.
#[derive(Clone, Copy, Default)]
struct Phase {
    error: f64,
    speed: f64,
    width: f64,
}

pub(super) fn test_offsets() {
    // On a narrow window, entering from an arbitrary starting phase
    // by repeating one reduced stride can skip the whole local range.
    for speed in [0.41421356237, -0.61803398875] {
        let p = Phase {
            error: -0.371,
            speed,
            width: 0.00002,
        };
        let close = |n: &u64| {
            let x = p.error + *n as f64 * p.speed;
            (x - x.round()).abs() < p.width
        };
        let hits: Vec<_> = p.offsets().take(32).filter(close).collect();
        assert!(!hits.is_empty());
        assert_eq!(hits[0], (0..1 << 22).find(close).unwrap());
    }
}

impl Phase {
    // Two integral strides with small phase changes of opposite signs.
    // Subtract the smaller residue from the larger until both fit the
    // desired window. Their sum still spans the window. In an interval
    // of that length either the positive stride or the negative stride
    // always returns inside the interval. This skips the intervening
    // operand significands without scanning a full period.
    fn offsets(self) -> impl Iterator<Item = u64> {
        let width = 2. * self.width;
        let mut up = self.speed.rem_euclid(1.);
        let mut down = 1. - up;
        let (mut a, mut b) = (1u64, 1u64);
        const LIMIT: u64 = 1 << 22;
        while up.max(down) > width && a + b < LIMIT {
            if up.min(down) == 0. {
                break;
            }
            if up > down {
                let n = ((up / down).floor().min(((up - width) / down).ceil()) as u64).min(LIMIT);
                up -= n as f64 * down;
                a += n * b;
            } else {
                let n = ((down / up).floor().min(((down - width) / up).ceil()) as u64).min(LIMIT);
                down -= n as f64 * up;
                b += n * a;
            }
        }
        // b*up + a*down = 1 throughout the reduction. For initial
        // phase x, take -floor(b*x) positive strides and floor(a*x)
        // negative ones. The residual is {b*x} up + {a*x} down, in
        // [0, up + down). The offset can be negative, so advance
        // inside that interval until the first nonnegative offset.
        let x = (self.error + 0.5 * (up + down)).rem_euclid(1.);
        let (ax, bx) = (a as f64 * x, b as f64 * x);
        let mut p = bx.fract() * up + ax.fract() * down;
        let mut n = b as i128 * ax.floor() as i128 - a as i128 * bx.floor() as i128;
        if n < 0 && p < down {
            let k = ((down - p) / up).ceil() as i128;
            let k = k.min((-n + a as i128 - 1) / a as i128);
            n += k * a as i128;
            p += k as f64 * up;
        }
        if n < 0 {
            n += b as i128;
            p -= down;
        }
        let mut n = n as u64;
        std::iter::from_fn(move || {
            if n >= LIMIT {
                return None;
            }
            let here = n;
            if p < down {
                n += a;
                p += up;
            } else {
                n += b;
                p -= down;
            }
            Some(here)
        })
    }
}

//! Single-step counterfactuals for operand selection only. Scoring uses
//! the untouched module and hw::Inst::exec. No instrumented code or mutable
//! state in the software x87 used by CalcFunc.
#![allow(dead_code, clippy::all)]
include!(concat!(env!("OUT_DIR"), "/instrument.rs"));

use super::{Args, Op};
use std::cell::RefCell;
use std::panic::Location;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Change {
    #[default]
    None,
    Flip(usize),
    Chop(usize),
    Coefficient(&'static str, usize, i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Site {
    pub line: u32,
    pub column: u32,
    pub bits: u32,
    pub mode: char,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Step {
    pub site: Site,
    pub m: u128,
    pub e: i32,
    pub neg: bool,
    pub distance: u64,
    pub rounds_up: bool,
}

impl Step {
    // Signed displacement to the decision boundary in units of this step.
    pub fn to_edge(self) -> f64 {
        let frac = ((self.m << self.site.bits) >> 64) as u64;
        let half = 1u64 << 63;
        let delta = if self.site.mode == 'C' {
            frac as i64
        } else {
            (frac ^ half) as i64
        };
        -(delta as f64) / (1u128 << 64) as f64
    }
}

#[derive(Default)]
pub(super) struct Trace {
    pub steps: Vec<Step>,
    pub align: Vec<Step>,
    pub groups: Vec<(&'static str, usize)>,
}

// The RN image plus the side of it on which the unrounded magnitude
// lies distinguishes all four modes. This avoids repeating a long series
// four times on rejected candidates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ResultBits {
    pub value: [[u8; 10]; 2],
    side: [i8; 2],
}

#[derive(Default)]
struct State {
    change: Change,
    tracing: bool,
    trace: Trace,
    index: usize,
    log: Option<(Big, u32)>,
    side: [i8; 2],
    outputs: usize,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn record_round(_neg: bool, _e: i32, m: u128, sticky: bool) {
    let fraction = m as u64;
    let half = 1 << 63;
    let side = if fraction == 0 && !sticky {
        0
    } else if fraction > half || (fraction == half && (sticky || (m >> 64) & 1 != 0)) {
        -1
    } else {
        1
    };
    STATE.with_borrow_mut(|s| {
        if s.outputs < 2 {
            s.side[s.outputs] = side;
        }
        s.outputs += 1;
    });
}

// A correction can change the final rounding only close to a
// multiple of the larger term's unit. Keep its continuous low bits
// separately, before the larger term starts jumping in discrete steps.
fn record_add(a: Big, b: Big) {
    let (a, b) = if a.e >= b.e { (a, b) } else { (b, a) };
    let gap = a.e - b.e;
    if !(3..=47).contains(&gap) || a.m.trailing_zeros() < 61 || b.m == 0 {
        return;
    }
    STATE.with_borrow_mut(|s| {
        if s.tracing {
            let site = Site {
                line: 0,
                column: 0,
                bits: 67 - gap as u32,
                mode: 'C',
            };
            s.trace.align.push(Step {
                site,
                m: b.m,
                e: b.e,
                neg: b.neg,
                distance: 0,
                rounds_up: false,
            });
        }
    });
}

fn record_log(x: Big, bits: u32) {
    STATE.with_borrow_mut(|s| s.log = Some((x, bits)));
}

#[derive(Clone, Copy)]
pub(super) struct Outcome {
    pub bits: ResultBits,
    log: Option<(Big, u32)>,
}

impl Outcome {
    pub fn same_log(&self, other: &Self) -> bool {
        let key = |(x, b): (Big, u32)| (x.neg, x.e, x.m, b);
        self.log.map(key) == other.log.map(key)
    }

    pub fn product(&self, y: crate::Ext80, cw: u16) -> [u8; 10] {
        let (x, bits) = self.log.unwrap();
        let y = unpack(&Ext80(y.0));
        if bits == 67 {
            fyl2x_times_intel(&y, x, cw).0
        } else {
            fyl2x_times_cut(&y, x, cw, bits).0
        }
    }
}

fn next(x: Big, bits: u32, up: bool) -> Big {
    let unit = 1u128 << (128 - bits);
    if up {
        let (m, carry) = x.m.overflowing_add(unit);
        if carry {
            Big {
                e: x.e + 1,
                m: 1 << 127,
                ..x
            }
        } else {
            Big { m, ..x }
        }
    } else if x.m == 1 << 127 {
        Big {
            e: x.e - 1,
            m: 0u128.wrapping_sub(unit),
            ..x
        }
    } else {
        Big { m: x.m - unit, ..x }
    }
}

#[track_caller]
fn observe(x: Big, v: Big, bits: u32, mode: char) -> Big {
    let source = Location::caller();
    STATE.with_borrow_mut(|state| {
        let index = state.index;
        state.index += 1;
        if !state.tracing
            && !matches!(state.change, Change::Flip(k) | Change::Chop(k) if k == index)
        {
            return v;
        }
        let up = (v.e, v.m) > (x.e, x.m);
        let fraction = ((x.m << bits) >> 64) as u64;
        let distance = if mode == 'C' {
            fraction.min(fraction.wrapping_neg())
        } else {
            fraction.abs_diff(1 << 63)
        };
        if state.tracing {
            let site = Site {
                line: source.line(),
                column: source.column(),
                bits,
                mode,
            };
            state.trace.steps.push(Step {
                site,
                m: x.m,
                e: x.e,
                neg: x.neg,
                rounds_up: up,
                distance,
            });
        }
        if x.m == 0 {
            return v;
        }
        match state.change {
            Change::Flip(k) if k == index => {
                let higher = if mode == 'C' {
                    fraction >= 1 << 63
                } else {
                    !up
                };
                next(v, bits, higher)
            }
            Change::Chop(k) if k == index => Big {
                m: x.m >> (128 - bits) << (128 - bits),
                ..x
            },
            _ => v,
        }
    })
}

#[track_caller]
fn cut67(b: Big) -> Big {
    observe(b, original_cut67(b), 67, 'C')
}
#[track_caller]
fn truncate(b: Big) -> Big {
    observe(
        b,
        Big {
            m: b.m >> 64 << 64,
            ..b
        },
        64,
        'C',
    )
}
#[track_caller]
fn near64(b: Big) -> Big {
    observe(b, original_near64(b), 64, 'N')
}
#[track_caller]
fn away64(b: Big) -> Big {
    observe(b, original_away64(b), 64, 'A')
}
#[track_caller]
fn big_round_nearest(b: Big, bits: u32) -> Big {
    observe(b, original_big_round_nearest(b, bits), bits, 'N')
}

impl Fp68 {
    fn wide(self) -> Big {
        Big {
            neg: self.neg,
            e: self.e,
            m: self.m << 60,
        }
    }

    #[track_caller]
    fn instrument(self, before: Big) -> Self {
        let v = observe(before, self.wide(), 68, 'N');
        Self {
            neg: v.neg,
            e: v.e,
            m: v.m >> 60,
        }
    }

    // Only the proximity estimate uses Big. The actual result comes
    // from the original guarded arithmetic, including at ties.
    #[track_caller]
    fn mul_rn(self, rhs: Self) -> Self {
        self.original_mul_rn(rhs)
            .instrument(self.wide().mul(rhs.wide()))
    }
    #[track_caller]
    fn add_rn(self, rhs: Self) -> Self {
        self.original_add_rn(rhs)
            .instrument(self.wide().add(rhs.wide()))
    }
    #[track_caller]
    fn div_rn(self, rhs: Self) -> Self {
        self.original_div_rn(rhs)
            .instrument(self.wide().div(rhs.wide()))
    }
}

trait Coefficient: Copy {
    fn offset(&mut self, units: i64);
}
impl Coefficient for Big {
    fn offset(&mut self, units: i64) {
        let v = ((self.m >> 61) as i128 + units as i128) as u128;
        *self = Big::norm(self.neg, self.e + 61, v);
    }
}
impl Coefficient for Fp68 {
    fn offset(&mut self, units: i64) {
        let v = ((self.m as i128) + units as i128) as u128;
        let x = Big::norm(self.neg, self.e + 60, v);
        self.e = x.e;
        self.m = x.m >> 60;
    }
}
impl Coefficient for (bool, i32, u128) {
    fn offset(&mut self, units: i64) {
        let mut v = Fp68 {
            neg: self.0,
            e: self.1,
            m: self.2,
        };
        v.offset(units);
        (self.1, self.2) = (v.e, v.m);
    }
}
impl Coefficient for (i32, u128) {
    fn offset(&mut self, units: i64) {
        let mut v = (false, self.0, self.1);
        v.offset(units);
        *self = (v.1, v.2);
    }
}

fn coefficients<T: Coefficient, const N: usize>(name: &'static str, mut a: [T; N]) -> [T; N] {
    STATE.with_borrow_mut(|state| {
        if state.tracing && !state.trace.groups.contains(&(name, N)) {
            state.trace.groups.push((name, N));
        }
        if let Change::Coefficient(group, index, units) = state.change
            && group == name
        {
            a[index].offset(units);
        }
    });
    a
}

pub(super) fn evaluate(
    op: Op,
    args: Args,
    cw: u16,
    change: Change,
    trace: Option<&mut Trace>,
) -> Outcome {
    STATE.with_borrow_mut(|s| {
        s.change = change;
        s.tracing = trace.is_some();
        s.trace.steps.clear();
        s.trace.align.clear();
        s.trace.groups.clear();
        s.index = 0;
        s.log = None;
        s.outputs = 0;
        s.side = [0; 2];
    });
    let (a, b) = (Ext80(args.0.0), Ext80(args.1.0));
    let z = Ext80([0; 10]);
    let (v, w) = match (op.amd, op.name) {
        (false, "F2XM1") => (intel::ext_f2xm1(&b, cw), z),
        (false, "FYL2X") => (intel::ext_fyl2x(&a, &b, cw), z),
        (false, "FYL2XP1") => (intel::ext_fyl2xp1(&a, &b, cw), z),
        (false, "FPATAN") => (intel::ext_fpatan(&a, &b, cw), z),
        (false, "FPTAN") => (intel::ext_tan(&b, cw), z),
        (false, "FSIN") => (intel::ext_sin(&b, cw), z),
        (false, "FCOS") => (intel::ext_cos(&b, cw), z),
        (false, "FSINCOS") => intel::ext_sincos(&b, cw),
        (true, "F2XM1") => (amd::ext_f2xm1(&b, cw), z),
        (true, "FYL2X") => (amd::ext_fyl2x(&a, &b, cw), z),
        (true, "FPATAN") => (amd::ext_fpatan(&a, &b, cw), z),
        (true, "FPTAN") => (amd::ext_tan(&b, cw), z),
        _ => unreachable!(),
    };
    STATE.with_borrow_mut(|s| {
        s.tracing = false;
        s.change = Change::None;
        if let Some(t) = trace {
            std::mem::swap(t, &mut s.trace);
        }
        let mut side = s.side;
        if op.name == "FCOS" {
            side.swap(0, 1);
        }
        if op.name != "FSINCOS" {
            side[1] = 0;
        }
        Outcome {
            bits: ResultBits {
                value: [v.0, w.0],
                side,
            },
            log: s.log,
        }
    })
}

// Pick a centre only after solving for the reduced argument. Its low
// bits decide which changes in the correction survive the last addition.
// The prefilter only selects inputs. Recheck through the traced model.
pub(super) struct ExpTable([(Big, Big); 32]);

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

    fn centre(&self, rng: &mut super::Rng, r: u64, low: Big, high: Big) -> Option<crate::Ext80> {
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
    pub fn even(&self, rng: &mut super::Rng) -> Option<crate::Ext80> {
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

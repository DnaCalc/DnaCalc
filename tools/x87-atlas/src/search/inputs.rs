//! Draw within one reduction path. Move a significand by whole extended
//! units. The search always measures the actual distance again after a move.
use super::{Args, Op};
use crate::{CW_RN, Ext80, ext, parts, raw, soft87::*};

pub(super) struct Rng(pub u64);
impl Rng {
    pub fn word(&mut self) -> u64 {
        // SplitMix64, also used in the capture driver.
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let x = self.0;
        let x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        let x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.word() % n
    }
    pub fn sign(&mut self) -> bool {
        self.word() & 1 != 0
    }
    pub fn normal(&mut self, e: i32) -> Ext80 {
        ext(self.sign(), e, self.word() | 1 << 63)
    }
}

// One linear index for positive normal magnitudes, also through powers
// of two. The sign of a negative input is reapplied at the end.
pub(super) fn step(x: Ext80, units: i64) -> Ext80 {
    let (se, m) = parts(&x);
    let code = (i128::from(se & 0x7fff) << 63) | i128::from(m & !(1 << 63));
    let v = code + i128::from(units);
    let e = (v >> 63) as u16;
    raw(
        (se & 0x8000) | e,
        v as u64 & !(1 << 63) | if e > 0 { 1 << 63 } else { 0 },
    )
}

pub(super) fn paths(op: Op) -> &'static [&'static str] {
    if op.amd {
        return match op.name {
            "FPATAN" => &["direct", "quadrant"],
            "FYL2X" => &["near", "exponent"],
            "FPTAN" => &["direct", "reciprocal"],
            _ => &["rational"],
        };
    }
    match op.name {
        "FYL2X" | "FYL2XP1" => &["near", "table"],
        "FPATAN" => &["small", "table", "small-quadrant", "table-quadrant"],
        _ => &["small", "table"],
    }
}

pub(super) fn draw(op: Op, path: &str, r: &mut Rng) -> Args {
    let one = ext_one();
    let top = 1u64 << 63;
    let m = top | r.word();
    let sign = r.sign();
    match op.name {
        "F2XM1" => {
            let e = match path {
                "small" => {
                    if r.below(4) == 0 {
                        -4
                    } else {
                        -3
                    }
                }
                "table" => -1 - r.below(2) as i32,
                _ => -1,
            };
            (one, ext(sign, e, m))
        }
        "FYL2X" | "FYL2XP1" => {
            let y = r.normal(0);
            let plus = op.name == "FYL2XP1";
            let x = if op.amd {
                // Both sides of the sqrt(2) reduction.
                let e = if path == "near" {
                    -i32::from(m > 0xb504f333f9de6484)
                } else {
                    r.below(7) as i32 - 3
                };
                ext(false, e, m)
            } else if path == "near" {
                let f = ext(sign, -4, m);
                if plus { f } else { ext_add(&one, &f, CW_RN) }
            } else {
                // Prefer entries whose table part is small. Include the
                // other entries and exponent shifts in the FYL2X path.
                let (j, e) = if !plus && r.below(5) == 0 {
                    (r.below(32), if sign { 1 } else { -2 })
                } else if sign {
                    (18 + r.below(6), -1)
                } else {
                    (4 + r.below(9), 0)
                };
                let x = ext(false, e, top | (j << 58) | (m >> 6));
                if plus { ext_sub(&x, &one, CW_RN) } else { x }
            };
            (y, x)
        }
        "FPATAN" => {
            let d = ext(false, 0, m);
            let q = if op.amd {
                ext(false, -1, r.word() | top)
            } else if path.starts_with("small") {
                ext(false, -5, top | (r.word() >> 2))
            } else {
                let j = if r.below(3) == 0 { 2 + r.below(30) } else { 2 };
                let c = ext_from_f64(j as f64 / 32.);
                ext_add(&c, &r.normal(-7), CW_RN)
            };
            let n = ext_mul(&q, &d, CW_RN);
            let quadrant = path.ends_with("quadrant");
            let (mut y, mut x) = if quadrant && r.sign() { (d, n) } else { (n, d) };
            if sign {
                y.0[9] |= 128;
            }
            if quadrant && (x == d || r.sign()) {
                x.0[9] |= 128;
            }
            (y, x)
        }
        _ => {
            // Alternating quadrants also make both halves visible to
            // FSIN and FCOS on the single-instruction paths.
            let a = match path {
                "small" => ext(false, -3, m),
                "table" => ext(false, -2, m),
                _ => ext(false, -1, top + r.below(0x490fdaa22168c234)),
            };
            let pi2 = ext(false, 0, 0xc90fdaa22168c235);
            let mut x = if path == "reciprocal" || !op.amd && r.sign() {
                ext_sub(&pi2, &a, CW_RN)
            } else {
                a
            };
            if sign {
                x.0[9] |= 128;
            }
            (one, x)
        }
    }
}

fn dyadic(m: u64, scale: i32) -> Ext80 {
    if m == 0 {
        return ext_from_f64(0.0);
    }
    let shift = m.leading_zeros();
    ext(false, scale + 63 - shift as i32, m << shift)
}

fn signed(mut x: Ext80, sign: bool) -> Ext80 {
    if sign {
        x.0[9] ^= 128;
    }
    x
}

fn neighbours(x: Ext80) -> [Ext80; 3] {
    if parts(&x).1 == 0 {
        [raw(0x8000, 1), x, raw(0, 1)]
    } else {
        [step(x, -1), x, step(x, 1)]
    }
}

// Exercise the selector at both adjacent representable numbers, including
// the ties of the arctangent table at odd multiples of 1/64.
pub(super) fn limits(op: Op, r: &mut Rng, mut emit: impl FnMut(Args)) {
    let one = ext_one();
    let mut edges = vec![one, dyadic(3, -6), dyadic(7, -3), dyadic(9, -3)];
    for e in [-68, -40, -34, -3, -2, -1] {
        edges.push(dyadic(1, e));
    }
    match op.name {
        "F2XM1" => {
            for e in [-7, -6] {
                for j in 32..=64 {
                    edges.push(dyadic(j, e));
                }
            }
        }
        "FYL2X" | "FYL2XP1" => {
            if op.amd {
                edges.push(ext(false, 0, 0xb504f333f9de6484));
            }
            for e in [-1022, -3, -2, -1, 0, 1, 2, 1023] {
                for j in 64..=128 {
                    let x = dyadic(j, e - 6);
                    if op.name == "FYL2X" {
                        edges.push(x);
                    } else if (-1..=0).contains(&e) {
                        edges.push(ext_sub(&x, &one, CW_RN));
                    }
                }
            }
        }
        "FPATAN" => {
            for j in 1..=64 {
                let ratio = dyadic(j, -6);
                for i in 0..64 {
                    let d = if i == 0 {
                        one
                    } else {
                        ext(false, 0, (r.word() | 1 << 63) & !0x7f)
                    };
                    for n in neighbours(ext_mul(&ratio, &d, CW_RN)) {
                        for (a, b) in [(n, d), (d, n)] {
                            for signs in 0..4 {
                                emit((signed(a, signs & 1 != 0), signed(b, signs & 2 != 0)));
                            }
                        }
                    }
                }
            }
        }
        _ => {
            edges.push(ext(false, -1, 0xc90fdaa22168c235));
            for e in -2..=0 {
                for j in 8..=16 {
                    edges.push(dyadic(j, e - 3));
                }
            }
        }
    }
    for edge in edges {
        for x in neighbours(edge) {
            for neg in [false, true] {
                let x = signed(x, neg);
                match op.name {
                    "FYL2X" if neg => continue,
                    "FYL2X" | "FYL2XP1" => {
                        for y in [one, ext_ln2(), ext_lg2(), r.normal(0)] {
                            emit((y, x));
                        }
                    }
                    "FPATAN" => {
                        emit((x, one));
                        emit((one, x));
                    }
                    "F2XM1" if (parts(&x).0 & 0x7fff, parts(&x).1) > (16383, 1 << 63) => continue,
                    _ => emit((one, x)),
                }
            }
        }
    }
}

const PI66: u128 = 0x3_243f_6a88_85a3_08d3;

// Remainders after reduction are in units of 2^-65. At exponent e, x
// has stride 2^(e+2) in these units. Halve modulo the odd pi66 to find
// the significand that leaves a chosen remainder. Only one candidate can
// fit in a normal significand.
fn reduce_to(e: i32, target: i128) -> Option<Ext80> {
    let mut n = target.rem_euclid(PI66 as i128) as u128;
    for _ in 0..e + 2 {
        n = (n + if n & 1 == 1 { PI66 } else { 0 }) / 2;
    }
    (n >> 63 == 1).then(|| ext(false, e, n as u64))
}

fn half_pi_multiple(k: u128) -> Ext80 {
    let p = k * PI66;
    let shift = 64 - p.leading_zeros();
    let m = p >> shift;
    let tail = p - (m << shift);
    let half = 1u128 << (shift - 1);
    let x = ext(false, shift as i32 - 2, m as u64);
    step(x, i64::from(tail > half || tail == half && m & 1 != 0))
}

pub(super) fn cancellation(op: Op, r: &mut Rng, mut emit: impl FnMut(Args)) {
    let one = ext_one();
    match op.name {
        "F2XM1" => {
            // Near a table centre the correction almost vanishes.
            for j in (33..64).step_by(2) {
                for e in [-7, -6] {
                    for k in 0..57 {
                        for sign in [false, true] {
                            for d in [1i64 << k, -(1i64 << k)] {
                                emit((one, signed(step(dyadic(j, e), d), sign)));
                            }
                        }
                    }
                }
            }
        }
        "FYL2X" | "FYL2XP1" => {
            for k in 1..=96 {
                for neg in [false, true] {
                    let f = signed(dyadic(1, -k), neg);
                    let x = if op.name == "FYL2X" {
                        ext_add(&one, &f, CW_RN)
                    } else {
                        f
                    };
                    for u in neighbours(x) {
                        for y in [one, ext_ln2(), ext_lg2(), r.normal(0)] {
                            emit((y, u));
                        }
                    }
                }
            }
            // Negative exponent plus a positive table entry near one.
            for j in (65..128).step_by(2) {
                for k in 0..57 {
                    for d in [1i64 << k, -(1i64 << k)] {
                        let m = step(dyadic(j, -7), d);
                        let x = if op.name == "FYL2X" {
                            m
                        } else {
                            ext_sub(&m, &one, CW_RN)
                        };
                        emit((r.normal(0), x));
                    }
                }
            }
        }
        "FPATAN" => {
            for j in 2..=32 {
                for k in 0..55 {
                    let x = ext(false, 0, r.word() | 1 << 63);
                    let y = ext_mul(&x, &dyadic(j, -5), CW_RN);
                    for d in [1i64 << k, -(1i64 << k)] {
                        let n = step(y, d);
                        emit((n, x));
                        emit((x, n));
                        emit((n, signed(x, true)));
                    }
                }
            }
            for e in -100..=0 {
                let d = ext(false, 0, r.word() | 1 << 63);
                for n in neighbours(ext(false, e, parts(&d).1)) {
                    emit((n, d));
                    emit((d, n));
                    emit((n, signed(d, true)));
                }
            }
        }
        _ => {
            let mut visit = |x: Ext80| {
                if parts(&x).0 < 0x403e {
                    emit((one, x));
                    emit((one, signed(x, true)));
                }
            };
            let last = u128::MAX / PI66;
            for k in 1..=4096 {
                for x in neighbours(half_pi_multiple(k)) {
                    visit(x);
                }
            }
            for e in 12..=62 {
                let low = 1u128 << e;
                let top = (2 * low - 1).min(last);
                for i in 0..256 {
                    let k = match i {
                        0 => low,
                        1 => top,
                        _ => low + r.below((top - low + 1) as u64) as u128,
                    };
                    for x in neighbours(half_pi_multiple(k)) {
                        visit(x);
                    }
                }
            }
            let mut targets = vec![0, PI66 / 2];
            for e in [0, 1] {
                for j in 8..=16 {
                    targets.push(j << (60 + e));
                }
            }
            for k in 1..=65 {
                targets.push(1 << (65 - k));
            }
            for e in -1..=62 {
                for &t in &targets {
                    if t > PI66 / 2 {
                        continue;
                    }
                    for d in -32..=32 {
                        for sign in [-1, 1] {
                            if let Some(x) = reduce_to(e, sign * t as i128 + d) {
                                visit(x);
                            }
                        }
                    }
                }
            }
        }
    }
}

pub(super) fn forms(op: Op, r: &mut Rng, n: u64, mut emit: impl FnMut(Args)) {
    let one = ext_one();
    for i in 0..n {
        let u = 1 + r.below(1 << 24);
        let v = 1 + r.below(1 << 24);
        let z = r.word();
        let k = r.below(63);
        let m = match i % 8 {
            0 => (1 << k) | (1 << r.below(63)),
            1 => !(1 << k),
            2 => z >> k,
            3 => z << k,
            4 => z | (u64::MAX >> k),
            5 => z & !0x7ff,
            6 => parts(&dyadic(u * v, 0)).1,
            _ => parts(&ext_div(&dyadic(u, 0), &dyadic(v, 0), CW_RN)).1,
        };
        let e = match op.name {
            "F2XM1" => -1 - r.below(7) as i32,
            "FYL2XP1" => -3 - r.below(65) as i32,
            "FYL2X" => -1 + r.below(2) as i32,
            _ => -10 + r.below(73) as i32,
        };
        let x = ext(op.name != "FYL2X" && r.sign(), e, m | 1 << 63);
        let y = if op.logarithm() || op.name == "FPATAN" {
            r.normal(0)
        } else {
            one
        };
        emit((y, x));
        if op.name == "FPATAN" {
            // Both the product and y/x have short significands.
            emit((
                signed(dyadic(u * v, -24), r.sign()),
                signed(dyadic(v, 0), r.sign()),
            ));
        }
    }
    for p in 1..=96 {
        for q in 1..=96 {
            let x = ext_div(&dyadic(p, 0), &dyadic(q, 0), CW_RN);
            let d = ext_from_f64(p as f64 / q as f64);
            for t in [x, d] {
                match op.name {
                    "F2XM1" if p > q => continue,
                    "FYL2XP1" if 4 * p > q => continue,
                    "FYL2X" => {
                        emit((ext_lg2(), t));
                        emit((ext_ln2(), t));
                    }
                    "FPATAN" => {
                        emit((dyadic(p, 0), dyadic(q, 0)));
                        emit((t, one));
                    }
                    _ => {
                        emit((one, t));
                        emit((one, signed(t, true)));
                    }
                }
            }
        }
    }
}

// Use the existing CalcFunc call shapes, plus the fraction left by
// FRNDINT in EXP and the remainder left by FPREM1 in TAN.
pub(super) fn chains(op: Op, seed: u64, n: u64, mut emit: impl FnMut(Args)) {
    for s in crate::map::SHAPES.iter().filter(|s| s.inst == op.name) {
        for i in 0..n {
            emit(s.at(i, seed));
        }
    }
    if matches!(op.name, "F2XM1" | "FPTAN") {
        let mut r = Rng(seed);
        let pi2 = dyadic(0xc90fdaa22168c235, -63);
        for _ in 0..n {
            let e = if op.name == "FPTAN" {
                r.below(120) as i32 - 58
            } else {
                r.below(70) as i32 - 61
            };
            let x = ext(r.sign(), e, (r.word() | 1 << 63) & !0x7ff);
            let arg = if op.name == "FPTAN" {
                ext_prem1_quo(&x, &pi2, CW_RN).0
            } else {
                let t = ext_mul(&x, &ext_l2e(), CW_RN);
                ext_abs(&ext_sub(&t, &ext_rndint(&t, CW_RN), CW_RN), CW_RN)
            };
            emit((ext_one(), arg));
        }
    }
}
